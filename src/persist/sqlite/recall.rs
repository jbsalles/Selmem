//! Derived recall postings and the compact metadata needed to read them.
//! The generation marker advances with the authoritative trace transaction.
use super::{literal, load_traces, query, unpack_emb, Db, Stmt, Transaction};
use crate::core::index::{bucket_key, Entry, EpisodeShape, ReadingRank, TraceIndex};
use crate::core::model::{AbsenceKind, Bearer, LossKind, StakeKind};
use crate::core::tracked::{Changes, TrackedMap};
use crate::{MemoryStore, MemoryTrace};
use std::collections::{BTreeMap, HashMap};
use std::io;

const MARKER: &str = "_selmem_recall_index";
const FORMAT: &str = "blocks-1";
const BATCH: usize = 512;
const BLOCK: i64 = 256;

pub(crate) enum RecallSlots {
    Rebuilt,
    Delta(Vec<(i64, Option<String>)>),
}

/// Small lists use one byte per offset. Dense lists use a fixed bitmap.
#[derive(Default)]
struct Mask([u64; 4]);

impl Mask {
    fn read(bytes: &[u8]) -> io::Result<Self> {
        let mut mask = Self::default();
        if bytes.len() == 32 {
            for (dest, word) in mask.0.iter_mut().zip(bytes.chunks_exact(8)) {
                *dest = u64::from_le_bytes(word.try_into().unwrap());
            }
        } else if bytes.len() < 32 {
            for &offset in bytes {
                mask.set(offset, true);
            }
        } else {
            return Err(io::Error::other("invalid recall posting bitmap"));
        }
        Ok(mask)
    }

    fn bytes(&self) -> Vec<u8> {
        if self.0.iter().map(|word| word.count_ones()).sum::<u32>() >= 32 {
            self.0.iter().flat_map(|word| word.to_le_bytes()).collect()
        } else {
            let mut offsets = Vec::new();
            self.visit(|offset| offsets.push(offset));
            offsets
        }
    }

    fn set(&mut self, offset: u8, present: bool) {
        let bit = 1u64 << (offset % 64);
        let word = &mut self.0[usize::from(offset) / 64];
        *word = (*word & !bit) | if present { bit } else { 0 };
    }

    fn has(&self, offset: u8) -> bool {
        self.0[usize::from(offset) / 64] & (1u64 << (offset % 64)) != 0
    }

    fn empty(&self) -> bool {
        self.0 == [0; 4]
    }

    fn visit(&self, mut visit: impl FnMut(u8)) {
        for (index, mut word) in self.0.into_iter().enumerate() {
            while word != 0 {
                visit((index * 64 + word.trailing_zeros() as usize) as u8);
                word &= word - 1;
            }
        }
    }
}

fn generation_token(generation: &str) -> String {
    format!("{FORMAT}:{generation}")
}

pub(super) fn current(db: &Db, generation: &str) -> io::Result<bool> {
    let rows = query(db, "SELECT v FROM meta WHERE k='_selmem_recall_index'")?;
    Ok(rows.first().and_then(|row| row.first()) == Some(&generation_token(generation)))
}

pub(super) fn ensure(db: &Db) -> io::Result<()> {
    let generation = |db: &Db| -> io::Result<String> {
        let rows = query(db, "SELECT v FROM meta WHERE k='_selmem_generation'")?;
        rows.into_iter()
            .find_map(|row| row.into_iter().next())
            .ok_or_else(|| io::Error::other("open and save legacy database before indexing it"))
    };
    if current(db, &generation(db)?)? {
        return Ok(());
    }

    db.exec("PRAGMA cache_size=-65536; BEGIN IMMEDIATE;")?;
    let _transaction = Transaction(db);
    let token = generation(db)?;
    if !current(db, &token)? {
        db.exec(
            "DROP TABLE IF EXISTS selmem_recall_entries;
             DROP TABLE IF EXISTS selmem_recall_terms;
             DROP TABLE IF EXISTS selmem_recall_vectors;
             CREATE INDEX IF NOT EXISTS selmem_cues_parent ON cues(trace_id);
             CREATE INDEX IF NOT EXISTS selmem_operations_parent ON operations(trace_id);
             CREATE TABLE selmem_recall_entries(
                id TEXT NOT NULL UNIQUE, live INTEGER, salience INTEGER, schema TEXT,
                subject TEXT, factual_subject TEXT, explicit_record INTEGER, action INTEGER,
                reading_internal INTEGER, reading_core TEXT, valence REAL, fidelity REAL,
                access REAL, stake TEXT, bearer TEXT, loss TEXT, absence TEXT, arousal REAL,
                created INTEGER, gist_count INTEGER, terms TEXT, gist_terms TEXT, buckets TEXT,
                slot INTEGER PRIMARY KEY
             );
             CREATE TABLE selmem_recall_terms(
                term TEXT, block INTEGER, bits BLOB, gist_bits BLOB, PRIMARY KEY(term,block)
             ) WITHOUT ROWID;
             CREATE TABLE selmem_recall_vectors(
                bucket INTEGER, block INTEGER, bits BLOB, PRIMARY KEY(bucket,block)
             ) WITHOUT ROWID;",
        )?;
        rebuild(db)?;
        stamp(db, &token)?;
    }
    db.exec("COMMIT;")?;
    db.exec("PRAGMA cache_size=-2000")
}

