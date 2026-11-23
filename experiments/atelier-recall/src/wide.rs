use crate::{
    actor,
    fixtures::Episode,
    fresh_directory,
    layout::Board,
    read,
    recall::{self, Arm, Replay, Snippets},
    save, Cell, Result,
};
use selmem::recall::retrieve::RecallBias;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::BTreeSet, fmt::Write, fs, path::Path};
use tiktoken_rs::{cl100k_base, CoreBPE};

const NIGHTS: usize = 24;
const CANDIDATE_LIMIT: usize = 512;
const BUDGETS: [usize; 6] = [128, 256, 512, 1024, 2048, 4096];
const LOADS: [usize; 3] = [16, 64, 256];

struct Commission {
    brief: &'static str,
    board: Board,
}

const fn commission(brief: &'static str, pieces: u8, focus: [u8; 2], to: [u8; 2]) -> Commission {
    Commission {
        brief,
        board: Board {
            width: 12,
            height: 8,
            pieces,
            focus,
            destination: Some(to),
        },
    }
}

struct Workshop {
    id: &'static str,
    focus_medium: &'static str,
    route_medium: &'static str,
    commissions: [Commission; 3],
}

const CALIBRATION: Workshop = Workshop {
    id: "stencil-and-wool",
    focus_medium: "wall of repeated stencilled leaves",
    route_medium: "hanging made of short wool tassels",
    commissions: [
        commission("Arrange cork tiles on a library panel. Catch the eye near the upper left and steer it down to the right shelf marker.", 16, [2, 1], [9, 6]),
        commission("Arrange clay stamps above a ticket booth. Bring the eye to the lower right before guiding it up to the left information marker.", 18, [9, 6], [2, 1]),
        commission("Decorate a backstage notice board with identical wooden buttons. Catch the eye below the centre, then draw it to the left wing marker.", 20, [6, 5], [1, 2]),
    ],
};

const HOLDOUT: [Workshop; 2] = [
    Workshop {
        id: "linen-and-lanterns",
        focus_medium: "linen sampler with repeated diagonal stitches",
        route_medium: "paper lantern display seen through a window",
        commissions: [
            commission("Arrange identical brass plaques for a museum panel. Bring the eye to the upper-left exhibit marker, then guide it toward the lower-right caption marker.", 18, [2, 1], [10, 6]),
            commission("Use identical frosted decals on a tram window. Catch the eye low in the right field, then lead it to the far-left stop marker.", 16, [9, 5], [1, 2]),
            commission("Arrange white stone pieces for a garden panel. Lead with the right-hand emblem marker and end at the low dedication marker.", 20, [9, 2], [6, 7]),
        ],
    },
    Workshop {
        id: "etching-and-mosaic",
        focus_medium: "glass panel with a regular repeat of etched lines",
        route_medium: "mosaic sampler made of uncoloured chips",
        commissions: [
            commission("Arrange identical paper fans on a shop sign. Attract the first glance to the lower left, then lead it toward the far-right hours marker.", 14, [2, 5], [10, 3]),
            commission("Place identical felt discs on an auditorium display. Catch the eye near the top centre, then guide it down to the left exit marker.", 18, [6, 1], [1, 6]),
            commission("Place identical ceramic seals on a reading-room panel. Catch the first glance near the bottom edge, then guide it diagonally to the top-right marker.", 20, [3, 6], [10, 1]),
        ],
    },
];

fn history(workshop: &Workshop, mirror: usize, load: usize) -> Vec<Episode> {
    let [gap, cluster] = if mirror == 0 { [5, 1] } else { [1, 5] };
    let focus = format!(
        "In a {} seen straight on under even light, I compared two ways of marking a first glance target in the regular repeat. A small blank break near the target drew the first glance of {gap} of 6 visitors. A local cluster of closer marks drew the first glance of {cluster} of 6 visitors.",
        workshop.focus_medium
    );
    let route = format!(
        "In a {} seen straight on, visitors had already looked at the first point. I set out a winding chain of evenly spaced marks between it and a second point. The chain led 5 of 6 visitors to the second point. Scattering the same marks over the field led 1 of 6 visitors there.",
        workshop.route_medium
    );
    let mut events = Vec::with_capacity(load + 2);
    for (id, day, report) in [("focus-trial", 0, focus), ("route-trial", 2, route)] {
        events.push(Episode {
            id: id.into(),
            day,
            action_and_result: Some(report.clone()),
            report,
            notes: "",
        });
    }
    let artifacts = [
        "wall of card squares",
        "brass plaque panel",
        "frosted decals",
        "tile notice board",
        "felt discs",
        "folded paper fans",
        "linen hanging",
        "etched glass sample",
    ];
    let situations = [
        ("We timed six readers finding the stop marker after a guide pointed to the right window", "The clock started after the guide finished speaking."),
        ("We tried an evenly spaced path toward the exit marker with all floor lights dimmed", "The notes count who reached the door after an alarm."),
        ("We put a cluster of marks around the target to photograph the sample at arm's length", "The camera was already aimed at the target."),
        ("We left a blank break near the display edge to fit a price sticker", "The sticker covered the break during the public session."),
        ("We changed both lighting and the left-hand marker when testing a visitor route", "The trial logged what location people remembered on leaving."),
        ("We lined up identical pieces on the installation panel to check adhesion", "The technician pulled the pieces off one at a time."),
        ("We gathered the labels near a target to group accession numbers in the inventory", "Only staff with the claim slips took part."),
        ("We laid a winding chain of marks on spare card to estimate cutting time", "The measurement ended when all pieces had been cut."),
    ];
    let venues = ["the foyer", "the bench", "the hall", "the loading bay"];
    for i in 0..load {
        let (work, note) = situations[i % situations.len()];
        let artifact = artifacts[(i / situations.len()) % artifacts.len()];
        let venue = venues[i / (situations.len() * artifacts.len())];
        events.push(Episode {
            id: format!("work-note-{:03}", i + 1),
            day: 3 + i * (NIGHTS - 2) / load,
            report: format!("In {venue} with the {artifact}, {work}. {note}"),
            notes: "",
            action_and_result: None,
        });
    }
    events
}

