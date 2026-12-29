mod sleep;

use std::ffi::{CStr, CString};
use std::io;
use std::os::raw::{c_char, c_int, c_void};
use std::path::Path;
use std::ptr;

use crate::core::model::{Attribution, Channel, DriftKind, Mood, SchemaCenter, TraceStatus};
use crate::core::profile::EntityProfile;
use crate::core::store::MemoryStore;
use crate::persist::snapshot::{
    assemble_archive, assemble_axiom, assemble_drift, assemble_mood, assemble_trace, channel_token,
    drift_token, layer_token, parse_layer_token, profile_from_params, profile_params_line,
    status_token, Snapshot,
};

#[repr(C)]
struct Sqlite3 {
    _private: [u8; 0],
}

#[link(name = "sqlite3")]
extern "C" {
    fn sqlite3_open(filename: *const c_char, pp_db: *mut *mut Sqlite3) -> c_int;
    fn sqlite3_close(db: *mut Sqlite3) -> c_int;
    fn sqlite3_exec(
        db: *mut Sqlite3,
        sql: *const c_char,
        cb: Option<
            unsafe extern "C" fn(*mut c_void, c_int, *mut *mut c_char, *mut *mut c_char) -> c_int,
        >,
        arg: *mut c_void,
        errmsg: *mut *mut c_char,
    ) -> c_int;
    fn sqlite3_free(p: *mut c_void);
    fn sqlite3_busy_timeout(db: *mut Sqlite3, ms: c_int) -> c_int;
    fn sqlite3_prepare_v2(
        db: *mut Sqlite3,
        zsql: *const c_char,
        nbyte: c_int,
        ppstmt: *mut *mut SqliteStmt,
        pztail: *mut *const c_char,
    ) -> c_int;
    fn sqlite3_bind_text(
        stmt: *mut SqliteStmt,
        idx: c_int,
        val: *const c_char,
        n: c_int,
        destructor: *mut c_void,
    ) -> c_int;
    fn sqlite3_bind_int64(stmt: *mut SqliteStmt, idx: c_int, val: i64) -> c_int;
    fn sqlite3_bind_double(stmt: *mut SqliteStmt, idx: c_int, val: f64) -> c_int;
    fn sqlite3_bind_null(stmt: *mut SqliteStmt, idx: c_int) -> c_int;
    fn sqlite3_step(stmt: *mut SqliteStmt) -> c_int;
    fn sqlite3_column_text(stmt: *mut SqliteStmt, col: c_int) -> *const u8;
    fn sqlite3_column_int64(stmt: *mut SqliteStmt, col: c_int) -> i64;
    fn sqlite3_column_double(stmt: *mut SqliteStmt, col: c_int) -> f64;
    fn sqlite3_column_blob(stmt: *mut SqliteStmt, col: c_int) -> *const c_void;
    fn sqlite3_column_bytes(stmt: *mut SqliteStmt, col: c_int) -> c_int;
    fn sqlite3_bind_blob(
        stmt: *mut SqliteStmt,
        idx: c_int,
        value: *const c_void,
        size: c_int,
        destructor: *mut c_void,
    ) -> c_int;
    fn sqlite3_last_insert_rowid(db: *mut Sqlite3) -> i64;
    fn sqlite3_reset(stmt: *mut SqliteStmt) -> c_int;
    fn sqlite3_finalize(stmt: *mut SqliteStmt) -> c_int;
}

#[repr(C)]
struct SqliteStmt {
    _private: [u8; 0],
}

const SQLITE_DONE: c_int = 101;
const SQLITE_ROW: c_int = 100;
const SQLITE_TRANSIENT: *mut c_void = -1isize as *mut c_void;

struct Db {
    raw: *mut Sqlite3,
}

impl Db {
    fn open(path: &Path) -> io::Result<Self> {
        let c = CString::new(path.to_string_lossy().as_bytes())
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        let mut raw = ptr::null_mut();
        let rc = unsafe { sqlite3_open(c.as_ptr(), &mut raw) };
        if rc != 0 {
            if !raw.is_null() {
                unsafe { sqlite3_close(raw) };
            }
            return Err(io::Error::new(
                io::ErrorKind::Other,
                format!("sqlite open {rc}"),
            ));
        }
        unsafe { sqlite3_busy_timeout(raw, 5000) };
        Ok(Self { raw })
    }

    fn prepare(&self, sql: &str) -> io::Result<Stmt> {
        let c = CString::new(sql).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        let mut raw = ptr::null_mut();
        let rc = unsafe { sqlite3_prepare_v2(self.raw, c.as_ptr(), -1, &mut raw, ptr::null_mut()) };
        if rc != 0 || raw.is_null() {
            return Err(io::Error::new(
                io::ErrorKind::Other,
                format!("sqlite prepare {rc}"),
            ));
        }
        Ok(Stmt { raw })
    }

    fn exec(&self, sql: &str) -> io::Result<()> {
        let c = CString::new(sql).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        let mut err = ptr::null_mut();
        let rc = unsafe { sqlite3_exec(self.raw, c.as_ptr(), None, ptr::null_mut(), &mut err) };
        if rc != 0 {
            let msg = if err.is_null() {
                format!("sqlite {rc}")
            } else {
                let s = unsafe { CStr::from_ptr(err) }
                    .to_string_lossy()
                    .into_owned();
                unsafe { sqlite3_free(err as *mut c_void) };
                s
            };
            return Err(io::Error::new(io::ErrorKind::Other, msg));
        }
        Ok(())
    }
}

impl Drop for Db {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { sqlite3_close(self.raw) };
        }
    }
}

struct Stmt {
    raw: *mut SqliteStmt,
}

impl Stmt {
    fn bind_text(&self, i: c_int, s: &str) -> io::Result<()> {
        let c = CString::new(s).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        let rc = unsafe { sqlite3_bind_text(self.raw, i, c.as_ptr(), -1, SQLITE_TRANSIENT) };
        if rc != 0 {
            Err(io::Error::new(
                io::ErrorKind::Other,
                format!("bind_text {rc}"),
            ))
        } else {
            Ok(())
        }
    }
    fn bind_opt_text(&self, i: c_int, s: Option<&str>) -> io::Result<()> {
        match s {
            Some(s) => self.bind_text(i, s),
            None => self.bind_null(i),
        }
    }
    fn bind_i64(&self, i: c_int, v: i64) -> io::Result<()> {
        let rc = unsafe { sqlite3_bind_int64(self.raw, i, v) };
        if rc != 0 {
            Err(io::Error::new(
                io::ErrorKind::Other,
                format!("bind_i64 {rc}"),
            ))
        } else {
            Ok(())
        }
    }

    fn bind_blob(&self, i: c_int, bytes: &[u8]) -> io::Result<()> {
        let size = c_int::try_from(bytes.len()).map_err(io::Error::other)?;
        let rc = unsafe {
            sqlite3_bind_blob(self.raw, i, bytes.as_ptr().cast(), size, SQLITE_TRANSIENT)
        };
        if rc != 0 {
            return Err(io::Error::other(format!("bind_blob {rc}")));
        }
        Ok(())
    }
    fn bind_f64(&self, i: c_int, v: f64) -> io::Result<()> {
        let rc = unsafe { sqlite3_bind_double(self.raw, i, v) };
        if rc != 0 {
            Err(io::Error::new(
                io::ErrorKind::Other,
                format!("bind_f64 {rc}"),
            ))
        } else {
            Ok(())
        }
    }
    fn bind_null(&self, i: c_int) -> io::Result<()> {
        let rc = unsafe { sqlite3_bind_null(self.raw, i) };
        if rc != 0 {
            Err(io::Error::new(
                io::ErrorKind::Other,
                format!("bind_null {rc}"),
            ))
        } else {
            Ok(())
        }
    }
    fn step_done(&self) -> io::Result<()> {
        let rc = unsafe { sqlite3_step(self.raw) };
        if rc != SQLITE_DONE {
            return Err(io::Error::new(
                io::ErrorKind::Other,
                format!("sqlite step {rc}"),
            ));
        }
        unsafe { sqlite3_reset(self.raw) };
        Ok(())
    }

    fn next_row(&mut self) -> io::Result<bool> {
        match unsafe { sqlite3_step(self.raw) } {
            SQLITE_ROW => Ok(true),
            SQLITE_DONE => Ok(false),
            code => Err(io::Error::other(format!("sqlite read {code}"))),
        }
    }

    fn rewind(&mut self) {
        unsafe { sqlite3_reset(self.raw) };
    }

    fn text(&self, col: c_int) -> io::Result<Option<&str>> {
        let ptr = unsafe { sqlite3_column_text(self.raw, col) };
        if ptr.is_null() {
            return Ok(None);
        }
        unsafe { CStr::from_ptr(ptr.cast()) }
            .to_str()
            .map(Some)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
    }

    fn integer(&self, col: c_int) -> i64 {
        unsafe { sqlite3_column_int64(self.raw, col) }
    }

    fn real(&self, col: c_int) -> f64 {
        unsafe { sqlite3_column_double(self.raw, col) }
    }

    fn blob(&self, col: c_int) -> &[u8] {
        let ptr = unsafe { sqlite3_column_blob(self.raw, col) };
        if ptr.is_null() {
            return &[];
        }
        let len = unsafe { sqlite3_column_bytes(self.raw, col) } as usize;
        unsafe { std::slice::from_raw_parts(ptr.cast(), len) }
    }
}

impl Drop for Stmt {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { sqlite3_finalize(self.raw) };
        }
    }
}

