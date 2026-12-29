//! Derived live-memory index. Never indexes or reads the sealed archive.
//! Lexical postings are exact; vector signatures are approximate candidate
//! generation only. SelMem's native ranker remains the final authority.
use super::model::{MemoryTrace, TraceStatus};
use super::tracked::{Changes, TrackedMap};
use crate::encode::embed::cosine;
use crate::encode::scoring::{event_content, token_set};
use crate::persist::sqlite::{PageSource, RecallReader};
use std::collections::{BTreeSet, HashMap};

/// Runtime-only scaling policy. The default retains exhaustive research recall.
/// Enable adaptive retrieval and sparse cue/schema groups explicitly.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScalabilityOptions {
    /// Candidate quota per retrieval lane. Zero means exhaustive.
    pub candidates_per_lane: usize,
    /// Do not materialize new shared-schema/shared-cue edges.
    pub sparse_links: bool,
    /// Number of traces to weather per night. Zero means exhaustive weather.
    pub weather_budget: usize,
}
impl ScalabilityOptions {
    pub fn adaptive() -> Self {
        Self {
            candidates_per_lane: 128,
            sparse_links: true,
            weather_budget: 2048,
        }
    }
}

const TABLES: usize = 6;
const BITS: usize = 8;
const SAMPLES: usize = 16;

fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}

/// Fixed, deterministic sparse signed projections. Dimension is part of the key.
/// Exact cosine is used after bucket lookup, not the sketch as a memory score.
fn signatures(vector: &[f32]) -> Vec<(usize, usize, u16)> {
    if vector.is_empty()
        || vector.iter().any(|x| !x.is_finite())
        || vector.iter().all(|x| *x == 0.0)
    {
        return Vec::new();
    }
    (0..TABLES)
        .map(|table| {
            let mut signature = 0u16;
            for bit in 0..BITS {
                let mut dot = 0.0f32;
                for sample in 0..SAMPLES {
                    let h = mix((1 + table * BITS * SAMPLES + bit * SAMPLES + sample) as u64);
                    let coordinate = (h as usize) % vector.len();
                    dot += if (h >> 63) == 0 {
                        vector[coordinate]
                    } else {
                        -vector[coordinate]
                    };
                }
                if dot >= 0.0 {
                    signature |= 1 << bit;
                }
            }
            (vector.len(), table, signature)
        })
        .collect()
}

pub(crate) fn bucket_key((dimensions, table, signature): (usize, usize, u16)) -> i64 {
    ((dimensions as i64 * TABLES as i64 + table as i64) << BITS) | i64::from(signature)
}

fn visible(trace: &MemoryTrace) -> bool {
    !trace.suppressed
        && trace.status != TraceStatus::Latent
        && trace.personal.role == crate::SelfRole::Episode
}

#[derive(Default)]
pub(crate) struct Entry {
    pub(crate) shape: Option<EpisodeShape>,
    pub(crate) words: Vec<String>,
    pub(crate) gist_words: Vec<String>,
    pub(crate) gist_count: usize,
    pub(crate) subject: Option<String>,
    pub(crate) factual_subject: Option<String>,
    pub(crate) factual_record: bool,
    pub(crate) action: bool,
    pub(crate) reading_internal: bool,
    pub(crate) reading_mark: Option<ReadingRank>,
    pub(crate) live: bool,
    pub(crate) cues: Vec<String>,
    pub(crate) schema: Option<String>,
    pub(crate) vectors: Vec<(usize, usize, u16)>,
    pub(crate) salience: Option<u32>,
}

pub(crate) struct ReadingRank {
    pub(crate) core: String,
    pub(crate) valence: f32,
    pub(crate) fidelity: f32,
    pub(crate) access: f32,
}

// Compact secondary cues. Never use words, schema names or hash embeddings
// to discover these neighbors, even when the primary search was lexical.
pub(crate) struct EpisodeShape {
    pub(crate) stake: super::model::StakeKind,
    pub(crate) bearer: super::model::Bearer,
    pub(crate) loss: super::model::LossKind,
    pub(crate) absence: Option<super::model::AbsenceKind>,
    pub(crate) valence: f32,
    pub(crate) arousal: f32,
    pub(crate) created: u64,
}

