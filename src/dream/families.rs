//! Durable dependency catalog for incremental structural consolidation.
//! A record describes lived evidence, never sealed archive contents.
use super::ladder;
use crate::core::self_model::incremental::{self as self_work, WorkGroups};
use crate::core::tracked::{Changes, TrackedMap};
use crate::{MemoryStore, MemoryTrace, ScopeStatus, SelfRole};
use std::collections::{BTreeMap, BTreeSet};

const CLEAN_FAMILIES_PER_LANE: usize = 2;

/// Separate signatures keep clock stamps and unrelated affective drift from
/// automatically invalidating every self proposition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FamilyRecord {
    pub keys: Vec<String>,
    pub self_sig: u64,
    pub ladder_sig: u64,
    pub schema_sig: u64,
}

// Stable across process restarts. Not a security hash.
fn fingerprint(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
    })
}

pub(crate) fn facet_watch(facet: &crate::ContextFacet) -> String {
    format!("watch:{facet:?}")
}

fn schema_keys(keys: &mut BTreeSet<String>, schema: &str) {
    keys.insert(format!("center:{schema}"));
    keys.insert(format!("merge:{schema}"));
}

impl FamilyRecord {
    fn trace(t: &MemoryTrace) -> Self {
        let mut work = WorkGroups::new();
        // Keep the scope dependency catalog even when the runtime cut is off.
        self_work::index_trace(&mut work, t, true);
        let mut keys: BTreeSet<_> = work.into_keys().collect();
        if let Some(key) = ladder::family_key(t) {
            keys.insert(key);
            keys.insert(ladder::trace_trait_key(t));
        }
        if t.attribution == crate::Attribution::External
            && !t.channel.verbatim()
            && !t.suppressed
            && !matches!(
                t.status,
                crate::TraceStatus::Latent | crate::TraceStatus::Myth
            )
        {
            keys.insert(format!("interpretation:{}", t.id));
        }
        if let Some(schema) = &t.schema {
            schema_keys(&mut keys, schema);
        }
        if t.personal.role != SelfRole::Episode {
            for id in t.personal.support_ids.iter().chain(&t.personal.counter_ids) {
                keys.insert(format!("ref:{id}"));
            }
            if let Some(parent) = &t.personal.scope_parent {
                keys.insert(format!("ref:{parent}"));
                if let Some(facet) = t.personal.scope_facets.first() {
                    keys.insert(facet_watch(facet));
                }
                if !t.personal.retired
                    && matches!(
                        t.personal.scope_status,
                        ScopeStatus::Candidate | ScopeStatus::Conditional | ScopeStatus::Conflicted
                    )
                {
                    keys.insert("active-scope".into());
                }
            }
        }
        let self_sig = fingerprint(&format!(
            "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{}|{}|{}|{}|{}|{}|{}|{:?}",
            t.personal,
            t.gist,
            t.core,
            t.source,
            t.observation_id,
            t.attribution,
            t.stake_kind,
            t.bearer,
            t.reality.verifiable,
            crate::core::self_model::available(t),
            t.has_observed_excerpt(),
            t.has_host_action_outcome(),
            t.semantic.confidence.to_bits(),
            t.self_relevance.to_bits(),
            self_work::episode_eligible(t),
            t.schema,
        ));
        let ladder_sig = fingerprint(&format!(
            "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{}|{}|{}|{}|{}",
            t.core,
            t.observation_id,
            t.status,
            t.semantic.entities,
            t.attribution,
            t.channel,
            t.valence.to_bits(),
            t.arousal.to_bits(),
            t.self_relevance.to_bits(),
            t.permanence.to_bits(),
            t.suppressed,
        ));
        let schema_sig = fingerprint(&format!(
            "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{}|{}|{}|{}|{}|{}|{}|{}|{:?}|{:?}|{:?}|{:?}|{}|{}|{}|{}",
            t.gist, t.core, t.embedding, t.cues, t.status, t.channel, t.attribution,
            t.personal.role, t.stake_kind, t.valence.to_bits(), t.fidelity.to_bits(),
            t.access.to_bits(), t.anchor.to_bits(), t.rehearsals,
            t.permanence.to_bits(), t.suppressed, t.self_relevance.to_bits(),
            t.bearer, t.loss_kind, t.stake_mark, t.source, t.created_at,
            t.disgust.to_bits(), t.has_observed_excerpt(),
            t.personal.protected_until > crate::now_secs(),
        ));
        let schema_sig = fingerprint(&format!(
            "{schema_sig}|{}",
            t.personal.appraisal.prior_ids.is_empty()
        ));
        Self {
            keys: keys.into_iter().collect(),
            self_sig,
            ladder_sig,
            schema_sig,
        }
    }

