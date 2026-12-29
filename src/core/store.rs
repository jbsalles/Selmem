use std::collections::{HashSet, VecDeque};

use crate::core::index::{ScalabilityOptions, TraceIndex};
use crate::core::model::{ArchiveRecord, Channel, IdentityAxiom, MemoryTrace, SchemaCenter};
use crate::core::tracked::TrackedMap;
use std::sync::Mutex;

/// Runtime-only intervention; reapply after reopening a snapshot.
#[derive(Clone, Copy, Debug)]
pub struct ContextualScopePolicy {
    pub enabled: bool,
}
impl Default for ContextualScopePolicy {
    fn default() -> Self {
        Self { enabled: false }
    }
}

#[derive(Default)]
pub struct MemoryStore {
    /// Opt-in retention of bounded source passages on admitted episodes.
    #[doc(hidden)]
    pub keep_source_passages: bool,
    /// Exact lexical novelty cache for callers that supply their own retrieval.
    #[doc(hidden)]
    pub replay_similarity: Option<crate::encode::replay_similarity::ReplaySimilarity>,
    pub normative: crate::normative::NormativeMemory,
    pub contextual_scope: ContextualScopePolicy,
    /// Last consolidation diagnostics, audit-only and deliberately not a second memory.
    pub self_consolidation_audit: Vec<super::self_model::SelfConsolidationAudit>,
    pub self_policy: super::self_model::SelfPolicy,
    /// Vector coordinate space. Missing legacy provenance requires reindexing.
    pub embedding_space: Option<String>,
    pub observation_evidence: super::evidence::ObservationEvidence,
    pub associations: super::association::AssociationGraph,
    pub(crate) creative: super::creative::State,
    pub traces: TrackedMap<MemoryTrace>,
    pub archives: TrackedMap<ArchiveRecord>,
    pub axioms: TrackedMap<IdentityAxiom>,
    pub edges: TrackedMap<HashSet<String>>,
    /// Runtime-only switch for chronological replays with their own retrieval.
    pub skip_cue_links: bool,
    /// Last night that ran merge + ladder. Shallow nights do not stamp this.
    pub last_deep_at: Option<u64>,
    /// Runtime-only. Pairs the merge pass refused under `merge_support_veto`.
    pub merges_refused: u32,
    /// Selfhood hours not yet through a deep night. Survives same-second benches.
    pub pending_night: Vec<String>,
    pub centers: TrackedMap<SchemaCenter>,
    /// Witness labels. Not memory operations. A measurement is not a transformation.
    pub measures: Vec<(String, String)>,
    pub scalability: ScalabilityOptions,
    pub(crate) index: Mutex<TraceIndex>,
    pub(crate) rewrite_cursor: Option<String>,
    pub(crate) family_catalog: Mutex<Option<crate::dream::families::FamilyCatalog>>,
    pub(crate) sleep_progress: Option<crate::dream::incremental::SleepProgress>,
    pub(crate) sqlite_state: Mutex<Option<crate::persist::sqlite::SaveCursor>>,
    pub(crate) page_source: Option<std::sync::Arc<crate::persist::sqlite::PageSource>>,
}

impl MemoryStore {
    /// Switch search/sleep policy without changing trace data. Runtime-only.
    pub fn set_scalability(&mut self, options: ScalabilityOptions) {
        self.scalability = options;
    }

    /// Re-evaluate structural families after changing runtime scorer or narrator
    /// configuration without changing the trace data.
    pub fn invalidate_family_schedule(&self) {
        if let Some(catalog) = self.family_catalog.lock().unwrap().as_mut() {
            catalog.invalidate();
        }
    }

    pub(crate) fn sync_family_catalog(&self) {
        if let Some(catalog) = self.family_catalog.lock().unwrap().as_mut() {
            catalog.sync(self);
        }
    }

