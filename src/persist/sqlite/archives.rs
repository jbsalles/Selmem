//! Point lookups against the committed, sealed archive table.
use super::{literal, load_archives, Db, PageSource, Stmt};
use crate::core::model::ArchiveRecord;
use crate::core::tracked::DiskRecords;
use crate::MemoryStore;
use std::io;
use std::sync::Arc;

pub(super) fn ensure_indexes(db: &Db) -> io::Result<()> {
    db.exec(
        "CREATE INDEX IF NOT EXISTS selmem_archives_released
             ON archives(released_from,id) WHERE released_from<>'';
         CREATE INDEX IF NOT EXISTS selmem_traces_archive ON traces(archive_id);",
    )
}

pub(super) fn count(db: &Db) -> io::Result<usize> {
    let mut row = db.prepare("SELECT count(*) FROM archives")?;
    if !row.next_row()? {
        return Err(io::Error::other("missing archive count"));
    }
    usize::try_from(row.integer(0)).map_err(io::Error::other)
}

pub(super) fn high_water(db: &Db, token: &str) -> io::Result<u64> {
    let mut row = db.prepare("SELECT v FROM meta WHERE k='_selmem_archive_ids'")?;
    if row.next_row()? {
        if let Some((generation, value)) = row.text(0)?.and_then(|text| text.split_once(':')) {
            if generation == token {
                if let Ok(value) = value.parse() {
                    return Ok(value);
                }
            }
        }
    }
    // An older writer advances the generation and leaves this cache stale.
    // Rebuild the scalar in one streaming pass without allocating the IDs.
    let mut max = 0;
    visit_ids(db.prepare("SELECT id FROM archives")?, |id| {
        max = max.max(crate::persist::id_sequence(id).unwrap_or(0));
    })?;
    Ok(max)
}

fn visit_ids(mut row: Stmt, mut visit: impl FnMut(&str)) -> io::Result<()> {
    while row.next_row()? {
        let id = row.text(0)?.ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "archive has a null identifier")
        })?;
        visit(id);
    }
    Ok(())
}

/// During open all records in the snapshot are committed. Return only the
/// exceptional IDs to be pruned, with the old deferred-delete semantics.
pub(super) fn visit_orphans(db: &Db, visit: impl FnMut(&str)) -> io::Result<()> {
    let row = db.prepare(
        "SELECT a.id FROM archives a
         WHERE (a.released_from IS NULL OR a.released_from='')
           AND NOT EXISTS (SELECT 1 FROM traces t WHERE t.archive_id=a.id)",
    )?;
    visit_ids(row, visit)
}

impl PageSource {
    pub(crate) fn visit_archive_ids(&self, visit: impl FnMut(&str)) -> io::Result<()> {
        let db = self.open_read()?;
        visit_ids(db.prepare("SELECT id FROM archives")?, visit)
    }

    pub(crate) fn visit_unreleased_archives(&self, visit: impl FnMut(&str)) -> io::Result<()> {
        let db = self.open_read()?;
        visit_ids(
            db.prepare("SELECT id FROM archives WHERE released_from IS NULL OR released_from=''")?,
            visit,
        )
    }

    pub(crate) fn released_archive_ids(&self, trace_id: &str) -> io::Result<Vec<String>> {
        if trace_id.as_bytes().contains(&0) {
            return Ok(Vec::new());
        }
        let db = self.open_read()?;
        let row = db.prepare(
            "SELECT id FROM archives WHERE released_from=?1 AND released_from<>'' ORDER BY id",
        )?;
        row.bind_text(1, trace_id)?;
        let mut ids = Vec::new();
        visit_ids(row, |id| ids.push(id.to_owned()))?;
        Ok(ids)
    }

    pub(crate) fn has_talk_archive(
        &self,
        event: &str,
        visible: impl Fn(&str) -> bool,
    ) -> io::Result<bool> {
        if event.as_bytes().contains(&0) {
            return Ok(false);
        }
        let db = self.open_read()?;
        let mut row = db.prepare("SELECT id FROM archives WHERE source='talk' AND verbatim=?1")?;
        row.bind_text(1, event)?;
        while row.next_row()? {
            if row.text(0)?.is_some_and(&visible) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

pub(super) struct ArchiveRows(pub(super) Arc<PageSource>);

impl DiskRecords<ArchiveRecord> for ArchiveRows {
    fn ids(&self) -> io::Result<Vec<String>> {
        let mut ids = Vec::new();
        self.0.visit_archive_ids(|id| ids.push(id.to_owned()))?;
        Ok(ids)
    }

    fn contains(&self, id: &str) -> io::Result<bool> {
        if id.as_bytes().contains(&0) {
            return Ok(false);
        }
        let db = self.0.open_read()?;
        let mut row = db.prepare("SELECT 1 FROM archives WHERE id=?1")?;
        row.bind_text(1, id)?;
        row.next_row()
    }

    fn load(&self, id: &str) -> io::Result<Option<ArchiveRecord>> {
        if id.as_bytes().contains(&0) {
            return Ok(None);
        }
        let db = self.0.open_read()?;
        let mut row = MemoryStore::new();
        load_archives(&db, &mut row, &format!("WHERE id={}", literal(id)))?;
        Ok(row.archives.remove(id))
    }
}