    fn axiom(catalog: &FamilyCatalog, store: &MemoryStore, a: &crate::IdentityAxiom) -> Self {
        let mut keys = BTreeSet::new();
        if let Some(schema) = &a.schema {
            keys.insert(format!("center:{schema}"));
        }
        let mut support = Vec::new();
        for id in &a.support_trace_ids {
            keys.insert(format!("axiom-ref:{id}"));
            // Derive context from the current lived support, not archive text.
            if let Some(record) = catalog.records.get(&format!("t:{id}")) {
                keys.extend(
                    record
                        .keys
                        .iter()
                        .filter(|k| k.starts_with("trait:") || k.starts_with("merge:"))
                        .cloned(),
                );
                support.push(record.ladder_sig);
            } else if let Some(t) = store.traces.get(id) {
                keys.insert(ladder::trace_trait_key(t));
            }
        }
        let sig = fingerprint(&format!("{a:?}|{support:?}"));
        Self {
            keys: keys.into_iter().collect(),
            self_sig: 0,
            ladder_sig: sig,
            schema_sig: sig,
        }
    }
}

fn structural(key: &str) -> bool {
    [
        "revision:",
        "action:",
        "scope:",
        "bootstrap:",
        "family:",
        "trait:",
        "center:",
        "merge:",
        "interpretation:",
    ]
    .iter()
    .any(|prefix| key.starts_with(*prefix))
}

fn self_key(key: &str) -> bool {
    ["revision:", "action:", "scope:", "bootstrap:", "facet:"]
        .iter()
        .any(|prefix| key.starts_with(*prefix))
}

#[derive(Default)]
pub(crate) struct FamilyCatalog {
    pub ready: bool,
    pub records: TrackedMap<FamilyRecord>,
    pub dirty: TrackedMap<()>,
    groups: BTreeMap<String, BTreeSet<String>>,
    pub cursors: BTreeMap<String, String>,
    pub policy: String,
}

impl FamilyCatalog {
    pub fn restore_groups(&mut self) {
        self.groups.clear();
        for (owner, record) in &self.records {
            for key in &record.keys {
                self.groups
                    .entry(key.clone())
                    .or_default()
                    .insert(owner.clone());
            }
        }
    }

    fn mark(&mut self, key: &str) {
        if structural(key) && !self.dirty.contains_key(key) {
            self.dirty.insert(key.to_owned(), ());
        }
    }

    pub fn invalidate(&mut self) {
        let keys: Vec<_> = self
            .groups
            .keys()
            .filter(|k| structural(k))
            .cloned()
            .collect();
        for key in keys {
            self.mark(&key);
        }
    }

    pub fn set_policy(&mut self, policy: String) {
        if self.policy != policy {
            self.policy = policy;
            self.invalidate();
        }
    }

    fn mark_dependents(&mut self, index_key: &str) {
        let owners = self.groups.get(index_key).cloned().unwrap_or_default();
        let todo: Vec<_> = owners
            .iter()
            .filter_map(|id| self.records.get(id))
            .flat_map(|r| r.keys.iter().filter(|k| self_key(k)).cloned())
            .collect();
        for key in todo {
            self.mark(&key);
        }
    }

