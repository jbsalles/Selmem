use super::{
    blind, complete_journal, draw, evaluate, freeze, frozen, tally, view, Arm, Changes, Evaluation,
    Job, Journal, Plan, Reply, Scale, VERSION as DRAFT_VERSION,
};
use crate::{fresh, hash, lock, save, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::Path};

pub(super) const VERSION: &str = "vangogh-two-distances-002";
const PANELS: [&str; 2] = ["a", "b"];

#[derive(Deserialize, Serialize, PartialEq, Eq)]
pub(super) struct Source {
    plan_sha256: String,
    journal_sha256: String,
    pub(super) mock: bool,
}

fn original(run: &Path) -> Result<(Plan, Journal, Source)> {
    let (plan, plan_sha256) = frozen(run)?;
    if plan.version != DRAFT_VERSION {
        return Err("the source must be the original draft run".into());
    }
    let (journal, journal_sha256) = complete_journal(run, &plan, &plan_sha256)?;
    let source = Source {
        plan_sha256,
        journal_sha256,
        mock: journal.mock,
    };
    Ok((plan, journal, source))
}

fn image(pixmap: &tiny_skia::Pixmap) -> Result<Value> {
    let png = STANDARD.encode(pixmap.encode_png()?);
    Ok(json!({
        "type": "image_url",
        "image_url": { "url": format!("data:image/png;base64,{png}"), "detail": "high" },
    }))
}

pub fn plan(draft: &Path, run: &Path) -> Result<()> {
    let _draft_lock = lock(&draft.join("run.lock"))?;
    let (mut plan, journal, source) = original(draft)?;
    for job in &mut plan.jobs {
        let reply = &journal.replies[&job.id];
        if let Some(problem) = &reply.problem {
            return Err(format!("draft {} could not be rendered: {problem}", job.id).into());
        }
        let [near, far] = draw(&reply.raw_drawing)?;
        let messages = job.request["messages"]
            .as_array_mut()
            .ok_or("missing draft messages")?;
        messages.push(json!({"role": "assistant", "content": reply.raw_drawing}));
        messages.push(json!({
            "role": "user",
            "content": [
                {"type":"text", "text":"This is the rendered draft at 32 pixels."},
                image(&far)?,
                {"type":"text", "text":"This is the same draft at 768 pixels."},
                image(&near)?,
                {"type":"text", "text":concat!(
                    "Revise this draft for the original brief. Make the requested near subject ",
                    "read first in the large image. Preserve the legibility of the requested ",
                    "far subject in the thumbnail. Use the original drawing schema and three ",
                    "inks on one shared canvas. Return only the complete revised geometry as JSON."
                )}
            ],
        }));
        let new_id = hash(
            format!(
                "{VERSION}/{}/{}/{}",
                source.plan_sha256, source.journal_sha256, job.id
            )
            .as_bytes(),
        )[..20]
            .to_owned();
        job.draft_id = Some(std::mem::replace(&mut job.id, new_id));
    }
    plan.version = VERSION.into();
    plan.revision = Some(source);
    fresh(run)?;
    let _run_lock = lock(&run.join("run.lock"))?;
    freeze(run, &plan)?;
    println!(
        "Froze {} paired revisions with two rendered views each",
        plan.jobs.len()
    );
    Ok(())
}

struct Comparison {
    draft: Plan,
    draft_journal: Journal,
    revised: Plan,
    revised_journal: Journal,
    revised_sha: String,
}

impl Comparison {
    fn load(draft: &Path, run: &Path) -> Result<Self> {
        let (draft, draft_journal, source) = original(draft)?;
        let (revised, revised_sha) = frozen(run)?;
        if revised.revision.as_ref() != Some(&source)
            || revised.jobs.len() != draft.jobs.len()
            || draft.jobs.iter().zip(&revised.jobs).any(|(before, after)| {
                after.draft_id.as_deref() != Some(before.id.as_str())
                    || (before.brief, before.draw, before.arm, before.memory_tokens)
                        != (after.brief, after.draw, after.arm, after.memory_tokens)
            })
        {
            return Err("the revision plan does not match these drafts".into());
        }
        let (revised_journal, _) = complete_journal(run, &revised, &revised_sha)?;
        if draft_journal.mock != revised_journal.mock {
            return Err("comparison requires matching execution modes".into());
        }
        Ok(Self {
            draft,
            draft_journal,
            revised,
            revised_journal,
            revised_sha,
        })
    }

    fn drawings(&self, panel: usize) -> impl Iterator<Item = (&Job, &Reply)> {
        self.draft
            .jobs
            .iter()
            .zip(&self.revised.jobs)
            .map(move |(before, after)| {
                // Each arm and brief has two draws. Give each panel one draft and one revision.
                let (job, journal) = if (before.brief + before.draw) % 2 == panel {
                    (before, &self.draft_journal)
                } else {
                    (after, &self.revised_journal)
                };
                (job, &journal.replies[&job.id])
            })
    }
}

pub fn panels(draft: &Path, run: &Path, out: &Path) -> Result<()> {
    let _draft_lock = lock(&draft.join("run.lock"))?;
    let _run_lock = lock(&run.join("run.lock"))?;
    let comparison = Comparison::load(draft, run)?;
    fresh(out)?;
    for (panel, name) in PANELS.iter().enumerate() {
        blind(&out.join(name), comparison.drawings(panel), true)?;
    }
    println!("Wrote four blinded panels to {}", out.display());
    Ok(())
}

pub fn score(draft: &Path, run: &Path, ratings: &Path) -> Result<()> {
    let _draft_lock = lock(&draft.join("run.lock"))?;
    let _run_lock = lock(&run.join("run.lock"))?;
    let comparison = Comparison::load(draft, run)?;
    let views = (0..PANELS.len()).flat_map(|panel| {
        comparison
            .drawings(panel)
            .filter(|(_, reply)| reply.problem.is_none())
            .flat_map(move |(job, _)| {
                [Scale::Near, Scale::Far]
                    .map(|scale| (view(job, scale, true), Some((panel, scale))))
            })
    });
    let votes = tally(views, ratings)?;
    let before = evaluate(
        comparison.draft.drawings(&comparison.draft_journal),
        &votes,
        true,
    )?;
    let after = evaluate(
        comparison.revised.drawings(&comparison.revised_journal),
        &votes,
        true,
    )?;
    let Evaluation {
        totals: before_totals,
        outcomes: before_outcomes,
        ..
    } = before;
    let Evaluation {
        totals: after_totals,
        outcomes: after_outcomes,
        ..
    } = after;
    let mut changes = BTreeMap::<Arm, Changes>::new();
    let mut pairs = Vec::new();
    for (key @ (brief, draw, arm), before) in before_outcomes {
        let after = after_outcomes[&key];
        changes.entry(arm).or_default().record(before, after);
        pairs.push(json!({
            "brief": brief, "draw": draw, "arm": arm,
            "draft_near_far": before, "revision_near_far": after,
        }));
    }
    let report = json!({
        "version": VERSION,
        "draft": comparison.revised.revision,
        "revision_plan_sha256": comparison.revised_sha,
        "draft_totals": before_totals,
        "revision_totals": after_totals,
        "changes": changes,
        "pairs": pairs,
    });
    save(&run.join("revision-scores.json"), &report)?;
    println!("{}", serde_json::to_string_pretty(&report["changes"])?);
    Ok(())
}