/// Only missing columns are altered; every other migration error is propagated.
fn migrate(db: &Db) -> io::Result<()> {
    let version = query(db, "PRAGMA user_version")?[0][0]
        .parse::<u32>()
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    if version > 1 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unsupported SQLite schema version",
        ));
    }
    db.exec("BEGIN IMMEDIATE")?;
    let transaction = Transaction(db);
    db.exec("CREATE TABLE IF NOT EXISTS centers(schema TEXT PRIMARY KEY, core TEXT, valence REAL, weight REAL, hub_id TEXT, axiom_id TEXT); CREATE TABLE IF NOT EXISTS operations(trace_id TEXT, kind TEXT, at INTEGER, confidence REAL, origin TEXT, center TEXT, before TEXT, after TEXT, source_traces TEXT, source_axioms TEXT);")?;
    for (table, column, kind) in [
        ("traces", "personal", "TEXT"),
        ("traces", "core", "TEXT"),
        ("traces", "anchor", "REAL"),
        ("traces", "detach_strikes", "INTEGER"),
        ("traces", "attribution", "TEXT"),
        ("traces", "self_congruence", "REAL"),
        ("traces", "confidence", "REAL"),
        ("traces", "suppressed", "INTEGER"),
        ("axioms", "layer", "TEXT"),
        ("archives", "released_from", "TEXT"),
        ("archives", "released_at", "INTEGER"),
        ("archives", "core", "TEXT"),
        ("traces", "observation_id", "TEXT"),
        ("traces", "semantic_claim", "TEXT"),
        ("traces", "semantic_entities", "TEXT"),
        ("traces", "semantic_actions", "TEXT"),
        ("traces", "semantic_polarity", "REAL"),
        ("traces", "semantic_confidence", "REAL"),
        ("traces", "reality_claim", "TEXT"),
        ("traces", "source_passages", "TEXT"),
        ("traces", "source", "TEXT"),
        ("traces", "reality_verifiable", "INTEGER"),
        ("traces", "stake_kind", "TEXT"),
        ("traces", "bearer", "TEXT"),
        ("traces", "loss_kind", "TEXT"),
        ("traces", "stake_mark", "TEXT"),
        ("traces", "absence", "TEXT"),
        ("axioms", "stake_kind", "TEXT"),
        ("axioms", "bearer", "TEXT"),
        ("axioms", "loss_kind", "TEXT"),
        ("axioms", "stake_mark", "TEXT"),
        ("traces", "interpretation_statement", "TEXT"),
        ("traces", "interpretation_valence", "REAL"),
        ("traces", "interpretation_confidence", "REAL"),
    ] {
        let columns = query(db, &format!("PRAGMA table_info({table})"))?;
        if columns.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("missing table {table}"),
            ));
        }
        if !columns
            .iter()
            .any(|row| row.get(1).map(String::as_str) == Some(column))
        {
            db.exec(&format!("ALTER TABLE {table} ADD COLUMN {column} {kind}"))?;
        }
    }
    if version == 0 {
        db.exec("PRAGMA user_version=1")?;
    }
    db.exec("COMMIT")?;
    drop(transaction);
    Ok(())
}
/// Roll back on any early return, including failed COMMIT. Harmless after success.
struct Transaction<'a>(&'a Db);
impl Drop for Transaction<'_> {
    fn drop(&mut self) {
        let _ = self.0.exec("ROLLBACK");
    }
}

/// A cursor is valid only for this exact map generation and database commit.
// A failed write never advances it; a different writer/path forces a full sync.
pub(crate) struct SaveCursor {
    path: std::path::PathBuf,
    token: String,
    generations: [u64; 7],
    archive_high_water: u64,
}

use crate::core::tracked::{Changes, TrackedMap};

fn revisions(store: &MemoryStore) -> [u64; 7] {
    [
        store.archives.generation(),
        store.traces.generation(),
        store.axioms.generation(),
        store.centers.generation(),
        store.edges.generation(),
        store.creative.ideas.generation(),
        store.creative.trials.generation(),
    ]
}

fn changed_records<'a, V>(
    book: &'a TrackedMap<V>,
    changes: &'a Changes,
) -> Vec<(&'a String, &'a V)> {
    match changes {
        Changes::All => book.iter().collect(),
        Changes::Keys(keys) => keys
            .iter()
            .filter_map(|id| book.get_key_value(id))
            .collect(),
    }
}

/// Children keep their existing order and multiplicity: replace only the
/// children of changed parents, rather than inventing a uniqueness constraint.
fn delete_changed(db: &Db, changes: &Changes, tables: &[(&str, &str)]) -> io::Result<()> {
    for (table, key) in tables {
        match changes {
            Changes::All => db.exec(&format!("DELETE FROM {table}"))?,
            Changes::Keys(ids) if !ids.is_empty() => {
                let stmt = db.prepare(&format!("DELETE FROM {table} WHERE {key}=?1"))?;
                for id in ids {
                    stmt.bind_text(1, id)?;
                    stmt.step_done()?;
                }
            }
            Changes::Keys(_) => {}
        }
    }
    Ok(())
}

