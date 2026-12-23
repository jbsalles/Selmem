//! SQLite rows for sleep checkpoints and dependency scheduling. The scalar
//! cursor, consumed dirt, effects and work rows share the trace transaction.
use super::{changed_records, delete_changed, query, Db};
use crate::core::tracked::Changes;
use crate::dream::families::{FamilyCatalog, FamilyRecord};
use crate::dream::incremental::{decode_list, encode_list, invalid, SleepProgress};
use std::collections::BTreeMap;
use std::io;

pub(super) fn ensure_tables(db: &Db) -> io::Result<()> {
    db.exec(
        "CREATE TABLE IF NOT EXISTS sleep_items(
             lane TEXT NOT NULL, pos INTEGER NOT NULL, value TEXT NOT NULL,
             PRIMARY KEY(lane,pos));
         CREATE TABLE IF NOT EXISTS sleep_groups(
             family TEXT NOT NULL, pos INTEGER NOT NULL, value TEXT NOT NULL,
             PRIMARY KEY(family,pos));
         CREATE TABLE IF NOT EXISTS family_records(
             owner TEXT PRIMARY KEY, keys TEXT NOT NULL, self_sig TEXT NOT NULL,
             ladder_sig TEXT NOT NULL, schema_sig TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS family_dirty(family TEXT PRIMARY KEY);",
    )
}

fn write_list(db: &Db, lane: &str, values: &[String]) -> io::Result<()> {
    let delete = db.prepare("DELETE FROM sleep_items WHERE lane=?1")?;
    delete.bind_text(1, lane)?;
    delete.step_done()?;
    let stmt = db.prepare("INSERT INTO sleep_items(lane,pos,value) VALUES (?1,?2,?3)")?;
    for (pos, value) in values.iter().enumerate() {
        stmt.bind_text(1, lane)?;
        stmt.bind_i64(2, pos as i64)?;
        stmt.bind_text(3, value)?;
        stmt.step_done()?;
    }
    Ok(())
}

pub(super) fn save_progress(db: &Db, state: Option<&SleepProgress>, force: bool) -> io::Result<()> {
    let Some(state) = state else {
        return db.exec("DELETE FROM sleep_items; DELETE FROM sleep_groups;");
    };
    let delta = state.delta.lock().unwrap();
    let full = force || delta.full;
    if full {
        db.exec("DELETE FROM sleep_items; DELETE FROM sleep_groups;")?;
        write_list(db, "latent", &state.latent)?;
        write_list(db, "pending", &state.pending)?;
    }
    if full || delta.queue {
        write_list(db, "queue", &state.queue)?;
    }
    if !full && delta.clear_groups {
        db.exec("DELETE FROM sleep_groups;")?;
    }
    let marker =
        db.prepare("INSERT OR IGNORE INTO sleep_groups(family,pos,value) VALUES (?1,-1,'')")?;
    let member = db.prepare("INSERT INTO sleep_groups(family,pos,value) VALUES (?1,?2,?3)")?;
    let write = |key: &str, ids: &[String], start: usize| -> io::Result<()> {
        if start == 0 {
            marker.bind_text(1, key)?;
            marker.step_done()?;
        }
        for (pos, id) in ids.iter().enumerate().skip(start) {
            member.bind_text(1, key)?;
            member.bind_i64(2, pos as i64)?;
            member.bind_text(3, id)?;
            member.step_done()?;
        }
        Ok(())
    };
    if full {
        for (key, ids) in &state.groups {
            write(key, ids, 0)?;
        }
    } else {
        for (key, start) in &delta.appends {
            let ids = state.groups.get(key).ok_or_else(invalid)?;
            write(key, ids, *start)?;
        }
    }
    Ok(())
}

