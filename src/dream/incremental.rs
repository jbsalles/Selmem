//! Resumable sleep. Trace-local work is bounded and reductions operate on
//! complete dependency families, with a durable catalog of evidence IDs.
use super::{centers, confab, ladder, merge, release, rewrite, singularite, weather, NightKind};
use crate::core::self_model::incremental::{self as self_work, WorkGroups};
use crate::encode::embed::Embedder;
use crate::recall::{narrator::Narrator, PropositionScorer};
use crate::{EntityProfile, MemoryStore, OrganCut, TraceStatus};
use std::io;

const PHASES: [&str; 10] = [
    "self-model",
    "weather",
    "confab",
    "ladder",
    "centers",
    "gravitate",
    "rewrite",
    "merge",
    "release",
    "anchors",
];
const SELF_STAGES: [&str; 7] = [
    "self-index",
    "self-revise",
    "self-actions",
    "self-scope-update",
    "self-scope-recover",
    "self-scope-propose",
    "self-bootstrap",
];
const LADDER_STAGES: [&str; 6] = [
    "ladder-index",
    "ladder-prior",
    "ladder-family",
    "ladder-trait-index",
    "ladder-trait",
    "ladder-decay",
];

#[derive(Debug)]
pub(crate) struct SleepProgress {
    deep: bool,
    started: u64,
    phase: usize,
    stage: usize,
    offset: usize,
    queue: Vec<String>,
    latent: Vec<String>,
    pending: Vec<String>,
    groups: WorkGroups,
    scope_count: usize,
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid incremental sleep checkpoint",
    )
}