pub fn save(
    path: &Path,
    profile: &EntityProfile,
    mood: &Mood,
    store: &MemoryStore,
    clock_jump: u64,
    clock_scale: u32,
    clock_detached: bool,
    clock_origin: u64,
    cut: &crate::core::model::OrganCut,
) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    if let Some(source) = &store.page_source {
        if !path.is_file() || path.canonicalize()? != source.path {
            return Err(io::Error::other(
                "paged save requires the original database path",
            ));
        }
    }
    let mut state = store
        .sqlite_state
        .lock()
        .map_err(|_| io::Error::other("save cursor poisoned"))?;
    let db = Db::open(path)?;
    let version = query(&db, "PRAGMA user_version")?[0][0]
        .parse::<u32>()
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    if version > 1 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unsupported SQLite schema version",
        ));
    }
    db.exec("PRAGMA synchronous=FULL")?;
    db.exec(
        "CREATE TABLE IF NOT EXISTS meta(k TEXT PRIMARY KEY, v TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS archives(id TEXT PRIMARY KEY, created INTEGER, source TEXT, verbatim TEXT, released_from TEXT, released_at INTEGER, core TEXT);
         CREATE TABLE IF NOT EXISTS traces(
           id TEXT PRIMARY KEY, gist TEXT, core TEXT, valence REAL, arousal REAL, disgust REAL,
           self_relevance REAL, schema TEXT, channel TEXT, archive_id TEXT,
           created INTEGER, last_recalled INTEGER, last_consolidated INTEGER,
           fidelity REAL, permanence REAL, rehearsals INTEGER, access REAL,
           status TEXT, salience REAL, embedding TEXT, anchor REAL, detach_strikes INTEGER,
           attribution TEXT, self_congruence REAL, confidence REAL, suppressed INTEGER);
         CREATE TABLE IF NOT EXISTS cues(trace_id TEXT, cue TEXT);
         CREATE TABLE IF NOT EXISTS drifts(
           trace_id TEXT, kind TEXT, at INTEGER, note TEXT,
           fidelity_delta REAL, valence_delta REAL, disgust_delta REAL);
         CREATE TABLE IF NOT EXISTS axioms(
           id TEXT PRIMARY KEY, statement TEXT, valence REAL, strength REAL,
           created INTEGER, superseded_by TEXT, schema TEXT, layer TEXT);
         CREATE TABLE IF NOT EXISTS axiom_support(axiom_id TEXT, trace_id TEXT);
         CREATE TABLE IF NOT EXISTS edges(a TEXT, b TEXT);
         CREATE TABLE IF NOT EXISTS centers(
           schema TEXT PRIMARY KEY, core TEXT, valence REAL, weight REAL,
           hub_id TEXT, axiom_id TEXT);",
    )?;
    migrate(&db)?;
    db.exec("BEGIN IMMEDIATE;")?;
    let _transaction = Transaction(&db);
    sleep::ensure_tables(&db)?;
    // Index child ownership for incremental deletes. Existing schema/data remain compatible.
    db.exec(
        "CREATE INDEX IF NOT EXISTS selmem_cues_parent ON cues(trace_id);
        CREATE INDEX IF NOT EXISTS selmem_drifts_parent ON drifts(trace_id);
        CREATE INDEX IF NOT EXISTS selmem_operations_parent ON operations(trace_id);
        CREATE INDEX IF NOT EXISTS selmem_support_parent ON axiom_support(axiom_id);
        CREATE INDEX IF NOT EXISTS selmem_edges_parent ON edges(a);",
    )?;
    if let Some(source) = &store.page_source {
        if path.canonicalize()? != source.path {
            return Err(io::Error::other(
                "paged save requires the original database path",
            ));
        }
        source.check(&db)?;
    }
    let previous = query(&db, "SELECT v FROM meta WHERE k='_selmem_generation'")?;
    let token = query(&db, "SELECT lower(hex(randomblob(16)))")?[0][0].clone();
    let archive_high_water = store
        .archives
        .resident()
        .filter_map(|(id, _)| crate::persist::id_sequence(id))
        .max()
        .unwrap_or(0)
        .max(
            store
                .page_source
                .as_ref()
                .map_or(0, |source| source.archive_high_water()),
        );
    let generations = revisions(store);
    let valid = state.as_ref().filter(|cursor| {
        cursor.path.as_path() == path
            && previous.first().and_then(|row| row.first()) == Some(&cursor.token)
    });
    let changes = [
        store.archives.pending_save(),
        store.traces.pending_save(),
        store.axioms.pending_save(),
        store.centers.pending_save(),
        store.edges.pending_save(),
        store.creative.ideas.pending_save(),
        store.creative.trials.pending_save(),
    ];
    let changes: Vec<_> = changes
        .into_iter()
        .enumerate()
        .map(|(i, change)| {
            if valid.is_some_and(|cursor| cursor.generations[i] == generations[i]) {
                change
            } else {
                Changes::All
            }
        })
        .collect();
    if matches!(&changes[0], Changes::All) && store.archives.has_pages() {
        for _ in store.archives.values() {}
    }
    if matches!(&changes[1], Changes::All) && store.traces.has_pages() {
        for _ in store.traces.values() {}
    }
    // Derived membership and dirty flags are journaled before the trace rows.
    // On failure neither the cursor nor the family write journal is advanced.
    store.sync_family_catalog();
    let catalog = store.family_catalog.lock().unwrap();
    let full = valid.is_none();
    sleep::save_catalog(&db, catalog.as_ref(), full)?;
    sleep::save_progress(&db, store.sleep_progress.as_ref(), full)?;
    db.exec("CREATE TABLE IF NOT EXISTS creative_hypotheses(id TEXT PRIMARY KEY, payload TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS creative_trials(id TEXT PRIMARY KEY, payload TEXT NOT NULL);")?;
    delete_changed(&db, &changes[5], &[("creative_hypotheses", "id")])?;
    delete_changed(&db, &changes[6], &[("creative_trials", "id")])?;
    let idea = db.prepare("INSERT INTO creative_hypotheses VALUES (?1,?2)")?;
    for (id, value) in changed_records(&store.creative.ideas, &changes[5]) {
        idea.bind_text(1, id)?;
        idea.bind_text(2, &value.encode())?;
        idea.step_done()?;
    }
    let trial = db.prepare("INSERT INTO creative_trials VALUES (?1,?2)")?;
    for (id, value) in changed_records(&store.creative.trials, &changes[6]) {
        trial.bind_text(1, id)?;
        trial.bind_text(2, value)?;
        trial.step_done()?;
    }
    delete_changed(&db, &changes[0], &[("archives", "id")])?;
    delete_changed(
        &db,
        &changes[1],
        &[
            ("cues", "trace_id"),
            ("drifts", "trace_id"),
            ("operations", "trace_id"),
            ("traces", "id"),
        ],
    )?;
    delete_changed(
        &db,
        &changes[2],
        &[("axiom_support", "axiom_id"), ("axioms", "id")],
    )?;
    delete_changed(&db, &changes[3], &[("centers", "schema")])?;
    // The undirected edge is persisted only by its canonical lower endpoint.
    delete_changed(&db, &changes[4], &[("edges", "a")])?;

    {
        let st = db.prepare(
            "INSERT INTO meta(k,v) VALUES (?1,?2)
             ON CONFLICT(k) DO UPDATE SET v=excluded.v WHERE meta.v IS NOT excluded.v",
        )?;
        let deep = store
            .last_deep_at
            .map(|ts| ts.to_string())
            .unwrap_or_else(|| "-".into());
        for (k, v) in [
            ("_selmem_generation", token.as_str()),
            (
                "_selmem_archive_ids",
                &format!("{token}:{archive_high_water}"),
            ),
            (
                "sleep_progress",
                &store
                    .sleep_progress
                    .as_ref()
                    .map(|p| p.header())
                    .unwrap_or_default(),
            ),
            ("family_catalog", &sleep::catalog_header(catalog.as_ref())),
            (
                "rewrite_cursor",
                store.rewrite_cursor.as_deref().unwrap_or(""),
            ),
            (
                "embedding_space",
                store.embedding_space.as_deref().unwrap_or(""),
            ),
            ("name", profile.name.as_str()),
            ("params", &profile_params_line(profile)),
            (
                "mood",
                &format!("{} {} {}", mood.valence, mood.arousal, mood.disgust),
            ),
            ("last_deep", deep.as_str()),
            ("merges_refused", &store.merges_refused.to_string()),
            ("pending", &store.pending_night.join("\t")),
            ("normative", &store.normative.pack()),
            ("creative_dynamics", &store.creative.header()),
            ("associations", &store.associations.encode()),
            ("observation_evidence", &store.observation_evidence.encode()),
            (
                "clock",
                &format!(
                    "{clock_jump} {clock_scale} {} {clock_origin}",
                    if clock_detached { 1 } else { 0 }
                ),
            ),
            (
                "cut",
                &format!(
                    "{} {} {} {} {} {} {} {} {}",
                    if cut.reconsolidate { 1 } else { 0 },
                    if cut.ground { 1 } else { 0 },
                    if cut.ladder { 1 } else { 0 },
                    if cut.reconstruct { 1 } else { 0 },
                    if cut.util_to_strength { 1 } else { 0 },
                    if cut.merge_support_veto { 1 } else { 0 },
                    if cut.support_signal { 1 } else { 0 },
                    if cut.schema_prototype { 1 } else { 0 },
                    if cut.self_cues { 1 } else { 0 },
                ),
            ),
            (
                "measures",
                &store
                    .measures
                    .iter()
                    .map(|(id, label)| format!("{id} {label}"))
                    .collect::<Vec<_>>()
                    .join("\t"),
            ),
        ] {
            st.bind_text(1, k)?;
            st.bind_text(2, v)?;
            st.step_done()?;
        }
    }
    {
        let st = db.prepare(
            "INSERT INTO archives(id,created,source,verbatim,released_from,released_at,core) VALUES (?1,?2,?3,?4,?5,?6,?7)",
        )?;
        for (_, a) in changed_records(&store.archives, &changes[0]) {
            st.bind_text(1, &a.id)?;
            st.bind_i64(2, a.created_at as i64)?;
            st.bind_text(3, &a.source)?;
            st.bind_text(4, &a.verbatim)?;
            st.bind_text(5, a.released_from.as_deref().unwrap_or(""))?;
            match a.released_at {
                Some(ts) => st.bind_i64(6, ts as i64)?,
                None => st.bind_null(6)?,
            }
            st.bind_text(7, &a.core)?;
            st.step_done()?;
        }
    }
    let q_tr = db.prepare(
        "INSERT INTO traces(id,gist,core,valence,arousal,disgust,self_relevance,schema,channel,archive_id,created,last_recalled,last_consolidated,fidelity,permanence,rehearsals,access,status,salience,embedding,anchor,detach_strikes,attribution,self_congruence,confidence,suppressed,observation_id,semantic_claim,semantic_entities,semantic_actions,semantic_polarity,semantic_confidence,reality_claim,reality_verifiable,source,stake_kind,bearer,loss_kind,stake_mark,absence,interpretation_statement,interpretation_valence,interpretation_confidence,personal,source_passages)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28,?29,?30,?31,?32,?33,?34,?35,?36,?37,?38,?39,?40,?41,?42,?43,?44,?45)",
    )?;
    let q_cue = db.prepare("INSERT INTO cues(trace_id,cue) VALUES (?1,?2)")?;
    let q_dr = db.prepare(
        "INSERT INTO drifts(trace_id,kind,at,note,fidelity_delta,valence_delta,disgust_delta) VALUES (?1,?2,?3,?4,?5,?6,?7)",
    )?;
    for (_, t) in changed_records(&store.traces, &changes[1]) {
        q_tr.bind_text(1, &t.id)?;
        q_tr.bind_text(2, &t.gist)?;
        q_tr.bind_text(3, &t.core)?;
        q_tr.bind_f64(4, t.valence.clamp(-1.0, 1.0) as f64)?;
        q_tr.bind_f64(5, t.arousal.clamp(0.0, 1.0) as f64)?;
        q_tr.bind_f64(6, t.disgust.clamp(0.0, 1.0) as f64)?;
        q_tr.bind_f64(7, t.self_relevance.clamp(0.0, 1.0) as f64)?;
        q_tr.bind_opt_text(8, t.schema.as_deref())?;
        q_tr.bind_text(9, channel_token(t.channel))?;
        q_tr.bind_opt_text(10, t.archive_id.as_deref())?;
        q_tr.bind_i64(11, t.created_at as i64)?;
        match t.last_recalled_at {
            Some(v) => q_tr.bind_i64(12, v as i64)?,
            None => q_tr.bind_null(12)?,
        }
        match t.last_consolidated_at {
            Some(v) => q_tr.bind_i64(13, v as i64)?,
            None => q_tr.bind_null(13)?,
        }
        q_tr.bind_f64(14, t.fidelity.clamp(0.0, 1.0) as f64)?;
        q_tr.bind_f64(15, t.permanence.clamp(0.0, 1.0) as f64)?;
        q_tr.bind_i64(16, t.rehearsals as i64)?;
        q_tr.bind_f64(17, t.access.clamp(0.0, 1.0) as f64)?;
        q_tr.bind_text(18, status_token(t.status))?;
        q_tr.bind_f64(19, t.salience_at_encode as f64)?;
        q_tr.bind_text(20, &pack_emb(&t.embedding))?;
        q_tr.bind_f64(21, t.anchor.clamp(0.0, 1.0) as f64)?;
        q_tr.bind_i64(22, t.detach_strikes as i64)?;
        q_tr.bind_text(23, t.attribution.token())?;
        q_tr.bind_f64(24, t.self_congruence.clamp(0.0, 1.0) as f64)?;
        q_tr.bind_f64(25, t.confidence.clamp(0.0, 1.0) as f64)?;
        q_tr.bind_i64(26, if t.suppressed { 1 } else { 0 })?;
        q_tr.bind_opt_text(27, t.observation_id.as_deref())?;
        q_tr.bind_text(28, &t.semantic.claim)?;
        q_tr.bind_text(29, &t.semantic.entities.join("\t"))?;
        q_tr.bind_text(30, &t.semantic.actions.join("\t"))?;
        q_tr.bind_f64(31, t.semantic.polarity as f64)?;
        q_tr.bind_f64(32, t.semantic.confidence as f64)?;
        q_tr.bind_text(33, &t.reality.claim)?;
        q_tr.bind_i64(34, if t.reality.verifiable { 1 } else { 0 })?;
        q_tr.bind_text(35, &t.source)?;
        q_tr.bind_text(36, t.stake_kind.token())?;
        q_tr.bind_text(37, t.bearer.token())?;
        q_tr.bind_text(38, t.loss_kind.token())?;
        q_tr.bind_text(39, &t.stake_mark)?;
        q_tr.bind_text(40, t.absence.map(|a| a.token()).unwrap_or("-"))?;
        q_tr.bind_text(41, &t.interpretation.statement)?;
        q_tr.bind_f64(42, t.interpretation.valence as f64)?;
        q_tr.bind_f64(43, t.interpretation.confidence as f64)?;
        q_tr.bind_text(44, &t.personal.pack())?;
        q_tr.bind_text(45, &t.reality.passages.pack())?;
        q_tr.step_done()?;
        for c in &t.cues {
            q_cue.bind_text(1, &t.id)?;
            q_cue.bind_text(2, c)?;
            q_cue.step_done()?;
        }
        for d in &t.drifts {
            q_dr.bind_text(1, &t.id)?;
            q_dr.bind_text(2, drift_token(d.kind))?;
            q_dr.bind_i64(3, d.at as i64)?;
            q_dr.bind_text(4, &d.note)?;
            q_dr.bind_f64(5, d.fidelity_delta as f64)?;
            q_dr.bind_f64(6, d.valence_delta as f64)?;
            q_dr.bind_f64(7, d.disgust_delta as f64)?;
            q_dr.step_done()?;
        }
        let q_op = db.prepare(
            "INSERT INTO operations(trace_id,kind,at,confidence,origin,center,before,after,source_traces,source_axioms) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
        )?;
        for op in &t.operations {
            q_op.bind_text(1, &t.id)?;
            q_op.bind_text(2, &op.kind)?;
            q_op.bind_i64(3, op.at as i64)?;
            q_op.bind_f64(4, op.confidence as f64)?;
            q_op.bind_text(5, op.origin.token())?;
            q_op.bind_opt_text(6, op.source_center.as_deref())?;
            q_op.bind_text(7, &op.before)?;
            q_op.bind_text(8, &op.after)?;
            q_op.bind_text(9, &op.source_trace_ids.join("\t"))?;
            q_op.bind_text(10, &op.source_axiom_ids.join("\t"))?;
            q_op.step_done()?;
        }
    }
    let q_ax = db.prepare(
        "INSERT INTO axioms(id,statement,valence,strength,created,superseded_by,schema,layer,stake_kind,bearer,loss_kind,stake_mark) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
    )?;
    let q_sup = db.prepare("INSERT INTO axiom_support(axiom_id,trace_id) VALUES (?1,?2)")?;
    for (_, a) in changed_records(&store.axioms, &changes[2]) {
        q_ax.bind_text(1, &a.id)?;
        q_ax.bind_text(2, &a.statement)?;
        q_ax.bind_f64(3, a.valence as f64)?;
        q_ax.bind_f64(4, a.strength as f64)?;
        q_ax.bind_i64(5, a.created_at as i64)?;
        q_ax.bind_opt_text(6, a.superseded_by.as_deref())?;
        q_ax.bind_opt_text(7, a.schema.as_deref())?;
        q_ax.bind_text(8, layer_token(a.layer))?;
        q_ax.bind_text(9, a.stake_kind.token())?;
        q_ax.bind_text(10, a.bearer.token())?;
        q_ax.bind_text(11, a.loss_kind.token())?;
        q_ax.bind_text(12, &a.stake_mark)?;
        q_ax.step_done()?;
        for tid in &a.support_trace_ids {
            q_sup.bind_text(1, &a.id)?;
            q_sup.bind_text(2, tid)?;
            q_sup.step_done()?;
        }
    }
    let q_c = db.prepare(
        "INSERT INTO centers(schema,core,valence,weight,hub_id,axiom_id) VALUES (?1,?2,?3,?4,?5,?6)",
    )?;
    for (_, c) in changed_records(&store.centers, &changes[3]) {
        q_c.bind_text(1, &c.schema)?;
        q_c.bind_text(2, &c.core)?;
        q_c.bind_f64(3, c.valence as f64)?;
        q_c.bind_f64(4, c.weight as f64)?;
        q_c.bind_opt_text(5, c.hub_id.as_deref())?;
        q_c.bind_opt_text(6, c.axiom_id.as_deref())?;
        q_c.step_done()?;
    }
    let q_ed = db.prepare("INSERT INTO edges(a,b) VALUES (?1,?2)")?;
    for (src, dsts) in changed_records(&store.edges, &changes[4]) {
        for dst in dsts {
            if src < dst {
                q_ed.bind_text(1, src)?;
                q_ed.bind_text(2, dst)?;
                q_ed.step_done()?;
            }
        }
    }
    let mut recall_slots = None;
    if let Some(previous) = previous.first().and_then(|row| row.first()) {
        if recall::current(&db, previous)? {
            recall_slots = Some(recall::update(&db, &store.traces, &changes[1], &token)?);
        }
    }
    // Keep an in-process reader's slot mapping and generation check coherent
    // with the newly committed index.
    let mut recall_index = store
        .page_source
        .as_ref()
        .map(|_| store.index.lock().unwrap());
    db.exec("COMMIT;")?;
    if let Some(progress) = &store.sleep_progress {
        progress.saved();
    }
    if let Some(catalog) = catalog.as_ref() {
        catalog.records.saved();
        catalog.dirty.saved();
    }
    drop(catalog);
    store.archives.saved();
    store.traces.saved();
    store.axioms.saved();
    store.centers.saved();
    store.edges.saved();
    store.creative.ideas.saved();
    store.creative.trials.saved();
    if let Some(source) = &store.page_source {
        let mut state = source.state.lock().unwrap();
        state.token.clone_from(&token);
        state.archive_high_water = archive_high_water;
        // A plain save can commit several deltas before the next checkpoint.
        state.traces_to_page.merge(&changes[1]);
    }
    if let (Some(index), Some(slots)) = (recall_index.as_mut(), recall_slots) {
        index.apply_committed_slots(slots);
    }
    *state = Some(SaveCursor {
        path: path.to_path_buf(),
        token,
        generations,
        archive_high_water,
    });
    Ok(())
}