pub(super) fn load_progress(db: &Db, header: &str) -> io::Result<Option<SleepProgress>> {
    if !header.starts_with("3\t") {
        return SleepProgress::decode(header);
    }
    let mut lists = BTreeMap::<String, Vec<String>>::new();
    for row in query(
        db,
        "SELECT lane,pos,value FROM sleep_items ORDER BY lane,pos",
    )? {
        if !matches!(row[0].as_str(), "queue" | "latent" | "pending") {
            return Err(invalid());
        }
        let list = lists.entry(row[0].clone()).or_default();
        if row[1].parse::<usize>().ok() != Some(list.len()) {
            return Err(invalid());
        }
        list.push(row[2].clone());
    }
    let mut groups = BTreeMap::<String, Vec<String>>::new();
    for row in query(
        db,
        "SELECT family,pos,value FROM sleep_groups ORDER BY family,pos",
    )? {
        if row[1] == "-1" {
            if groups.insert(row[0].clone(), Vec::new()).is_some() {
                return Err(invalid());
            }
        } else {
            let group = groups.get_mut(&row[0]).ok_or_else(invalid)?;
            if row[1].parse::<usize>().ok() != Some(group.len()) {
                return Err(invalid());
            }
            group.push(row[2].clone());
        }
    }
    Ok(Some(SleepProgress::from_header(
        header,
        lists.remove("queue").unwrap_or_default(),
        lists.remove("latent").unwrap_or_default(),
        lists.remove("pending").unwrap_or_default(),
        groups,
    )?))
}

pub(super) fn catalog_header(catalog: Option<&FamilyCatalog>) -> String {
    let Some(catalog) = catalog else {
        return String::new();
    };
    let mut fields = vec![catalog.policy.clone()];
    for (lane, cursor) in &catalog.cursors {
        fields.push(lane.clone());
        fields.push(cursor.clone());
    }
    format!("1\t{}\t{}", catalog.ready as u8, encode_list(&fields))
}

pub(super) fn save_catalog(
    db: &Db,
    catalog: Option<&FamilyCatalog>,
    force: bool,
) -> io::Result<()> {
    let Some(catalog) = catalog else {
        return db.exec("DELETE FROM family_records; DELETE FROM family_dirty;");
    };
    let records = if force {
        Changes::All
    } else {
        catalog.records.pending_save()
    };
    let dirty = if force {
        Changes::All
    } else {
        catalog.dirty.pending_save()
    };
    delete_changed(db, &records, &[("family_records", "owner")])?;
    delete_changed(db, &dirty, &[("family_dirty", "family")])?;
    let stmt = db.prepare(
        "INSERT INTO family_records(owner,keys,self_sig,ladder_sig,schema_sig)
         VALUES (?1,?2,?3,?4,?5)",
    )?;
    for (id, r) in changed_records(&catalog.records, &records) {
        stmt.bind_text(1, id)?;
        stmt.bind_text(2, &encode_list(&r.keys))?;
        stmt.bind_text(3, &r.self_sig.to_string())?;
        stmt.bind_text(4, &r.ladder_sig.to_string())?;
        stmt.bind_text(5, &r.schema_sig.to_string())?;
        stmt.step_done()?;
    }
    let stmt = db.prepare("INSERT INTO family_dirty(family) VALUES (?1)")?;
    for (key, _) in changed_records(&catalog.dirty, &dirty) {
        stmt.bind_text(1, key)?;
        stmt.step_done()?;
    }
    Ok(())
}