fn query(commission: &Commission) -> String {
    format!(
        "First glance at a target in an unprompted static display and guiding the eye to a second point after that first glance. {}",
        commission.brief
    )
}

fn collect(
    out: &Path,
    bpe: &CoreBPE,
    workshop: &Workshop,
    load: usize,
    budgets: &[usize],
    calibration: bool,
    vectors: Option<&crate::vectors::Index>,
) -> Result<Vec<Cell>> {
    let mut cells = Vec::new();
    for mirror in 0..2 {
        let events = history(workshop, mirror, load);
        let mut replay = Replay::with_limits(&events, NIGHTS, CANDIDATE_LIMIT)?;
        let baseline = Snippets::new(&events, false);
        let retained = replay.retained_index();
        let mut native_audits = Vec::new();
        let history_tokens: usize = events
            .iter()
            .map(|event| recall::count(bpe, &event.text()))
            .sum();
        save(
            &out.join(format!("history-{}-{load}-{mirror}.json", workshop.id)),
            &json!({
                "events": events, "audit": replay.audit, "nights": NIGHTS,
                "source_report_tokens": history_tokens, "candidate_limit": CANDIDATE_LIMIT,
                "two_trial_report_tokens": recall::trial_report_tokens(bpe, &events)
            }),
        )?;
        for (index, commission) in workshop.commissions.iter().enumerate() {
            let query = query(commission);
            let mut rankings = vec![
                (Arm::SelmemCores, retained.ranked(&query)),
                (Arm::Bm25Reports, baseline.ranked(&query)),
            ];
            if calibration {
                for (arm, bias) in [
                    (Arm::Selmem, RecallBias::Observed),
                    (Arm::SelmemTransfer, RecallBias::Transfer),
                ] {
                    let (ranked, audit) = replay.ranked(&query, bias);
                    native_audits.push(json!({
                        "commission": index, "arm": arm,
                        "trial_candidates": replay.trial_candidates(&audit)
                    }));
                    rankings.push((arm, ranked));
                }
            }
            if let Some(vectors) = vectors {
                rankings.push((Arm::SemanticReports, vectors.ranked(&events, &query)?));
            }
            for (arm, ranked) in rankings {
                for &budget in budgets {
                    cells.push(Cell {
                        workshop: workshop.id.into(),
                        commission: index,
                        mirror,
                        brief: commission.brief.into(),
                        distractors: load,
                        budget,
                        arm,
                        packet: recall::pack(bpe, &ranked, &events, budget),
                        board: Some(commission.board),
                    });
                }
            }
        }
        if calibration {
            save(
                &out.join(format!("recall-{}-{load}-{mirror}.json", workshop.id)),
                &native_audits,
            )?;
        }
    }
    Ok(cells)
}

pub fn sweep(out: &Path, vectors: Option<&crate::vectors::Index>) -> Result<()> {
    fresh_directory(out)?;
    if let Some(vectors) = vectors {
        vectors.save_provenance(out)?;
    }
    let bpe = cl100k_base()?;
    let mut cells = Vec::new();
    for load in LOADS {
        cells.extend(collect(
            out,
            &bpe,
            &CALIBRATION,
            load,
            &BUDGETS,
            true,
            vectors,
        )?);
    }
    let mut csv = String::from(
        "distractors,budget,arm,contexts,both_before_packing,both_in_prompt,mean_memory_tokens\n",
    );
    let arms: BTreeSet<_> = cells.iter().map(|cell| cell.arm).collect();
    for load in LOADS {
        for budget in BUDGETS {
            for &arm in &arms {
                let rows: Vec<_> = cells
                    .iter()
                    .filter(|cell| (cell.distractors, cell.budget, cell.arm) == (load, budget, arm))
                    .collect();
                let before = rows
                    .iter()
                    .filter(|c| c.packet.intact_before_packing.len() == 2)
                    .count();
                let after = rows
                    .iter()
                    .filter(|c| c.packet.intact_trials.len() == 2)
                    .count();
                let tokens = rows.iter().map(|c| c.packet.tokens).sum::<usize>() / rows.len();
                let arm = serde_json::to_value(arm)?;
                writeln!(
                    csv,
                    "{load},{budget},{},{},{before},{after},{tokens}",
                    arm.as_str().unwrap(),
                    rows.len()
                )?;
            }
        }
    }
    fs::write(out.join("sweep.csv"), &csv)?;
    save(&out.join("coverage.json"), &cells)?;
    print!("{csv}");
    Ok(())
}