struct Rows {
    cells: Vec<Vec<String>>,
}

unsafe extern "C" fn collect_cb(
    arg: *mut c_void,
    n: c_int,
    vals: *mut *mut c_char,
    _cols: *mut *mut c_char,
) -> c_int {
    let rows = &mut *(arg as *mut Rows);
    let mut rec = Vec::with_capacity(n as usize);
    for i in 0..n {
        let p = *vals.add(i as usize);
        if p.is_null() {
            rec.push(String::new());
        } else {
            rec.push(CStr::from_ptr(p).to_string_lossy().into_owned());
        }
    }
    rows.cells.push(rec);
    0
}

fn query(db: &Db, sql: &str) -> io::Result<Vec<Vec<String>>> {
    let c = CString::new(sql).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let mut rows = Rows { cells: Vec::new() };
    let mut err = ptr::null_mut();
    let rc = unsafe {
        sqlite3_exec(
            db.raw,
            c.as_ptr(),
            Some(collect_cb),
            &mut rows as *mut Rows as *mut c_void,
            &mut err,
        )
    };
    if rc != 0 {
        let msg = if err.is_null() {
            format!("sqlite query {rc}")
        } else {
            let s = unsafe { CStr::from_ptr(err) }
                .to_string_lossy()
                .into_owned();
            unsafe { sqlite3_free(err as *mut c_void) };
            s
        };
        return Err(io::Error::new(io::ErrorKind::Other, msg));
    }
    Ok(rows.cells)
}

