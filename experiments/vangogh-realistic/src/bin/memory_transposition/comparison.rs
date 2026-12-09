use crate::{bm25, calibration, clean, design, file_hash, hash, history, read, run, save, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::{fs, path::Path};

const BUDGET: usize = 640;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Qualification,
    Comparison,
}

impl Phase {
    pub fn parse(name: &str) -> Result<Self> {
        match name {
            "qualification" => Ok(Self::Qualification),
            "comparison" => Ok(Self::Comparison),
            _ => Err("choose qualification or comparison".into()),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Qualification => "qualification",
            Self::Comparison => "comparison",
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Job {
    id: String,
    condition: String,
    history: usize,
    brief: usize,
    repeat: usize,
    memory_tokens: usize,
    request: Value,
}

impl Job {
    fn from_context(
        condition: &str,
        history: usize,
        brief: usize,
        repeat: usize,
        context: &str,
        tokens: usize,
    ) -> Self {
        let text = design::BRIEFS[brief];
        let user = format!("<earlier_memory>\n{context}\n</earlier_memory>\n\n{text}");
        Self {
            id: String::new(),
            condition: condition.into(),
            history,
            brief,
            repeat,
            memory_tokens: tokens,
            request: design::request(design::SYSTEM, &user, 0.65, 720),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Plan {
    phase: Phase,
    acquisition_sha256: String,
    jobs: Vec<Job>,
}

fn freeze(root: &Path, mut plan: Plan) -> Result<()> {
    for job in &mut plan.jobs {
        let request_hash = hash(&serde_json::to_vec(&job.request)?);
        job.id = hash(
            format!(
                "{}/{}/{}/{}/{}/{request_hash}",
                plan.phase.name(),
                job.history,
                job.condition,
                job.brief,
                job.repeat
            )
            .as_bytes(),
        )[..22]
            .into();
    }
    plan.jobs.sort_by(|a, b| a.id.cmp(&b.id));
    let dir = root.join(plan.phase.name());
    fs::create_dir_all(&dir)?;
    let _lock = run::lock(&dir)?;
    let path = dir.join("plan.json");
    let bytes = serde_json::to_vec_pretty(&plan)?;
    if path.exists() {
        if fs::read(&path)? != bytes {
            return Err("this directory already contains a different frozen plan".into());
        }
    } else {
        save(&path, &plan)?;
    }
    fs::write(dir.join("plan.sha256"), hash(&bytes))?;
    println!(
        "Froze {} {} requests per actor",
        plan.jobs.len(),
        plan.phase.name()
    );
    Ok(())
}

pub fn qualification(root: &Path) -> Result<()> {
    let (acquisition, digest) = run::acquisition(root)?;
    let focal = acquisition.actor_focal.as_deref().unwrap_or("print");
    let tokenizer = tiktoken_rs::cl100k_base()?;
    let mut contexts = vec![("empty", String::new())];
    for (condition, life) in ["oracle_a", "oracle_b"].into_iter().zip(&acquisition.lives) {
        let mut notes = Vec::new();
        for pair in &life.pairs {
            notes.push(if pair.focal.episode == focal {
                calibration::fixture_gist(pair)?
            } else {
                pair.focal.gist.clone()
            });
        }
        let notes: [String; 2] = notes
            .try_into()
            .map_err(|_| "expected two focal episodes")?;
        // The same host metadata is used with either authored interpretation.
        contexts.push((condition, design::context(&acquisition, 0, &notes)));
    }
    let mut jobs = Vec::new();
    for (condition, context) in contexts {
        let tokens = tokenizer.encode_ordinary(&context).len();
        if tokens > BUDGET {
            return Err("qualification context exceeds the shared token ceiling".into());
        }
        for brief in 0..design::BRIEFS.len() {
            for repeat in 0..design::REPEATS {
                jobs.push(Job::from_context(
                    condition, 0, brief, repeat, &context, tokens,
                ));
            }
        }
    }
    freeze(
        root,
        Plan {
            phase: Phase::Qualification,
            acquisition_sha256: digest,
            jobs,
        },
    )
}

pub fn comparison(root: &Path, tei: &Path) -> Result<()> {
    let transposition = run::actor_plan(root)?;
    let index = bm25::Bm25::new(history::raw_documents(tei)?);
    let tokenizer = tiktoken_rs::cl100k_base()?;
    let mut jobs = transposition
        .jobs
        .into_iter()
        .map(|job| Job {
            id: String::new(),
            condition: job.arm.name().into(),
            history: job.host,
            brief: job.brief,
            repeat: job.repeat,
            memory_tokens: job.memory_tokens,
            request: job.request,
        })
        .collect::<Vec<_>>();
    for (brief, text) in design::BRIEFS.iter().enumerate() {
        let context = bm25::pack(&tokenizer, index.ranked(text), BUDGET);
        let tokens = tokenizer.encode_ordinary(&context).len();
        for history in 0..history::LIVES.len() {
            for repeat in 0..design::REPEATS {
                jobs.push(Job::from_context(
                    "raw_bm25", history, brief, repeat, &context, tokens,
                ));
            }
        }
    }
    freeze(
        root,
        Plan {
            phase: Phase::Comparison,
            acquisition_sha256: transposition.acquisition_sha256,
            jobs,
        },
    )
}

fn load(root: &Path, phase: Phase) -> Result<(Plan, String)> {
    let (_, acquisition_sha256) = run::acquisition(root)?;
    let dir = root.join(phase.name());
    let path = dir.join("plan.json");
    let digest = file_hash(&path)?;
    if fs::read_to_string(dir.join("plan.sha256"))?.trim() != digest {
        return Err("matrix plan checksum mismatch".into());
    }
    let plan: Plan = read(&path)?;
    let expected = match phase {
        Phase::Qualification => 3,
        Phase::Comparison => 4 * history::LIVES.len(),
    } * design::BRIEFS.len()
        * design::REPEATS;
    let unique = plan
        .jobs
        .iter()
        .map(|job| job.id.as_str())
        .collect::<BTreeSet<_>>();
    if plan.phase != phase
        || plan.acquisition_sha256 != acquisition_sha256
        || plan.jobs.len() != expected
        || unique.len() != expected
        || plan.jobs.iter().any(|j| {
            j.memory_tokens > BUDGET
                || j.brief >= design::BRIEFS.len()
                || j.repeat >= design::REPEATS
                || j.history >= history::LIVES.len()
        })
    {
        return Err("invalid or mismatched matrix plan".into());
    }
    Ok((plan, digest))
}

pub fn collect(root: &Path, phase: Phase, model: run::ActorModel, cap: usize) -> Result<()> {
    let (plan, digest) = load(root, phase)?;
    let dir = root.join(phase.name()).join(model.name());
    run::collect_matrix(
        &dir,
        &digest,
        model,
        cap,
        plan.jobs.iter().map(|j| (j.id.as_str(), &j.request)),
    )
}

pub fn blind(root: &Path, phase: Phase) -> Result<()> {
    let (plan, digest) = load(root, phase)?;
    let dir = root.join(phase.name());
    let _lock = run::lock(&dir)?;
    let mut sheet = BTreeMap::new();
    let mut key = BTreeMap::new();
    for model in run::ActorModel::ALL {
        let journal = run::journal(&dir.join(model.name()), &digest)?;
        let replies = journal.replies();
        for job in &plan.jobs {
            let reply = replies
                .get(job.id.as_str())
                .ok_or("both actors must complete the matrix")?;
            let proposal = (reply["choices"][0]["finish_reason"] == "stop")
                .then(|| {
                    reply["choices"][0]["message"]["content"]
                        .as_str()
                        .and_then(|s| serde_json::from_str::<Value>(s).ok())
                        .and_then(|s| s["proposal"].as_str().map(clean))
                        .filter(|s| (100..=180).contains(&s.split_whitespace().count()))
                })
                .flatten();
            let blind_id =
                hash(format!("{digest}/{}/{}", model.name(), job.id).as_bytes())[..16].to_owned();
            sheet.insert(
                blind_id.clone(),
                json!({
                    "id": blind_id,
                    "brief": design::BRIEFS[job.brief],
                    "proposal": proposal,
                    "feasible": null, "utility": null, "originality": null, "signature": null,
                }),
            );
            key.insert(
                blind_id,
                json!({
                    "actor": model.name(), "condition": job.condition, "history": job.history,
                    "brief": job.brief, "repeat": job.repeat, "memory_tokens": job.memory_tokens,
                }),
            );
        }
    }
    save(
        &dir.join("blind-matrix.json"),
        &sheet.into_values().collect::<Vec<_>>(),
    )?;
    save(&dir.join("condition-key.json"), &key)?;
    println!("Exported {} blind rows", key.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_switch_keeps_the_frozen_content_and_settings_identical() {
        let frozen = Job::from_context("oracle_a", 0, 0, 0, "A remembered technique.", 4);
        let grok = run::ActorModel::Grok.request(&frozen.request);
        let mut terra = run::ActorModel::Terra.request(&frozen.request);
        assert_eq!(terra["model"], "gpt-6.1-terra");
        terra["model"] = json!("grok-4.3");
        assert_eq!(grok, terra);
        assert_eq!(grok["reasoning_effort"], "none");
    }
}