    fn update(&mut self, owner: String, fresh: Option<FamilyRecord>) {
        let old = self.records.get(&owner).cloned();
        if old == fresh {
            return;
        }
        let old_keys = old.as_ref().map(|r| r.keys.as_slice()).unwrap_or_default();
        let new_keys = fresh
            .as_ref()
            .map(|r| r.keys.as_slice())
            .unwrap_or_default();
        let keys: BTreeSet<_> = old_keys.iter().chain(new_keys).cloned().collect();
        let self_changed = old.as_ref().map(|r| r.self_sig) != fresh.as_ref().map(|r| r.self_sig);
        let ladder_changed =
            old.as_ref().map(|r| r.ladder_sig) != fresh.as_ref().map(|r| r.ladder_sig);
        let schema_changed =
            old.as_ref().map(|r| r.schema_sig) != fresh.as_ref().map(|r| r.schema_sig);
        for key in &keys {
            let membership_changed = old_keys.contains(key) != new_keys.contains(key);
            if membership_changed
                || (self_key(key) && self_changed)
                || ((key.starts_with("family:")
                    || key.starts_with("trait:")
                    || key.starts_with("interpretation:"))
                    && ladder_changed)
                || ((key.starts_with("center:") || key.starts_with("merge:")) && schema_changed)
            {
                self.mark(key);
                if let Some(facet) = key.strip_prefix("facet:") {
                    self.mark_dependents(&format!("watch:{facet}"));
                }
            }
        }
        if self_changed || old_keys != new_keys {
            if let Some(id) = owner.strip_prefix("t:") {
                self.mark_dependents(&format!("ref:{id}"));
            }
        }
        for key in old_keys.iter().filter(|k| !new_keys.contains(k)) {
            if let Some(members) = self.groups.get_mut(key) {
                members.remove(&owner);
                if members.is_empty() {
                    self.groups.remove(key);
                }
            }
        }
        for key in new_keys.iter().filter(|k| !old_keys.contains(k)) {
            self.groups
                .entry(key.clone())
                .or_default()
                .insert(owner.clone());
        }
        if let Some(record) = fresh {
            self.records.insert(owner, record);
        } else {
            self.records.remove(&owner);
        }
    }

    /// Action readouts use current (not merely stored) accessibility. Time
    /// due evidence schedules its affected action contexts before weather.
    pub fn mark_time_due(&mut self, ids: &[String]) {
        for id in ids {
            let mut owners = self
                .groups
                .get(&format!("ref:{id}"))
                .cloned()
                .unwrap_or_default();
            owners.insert(format!("t:{id}"));
            let keys: Vec<_> = owners
                .iter()
                .filter_map(|owner| self.records.get(owner))
                .flat_map(|r| r.keys.iter().filter(|k| k.starts_with("action:")).cloned())
                .collect();
            for key in keys {
                self.mark(&key);
            }
        }
    }

    pub fn index_trace(&mut self, t: &MemoryTrace) {
        self.update(format!("t:{}", t.id), Some(FamilyRecord::trace(t)));
    }

    pub fn index_axioms(&mut self, store: &MemoryStore) {
        if !self.ready {
            for schema in store.centers.keys() {
                self.mark(&format!("center:{schema}"));
            }
        }
        for a in store.axioms.values() {
            let record = FamilyRecord::axiom(self, store, a);
            self.update(format!("a:{}", a.id), Some(record));
        }
    }

