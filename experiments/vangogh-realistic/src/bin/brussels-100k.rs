#[path = "brussels_100k/corpus.rs"]
mod corpus;
#[path = "brussels_100k/fixture.rs"]
mod fixture;
#[path = "../grok_chat.rs"]
mod grok_chat;
#[path = "brussels_100k/rank.rs"]
mod rank;

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, env, fs, path::Path};
use tiktoken_rs::{cl100k_base, CoreBPE};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const EDITION_SHA: &str = "54e5513c2e6540946d7bc5a8739d9517b2de987941843204d2ab6ec3ec9a2167";
const CUTOFF: &str = "let830";
const MODEL: &str = "grok-4.3";
const BUDGET: usize = 100_000;
const VERSION: &str = "brussels-100k-v1";

fn actor_settings() -> Value {
    json!({
        "model":MODEL, "temperature":0, "max_completion_tokens":1800, "reasoning_effort":"none",
        "response_format":{"type":"json_object"}
    })
}

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn count(bpe: &CoreBPE, text: &str) -> usize {
    bpe.encode_ordinary(text).len()
}

fn read<T: DeserializeOwned>(path: &Path) -> Result<T> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

fn save(path: &Path, value: &impl Serialize) -> Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
    fs::rename(tmp, path)?;
    Ok(())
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

#[derive(Serialize, Deserialize)]
struct Job {
    id: String,
    case: usize,
    arm: String,
    memory: String,
}

impl Job {
    fn new(case: usize, arm: &str, memory: String) -> Self {
        let id = hash(format!("{VERSION}/{case}/{arm}/{}", hash(memory.as_bytes())).as_bytes());
        Self {
            id: id[..20].into(),
            case,
            arm: arm.into(),
            memory,
        }
    }

    fn request(&self, plan: &Plan) -> Value {
        let mut request = plan.actor.clone();
        request["messages"] = json!([
            {"role":"system","content":plan.system},
            {"role":"user","content":format!("<memory>\n{}\n</memory>\n\n{}", self.memory, plan.briefs[self.case])}
        ]);
        request
    }
}

#[derive(Serialize, Deserialize)]
struct Plan {
    version: String,
    corpus_sha256: String,
    memory_sha256: String,
    ranker: String,
    budget: usize,
    actor: Value,
    system: String,
    briefs: Vec<String>,
    jobs: Vec<Job>,
}

impl Plan {
    fn freeze(&self, run: &Path) -> Result<()> {
        fs::create_dir(run)?;
        let path = run.join("plan.json");
        save(&path, self)?;
        fs::write(run.join("plan.sha256"), hash(&fs::read(path)?))?;
        Ok(())
    }
}

fn open_plan(run: &Path) -> Result<(Plan, String)> {
    let bytes = fs::read(run.join("plan.json"))?;
    let sha = hash(&bytes);
    let plan: Plan = serde_json::from_slice(&bytes)?;
    let ids = plan
        .jobs
        .iter()
        .map(|j| &j.id)
        .collect::<std::collections::BTreeSet<_>>();
    if fs::read_to_string(run.join("plan.sha256"))?.trim() != sha
        || plan.version != VERSION
        || plan.budget != BUDGET
        || plan.briefs.len() != fixture::CASES.len()
        || plan.actor != actor_settings()
        || plan.jobs.is_empty()
        || ids.len() != plan.jobs.len()
        || plan.jobs.iter().any(|j| {
            j.case >= fixture::CASES.len()
                || j.id.len() != 20
                || !j.id.bytes().all(|c| c.is_ascii_hexdigit())
        })
    {
        return Err("invalid frozen plan".into());
    }
    Ok((plan, sha))
}

fn checked_corpus(
    path: &Path,
    memory: &Path,
) -> Result<(corpus::Edition, String, corpus::Readout)> {
    let (edition, sha) = corpus::Edition::open(path)?;
    fixture::verify_sources(&edition)?;
    let readout = corpus::frozen_readout(memory, &sha)?;
    Ok((edition, sha, readout))
}

fn validate(path: &Path) -> Result<()> {
    let (edition, _) = corpus::Edition::open(path)?;
    fixture::verify_sources(&edition)?;
    for case in fixture::CASES {
        let (retained, _, count) = fixture::optimum(case)?;
        println!(
            "{}: {count} feasible orders; optimum retains {retained} submitted works",
            case.id
        );
    }
    Ok(())
}

fn export_embedding_inputs(path: &Path, memory: &Path, out: &Path) -> Result<()> {
    if out.exists() {
        return Err("embedding-inputs requires a fresh output file".into());
    }
    let (edition, _, readout) = checked_corpus(path, memory)?;
    let inputs: BTreeMap<_, _> = corpus::raw(&edition)
        .into_iter()
        .chain(readout.documents)
        .map(|doc| doc.text)
        .chain(fixture::CASES.into_iter().flat_map(fixture::queries))
        .map(|text| (hash(text.as_bytes()), text))
        .collect();
    save(out, &inputs)
}