pub fn load(path: &Path) -> io::Result<Snapshot> {
    load_impl(path, false)
}
pub fn load_paged(path: &Path) -> io::Result<Snapshot> {
    load_impl(path, true)
}
fn load_impl(path: &Path, paged: bool) -> io::Result<Snapshot> {
    let db = Db::open(path)?;
    migrate(&db)?;
    if paged {
        recall::ensure(&db)?;
        archives::ensure_indexes(&db)?;
    }
    db.exec("BEGIN")?;
    let meta = query(&db, "SELECT k,v FROM meta")?;
    let source = if paged {
        let token = meta
            .iter()
            .find(|r| r[0] == "_selmem_generation")
            .map(|r| r[1].clone())
            .ok_or_else(|| io::Error::other("open and save legacy database before paging"))?;
        let archive_high_water = archives::high_water(&db, &token)?;
        Some(Arc::new(PageSource::new(
            path.canonicalize()?,
            token,
            archive_high_water,
        )))
    } else {
        None
    };
    let mut sleep_progress = None;
    let mut family_catalog = None;
    let mut rewrite_cursor = None;
    let mut embedding_space = None;
    let mut name = String::new();
    let mut params_s = String::new();
    let mut mood_s = String::new();
    let mut last_deep_s = String::new();
    let mut refused_s = String::new();
    let mut pending_s = String::new();
    let mut clock_s = String::new();
    let mut creative_s = String::new();
    let mut associations_s = String::new();
    let mut normative_s = String::new();
    let mut observation_evidence_s = String::new();
    let mut cut_s = String::new();
    let mut measures_s = String::new();
    for row in meta {
        if row.len() < 2 {
            continue;
        }
        match row[0].as_str() {
            "sleep_progress" => sleep_progress = sleep::load_progress(&db, &row[1])?,
            "family_catalog" => family_catalog = sleep::load_catalog(&db, &row[1])?,
            "rewrite_cursor" => rewrite_cursor = empty_none(&row[1]),
            "embedding_space" => embedding_space = empty_none(&row[1]),
            "name" => name = row[1].clone(),
            "params" => params_s = row[1].clone(),
            "mood" => mood_s = row[1].clone(),
            "last_deep" => last_deep_s = row[1].clone(),
            "merges_refused" => refused_s = row[1].clone(),
            "pending" => pending_s = row[1].clone(),
            "clock" => clock_s = row[1].clone(),
            "normative" => normative_s = row[1].clone(),
            "creative_dynamics" => creative_s = row[1].clone(),
            "associations" => associations_s = row[1].clone(),
            "observation_evidence" => observation_evidence_s = row[1].clone(),
            "cut" => cut_s = row[1].clone(),
            "measures" => measures_s = row[1].clone(),
            _ => {}
        }
    }
    let profile = parse_profile(&name, &params_s)?;
    let mood = parse_mood(&mood_s)?;
    let mut store = MemoryStore::new();
    // An unmarked legacy book retains its original behavior.
    store
        .creative
        .configure(crate::MemoryProfile::Minimal, Default::default());
    if !creative_s.is_empty() {
        for row in query(
            &db,
            &format!(
                "SELECT id,payload FROM creative_hypotheses LIMIT {}",
                crate::core::creative::MAX_IDEAS + 1
            ),
        )? {
            let h = crate::CreativeHypothesis::decode(&row[1])?;
            if h.key() != row[0] {
                return Err(crate::dream::incremental::invalid());
            }
            store.creative.ideas.insert(row[0].clone(), h);
        }
        for row in query(
            &db,
            &format!(
                "SELECT id,payload FROM creative_trials LIMIT {}",
                crate::core::creative::MAX_TRIALS + 1
            ),
        )? {
            store.creative.trials.insert(row[0].clone(), row[1].clone());
        }
        store.creative.restore(&creative_s)?;
    }
    store.embedding_space = embedding_space;
    if sleep_progress.as_ref().is_some_and(|p| p.scheduled) && family_catalog.is_none() {
        return Err(crate::dream::incremental::invalid());
    }
    store.sleep_progress = sleep_progress;
    *store.family_catalog.get_mut().unwrap() = family_catalog;
    store.rewrite_cursor = rewrite_cursor;
    if !normative_s.is_empty() {
        store.normative = crate::normative::NormativeMemory::unpack(&normative_s)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    }
    if !observation_evidence_s.is_empty() {
        store.observation_evidence =
            crate::core::evidence::ObservationEvidence::decode(&observation_evidence_s)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    }
    if !associations_s.is_empty() {
        store.associations = crate::core::association::AssociationGraph::decode(&associations_s)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    }
    if !last_deep_s.is_empty() && last_deep_s != "-" {
        store.last_deep_at = last_deep_s.parse().ok();
    }
    if !refused_s.is_empty() {
        store.merges_refused = refused_s.parse().unwrap_or(0);
    }
    if !pending_s.is_empty() {
        store.pending_night = pending_s
            .split('\t')
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .collect();
    }
    if !measures_s.is_empty() {
        for row in measures_s.split('\t') {
            let mut p = row.split_whitespace();
            if let (Some(id), Some(label)) = (p.next(), p.next()) {
                store.measures.push((id.to_string(), label.to_string()));
            }
        }
    }

    if let Some(source) = &source {
        let tl = trace_loader(source.clone(), false);
        let projection = trace_loader(source.clone(), true);
        store.archives.set_disk_records(
            archives::count(&db)?,
            Arc::new(archives::ArchiveRows(source.clone())),
        );
        store
            .traces
            .set_batch_loader(trace_batch_loader(source.clone()));
        let mut headers = db.prepare(
            "SELECT id,status,archive_id,created,last_consolidated,schema,
                    substr(personal,1,20),suppressed,observation_id,attribution
             FROM traces WHERE status IN ('cold','myth','latent')",
        )?;
        while headers.next_row()? {
            let field = |column| -> io::Result<&str> { Ok(headers.text(column)?.unwrap_or("")) };
            let personal = field(6)?;
            let header = PageHeader {
                status: Some(parse_st(field(1)?)),
                archive_id: empty_none(field(2)?),
                created: field(3)?.parse().unwrap_or(0),
                consolidated: parse_opt_u64(field(4)?),
                schema: empty_none(field(5)?),
                proposition: !personal.is_empty()
                    && !personal
                        .get(3..)
                        .is_some_and(|s| s.starts_with("7:episode")),
                suppressed: Some(field(7)? == "1"),
                observation_id: empty_none(field(8)?),
                attribution: match field(9)? {
                    raw @ ("internal" | "external" | "none") => Some(Attribution::parse(raw)),
                    _ => None,
                },
            };
            store.traces.add_page(
                field(0)?.to_owned(),
                header,
                tl.clone(),
                Some(projection.clone()),
            );
        }
        let hot = "status NOT IN ('cold','myth','latent') OR status IS NULL";
        load_traces(
            &db,
            &mut store,
            &format!("WHERE {hot}"),
            &format!("WHERE trace_id IN (SELECT id FROM traces WHERE {hot})"),
            false,
        )?;
    } else {
        load_archives(&db, &mut store, "")?;
        load_traces(&db, &mut store, "", "", false)?;
    }
    let mut legacy_axioms = std::collections::HashSet::new();
    for row in query(
        &db,
        "SELECT id,statement,valence,strength,created,superseded_by,schema,layer,stake_kind,bearer,loss_kind,stake_mark FROM axioms",
    )? {
        if row.len() < 6 {
            continue;
        }
        let mut a = assemble_axiom(
            row[0].clone(),
            row[1].clone(),
            row[2].parse().unwrap_or(0.0),
            row[3].parse().unwrap_or(0.0),
            row[4].parse().unwrap_or(0),
            empty_none(&row[5]),
            row.get(6).and_then(|s| empty_none(s)),
            parse_layer_token(row.get(7).map(|s| s.as_str()).unwrap_or("belief")),
            Vec::new(),
        );
        if row[8].is_empty(){legacy_axioms.insert(a.id.clone());}
        a.stake_kind=crate::core::model::StakeKind::parse(&row[8]);
        a.bearer=if row[9].is_empty(){crate::core::model::Bearer::World}else{crate::core::model::Bearer::parse(&row[9])};
        a.loss_kind=crate::core::model::LossKind::parse(&row[10]);
        a.stake_mark=row[11].clone();
        store.axioms.insert(a.id.clone(), a);
    }
    for row in query(&db, "SELECT axiom_id,trace_id FROM axiom_support")? {
        if row.len() < 2 {
            continue;
        }
        if let Some(a) = store.axioms.get_mut(&row[0]) {
            a.support_trace_ids.push(row[1].clone());
        }
    }
    for a in store.axioms.values_mut() {
        if legacy_axioms.contains(&a.id) {
            crate::persist::snapshot::recover_legacy_axiom_context(a, &store.traces);
        }
    }
    for row in query(
        &db,
        "SELECT schema,core,valence,weight,hub_id,axiom_id FROM centers",
    )? {
        if row.len() < 4 {
            continue;
        }
        let c = SchemaCenter {
            schema: row[0].clone(),
            core: row[1].clone(),
            valence: row[2].parse().unwrap_or(0.0),
            weight: row[3].parse().unwrap_or(0.0),
            hub_id: row.get(4).and_then(|s| empty_none(s)),
            axiom_id: row.get(5).and_then(|s| empty_none(s)),
        };
        if !c.schema.is_empty() {
            store.centers.insert(c.schema.clone(), c);
        }
    }
    for row in query(&db, "SELECT a,b FROM edges")? {
        if row.len() < 2 {
            continue;
        }
        store.link(&row[0], &row[1]);
    }

    if let Some(source) = source {
        store.archives.saved();
        store.traces.saved();
        store.centers.saved();
        store.edges.saved();
        store.creative.ideas.saved();
        store.creative.trials.saved();
        if legacy_axioms.is_empty() {
            store.axioms.saved();
        }
        let state = source.state.lock().unwrap();
        *store.sqlite_state.lock().unwrap() = Some(SaveCursor {
            path: path.to_path_buf(),
            token: state.token.clone(),
            generations: revisions(&store),
            archive_high_water: state.archive_high_water,
        });
        drop(state);
        store.page_source = Some(source);
        archives::visit_orphans(&db, |id| store.archives.discard_disk_record(id))?;
    } else {
        crate::persist::prune_orphaned_archives(&mut store);
    }
    crate::persist::bump_id_counter(&store);
    Ok(Snapshot {
        profile,
        mood,
        store,
        clock_jump: clock_s
            .split_whitespace()
            .nth(0)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0),
        clock_scale: clock_s
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(24),
        clock_detached: clock_s.split_whitespace().nth(2) == Some("1"),
        clock_origin: clock_s
            .split_whitespace()
            .nth(3)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0),
        cut: {
            let p: Vec<&str> = cut_s.split_whitespace().collect();
            let mut cut = crate::core::model::OrganCut::full();
            if p.len() >= 6 {
                cut.reconsolidate = p[0] == "1";
                cut.ground = p[1] == "1";
                cut.ladder = p[2] == "1";
                cut.reconstruct = p[3] == "1";
                cut.util_to_strength = p[4] == "1";
                cut.merge_support_veto = p[5] == "1";
                if let Some(v) = p.get(6) {
                    cut.support_signal = *v == "1";
                }
                if let Some(v) = p.get(7) {
                    cut.schema_prototype = *v == "1";
                }
                if let Some(v) = p.get(8) {
                    cut.self_cues = *v == "1";
                }
            }
            cut
        },
    })
}