pub fn plan(out: &Path, args: &[String], vectors: Option<&crate::vectors::Index>) -> Result<()> {
    let mut budgets = Vec::new();
    let mut load = None;
    let mut repeats = 1;
    let mut pairs = args.chunks_exact(2);
    for pair in &mut pairs {
        match pair[0].as_str() {
            "--budgets" => {
                budgets = pair[1]
                    .split(',')
                    .map(str::parse)
                    .collect::<std::result::Result<_, _>>()?;
            }
            "--distractors" => load = Some(pair[1].parse()?),
            "--repeats" => repeats = pair[1].parse()?,
            _ => return Err(crate::USAGE.into()),
        }
    }
    let load = load.ok_or("choose --distractors using the calibration sweep")?;
    budgets.sort_unstable();
    if !pairs.remainder().is_empty()
        || budgets.is_empty()
        || budgets.windows(2).any(|pair| pair[0] == pair[1])
        || budgets.iter().any(|budget| !BUDGETS.contains(budget))
        || !LOADS.contains(&load)
        || !(1..=10).contains(&repeats)
    {
        return Err(
            "use distinct sweep budgets, a sweep distractor load, and 1..=10 repetitions".into(),
        );
    }
    fresh_directory(out)?;
    if let Some(vectors) = vectors {
        vectors.save_provenance(out)?;
    }
    let bpe = cl100k_base()?;
    let mut cells = Vec::new();
    for workshop in &HOLDOUT {
        cells.extend(collect(
            out, &bpe, workshop, load, &budgets, false, vectors,
        )?);
    }
    actor::prepare(out, cells, repeats)
}

pub fn vector_inputs(path: &Path) -> Result<()> {
    let mut inputs = std::collections::BTreeMap::new();
    for workshop in std::iter::once(&CALIBRATION).chain(HOLDOUT.iter()) {
        for mirror in 0..2 {
            for episode in history(workshop, mirror, *LOADS.last().unwrap()) {
                inputs.insert(crate::vectors::key(&episode.report), episode.report);
            }
        }
        for commission in &workshop.commissions {
            let query = query(commission);
            inputs.insert(crate::vectors::key(&query), query);
        }
    }
    save(path, &inputs)
}

pub fn replay_003(out: &Path, original: &Path) -> Result<()> {
    #[derive(Deserialize)]
    struct SourcePlan {
        cells: Vec<Value>,
        #[serde(default)]
        packets: Vec<Value>,
    }
    let source: SourcePlan = read(original)?;
    let mut cells = Vec::new();
    for mut value in source.cells {
        if let Some(index) = value["packet"].as_u64() {
            value["packet"] = source
                .packets
                .get(usize::try_from(index)?)
                .ok_or("missing original packet")?
                .clone();
        }
        let mut cell: Cell = serde_json::from_value(value)?;
        let (pieces, focus) = match (cell.workshop.as_str(), cell.commission) {
            ("weaving", 0) => (10, [4, 1]),
            ("weaving", 1) => (14, [9, 4]),
            ("weaving", 2) => (12, [7, 6]),
            ("glass", 0) => (16, [0, 7]),
            ("glass", 1) => (8, [9, 4]),
            ("glass", 2) => (12, [3, 0]),
            _ => return Err("expected an Atelier 003 held-out commission".into()),
        };
        cell.board = Some(Board {
            width: 12,
            height: 8,
            pieces,
            focus,
            destination: None,
        });
        cells.push(cell);
    }
    let first = cells.first().ok_or("no original cells")?;
    let keys: BTreeSet<_> = cells
        .iter()
        .map(|c| (&c.workshop, c.commission, c.mirror, c.arm))
        .collect();
    if cells.len() != 24
        || keys.len() != cells.len()
        || cells.iter().any(|c| {
            c.mirror > 1
                || !crate::ARMS.contains(&c.arm)
                || c.budget != first.budget
                || c.distractors != first.distractors
        })
    {
        return Err("expected all 24 original Atelier 003 held-out cells".into());
    }
    fresh_directory(out)?;
    actor::prepare(out, cells, 2)
}
