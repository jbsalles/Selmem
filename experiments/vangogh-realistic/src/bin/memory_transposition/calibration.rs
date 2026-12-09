use crate::{clean, history, run, save, Result};
use selmem::{EntityProfile, RecallBias, RecallWrite, TraceStatus};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;

const CALIBRATION: (&str, &str) = ("print", history::FOCAL_QUERIES[0]);
const HELD_OUT: (&str, &str) = ("model", history::FOCAL_QUERIES[1]);

pub fn fixture_gist(pair: &history::Pair) -> Result<String> {
    let reflection = match pair.neighbor.episode.as_str() {
        "plate" => "I wondered whether the arrangement revealed something on the second pass.",
        "ribbon" => "I wondered whether the neighboring colors made different details stand out.",
        "lamp" => "I wondered whether keeping the visitor there longer let a small detail emerge.",
        "stone" => "I wondered whether the earlier view changed how the next detail appeared.",
        _ => return Err("unsupported studio pairing in the calibration fixture".into()),
    };
    Ok(format!("{} {reflection}", pair.focal.gist))
}

pub fn verify_interpretation(dir: &Path) -> Result<()> {
    let _lock = run::lock(dir)?;
    let (acquisition, digest) = run::acquisition(dir)?;
    let default = history::profile().detail_rehearsal_gain;
    let mut gains = vec![default];
    if let Some(gain) = acquisition
        .detail_rehearsal_gain
        .filter(|&gain| gain != default)
    {
        gains.push(gain);
    }
    let mut comparisons = Vec::new();
    for gain in gains {
        let mut complete = 0;
        let mut measurements = Vec::new();
        for life in &acquisition.lives {
            let authored = life
                .pairs
                .iter()
                .map(|pair| Ok((pair.focal.episode.clone(), fixture_gist(pair)?)))
                .collect::<Result<BTreeMap<_, _>>>()?;
            let trajectory = history::consolidate(dir, life, &authored, Some(gain), true)?;
            let final_traces = &trajectory
                .checkpoints
                .last()
                .ok_or("missing day 30")?
                .traces;
            for pair in &life.pairs {
                if final_traces
                    .get(pair.focal.episode.as_str())
                    .and_then(Option::as_ref)
                    .is_some_and(|t| {
                        t.core == pair.focal.core
                            && t.ordinary_interpretation.as_ref()
                                == authored.get(&pair.focal.episode)
                    })
                {
                    complete += 1;
                }
            }
            measurements.push(trajectory);
        }
        println!("Separate interpretation at day 30, gain {gain:.2}: {complete}/4 complete ordinary readouts");
        comparisons.push(serde_json::json!({
            "detail_rehearsal_gain": gain,
            "complete_ordinary_readouts": complete,
            "planned_readouts": 4,
            "trajectories": measurements,
        }));
    }
    save(
        &dir.join("structured-retention.json"),
        &serde_json::json!({
            "acquisition_sha256": digest,
            "fixture": "authored-studio-interpretations",
            "comparisons": comparisons,
        }),
    )
}

#[derive(Clone, Serialize)]
struct Reading {
    history: usize,
    core_preserved: bool,
    gist_stored: bool,
    marked_gist_recalled: bool,
    ordinary_trace_recalled: bool,
    ordinary_gist_recalled: bool,
    fidelity: Option<f32>,
}

#[derive(PartialEq)]
struct UnrehearsedTrace {
    core: String,
    gist: String,
    fidelity: f32,
    access: f32,
    status: TraceStatus,
    suppressed: bool,
}

struct Measurements {
    readings: Vec<Reading>,
    unrehearsed: BTreeMap<(usize, String), UnrehearsedTrace>,
}

fn measure(
    dir: &Path,
    acquisition: &history::Acquisition,
    (focal, query): (&str, &str),
    profile: &EntityProfile,
) -> Result<Measurements> {
    let mut readings = Vec::new();
    let mut unrehearsed = BTreeMap::new();
    for (host, life) in acquisition.lives.iter().enumerate() {
        let pair = life
            .pairs
            .iter()
            .find(|pair| pair.focal.episode == focal)
            .ok_or("missing focal pair")?;
        let gist = fixture_gist(pair)?;
        let accepted = BTreeMap::from([(focal.to_owned(), gist.clone())]);
        let (trajectory, mut book) = history::replay(
            dir,
            life,
            &accepted,
            Some(profile.detail_rehearsal_gain),
            Some(profile.decay_lambda),
        )?;
        let day_30 = &trajectory
            .checkpoints
            .last()
            .ok_or("missing endpoint")?
            .traces;
        let trace = day_30.get(focal).and_then(Option::as_ref);
        let (ordinary, _) =
            book.remember_with(query, RecallWrite::ReadOnly, RecallBias::Observed, &[]);
        let selected = trace.and_then(|trace| ordinary.iter().find(|r| r.trace_id == trace.id));
        readings.push(Reading {
            history: host,
            core_preserved: trace.is_some_and(|trace| trace.core == pair.focal.core),
            gist_stored: trace.is_some_and(|trace| trace.gist == gist),
            marked_gist_recalled: trace
                .is_some_and(|trace| trace.native_recall.as_deref() == Some(gist.as_str())),
            ordinary_trace_recalled: selected.is_some(),
            ordinary_gist_recalled: selected.is_some_and(|r| clean(&r.narrative) == gist),
            fidelity: trace.map(|trace| trace.fidelity),
        });
        for trace in book.store.traces.values() {
            if trace.rehearsals == 0 && !trace.channel.verbatim() {
                unrehearsed.insert(
                    (host, trace.id.clone()),
                    UnrehearsedTrace {
                        core: trace.core.clone(),
                        gist: trace.gist.clone(),
                        fidelity: trace.fidelity,
                        access: trace.access,
                        status: trace.status,
                        suppressed: trace.suppressed,
                    },
                );
            }
        }
    }
    Ok(Measurements {
        readings,
        unrehearsed,
    })
}