fn stamp(db: &Db, generation: &str) -> io::Result<()> {
    let mark = db.prepare("INSERT OR REPLACE INTO meta(k,v) VALUES (?1,?2)")?;
    mark.bind_text(1, MARKER)?;
    mark.bind_text(2, &generation_token(generation))?;
    mark.step_done()
}

pub(super) fn update(
    db: &Db,
    traces: &TrackedMap<MemoryTrace>,
    changes: &Changes,
    generation: &str,
) -> io::Result<RecallSlots> {
    let slots = match changes {
        Changes::All => {
            rebuild(db)?;
            RecallSlots::Rebuilt
        }
        Changes::Keys(ids) if !ids.is_empty() => {
            let mut writer = Writer::new(db)?;
            let mut slots = Vec::new();
            for id in ids {
                let entry = traces.get(id).and_then(|trace| Entry::project(trace, true));
                if let Some(change) = writer.replace(id, entry.as_ref())? {
                    slots.push(change);
                }
            }
            RecallSlots::Delta(slots)
        }
        Changes::Keys(_) => RecallSlots::Delta(Vec::new()),
    };
    stamp(db, generation)?;
    Ok(slots)
}

fn rebuild(db: &Db) -> io::Result<()> {
    db.exec(
        "DELETE FROM selmem_recall_entries;
         DELETE FROM selmem_recall_terms;
         DELETE FROM selmem_recall_vectors;",
    )?;
    let writer = Writer::new(db)?;
    let mut after = None;
    let mut postings = BulkPostings::default();
    loop {
        let lower_bound = after
            .as_ref()
            .map(|id: &String| format!("WHERE id > {}", literal(id)))
            .unwrap_or_default();
        let ids = query(
            db,
            &format!("SELECT id FROM traces {lower_bound} ORDER BY id LIMIT {BATCH}"),
        )?;
        let ids: Vec<_> = ids.iter().map(|row| row[0].as_str()).collect();
        let Some(last) = ids.last() else {
            return postings.flush(&writer);
        };
        let keys = ids
            .iter()
            .map(|id| literal(id))
            .collect::<Vec<_>>()
            .join(",");
        let mut batch = MemoryStore::new();
        load_traces(
            db,
            &mut batch,
            &format!("WHERE id IN ({keys})"),
            &format!("WHERE trace_id IN ({keys})"),
            true,
        )?;
        for id in &ids {
            let trace = batch.traces.get(*id).ok_or_else(|| super::missing(id))?;
            if let Some(entry) = Entry::project(trace, true) {
                let packed = packed_keys(&entry);
                let slot = writer.write_metadata(id, None, &entry, &packed)?;
                postings.push(&writer, slot, &entry)?;
            }
        }
        after = Some((*last).to_owned());
    }
}

#[derive(Default)]
struct BulkPostings {
    block: i64,
    terms: BTreeMap<String, (Mask, Mask)>,
    vectors: BTreeMap<i64, Mask>,
}

impl BulkPostings {
    fn push(&mut self, writer: &Writer<'_>, slot: i64, entry: &Entry) -> io::Result<()> {
        let block = slot / BLOCK;
        if block != self.block {
            self.flush(writer)?;
            self.block = block;
        }
        let offset = (slot % BLOCK) as u8;
        for term in &entry.words {
            let (all, gist) = self.terms.entry(term.clone()).or_default();
            all.set(offset, true);
            gist.set(offset, entry.gist_words.binary_search(term).is_ok());
        }
        for &bucket in &entry.vectors {
            self.vectors
                .entry(bucket_key(bucket))
                .or_default()
                .set(offset, true);
        }
        Ok(())
    }

    fn flush(&mut self, writer: &Writer<'_>) -> io::Result<()> {
        for (term, (all, gist)) in std::mem::take(&mut self.terms) {
            writer.write_term(&term, self.block, &all, &gist)?;
        }
        for (bucket, mask) in std::mem::take(&mut self.vectors) {
            writer.write_bucket(bucket, self.block, &mask)?;
        }
        Ok(())
    }
}