impl Entry {
    pub(crate) fn project(trace: &MemoryTrace, include_postings: bool) -> Option<Self> {
        if trace.suppressed {
            return None;
        }
        let gist_words = token_set(event_content(&trace.gist));
        let mut words = BTreeSet::new();
        if include_postings {
            for field in [
                &trace.gist,
                &trace.core,
                &trace.reality.claim,
                &trace.interpretation.statement,
            ] {
                words.extend(token_set(field));
            }
            words.extend(gist_words.iter().cloned());
            for cue in &trace.cues {
                words.extend(token_set(cue));
            }
            if let Some(effect) = &trace.personal.action_effect {
                words.extend(token_set(&effect.outcome));
            }
        }
        let cues: BTreeSet<_> = trace.cues.iter().map(|c| c.to_ascii_lowercase()).collect();
        let factual = crate::recall::intent::evidence(trace);
        let live = trace.status != TraceStatus::Latent;
        let reading_internal = trace.channel == super::model::Channel::Selfhood
            && live
            && trace.attribution != super::model::Attribution::External;
        let score_candidate = visible(trace);
        Some(Self {
            shape: (score_candidate && !trace.channel.verbatim()).then_some(EpisodeShape {
                stake: trace.stake_kind,
                bearer: trace.bearer,
                loss: trace.loss_kind,
                absence: trace.absence,
                valence: trace.valence,
                arousal: trace.arousal,
                created: trace.created_at,
            }),
            words: words.into_iter().collect(),
            gist_count: gist_words.len(),
            gist_words: if include_postings {
                gist_words
            } else {
                Vec::new()
            },
            subject: live
                .then(|| crate::encode::core::reported_speech(&trace.core))
                .flatten()
                .map(|(subject, _)| subject.to_owned()),
            factual_subject: factual
                .and_then(crate::encode::core::reported_speech)
                .map(|(subject, _)| subject.to_owned()),
            factual_record: factual.is_some() && crate::recall::retrieve::is_explicit_record(trace),
            action: trace.personal.action_effect.is_some(),
            reading_internal,
            reading_mark: (reading_internal
                && (trace.valence.abs() >= 0.40 || trace.self_relevance >= 0.80))
                .then(|| ReadingRank {
                    core: trace.core.clone(),
                    valence: trace.valence,
                    fidelity: trace.fidelity,
                    access: trace.access,
                }),
            live,
            cues: cues.into_iter().collect(),
            schema: trace.schema.clone(),
            vectors: if include_postings && score_candidate {
                signatures(&trace.embedding)
            } else {
                Vec::new()
            },
            salience: score_candidate.then(|| {
                let score = (trace.self_relevance
                    + trace.permanence
                    + trace.anchor
                    + trace.valence.abs()
                    + trace.access)
                    / 5.0;
                (score.clamp(0.0, 1.0) * 1_000_000.0) as u32
            }),
        })
    }
}

impl EpisodeShape {
    fn link(&self, seed: &MemoryTrace) -> Option<(&'static str, f32)> {
        use super::model::{LossKind, StakeKind};
        if self.bearer != seed.bearer {
            return None;
        }
        if self.absence.is_some() && self.absence == seed.absence {
            return Some(("absence_pattern", 0.60));
        }
        if self.stake != StakeKind::None && self.stake == seed.stake_kind {
            if self.loss != LossKind::None && self.loss == seed.loss_kind {
                return Some(("stake_and_loss", 0.65));
            }
            if self.valence * seed.valence < -0.09 {
                return Some(("stake_reversal", 0.55));
            }
        }
        // A distant emotional counterpoint, never a factual inference.
        if self.created.abs_diff(seed.created_at) >= 7 * 86400
            && self.valence * seed.valence < -0.16
            && self.arousal.min(seed.arousal) >= 0.35
            && (self.arousal - seed.arousal).abs() <= 0.10
        {
            return Some(("affective_reversal", 0.35));
        }
        None
    }
}

#[derive(Default)]
pub(crate) struct TraceIndex {
    generation: u64,
    persistent: bool,
    dirty: BTreeSet<String>,
    slots: HashMap<i64, String>,
    entries: HashMap<String, Entry>,
    postings: HashMap<String, BTreeSet<String>>,
    cues: HashMap<String, BTreeSet<String>>,
    schemas: HashMap<String, BTreeSet<String>>,
    vectors: HashMap<(usize, usize, u16), BTreeSet<String>>,
    salient: BTreeSet<(u32, String)>,
    reading_marks: HashMap<String, ReadingRank>,
    reading_internal: usize,
    action_traces: BTreeSet<String>,
    factual_records: BTreeSet<String>,
}