    pub(crate) fn recall_index(&self) -> std::sync::MutexGuard<'_, TraceIndex> {
        let mut index = self.index.lock().unwrap();
        index.sync(&self.traces, self.page_source.as_deref());
        index
    }

    pub(crate) fn indexed_has_subject(
        &self,
        factual: bool,
        contains: impl Fn(&str) -> bool,
    ) -> bool {
        self.recall_index().has_subject(factual, contains)
    }

    pub(crate) fn indexed_factual_ids(&self, query: &str) -> Vec<String> {
        let index = self.recall_index();
        let reader = index.reader(self.page_source.as_deref());
        index.factual_candidates(reader.as_ref(), query)
    }

    pub(crate) fn indexed_novelty(&self, query: &str) -> f32 {
        let index = self.recall_index();
        let reader = index.reader(self.page_source.as_deref());
        index.novelty(reader.as_ref(), query)
    }

    pub(crate) fn indexed_candidates(&self, query: &str, embedding: &[f32]) -> Vec<String> {
        use std::collections::BTreeSet;
        let quota = self.scalability.candidates_per_lane.clamp(1, 4096);
        let index = self.recall_index();
        let reader = index.reader(self.page_source.as_deref());
        let seeds = index.candidates(&self.traces, reader.as_ref(), query, embedding, quota);
        drop(reader);
        if self.scalability.sparse_links && !self.skip_cue_links {
            self.traces.prefetch_pages(seeds.iter().map(String::as_str));
        }
        let visible = |id: &str| index.live(id);
        let mut related = BTreeSet::new();
        let now = crate::now_secs();
        let mut learned = Vec::new();
        for ((a, b), association) in &self.associations.pairs {
            let neighbor = if seeds.contains(a) {
                Some(b)
            } else if seeds.contains(b) {
                Some(a)
            } else {
                None
            };
            if let Some(id) = neighbor {
                let weight = association.weight_at(now);
                if weight >= 0.05 && visible(id) && !seeds.contains(id) {
                    learned.push((weight, id.clone()));
                }
            }
        }
        learned.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let mut out = seeds.clone();
        out.extend(learned.into_iter().take(quota).map(|(_, id)| id));
        for id in &seeds {
            if let Some(neighbors) = self.edges.get(id) {
                related.extend(
                    neighbors
                        .iter()
                        .filter(|n| visible(n) && !out.contains(*n))
                        .cloned(),
                );
            }
            if self.scalability.sparse_links && !self.skip_cue_links {
                if let Some(trace) = self.traces.get(id) {
                    for cue in &trace.cues {
                        if let Some(members) = index.cue_members(&cue.to_ascii_lowercase()) {
                            related.extend(
                                members
                                    .iter()
                                    .filter(|n| {
                                        !out.contains(*n)
                                            && visible(n)
                                            && (trace.schema.is_none()
                                                || index.schema_of(n) != trace.schema.as_deref())
                                    })
                                    .take(quota)
                                    .cloned(),
                            );
                        }
                    }
                }
            }
        }
        out.extend(related.into_iter().take(quota));
        // A separate lane for strong, independently supported identity axioms.
        let mut supported = Vec::new();
        for axiom in self.living_axioms() {
            for id in &axiom.support_trace_ids {
                if visible(id) && !out.contains(id) {
                    supported.push((axiom.strength, id.clone()));
                }
            }
        }
        supported.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        out.extend(supported.into_iter().take(quota).map(|(_, id)| id));
        out.into_iter().collect()
    }

    /// The implicit shared-cue membership is rebuilt from current live traces.
    pub(crate) fn sparse_cue_neighbors(&self, id: &str, cap: usize) -> Vec<String> {
        use std::collections::BTreeSet;
        let Some(trace) = self.traces.get(id) else {
            return Vec::new();
        };
        let index = self.recall_index();
        let mut out = BTreeSet::new();
        for cue in &trace.cues {
            if let Some(members) = index.cue_members(&cue.to_ascii_lowercase()) {
                out.extend(
                    members
                        .iter()
                        .filter(|other| {
                            other.as_str() != id
                                && index.live(other)
                                && (trace.schema.is_none()
                                    || index.schema_of(other) != trace.schema.as_deref())
                        })
                        .take(cap)
                        .cloned(),
                );
            }
        }
        out.into_iter().take(cap).collect()
    }

    pub(crate) fn rewrite_candidates(
        &self,
        id: &str,
        query: &str,
        embedding: &[f32],
    ) -> Vec<String> {
        let quota = self.scalability.candidates_per_lane.clamp(1, 4096);
        let mut candidates: std::collections::BTreeSet<_> = self
            .indexed_candidates(query, embedding)
            .into_iter()
            .collect();
        if let Some(schema) = self.traces.get(id).and_then(|t| t.schema.as_deref()) {
            let index = self.recall_index();
            if let Some(members) = index.schema_members(schema) {
                candidates.extend(
                    members
                        .iter()
                        .filter(|n| n.as_str() != id)
                        .take(quota)
                        .cloned(),
                );
            }
        }
        candidates.into_iter().collect()
    }

    pub(crate) fn indexed_schema_ids(&self, schema: &str) -> Vec<String> {
        let index = self.recall_index();
        index
            .schema_members(schema)
            .map(|ids| ids.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub(crate) fn propositions(&self) -> impl Iterator<Item = &MemoryTrace> {
        self.traces
            .resident()
            .filter_map(|(_, t)| (t.personal.role != crate::SelfRole::Episode).then_some(t))
            .chain(
                self.traces
                    .page_headers()
                    .filter(|(_, h)| h.proposition)
                    .filter_map(move |(id, _)| self.traces.get(id)),
            )
    }

    pub(crate) fn latent_traces(&self) -> impl Iterator<Item = &MemoryTrace> {
        self.traces
            .resident()
            .filter_map(|(_, t)| (t.status == crate::TraceStatus::Latent).then_some(t))
            .chain(
                self.traces
                    .page_headers()
                    .filter(|(_, h)| h.status == Some(crate::TraceStatus::Latent))
                    .filter_map(move |(id, _)| self.traces.get(id)),
            )
    }

    /// Oldest due trace first. Persisted consolidation timestamps allow resume.
    pub(crate) fn weather_ids(&self, now: u64) -> Vec<String> {
        if self.scalability.weather_budget == 0 {
            return self.active_ids();
        }
        let mut ids = self.weather_due_ids(now);
        ids.truncate(self.scalability.weather_budget);
        ids
    }

    pub(crate) fn weather_due_ids(&self, now: u64) -> Vec<String> {
        let mut due: Vec<_> = self
            .traces
            .resident()
            .map(|(id, t)| (id, t.created_at, t.last_consolidated_at))
            .chain(
                self.traces
                    .page_headers()
                    .map(|(id, h)| (id, h.created, h.consolidated)),
            )
            .filter(|(_, _, at)| at.map_or(true, |v| now.saturating_sub(v) >= 86_400))
            .map(|(id, created, at)| (at.unwrap_or(created.saturating_sub(86_400)), id))
            .collect();
        due.sort_unstable();
        due.into_iter().map(|(_, id)| id.clone()).collect()
    }

    pub fn new() -> Self {
        Self {
            embedding_space: Some("hash96-v1".into()),
            ..Self::default()
        }
    }

    /// Backend changes rebuild vectors; equal dimensions do not establish a common space.
    pub fn reindex(&mut self, embedder: &dyn crate::encode::embed::Embedder) {
        for id in self.active_ids() {
            let t = self.traces.get_mut(&id).unwrap();
            t.embedding = embedder.embed(&t.gist);
        }
        self.embedding_space = Some(embedder.space_id());
    }

    pub fn add_archive(&mut self, record: ArchiveRecord) -> String {
        let id = record.id.clone();
        self.archives.insert(id.clone(), record);
        id
    }

    pub fn add_trace(&mut self, trace: MemoryTrace) -> String {
        let id = trace.id.clone();
        if trace.channel == Channel::Selfhood {
            self.pending_night.push(id.clone());
        }
        self.traces.insert(id.clone(), trace);
        id
    }

    pub fn add_axiom(&mut self, axiom: IdentityAxiom) -> String {
        let id = axiom.id.clone();
        self.axioms.insert(id.clone(), axiom);
        id
    }

    pub fn link(&mut self, a: &str, b: &str) {
        if a == b {
            return;
        }
        self.edges
            .entry(a.to_string())
            .or_default()
            .insert(b.to_string());
        self.edges
            .entry(b.to_string())
            .or_default()
            .insert(a.to_string());
    }

    pub fn active_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.traces.values().map(|t| t.id.clone()).collect();
        ids.sort_by(|a, b| {
            let ta = &self.traces[a];
            let tb = &self.traces[b];
            let ca = if ta.core.is_empty() {
                &ta.gist
            } else {
                &ta.core
            };
            let cb = if tb.core.is_empty() {
                &tb.gist
            } else {
                &tb.core
            };
            ca.cmp(cb).then(a.cmp(b))
        });
        ids
    }

    /// New Selfhood hours since the last deep night (all of them if none yet).
    pub fn hours_since_deep(&self) -> Vec<&MemoryTrace> {
        if !self.pending_night.is_empty() {
            let mut hours: Vec<&MemoryTrace> = self
                .pending_night
                .iter()
                .filter_map(|id| self.traces.get(id))
                .filter(|t| t.channel == Channel::Selfhood)
                .collect();
            hours.sort_by(|a, b| a.id.cmp(&b.id));
            return hours;
        }
        let since = self.last_deep_at.unwrap_or(0);
        let mut hours: Vec<&MemoryTrace> = self
            .traces
            .resident()
            .map(|(_, t)| t)
            .chain(
                self.traces
                    .page_headers()
                    .filter(|(_, h)| h.created > since)
                    .filter_map(move |(id, _)| self.traces.get(id)),
            )
            .filter(|t| t.channel == Channel::Selfhood && t.created_at > since)
            .collect();
        hours.sort_by(|a, b| a.id.cmp(&b.id));
        hours
    }

    pub fn night_charge(&self) -> f32 {
        self.hours_since_deep()
            .iter()
            .map(|t| t.arousal + t.disgust)
            .sum()
    }

    /// Marked ids, same-schema siblings, merge edges, axiom supports that touch the set.
    pub fn lineage(&self, marked: &[String]) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut q: VecDeque<String> = VecDeque::new();
        for id in marked {
            if seen.insert(id.clone()) {
                q.push_back(id.clone());
                out.push(id.clone());
            }
        }
        let mut schemas: Vec<String> = Vec::new();
        for id in marked {
            if let Some(s) = self.traces.get(id).and_then(|t| t.schema.clone()) {
                if !s.is_empty() && !schemas.iter().any(|x| x == &s) {
                    schemas.push(s);
                }
            }
        }
        for t in self.traces.values() {
            let Some(s) = t.schema.as_ref() else { continue };
            if schemas.iter().any(|x| x == s) && seen.insert(t.id.clone()) {
                q.push_back(t.id.clone());
                out.push(t.id.clone());
            }
        }
        // Schema/cue membership acts as an implicit hyperedge. Visit each
        // membership list once instead of allocating or traversing a clique.
        let mut sparse = if self.scalability.sparse_links && !self.skip_cue_links {
            Some(self.recall_index())
        } else {
            None
        };
        let mut seen_schemas = HashSet::new();
        let mut seen_cues = HashSet::new();
        while let Some(id) = q.pop_front() {
            if let (Some(index), Some(trace)) = (sparse.as_mut(), self.traces.get(&id)) {
                if let Some(schema) = &trace.schema {
                    if seen_schemas.insert(schema.clone()) {
                        if let Some(members) = index.schema_members(schema) {
                            for n in members {
                                if seen.insert(n.clone()) {
                                    q.push_back(n.clone());
                                    out.push(n.clone());
                                }
                            }
                        }
                    }
                }
                for cue in &trace.cues {
                    let key = cue.to_ascii_lowercase();
                    if seen_cues.insert(key.clone()) {
                        if let Some(members) = index.cue_members(&key) {
                            for n in members {
                                if seen.insert(n.clone()) {
                                    q.push_back(n.clone());
                                    out.push(n.clone());
                                }
                            }
                        }
                    }
                }
            }
            if let Some(neigh) = self.edges.get(&id) {
                for n in neigh {
                    if seen.insert(n.clone()) {
                        q.push_back(n.clone());
                        out.push(n.clone());
                    }
                }
            }
            for a in self.axioms.values() {
                if a.support_trace_ids.iter().any(|s| s == &id) {
                    for s in &a.support_trace_ids {
                        if seen.insert(s.clone()) {
                            q.push_back(s.clone());
                            out.push(s.clone());
                        }
                    }
                }
            }
        }
        out
    }

    /// Withhold mixed-support statements intact until their support is unsuppressed.
    pub fn axiom_available(&self, axiom: &IdentityAxiom) -> bool {
        axiom.superseded_by.is_none()
            && !axiom
                .support_trace_ids
                .iter()
                .any(|id| self.trace_suppressed(id))
            && (!crate::dream::ladder::is_contextual_trait(axiom)
                || crate::dream::ladder::contextual_trait_available(self, axiom))
    }

    fn trace_suppressed(&self, id: &str) -> bool {
        self.traces
            .page_header(id)
            .and_then(|header| header.suppressed)
            .unwrap_or_else(|| self.traces.get(id).is_some_and(|trace| trace.suppressed))
    }

    pub(crate) fn trace_observation_id<'a>(&'a self, id: &'a str) -> Option<&'a str> {
        if let Some(header) = self
            .traces
            .page_header(id)
            .filter(|h| h.suppressed.is_some())
        {
            return Some(header.observation_id.as_deref().unwrap_or(id));
        }
        self.traces
            .get(id)
            .map(|trace| trace.observation_id.as_deref().unwrap_or(&trace.id))
    }

    pub(crate) fn trace_attribution(&self, id: &str) -> Option<crate::core::model::Attribution> {
        self.traces
            .page_header(id)
            .and_then(|header| header.attribution)
            .or_else(|| self.traces.get(id).map(|trace| trace.attribution))
    }

    /// Strongest first, with deterministic content/time/id ties.
    pub fn living_axioms(&self) -> Vec<&IdentityAxiom> {
        let mut axioms: Vec<_> = self
            .axioms
            .values()
            .filter(|a| self.axiom_available(a))
            .collect();
        axioms.sort_by(|a, b| {
            b.strength
                .total_cmp(&a.strength)
                .then(a.statement.cmp(&b.statement))
                .then(a.created_at.cmp(&b.created_at))
                .then(a.id.cmp(&b.id))
        });
        axioms
    }

    /// A cached prototype must not revive a suppressed hub or derived axiom.
    pub fn visible_center(&self, schema: &str) -> Option<&SchemaCenter> {
        self.centers.get(schema).filter(|center| {
            !center
                .hub_id
                .as_ref()
                .is_some_and(|id| self.traces.get(id).is_some_and(|trace| trace.suppressed))
                && !center.axiom_id.as_ref().is_some_and(|id| {
                    self.axioms
                        .get(id)
                        .is_some_and(|axiom| !self.axiom_available(axiom))
                })
        })
    }

    /// Living axiom ids that list this hour as support.
    pub fn living_axiom_ids_for(&self, trace_id: &str) -> Vec<String> {
        let mut ids: Vec<String> = self
            .axioms
            .values()
            .filter(|a| a.support_trace_ids.iter().any(|s| s == trace_id))
            .filter(|a| self.axiom_available(a))
            .map(|a| a.id.clone())
            .collect();
        ids.sort();
        ids
    }

    pub fn max_axiom_strength(&self) -> f32 {
        self.living_axioms()
            .into_iter()
            .map(|a| a.strength)
            .fold(0.0_f32, f32::max)
    }

    /// Drop an hour from the book. The sealed archive stays (tomb).
    pub fn release_trace(&mut self, id: &str) -> Option<MemoryTrace> {
        self.pending_night.retain(|x| x != id);
        for axiom in self.axioms.values_mut() {
            axiom.support_trace_ids.retain(|s| s != id);
        }
        for center in self.centers.values_mut() {
            if center.hub_id.as_deref() == Some(id) {
                center.hub_id = None;
            }
        }
        let trace = self.traces.remove(id)?;
        self.normative.remove(id);
        self.associations.remove_trace(id);
        self.creative.forget(id);
        self.edges.remove(id);
        let neighbors: Vec<_> = self
            .edges
            .iter()
            .filter(|(_, links)| links.contains(id))
            .map(|(key, _)| key.clone())
            .collect();
        for key in neighbors {
            if let Some(links) = self.edges.get_mut(&key) {
                links.remove(id);
            }
        }
        if let Some(aid) = trace.archive_id.clone() {
            let still = self
                .traces
                .resident()
                .any(|(_, t)| t.archive_id.as_deref() == Some(aid.as_str()))
                || self
                    .traces
                    .page_headers()
                    .any(|(_, page)| page.archive_id.as_deref() == Some(aid.as_str()));
            if !still {
                if let Some(a) = self.archives.get_mut(&aid) {
                    a.released_from = Some(trace.id.clone());
                    a.released_at = Some(crate::core::model::now_secs());
                    if a.core.is_empty() {
                        a.core = trace.core.clone();
                    }
                }
            }
        }
        Some(trace)
    }

    /// Sealed verbatim for a living hour or a released tomb. Never a mouth input.
    pub fn archive_verbatim(&self, trace_id: &str) -> Option<&str> {
        if let Some(t) = self.traces.get(trace_id) {
            let aid = t.archive_id.as_ref()?;
            return self.archives.get(aid).map(|a| a.verbatim.as_str());
        }
        if let Some(a) = self.archives.get(trace_id) {
            return Some(a.verbatim.as_str());
        }
        if let Some((_, archive)) = self
            .archives
            .resident()
            .find(|(_, a)| a.released_from.as_deref() == Some(trace_id))
        {
            return Some(archive.verbatim.as_str());
        }
        let source = self
            .page_source
            .as_ref()
            .filter(|_| self.archives.has_disk_records())?;
        source
            .released_archive_ids(trace_id)
            .unwrap_or_else(|e| panic!("SelMem release lookup: {e}"))
            .iter()
            .filter_map(|id| self.archives.get(id))
            .find(|a| a.released_from.as_deref() == Some(trace_id))
            .map(|a| a.verbatim.as_str())
    }

    pub(crate) fn has_talk_archive(&self, event: &str) -> bool {
        let matches = |a: &ArchiveRecord| a.source == "talk" && a.verbatim == event;
        if let Some(source) = self
            .page_source
            .as_ref()
            .filter(|_| self.archives.has_disk_records())
        {
            self.archives.resident().any(|(_, a)| matches(a))
                || source
                    .has_talk_archive(event, |id| self.archives.disk_record_visible(id))
                    .unwrap_or_else(|e| panic!("SelMem talk archive lookup: {e}"))
        } else {
            self.archives.values().any(matches)
        }
    }
}
