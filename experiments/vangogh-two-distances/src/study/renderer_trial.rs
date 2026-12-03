use super::{
    blind, evaluate, freeze, frozen, tally, texture_canvas, view, Arm, Changes, Evaluation, Job,
    Journal, Plan, Renderer, Scale, BRIEFS, VERSION as SOURCE_VERSION,
};
use crate::{fresh, hash, lock, poster, save, Result};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub(super) const VERSION: &str = "vangogh-two-distances-003";
const ARMS: [Arm; 4] = [Arm::Grok, Arm::Rag, Arm::SelMem, Arm::SelMemAblated];
const RENDERERS: [Renderer; 2] = [Renderer::Classic, Renderer::BalancedTexture];
const PANELS: [&str; 2] = ["a", "b"];

pub(super) fn validate(plan: &Plan) -> Result<()> {
    let expected = BRIEFS.len() * ARMS.len() * RENDERERS.len();
    let ids: BTreeSet<_> = plan.jobs.iter().map(|job| &job.id).collect();
    let conditions: BTreeSet<_> = plan
        .jobs
        .iter()
        .map(|job| (job.brief, job.arm, job.renderer))
        .collect();
    if plan.jobs.len() != expected
        || ids.len() != expected
        || conditions.len() != expected
        || plan
            .jobs
            .iter()
            .any(|job| job.brief >= BRIEFS.len() || job.draw != 0)
    {
        return Err("expected one drawing per brief, memory arm, and renderer".into());
    }
    Ok(())
}

pub fn plan(source: &Path, run: &Path) -> Result<()> {
    let _source_lock = lock(&source.join("run.lock"))?;
    let (mut plan, sha) = frozen(source)?;
    if plan.version != SOURCE_VERSION {
        return Err("texture-plan requires an original prompt plan".into());
    }
    let mut jobs = Vec::new();
    for original in plan.jobs.iter().filter(|job| job.draw == 0) {
        let original_system = &original.request["messages"][0];
        if original_system["role"] != "system" || original_system["content"] != poster::INSTRUCTIONS
        {
            return Err("expected the classic system prompt in the source plan".into());
        }
        for renderer in RENDERERS {
            let mut job = original.clone();
            job.id = hash(format!("{VERSION}/{sha}/{}/{renderer:?}", original.id).as_bytes())[..20]
                .to_owned();
            job.renderer = renderer;
            if renderer == Renderer::BalancedTexture {
                job.request["messages"][0]["content"] = poster::texture::INSTRUCTIONS.into();
            }
            jobs.push(job);
        }
    }
    jobs.sort_by(|a, b| a.id.cmp(&b.id));
    plan.version = VERSION.into();
    plan.renderer_source_sha256 = Some(sha);
    plan.jobs = jobs;
    validate(&plan)?;
    fresh(run)?;
    let _lock = lock(&run.join("run.lock"))?;
    freeze(run, &plan)?;
    println!(
        "Froze {} requests for the paired renderer comparison",
        plan.jobs.len()
    );
    Ok(())
}

fn panel(job: &Job) -> usize {
    (job.brief + job.arm as usize + usize::from(job.renderer == Renderer::BalancedTexture))
        % PANELS.len()
}

pub(super) fn export(run: &Path, plan: &Plan, journal: &Journal) -> Result<()> {
    for (number, name) in PANELS.iter().enumerate() {
        blind(
            &run.join("blind").join(name),
            plan.drawings(journal)
                .filter(|(job, _)| panel(job) == number),
            true,
        )?;
    }
    let mut coverage = Vec::new();
    for (job, reply) in plan
        .drawings(journal)
        .filter(|(job, _)| job.renderer == Renderer::BalancedTexture)
    {
        let cells = if reply.problem.is_some() {
            None
        } else {
            Some(texture_canvas(&reply.raw_drawing)?.coverage())
        };
        coverage.push(json!({
            "job": job.id, "brief": job.brief, "arm": job.arm, "problem": reply.problem,
            "coverage": cells,
        }));
    }
    save(
        &run.join("texture-coverage.json"),
        &json!({"mock": journal.mock, "drawings": coverage}),
    )
}

pub(super) fn score(
    run: &Path,
    plan: &Plan,
    journal: &Journal,
    sha: &str,
    ratings: &Path,
) -> Result<()> {
    let views = plan
        .drawings(journal)
        .filter(|(_, reply)| reply.problem.is_none())
        .flat_map(|(job, _)| {
            [Scale::Near, Scale::Far]
                .map(|scale| (view(job, scale, true), Some((panel(job), scale))))
        });
    let votes = tally(views, ratings)?;
    let [classic, texture] = RENDERERS.map(|renderer| {
        evaluate(
            plan.drawings(journal)
                .filter(|(job, _)| job.renderer == renderer),
            &votes,
            true,
        )
    });
    let Evaluation {
        totals: classic_totals,
        outcomes: classic_outcomes,
        far_subject_at_both_sizes: classic_carryover,
    } = classic?;
    let Evaluation {
        totals: texture_totals,
        outcomes: texture_outcomes,
        far_subject_at_both_sizes: texture_carryover,
    } = texture?;
    let mut changes = BTreeMap::<Arm, Changes>::new();
    let mut pairs = Vec::new();
    for (key @ (brief, _, arm), classic) in classic_outcomes {
        let texture = texture_outcomes[&key];
        changes.entry(arm).or_default().record(classic, texture);
        pairs.push(json!({
            "brief": brief, "arm": arm, "classic_near_far": classic, "texture_near_far": texture,
        }));
    }
    let report = json!({
        "version": VERSION, "plan_sha256": sha, "source_plan_sha256": plan.renderer_source_sha256,
        "mock": journal.mock, "classic": classic_totals, "balanced_texture": texture_totals,
        "far_subject_at_both_sizes": {"classic": classic_carryover, "balanced_texture": texture_carryover},
        "changes": changes, "pairs": pairs,
    });
    save(&run.join("renderer-scores.json"), &report)?;
    println!("{}", serde_json::to_string_pretty(&report["changes"])?);
    Ok(())
}