struct Writer<'a> {
    db: &'a Db,
    previous: Stmt,
    write_entry: Stmt,
    remove_entry: Stmt,
    add_term: Stmt,
    read_term: Stmt,
    remove_term: Stmt,
    add_bucket: Stmt,
    read_bucket: Stmt,
    remove_bucket: Stmt,
}

impl<'a> Writer<'a> {
    fn new(db: &'a Db) -> io::Result<Self> {
        Ok(Self {
            db,
            previous: db.prepare(
                "SELECT terms,gist_terms,buckets,slot FROM selmem_recall_entries WHERE id=?1",
            )?,
            write_entry: db.prepare(
                "INSERT OR REPLACE INTO selmem_recall_entries VALUES (
                 ?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,
                 ?17,?18,?19,?20,?21,?22,?23,?24)",
            )?,
            remove_entry: db.prepare("DELETE FROM selmem_recall_entries WHERE id=?1")?,
            add_term: db
                .prepare("INSERT OR REPLACE INTO selmem_recall_terms VALUES (?1,?2,?3,?4)")?,
            read_term: db.prepare(
                "SELECT bits,gist_bits FROM selmem_recall_terms WHERE term=?1 AND block=?2",
            )?,
            remove_term: db
                .prepare("DELETE FROM selmem_recall_terms WHERE term=?1 AND block=?2")?,
            add_bucket: db
                .prepare("INSERT OR REPLACE INTO selmem_recall_vectors VALUES (?1,?2,?3)")?,
            read_bucket: db
                .prepare("SELECT bits FROM selmem_recall_vectors WHERE bucket=?1 AND block=?2")?,
            remove_bucket: db
                .prepare("DELETE FROM selmem_recall_vectors WHERE bucket=?1 AND block=?2")?,
        })
    }

    fn replace(
        &mut self,
        id: &str,
        entry: Option<&Entry>,
    ) -> io::Result<Option<(i64, Option<String>)>> {
        self.previous.bind_text(1, id)?;
        let (old, old_slot) = if self.previous.next_row()? {
            let packed = (
                self.previous.text(0)?.unwrap_or("").to_owned(),
                self.previous.text(1)?.unwrap_or("").to_owned(),
                self.previous.text(2)?.unwrap_or("").to_owned(),
            );
            (packed, Some(self.previous.integer(3)))
        } else {
            Default::default()
        };
        self.previous.rewind();

        let packed = entry.map(packed_keys).unwrap_or_default();
        let slot = if let Some(entry) = entry {
            self.write_metadata(id, old_slot, entry, &packed)?
        } else if let Some(slot) = old_slot {
            self.remove_entry.bind_text(1, id)?;
            self.remove_entry.step_done()?;
            slot
        } else {
            return Ok(None);
        };
        if packed.0 != old.0 || packed.1 != old.1 {
            for term in old.0.split_ascii_whitespace() {
                if entry.map_or(true, |entry| {
                    entry
                        .words
                        .binary_search_by(|word| word.as_str().cmp(term))
                        .is_err()
                }) {
                    self.update_term(term, slot, false, false)?;
                }
            }
            if let Some(entry) = entry {
                let old_terms: std::collections::HashSet<_> =
                    old.0.split_ascii_whitespace().collect();
                let old_gist: std::collections::HashSet<_> =
                    old.1.split_ascii_whitespace().collect();
                for term in &entry.words {
                    let in_gist = entry.gist_words.binary_search(term).is_ok();
                    if !old_terms.contains(term.as_str())
                        || in_gist != old_gist.contains(term.as_str())
                    {
                        self.update_term(term, slot, true, in_gist)?;
                    }
                }
            }
        }
        if packed.2 != old.2 {
            let current: Vec<_> = entry.map_or_else(Vec::new, |entry| {
                entry.vectors.iter().copied().map(bucket_key).collect()
            });
            let old = old
                .2
                .split_ascii_whitespace()
                .map(str::parse)
                .collect::<Result<Vec<i64>, _>>()
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
            for bucket in old.iter().filter(|bucket| !current.contains(bucket)) {
                self.update_bucket(*bucket, slot, false)?;
            }
            for bucket in current.iter().filter(|bucket| !old.contains(bucket)) {
                self.update_bucket(*bucket, slot, true)?;
            }
        }
        match (old_slot, entry) {
            (None, Some(_)) => Ok(Some((slot, Some(id.to_owned())))),
            (Some(_), None) => Ok(Some((slot, None))),
            _ => Ok(None),
        }
    }

    fn update_term(
        &mut self,
        term: &str,
        slot: i64,
        present: bool,
        in_gist: bool,
    ) -> io::Result<()> {
        let block = slot / BLOCK;
        self.read_term.bind_text(1, term)?;
        self.read_term.bind_i64(2, block)?;
        let (mut all, mut gist) = if self.read_term.next_row()? {
            (
                Mask::read(self.read_term.blob(0))?,
                Mask::read(self.read_term.blob(1))?,
            )
        } else {
            Default::default()
        };
        self.read_term.rewind();
        let offset = (slot % BLOCK) as u8;
        all.set(offset, present);
        gist.set(offset, in_gist);
        self.write_term(term, block, &all, &gist)
    }

    fn write_term(&self, term: &str, block: i64, all: &Mask, gist: &Mask) -> io::Result<()> {
        let row = if all.empty() {
            &self.remove_term
        } else {
            self.add_term.bind_blob(3, &all.bytes())?;
            self.add_term.bind_blob(4, &gist.bytes())?;
            &self.add_term
        };
        row.bind_text(1, term)?;
        row.bind_i64(2, block)?;
        row.step_done()
    }

    fn update_bucket(&mut self, bucket: i64, slot: i64, present: bool) -> io::Result<()> {
        let block = slot / BLOCK;
        self.read_bucket.bind_i64(1, bucket)?;
        self.read_bucket.bind_i64(2, block)?;
        let mut mask = if self.read_bucket.next_row()? {
            Mask::read(self.read_bucket.blob(0))?
        } else {
            Mask::default()
        };
        self.read_bucket.rewind();
        mask.set((slot % BLOCK) as u8, present);
        self.write_bucket(bucket, block, &mask)
    }

    fn write_bucket(&self, bucket: i64, block: i64, mask: &Mask) -> io::Result<()> {
        let row = if mask.empty() {
            &self.remove_bucket
        } else {
            self.add_bucket.bind_blob(3, &mask.bytes())?;
            &self.add_bucket
        };
        row.bind_i64(1, bucket)?;
        row.bind_i64(2, block)?;
        row.step_done()
    }

    fn write_metadata(
        &self,
        id: &str,
        slot: Option<i64>,
        entry: &Entry,
        packed: &(String, String, String),
    ) -> io::Result<i64> {
        let row = &self.write_entry;
        if let Some(slot) = slot {
            row.bind_i64(24, slot)?;
        } else {
            row.bind_null(24)?;
        }
        let mark = entry.reading_mark.as_ref();
        let shape = entry.shape.as_ref();
        row.bind_text(1, id)?;
        row.bind_i64(2, i64::from(entry.live))?;
        row.bind_i64(3, entry.salience.map_or(-1, i64::from))?;
        row.bind_opt_text(4, entry.schema.as_deref())?;
        row.bind_opt_text(5, entry.subject.as_deref())?;
        row.bind_opt_text(6, entry.factual_subject.as_deref())?;
        row.bind_i64(7, i64::from(entry.factual_record))?;
        row.bind_i64(8, i64::from(entry.action))?;
        row.bind_i64(9, i64::from(entry.reading_internal))?;
        row.bind_opt_text(10, mark.map(|m| m.core.as_str()))?;
        row.bind_f64(
            11,
            f64::from(mark.map_or_else(|| shape.map_or(0.0, |s| s.valence), |m| m.valence)),
        )?;
        row.bind_f64(12, f64::from(mark.map_or(0.0, |m| m.fidelity)))?;
        row.bind_f64(13, f64::from(mark.map_or(0.0, |m| m.access)))?;
        row.bind_opt_text(14, shape.map(|s| s.stake.token()))?;
        row.bind_opt_text(15, shape.map(|s| s.bearer.token()))?;
        row.bind_opt_text(16, shape.map(|s| s.loss.token()))?;
        row.bind_opt_text(17, shape.and_then(|s| s.absence.map(AbsenceKind::token)))?;
        row.bind_f64(18, f64::from(shape.map_or(0.0, |s| s.arousal)))?;
        row.bind_i64(19, shape.map_or(0, |s| s.created as i64))?;
        row.bind_i64(20, entry.gist_count as i64)?;
        row.bind_text(21, &packed.0)?;
        row.bind_text(22, &packed.1)?;
        row.bind_text(23, &packed.2)?;
        row.step_done()?;
        Ok(unsafe { super::sqlite3_last_insert_rowid(self.db.raw) })
    }
}

