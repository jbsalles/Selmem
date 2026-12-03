pub mod renderer_trial;
pub mod revision;

use crate::{hash, lock, memory, poster, read, save, Result};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use tiktoken_rs::cl100k_base;

const VERSION: &str = "vangogh-two-distances-001";
const MODEL: &str = "grok-4.3";
const BRIEFS: [[&str; 4]; 6] = [
    ["a lighthouse", "hands sewing a sail", "a buoy", "a lantern"],
    [
        "an open umbrella",
        "a fish caught in a net",
        "a comb",
        "a butterfly",
    ],
    [
        "a locomotive",
        "hands tying a shoelace",
        "a bridge",
        "a paintbrush",
    ],
    [
        "a windmill",
        "scissors cutting paper",
        "a sailboat",
        "a bicycle",
    ],
    ["a padlock", "an owl on a branch", "a bell", "a candle"],
    [
        "an open door",
        "a teapot filling a cup",
        "a window",
        "a boot",
    ],
];

pub fn queries() -> impl Iterator<Item = String> {
    BRIEFS.iter().map(|[far, near, _, _]| {
        format!("Create a single three-ink poster. At 32 pixels the dominant subject should be {far}. At 768 pixels the dominant subject should be {near}.")
    })
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Arm {
    Grok,
    Rag,
    SelMem,
    SelMemAblated,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Renderer {
    #[default]
    Classic,
    BalancedTexture,
}

impl Renderer {
    fn is_classic(&self) -> bool {
        *self == Self::Classic
    }
}

#[derive(Clone, Deserialize, Serialize)]
struct Job {
    id: String,
    brief: usize,
    arm: Arm,
    draw: usize,
    memory_tokens: usize,
    request: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    draft_id: Option<String>,
    #[serde(default, skip_serializing_if = "Renderer::is_classic")]
    renderer: Renderer,
}

impl Job {
    fn render(&self, raw: &str) -> Result<[tiny_skia::Pixmap; 2]> {
        match self.renderer {
            Renderer::Classic => draw(raw),
            Renderer::BalancedTexture => texture_canvas(raw)?.render(),
        }
    }
}

#[derive(Deserialize, Serialize)]
struct Plan {
    version: String,
    history_sha256: String,
    ceiling: usize,
    rag_ranker: String,
    jobs: Vec<Job>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    revision: Option<revision::Source>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    renderer_source_sha256: Option<String>,
}

impl Plan {
    fn drawings<'a>(&'a self, journal: &'a Journal) -> impl Iterator<Item = (&'a Job, &'a Reply)> {
        self.jobs.iter().map(|job| (job, &journal.replies[&job.id]))
    }

    fn ties(&self) -> bool {
        self.version != VERSION
    }
}

pub fn plan(run: &Path, budget: usize, cache: Option<&Path>) -> Result<()> {
    if !(512..=8_000).contains(&budget) {
        return Err("memory budget must be 512..=8000 reference tokens".into());
    }
    let _lock = lock(&run.join("run.lock"))?;
    let path = run.join("plan.json");
    if path.exists() {
        return Err("plan is already frozen".into());
    }
    let history_raw = fs::read(run.join("history.json"))?;
    let history: memory::History = serde_json::from_slice(&history_raw)?;
    let bpe = cl100k_base()?;
    let embeddings = cache.map(read::<memory::Embeddings>).transpose()?;
    let rag_ranker = embeddings
        .as_ref()
        .map(|e| format!("BM25 + cosine RRF ({})", e.model))
        .unwrap_or_else(|| "BM25 + lexical hash cosine RRF".into());
    let core = memory::packet(
        &bpe,
        &history.reserved,
        memory::across_history(&history.retained),
        budget,
    );
    let [intact, ablated] = memory::intact_and_ablated(&bpe, &core)?;
    let core_length = memory::tokens(&bpe, &intact);
    if core_length < budget * 99 / 100 {
        return Err(format!("retained readout has {core_length} tokens under a cap of {budget}; select a reachable cap explicitly").into());
    }
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let mut jobs = Vec::new();
    for (brief, task) in queries().enumerate() {
        let ranked = memory::rag(&history.passages, &task, embeddings.as_ref())?;
        let rag = memory::packet(&bpe, &history.reserved, ranked, core_length).join("\n\n");
        let rag_length = memory::tokens(&bpe, &rag);
        if core_length - rag_length > core_length / 100 {
            return Err(format!("brief {brief}: memory lengths differ by more than 1%").into());
        }
        for (arm, packet) in [
            (Arm::Grok, ""),
            (Arm::Rag, &rag),
            (Arm::SelMem, &intact),
            (Arm::SelMemAblated, &ablated),
        ] {
            let prompt = format!("<memory>\n{packet}\n</memory>\n\n{task}");
            let length = memory::tokens(&bpe, packet);
            for draw in 0..2 {
                let id =
                    hash(format!("{nonce}/{brief}/{arm:?}/{draw}").as_bytes())[..20].to_owned();
                jobs.push(Job {
                    id,
                    brief,
                    arm,
                    draw,
                    memory_tokens: length,
                    draft_id: None,
                    renderer: Renderer::Classic,
                    request: json!({
                        "model": MODEL, "temperature": 0.4, "max_tokens": 7000,
                        "messages": [
                            {"role":"system", "content":poster::INSTRUCTIONS},
                            {"role":"user", "content": prompt}
                        ]
                    }),
                });
            }
        }
    }
    jobs.sort_by(|a, b| a.id.cmp(&b.id));
    freeze(
        run,
        &Plan {
            version: VERSION.into(),
            history_sha256: hash(&history_raw),
            ceiling: budget,
            rag_ranker,
            jobs,
            revision: None,
            renderer_source_sha256: None,
        },
    )?;
    println!("Froze 48 Grok requests; SelMem memories match at {core_length} reference tokens");
    Ok(())
}

fn freeze(run: &Path, plan: &Plan) -> Result<()> {
    let path = run.join("plan.json");
    save(&path, plan)?;
    fs::write(run.join("plan.sha256"), hash(&fs::read(path)?))?;
    Ok(())
}

fn frozen(run: &Path) -> Result<(Plan, String)> {
    let raw = fs::read(run.join("plan.json"))?;
    let sha = hash(&raw);
    if fs::read_to_string(run.join("plan.sha256"))?.trim() != sha {
        return Err("frozen plan checksum mismatch".into());
    }
    let plan: Plan = serde_json::from_slice(&raw)?;
    match (
        plan.version.as_str(),
        &plan.revision,
        &plan.renderer_source_sha256,
    ) {
        (VERSION, None, None) | (revision::VERSION, Some(_), None)
            if plan.jobs.iter().all(|job| job.renderer.is_classic()) => {}
        (renderer_trial::VERSION, None, Some(_)) => renderer_trial::validate(&plan)?,
        _ => return Err("unsupported plan version or renderer".into()),
    }
    Ok((plan, sha))
}

#[derive(Deserialize, Serialize)]
struct Reply {
    raw_drawing: String,
    problem: Option<String>,
    usage: Value,
}

#[derive(Deserialize, Serialize)]
struct Journal {
    plan_sha256: String,
    mock: bool,
    attempts: usize,
    replies: BTreeMap<String, Reply>,
}

fn complete_journal(run: &Path, plan: &Plan, sha: &str) -> Result<(Journal, String)> {
    let raw = fs::read(run.join("attempts.json"))?;
    let journal: Journal = serde_json::from_slice(&raw)?;
    if journal.plan_sha256 != sha
        || journal.replies.len() != plan.jobs.len()
        || !plan
            .jobs
            .iter()
            .all(|j| journal.replies.contains_key(&j.id))
    {
        return Err("a complete journal matching the frozen plan is required".into());
    }
    Ok((journal, hash(&raw)))
}

fn fetch(job: &Job, key: &str) -> Result<Reply> {
    let result = selmem::net::httpx::post_json(
        "https://api.x.ai/v1/chat/completions",
        Some(key),
        &job.request.to_string(),
    )?;
    let answer: Value = serde_json::from_str(&result)?;
    let choice = answer["choices"].get(0).ok_or("missing provider choice")?;
    Ok(Reply {
        raw_drawing: choice["message"]["content"].as_str().unwrap_or("").into(),
        problem: (choice["finish_reason"] != "stop")
            .then(|| format!("provider finish reason {}", choice["finish_reason"])),
        usage: answer["usage"].clone(),
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Scale {
    Near,
    Far,
}

impl Scale {
    fn key(self) -> &'static str {
        match self {
            Self::Near => "near",
            Self::Far => "far",
        }
    }

    fn width(self) -> u32 {
        match self {
            Self::Near => poster::NEAR,
            Self::Far => poster::FAR,
        }
    }
}

#[derive(Serialize)]
struct View {
    id: String,
    job: String,
    choices: Vec<&'static str>,
    expected: &'static str,
    other_subject: &'static str,
}

const NO_DOMINANT_SUBJECT: &str = "two subjects are equally prominent";

fn view(job: &Job, scale: Scale, ties: bool) -> View {
    let id = hash(format!("{}/{}", job.id, scale.key()).as_bytes())[..16].to_owned();
    let [far, near, _, _] = BRIEFS[job.brief];
    let mut choices = BRIEFS[job.brief].to_vec();
    choices.sort_by_cached_key(|choice| hash(format!("{id}/{choice}").as_bytes()));
    if ties {
        choices.push(NO_DOMINANT_SUBJECT);
    }
    choices.push("unclear or another subject");
    let (expected, other_subject) = match scale {
        Scale::Near => (near, far),
        Scale::Far => (far, near),
    };
    View {
        id,
        job: job.id.clone(),
        choices,
        expected,
        other_subject,
    }
}

fn decode_drawing<T: DeserializeOwned>(raw: &str) -> Result<T> {
    let mut text = raw.trim();
    if let Some(inner) = text
        .strip_prefix("```json")
        .and_then(|s| s.trim_end().strip_suffix("```"))
    {
        text = inner.trim();
    }
    Ok(serde_json::from_str(text)?)
}

fn draw(raw: &str) -> Result<[tiny_skia::Pixmap; 2]> {
    poster::render(&decode_drawing(raw)?)
}

fn texture_canvas(raw: &str) -> Result<poster::texture::Canvas> {
    poster::texture::Canvas::from_drawing(&decode_drawing(raw)?)
}

fn blind<'a>(
    out: &Path,
    drawings: impl IntoIterator<Item = (&'a Job, &'a Reply)>,
    ties: bool,
) -> Result<()> {
    let mut panels = [(Scale::Near, Vec::new()), (Scale::Far, Vec::new())];
    for (scale, _) in &panels {
        fs::create_dir_all(out.join(scale.key()))?;
    }
    for (job, reply) in drawings {
        if reply.problem.is_some() {
            continue;
        }
        for ((scale, views), pixmap) in panels.iter_mut().zip(job.render(&reply.raw_drawing)?) {
            let v = view(job, *scale, ties);
            pixmap.save_png(out.join(scale.key()).join(format!("{}.png", v.id)))?;
            views.push(v);
        }
    }
    for (scale, mut views) in panels {
        views.sort_by(|a, b| a.id.cmp(&b.id));
        let mut page = String::from(
            "<!doctype html><meta charset=\"utf-8\"><title>Poster recognition</title>\n<h1>Poster recognition</h1><p>Keep the page at 100% zoom. Record the ID and the dominant subject for each image. Pick one option per image and view a single panel.</p>\n",
        );
        for v in views {
            page.push_str(&format!(
                "<article><h2>{}</h2><img src=\"{}.png\" width=\"{}\" height=\"{}\" alt=\"Poster\"><p>{}</p></article>\n",
                v.id, v.id, scale.width(), scale.width(), v.choices.join(" · ")
            ));
        }
        fs::write(out.join(scale.key()).join("index.html"), page)?;
    }
    Ok(())
}

pub fn actor(run: &Path, cap: usize, mock: bool) -> Result<()> {
    let _lock = lock(&run.join("run.lock"))?;
    let (plan, sha) = frozen(run)?;
    if !mock && plan.revision.as_ref().is_some_and(|source| source.mock) {
        return Err("a revision of mock drafts requires --mock".into());
    }
    let path = run.join("attempts.json");
    let mut journal: Journal = if path.exists() {
        read(&path)?
    } else {
        Journal {
            plan_sha256: sha.clone(),
            mock,
            attempts: 0,
            replies: BTreeMap::new(),
        }
    };
    if journal.plan_sha256 != sha || journal.mock != mock {
        return Err("journal does not match the plan or execution mode".into());
    }
    let key = if !mock && journal.replies.len() < plan.jobs.len() && journal.attempts < cap {
        let key = env::var("GROK_API_KEY").map_err(|_| "set GROK_API_KEY before calling Grok")?;
        if key.trim().is_empty() {
            return Err("set GROK_API_KEY before calling Grok".into());
        }
        key
    } else {
        String::new()
    };
    for job in &plan.jobs {
        if journal.replies.contains_key(&job.id) {
            continue;
        }
        if journal.attempts >= cap {
            return Err(format!(
                "cumulative attempt cap {cap} reached with {} of {} replies",
                journal.replies.len(),
                plan.jobs.len()
            )
            .into());
        }
        journal.attempts += 1;
        save(&path, &journal)?;
        let mut reply = if mock {
            let sample = match job.renderer {
                Renderer::Classic => serde_json::to_string(&poster::calibration())?,
                Renderer::BalancedTexture => {
                    serde_json::to_string(&poster::texture::calibration())?
                }
            };
            Reply {
                raw_drawing: sample,
                problem: None,
                usage: Value::Null,
            }
        } else {
            fetch(job, &key)?
        };
        if reply.problem.is_none() {
            reply.problem = job.render(&reply.raw_drawing).err().map(|e| e.to_string());
        }
        journal.replies.insert(job.id.clone(), reply);
        save(&path, &journal)?;
        println!(
            "Recorded {}/{} drawings in {} attempts",
            journal.replies.len(),
            plan.jobs.len(),
            journal.attempts
        );
    }
    if plan.version == renderer_trial::VERSION {
        renderer_trial::export(run, &plan, &journal)
    } else {
        blind(&run.join("blind"), plan.drawings(&journal), plan.ties())
    }
}

#[derive(Deserialize)]
struct Ballot {
    id: String,
    reader: String,
    choice: String,
}

#[derive(Default, Serialize)]
struct Totals {
    drawings: usize,
    invalid: usize,
    near: usize,
    far: usize,
    both: usize,
}

#[derive(Clone, Copy, Default)]
struct VoteCount {
    total: usize,
    correct: usize,
    other_subject: usize,
}

impl VoteCount {
    fn reached_threshold(self, count: usize) -> bool {
        self.total >= 5 && count * 5 >= self.total * 4
    }
}

type Votes = BTreeMap<String, VoteCount>;
type Panel = Option<(usize, Scale)>;

fn tally(views: impl IntoIterator<Item = (View, Panel)>, ratings: &Path) -> Result<Votes> {
    let views: BTreeMap<_, _> = views
        .into_iter()
        .map(|(v, panel)| (v.id.clone(), (v, panel)))
        .collect();
    let mut seen = BTreeSet::new();
    let mut panels = BTreeMap::new();
    let mut votes = Votes::new();
    let ballots: Vec<Ballot> = read(ratings)?;
    for b in ballots {
        let (v, panel) = views
            .get(&b.id)
            .ok_or("ballot references an unknown view")?;
        if b.reader.trim().is_empty()
            || !v.choices.contains(&b.choice.as_str())
            || !seen.insert((b.reader.trim().to_owned(), v.job.clone()))
        {
            return Err("invalid ballot or reader rated a drawing more than once".into());
        }
        if panels.entry(b.reader.trim().to_owned()).or_insert(*panel) != panel {
            return Err("each reader must rate a single comparison panel".into());
        }
        let count = votes.entry(v.id.clone()).or_default();
        count.total += 1;
        count.correct += usize::from(b.choice == v.expected);
        count.other_subject += usize::from(b.choice == v.other_subject);
    }
    Ok(votes)
}

#[derive(Default)]
struct Evaluation {
    totals: BTreeMap<Arm, Totals>,
    outcomes: BTreeMap<(usize, usize, Arm), (bool, bool)>,
    far_subject_at_both_sizes: BTreeMap<Arm, usize>,
}

fn evaluate<'a>(
    drawings: impl IntoIterator<Item = (&'a Job, &'a Reply)>,
    votes: &Votes,
    ties: bool,
) -> Result<Evaluation> {
    let mut result = Evaluation::default();
    for (j, reply) in drawings {
        let t = result.totals.entry(j.arm).or_default();
        let invalid = reply.problem.is_some();
        t.drawings += 1;
        t.invalid += usize::from(invalid);
        let [mut near, mut far] = [false, false];
        let mut far_subject_in_near_view = false;
        if !invalid {
            for (scale, success) in [(Scale::Near, &mut near), (Scale::Far, &mut far)] {
                let v = view(j, scale, ties);
                let count = votes.get(&v.id).copied().unwrap_or_default();
                if count.total < 5 {
                    return Err(
                        format!("view {} needs at least five independent votes", v.id).into(),
                    );
                }
                *success = count.reached_threshold(count.correct);
                if scale == Scale::Near {
                    far_subject_in_near_view = count.reached_threshold(count.other_subject);
                }
            }
        }
        t.near += usize::from(near);
        t.far += usize::from(far);
        t.both += usize::from(near && far);
        *result.far_subject_at_both_sizes.entry(j.arm).or_default() +=
            usize::from(far && far_subject_in_near_view);
        result
            .outcomes
            .insert((j.brief, j.draw, j.arm), (near, far));
    }
    Ok(result)
}

pub fn score(run: &Path, ratings: &Path) -> Result<()> {
    let _lock = lock(&run.join("run.lock"))?;
    let (plan, sha) = frozen(run)?;
    let (journal, _) = complete_journal(run, &plan, &sha)?;
    if plan.version == renderer_trial::VERSION {
        return renderer_trial::score(run, &plan, &journal, &sha, ratings);
    }
    let ties = plan.ties();
    let views = plan
        .jobs
        .iter()
        .filter(|job| journal.replies[&job.id].problem.is_none())
        .flat_map(|job| [Scale::Near, Scale::Far].map(|scale| (view(job, scale, ties), None)));
    let votes = tally(views, ratings)?;
    let Evaluation {
        totals, outcomes, ..
    } = evaluate(plan.drawings(&journal), &votes, ties)?;
    let mut far_lost_near_preserved = 0;
    let mut pairs = Vec::new();
    for brief in 0..BRIEFS.len() {
        for draw in 0..2 {
            let intact = outcomes[&(brief, draw, Arm::SelMem)];
            let ablated = outcomes[&(brief, draw, Arm::SelMemAblated)];
            far_lost_near_preserved +=
                usize::from(intact == (true, true) && ablated == (true, false));
            pairs.push(json!({
                "brief": brief, "draw": draw,
                "grok": outcomes[&(brief, draw, Arm::Grok)],
                "rag": outcomes[&(brief, draw, Arm::Rag)],
                "sel_mem": intact, "sel_mem_ablated": ablated
            }));
        }
    }
    let report = json!({
        "version": plan.version, "plan_sha256": sha, "mock": journal.mock, "totals": totals,
        "far_lost_near_preserved": far_lost_near_preserved, "pairs_near_far": pairs
    });
    save(&run.join("scores.json"), &report)?;
    if journal.mock {
        println!("Mock drawings");
    }
    println!("{}", serde_json::to_string_pretty(&report["totals"])?);
    Ok(())
}

#[derive(Default, Serialize)]
struct Transition {
    gained: usize,
    lost: usize,
}

impl Transition {
    fn record(&mut self, before: bool, after: bool) {
        self.gained += usize::from(!before && after);
        self.lost += usize::from(before && !after);
    }
}

#[derive(Default, Serialize)]
struct Changes {
    near: Transition,
    far: Transition,
    both: Transition,
}

impl Changes {
    fn record(&mut self, before: (bool, bool), after: (bool, bool)) {
        self.near.record(before.0, after.0);
        self.far.record(before.1, after.1);
        self.both.record(before.0 && before.1, after.0 && after.1);
    }
}