fn load_archives(db: &Db, store: &mut MemoryStore, filter: &str) -> io::Result<()> {
    for row in query(
        db,
        &format!("SELECT id,created,source,verbatim,released_from,released_at,core FROM archives {filter}"),
    )? {
        if row.len() < 4 {
            continue;
        }
        let mut a = assemble_archive(
            row[0].clone(),
            row[1].parse().unwrap_or(0),
            row[2].clone(),
            row[3].clone(),
        );
        if row.len() >= 7 {
            if !row[4].is_empty() {
                a.released_from = Some(row[4].clone());
            }
            if !row[5].is_empty() {
                a.released_at = row[5].parse().ok();
            }
            a.core = row[6].clone();
        }
        store.archives.insert(a.id.clone(), a);
    }

    Ok(())
}
fn load_traces(
    db: &Db,
    store: &mut MemoryStore,
    parent: &str,
    children: &str,
    projection: bool,
) -> io::Result<()> {
    let mut legacy_interpretations = Vec::new();
    for row in query(
        db,
        &format!("SELECT id,gist,core,valence,arousal,disgust,self_relevance,schema,channel,archive_id,created,last_recalled,last_consolidated,fidelity,permanence,rehearsals,access,status,salience,embedding,anchor,detach_strikes,attribution,self_congruence,confidence,suppressed,observation_id,semantic_claim,semantic_entities,semantic_actions,semantic_polarity,semantic_confidence,reality_claim,reality_verifiable,source,stake_kind,bearer,loss_kind,stake_mark,absence,interpretation_statement,interpretation_valence,interpretation_confidence,personal,source_passages FROM traces {parent}"),
    )? {
        if row.len() < 20 {
            continue;
        }
        let t = assemble_trace(
            row[0].clone(),
            row[1].clone(),
            row[2].clone(),
            row[3].parse().unwrap_or(0.0),
            row[4].parse().unwrap_or(0.0),
            row[5].parse().unwrap_or(0.0),
            row[6].parse().unwrap_or(0.0),
            row.get(23).and_then(|s| s.parse().ok()).unwrap_or(0.5),
            empty_none(&row[7]),
            parse_ch(&row[8]),
            empty_none(&row[9]),
            row[10].parse().unwrap_or(0),
            parse_opt_u64(&row[11]),
            parse_opt_u64(&row[12]),
            row[13].parse().unwrap_or(1.0),
            row[14].parse().unwrap_or(0.0),
            row[15].parse().unwrap_or(0),
            row[16].parse().unwrap_or(1.0),
            parse_st(&row[17]),
            row[18].parse().unwrap_or(0.0),
            unpack_emb(&row[19]),
            row.get(20).and_then(|s| s.parse().ok()).unwrap_or(0.0),
            row.get(21).and_then(|s| s.parse().ok()).unwrap_or(0),
            Vec::new(),
            Vec::new(),
            {
                let raw = row.get(22).map(|s| s.as_str()).unwrap_or("");
                let claim_present = row.get(32).map(|s| !s.is_empty()).unwrap_or(false);
                if raw.is_empty() {
                    if claim_present {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "attr manquant",
                        ));
                    }
                    Attribution::None
                } else {
                    match raw {
                        "none" | "external" | "internal" => Attribution::parse(raw),
                        _ => {
                            return Err(io::Error::new(
                                io::ErrorKind::InvalidData,
                                format!("attr inconnu: {raw}"),
                            ))
                        }
                    }
                }
            },
            row.get(24).and_then(|s| s.parse().ok()).unwrap_or(1.0),
            row.get(25).map(|s| s == "1").unwrap_or(false),
        );
        let mut t = t;
        if let Some(id) = row.get(26).and_then(|s| empty_none(s)) {
            t.observation_id = Some(id.clone());
            t.reality.observation_id = Some(id);
        }
        if let Some(claim) = row.get(27).and_then(|s| empty_none(s)) {
            t.semantic.claim = claim;
        }
        if let Some(entities) = row.get(28).and_then(|s| empty_none(s)) {
            t.semantic.entities = entities.split('\t').map(|s| s.to_string()).collect();
        }
        if let Some(actions) = row.get(29).and_then(|s| empty_none(s)) {
            t.semantic.actions = actions.split('\t').map(|s| s.to_string()).collect();
        }
        if let Some(p) = row.get(30).and_then(|s| s.parse().ok()) {
            t.semantic.polarity = p;
        }
        if let Some(c) = row.get(31).and_then(|s| s.parse().ok()) {
            t.semantic.confidence = c;
        }
        if !row[31].is_empty() {
            t.semantic.claim = row[27].clone();
            t.semantic.entities = row[28].split('\t').filter(|s| !s.is_empty()).map(str::to_string).collect();
            t.semantic.actions = row[29].split('\t').filter(|s| !s.is_empty()).map(str::to_string).collect();
        }
        t.source = row.get(34).cloned().unwrap_or_default();
        if let Some(claim) = row.get(32).and_then(|s| empty_none(s)) {
            t.reality.claim = claim;
        }
        if let Some(flag) = row.get(33) {
            if !flag.is_empty() {
                t.reality.claim = row[32].clone();
                t.reality.verifiable = flag == "1";
            }
        }
        if row.get(17).map(|s| s.as_str()) == Some("sealed") {
            t.drifts.push(assemble_drift(
                crate::core::model::DriftKind::Fade,
                t.created_at,
                "sealed token loaded as active".into(),
                0.0,
                0.0,
                0.0,
            ));
        }
        t.clamp();
        if row[35].is_empty(){let (kind,bearer,loss,mark,absence)=crate::core::model::derive_stake(&t.gist);t.stake_kind=kind;t.bearer=bearer;t.loss_kind=loss;t.stake_mark=mark;t.absence=absence;}else{
            t.stake_kind=crate::core::model::StakeKind::parse(&row[35]);t.bearer=crate::core::model::Bearer::parse(&row[36]);t.loss_kind=crate::core::model::LossKind::parse(&row[37]);t.stake_mark=row[38].clone();t.absence=crate::core::model::AbsenceKind::parse(&row[39]);
        }
        if row[41].is_empty() { legacy_interpretations.push(t.id.clone()); }
        if !row[41].is_empty() {
            t.interpretation.statement = row[40].clone();
            t.interpretation.valence = row[41].parse().map_err(|e| io::Error::new(io::ErrorKind::InvalidData,e))?;
            t.interpretation.confidence = row[42].parse().map_err(|e| io::Error::new(io::ErrorKind::InvalidData,e))?;
        }
        t.personal=crate::SelfMemory::unpack(&row[43]).map_err(|e|io::Error::new(io::ErrorKind::InvalidData,e))?;
        t.reality.passages = crate::core::source_passages::SourcePassages::unpack(&row[44])
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        store.traces.insert(t.id.clone(), t);
    }
    if !projection || !legacy_interpretations.is_empty() {
        for row in query(
        db,
        &format!("SELECT trace_id,kind,at,confidence,origin,center,before,after,source_traces,source_axioms FROM operations {children} ORDER BY rowid"),
    )? {
        if row.len() < 10 {
            continue;
        }
        if let Some(t) = store.traces.get_mut(&row[0]) {
            t.operations.push(crate::core::model::MemoryOperation {
                kind: row[1].clone(),
                at: row[2].parse().unwrap_or(0),
                confidence: row[3].parse().unwrap_or(1.0),
                origin: crate::core::model::EvidenceOrigin::parse(&row[4]),
                source_center: empty_none(&row[5]),
                before: row[6].clone(),
                after: row[7].clone(),
                source_trace_ids: if row[8].is_empty() {
                    Vec::new()
                } else {
                    row[8].split('\t').map(|s| s.to_string()).collect()
                },
                source_axiom_ids: if row[9].is_empty() {
                    Vec::new()
                } else {
                    row[9].split('\t').map(|s| s.to_string()).collect()
                },
            });
        }
    }
    }
    for id in legacy_interpretations {
        let t = store.traces.get_mut(&id).unwrap();
        if let Some(op) = t
            .operations
            .iter()
            .rev()
            .find(|o| o.kind == "reinterpret" || o.kind == "encode")
        {
            t.interpretation.statement = op.after.clone();
            t.interpretation.confidence = op.confidence;
        }
    }
    for row in query(db, &format!("SELECT trace_id,cue FROM cues {children}"))? {
        if row.len() < 2 {
            continue;
        }
        if let Some(t) = store.traces.get_mut(&row[0]) {
            t.cues.push(row[1].clone());
        }
    }
    if !projection {
        for row in query(
        db,
        &format!("SELECT trace_id,kind,at,note,fidelity_delta,valence_delta,disgust_delta FROM drifts {children}"),
    )? {
        if row.len() < 7 {
            continue;
        }
        if let Some(t) = store.traces.get_mut(&row[0]) {
            t.drifts.push(assemble_drift(
                parse_dk(&row[1]),
                row[2].parse().unwrap_or(0),
                row[3].clone(),
                row[4].parse().unwrap_or(0.0),
                row[5].parse().unwrap_or(0.0),
                row[6].parse().unwrap_or(0.0),
            ));
        }
    }
    }
    Ok(())
}

use crate::core::tracked::{BatchLoader, Loader, PageHeader};
use std::sync::{Arc, Mutex};

mod recall;
pub(crate) use recall::{RecallReader, RecallSlots};
mod archives;

/// A paged book is tied to one committed database generation. Refuse an
/// external writer rather than mixing records from different generations.
pub(crate) struct PageSource {
    path: std::path::PathBuf,
    state: Mutex<PageSourceState>,
}
struct PageSourceState {
    token: String,
    archive_high_water: u64,
    traces_to_page: Changes,
}
impl PageSource {
    fn new(path: std::path::PathBuf, token: String, archive_high_water: u64) -> Self {
        Self {
            path,
            state: Mutex::new(PageSourceState {
                token,
                archive_high_water,
                traces_to_page: Changes::default(),
            }),
        }
    }

    pub(crate) fn archive_high_water(&self) -> u64 {
        self.state.lock().unwrap().archive_high_water
    }

    fn open_read(&self) -> io::Result<Db> {
        if !self.path.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "paged database disappeared",
            ));
        }
        let db = Db::open(&self.path)?;
        db.exec("BEGIN")?;
        self.check(&db)?;
        Ok(db)
    }

    pub(crate) fn read_recall_index(&self) -> io::Result<RecallReader> {
        Ok(RecallReader::new(self.open_read()?))
    }
    fn check(&self, db: &Db) -> io::Result<()> {
        let state = self.state.lock().unwrap();
        let actual = query(db, "SELECT v FROM meta WHERE k='_selmem_generation'")?;
        if actual.first().and_then(|r| r.first()) != Some(&state.token) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "paged database changed outside this memory",
            ));
        }
        Ok(())
    }
}
fn literal(id: &str) -> String {
    format!("'{}'", id.replace('\'', "''"))
}
fn missing(id: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("missing disk record {id}"),
    )
}
fn trace_loader(source: Arc<PageSource>, projection: bool) -> Loader<crate::MemoryTrace> {
    Arc::new(move |id| {
        let db = source.open_read()?;
        let mut book = MemoryStore::new();
        let arg = literal(id);
        load_traces(
            &db,
            &mut book,
            &format!("WHERE id={arg}"),
            &format!("WHERE trace_id={arg}"),
            projection,
        )?;
        book.traces.remove(id).ok_or_else(|| missing(id))
    })
}
fn trace_batch_loader(source: Arc<PageSource>) -> BatchLoader<crate::MemoryTrace> {
    Arc::new(move |ids, projection, visit| {
        let db = source.open_read()?;
        for batch in ids.chunks(512) {
            let keys = batch
                .iter()
                .map(|id| literal(id))
                .collect::<Vec<_>>()
                .join(",");
            let mut rows = MemoryStore::new();
            load_traces(
                &db,
                &mut rows,
                &format!("WHERE id IN ({keys})"),
                &format!("WHERE trace_id IN ({keys})"),
                projection,
            )?;
            for id in batch {
                let trace = rows.traces.remove(*id).ok_or_else(|| missing(id))?;
                visit(id, trace);
            }
        }
        Ok(())
    })
}
fn trace_header(t: &crate::MemoryTrace) -> PageHeader {
    PageHeader {
        status: Some(t.status),
        suppressed: Some(t.suppressed),
        observation_id: t.observation_id.clone(),
        attribution: Some(t.attribution),
        archive_id: t.archive_id.clone(),
        created: t.created_at,
        consolidated: t.last_consolidated_at,
        schema: t.schema.clone(),
        proposition: t.personal.role != crate::SelfRole::Episode,
        ..PageHeader::default()
    }
}

fn resident_headers<V>(
    book: &TrackedMap<V>,
    changes: &Changes,
    header: impl Fn(&V) -> Option<PageHeader>,
) -> Vec<(String, PageHeader)> {
    let records: Box<dyn Iterator<Item = (&String, &V)> + '_> = match changes {
        Changes::All => Box::new(book.resident()),
        Changes::Keys(keys) => Box::new(
            keys.iter()
                .filter_map(|id| book.get_resident(id).map(|record| (id, record))),
        ),
    };
    records
        .filter_map(|(id, record)| header(record).map(|page| (id.clone(), page)))
        .collect()
}