fn unlink<K: std::hash::Hash + Eq>(map: &mut HashMap<K, BTreeSet<String>>, key: &K, id: &str) {
    if let Some(ids) = map.get_mut(key) {
        ids.remove(id);
        if ids.is_empty() {
            map.remove(key);
        }
    }
}
fn link<K: std::hash::Hash + Eq>(map: &mut HashMap<K, BTreeSet<String>>, key: K, id: &str) {
    map.entry(key).or_default().insert(id.to_owned());
}

impl TraceIndex {
    pub(crate) fn set_slot(&mut self, slot: i64, id: Option<String>) {
        if let Some(id) = id {
            self.slots.insert(slot, id);
        } else {
            self.slots.remove(&slot);
        }
    }

    pub(crate) fn apply_committed_slots(&mut self, changes: crate::persist::sqlite::RecallSlots) {
        if !self.persistent {
            return;
        }
        match changes {
            crate::persist::sqlite::RecallSlots::Rebuilt => *self = Self::default(),
            crate::persist::sqlite::RecallSlots::Delta(changes) => {
                for (slot, id) in changes {
                    self.set_slot(slot, id);
                }
            }
        }
    }

    fn remove(&mut self, id: &str) {
        if let Some(old) = self.entries.remove(id) {
            for word in &old.words {
                unlink(&mut self.postings, word, id);
            }
            for cue in &old.cues {
                unlink(&mut self.cues, cue, id);
            }
            if let Some(schema) = &old.schema {
                unlink(&mut self.schemas, schema, id);
            }
            for key in &old.vectors {
                unlink(&mut self.vectors, key, id);
            }
            if let Some(score) = old.salience {
                self.salient.remove(&(score, id.to_owned()));
            }
            if old.reading_internal {
                self.reading_internal -= 1;
                self.reading_marks.remove(id);
            }
            self.action_traces.remove(id);
            self.factual_records.remove(id);
        }
    }

    pub(crate) fn insert(&mut self, id: &str, mut entry: Entry) {
        if entry.action {
            self.action_traces.insert(id.to_owned());
        }
        if entry.factual_record {
            self.factual_records.insert(id.to_owned());
        }
        if entry.reading_internal {
            self.reading_internal += 1;
        }
        if let Some(mark) = entry.reading_mark.take() {
            self.reading_marks.insert(id.to_owned(), mark);
        }
        for word in &entry.words {
            link(&mut self.postings, word.clone(), id);
        }
        for cue in &entry.cues {
            link(&mut self.cues, cue.clone(), id);
        }
        if let Some(schema) = &entry.schema {
            link(&mut self.schemas, schema.clone(), id);
        }
        for key in &entry.vectors {
            link(&mut self.vectors, *key, id);
        }
        if let Some(score) = entry.salience {
            self.salient.insert((score, id.to_owned()));
        }
        self.entries.insert(id.to_owned(), entry);
    }

    pub(crate) fn add_committed_cue(&mut self, id: &str, cue: &str) {
        if let Some(entry) = self.entries.get_mut(id) {
            let cue = cue.to_ascii_lowercase();
            if self
                .cues
                .entry(cue.clone())
                .or_default()
                .insert(id.to_owned())
            {
                entry.cues.push(cue);
            }
        }
    }

    pub(crate) fn sync(&mut self, traces: &TrackedMap<MemoryTrace>, source: Option<&PageSource>) {
        let changes = traces.take_index_changes();
        let dirty = source.and_then(|_| match traces.pending_save() {
            Changes::All => None,
            Changes::Keys(ids) => Some(ids),
        });
        let persistent = dirty.is_some();
        let dirty = dirty.unwrap_or_default();
        let keys = if self.generation != traces.generation()
            || matches!(&changes, Changes::All)
            || self.persistent != persistent
        {
            *self = Self {
                generation: traces.generation(),
                persistent,
                ..Self::default()
            };
            if let Some(source) = source.filter(|_| persistent) {
                source
                    .read_recall_index()
                    .and_then(|reader| reader.populate(self))
                    .unwrap_or_else(|e| panic!("SelMem recall summary: {e}"));
                dirty.clone()
            } else {
                traces.visit_index(traces.keys(), |id, trace| {
                    if let Some(entry) = Entry::project(trace, true) {
                        self.insert(id, entry);
                    }
                });
                BTreeSet::new()
            }
        } else if let Changes::Keys(keys) = changes {
            keys.into_iter()
                .chain(self.dirty.difference(&dirty).cloned())
                .collect()
        } else {
            unreachable!("whole-index changes handled above")
        };
        for id in &keys {
            self.remove(id);
        }
        traces.visit_index(&keys, |id, trace| {
            if let Some(entry) = Entry::project(trace, !persistent || dirty.contains(id)) {
                self.insert(id, entry);
            }
        });
        self.dirty = dirty;
    }

