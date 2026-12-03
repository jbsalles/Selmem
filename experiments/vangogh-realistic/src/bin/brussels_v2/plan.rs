use crate::{
    corpus::{Corpus, Readout, CUTOFF},
    file_hash, fixture, hash, rank, read, write_new, Result,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

const VERSION: &str = "brussels-100k-v2";
pub const MODEL: &str = "grok-4.3";
pub const BUDGET: usize = 100_000;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Arm {
    SelmemCalendar,
    SelmemSourcePassages,
    Rag,
    ChronologicalExtract,
}
impl Arm {
    pub fn label(self) -> &'static str {
        match self {
            Self::SelmemCalendar => "selmem_calendar",
            Self::SelmemSourcePassages => "selmem_source_passages",
            Self::Rag => "rag",
            Self::ChronologicalExtract => "chronological_extract",
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct Context {
    memory: String,
    reference_tokens: usize,
}

#[derive(Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    pub arm: Arm,
    pub case: usize,
}

#[derive(Serialize, Deserialize)]
pub struct Plan {
    version: String,
    source_sha256: String,
    readout_sha256: String,
    cutoff: String,
    budget: usize,
    pub actor: Value,
    pub system: String,
    pub briefs: Vec<String>,
    contexts: BTreeMap<Arm, Context>,
    pub jobs: Vec<Job>,
}

impl Plan {
    pub fn memory(&self, job: &Job) -> &str {
        &self.contexts[&job.arm].memory
    }

    pub fn context_tokens(&self, job: &Job) -> usize {
        self.contexts[&job.arm].reference_tokens
    }
}

fn settings() -> Value {
    json!({
        "model":MODEL,
        "max_completion_tokens":2600,
        "reasoning_effort":"none",
        "temperature":0,
        "response_format":{"type":"json_object"}
    })
}

pub fn prepare(corpus_path: &Path, readout_path: &Path, run: &Path, budget: usize) -> Result<()> {
    if run.exists() || !(10_000..=BUDGET).contains(&budget) {
        return Err("prepare requires a fresh run directory and a budget of 10000..100000".into());
    }
    let bpe = tiktoken_rs::cl100k_base()?;
    let corpus = Corpus::load(corpus_path)?;
    let source_sha256 = file_hash(corpus_path)?;
    let readout: Readout = read(readout_path)?;
    if readout.source_sha256 != source_sha256
        || readout.cutoff != CUTOFF
        || readout.letters != corpus.history().count()
        || readout.traces.is_empty()
        || readout
            .traces
            .iter()
            .any(|trace| trace.source.as_str() > CUTOFF)
    {
        return Err("readout does not match the ordered cutoff of the supplied letters".into());
    }
    let raw = corpus.raw();
    fixture::verify_sources(&raw)?;
    let mut contexts = BTreeMap::new();
    let mut coverage = BTreeMap::new();
    for arm in [
        Arm::SelmemCalendar,
        Arm::SelmemSourcePassages,
        Arm::Rag,
        Arm::ChronologicalExtract,
    ] {
        let docs = match arm {
            Arm::SelmemCalendar | Arm::SelmemSourcePassages => readout
                .traces
                .iter()
                .map(|trace| trace.document(arm == Arm::SelmemSourcePassages))
                .collect(),
            _ => raw.clone(),
        };
        let memory = match arm {
            Arm::ChronologicalExtract => rank::chronological_extract(&bpe, &docs, budget)?,
            _ => rank::pack_ranked(&bpe, &docs, budget, fixture::QUERIES)?,
        };
        let reference_tokens = rank::count(&bpe, &memory);
        if reference_tokens > budget || budget - reference_tokens > 32 {
            return Err(format!(
                "{} packs {reference_tokens} tokens under {budget}; difference exceeds 32",
                arm.label()
            )
            .into());
        }
        let delivered = fixture::Delivered::new(&memory);
        let facts: BTreeMap<_,_> = fixture::FACTS.iter().map(|fact| (
            fact.key, json!({
                "in_full_store":docs.iter().any(|doc| fact.recognizes(&doc.source,&doc.text)),
                "in_context":delivered.provides(fact)
            })
        )).collect();
        coverage.insert(
            arm.label(),
            json!({"reference_tokens":reference_tokens,"facts":facts}),
        );
        contexts.insert(
            arm,
            Context {
                memory,
                reference_tokens,
            },
        );
    }

    let briefs: Vec<_> = fixture::PILOT.into_iter().map(fixture::brief).collect();
    let mut jobs = Vec::new();
    let mut cases = Vec::new();
    for (i, case) in fixture::PILOT.into_iter().enumerate() {
        let (solutions, optimum, _) = fixture::oracle(case)?;
        cases.push(json!({"case":case.id,"feasible_orders":solutions,"maximum_retained":optimum}));
        for (&arm, context) in &contexts {
            let id = make_id(arm, i, &briefs[i], &context.memory);
            jobs.push(Job { id, arm, case: i });
        }
    }
    jobs.sort_by(|a, b| a.id.cmp(&b.id));
    let plan = Plan {
        version: VERSION.into(),
        source_sha256,
        readout_sha256: file_hash(readout_path)?,
        cutoff: CUTOFF.into(),
        budget,
        actor: settings(),
        system: fixture::SYSTEM.into(),
        briefs,
        contexts,
        jobs,
    };
    fs::create_dir_all(
        run.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new(".")),
    )?;
    let stage = run.with_extension("preparing");
    fs::create_dir(&stage)?;
    let path = stage.join("plan.json");
    write_new(&path, &plan)?;
    fs::write(stage.join("plan.sha256"), file_hash(&path)?)?;
    write_new(
        &stage.join("preflight.json"),
        &json!({
            "cutoff":CUTOFF,"letters":readout.letters,"events":readout.events,
            "source_tokens":readout.source_tokens,"admitted":readout.admitted,
            "nights":readout.nights,"traces":readout.traces.len(),"memory_budget":budget,
            "coverage":coverage,"cases":cases,
            "retrieval":"common BM25 and TF-IDF cosine RRF with same-letter and adjacent-entry reranking; strongest passages last"
        }),
    )?;
    fs::rename(stage, run)?;
    println!(
        "Prepared {} matched first-pass requests in {}",
        plan.jobs.len(),
        run.display()
    );
    Ok(())
}

fn make_id(arm: Arm, case: usize, brief: &str, memory: &str) -> String {
    hash(
        format!(
            "{VERSION}/{case}/{}/{}/{}",
            arm.label(),
            hash(brief.as_bytes()),
            hash(memory.as_bytes())
        )
        .as_bytes(),
    )[..20]
        .into()
}

pub fn load(run: &Path) -> Result<(Plan, String)> {
    let path = run.join("plan.json");
    let bytes = fs::read(&path)?;
    let sha = hash(&bytes);
    if fs::read_to_string(run.join("plan.sha256"))?.trim() != sha {
        return Err("frozen plan checksum mismatch".into());
    }
    let plan: Plan = serde_json::from_slice(&bytes)?;
    let expected_briefs: Vec<_> = fixture::PILOT.into_iter().map(fixture::brief).collect();
    let combinations: BTreeSet<_> = plan.jobs.iter().map(|job| (job.arm, job.case)).collect();
    if plan.version != VERSION
        || plan.cutoff != CUTOFF
        || plan.actor != settings()
        || plan.system != fixture::SYSTEM
        || plan.briefs != expected_briefs
        || plan.contexts.len() != 4
        || plan.jobs.len() != 16
        || combinations.len() != 16
        || plan.jobs.iter().any(|job| {
            job.case >= plan.briefs.len()
                || !plan.contexts.contains_key(&job.arm)
                || job.id != make_id(job.arm, job.case, &plan.briefs[job.case], plan.memory(job))
        })
    {
        return Err("incompatible frozen plan".into());
    }
    Ok((plan, sha))
}
