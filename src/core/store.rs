use std::collections::{HashMap, HashSet, VecDeque};

use crate::core::model::{ArchiveRecord, Channel, IdentityAxiom, MemoryTrace, SchemaCenter};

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
    pub traces: HashMap<String, MemoryTrace>,
    pub archives: HashMap<String, ArchiveRecord>,
    pub axioms: HashMap<String, IdentityAxiom>,
    pub edges: HashMap<String, HashSet<String>>,
    /// Runtime-only switch for chronological replays with their own retrieval.
    pub skip_cue_links: bool,
    /// Last night that ran merge + ladder. Shallow nights do not stamp this.
    pub last_deep_at: Option<u64>,
    /// Runtime-only. Pairs the merge pass refused under `merge_support_veto`.
    pub merges_refused: u32,
    /// Selfhood hours not yet through a deep night. Survives same-second benches.
    pub pending_night: Vec<String>,
    pub centers: HashMap<String, SchemaCenter>,
    /// Witness labels. Not memory operations. A measurement is not a transformation.
    pub measures: Vec<(String, String)>,
}

impl MemoryStore {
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
            .values()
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
        while let Some(id) = q.pop_front() {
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
                .any(|id| self.traces.get(id).is_some_and(|trace| trace.suppressed))
            && (!crate::dream::ladder::is_contextual_trait(axiom)
                || crate::dream::ladder::contextual_trait_available(self, axiom))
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
        self.edges.remove(id);
        for neigh in self.edges.values_mut() {
            neigh.remove(id);
        }
        if let Some(aid) = trace.archive_id.clone() {
            let still = self
                .traces
                .values()
                .any(|t| t.archive_id.as_deref() == Some(aid.as_str()));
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
        self.archives
            .values()
            .find(|a| a.released_from.as_deref() == Some(trace_id) || a.id == trace_id)
            .map(|a| a.verbatim.as_str())
    }
}