/// Re-page only after save() committed; borrowed-read caches cannot be evicted
/// through &self, so this is an explicit exclusive checkpoint.
pub(crate) fn page_committed(store: &mut MemoryStore, path: &Path) -> io::Result<()> {
    let (source, traces_to_page) = if let Some(source) = &store.page_source {
        let mut state = source.state.lock().unwrap();
        (source.clone(), std::mem::take(&mut state.traces_to_page))
    } else {
        let cursor = store.sqlite_state.lock().unwrap();
        let cursor = cursor
            .as_ref()
            .ok_or_else(|| io::Error::other("save before paging"))?;
        let db = Db::open(path)?;
        recall::ensure(&db)?;
        archives::ensure_indexes(&db)?;
        let source = PageSource::new(
            path.canonicalize()?,
            cursor.token.clone(),
            cursor.archive_high_water,
        );
        (Arc::new(source), Changes::All)
    };
    let traces = resident_headers(&store.traces, &traces_to_page, |t| {
        (t.status != TraceStatus::Active).then(|| trace_header(t))
    });
    let tl = trace_loader(source.clone(), false);
    let projection = trace_loader(source.clone(), true);
    store
        .traces
        .set_batch_loader(trace_batch_loader(source.clone()));
    for (id, h) in traces {
        store
            .traces
            .add_page(id, h, tl.clone(), Some(projection.clone()));
    }
    store.traces.evict_reads();
    store.archives.set_disk_records(
        store.archives.len(),
        Arc::new(archives::ArchiveRows(source.clone())),
    );
    store.page_source = Some(source);
    Ok(())
}

fn parse_profile(name: &str, rest: &str) -> io::Result<EntityProfile> {
    let n: Vec<f32> = rest
        .split_whitespace()
        .filter_map(|s| s.parse().ok())
        .collect();
    profile_from_params(name, &n)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "params sqlite incomplets"))
}

fn parse_mood(s: &str) -> io::Result<Mood> {
    let p: Vec<f32> = s
        .split_whitespace()
        .filter_map(|x| x.parse().ok())
        .collect();
    if p.len() < 3 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "mood sqlite"));
    }
    Ok(assemble_mood(p[0], p[1], p[2]))
}

fn pack_emb(v: &[f32]) -> String {
    v.iter()
        .map(|x| format!("{x}"))
        .collect::<Vec<_>>()
        .join(",")
}

fn unpack_emb(s: &str) -> Vec<f32> {
    if s.is_empty() {
        return Vec::new();
    }
    s.split(',').filter_map(|x| x.parse().ok()).collect()
}

fn empty_none(s: &str) -> Option<String> {
    if s.is_empty() {
        None
    } else {
        Some(s.to_string())
    }
}

fn parse_opt_u64(s: &str) -> Option<u64> {
    if s.is_empty() {
        None
    } else {
        s.parse().ok()
    }
}

fn parse_ch(s: &str) -> Channel {
    match s {
        "world" => Channel::World,
        "log" => Channel::Log,
        _ => Channel::Selfhood,
    }
}
fn parse_st(s: &str) -> TraceStatus {
    match s {
        "cold" => TraceStatus::Cold,
        "myth" => TraceStatus::Myth,
        "latent" => TraceStatus::Latent,
        _ => TraceStatus::Active,
    }
}
fn parse_dk(s: &str) -> DriftKind {
    match s {
        "disgust" => DriftKind::AmplifyDisgust,
        "fade" => DriftKind::Fade,
        "merge" => DriftKind::Merge,
        "weather" => DriftKind::Weather,
        "rewrite" => DriftKind::Rewrite,
        "reinterpret" => DriftKind::Reinterpret,
        "ground" => DriftKind::Ground,
        "color" => DriftKind::Color,
        "confab" => DriftKind::Confabulate,
        "embellish" => DriftKind::Embellish,
        "suppress" => DriftKind::Suppress,
        _ => DriftKind::Embellish,
    }
}

