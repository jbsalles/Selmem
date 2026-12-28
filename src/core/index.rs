//! Derived live-memory index. Never indexes or reads the sealed archive.
//! Lexical postings are exact; vector signatures are approximate candidate
//! generation only. SelMem's native ranker remains the final authority.
use super::model::{MemoryTrace, TraceStatus};
use super::tracked::{Changes, TrackedMap};
use crate::encode::embed::cosine;
use crate::encode::scoring::{event_content, token_set, token_similarity};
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

fn visible(trace: &MemoryTrace) -> bool {
    !trace.suppressed
        && trace.status != TraceStatus::Latent
        && trace.personal.role == crate::SelfRole::Episode
}

#[derive(Default)]
struct Entry {
    shape: Option<EpisodeShape>,
    words: Vec<String>,
    gist_words: Vec<String>,
    subject: Option<String>,
    factual_subject: Option<String>,
    reading_internal: bool,
    live: bool,
    cues: Vec<String>,
    schema: Option<String>,
    vectors: Vec<(usize, usize, u16)>,
    salience: Option<u32>,
}

struct ReadingRank {
    core: String,
    valence: f32,
    fidelity: f32,
    access: f32,
}

// Compact secondary cues. Never use words, schema names or hash embeddings
// to discover these neighbors, even when the primary search was lexical.
struct EpisodeShape {
    stake: super::model::StakeKind,
    bearer: super::model::Bearer,
    loss: super::model::LossKind,
    absence: Option<super::model::AbsenceKind>,
    valence: f32,
    arousal: f32,
    created: u64,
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

    fn insert(&mut self, id: &str, trace: &MemoryTrace) {
        if trace.suppressed {
            return;
        }
        let mut words = BTreeSet::new();
        for field in [
            &trace.gist,
            &trace.core,
            &trace.reality.claim,
            &trace.interpretation.statement,
        ] {
            words.extend(token_set(field));
        }
        // Strip transport headers for exact lexical novelty as in the gate.
        words.extend(token_set(event_content(&trace.gist)));
        for cue in &trace.cues {
            words.extend(token_set(cue));
        }
        if let Some(effect) = &trace.personal.action_effect {
            words.extend(token_set(&effect.outcome));
            self.action_traces.insert(id.to_owned());
        }
        let cues: BTreeSet<_> = trace.cues.iter().map(|c| c.to_ascii_lowercase()).collect();
        let factual = crate::recall::intent::evidence(trace);
        if factual.is_some() && crate::recall::retrieve::is_explicit_record(trace) {
            self.factual_records.insert(id.to_owned());
        }
        let reading_internal = trace.channel == super::model::Channel::Selfhood
            && trace.status != TraceStatus::Latent
            && trace.attribution != super::model::Attribution::External;
        if reading_internal {
            self.reading_internal += 1;
            if trace.valence.abs() >= 0.40 || trace.self_relevance >= 0.80 {
                self.reading_marks.insert(
                    id.to_owned(),
                    ReadingRank {
                        core: trace.core.clone(),
                        valence: trace.valence,
                        fidelity: trace.fidelity,
                        access: trace.access,
                    },
                );
            }
        }
        let entry = Entry {
            shape: (visible(trace) && !trace.channel.verbatim()).then_some(EpisodeShape {
                stake: trace.stake_kind,
                bearer: trace.bearer,
                loss: trace.loss_kind,
                absence: trace.absence,
                valence: trace.valence,
                arousal: trace.arousal,
                created: trace.created_at,
            }),
            words: words.into_iter().collect(),
            gist_words: token_set(event_content(&trace.gist)),
            subject: if trace.status != TraceStatus::Latent {
                crate::encode::core::reported_speech(&trace.core).map(|(s, _)| s.to_string())
            } else {
                None
            },
            factual_subject: factual
                .and_then(crate::encode::core::reported_speech)
                .map(|(subject, _)| subject.to_owned()),
            reading_internal,
            live: trace.status != TraceStatus::Latent,
            cues: cues.into_iter().collect(),
            schema: trace.schema.clone(),
            vectors: if visible(trace) {
                signatures(&trace.embedding)
            } else {
                Vec::new()
            },
            salience: visible(trace).then(|| {
                let score = (trace.self_relevance
                    + trace.permanence
                    + trace.anchor
                    + trace.valence.abs()
                    + trace.access)
                    / 5.0;
                (score.clamp(0.0, 1.0) * 1_000_000.0) as u32
            }),
        };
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

    pub(crate) fn sync(&mut self, traces: &TrackedMap<MemoryTrace>) {
        let changes = traces.take_index_changes();
        if self.generation != traces.generation() || matches!(&changes, Changes::All) {
            *self = Self {
                generation: traces.generation(),
                ..Self::default()
            };
            traces.visit_index(traces.keys(), |id, trace| self.insert(id, trace));
        } else if let Changes::Keys(keys) = changes {
            for id in &keys {
                self.remove(id);
            }
            traces.visit_index(&keys, |id, trace| self.insert(id, trace));
        }
    }

    fn lexical_matches(&self, query: &str) -> HashMap<&str, f64> {
        let mut hits = HashMap::new();
        for word in token_set(query) {
            if let Some(ids) = self.postings.get(&word) {
                let weight =
                    ((1.0 + self.entries.len() as f64) / (1.0 + ids.len() as f64)).ln() + 1.0;
                for id in ids {
                    *hits.entry(id.as_str()).or_insert(0.0) += weight;
                }
            }
        }
        hits
    }

    /// The lexical novelty result is exact for unsuppressed traces; unrelated
    /// postings cannot have nonzero Jaccard similarity.
    pub(crate) fn novelty(&self, _traces: &TrackedMap<MemoryTrace>, query: &str) -> f32 {
        let query = event_content(query);
        let tokens = token_set(query);
        1.0 - self
            .lexical_matches(query)
            .keys()
            .filter_map(|id| self.entries.get(*id))
            .map(|e| token_similarity(&tokens, &e.gist_words))
            .fold(0.0_f32, f32::max)
    }

    /// Independently reserve capacity for lexical, semantic and personal lanes.
    /// Returned IDs are deterministic; exact SelMem reranking follows.
    pub(crate) fn candidates(
        &self,
        traces: &TrackedMap<MemoryTrace>,
        query: &str,
        embedding: &[f32],
        quota: usize,
    ) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let mut lexical: Vec<_> = self
            .lexical_matches(query)
            .into_iter()
            .filter(|(id, _)| self.entries.get(*id).is_some_and(|e| e.salience.is_some()))
            .collect();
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
            traces.prefetch_pages(vector_ids.iter().map(|(id, _)| *id));
        }
        let mut semantic: Vec<_> = vector_ids
            .into_iter()
            .filter_map(|(id, _)| {
                traces
                    .get(id)
                    .filter(|t| visible(t))
                    .map(|t| (id, cosine(embedding, &t.embedding)))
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
    pub(crate) fn factual_candidates(&self, query: &str) -> Vec<String> {
        let mut ids = self.factual_records.clone();
        for word in token_set(query) {
            if crate::recall::retrieve::topic_relevance(&word, &word) > 0.0 {
                if let Some(matches) = self.postings.get(&word) {
                    ids.extend(matches.iter().cloned());
                }
            }
        }
        ids.into_iter().collect()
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
