use crate::{fixture, hash, plan, read, save, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

#[derive(Serialize, Deserialize)]
struct Record {
    round: usize,
    request_sha256: String,
    reply: Value,
}

#[derive(Serialize, Deserialize)]
struct Journal {
    plan_sha256: String,
    attempts: usize,
    committed: BTreeMap<String, Vec<Record>>,
}

fn lock(run: &Path) -> Result<fs::File> {
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(run.join("run.lock"))?;
    file.try_lock()?;
    Ok(file)
}

fn journal(run: &Path, plan: &plan::Plan, sha: String) -> Result<Journal> {
    let path = run.join("attempts.json");
    if !path.exists() {
        return Ok(Journal {
            plan_sha256: sha,
            attempts: 0,
            committed: BTreeMap::new(),
        });
    }
    let saved: Journal = read(&path)?;
    let ids: BTreeSet<_> = plan.jobs.iter().map(|job| job.id.as_str()).collect();
    if saved.plan_sha256 != sha
        || saved.committed.iter().any(|(id, records)| {
            !ids.contains(id.as_str()) || records.iter().enumerate().any(|(i, r)| r.round != i)
        })
        || saved.committed.values().map(Vec::len).sum::<usize>() > saved.attempts
    {
        return Err("attempt journal does not match the frozen plan".into());
    }
    Ok(saved)
}

fn content(reply: &Value) -> &str {
    reply["choices"][0]["message"]["content"]
        .as_str()
        .unwrap_or("")
}

fn answer(reply: &Value) -> Option<fixture::Answer> {
    if reply["choices"][0]["finish_reason"] != "stop" {
        return None;
    }
    serde_json::from_str(content(reply)).ok()
}

fn request(plan: &plan::Plan, job: &plan::Job, previous: Option<&Record>) -> Value {
    let mut prompt = format!(
        "<memory>\n{}\n</memory>\n\n{}",
        plan.memory(job),
        plan.briefs[job.case]
    );
    if let Some(record) = previous {
        let errors = answer(&record.reply).map_or_else(
            || vec!["The prior reply did not satisfy the JSON schema.".into()],
            |a| {
                fixture::visible_errors(
                    fixture::PILOT[job.case],
                    &fixture::Delivered::new(plan.memory(job)),
                    &a,
                )
            },
        );
        let feedback = if errors.is_empty() {
            "The public checks reported no structural errors. Recheck the historical claims and citations.".into()
        } else {
            errors.join("\n")
        };
        prompt.push_str(&format!(
            concat!(
                "\n\nReview your previous answer against the same material. Read the receipt, ",
                "mounting, dispatch and framing evidence as distinct items. Keep an earlier slot ",
                "only if its wording and citation support it. Correct any ID or geometry error.\n",
                "<prior_answer>\n{}\n</prior_answer>\nPublic checks\n{}\n",
                "Return a complete replacement JSON object."
            ),
            content(&record.reply),
            feedback
        ));
    }
    let mut payload = plan.actor.clone();
    payload["messages"] = json!([
        {"role":"system","content":plan.system},
        {"role":"user","content":prompt}
    ]);
    payload
}

fn grok(payload: &Value, key: &str, path: &Path) -> Result<Value> {
    let mut child = Command::new("curl")
        .args([
            "--disable",
            "--silent",
            "--show-error",
            "--fail-with-body",
            "--max-time",
            "900",
            "--config",
            "-",
            "--header",
            "Content-Type: application/json",
        ])
        .arg("https://api.x.ai/v1/chat/completions")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().ok_or("curl did not expose stdin")?;
    let written = writeln!(
        input,
        "header = {}\ndata-binary = {}",
        serde_json::to_string(&format!("Authorization: Bearer {key}"))?,
        serde_json::to_string(&payload.to_string())?,
    );
    drop(input);
    let output = child.wait_with_output()?;
    fs::write(path, &output.stdout)?;
    if !output.status.success() {
        return Err(format!(
            "Grok request failed ({}) with response in {}",
            output.status,
            path.display()
        )
        .into());
    }
    written?;
    let reply: Value = serde_json::from_slice(&output.stdout)?;
    if reply["choices"][0]["finish_reason"].as_str().is_none() {
        return Err(format!("missing completion in {}", path.display()).into());
    }
    Ok(reply)
}

pub fn actor(run: &Path, cap: usize, reviews: usize) -> Result<()> {
    if cap == 0 || reviews > 2 {
        return Err(
            "actor needs a positive cumulative HTTP cap and 0, 1 or 2 review rounds".into(),
        );
    }
    let key = ["GROK_API_KEY", "XAI_API_KEY"]
        .into_iter()
        .filter_map(|name| env::var(name).ok())
        .find(|value| !value.trim().is_empty())
        .ok_or("export GROK_API_KEY or XAI_API_KEY before actor")?;
    collect(run, cap, reviews, |payload, path| grok(payload, &key, path))
}

fn collect(
    run: &Path,
    cap: usize,
    reviews: usize,
    mut transport: impl FnMut(&Value, &Path) -> Result<Value>,
) -> Result<()> {
    let _lock = lock(run)?;
    let (plan, sha) = plan::load(run)?;
    let mut saved = journal(run, &plan, sha)?;
    let ledger = run.join("attempts.json");
    let raw = run.join("raw");
    fs::create_dir_all(&raw)?;
    for round in 0..=reviews {
        for job in &plan.jobs {
            let entries = saved
                .committed
                .get(&job.id)
                .map(Vec::as_slice)
                .unwrap_or_default();
            if entries.len() != round {
                continue;
            }
            if round == 2 && content(&entries[0].reply) == content(&entries[1].reply) {
                continue;
            }
            if saved.attempts >= cap {
                println!(
                    "Cumulative cap {cap} reached with {} first-pass replies",
                    saved.committed.len()
                );
                return Ok(());
            }
            let payload = request(&plan, job, entries.last());
            let request_sha256 = hash(&serde_json::to_vec(&payload)?);
            saved.attempts += 1;
            save(&ledger, &saved)?;
            let raw_path = raw.join(format!("attempt-{:03}.json", saved.attempts));
            let reply = transport(&payload, &raw_path)?;
            saved
                .committed
                .entry(job.id.clone())
                .or_default()
                .push(Record {
                    round,
                    request_sha256,
                    reply,
                });
            save(&ledger, &saved)?;
            println!(
                "Recorded attempt {} for {} in round {round}",
                saved.attempts, job.id
            );
        }
    }
    Ok(())
}

#[derive(Default, Serialize)]
struct FactTotals {
    present: usize,
    correct: usize,
    grounded: usize,
    abstained_when_unavailable: usize,
}

#[derive(Default, Serialize)]
struct ArmTotals {
    first_pass_responses: usize,
    first_pass_layout: usize,
    first_pass_grounded_plan: usize,
    first_pass_facts: BTreeMap<&'static str, FactTotals>,
    ever_grounded_plan: usize,
    reviewed_cases: usize,
}

pub fn score(run: &Path) -> Result<()> {
    let _lock = lock(run)?;
    let (plan, sha) = plan::load(run)?;
    if !run.join("attempts.json").exists() {
        return Err("the actor has not recorded replies in this run".into());
    }
    let saved = journal(run, &plan, sha)?;
    if saved.committed.is_empty() {
        return Err("the actor has not recorded a complete API reply".into());
    }
    let mut scores: BTreeMap<_, ArmTotals> = BTreeMap::new();
    let mut rows = Vec::new();
    let mut blind = Vec::new();
    let mut complete_cases = BTreeMap::<_, usize>::new();
    for job in &plan.jobs {
        let total = scores.entry(job.arm.label()).or_default();
        let Some(records) = saved.committed.get(&job.id) else {
            continue;
        };
        let case = fixture::PILOT[job.case];
        let delivered = fixture::Delivered::new(plan.memory(job));
        let mut ever_grounded_plan = false;
        for record in records {
            let parsed = answer(&record.reply);
            let assessment = fixture::assess(case, &delivered, parsed.as_ref())?;
            if record.round == 0 {
                *complete_cases.entry(case.id).or_default() += 1;
                total.first_pass_responses += 1;
                total.first_pass_layout += usize::from(assessment.layout_valid);
                total.first_pass_grounded_plan += usize::from(assessment.grounded_plan);
                for (key, fact) in &assessment.facts {
                    let current = total.first_pass_facts.entry(*key).or_default();
                    current.present += usize::from(fact.available);
                    current.correct += usize::from(fact.correct);
                    current.grounded += usize::from(fact.grounded);
                    current.abstained_when_unavailable +=
                        usize::from(fact.abstained_when_unavailable);
                }
            }
            ever_grounded_plan |= assessment.grounded_plan;
            rows.push(json!({
                "id":job.id,"case":case.id,"arm":job.arm,"round":record.round,
                "reference_memory_tokens":plan.context_tokens(job),
                "reported_prompt_tokens":record.reply["usage"]["prompt_tokens"],
                "assessment":assessment
            }));
            blind.push(json!({"id":job.id,"round":record.round,"brief":plan.briefs[job.case],
                "answer":content(&record.reply),"finish_reason":record.reply["choices"][0]["finish_reason"]}));
        }
        total.reviewed_cases += usize::from(records.len() > 1);
        total.ever_grounded_plan += usize::from(ever_grounded_plan);
    }
    save(&run.join("blind.json"), &blind)?;
    save(
        &run.join("scores.json"),
        &json!({
            "attempts":saved.attempts,"paired_first_pass_cases":complete_cases.values().filter(|&&n| n == 4).count(),
            "summary":scores,"rows":rows
        }),
    )?;
    println!(
        "Scored {} first-pass replies in {}",
        saved.committed.len(),
        run.display()
    );
    Ok(())
}