#[cfg(test)]
mod axiom_legacy_tests {
    use super::*;
    #[test]
    fn old_axiom_table_migrates_on_load_and_save() {
        let p = std::env::temp_dir().join(format!("selmem-old-axioms-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&p);
        let m = crate::SelectiveMemory::open(&p, EntityProfile::new("test")).unwrap();
        m.save().unwrap();
        drop(m);
        {
            let db = Db::open(&p).unwrap();
            db.exec("ALTER TABLE axioms RENAME TO axioms_new; CREATE TABLE axioms(id TEXT PRIMARY KEY,statement TEXT,valence REAL,strength REAL,created INTEGER,superseded_by TEXT,schema TEXT,layer TEXT); DROP TABLE axioms_new;").unwrap();
        }
        // Save creates the remaining old-compatible schema and migrates columns.
        let m = crate::SelectiveMemory::open(&p, EntityProfile::new("test")).unwrap();
        m.save().unwrap();
        let db = Db::open(&p).unwrap();
        let cols = query(&db, "PRAGMA table_info(axioms)").unwrap();
        for name in ["stake_kind", "bearer", "loss_kind", "stake_mark"] {
            assert!(cols.iter().any(|r| r[1] == name));
        }
        drop(db);
        std::fs::remove_file(p).unwrap();
    }
}

#[cfg(test)]
mod integrity_migrations {
    use super::*;
    fn path(label: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("selmem-sql-{label}-{}.db", std::process::id()))
    }
    fn initial(p: &Path) -> crate::SelectiveMemory {
        let _ = std::fs::remove_file(p);
        let mut m = crate::SelectiveMemory::open(p, EntityProfile::new("before")).unwrap();
        let mut e = crate::EncodeInput::new("Mira delivered six batteries.");
        e.permanence = 1.;
        m.live_with(e);
        m.save().unwrap();
        m
    }

    #[test]
    fn paged_archives_query_tombs_and_keep_plain_save_edits_visible() {
        let p = path("lazy-archive-directory");
        drop(initial(&p));
        let db = Db::open(&p).unwrap();
        db.exec(
            "INSERT INTO archives(id,created,source,verbatim,released_from,released_at,core)
             VALUES ('ar_tomb',1,'talk','A sealed exchange.','released_hour',2,''),
                    ('ar_orphan',1,'lab','An unlinked archive.',NULL,NULL,'');",
        )
        .unwrap();
        drop(db);

        let mut book = crate::SelectiveMemory::open_paged(&p, EntityProfile::new("disk")).unwrap();
        assert_eq!(book.store.archives.len(), 2);
        assert_eq!(book.store.archives.resident_len(), 0);
        assert_eq!(book.audit("missing\0archive"), None);
        assert!(book.store.archives.contains_key("ar_tomb"));
        assert!(!book.store.archives.contains_key("ar_orphan"));
        assert!(book.store.has_talk_archive("A sealed exchange."));
        assert_eq!(book.store.archives.resident_len(), 0);
        assert_eq!(book.audit("released_hour"), Some("A sealed exchange."));
        assert_eq!(book.store.archives.resident_len(), 1);
        book.evict_cold_reads();
        assert_eq!(book.store.archives.resident_len(), 0);

        let tomb = book.store.archives.get_mut("ar_tomb").unwrap();
        tomb.released_from = Some("moved_hour".into());
        let mut added = tomb.clone();
        added.id = "ar_added".into();
        added.verbatim = "A later exchange.".into();
        added.released_from = Some("new_hour".into());
        book.store.archives.insert(added.id.clone(), added);
        assert_eq!(book.audit("released_hour"), None);
        assert_eq!(book.audit("moved_hour"), Some("A sealed exchange."));
        book.save().unwrap();
        assert_eq!(book.store.archives.keys().count(), 3);
        assert!(book.store.archives.remove("ar_added").is_some());
        assert!(!book.store.has_talk_archive("A later exchange."));
        assert!(book.store.archives.get("ar_added").is_none());
        assert_eq!(book.store.archives.keys().count(), 2);
        book.checkpoint_paged().unwrap();
        assert_eq!(book.store.archives.resident_len(), 0);
        assert_eq!(book.store.archives.len(), 2);
        drop(book);

        let book = crate::SelectiveMemory::open_paged(&p, EntityProfile::new("disk")).unwrap();
        assert_eq!(book.store.archives.resident_len(), 0);
        assert_eq!(book.audit("moved_hour"), Some("A sealed exchange."));
        assert!(!book.store.archives.contains_key("ar_orphan"));
        assert!(!book.store.archives.contains_key("ar_added"));
        drop(book);
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn old_archives_and_trace_columns_migrate_together() {
        let p = path("old");
        drop(initial(&p));
        {
            let db = Db::open(&p).unwrap();
            db.exec("ALTER TABLE archives DROP COLUMN released_from;ALTER TABLE archives DROP COLUMN released_at;ALTER TABLE archives DROP COLUMN core;ALTER TABLE traces DROP COLUMN interpretation_statement;ALTER TABLE traces DROP COLUMN interpretation_valence;ALTER TABLE traces DROP COLUMN interpretation_confidence;PRAGMA user_version=0;").unwrap();
        }
        let m = crate::SelectiveMemory::open(&p, EntityProfile::new("fallback")).unwrap();
        assert_eq!(m.profile.name, "before");
        assert!(m
            .store
            .traces
            .values()
            .all(|t| !t.interpretation.statement.is_empty()));
        m.save().unwrap();
        drop(m);
        std::fs::remove_file(p).unwrap();
    }
    #[test]
    fn migration_failure_rolls_back_prior_alterations() {
        let p = path("rollback-migrate");
        drop(initial(&p));
        {
            let db = Db::open(&p).unwrap();
            db.exec("ALTER TABLE traces DROP COLUMN core; DROP TABLE archives; CREATE VIEW archives AS SELECT 'a' AS id; PRAGMA user_version=0;").unwrap();
        }
        assert!(load(&p).is_err());
        let db = Db::open(&p).unwrap();
        let cols = query(&db, "PRAGMA table_info(traces)").unwrap();
        assert!(!cols.iter().any(|r| r[1] == "core"));
        assert_eq!(query(&db, "PRAGMA user_version").unwrap()[0][0], "0");
        drop(db);
        std::fs::remove_file(p).unwrap();
    }
    #[test]
    fn failed_save_rolls_back_deletes_and_preserves_previous_snapshot() {
        let p = path("rollback-save");
        let mut m = initial(&p);
        {
            let db = Db::open(&p).unwrap();
            db.exec("CREATE TRIGGER reject_write BEFORE INSERT ON traces BEGIN SELECT RAISE(ABORT,'injected storage failure'); END;").unwrap();
        }
        m.profile.name = "after".into();
        // An unchanged trace is no longer rewritten, so mutate it to exercise
        // rollback of a real delta.
        let id = m.store.traces.keys().next().unwrap().clone();
        m.store.traces.get_mut(&id).unwrap().valence = 0.9;
        assert!(m.save().is_err());
        let loaded = load(&p).unwrap();
        assert_eq!(loaded.profile.name, "before");
        assert_eq!(loaded.store.traces.len(), 1);
        std::fs::remove_file(p).unwrap();
    }
    #[test]
    fn failed_checkpoint_keeps_the_uncommitted_page_resident_for_retry() {
        let p = path("rollback-page");
        let mut m = initial(&p);
        m.checkpoint_paged().unwrap();
        let id = m.store.traces.keys().next().unwrap().clone();
        let db = Db::open(&p).unwrap();
        db.exec("CREATE TRIGGER reject_write BEFORE INSERT ON traces BEGIN SELECT RAISE(ABORT,'injected storage failure'); END;")
            .unwrap();
        m.store.traces.get_mut(&id).unwrap().status = crate::TraceStatus::Cold;

        assert!(m.checkpoint_paged().is_err());
        assert_eq!(m.store.traces.resident_len(), 1);
        assert_eq!(
            load(&p).unwrap().store.traces[&id].status,
            crate::TraceStatus::Active
        );
        let source = m.store.page_source.as_ref().unwrap();
        assert!(matches!(
            &source.state.lock().unwrap().traces_to_page,
            Changes::Keys(keys) if keys.is_empty()
        ));

        db.exec("DROP TRIGGER reject_write").unwrap();
        m.checkpoint_paged().unwrap();
        assert_eq!(m.store.traces.resident_len(), 0);
        assert_eq!(m.store.traces[&id].status, crate::TraceStatus::Cold);
        drop(db);
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn persistent_recall_index_merges_edits_and_survives_reopen() {
        use crate::Embedder;

        let p = path("persistent-recall");
        let mut book = initial(&p);
        let sample = book.store.traces.values().next().unwrap().clone();
        let options = crate::ScalabilityOptions {
            candidates_per_lane: 4,
            ..crate::ScalabilityOptions::adaptive()
        };
        for i in 0..28 {
            let mut trace = sample.clone();
            trace.id = format!("candidate_{i:02}");
            trace.gist = format!("Rhodonite sample {i:03} reached the gallery.");
            trace.core.clone_from(&trace.gist);
            trace.embedding = crate::HashEmbedder.embed(&trace.gist);
            trace.cues = vec!["Gallery".into()];
            trace.status = crate::TraceStatus::Cold;
            book.store.traces.insert(trace.id.clone(), trace);
        }
        book.checkpoint_paged().unwrap();
        drop(book);
        let db = Db::open(&p).unwrap();
        db.exec(
            "CREATE TRIGGER reject_rebuild BEFORE INSERT ON selmem_recall_terms
                 BEGIN SELECT RAISE(ABORT,'unexpected index rebuild'); END",
        )
        .unwrap();
        let mut book = crate::SelectiveMemory::open_paged(&p, EntityProfile::new("disk")).unwrap();
        book.set_scalability(options);
        let mut reference = load_paged(&p).unwrap().store;
        // Retain the same paged shortlist with discovery from in-process postings.
        reference.page_source = None;
        reference.set_scalability(options);

        let query = "Which rhodonite sample reached the gallery?";
        let embedding = crate::HashEmbedder.embed(query);
        let expected = reference.indexed_candidates(query, &embedding);
        assert_eq!(book.store.indexed_candidates(query, &embedding), expected);
        db.exec("DROP TRIGGER reject_rebuild").unwrap();

        for store in [&mut book.store, &mut reference] {
            let edited = store.traces.get_mut("candidate_09").unwrap();
            edited.gist = "The corrected invoice records an umber seal.".into();
            edited.core.clone_from(&edited.gist);
            edited.embedding = crate::HashEmbedder.embed(&edited.gist);
            store.traces.get_mut("candidate_07").unwrap().suppressed = true;
            store.traces.remove("candidate_12");
            let mut fresh = sample.clone();
            fresh.id = "candidate_new".into();
            fresh.gist = "The rhodonite sample reached the gallery yesterday.".into();
            fresh.core.clone_from(&fresh.gist);
            fresh.embedding = crate::HashEmbedder.embed(&fresh.gist);
            fresh.status = crate::TraceStatus::Cold;
            store.traces.insert(fresh.id.clone(), fresh);
        }
        let expected = reference.indexed_candidates(query, &embedding);
        assert_eq!(book.store.indexed_candidates(query, &embedding), expected);
        assert_eq!(
            book.store
                .indexed_novelty("The corrected invoice records an umber seal."),
            0.0
        );
        book.checkpoint_paged().unwrap();
        assert_eq!(book.store.indexed_candidates(query, &embedding), expected);
        let mut reopened =
            crate::SelectiveMemory::open_paged(&p, EntityProfile::new("disk")).unwrap();
        reopened.set_scalability(options);
        assert_eq!(
            reopened.store.indexed_candidates(query, &embedding),
            expected
        );
        let factual = reopened
            .store
            .indexed_factual_ids("Which rhodonite sample?");
        assert!(factual.iter().any(|id| id == "candidate_new"));
        for id in ["candidate_07", "candidate_09", "candidate_12"] {
            assert!(!factual.iter().any(|candidate| candidate == id));
        }
        drop((book, reopened, db));
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn recall_posting_failure_rolls_back_trace_and_remains_retryable() {
        let p = path("rollback-recall");
        let mut book = initial(&p);
        let id = book.store.traces.keys().next().unwrap().clone();
        let before = book.store.traces[&id].gist.clone();
        book.checkpoint_paged().unwrap();
        let db = Db::open(&p).unwrap();
        let generation = query(&db, "SELECT v FROM meta WHERE k='_selmem_generation'").unwrap();
        db.exec("CREATE TRIGGER reject_posting BEFORE INSERT ON selmem_recall_terms
                 WHEN NEW.term='rhodonite' BEGIN SELECT RAISE(ABORT,'injected posting failure'); END")
            .unwrap();
        let corrected = "The rhodonite seal is now in the east gallery.";
        book.store.traces.get_mut(&id).unwrap().gist = corrected.into();
        assert!(book.checkpoint_paged().is_err());
        assert_eq!(load(&p).unwrap().store.traces[&id].gist, before);
        assert_eq!(
            query(&db, "SELECT v FROM meta WHERE k='_selmem_generation'").unwrap(),
            generation
        );
        assert_eq!(book.store.indexed_novelty(corrected), 0.0);
        db.exec("DROP TRIGGER reject_posting").unwrap();
        book.checkpoint_paged().unwrap();
        assert_eq!(load(&p).unwrap().store.traces[&id].gist, corrected);
        assert!(book.store.indexed_factual_ids("rhodonite").contains(&id));
        drop((book, db));
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn sqlite_recall_batches_read_across_chunks_without_caching_projections() {
        let p = path("recall-batches");
        let mut book = initial(&p);
        let sample = book.store.traces.values().next().unwrap().clone();
        let ids: Vec<_> = (0..515).map(|i| format!("batch_{i:04}")).collect();
        for id in &ids {
            let mut trace = sample.clone();
            trace.id = id.clone();
            trace.status = crate::TraceStatus::Cold;
            trace.cues = vec![id.clone()];
            trace.interpretation.valence = 0.1;
            book.store.traces.insert(id.clone(), trace);
        }
        book.checkpoint_paged().unwrap();
        drop(book);
        let mut book = crate::SelectiveMemory::open_paged(&p, EntityProfile::new("test")).unwrap();
        assert_eq!(book.store.indexed_factual_ids("batch"), ids);
        let mut visited = 0;
        book.store.traces.visit_index(&ids, |id, trace| {
            assert_eq!(trace.cues, [id]);
            assert!(trace.operations.is_empty());
            visited += 1;
        });
        assert_eq!(visited, ids.len());
        assert_eq!(book.store.traces.resident_len(), 1);

        book.store
            .traces
            .prefetch_pages(ids.iter().map(String::as_str));
        assert_eq!(book.store.traces.resident_len(), ids.len() + 1);
        let last = ids.last().unwrap();
        assert!(book.store.traces[last]
            .operations
            .iter()
            .any(|op| op.kind == "encode"));
        book.store.traces.get_mut(last).unwrap().core = "Locally edited core".into();
        book.store.traces.prefetch_pages([last.as_str()]);
        book.evict_cold_reads();
        assert_eq!(book.store.traces[last].core, "Locally edited core");
        drop(book);
        std::fs::remove_file(p).unwrap();
    }
    #[test]
    fn unchanged_archive_is_not_rewritten_and_release_is_incremental() {
        let p = path("delta");
        let mut m = initial(&p);
        let id = m.store.traces.keys().next().unwrap().clone();
        let archive = m.store.traces[&id].archive_id.clone().unwrap();
        let original = m.store.archives[&archive].verbatim.clone();
        {
            let db = Db::open(&p).unwrap();
            db.exec("CREATE TRIGGER reject_archive_delete BEFORE DELETE ON archives BEGIN SELECT RAISE(ABORT,'unchanged archive rewritten'); END; CREATE TRIGGER reject_archive_insert BEFORE INSERT ON archives BEGIN SELECT RAISE(ABORT,'unchanged archive rewritten'); END;").unwrap();
        }
        m.pin(&id);
        m.save().unwrap();
        let loaded = load(&p).unwrap();
        assert_eq!(loaded.store.archives[&archive].verbatim, original);
        {
            let db = Db::open(&p).unwrap();
            db.exec("DROP TRIGGER reject_archive_delete; DROP TRIGGER reject_archive_insert;")
                .unwrap();
        }
        m.store.release_trace(&id).unwrap();
        m.save().unwrap();
        let loaded = load(&p).unwrap();
        assert!(!loaded.store.traces.contains_key(&id));
        assert_eq!(loaded.store.archive_verbatim(&id), Some(original.as_str()));
        std::fs::remove_file(p).unwrap();
    }
    #[test]
    fn future_schema_is_rejected() {
        let p = path("future");
        drop(initial(&p));
        {
            let db = Db::open(&p).unwrap();
            db.exec("PRAGMA user_version=99").unwrap();
        }
        assert!(load(&p).is_err());
        std::fs::remove_file(p).unwrap();
    }
}