    /// The map journals include direct public trace edits, suppression,
    /// forgetting, merge, release and consolidation, not just ingestion.
    pub fn sync(&mut self, store: &MemoryStore) {
        if !self.ready {
            return;
        }
        let mut linked_axioms = BTreeSet::new();
        match store.traces.pending_save() {
            Changes::All => {
                linked_axioms.extend(store.axioms.keys().cloned());
                let removed: Vec<_> = self
                    .records
                    .keys()
                    .filter_map(|id| id.strip_prefix("t:"))
                    .filter(|id| !store.traces.contains_key(*id))
                    .map(str::to_owned)
                    .collect();
                for id in removed {
                    self.update(format!("t:{id}"), None);
                }
                for trace in store.traces.values() {
                    self.index_trace(trace);
                }
            }
            Changes::Keys(ids) => {
                for id in ids {
                    if let Some(owners) = self.groups.get(&format!("axiom-ref:{id}")) {
                        linked_axioms.extend(
                            owners
                                .iter()
                                .filter_map(|owner| owner.strip_prefix("a:"))
                                .map(str::to_owned),
                        );
                    }
                    if let Some(t) = store.traces.get(&id) {
                        self.index_trace(t);
                    } else {
                        self.update(format!("t:{id}"), None);
                    }
                }
            }
        }
        match store.axioms.pending_save() {
            Changes::All => {
                let removed: Vec<_> = self
                    .records
                    .keys()
                    .filter_map(|id| id.strip_prefix("a:"))
                    .filter(|id| !store.axioms.contains_key(*id))
                    .map(str::to_owned)
                    .collect();
                for id in removed {
                    self.update(format!("a:{id}"), None);
                }
                self.index_axioms(store);
            }
            Changes::Keys(ids) => {
                linked_axioms.extend(ids);
                for id in linked_axioms {
                    let record = store
                        .axioms
                        .get(&id)
                        .map(|a| FamilyRecord::axiom(self, store, a));
                    self.update(format!("a:{id}"), record);
                }
            }
        }
        // Co-recall learning can change action eligibility without a trace
        // mutation. Track the bounded active graph, including threshold decay.
        let mut keys = BTreeSet::new();
        let now = crate::now_secs();
        let mut active = Vec::new();
        if store.associations.reconstruct {
            for ((a, b), link) in &store.associations.pairs {
                if link.weight_at(now) < 0.05 {
                    continue;
                }
                active.push((a, b));
                for id in [a, b] {
                    if let Some(record) = self.records.get(&format!("t:{id}")) {
                        keys.extend(
                            record
                                .keys
                                .iter()
                                .filter(|k| k.starts_with("action:"))
                                .cloned(),
                        );
                    }
                }
            }
        }
        let record = FamilyRecord {
            keys: keys.into_iter().collect(),
            self_sig: fingerprint(&format!("{active:?}")),
            ladder_sig: 0,
            schema_sig: 0,
        };
        self.update("association:active".into(), Some(record));
    }

    pub fn axiom_members(&self, key: &str) -> Vec<String> {
        self.groups
            .get(key)
            .into_iter()
            .flatten()
            .filter_map(|id| id.strip_prefix("a:").map(str::to_owned))
            .collect()
    }

    pub fn members(&self, key: &str) -> Vec<String> {
        self.groups
            .get(key)
            .into_iter()
            .flatten()
            .filter_map(|id| id.strip_prefix("t:").map(str::to_owned))
            .collect()
    }

    pub fn scope_count(&self) -> usize {
        self.groups.get("active-scope").map_or(0, BTreeSet::len)
    }

    pub fn self_groups(&self, store: &MemoryStore, key: &str) -> WorkGroups {
        let ids = self.members(key);
        let mut result = WorkGroups::new();
        if key.starts_with("scope:") {
            for id in &ids {
                if let Some(t) = store.traces.get(id) {
                    if t.personal.scope_parent.is_some() {
                        if let Some(facet) = t.personal.scope_facets.first() {
                            let facet = format!("facet:{facet:?}");
                            result
                                .entry(facet.clone())
                                .or_insert_with(|| self.members(&facet));
                        }
                    }
                }
            }
        }
        result.insert(key.to_owned(), ids);
        result
    }