fn encode_list(xs: &[String]) -> String {
    xs.iter()
        .map(|x| {
            let mut out = String::from("x");
            use std::fmt::Write;
            for b in x.as_bytes() {
                write!(&mut out, "{b:02x}").unwrap();
            }
            out
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn decode_list(s: &str) -> io::Result<Vec<String>> {
    if s.is_empty() {
        return Ok(Vec::new());
    }
    s.split(',')
        .map(|x| {
            let x = x.strip_prefix('x').ok_or_else(invalid)?;
            if x.len() % 2 != 0 || !x.is_ascii() {
                return Err(invalid());
            }
            let bytes = (0..x.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&x[i..i + 2], 16).map_err(|_| invalid()))
                .collect::<io::Result<Vec<_>>>()?;
            String::from_utf8(bytes).map_err(|_| invalid())
        })
        .collect()
}

fn encode_groups(groups: &WorkGroups) -> String {
    groups
        .iter()
        .map(|(key, ids)| {
            format!(
                "{};{}",
                encode_list(std::slice::from_ref(key)),
                encode_list(ids)
            )
        })
        .collect::<Vec<_>>()
        .join("|")
}

fn decode_groups(s: &str) -> io::Result<WorkGroups> {
    let mut groups = WorkGroups::new();
    if s.is_empty() {
        return Ok(groups);
    }
    for entry in s.split('|') {
        let (key, ids) = entry.split_once(';').ok_or_else(invalid)?;
        let mut keys = decode_list(key)?;
        if keys.len() != 1 {
            return Err(invalid());
        }
        let key = keys.pop().ok_or_else(invalid)?;
        if groups.insert(key, decode_list(ids)?).is_some() {
            return Err(invalid());
        }
    }
    Ok(groups)
}

impl SleepProgress {
    pub(crate) fn encode(&self) -> String {
        format!(
            "2\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            self.deep as u8,
            self.started,
            self.phase,
            self.offset,
            encode_list(&self.queue),
            encode_list(&self.latent),
            encode_list(&self.pending),
            self.stage,
            self.scope_count,
            encode_groups(&self.groups)
        )
    }

    pub(crate) fn decode(s: &str) -> io::Result<Option<Self>> {
        if s.is_empty() {
            return Ok(None);
        }
        let v: Vec<_> = s.split('\t').collect();
        let legacy = v.len() == 8 && v[0] == "1";
        if (!legacy && !(v.len() == 11 && v[0] == "2")) || !matches!(v[1], "0" | "1") {
            return Err(invalid());
        }
        let x = Self {
            deep: v[1] == "1",
            started: v[2].parse().map_err(|_| invalid())?,
            phase: v[3].parse().map_err(|_| invalid())?,
            offset: v[4].parse().map_err(|_| invalid())?,
            queue: decode_list(v[5])?,
            latent: decode_list(v[6])?,
            pending: decode_list(v[7])?,
            stage: if legacy {
                0
            } else {
                v[8].parse().map_err(|_| invalid())?
            },
            scope_count: if legacy {
                0
            } else {
                v[9].parse().map_err(|_| invalid())?
            },
            groups: if legacy {
                WorkGroups::new()
            } else {
                decode_groups(v[10])?
            },
        };
        if x.phase >= PHASES.len() || x.offset > x.queue.len() || x.stage >= stage_count(x.phase) {
            return Err(invalid());
        }
        Ok(Some(x))
    }
}

/// Counters describe this checkpoint, not a cumulative simulated night.
#[derive(Clone, Debug)]
pub struct SleepStep {
    pub phase: &'static str,
    pub kind: NightKind,
    pub processed: usize,
    pub remaining: usize,
    pub completed: bool,
    pub weathered: u32,
    pub faded: u32,
    pub rewritten: u32,
    pub merged: u32,
    pub released: u32,
}

fn keys(store: &MemoryStore) -> Vec<String> {
    let mut ids: Vec<_> = store.traces.keys().cloned().collect();
    ids.sort();
    ids
}

fn axiom_keys(store: &MemoryStore) -> Vec<String> {
    let mut ids: Vec<_> = store.axioms.keys().cloned().collect();
    ids.sort();
    ids
}

fn schemas(store: &MemoryStore) -> Vec<String> {
    let set: std::collections::BTreeSet<_> = store
        .traces
        .resident()
        .filter_map(|(_, t)| t.schema.clone())
        .chain(
            store
                .traces
                .page_headers()
                .filter_map(|(_, h)| h.schema.clone()),
        )
        .collect();
    set.into_iter().collect()
}

fn schema_ids(store: &MemoryStore, schema: &str) -> Vec<String> {
    store.indexed_schema_ids(schema)
}

fn groups_with(state: &SleepProgress, prefix: &str) -> Vec<String> {
    state
        .groups
        .keys()
        .filter(|key| key.starts_with(prefix))
        .cloned()
        .collect()
}

fn stage_count(phase: usize) -> usize {
    match phase {
        0 => SELF_STAGES.len(),
        3 => LADDER_STAGES.len(),
        _ => 1,
    }
}

fn phase_name(phase: usize, stage: usize) -> &'static str {
    match phase {
        0 => SELF_STAGES[stage],
        3 => LADDER_STAGES[stage],
        _ => PHASES[phase],
    }
}

fn queue(store: &MemoryStore, state: &SleepProgress, cut: OrganCut) -> Vec<String> {
    match (state.phase, state.stage) {
        (0, _) if !store.self_policy.consolidation => Vec::new(),
        (0, 0) => keys(store),
        (0, 1) => groups_with(state, "revision:"),
        (0, 2) => groups_with(state, "action:"),
        (0, 3..=5) => groups_with(state, "scope:"),
        (0, 6) => groups_with(state, "bootstrap:"),
        (1, _) => store.weather_due_ids(state.started),
        (2 | 5 | 6 | 9, _) => keys(store),
        (3, _) if !cut.ladder => Vec::new(),
        (3, 0) => keys(store),
        (3, 1 | 3) => axiom_keys(store),
        (3, 2) => groups_with(state, "family:"),
        (3, 4) => groups_with(state, "trait:"),
        (3, 5) => groups_with(state, "decay:"),
        (4, _) => schemas(store)
            .into_iter()
            .chain(store.centers.keys().cloned())
            .chain(store.axioms.values().filter_map(|a| a.schema.clone()))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect(),
        (7, _) => schemas(store),
        (8, _) => state.latent.clone(),
        _ => Vec::new(),
    }
}

pub(crate) fn step(
    store: &mut MemoryStore,
    profile: &EntityProfile,
    narrator: &dyn Narrator,
    embedder: &dyn Embedder,
    cut: OrganCut,
    scorer: &dyn PropositionScorer,
    units: usize,
    force_deep: bool,
) -> SleepStep {
    let mut state = store.sleep_progress.take().unwrap_or_else(|| {
        let deep = force_deep || super::evaluate_budget(store, profile).kind == NightKind::Deep;
        let mut latent: Vec<_> = store
            .traces
            .resident()
            .filter(|(_, t)| t.status == TraceStatus::Latent)
            .map(|(id, _)| id.clone())
            .chain(
                store
                    .traces
                    .page_headers()
                    .filter(|(_, h)| h.status == Some(TraceStatus::Latent))
                    .map(|(id, _)| id.clone()),
            )
            .collect();
        latent.sort();
        store.self_consolidation_audit.clear();
        let mut state = SleepProgress {
            deep,
            started: crate::now_secs(),
            phase: 0,
            stage: 0,
            offset: 0,
            queue: Vec::new(),
            latent,
            pending: store.pending_night.clone(),
            groups: WorkGroups::new(),
            scope_count: 0,
        };
        state.queue = queue(store, &state, cut);
        state
    });
    let (phase, stage) = (state.phase, state.stage);
    // Version 1 saved empty queues before the atomic self/ladder passes.
    // They now initialize a real scan without replaying an already finished pass.
    if matches!(phase, 0 | 3) && stage == 0 && state.queue.is_empty() && state.offset == 0 {
        state.queue = queue(store, &state, cut);
    }
    let kind = if state.deep {
        NightKind::Deep
    } else {
        NightKind::Shallow
    };
    let mut report = SleepStep {
        phase: phase_name(phase, stage),
        kind,
        processed: 0,
        remaining: 0,
        completed: false,
        weathered: 0,
        faded: 0,
        rewritten: 0,
        merged: 0,
        released: 0,
    };
    // Index scans take trace-sized budgets; reducers take one complete
    // dependency family, not a truncated sample or an arbitrary ID slice.
    let limit = match (phase, stage) {
        (0, 1..=6) | (3, 2 | 4 | 5) | (4 | 7, _) => 1,
        (6, _) => units.min(6),
        _ => units,
    }
    .max(1);
    let end = state.offset.saturating_add(limit).min(state.queue.len());
    let batch = state.queue[state.offset..end].to_vec();
    match (phase, stage) {
        (0, 0) => {
            let scoped = store.contextual_scope.enabled;
            for id in &batch {
                if let Some(t) = store.traces.get(id) {
                    self_work::index_trace(&mut state.groups, t, scoped);
                }
            }
        }
        (0, 1..=6) => {
            for key in &batch {
                self_work::process(
                    store,
                    key,
                    stage,
                    &state.groups,
                    profile,
                    narrator,
                    embedder,
                    scorer,
                    &mut state.scope_count,
                );
            }
        }
        (1, _) => {
            let ids: Vec<_> = batch
                .iter()
                .filter(|id| store.traces.contains_key(*id))
                .cloned()
                .collect();
            singularite::age_anchors_selected(store, &ids);
            let r = weather::run_selected(store, profile, &ids);
            report.weathered = r.weathered;
            report.faded = r.faded;
        }
        (2, _) => {
            for id in &batch {
                confab::fill_if_hole(store, id, profile);
            }
        }
        (3, 0) => {
            crate::recall::interpretation::consolidate_ids(store, &batch);
            for id in &batch {
                if let Some(key) = store.traces.get(id).and_then(ladder::family_key) {
                    state.groups.entry(key).or_default().push(id.clone());
                }
            }
        }
        (3, 1) => {
            for id in &batch {
                if store
                    .axioms
                    .get(id)
                    .is_some_and(|a| store.axiom_available(a))
                {
                    state.groups.entry(format!("decay:{id}")).or_default();
                }
            }
        }
        (3, 2) => {
            for key in &batch {
                if let Some(ids) = state.groups.get(key) {
                    ladder::run_family(store, ids);
                }
            }
        }
        (3, 3) => {
            for id in &batch {
                if let Some(key) = ladder::trait_key(store, id) {
                    state.groups.entry(key).or_default().push(id.clone());
                }
            }
        }
        (3, 4) => {
            for key in &batch {
                if let Some(ids) = state.groups.get(key) {
                    ladder::run_trait_group(store, ids);
                }
            }
        }
        (3, 5) => {
            for key in &batch {
                ladder::rust_one(store, key.strip_prefix("decay:").expect("decay key"));
            }
        }
        (4, _) => {
            for schema in &batch {
                let ids = schema_ids(store, schema);
                centers::refresh_schema(store, schema, &ids);
            }
        }
        (5, _) => report.rewritten = centers::gravitate_ids(store, Some(&batch)),
        (6, _) => {
            report.rewritten = rewrite::run_report_ids(
                store,
                profile,
                narrator,
                embedder,
                cut.ground,
                scorer,
                Some(&batch),
            )
            .rewritten
        }
        (7, _) => {
            for schema in &batch {
                let ids = schema_ids(store, schema);
                report.merged +=
                    merge::run_ids(store, profile, embedder, cut.merge_support_veto, Some(&ids));
            }
        }
        (8, _) => report.released = release::run(store, &batch.iter().cloned().collect()),
        (9, _) => singularite::update_anchors_selected(store, &batch, false),
        _ => unreachable!(),
    }
    report.processed = batch.len();
    state.offset = end;
    report.remaining = state.queue.len() - end;
    if end == state.queue.len() {
        state.offset = 0;
        if stage + 1 < stage_count(phase) {
            state.stage += 1;
        } else {
            state.groups.clear();
            state.scope_count = 0;
            state.stage = 0;
            state.phase = if phase == 1 && !state.deep {
                8
            } else {
                phase + 1
            };
        }
        if state.phase == PHASES.len() {
            if state.deep {
                let consumed: std::collections::HashSet<_> =
                    state.pending.iter().cloned().collect();
                store.pending_night.retain(|id| !consumed.contains(id));
                store.last_deep_at = Some(state.started);
            }
            report.completed = true;
        } else {
            state.queue = queue(store, &state, cut);
        }
    }
    if !report.completed {
        store.sleep_progress = Some(state);
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_two_roundtrip_preserves_cross_context_catalog() {
        let mut state = SleepProgress {
            deep: true,
            started: 42,
            phase: 0,
            stage: 4,
            offset: 1,
            queue: vec!["scope:one".into(), "scope:two".into()],
            latent: vec!["old".into()],
            pending: vec!["new".into()],
            groups: WorkGroups::new(),
            scope_count: 2,
        };
        state
            .groups
            .insert("facet:needs\t|;".into(), vec!["a".into(), "b".into()]);
        let encoded = state.encode();
        let decoded = SleepProgress::decode(&encoded).unwrap().unwrap();
        assert_eq!(decoded.encode(), encoded);
        assert!(SleepProgress::decode("2").is_err());
    }
}