fn plan(path: &Path, memory: &Path, run: &Path, vectors: Option<&Path>) -> Result<()> {
    if run.exists() {
        return Err("plan requires a fresh run directory".into());
    }
    let bpe = cl100k_base()?;
    let (edition, corpus_sha256, readout) = checked_corpus(path, memory)?;
    let memory_sha256 = hash(&fs::read(memory)?);
    let raw = corpus::raw(&edition);
    let rag = rank::Ranker::new(&raw);
    let selmem = rank::Ranker::new(&readout.documents);
    let digest =
        rank::summary(&bpe, &raw, BUDGET).map_err(|e| format!("chronological extract: {e}"))?;
    let vectors: Option<rank::Vectors> = vectors.map(read).transpose()?;
    let ranker = vectors.as_ref().map_or_else(
        || "multi-query BM25 + TF-IDF cosine RRF, source rerank".into(),
        |cache| {
            format!(
                "multi-query BM25 + {} cosine RRF, source rerank",
                cache.model
            )
        },
    );
    let mut cases = Vec::new();
    let mut jobs = Vec::new();
    let mut ablation = Vec::new();
    let mut intervention = json!({"status":"source absent from the frozen SelMem context"});
    for (i, case) in fixture::CASES.into_iter().enumerate() {
        let (retained, order, count) = fixture::optimum(case)?;
        cases.push(json!({
            "case":case.id, "max_submitted":retained, "example_hang":order,
            "feasible_orders":count,
        }));
        let queries = fixture::queries(case);
        let ranked = selmem.rank(&queries, vectors.as_ref())?;
        let lived = rank::pack(&bpe, &readout.documents, &ranked, BUDGET, None)
            .map_err(|e| format!("SelMem context for {}: {e}", case.id))?;
        if i == 0 {
            let present = rank::context_letters(&lived);
            if [fixture::TARGET_LETTER, fixture::PLACEBO_LETTER]
                .iter()
                .all(|id| present.contains(*id))
            {
                for (arm, id) in [
                    ("target_removed", fixture::TARGET_LETTER),
                    ("placebo_removed", fixture::PLACEBO_LETTER),
                ] {
                    let context = rank::pack(&bpe, &readout.documents, &ranked, BUDGET, Some(id))?;
                    if rank::context_letters(&context).contains(id) || lived == context {
                        return Err("source removal did not change the intended context".into());
                    }
                    ablation.push(Job::new(i, arm, context));
                }
                ablation.push(Job::new(i, "restored", lived.clone()));
                intervention = json!({"status":"planned", "case":case.id, "target":fixture::TARGET_LETTER, "placebo":fixture::PLACEBO_LETTER});
            }
        }
        let raw_context = rank::pack(
            &bpe,
            &raw,
            &rag.rank(&queries, vectors.as_ref())?,
            BUDGET,
            None,
        )?;
        for (arm, context) in [
            ("selmem", lived),
            ("rag", raw_context),
            ("chronological_extract", digest.clone()),
        ] {
            jobs.push(Job::new(i, arm, context));
        }
    }
    jobs.sort_by(|a, b| a.id.cmp(&b.id));
    ablation.sort_by(|a, b| a.id.cmp(&b.id));
    let plan = Plan {
        version: VERSION.into(),
        corpus_sha256,
        memory_sha256,
        ranker,
        budget: BUDGET,
        actor: actor_settings(),
        system: fixture::SYSTEM.into(),
        briefs: fixture::CASES.into_iter().map(fixture::brief).collect(),
        jobs,
    };
    if let Some(parent) = run.parent().filter(|path| !path.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    plan.freeze(run)?;
    save(
        &run.join("preflight.json"),
        &json!({
            "cutoff":CUTOFF, "letters":readout.letter_count, "events":readout.events,
            "source_tokens":readout.source_tokens, "admitted":readout.admitted, "nights":readout.nights,
            "surviving_body_tokens":readout.surviving_body_tokens,
            "ranker":plan.ranker, "case_solutions":cases, "intervention":intervention,
            "actor":plan.actor, "memory_tokens_per_request":BUDGET
        }),
    )?;
    if !ablation.is_empty() {
        Plan {
            jobs: ablation,
            ..plan
        }
        .freeze(&run.join("intervention"))?;
    }
    println!("Froze 12 primary requests with {BUDGET} reference memory tokens each");
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct Journal {
    plan_sha256: String,
    attempts: usize,
    mock: bool,
    replies: BTreeMap<String, Value>,
}

fn actor(run: &Path, cap: usize, mock: bool) -> Result<()> {
    let _lock = lock(run)?;
    let (plan, sha) = open_plan(run)?;
    let path = run.join("attempts.json");
    let mut saved: Journal = if path.exists() {
        read(&path)?
    } else {
        Journal {
            plan_sha256: sha.clone(),
            attempts: 0,
            mock,
            replies: BTreeMap::new(),
        }
    };
    if saved.plan_sha256 != sha || saved.mock != mock {
        return Err("journal belongs to another plan or execution mode".into());
    }
    let key = if !mock && saved.replies.len() < plan.jobs.len() && saved.attempts < cap {
        let key = env::var("GROK_API_KEY").map_err(|_| "set GROK_API_KEY before actor")?;
        if key.trim().is_empty() {
            return Err("set GROK_API_KEY before actor".into());
        }
        key
    } else {
        String::new()
    };
    let raw = run.join("raw");
    fs::create_dir_all(&raw)?;
    for job in &plan.jobs {
        if saved.replies.contains_key(&job.id) {
            continue;
        }
        if saved.attempts >= cap {
            return Err(format!(
                "cumulative cap {cap} reached with {}/{} replies",
                saved.replies.len(),
                plan.jobs.len()
            )
            .into());
        }
        saved.attempts += 1;
        save(&path, &saved)?;
        let reply = if mock {
            let text = serde_json::to_string(&fixture::mock_answer(fixture::CASES[job.case])?)?;
            json!({"choices":[{"finish_reason":"stop","message":{"content":text}}]})
        } else {
            grok_chat::grok(
                &job.request(&plan),
                &key,
                &raw.join(format!("attempt-{}.json", saved.attempts)),
                900,
            )?
        };
        saved.replies.insert(job.id.clone(), reply);
        save(&path, &saved)?;
        println!(
            "Saved {}/{} responses",
            saved.replies.len(),
            plan.jobs.len()
        );
    }
    let blind: Vec<_> = plan
        .jobs
        .iter()
        .map(|job| {
            let result = &saved.replies[&job.id]["choices"][0];
            json!({"id":job.id,"brief":plan.briefs[job.case],
            "answer":result["message"]["content"], "finish_reason":result["finish_reason"]})
        })
        .collect();
    save(
        &run.join("blind.json"),
        &json!({"mock":mock,"proposals":blind}),
    )
}

fn parse_answer(response: &Value) -> Result<fixture::Answer> {
    let choice = &response["choices"][0];
    if choice["finish_reason"] != "stop" {
        return Err("missing or truncated response".into());
    }
    let raw = choice["message"]["content"]
        .as_str()
        .ok_or("missing response text")?
        .trim();
    let json = raw
        .strip_prefix("```json")
        .and_then(|s| s.strip_suffix("```"))
        .unwrap_or(raw)
        .trim();
    Ok(serde_json::from_str(json)?)
}

fn score(run: &Path) -> Result<()> {
    let _lock = lock(run)?;
    let (plan, sha) = open_plan(run)?;
    let journal: Journal = read(&run.join("attempts.json"))?;
    if journal.plan_sha256 != sha
        || !plan
            .jobs
            .iter()
            .all(|job| journal.replies.contains_key(&job.id))
    {
        return Err("score requires a complete matching journal".into());
    }
    let mut rows = Vec::new();
    let mut tally: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for job in &plan.jobs {
        let reply = &journal.replies[&job.id];
        let letters = rank::context_letters(&job.memory);
        let assessment = match parse_answer(reply) {
            Ok(answer) => fixture::evaluate(fixture::CASES[job.case], &answer, &letters)?,
            Err(error) => json!({"valid":false,"errors":[error.to_string()]}),
        };
        let entry = tally.entry(&job.arm).or_default();
        entry.0 += usize::from(assessment["valid"] == true);
        entry.1 += 1;
        rows.push(
            json!({"id":job.id,"case":fixture::CASES[job.case].id,"arm":job.arm,
            "assessment":assessment, "reported_prompt_tokens":reply["usage"]["prompt_tokens"]}),
        );
    }
    let summary: BTreeMap<_, _> = tally
        .into_iter()
        .map(|(arm, (valid, total))| (arm, json!({"valid":valid,"cases":total})))
        .collect();
    save(
        &run.join("scores.json"),
        &json!({"mock":journal.mock,"summary":summary,"rows":rows}),
    )?;
    println!("{}", serde_json::to_string_pretty(&summary)?);
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args().collect();
    match args[1..].iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["validate", file] => validate(Path::new(file)),
        ["replay", file, out] => selmem::encode::scoring::with_novelty_cache(|| {
            corpus::replay(Path::new(file), Path::new(out), &cl100k_base()?)
        }),
        ["embedding-inputs", file, mem, out] => export_embedding_inputs(Path::new(file), Path::new(mem), Path::new(out)),
        ["plan", file, mem, run] => plan(Path::new(file), Path::new(mem), Path::new(run), None),
        ["plan", file, mem, run, "--vectors", vectors] => plan(Path::new(file), Path::new(mem), Path::new(run), Some(Path::new(vectors))),
        ["actor", run, cap] => actor(Path::new(run), cap.parse()?, false),
        ["actor", run, cap, "--mock"] => actor(Path::new(run), cap.parse()?, true),
        ["score", run] => score(Path::new(run)),
        _ => Err("usage: brussels-100k validate CORPUS.json | replay CORPUS.json FRESH_READOUT.json | embedding-inputs CORPUS.json READOUT.json OUT.json | plan CORPUS.json READOUT.json FRESH_RUN [--vectors CACHE.json] | actor RUN MAX_HTTP_CALLS [--mock] | score RUN".into()),
    }
}