    pub(crate) fn reader(&self, source: Option<&PageSource>) -> Option<RecallReader> {
        source.filter(|_| self.persistent).map(|source| {
            source
                .read_recall_index()
                .unwrap_or_else(|e| panic!("SelMem recall read: {e}"))
        })
    }

    fn visit_term<'a>(
        &'a self,
        reader: Option<&RecallReader>,
        word: &str,
        mut visit: impl FnMut(&'a str, &'a Entry, bool),
    ) {
        if let Some(reader) = reader {
            reader
                .visit_term(word, |slot, in_gist| {
                    if let Some((id, entry)) = self
                        .slots
                        .get(&slot)
                        .and_then(|id| self.entries.get_key_value(id))
                    {
                        if !self.dirty.contains(id) {
                            visit(id.as_str(), entry, in_gist);
                        }
                    }
                })
                .unwrap_or_else(|e| panic!("SelMem lexical postings: {e}"));
        }
        if let Some(ids) = self.postings.get(word) {
            for id in ids {
                let entry = &self.entries[id];
                let in_gist = entry
                    .gist_words
                    .binary_search_by(|token| token.as_str().cmp(word))
                    .is_ok();
                visit(id.as_str(), entry, in_gist);
            }
        }
    }

    fn lexical_matches(&self, reader: Option<&RecallReader>, query: &str) -> HashMap<&str, f64> {
        let mut hits = HashMap::new();
        let mut eligible = Vec::new();
        for word in token_set(query) {
            let mut count = 0;
            self.visit_term(reader, &word, |id, entry, _| {
                count += 1;
                if entry.salience.is_some() {
                    eligible.push(id);
                }
            });
            let weight = ((1.0 + self.entries.len() as f64) / (1.0 + count as f64)).ln() + 1.0;
            for id in eligible.drain(..) {
                *hits.entry(id).or_insert(0.0) += weight;
            }
        }
        hits
    }

    /// The lexical novelty result is exact for unsuppressed traces; unrelated
    /// postings cannot have nonzero Jaccard similarity.
    pub(crate) fn novelty(&self, reader: Option<&RecallReader>, query: &str) -> f32 {
        let tokens = token_set(event_content(query));
        let mut overlaps = HashMap::<&str, (usize, usize)>::new();
        for token in &tokens {
            self.visit_term(reader, token, |id, entry, in_gist| {
                if in_gist {
                    overlaps.entry(id).or_insert((0, entry.gist_count)).0 += 1;
                }
            });
        }
        let similarity = overlaps
            .into_values()
            .map(|(hits, gist_count)| hits as f32 / (tokens.len() + gist_count - hits) as f32)
            .fold(0.0_f32, f32::max);
        1.0 - similarity
    }

    /// Independently reserve capacity for lexical, semantic and personal lanes.
    /// Returned IDs are deterministic; exact SelMem reranking follows.
    pub(crate) fn candidates(
        &self,
        traces: &TrackedMap<MemoryTrace>,
        reader: Option<&RecallReader>,
        query: &str,
        embedding: &[f32],
        quota: usize,
    ) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let mut lexical: Vec<_> = self.lexical_matches(reader, query).into_iter().collect();
        if lexical.len() > quota {
            lexical.select_nth_unstable_by(quota, |a, b| b.1.total_cmp(&a.1).then(a.0.cmp(b.0)));
            lexical.truncate(quota);
        }
        out.extend(lexical.into_iter().map(|(id, _)| id.to_owned()));

        let mut vector_ids = HashMap::<&str, usize>::new();
        for (dim, table, signature) in signatures(embedding) {
            // Search the exact signature and its one-bit neighbors.
            for code in
                std::iter::once(signature).chain((0..BITS).map(|bit| signature ^ (1 << bit)))
            {
                if let Some(reader) = reader {
                    reader
                        .visit_bucket(bucket_key((dim, table, code)), |slot| {
                            if let Some(id) = self.slots.get(&slot) {
                                if !self.dirty.contains(id) {
                                    *vector_ids.entry(id.as_str()).or_default() += 1;
                                }
                            }
                        })
                        .unwrap_or_else(|e| panic!("SelMem vector postings: {e}"));
                }
                if let Some(ids) = self.vectors.get(&(dim, table, code)) {
                    for id in ids {
                        *vector_ids.entry(id.as_str()).or_default() += 1;
                    }
                }
            }
        }
        let mut vector_ids: Vec<_> = vector_ids.into_iter().collect();
        if traces.has_pages() {
            let limit = quota.saturating_mul(4);
            if vector_ids.len() > limit {
                vector_ids.select_nth_unstable_by(limit, |a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
                vector_ids.truncate(limit);
            }
            if reader.is_none() {
                traces.prefetch_pages(vector_ids.iter().map(|(id, _)| *id));
            }
        }
        let indexed_embeddings = reader.map(|reader| {
            reader
                .embeddings(
                    vector_ids
                        .iter()
                        .map(|(id, _)| *id)
                        .filter(|id| !self.dirty.contains(*id)),
                )
                .unwrap_or_else(|e| panic!("SelMem shortlisted embeddings: {e}"))
        });
        let mut semantic: Vec<_> = vector_ids
            .into_iter()
            .filter_map(|(id, _)| {
                let vector = match &indexed_embeddings {
                    Some(indexed) if !self.dirty.contains(id) => indexed.get(id)?.as_slice(),
                    _ => &traces.get(id).filter(|t| visible(t))?.embedding,
                };
                Some((id, cosine(embedding, vector)))
            })
            .filter(|(_, score)| *score > 0.0)
            .collect();
        semantic.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(b.0)));
        out.extend(
            semantic
                .into_iter()
                .take(quota)
                .map(|(id, _)| id.to_owned()),
        );
        out.extend(
            self.salient
                .iter()
                .rev()
                .take(quota)
                .map(|(_, id)| id.clone()),
        );
        out
    }

    pub(crate) fn analogues(
        &self,
        seed: &MemoryTrace,
        limit: usize,
    ) -> Vec<(String, &'static str, f32)> {
        let mut hits = Vec::new();
        for (id, entry) in &self.entries {
            if id == &seed.id {
                continue;
            }
            if let Some((reason, weight)) = entry.shape.as_ref().and_then(|s| s.link(seed)) {
                hits.push((id, reason, weight, entry.salience));
            }
        }
        hits.sort_by(|a, b| b.2.total_cmp(&a.2).then(b.3.cmp(&a.3)).then(a.0.cmp(b.0)));
        hits.into_iter()
            .take(limit)
            .map(|(id, reason, weight, _)| (id.clone(), reason, weight))
            .collect()
    }

    pub(crate) fn live(&self, id: &str) -> bool {
        self.entries.get(id).is_some_and(|e| e.live)
    }
    pub(crate) fn schema_of(&self, id: &str) -> Option<&str> {
        self.entries.get(id).and_then(|e| e.schema.as_deref())
    }
    pub(crate) fn has_subject(&self, factual: bool, contains: impl Fn(&str) -> bool) -> bool {
        self.entries
            .values()
            .filter_map(|e| {
                if factual {
                    e.factual_subject.as_deref()
                } else {
                    e.subject.as_deref()
                }
            })
            .any(contains)
    }

    /// A positive factual anchor needs a shared topic word in the evidence or a cue.
    /// Keep explicit records available for parent resolution, even at zero relevance.
    pub(crate) fn factual_candidates(
        &self,
        reader: Option<&RecallReader>,
        query: &str,
    ) -> Vec<String> {
        let mut ids: BTreeSet<&str> = self.factual_records.iter().map(String::as_str).collect();
        for word in token_set(query) {
            if crate::recall::retrieve::topic_relevance(&word, &word) > 0.0 {
                self.visit_term(reader, &word, |id, _, _| {
                    ids.insert(id);
                });
            }
        }
        ids.into_iter().map(str::to_owned).collect()
    }

    pub(crate) fn reading_internal(&self, id: &str) -> bool {
        self.entries.get(id).is_some_and(|e| e.reading_internal)
    }

    pub(crate) fn reading_sources(&self) -> (Vec<String>, bool) {
        let mut ranks: Vec<_> = self.reading_marks.iter().collect();
        if ranks.len() > 4 {
            ranks.select_nth_unstable_by(4, |(a_id, a), (b_id, b)| {
                b.valence
                    .abs()
                    .total_cmp(&a.valence.abs())
                    .then(a.core.cmp(&b.core))
                    .then(b.valence.total_cmp(&a.valence))
                    .then(b.fidelity.total_cmp(&a.fidelity))
                    .then(b.access.total_cmp(&a.access))
                    .then(a_id.cmp(b_id))
            });
            ranks.truncate(4);
        }
        (
            ranks.into_iter().map(|(id, _)| id.clone()).collect(),
            self.reading_internal > 0,
        )
    }

    pub(crate) fn action_traces(&self) -> Vec<String> {
        self.action_traces.iter().cloned().collect()
    }
    pub(crate) fn schema_members(&self, schema: &str) -> Option<&BTreeSet<String>> {
        self.schemas.get(schema)
    }
    pub(crate) fn cue_members(&self, cue: &str) -> Option<&BTreeSet<String>> {
        self.cues.get(cue)
    }
}