fn packed_keys(entry: &Entry) -> (String, String, String) {
    (
        entry.words.join(" "),
        entry.gist_words.join(" "),
        entry
            .vectors
            .iter()
            .map(|&bucket| bucket_key(bucket).to_string())
            .collect::<Vec<_>>()
            .join(" "),
    )
}

pub(crate) struct RecallReader(Db);

impl RecallReader {
    pub(super) fn new(db: Db) -> Self {
        Self(db)
    }

    pub(crate) fn populate(&self, index: &mut TraceIndex) -> io::Result<()> {
        let mut row = self.0.prepare(
            "SELECT id,live,salience,schema,subject,factual_subject,explicit_record,action,
                    reading_internal,reading_core,valence,fidelity,access,stake,bearer,loss,
                    absence,arousal,created,gist_count,slot FROM selmem_recall_entries",
        )?;
        while row.next_row()? {
            let id = row.text(0)?.unwrap_or("");
            index.set_slot(row.integer(20), Some(id.to_owned()));
            let valence = row.real(10) as f32;
            let shape = if let Some(stake) = row.text(13)? {
                Some(EpisodeShape {
                    stake: StakeKind::parse(stake),
                    bearer: Bearer::parse(row.text(14)?.unwrap_or("")),
                    loss: LossKind::parse(row.text(15)?.unwrap_or("")),
                    absence: row.text(16)?.and_then(AbsenceKind::parse),
                    valence,
                    arousal: row.real(17) as f32,
                    created: row.integer(18) as u64,
                })
            } else {
                None
            };
            index.insert(
                id,
                Entry {
                    shape,
                    live: row.integer(1) != 0,
                    salience: row.integer(2).try_into().ok(),
                    schema: row.text(3)?.map(str::to_owned),
                    subject: row.text(4)?.map(str::to_owned),
                    factual_subject: row.text(5)?.map(str::to_owned),
                    factual_record: row.integer(6) != 0,
                    action: row.integer(7) != 0,
                    reading_internal: row.integer(8) != 0,
                    reading_mark: row.text(9)?.map(|core| ReadingRank {
                        core: core.to_owned(),
                        valence,
                        fidelity: row.real(11) as f32,
                        access: row.real(12) as f32,
                    }),
                    gist_count: row.integer(19) as usize,
                    ..Entry::default()
                },
            );
        }
        let mut cues = self.0.prepare("SELECT trace_id,cue FROM cues")?;
        while cues.next_row()? {
            let id = cues.text(0)?.unwrap_or("");
            let cue = cues.text(1)?.unwrap_or("");
            index.add_committed_cue(id, cue);
        }
        Ok(())
    }