pub(super) fn load_catalog(db: &Db, header: &str) -> io::Result<Option<FamilyCatalog>> {
    if header.is_empty() {
        return Ok(None);
    }
    let v: Vec<_> = header.split('\t').collect();
    if v.len() != 3 || v[0] != "1" || !matches!(v[1], "0" | "1") {
        return Err(invalid());
    }
    let fields = decode_list(v[2])?;
    if fields.is_empty() || fields.len() % 2 != 1 {
        return Err(invalid());
    }
    let mut catalog = FamilyCatalog::default();
    catalog.ready = v[1] == "1";
    catalog.policy = fields[0].clone();
    for pair in fields[1..].chunks_exact(2) {
        catalog.cursors.insert(pair[0].clone(), pair[1].clone());
    }
    for row in query(
        db,
        "SELECT owner,keys,self_sig,ladder_sig,schema_sig FROM family_records",
    )? {
        catalog.records.insert(
            row[0].clone(),
            FamilyRecord {
                keys: decode_list(&row[1])?,
                self_sig: row[2].parse().map_err(|_| invalid())?,
                ladder_sig: row[3].parse().map_err(|_| invalid())?,
                schema_sig: row[4].parse().map_err(|_| invalid())?,
            },
        );
    }
    for row in query(db, "SELECT family FROM family_dirty")? {
        catalog.dirty.insert(row[0].clone(), ());
    }
    catalog.restore_groups();
    catalog.records.saved();
    catalog.dirty.saved();
    Ok(Some(catalog))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scalar_checkpoint_and_group_append_do_not_rewrite_old_rows() {
        let db = Db::open(std::path::Path::new(":memory:")).unwrap();
        ensure_tables(&db).unwrap();
        let mut groups = BTreeMap::new();
        groups.insert("family:one".into(), vec!["a".into()]);
        let mut progress = SleepProgress::from_header(
            "3\t1\t42\t3\t0\t0\t0\t1",
            vec!["a".into(), "b".into(), "c".into()],
            vec!["old".into()],
            vec!["new".into()],
            groups,
        )
        .unwrap();
        save_progress(&db, Some(&progress), true).unwrap();
        progress.saved();
        db.exec(
            "CREATE TRIGGER reject_queue_delete BEFORE DELETE ON sleep_items
             BEGIN SELECT RAISE(ABORT,'unchanged queue rewritten'); END;
             CREATE TRIGGER reject_queue_insert BEFORE INSERT ON sleep_items
             BEGIN SELECT RAISE(ABORT,'unchanged queue inserted'); END;
             CREATE TRIGGER reject_old_member BEFORE DELETE ON sleep_groups
             BEGIN SELECT RAISE(ABORT,'old group member rewritten'); END;",
        )
        .unwrap();
        progress.offset = 1;
        save_progress(&db, Some(&progress), false).unwrap();
        progress
            .groups
            .get_mut("family:one")
            .unwrap()
            .push("b".into());
        progress
            .delta
            .get_mut()
            .unwrap()
            .appends
            .insert("family:one".into(), 1);
        save_progress(&db, Some(&progress), false).unwrap();
        let restored = load_progress(&db, &progress.header()).unwrap().unwrap();
        assert_eq!(restored.offset, 1);
        assert_eq!(restored.queue, progress.queue);
        assert_eq!(restored.groups, progress.groups);
    }

    #[test]
    fn old_blob_checkpoint_upgrades_to_normalized_rows() {
        let db = Db::open(std::path::Path::new(":memory:")).unwrap();
        ensure_tables(&db).unwrap();
        let legacy = "2\t1\t42\t1\t1\tx61,x62\t\t\t0\t0\t";
        let state = load_progress(&db, legacy).unwrap().unwrap();
        assert!(!state.scheduled);
        assert_eq!(state.offset, 1);
        save_progress(&db, Some(&state), false).unwrap();
        let restored = load_progress(&db, &state.header()).unwrap().unwrap();
        assert_eq!(state.encode(), restored.encode());
    }

    #[test]
    fn catalog_delta_survives_reopen_without_replacing_unchanged_owners() {
        let db = Db::open(std::path::Path::new(":memory:")).unwrap();
        ensure_tables(&db).unwrap();
        let mut catalog = FamilyCatalog::default();
        catalog.ready = true;
        let record = FamilyRecord {
            keys: vec!["family:a".into()],
            self_sig: 1,
            ladder_sig: 2,
            schema_sig: 3,
        };
        catalog.records.insert("t:old".into(), record.clone());
        catalog.dirty.insert("family:a".into(), ());
        catalog.restore_groups();
        save_catalog(&db, Some(&catalog), true).unwrap();
        catalog.records.saved();
        catalog.dirty.saved();
        db.exec(
            "CREATE TRIGGER reject_old_owner BEFORE DELETE ON family_records
             WHEN OLD.owner='t:old'
             BEGIN SELECT RAISE(ABORT,'unchanged owner rewritten'); END;",
        )
        .unwrap();
        catalog.records.insert("t:new".into(), record);
        catalog.dirty.remove("family:a");
        catalog.cursors.insert("family:".into(), "family:a".into());
        save_catalog(&db, Some(&catalog), false).unwrap();
        let restored = load_catalog(&db, &catalog_header(Some(&catalog)))
            .unwrap()
            .unwrap();
        assert_eq!(restored.records.len(), 2);
        assert!(restored.dirty.is_empty());
        assert_eq!(restored.members("family:a"), vec!["new", "old"]);
        assert_eq!(restored.cursors, catalog.cursors);
    }

    #[test]
    fn paged_sleep_updates_cursor_and_members_atomically() {
        let path =
            std::env::temp_dir().join(format!("selmem-delta-checkpoint-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut memory =
            crate::SelectiveMemory::open_paged(&path, crate::EntityProfile::new("delta"))
                .unwrap()
                .detach_clock();
        memory.profile.encode_threshold = 0.0;
        for i in 0..4 {
            let event = format!("Warehouse parcel number {i}.");
            let mut input = crate::EncodeInput::new(&event);
            input.channel = crate::Channel::World;
            input.permanence = 1.0;
            memory.live_with(input).trace_id.unwrap();
        }
        let first = memory.sleep_step(1, true).unwrap();
        assert_eq!(first.phase, "self-index");
        assert_eq!(first.remaining, 3);
        drop(memory);
        {
            let db = Db::open(&path).unwrap();
            db.exec(
                "CREATE TRIGGER reject_queue_replace BEFORE DELETE ON sleep_items
                 BEGIN SELECT RAISE(ABORT,'queue rewritten'); END;
                 CREATE TRIGGER reject_owner_replace BEFORE DELETE ON family_records
                 BEGIN SELECT RAISE(ABORT,'old owner rewritten'); END;",
            )
            .unwrap();
        }
        let mut memory =
            crate::SelectiveMemory::open_paged(&path, crate::EntityProfile::new("delta")).unwrap();
        let second = memory.sleep_step(1, true).unwrap();
        assert_eq!(second.phase, "self-index");
        assert_eq!(second.remaining, 2);
        drop(memory);
        {
            let db = Db::open(&path).unwrap();
            let rows = query(&db, "SELECT count(*) FROM family_records").unwrap();
            assert_eq!(rows[0][0], "2");
            db.exec(
                "CREATE TRIGGER reject_new_owner BEFORE INSERT ON family_records
                 BEGIN SELECT RAISE(ABORT,'injected checkpoint failure'); END;",
            )
            .unwrap();
        }
        let mut memory =
            crate::SelectiveMemory::open_paged(&path, crate::EntityProfile::new("delta")).unwrap();
        assert!(memory.sleep_step(1, true).is_err());
        drop(memory);
        {
            let db = Db::open(&path).unwrap();
            assert_eq!(
                query(&db, "SELECT count(*) FROM family_records").unwrap()[0][0],
                "2"
            );
            db.exec("DROP TRIGGER reject_new_owner;").unwrap();
        }
        let mut memory =
            crate::SelectiveMemory::open_paged(&path, crate::EntityProfile::new("delta")).unwrap();
        let third = memory.sleep_step(1, true).unwrap();
        assert_eq!(third.remaining, 1);
        drop(memory);
        std::fs::remove_file(path).unwrap();
    }
}