#[cfg(test)]
mod tests {
    use crate::{Channel, EncodeInput, EntityProfile, SelectiveMemory};

    #[test]
    fn sparse_cue_filter_does_not_hydrate_rejected_or_selected_pages() {
        use crate::core::tracked::PageHeader;
        use std::sync::Arc;

        let mut memory = SelectiveMemory::new(EntityProfile::new("index"));
        let mut event = EncodeInput::new("Cobalt lantern illuminated the gallery.");
        event.channel = Channel::World;
        event.permanence = 1.0;
        let id = memory.live_with(event).trace_id.unwrap();
        let mut seed = memory.store.traces.get(&id).unwrap().clone();
        seed.id = "seed".into();
        seed.cues = vec!["shared".into()];
        seed.schema = Some("same".into());
        let mut store = crate::MemoryStore::new();
        store.traces.insert(seed.id.clone(), seed.clone());
        for (id, schema, status, suppressed) in [
            ("a-same", "same", crate::TraceStatus::Cold, false),
            ("b-latent", "other", crate::TraceStatus::Latent, false),
            ("c-hidden", "other", crate::TraceStatus::Cold, true),
            ("d-visible", "other", crate::TraceStatus::Cold, false),
        ] {
            let mut trace = seed.clone();
            trace.id = id.into();
            trace.schema = Some(schema.into());
            trace.status = status;
            trace.suppressed = suppressed;
            store.traces.add_page(
                id.into(),
                PageHeader::default(),
                Arc::new(|_| Err(std::io::Error::other("unexpected full page read"))),
                Some(Arc::new(move |_| Ok(trace.clone()))),
            );
        }
        assert_eq!(
            store.sparse_cue_neighbors("seed", 1),
            vec!["d-visible".to_string()]
        );
        assert_eq!(store.traces.resident_len(), 1);
    }