    pub(crate) fn visit_term(
        &self,
        term: &str,
        mut visit: impl FnMut(i64, bool),
    ) -> io::Result<()> {
        let mut row = self
            .0
            .prepare("SELECT block,bits,gist_bits FROM selmem_recall_terms WHERE term=?1")?;
        row.bind_text(1, term)?;
        while row.next_row()? {
            let first = row.integer(0) * BLOCK;
            let all = Mask::read(row.blob(1))?;
            let gist = Mask::read(row.blob(2))?;
            all.visit(|offset| visit(first + i64::from(offset), gist.has(offset)));
        }
        Ok(())
    }

    pub(crate) fn visit_bucket(&self, bucket: i64, mut visit: impl FnMut(i64)) -> io::Result<()> {
        let mut row = self
            .0
            .prepare("SELECT block,bits FROM selmem_recall_vectors WHERE bucket=?1")?;
        row.bind_i64(1, bucket)?;
        while row.next_row()? {
            let first = row.integer(0) * BLOCK;
            Mask::read(row.blob(1))?.visit(|offset| visit(first + i64::from(offset)));
        }
        Ok(())
    }

    pub(crate) fn embeddings<'a>(
        &self,
        ids: impl Iterator<Item = &'a str>,
    ) -> io::Result<HashMap<String, Vec<f32>>> {
        let mut ids: Vec<_> = ids.collect();
        ids.sort_unstable();
        let mut embeddings = HashMap::with_capacity(ids.len());
        for batch in ids.chunks(BATCH) {
            let keys = batch
                .iter()
                .map(|id| literal(id))
                .collect::<Vec<_>>()
                .join(",");
            let mut row = self.0.prepare(&format!(
                "SELECT id,embedding FROM traces WHERE id IN ({keys})"
            ))?;
            while row.next_row()? {
                embeddings.insert(
                    row.text(0)?.unwrap_or("").to_owned(),
                    unpack_emb(row.text(1)?.unwrap_or("")),
                );
            }
        }
        Ok(embeddings)
    }
}
