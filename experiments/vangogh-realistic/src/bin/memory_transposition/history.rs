use crate::{clean, file_hash, Result};
use selmem::{
    Attribution, Embedder, EncodeInput, EntityProfile, EvidenceOrigin, HashEmbedder,
    MemoryContextOptions, MemoryOperation, RecallBias, RecallWrite, SelectiveMemory, TraceStatus,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const LIVES: [&str; 2] = ["history-0", "history-1"];
pub const FOCALS: [&str; 2] = ["print", "model"];
pub const FOCAL_QUERIES: [&str; 2] = [
    "What happened with the print between the blue panel and the grey panel?",
    "What happened at the east table with the small model and the hand mirror?",
];
const WARMUP: usize = 8;
const FOLLOWUP: usize = 30;
const PROFILE: &str = "Studio designer";
const EDITION_SHA: &str = "54e5513c2e6540946d7bc5a8739d9517b2de987941843204d2ab6ec3ec9a2167";

const EPISODES: &[(&str, &str)] = &[
    ("print", "I laid a print between a blue panel and a grey panel. Two visitors pointed at different parts of the print."),
    ("model", "At the east table I set out a small model and a hand mirror. One visitor looked twice before moving on."),
    ("drawer", "When I opened the flat drawer I found a paper label behind the mount. I copied the number into the register."),
    ("shelf", "I found a piece of glass beside a bundle of string on the shelf and moved it to an empty tray."),
    ("plate", "On a frosted plate a mark stayed hidden until my second pass made the cloudy area clearer."),
    ("lamp", "I turned a small lamp towards a sheet of folded paper. A crease became visible a few seconds later."),
    ("ribbon", "Two cloth strips looked alike until I put the first one beside a much darker ribbon."),
    ("stone", "The edge of a dry stone felt rougher after I moved my hand from a polished tile onto it."),
];

const GROUPS: [[&str; 4]; 2] = [
    ["plate", "lamp", "ribbon", "stone"],
    ["ribbon", "stone", "plate", "lamp"],
];
const ROOTS: [&str; 4] = ["print", "model", "drawer", "shelf"];

#[allow(dead_code)]
mod tei {
    pub(super) fn exposure(dir: &Path) -> Result<(usize, Vec<(String, String)>)> {
        let (letters, digest) = letters(dir, &cl100k_base()?)?;
        if letters.len() != 903 || digest != super::EDITION_SHA {
            return Err("Van Gogh TEI does not match the pinned English edition".into());
        }
        let selected: Vec<_> = letters
            .into_iter()
            .filter(|letter| ("let650"..="let716").contains(&letter.id.as_str()))
            .collect();
        let count = selected.len();
        let events = selected
            .into_iter()
            .flat_map(|letter| {
                let source = letter.id;
                letter.events.into_iter().map(move |event| {
                    (
                        source.clone(),
                        format!("{} to {}: {}", event.sender, event.recipient, event.text),
                    )
                })
            })
            .collect();
        Ok((count, events))
    }

    include!("../../main.rs");
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Source {
    pub episode: String,
    pub core: String,
    pub gist: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Pair {
    pub focal: Source,
    pub neighbor: Source,
    pub strength: f32,
}

#[derive(Serialize, Deserialize)]
pub struct Life {
    pub file: String,
    pub sha256: String,
    pub pairs: Vec<Pair>,
    pub rehearsal_episodes: usize,
}

#[derive(Serialize, Deserialize)]
pub struct Acquisition {
    pub edition_sha256: String,
    pub letters: usize,
    pub read_events: usize,
    pub admitted_events: usize,
    pub studio: Vec<Source>,
    pub lives: Vec<Life>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail_rehearsal_gain: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor_focal: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub separate_interpretation: bool,
}

pub fn profile() -> EntityProfile {
    EntityProfile::new(PROFILE)
}

pub fn validate_detail_gain(gain: f32) -> Result<()> {
    if !gain.is_finite() || !(0.0..=2.0).contains(&gain) {
        return Err("detail rehearsal gain must be between 0 and 2".into());
    }
    Ok(())
}

pub fn validate_focal(focal: &str) -> Result<()> {
    if !FOCALS.contains(&focal) {
        return Err("focal episode must be print or model".into());
    }
    Ok(())
}

fn trace_id(organ: &SelectiveMemory, source: &str) -> Result<String> {
    let ids: Vec<_> = organ
        .store
        .traces
        .values()
        .filter(|t| {
            t.source == source
                && !t.suppressed
                && !t.channel.verbatim()
                && t.status != TraceStatus::Latent
        })
        .map(|t| t.id.clone())
        .collect();
    if let [id] = ids.as_slice() {
        Ok(id.clone())
    } else {
        Err(format!(
            "expected one living trace for {source}, found {}",
            ids.len()
        )
        .into())
    }
}

fn source(organ: &SelectiveMemory, episode: &str) -> Result<Source> {
    let id = trace_id(organ, episode)?;
    let t = &organ.store.traces[&id];
    Ok(Source {
        episode: episode.into(),
        core: t.core.clone(),
        gist: t.gist.clone(),
    })
}

fn common(tei: &Path, dir: &Path) -> Result<(usize, usize, usize)> {
    let (letters, events) = tei::exposure(tei)?;
    let path = dir.join("common.vault");
    let mut book = SelectiveMemory::open(&path, profile())?.detach_clock();
    book.clock.origin_real = 4_102_444_800;
    book.clock.scale = 1;
    let mut admitted = 0;
    for (i, (id, text)) in events.iter().enumerate() {
        let observation = format!("{id}/{i}");
        let mut input = EncodeInput::observed(text, &observation);
        input.source = id;
        input.attribution = Attribution::External;
        admitted += usize::from(book.live_with(input).kept);
        if (i + 1) % 48 == 0 {
            book.advance_hours(24.0);
            book.sleep();
        }
    }
    for &(id, text) in EPISODES {
        let mut input = EncodeInput::observed(text, id);
        input.source = id;
        input.attribution = Attribution::Internal;
        // Uniform exposure parameters and ordinary admission for all studio episodes.
        input.arousal = 0.65;
        input.self_relevance = 0.70;
        input.utility = 0.60;
        let receipt = book.live_with(input);
        if !receipt.kept || receipt.kept_n != 1 {
            return Err(format!("studio observation {id} needs one admitted trace").into());
        }
    }
    book.save()?;
    Ok((letters, events.len(), admitted))
}

fn evoke(organ: &mut SelectiveMemory, id: &str) -> Result<String> {
    if organ.store.traces.get(id).is_some_and(|t| t.suppressed) {
        return Err("marked episode is suppressed".into());
    }
    let marks = [id.to_owned()];
    let (hits, _) = organ.remember_with("", RecallWrite::ReadOnly, RecallBias::ForceMarked, &marks);
    hits.into_iter()
        .find(|h| h.trace_id == id)
        .map(|h| clean(&h.narrative))
        .filter(|text| !text.is_empty())
        .ok_or_else(|| "marked living episode did not surface".into())
}

fn rehearse(organ: &mut SelectiveMemory, a: &str, b: &str) -> Result<()> {
    let ids = [trace_id(organ, a)?, trace_id(organ, b)?];
    let mut activations = Vec::new();
    for id in ids {
        evoke(organ, &id)?;
        organ.note_spoken(&id);
        let trace = &organ.store.traces[&id];
        let observation = trace
            .observation_id
            .clone()
            .ok_or("missing independent observation ID")?;
        activations.push((id, observation, trace.access));
    }
    // Scripted co-activation is the randomized intervention. The association
    // learner determines the strength, decay and episodic deduplication.
    organ.begin_association_episode();
    if organ
        .store
        .associations
        .reinforce(&activations, organ.clock.now())
        .len()
        != 1
    {
        return Err("co-activation did not learn exactly one link".into());
    }
    Ok(())
}

pub fn prepare(tei: &Path, dir: &Path) -> Result<Acquisition> {
    let (letters, read_events, admitted_events) = common(tei, dir)?;
    let mut lives = Vec::new();
    let mut retained = Vec::new();
    for (branch, neighbors) in GROUPS.iter().enumerate() {
        let file = format!("{}.vault", LIVES[branch]);
        let path = dir.join(&file);
        std::fs::copy(dir.join("common.vault"), &path)?;
        let mut book = SelectiveMemory::open(&path, profile())?;
        book.profile.max_recall = 1;
        book.set_associations(true, false);
        for _ in 0..WARMUP {
            for (&a, &b) in ROOTS.iter().zip(neighbors) {
                rehearse(&mut book, a, b)?;
            }
            book.advance_hours(24.0);
            book.sleep();
        }
        let captured: Vec<_> = EPISODES
            .iter()
            .map(|(key, _)| source(&book, key))
            .collect::<Result<_>>()?;
        if branch == 0 {
            retained = captured;
        } else if captured != retained {
            return Err(
                "the two lives did not retain the same factual cores and starting gists".into(),
            );
        }
        let mut pairs = Vec::new();
        for (&a, &b) in FOCALS.iter().zip(neighbors) {
            let strength = book.store.associations.weight(
                &trace_id(&book, a)?,
                &trace_id(&book, b)?,
                book.clock.now(),
            );
            if strength < 0.05 {
                return Err(
                    "training did not retain an association at the reconstruction checkpoint"
                        .into(),
                );
            }
            pairs.push(Pair {
                focal: source(&book, a)?,
                neighbor: source(&book, b)?,
                strength,
            });
        }
        book.save()?;
        lives.push(Life {
            file,
            sha256: file_hash(&path)?,
            pairs,
            rehearsal_episodes: book.store.associations.episode as usize,
        });
        println!(
            "{}: {} trained co-recalls, focal weights {:?}",
            LIVES[branch],
            lives[branch].rehearsal_episodes,
            lives[branch]
                .pairs
                .iter()
                .map(|p| p.strength)
                .collect::<Vec<_>>()
        );
    }
    std::fs::remove_file(dir.join("common.vault"))?;
    Ok(Acquisition {
        edition_sha256: EDITION_SHA.into(),
        letters,
        read_events,
        admitted_events,
        studio: retained,
        lives,
        detail_rehearsal_gain: None,
        actor_focal: None,
        separate_interpretation: false,
    })
}

pub fn raw_documents(dir: &Path) -> Result<Vec<String>> {
    let (_, letters) = tei::exposure(dir)?;
    Ok(letters
        .into_iter()
        .map(|(id, event)| format!("{id}: {event}"))
        .chain(EPISODES.iter().map(|(id, event)| format!("{id}: {event}")))
        .collect())
}

pub fn validate(acquisition: &Acquisition, dir: &Path) -> Result<()> {
    if let Some(gain) = acquisition.detail_rehearsal_gain {
        validate_detail_gain(gain)?;
    }
    if let Some(focal) = acquisition.actor_focal.as_deref() {
        validate_focal(focal)?;
        if acquisition.detail_rehearsal_gain.is_none() {
            return Err("a focal-only run requires an explicit detail rehearsal gain".into());
        }
    }
    if acquisition.edition_sha256 != EDITION_SHA
        || acquisition.lives.len() != LIVES.len()
        || acquisition.studio.len() != EPISODES.len()
    {
        return Err("readout acquisition schema mismatch".into());
    }
    for (i, life) in acquisition.lives.iter().enumerate() {
        if life.file != format!("{}.vault", LIVES[i])
            || life.sha256 != file_hash(&dir.join(&life.file))?
            || life.pairs.len() != FOCALS.len()
            || life
                .pairs
                .iter()
                .zip(FOCALS)
                .any(|(p, a)| p.focal.episode != a)
        {
            return Err("the acquisition checkpoint has changed".into());
        }
    }
    Ok(())
}

#[derive(Serialize)]
pub struct MeasuredTrace {
    #[serde(skip)]
    pub id: String,
    pub core: String,
    pub gist: String,
    pub native_recall: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interpretation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ordinary_interpretation: Option<String>,
    pub fidelity: f32,
}
#[derive(Serialize)]
pub struct Checkpoint {
    pub day: usize,
    pub traces: BTreeMap<&'static str, Option<MeasuredTrace>>,
}
#[derive(Serialize)]
pub struct Trajectory {
    pub accepted: Vec<String>,
    pub checkpoints: Vec<Checkpoint>,
}

fn checkpoint(
    book: &mut SelectiveMemory,
    ids: &BTreeMap<&'static str, String>,
    day: usize,
    separate: bool,
) -> Checkpoint {
    let mut traces = BTreeMap::new();
    for (&name, id) in ids {
        let native_recall = evoke(book, id).ok();
        let interpretation = separate
            .then(|| {
                book.store
                    .traces
                    .get(id)
                    .filter(|t| t.operations.iter().any(|op| op.kind == "reinterpret"))
                    .map(|t| t.interpretation.statement.clone())
            })
            .flatten();
        let ordinary_interpretation = if interpretation.is_some() && day == FOLLOWUP {
            let query = FOCALS
                .iter()
                .position(|f| f == &name)
                .map(|i| FOCAL_QUERIES[i])
                .unwrap();
            let draft = book.open_mouth_readonly(query);
            let interpretation = draft
                .memory_reply()
                .filtered_context()
                .interpretation
                .filter(|interpretation| &interpretation.trace_id == id)
                .map(|interpretation| interpretation.statement);
            book.cancel_mouth(&draft);
            interpretation
        } else {
            None
        };
        let measured = book.store.traces.get(id).map(|trace| MeasuredTrace {
            id: trace.id.clone(),
            core: trace.core.clone(),
            gist: trace.gist.clone(),
            native_recall,
            interpretation,
            ordinary_interpretation,
            fidelity: trace.fidelity,
        });
        traces.insert(name, measured);
    }
    Checkpoint { day, traces }
}

/// Experimental write of a checked interpretation to the living gist.
/// It replaces the prior reading and leaves the factual core in place.
pub fn consolidate(
    dir: &Path,
    life: &Life,
    accepted: &BTreeMap<String, String>,
    detail_gain: Option<f32>,
    separate: bool,
) -> Result<Trajectory> {
    replay_mode(dir, life, accepted, detail_gain, None, separate).map(|(trajectory, _)| trajectory)
}

pub fn replay(
    dir: &Path,
    life: &Life,
    accepted: &BTreeMap<String, String>,
    detail_gain: Option<f32>,
    decay_lambda: Option<f32>,
) -> Result<(Trajectory, SelectiveMemory)> {
    replay_mode(dir, life, accepted, detail_gain, decay_lambda, false)
}

fn replay_mode(
    dir: &Path,
    life: &Life,
    accepted: &BTreeMap<String, String>,
    detail_gain: Option<f32>,
    decay_lambda: Option<f32>,
    separate: bool,
) -> Result<(Trajectory, SelectiveMemory)> {
    let mut book = SelectiveMemory::open(dir.join(&life.file), profile())?;
    if let Some(gain) = detail_gain {
        book.profile.detail_rehearsal_gain = gain;
    }
    if let Some(decay) = decay_lambda {
        book.profile.decay_lambda = decay;
    }
    book.profile.max_recall = 1;
    if separate {
        book.set_memory_context_options(MemoryContextOptions {
            separate_interpretation: true,
            ..MemoryContextOptions::default()
        })?;
    }
    let ids: BTreeMap<_, _> = FOCALS
        .into_iter()
        .map(|name| Ok((name, trace_id(&book, name)?)))
        .collect::<Result<_>>()?;
    let mut changed = Vec::new();
    for p in &life.pairs {
        let name = p.focal.episode.as_str();
        let Some(gist) = accepted.get(name) else {
            continue;
        };
        let neighbor = trace_id(&book, &p.neighbor.episode)?;
        let t = book
            .store
            .traces
            .get_mut(&ids[name])
            .ok_or("focal trace disappeared")?;
        if t.core != p.focal.core || t.gist != p.focal.gist || gist == &t.gist {
            return Err("retelling does not match its acquisition checkpoint".into());
        }
        if separate {
            if !book.reinterpret(&ids[name], gist) {
                return Err("could not write checked interpretation".into());
            }
            if let Some(operation) = book
                .store
                .traces
                .get_mut(&ids[name])
                .and_then(|t| t.operations.last_mut())
            {
                operation.source_trace_ids.push(neighbor);
            }
            changed.push(name.to_owned());
            continue;
        }
        let before = std::mem::replace(&mut t.gist, gist.clone());
        t.embedding = HashEmbedder.embed(gist);
        t.record_operation(MemoryOperation {
            kind: "experimental-interpretive-reconsolidation".into(),
            at: book.clock.now(),
            source_trace_ids: vec![neighbor],
            source_axiom_ids: Vec::new(),
            source_center: None,
            before,
            after: gist.clone(),
            confidence: t.confidence,
            origin: EvidenceOrigin::Reconstruction,
        });
        changed.push(name.to_owned());
    }
    let mut checkpoints = vec![checkpoint(&mut book, &ids, 0, separate)];
    for day in 1..=FOLLOWUP {
        book.advance_hours(24.0);
        book.sleep();
        if [1, 8, FOLLOWUP].contains(&day) {
            checkpoints.push(checkpoint(&mut book, &ids, day, separate));
        }
    }
    Ok((
        Trajectory {
            accepted: changed,
            checkpoints,
        },
        book,
    ))
}

pub fn actor_input(
    acquisition: &Acquisition,
    trajectories: &[Trajectory],
) -> Option<Vec<[String; 2]>> {
    if trajectories.len() != 2 {
        return None;
    }
    let mut readings = Vec::new();
    for (life, tr) in acquisition.lives.iter().zip(trajectories) {
        let endpoint = tr.checkpoints.last()?;
        let mut pair = Vec::new();
        for root in FOCALS {
            let first = life.pairs.iter().find(|p| p.focal.episode == root)?;
            if acquisition
                .actor_focal
                .as_deref()
                .is_some_and(|f| f != root)
            {
                pair.push(first.focal.gist.clone());
                continue;
            }
            let stored = endpoint.traces.get(root)?.as_ref()?;
            let committed = tr.checkpoints.first()?.traces.get(root)?.as_ref()?;
            if acquisition.separate_interpretation {
                let delivered = stored.ordinary_interpretation.as_ref()?;
                if stored.core != first.focal.core
                    || stored.interpretation.as_ref() != Some(delivered)
                    || committed.interpretation.as_ref() != Some(delivered)
                    || clean(delivered) == clean(&first.focal.gist)
                    || !tr.accepted.iter().any(|id| id == root)
                {
                    return None;
                }
                pair.push(delivered.clone());
                continue;
            }
            let spoken = stored.native_recall.as_ref()?;
            if !tr.accepted.iter().any(|id| id == root)
                || stored.core != first.focal.core
                || clean(&stored.gist) == clean(&first.focal.gist)
                || clean(&stored.gist) == clean(&stored.core)
                || stored.gist != committed.gist
            {
                return None;
            }
            if acquisition.detail_rehearsal_gain.is_some() {
                if spoken != &stored.gist {
                    return None;
                }
                pair.push(spoken.clone());
            } else {
                pair.push(stored.gist.clone());
            }
        }
        readings.push([pair.remove(0), pair.remove(0)]);
    }
    let different: BTreeSet<_> = readings.iter().collect();
    (different.len() == 2).then_some(readings)
}