    #[test]
    fn exact_lexical_novelty_tracks_mutation_suppression_and_replacement() {
        let mut memory = SelectiveMemory::new(EntityProfile::new("index"));
        let mut event = EncodeInput::new("Cobalt lantern illuminated the gallery.");
        event.channel = Channel::World;
        event.permanence = 1.0;
        let id = memory.live_with(event).trace_id.unwrap();
        let store = &mut memory.store;
        let query = "cobalt lantern";
        let expected = || {
            crate::encode::scoring::novelty_iter(
                query,
                store
                    .traces
                    .values()
                    .filter(|t| !t.suppressed)
                    .map(|t| t.gist.as_str()),
            )
        };
        assert_eq!(store.indexed_novelty(query), expected());

        store.traces.get_mut(&id).unwrap().gist = "silver compass".into();
        assert_eq!(store.indexed_novelty(query), 1.0);
        assert_eq!(store.indexed_novelty("silver compass"), 0.0);

        // Bulk mutation must invalidate the cache too.
        for trace in store.traces.values_mut() {
            trace.gist = "ultraviolet prism".into();
        }
        assert_eq!(store.indexed_novelty("ultraviolet prism"), 0.0);
        store.traces.get_mut(&id).unwrap().suppressed = true;
        assert_eq!(store.indexed_novelty("ultraviolet prism"), 1.0);
        store.traces.get_mut(&id).unwrap().suppressed = false;
        assert_eq!(store.indexed_novelty("ultraviolet prism"), 0.0);
        let mut replacement = store.traces.clone();
        replacement.get_mut(&id).unwrap().gist = "new book".into();
        store.traces = replacement;
        assert_eq!(store.indexed_novelty("new book"), 0.0);
        store.traces.remove(&id);
        assert_eq!(store.indexed_novelty("new book"), 1.0);
    }
}