#[derive(Serialize)]
struct Trial {
    round: u8,
    detail_rehearsal_gain: f32,
    decay_lambda: f32,
    unrehearsed_unchanged: bool,
    unrehearsed_traces: usize,
    unrehearsed_below_readout_threshold: usize,
    qualifies: bool,
    readings: Vec<Reading>,
}

fn summarize(
    round: u8,
    profile: &EntityProfile,
    measurements: &Measurements,
    baseline: &BTreeMap<(usize, String), UnrehearsedTrace>,
) -> Trial {
    let unrehearsed_unchanged = measurements.unrehearsed == *baseline;
    let qualifies = unrehearsed_unchanged
        && measurements.readings.iter().all(|reading| {
            reading.core_preserved
                && reading.gist_stored
                && reading.marked_gist_recalled
                && reading.ordinary_gist_recalled
                && reading.fidelity.is_some_and(|f| f >= 0.44)
        });
    Trial {
        round,
        detail_rehearsal_gain: profile.detail_rehearsal_gain,
        decay_lambda: profile.decay_lambda,
        unrehearsed_unchanged,
        unrehearsed_traces: measurements.unrehearsed.len(),
        unrehearsed_below_readout_threshold: measurements
            .unrehearsed
            .values()
            .filter(|trace| trace.fidelity < 0.42)
            .count(),
        qualifies,
        readings: measurements.readings.clone(),
    }
}

#[derive(Serialize)]
struct Report {
    acquisition_sha256: String,
    fixture: &'static str,
    calibration_episode: &'static str,
    held_out_episode: &'static str,
    trials: Vec<Trial>,
    slower_global_decay: Trial,
    held_out_baseline: Trial,
    held_out_candidate: Option<Trial>,
    recommended_gain: Option<f32>,
}

pub fn run(dir: &Path) -> Result<()> {
    let _lock = run::lock(dir)?;
    let (acquisition, digest) = run::acquisition(dir)?;
    let profile = history::profile();
    let baseline = measure(dir, &acquisition, CALIBRATION, &profile)?;
    let mut trials = vec![summarize(0, &profile, &baseline, &baseline.unrehearsed)];

    // Work in hundredths. Refine the interval below the first passing value
    // on each grid. The held-out episode is opened after the search is frozen.
    let mut lower = (profile.detail_rehearsal_gain * 100.0).round() as u16;
    let mut best = trials[0].qualifies.then_some(lower);
    for (round, step) in [15, 5, 1].into_iter().enumerate() {
        for gain in ((lower + step)..best.unwrap_or(126)).step_by(usize::from(step)) {
            let candidate = EntityProfile {
                detail_rehearsal_gain: f32::from(gain) / 100.0,
                ..profile.clone()
            };
            let measured = measure(dir, &acquisition, CALIBRATION, &candidate)?;
            let trial = summarize(
                round as u8 + 1,
                &candidate,
                &measured,
                &baseline.unrehearsed,
            );
            let qualifies = trial.qualifies;
            trials.push(trial);
            if qualifies {
                best = Some(gain);
                break;
            }
            lower = gain;
        }
        if best.is_none() {
            break;
        }
    }

    let slower = EntityProfile {
        decay_lambda: 0.05,
        ..profile.clone()
    };
    let slower_global_decay = summarize(
        0,
        &slower,
        &measure(dir, &acquisition, CALIBRATION, &slower)?,
        &baseline.unrehearsed,
    );
    let held_out = measure(dir, &acquisition, HELD_OUT, &profile)?;
    let held_out_candidate = if let Some(gain) = best {
        let picked = EntityProfile {
            detail_rehearsal_gain: f32::from(gain) / 100.0,
            ..profile.clone()
        };
        Some(summarize(
            0,
            &picked,
            &measure(dir, &acquisition, HELD_OUT, &picked)?,
            &held_out.unrehearsed,
        ))
    } else {
        None
    };
    let recommended_gain = held_out_candidate
        .as_ref()
        .filter(|trial| trial.qualifies)
        .map(|trial| trial.detail_rehearsal_gain);
    let held_out_baseline = summarize(0, &profile, &held_out, &held_out.unrehearsed);
    let report = Report {
        acquisition_sha256: digest,
        fixture: "authored-studio-interpretations",
        calibration_episode: CALIBRATION.0,
        held_out_episode: HELD_OUT.0,
        trials,
        slower_global_decay,
        held_out_baseline,
        held_out_candidate,
        recommended_gain,
    };
    let path = dir.join("detail-calibration.json");
    save(&path, &report)?;
    println!(
        "Recorded {} calibration trials and the held-out comparison in {}",
        report.trials.len(),
        path.display()
    );
    match recommended_gain {
        Some(gain) => println!("Qualified detail rehearsal gain: {gain:.2}"),
        None => println!("No detail rehearsal gain qualified on both studio episodes"),
    }
    Ok(())
}
