//! Resumable sleep. Trace-local work is bounded and reductions operate on
//! complete dependency families, with a durable catalog of evidence IDs.
use super::{centers, confab, ladder, merge, release, rewrite, singularite, weather, NightKind};
use crate::core::self_model::incremental::{self as self_work, WorkGroups};
use crate::encode::embed::Embedder;
use crate::recall::{narrator::Narrator, PropositionScorer};
use crate::{EntityProfile, MemoryStore, OrganCut, TraceStatus};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::sync::Mutex;

const AUTONOMOUS_DEEP_SECS: u64 = 7 * 86_400;

const PHASES: [&str; 11] = [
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
    "creative-rumination",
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

#[derive(Debug, Default)]
pub(crate) struct CheckpointDelta {
    pub full: bool,
    pub queue: bool,
    pub clear_groups: bool,
    // The first unsaved member offset of each changed group. Empty marker
    // groups also have an entry. Appends never rewrite existing members.
    pub appends: BTreeMap<String, usize>,
}

#[derive(Debug)]
pub(crate) struct SleepProgress {
    pub(crate) deep: bool,
    pub(crate) started: u64,
    pub(crate) phase: usize,
    pub(crate) stage: usize,
    pub(crate) offset: usize,
    pub(crate) queue: Vec<String>,
    pub(crate) latent: Vec<String>,
    pub(crate) pending: Vec<String>,
    pub(crate) groups: WorkGroups,
    pub(crate) scope_count: usize,
    pub(crate) scheduled: bool,
    pub(crate) delta: Mutex<CheckpointDelta>,
}

pub(crate) fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid incremental sleep checkpoint",
    )
}