    /// Dirty work is removed only when assigned to a durable stage queue.
    /// Two clean families per lane are revisited in a persistent round robin,
    /// even if there is no new external evidence. New changes requeue work.
    pub fn select(&mut self, prefix: &str) -> Vec<String> {
        let mut work: BTreeSet<_> = self
            .dirty
            .keys()
            .filter(|k| k.starts_with(prefix))
            .cloned()
            .collect();
        for key in &work {
            self.dirty.remove(key);
        }
        let cursor = self
            .cursors
            .get(prefix)
            .cloned()
            .unwrap_or_else(|| prefix.to_owned());
        let mut selected = Vec::new();
        for (key, _) in self
            .groups
            .range(cursor.clone()..)
            .take_while(|(k, _)| k.starts_with(prefix))
            .filter(|(k, _)| k.as_str() > cursor.as_str())
            .chain(
                self.groups
                    .range(prefix.to_owned()..)
                    .take_while(|(k, _)| k.starts_with(prefix) && k.as_str() <= cursor.as_str()),
            )
        {
            if !work.contains(key) {
                selected.push(key.clone());
                if selected.len() == CLEAN_FAMILIES_PER_LANE {
                    break;
                }
            }
        }
        if let Some(last) = selected.last() {
            self.cursors.insert(prefix.to_owned(), last.clone());
        }
        work.extend(selected);
        work.into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(keys: &[&str], sig: u64) -> FamilyRecord {
        FamilyRecord {
            keys: keys.iter().map(|k| (*k).to_owned()).collect(),
            self_sig: sig,
            ladder_sig: sig,
            schema_sig: sig,
        }
    }

    #[test]
    fn dirty_work_preserves_complete_members_and_clean_rotation() {
        let mut catalog = FamilyCatalog::default();
        for n in 0..8 {
            let key = format!("family:{n}");
            catalog.update(format!("t:{n}"), Some(record(&[&key], 1)));
        }
        catalog.update("t:extra".into(), Some(record(&["family:7"], 1)));
        assert_eq!(catalog.select("family:").len(), 8);
        assert_eq!(catalog.members("family:7"), vec!["7", "extra"]);
        assert_eq!(catalog.select("family:"), vec!["family:0", "family:1"]);
        catalog.update("t:7".into(), Some(record(&["family:7"], 2)));
        assert_eq!(
            catalog.select("family:"),
            vec!["family:2", "family:3", "family:7"]
        );
        catalog.update("t:extra".into(), None);
        assert!(catalog.dirty.contains_key("family:7"));
        assert_eq!(catalog.members("family:7"), vec!["7"]);
    }

    #[test]
    fn disappearing_support_and_cross_schema_facets_invalidate_dependents() {
        let mut catalog = FamilyCatalog::default();
        catalog.update(
            "t:original".into(),
            Some(record(&["facet:shared", "center:x"], 1)),
        );
        catalog.update(
            "t:belief".into(),
            Some(record(
                &[
                    "revision:belief",
                    "scope:parent",
                    "ref:original",
                    "watch:shared",
                ],
                1,
            )),
        );
        catalog.update(
            "t:unrelated".into(),
            Some(record(&["revision:unrelated"], 1)),
        );
        catalog.dirty.clear();
        // New evidence matches a facet even though its schema differs.
        catalog.update(
            "t:other".into(),
            Some(record(&["facet:shared", "center:y"], 1)),
        );
        assert!(catalog.dirty.contains_key("scope:parent"));
        assert!(!catalog.dirty.contains_key("revision:unrelated"));
        catalog.dirty.clear();
        // Removing the original observation also invalidates its proposition.
        catalog.update("t:original".into(), None);
        assert!(catalog.dirty.contains_key("revision:belief"));
        assert!(catalog.dirty.contains_key("scope:parent"));
        assert!(catalog.dirty.contains_key("center:x"));
    }

    #[test]
    fn clock_stamp_alone_does_not_dirty_evidence() {
        let mut memory = crate::SelectiveMemory::new(crate::EntityProfile::new("signatures"));
        memory.profile.encode_threshold = 0.0;
        let id = memory
            .live("I examined the blue notebook.")
            .trace_id
            .unwrap();
        let trace = memory.store.traces.get_mut(&id).unwrap();
        let before = FamilyRecord::trace(trace);
        trace.last_consolidated_at = Some(42);
        assert_eq!(FamilyRecord::trace(trace), before);
        trace.valence = if trace.valence > 0.0 { -0.5 } else { 0.5 };
        let after = FamilyRecord::trace(trace);
        assert_eq!(before.self_sig, after.self_sig);
        assert_ne!(before.ladder_sig, after.ladder_sig);
        assert_ne!(before.schema_sig, after.schema_sig);
    }
}
