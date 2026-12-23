//! Resumable sleep. Trace-local work is bounded; identity and schema-wide
//! reductions are explicit barriers, preserving complete evidence sets.
use super::{centers, confab, ladder, merge, release, rewrite, singularite, weather, NightKind};
use crate::{EntityProfile, MemoryStore, OrganCut, TraceStatus};
use crate::encode::embed::Embedder;
use crate::recall::{narrator::Narrator, PropositionScorer};
use std::io;

const PHASES: [&str; 10] = [
    "self-model", "weather", "confab", "ladder", "centers", "gravitate",
    "rewrite", "merge", "release", "anchors",
];

#[derive(Debug)]
pub(crate) struct SleepProgress {
    deep: bool,
    started: u64,
    phase: usize,
    offset: usize,
    queue: Vec<String>,
    latent: Vec<String>,
    pending: Vec<String>,
}

fn invalid() -> io::Error { io::Error::new(io::ErrorKind::InvalidData, "invalid incremental sleep checkpoint") }
fn encode_list(xs: &[String]) -> String {
    xs.iter().map(|x| {
        let mut out = String::from("x");
        use std::fmt::Write;
        for b in x.as_bytes() { write!(&mut out, "{b:02x}").unwrap(); }
        out
    }).collect::<Vec<_>>().join(",")
}
fn decode_list(s: &str) -> io::Result<Vec<String>> {
    if s.is_empty() { return Ok(Vec::new()); }
    s.split(',').map(|x| {
        let x = x.strip_prefix('x').ok_or_else(invalid)?;
        if x.len()%2 != 0 || !x.is_ascii() { return Err(invalid()); }
        let bytes = (0..x.len()).step_by(2).map(|i|
            u8::from_str_radix(&x[i..i+2],16).map_err(|_| invalid())).collect::<io::Result<Vec<_>>>()?;
        String::from_utf8(bytes).map_err(|_| invalid())
    }).collect()
}
impl SleepProgress {
    pub(crate) fn encode(&self) -> String {
        format!("1\t{}\t{}\t{}\t{}\t{}\t{}\t{}", self.deep as u8, self.started,
            self.phase, self.offset, encode_list(&self.queue), encode_list(&self.latent), encode_list(&self.pending))
    }
    pub(crate) fn decode(s: &str) -> io::Result<Option<Self>> {
        if s.is_empty() { return Ok(None); }
        let v: Vec<_> = s.split('\t').collect();
        if v.len()!=8 || v[0]!="1" || !matches!(v[1],"0"|"1") { return Err(invalid()); }
        let x = Self { deep: v[1]=="1", started: v[2].parse().map_err(|_| invalid())?,
            phase: v[3].parse().map_err(|_| invalid())?, offset: v[4].parse().map_err(|_| invalid())?,
            queue: decode_list(v[5])?, latent: decode_list(v[6])?, pending: decode_list(v[7])? };
        if x.phase>=PHASES.len() || x.offset>x.queue.len() { return Err(invalid()); }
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
    ids.sort(); ids
}
fn schemas(store: &MemoryStore) -> Vec<String> {
    let set: std::collections::BTreeSet<_> = store.traces.resident()
        .filter_map(|(_,t)| t.schema.clone()).chain(store.traces.page_headers()
        .filter_map(|(_,h)| h.schema.clone())).collect();
    set.into_iter().collect()
}
fn schema_ids(store: &MemoryStore, schema: &str) -> Vec<String> {
    store.indexed_schema_ids(schema)
}
fn queue(store: &MemoryStore, state: &SleepProgress) -> Vec<String> {
    match state.phase {
        1 => store.weather_due_ids(state.started),
        2 | 5 | 6 | 9 => keys(store),
        4 => schemas(store).into_iter().chain(store.centers.keys().cloned())
            .chain(store.axioms.values().filter_map(|a| a.schema.clone()))
            .collect::<std::collections::BTreeSet<_>>().into_iter().collect(),
        7 => schemas(store),
        8 => state.latent.clone(),
        _ => Vec::new(),
    }
}

pub(crate) fn step(
    store: &mut MemoryStore, profile: &EntityProfile, narrator: &dyn Narrator,
    embedder: &dyn Embedder, cut: OrganCut, scorer: &dyn PropositionScorer,
    units: usize, force_deep: bool,
) -> SleepStep {
    let mut state = store.sleep_progress.take().unwrap_or_else(|| {
        let deep = force_deep || super::evaluate_budget(store, profile).kind == NightKind::Deep;
        let mut latent: Vec<_> = store.traces.resident().filter(|(_,t)| t.status==TraceStatus::Latent)
            .map(|(id,_)| id.clone()).chain(store.traces.page_headers()
                .filter(|(_,h)| h.status==Some(TraceStatus::Latent)).map(|(id,_)| id.clone())).collect();
        latent.sort();
        SleepProgress { deep, started: crate::now_secs(), phase: 0, offset: 0,
            queue: Vec::new(), latent, pending: store.pending_night.clone() }
    });
    let phase = state.phase;
    let kind = if state.deep { NightKind::Deep } else { NightKind::Shallow };
    let mut report = SleepStep { phase: PHASES[phase], kind, processed: 0, remaining: 0,
        completed: false, weathered: 0, faded: 0, rewritten: 0, merged: 0, released: 0 };
    // Six is the existing rewrite attempt cap. Every consumed rewrite ID has
    // actually been considered, including ineligible IDs.
    let limit = match phase { 6 => units.min(6), 4 | 7 => 1, _ => units }.max(1);
    let end = state.offset.saturating_add(limit).min(state.queue.len());
    let batch = &state.queue[state.offset..end];
    match phase {
        0 => crate::core::self_model::consolidate_at(store,narrator,embedder,scorer,Some(profile)),
        1 => {
            let ids: Vec<_> = batch.iter().filter(|id| store.traces.contains_key(*id)).cloned().collect();
            singularite::age_anchors_selected(store,&ids);
            let r = weather::run_selected(store,profile,&ids);
            report.weathered=r.weathered; report.faded=r.faded;
        }
        2 => { for id in batch { confab::fill_if_hole(store,id,profile); } }
        3 => { if cut.ladder { ladder::run(store,narrator); } }
        4 => {
            for schema in batch {
                let ids = schema_ids(store,schema);
                centers::refresh_schema(store,schema,&ids);
            }
        }
        5 => report.rewritten=centers::gravitate_ids(store,Some(batch)),
        6 => report.rewritten=rewrite::run_report_ids(store,profile,narrator,embedder,cut.ground,scorer,Some(batch)).rewritten,
        7 => {
            for schema in batch {
                let ids = schema_ids(store,schema);
                report.merged += merge::run_ids(store,profile,embedder,cut.merge_support_veto,Some(&ids));
            }
        }
        8 => report.released=release::run(store,&batch.iter().cloned().collect()),
        9 => singularite::update_anchors_selected(store,batch,false),
        _ => unreachable!(),
    }
    report.processed=batch.len();
    state.offset=end;
    report.remaining=state.queue.len()-end;
    if end==state.queue.len() {
        state.phase = if phase==1 && !state.deep { 8 } else { phase+1 };
        state.offset=0;
        if state.phase==PHASES.len() {
            if state.deep {
                let consumed: std::collections::HashSet<_> = state.pending.iter().cloned().collect();
                store.pending_night.retain(|id| !consumed.contains(id));
                store.last_deep_at=Some(state.started);
            }
            report.completed=true;
        } else {
            state.queue=queue(store,&state);
        }
    }
    if !report.completed { store.sleep_progress=Some(state); }
    report
}