pub(crate) fn encode_list(xs: &[String]) -> String {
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

pub(crate) fn decode_list(s: &str) -> io::Result<Vec<String>> {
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
    pub(crate) fn header(&self) -> String {
        format!(
            "3\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            self.deep as u8,
            self.started,
            self.phase,
            self.stage,
            self.offset,
            self.scope_count,
            self.scheduled as u8
        )
    }

    pub(crate) fn from_header(
        header: &str,
        queue: Vec<String>,
        latent: Vec<String>,
        pending: Vec<String>,
        groups: WorkGroups,
    ) -> io::Result<Self> {
        let v: Vec<_> = header.split('\t').collect();
        if v.len() != 8 || v[0] != "3" || !matches!(v[1], "0" | "1") || !matches!(v[7], "0" | "1") {
            return Err(invalid());
        }
        let state = Self {
            deep: v[1] == "1",
            started: v[2].parse().map_err(|_| invalid())?,
            phase: v[3].parse().map_err(|_| invalid())?,
            stage: v[4].parse().map_err(|_| invalid())?,
            offset: v[5].parse().map_err(|_| invalid())?,
            scope_count: v[6].parse().map_err(|_| invalid())?,
            scheduled: v[7] == "1",
            queue,
            latent,
            pending,
            groups,
            delta: Mutex::new(CheckpointDelta::default()),
        };
        if state.phase >= PHASES.len()
            || state.offset > state.queue.len()
            || state.stage >= stage_count(state.phase)
            || (state.phase == 10 && (!state.deep || state.offset != 0 || state.queue.len() > 1024))
        {
            return Err(invalid());
        }
        Ok(state)
    }

    fn set_queue(&mut self, queue: Vec<String>) {
        self.queue = queue;
        self.delta.get_mut().unwrap().queue = true;
    }

    fn append_group(&mut self, key: String, ids: Vec<String>) {
        let already = self.groups.contains_key(&key);
        let group = self.groups.entry(key.clone()).or_default();
        if !already || !ids.is_empty() {
            self.delta
                .get_mut()
                .unwrap()
                .appends
                .entry(key)
                .or_insert(group.len());
            group.extend(ids);
        }
    }

    fn clear_groups(&mut self) {
        self.groups.clear();
        let delta = self.delta.get_mut().unwrap();
        delta.clear_groups = true;
        delta.appends.clear();
    }

    pub(crate) fn saved(&self) {
        *self.delta.lock().unwrap() = CheckpointDelta::default();
    }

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
            scheduled: false,
            delta: Mutex::new(CheckpointDelta {
                full: true,
                ..Default::default()
            }),
        };
        if (x.phase == 10 && (!x.deep || x.offset != 0 || x.queue.len() > 1024))
            || x.phase >= PHASES.len()
            || x.offset > x.queue.len()
            || x.stage >= stage_count(x.phase)
        {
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

// A queue selection consumes dirt atomically with the persisted queue. Changes
// after selection are re-enqueued by the map journal. Scope siblings stay
// together across update, recovery and proposal.
fn prepare_queue(store: &MemoryStore, state: &mut SleepProgress, cut: OrganCut) -> Vec<String> {
    if !state.scheduled {
        return queue(store, state, cut);
    }
    let mut guard = store.family_catalog.lock().unwrap();
    let catalog = guard.as_mut().expect("scheduled family catalog");
    match (state.phase, state.stage) {
        (0, 0) => {
            if catalog.ready {
                Vec::new()
            } else {
                keys(store)
            }
        }
        (0, _) if !store.self_policy.consolidation => Vec::new(),
        (0, 1) => catalog.select("revision:"),
        (0, 2) => catalog.select("action:"),
        (0, 3) if store.contextual_scope.enabled => {
            let selected = catalog.select("scope:");
            for key in &selected {
                state.append_group(key.clone(), Vec::new());
            }
            selected
        }
        (0, 3..=5) => groups_with(state, "scope:"),
        (0, 6) => catalog.select("bootstrap:"),
        (3, _) if !cut.ladder => Vec::new(),
        (3, 0) => {
            for key in catalog.select("family:") {
                state.append_group(key, Vec::new());
            }
            let mut ids = BTreeSet::new();
            for key in catalog.select("interpretation:") {
                ids.extend(catalog.members(&key));
            }
            ids.into_iter().collect()
        }
        (3, 3) => {
            let mut ids = BTreeSet::new();
            for key in catalog.select("trait:") {
                ids.extend(catalog.axiom_members(&key));
                state.append_group(key, Vec::new());
            }
            ids.into_iter().collect()
        }
        (4, _) => catalog
            .select("center:")
            .into_iter()
            .map(|k| k.strip_prefix("center:").unwrap().to_owned())
            .collect(),
        (7, _) => catalog
            .select("merge:")
            .into_iter()
            .map(|k| k.strip_prefix("merge:").unwrap().to_owned())
            .collect(),
        _ => queue(store, state, cut),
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
    batch_ladder: bool,
) -> SleepStep {
    let mut state = store.sleep_progress.take().unwrap_or_else(|| {
        let now = crate::now_secs();
        // A quiescent organ still has occasional deep nights. This is separate
        // from the evidence-driven trigger and does not change legacy sleep().
        let last = store.last_deep_at.or_else(|| {
            store
                .traces
                .resident()
                .map(|(_, t)| t.created_at)
                .chain(store.traces.page_headers().map(|(_, h)| h.created))
                .min()
        });
        let autonomous = !store.traces.is_empty()
            && last.is_some_and(|last| now.saturating_sub(last) >= AUTONOMOUS_DEEP_SECS);
        let deep = force_deep
            || autonomous
            || super::evaluate_budget(store, profile).kind == NightKind::Deep;
        {
            let mut guard = store.family_catalog.lock().unwrap();
            let catalog = guard.get_or_insert_with(Default::default);
            catalog.set_policy(format!(
                "{}|{cut:?}|{:?}|{}|{}|{}",
                crate::persist::snapshot::profile_params_line(profile),
                store.self_policy,
                store.contextual_scope.enabled,
                scorer.name(),
                store.observation_evidence.enabled
            ));
            if catalog.ready {
                catalog.mark_time_due(&store.weather_due_ids(now));
            }
        }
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
            scheduled: true,
            delta: Mutex::new(CheckpointDelta {
                full: true,
                ..Default::default()
            }),
        };
        let next = prepare_queue(store, &mut state, cut);
        state.set_queue(next);
        state
    });
    let (phase, stage) = (state.phase, state.stage);
    // Version 1 saved empty queues before the atomic self/ladder passes.
    // They now initialize a real scan without replaying an already finished pass.
    if !state.scheduled
        && matches!(phase, 0 | 3)
        && stage == 0
        && state.queue.is_empty()
        && state.offset == 0
    {
        let next = queue(store, &state, cut);
        state.set_queue(next);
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
    // Keep family keys whole and in queue order. Never cross a stage boundary.
    // Each decay key changes only its own axiom, with immutable trace support.
    let limit = match (phase, stage) {
        (10, _) => state.queue.len(),
        (3, 5) if batch_ladder => units.min(256),
        (3, 2 | 4) if batch_ladder => units.min(32),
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
                    if state.scheduled {
                        store
                            .family_catalog
                            .lock()
                            .unwrap()
                            .as_mut()
                            .unwrap()
                            .index_trace(t);
                    } else {
                        let mut local = WorkGroups::new();
                        self_work::index_trace(&mut local, t, scoped);
                        for (key, ids) in local {
                            state.append_group(key, ids);
                        }
                    }
                }
            }
            if state.scheduled && end == state.queue.len() {
                let mut guard = store.family_catalog.lock().unwrap();
                let catalog = guard.as_mut().unwrap();
                if !catalog.ready {
                    catalog.index_axioms(store);
                    catalog.ready = true;
                }
            }
        }
        (0, 1..=6) => {
            for key in &batch {
                let local = if state.scheduled {
                    let guard = store.family_catalog.lock().unwrap();
                    let catalog = guard.as_ref().unwrap();
                    if stage == 5 {
                        state.scope_count = catalog.scope_count();
                    }
                    Some(catalog.self_groups(store, key))
                } else {
                    None
                };
                self_work::process(
                    store,
                    key,
                    stage,
                    local.as_ref().unwrap_or(&state.groups),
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
            if !state.scheduled {
                for id in &batch {
                    if let Some(key) = store.traces.get(id).and_then(ladder::family_key) {
                        state.append_group(key, vec![id.clone()]);
                    }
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
                    state.append_group(format!("decay:{id}"), Vec::new());
                }
            }
        }
        (3, 2) => {
            for key in &batch {
                if state.scheduled {
                    let ids = store
                        .family_catalog
                        .lock()
                        .unwrap()
                        .as_ref()
                        .unwrap()
                        .members(key);
                    ladder::run_family(store, &ids);
                } else if let Some(ids) = state.groups.get(key) {
                    ladder::run_family(store, ids);
                }
            }
        }
        (3, 3) => {
            for id in &batch {
                if let Some(key) = ladder::trait_key(store, id) {
                    if !state.scheduled || state.groups.contains_key(&key) {
                        state.append_group(key, vec![id.clone()]);
                    }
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
        (10, _) => super::creative::run(store, profile, &state.queue, state.started),
        _ => unreachable!(),
    }
    // A single incubation unit consumes the bounded window atomically.
    report.processed = if phase == 10 { 1 } else { batch.len() };
    state.offset = end;
    report.remaining = state.queue.len() - end;
    if end == state.queue.len() {
        state.offset = 0;
        if stage + 1 < stage_count(phase) {
            state.stage += 1;
        } else {
            state.clear_groups();
            state.scope_count = 0;
            state.stage = 0;
            state.phase = if phase == 1 && !state.deep {
                8
            } else {
                phase + 1
            };
        }
        if state.phase == 10 {
            if state.deep && store.creative.policy.autonomous_rumination {
                // Reuse the already sorted anchor queue. Persist only the window.
                state.set_queue(super::creative::window(
                    &state.queue,
                    store.creative.stats.nights,
                    store.creative.switches.intensive_incubation,
                ));
                store.sleep_progress = Some(state);
                return report;
            }
            state.phase = PHASES.len();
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
            if state.scheduled {
                store.sync_family_catalog();
            }
            // Preserve a durable empty phase marker. Never replace an already
            // checkpointed queue, including one resumed from an older build.
            let next = if batch_ladder && state.phase == 6 && narrator.rewrite_is_noop(profile) {
                Vec::new()
            } else {
                prepare_queue(store, &mut state, cut)
            };
            state.set_queue(next);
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
    fn batched_decay_reopens_mid_queue_without_skipping_or_repeating() -> io::Result<()> {
        use crate::{AxiomLayer, IdentityAxiom, SelectiveMemory};
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("selmem-decay-{nonce}.sqlite"));
        let open = || SelectiveMemory::open_paged(&path, EntityProfile::new("batch"));
        let mut book = open()?;
        let id = book.live_log("copper lantern").trace_id.unwrap();
        for n in 0..5 {
            book.store.add_axiom(IdentityAxiom {
                id: format!("motif_{n}"),
                statement: format!("motif {n}"),
                support_trace_ids: vec![id.clone()],
                valence: 0.0,
                strength: 0.40,
                created_at: book.clock.now(),
                superseded_by: None,
                schema: None,
                layer: AxiomLayer::Motif,
                stake_kind: Default::default(),
                bearer: Default::default(),
                loss_kind: Default::default(),
                stake_mark: String::new(),
            });
        }
        loop {
            let step = book.sleep_step(3, true)?;
            assert!(!step.completed);
            if step.phase == "ladder-decay" {
                assert_eq!((step.processed, step.remaining), (3, 2));
                break;
            }
        }
        drop(book);
        let mut book = open()?;
        let next = book.sleep_step(3, false)?;
        assert_eq!(next.phase, "ladder-decay");
        assert_eq!((next.processed, next.remaining), (2, 0));
        let mut skipped = false;
        while book.sleep_in_progress() {
            let step = book.sleep_step(3, false)?;
            if step.phase == "rewrite" {
                assert_eq!(step.processed, 0);
                skipped = true;
            }
        }
        assert!(skipped);
        drop(book);
        let book = open()?;
        for n in 0..5 {
            let strength = book.store.axioms[&format!("motif_{n}")].strength;
            assert!((strength - 0.35).abs() < 0.0001);
        }
        drop(book);
        std::fs::remove_file(path)
    }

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
            scheduled: false,
            delta: Mutex::new(CheckpointDelta::default()),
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
