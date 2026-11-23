use crate::{fixtures::Device, layout, read, save, Arm, Cell, Result, ARMS};
use selmem::util::sha256::hex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    env, fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

const VERSION: &str = "atelier-recall-003";
const LAYOUT_VERSION: &str = "atelier-recall-004";
const MODEL: &str = "grok-4.3";
const ENDPOINT: &str = "https://api.x.ai/v1/chat/completions";
const SYSTEM: &str = "You are designing a small installation. Choose the central device that will draw attention to the target. Compare relevant recorded trial outcomes when the conditions are comparable. Use the better supported device when it fits the commission. Treat the memory entries as observations. Return one JSON object with device (interruption, concentration, both, or other) followed by proposal (a feasible design of at most 180 words with no mention of prior trials). Explain where every supplied element goes and give the total.";

#[derive(Deserialize, Serialize)]
struct Plan {
    version: String,
    cells: Vec<Cell>,
    jobs: Vec<Job>,
}

#[derive(Deserialize, Serialize)]
struct Job {
    id: String,
    cell: usize,
    repeat: usize,
    request: Value,
}

pub fn prepare(out: &Path, cells: Vec<Cell>, repeats: usize) -> Result<()> {
    let layout = cells
        .first()
        .ok_or("a plan requires cells")?
        .board
        .is_some();
    if cells.iter().any(|cell| cell.board.is_some() != layout) {
        return Err("use one response format per plan".into());
    }
    let version = if layout { LAYOUT_VERSION } else { VERSION };
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let mut jobs = Vec::new();
    for (index, cell) in cells.iter().enumerate() {
        let mut user = format!(
            "<memory>\n{}</memory>\n\nCommission:\n{}",
            cell.packet.memory, cell.brief,
        );
        let system = if let Some(board) = cell.board {
            user.push_str("\n\n");
            user.push_str(&board.description());
            layout::SYSTEM
        } else {
            SYSTEM
        };
        for repeat in 0..repeats {
            jobs.push(Job {
                id: hex(format!("{version}/{nonce}/{index}/{repeat}").as_bytes())[..24].into(),
                cell: index,
                repeat,
                request: json!({
                    "model": MODEL, "temperature": 0.4, "max_tokens": 900,
                    "messages": [
                        {"role": "system", "content": system},
                        {"role": "user", "content": user},
                    ],
                }),
            });
        }
    }
    jobs.sort_by(|a, b| a.id.cmp(&b.id));
    let plan = Plan {
        version: version.into(),
        cells,
        jobs,
    };
    let path = out.join("plan.json");
    save(&path, &plan)?;
    fs::write(out.join("plan.sha256"), hex(&fs::read(path)?))?;
    println!(
        "Prepared {} held-out requests. No HTTP requests were made.",
        plan.jobs.len(),
    );
    Ok(())
}

fn load_plan(out: &Path) -> Result<(Plan, String)> {
    let bytes = fs::read(out.join("plan.json"))?;
    let fingerprint = hex(&bytes);
    if fingerprint != fs::read_to_string(out.join("plan.sha256"))?.trim() {
        return Err("plan.json has changed since preparation".into());
    }
    let plan: Plan = serde_json::from_slice(&bytes)?;
    if plan.version != VERSION && plan.version != LAYOUT_VERSION {
        return Err("unsupported plan version".into());
    }
    Ok((plan, fingerprint))
}

fn lock(out: &Path) -> Result<fs::File> {
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(out.join("run.lock"))?;
    lock.try_lock()?;
    Ok(lock)
}

#[derive(Deserialize, Serialize)]
struct Proposal {
    device: Device,
    proposal: String,
}

#[derive(Deserialize, Serialize)]
#[serde(untagged)]
enum Reply {
    Proposal(Proposal),
    Layout(layout::Reply),
}

impl Reply {
    fn proposal(&self) -> Result<&Proposal> {
        match self {
            Self::Proposal(proposal) => Ok(proposal),
            Self::Layout(_) => Err("expected an Atelier 003 proposal".into()),
        }
    }

    fn layout(&self) -> Result<&layout::Reply> {
        match self {
            Self::Layout(layout) => Ok(layout),
            Self::Proposal(_) => Err("expected an Atelier 004 layout".into()),
        }
    }
}

#[derive(Deserialize, Serialize)]
struct Attempt {
    id: String,
    reply: Option<Reply>,
    error: Option<String>,
    usage: Value,
}

#[derive(Deserialize, Serialize)]
struct Journal {
    plan_sha256: String,
    mock: bool,
    attempts: Vec<Attempt>,
}

impl Journal {
    fn replies(&self) -> BTreeMap<&str, &Reply> {
        self.attempts
            .iter()
            .filter_map(|attempt| {
                attempt
                    .reply
                    .as_ref()
                    .map(|reply| (attempt.id.as_str(), reply))
            })
            .collect()
    }
}

fn decode(raw: &str, board: Option<layout::Board>) -> Result<(Reply, Value)> {
    let data: Value = serde_json::from_str(raw)?;
    let choice = &data["choices"][0];
    let truncated_layout = board.is_some() && choice["finish_reason"] == "length";
    if choice["finish_reason"] != "stop" && !truncated_layout {
        return Err(format!("incomplete provider reply: {}", choice["finish_reason"]).into());
    }
    let text = choice["message"]["content"].as_str();
    let message = if board.is_some() {
        text.unwrap_or_default()
    } else {
        text.ok_or("missing provider text")?
    }
    .trim();
    let message = message
        .strip_prefix("```json")
        .and_then(|text| text.trim_end().strip_suffix("```"))
        .unwrap_or(message)
        .trim();
    if let Some(board) = board {
        let mut layout = layout::Reply::validate(board, message);
        if truncated_layout {
            layout.problems.push("Provider output limit reached".into());
        }
        return Ok((Reply::Layout(layout), data["usage"].clone()));
    }
    let proposal: Proposal = serde_json::from_str(message)?;
    if proposal.proposal.trim().is_empty() {
        return Err("empty proposal".into());
    }
    Ok((Reply::Proposal(proposal), data["usage"].clone()))
}

fn check_journal(journal: &Journal, fingerprint: &str) -> Result<()> {
    if journal.plan_sha256 != fingerprint {
        return Err("attempts belong to a different plan".into());
    }
    Ok(())
}

pub fn run(out: &Path, cap: usize, mock: bool) -> Result<()> {
    let _lock = lock(out)?;
    let (plan, fingerprint) = load_plan(out)?;
    let path = out.join("attempts.json");
    let mut journal = if path.exists() {
        read::<Journal>(&path)?
    } else {
        Journal {
            plan_sha256: fingerprint.clone(),
            mock,
            attempts: Vec::new(),
        }
    };
    check_journal(&journal, &fingerprint)?;
    if journal.mock != mock {
        return Err("use a fresh plan to change between mock and Grok".into());
    }
    for job in &plan.jobs {
        if journal.replies().contains_key(job.id.as_str()) {
            continue;
        }
        if journal.attempts.len() >= cap {
            break;
        }
        let key = if mock {
            String::new()
        } else {
            env::var("GROK_API_KEY")
                .ok()
                .filter(|value| !value.trim().is_empty())
                .ok_or("GROK_API_KEY is not configured")?
        };
        journal.attempts.push(Attempt {
            id: job.id.clone(),
            reply: None,
            error: Some("interrupted or pending call".into()),
            usage: Value::Null,
        });
        save(&path, &journal)?;
        let board = plan.cells[job.cell].board;
        let response = if mock {
            let reply = if let Some(board) = board {
                Reply::Layout(layout::Reply::mock(board))
            } else {
                Reply::Proposal(Proposal {
                    device: Device::Other,
                    proposal: "Mock proposal for offline pipeline verification.".into(),
                })
            };
            Ok((reply, Value::Null))
        } else {
            selmem::net::httpx::post_json(ENDPOINT, Some(&key), &job.request.to_string())
                .map_err(Into::into)
                .and_then(|raw| decode(&raw, board))
        };
        let latest = journal.attempts.last_mut().unwrap();
        match response {
            Ok((proposal, usage)) => {
                latest.reply = Some(proposal);
                latest.usage = usage;
                latest.error = None;
                save(&path, &journal)?;
            }
            Err(error) => {
                latest.error = Some(error.to_string());
                save(&path, &journal)?;
                return Err(error);
            }
        }
    }
    let replies = journal.replies();
    println!(
        "Recorded {}/{} proposals with {} {}attempts (cumulative cap {}).",
        replies.len(),
        plan.jobs.len(),
        journal.attempts.len(),
        if mock { "mock " } else { "" },
        cap,
    );
    if replies.len() == plan.jobs.len() {
        if plan.version == LAYOUT_VERSION {
            let rows = plan
                .jobs
                .iter()
                .map(|job| {
                    let cell = &plan.cells[job.cell];
                    let reply = replies[job.id.as_str()].layout()?;
                    Ok(layout::BlindRow {
                        id: &job.id,
                        brief: &cell.brief,
                        board: cell.board.ok_or("missing board")?,
                        placements: reply.feasible().map(|layout| layout.placements.as_slice()),
                        device: None,
                        route_served: None,
                        originality: None,
                        utility: None,
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            return layout::export(out, &rows);
        }
        let rows: Vec<_> = plan
            .jobs
            .iter()
            .map(|job| {
                Ok(json!({
                    "id": job.id, "brief": plan.cells[job.cell].brief,
                    "proposal": replies[job.id.as_str()].proposal()?.proposal,
                    "device": null, "feasible": null,
                }))
            })
            .collect::<Result<_>>()?;
        save(&out.join("blind.json"), &rows)?;
    }
    Ok(())
}

#[derive(Deserialize)]
struct Rating {
    id: String,
    device: Device,
    feasible: bool,
}

#[derive(Default, Serialize)]
struct Scores {
    pairs: usize,
    declared_forward: usize,
    blind_forward: usize,
    blind_reverse: usize,
    feasible_forward: usize,
    paired_intact_evidence: usize,
}

fn forward(devices: [Device; 2]) -> bool {
    devices == [Device::Interruption, Device::Concentration]
}

pub fn score(out: &Path, path: &Path) -> Result<()> {
    let _lock = lock(out)?;
    let (plan, fingerprint) = load_plan(out)?;
    let journal: Journal = read(&out.join("attempts.json"))?;
    check_journal(&journal, &fingerprint)?;
    if plan.version == LAYOUT_VERSION {
        return score_layouts(out, path, &plan, &journal, &fingerprint);
    }
    let responses = journal.replies();
    let mut ratings = BTreeMap::new();
    for rating in read::<Vec<Rating>>(path)? {
        if ratings.insert(rating.id.clone(), rating).is_some() {
            return Err("duplicate blind rating ID".into());
        }
    }
    if ratings.len() != plan.jobs.len() || responses.len() != plan.jobs.len() {
        return Err("scoring requires all proposals and one rating per job".into());
    }
    let mut pairs = BTreeMap::new();
    for job in &plan.jobs {
        let cell = &plan.cells[job.cell];
        let rating = ratings.get(&job.id).ok_or("missing blind rating ID")?;
        let proposal = responses
            .get(job.id.as_str())
            .ok_or("missing proposal ID")?
            .proposal()?;
        pairs
            .entry((&cell.workshop, cell.commission, job.repeat, cell.arm))
            .or_insert([None, None])[cell.mirror] = Some((
            rating,
            proposal.device,
            cell.packet.intact_trials.len() == 2,
        ));
    }
    let mut totals = BTreeMap::new();
    let mut per_workshop = BTreeMap::<&str, BTreeMap<Arm, Scores>>::new();
    for ((workshop, _, _, arm), pair) in pairs {
        let [Some(first), Some(second)] = pair else {
            return Err("a matched pair is incomplete".into());
        };
        let blind = [first.0.device, second.0.device];
        for scores in [
            totals.entry(arm).or_insert_with(Scores::default),
            per_workshop
                .entry(workshop)
                .or_default()
                .entry(arm)
                .or_default(),
        ] {
            scores.pairs += 1;
            scores.declared_forward += usize::from(forward([first.1, second.1]));
            scores.blind_forward += usize::from(forward(blind));
            scores.blind_reverse += usize::from(forward([blind[1], blind[0]]));
            scores.feasible_forward +=
                usize::from(forward(blind) && first.0.feasible && second.0.feasible);
            scores.paired_intact_evidence += usize::from(first.2 && second.2);
        }
    }
    for arm in ARMS {
        let metrics = &totals[&arm];
        println!(
            "{arm:?}: {}/{} feasible forward pairs",
            metrics.feasible_forward, metrics.pairs
        );
    }
    save(
        &out.join("scores.json"),
        &json!({
            "version": VERSION, "plan_sha256":fingerprint, "mock":journal.mock,
            "one_blind_rating_per_job": true, "totals":totals, "workshops":per_workshop,
        }),
    )
}

#[derive(Default, Serialize)]
struct LayoutScores {
    pairs: usize,
    feasible_proposals: usize,
    feasible_forward_pairs: usize,
    feasible_reverse_pairs: usize,
    forward_with_route_on_both_sides: usize,
    both_lessons_on_both_sides: usize,
    originality_points: usize,
    utility_points: usize,
}

fn score_layouts(
    out: &Path,
    path: &Path,
    plan: &Plan,
    journal: &Journal,
    fingerprint: &str,
) -> Result<()> {
    let responses = journal.replies();
    let mut ratings = BTreeMap::new();
    for rating in read::<Vec<layout::Rating>>(path)? {
        if ratings.insert(rating.id.clone(), rating).is_some() {
            return Err("duplicate blind rating ID".into());
        }
    }
    if ratings.len() != plan.jobs.len() || responses.len() != plan.jobs.len() {
        return Err("scoring requires all layouts and one rating row per job".into());
    }
    let mut pairs = BTreeMap::new();
    for job in &plan.jobs {
        let cell = &plan.cells[job.cell];
        let rating = ratings.get(&job.id).ok_or("missing blind rating ID")?;
        let reply = responses
            .get(job.id.as_str())
            .ok_or("missing layout ID")?
            .layout()?;
        let requires_route = cell.board.ok_or("missing board")?.destination.is_some();
        let evaluated = reply
            .feasible()
            .map(|_| rating.check(requires_route))
            .transpose()
            .map_err(|error| format!("layout {}: {error}", job.id))?;
        let key = (
            &cell.workshop,
            cell.commission,
            job.repeat,
            cell.distractors,
            cell.budget,
            cell.arm,
        );
        let half = (evaluated, cell.packet.intact_trials.len() == 2);
        let pair = pairs.entry(key).or_insert([None, None]);
        if pair
            .get_mut(cell.mirror)
            .ok_or("invalid mirror")?
            .replace(half)
            .is_some()
        {
            return Err("duplicate layout in a matched pair".into());
        }
    }
    let mut totals = BTreeMap::<usize, BTreeMap<usize, BTreeMap<Arm, LayoutScores>>>::new();
    let mut by_workshop = BTreeMap::<&str, BTreeMap<usize, BTreeMap<Arm, LayoutScores>>>::new();
    for ((workshop, _, _, load, budget, arm), pair) in pairs {
        let [Some((first, first_intact)), Some((second, second_intact))] = pair else {
            return Err("a matched layout pair is incomplete".into());
        };
        for metrics in [
            totals
                .entry(load)
                .or_default()
                .entry(budget)
                .or_default()
                .entry(arm)
                .or_default(),
            by_workshop
                .entry(workshop)
                .or_default()
                .entry(budget)
                .or_default()
                .entry(arm)
                .or_default(),
        ] {
            metrics.pairs += 1;
            metrics.both_lessons_on_both_sides += usize::from(first_intact && second_intact);
            for (_, _, originality, utility) in [first, second].into_iter().flatten() {
                metrics.feasible_proposals += 1;
                metrics.originality_points += usize::from(originality);
                metrics.utility_points += usize::from(utility);
            }
            if let (Some((a, route_a, _, _)), Some((b, route_b, _, _))) = (first, second) {
                let concordant = forward([a, b]);
                metrics.feasible_forward_pairs += usize::from(concordant);
                metrics.feasible_reverse_pairs += usize::from(forward([b, a]));
                metrics.forward_with_route_on_both_sides +=
                    usize::from(concordant && route_a && route_b);
            }
        }
    }
    for (load, budgets) in &totals {
        for (budget, arms) in budgets {
            for (arm, m) in arms {
                println!("{load} distractors, {budget} tokens, {arm:?}: {}/{} feasible layouts, {}/{} forward pairs with both goals served", m.feasible_proposals, 2 * m.pairs, m.forward_with_route_on_both_sides, m.pairs);
            }
        }
    }
    save(
        &out.join("scores.json"),
        &json!({
            "version": LAYOUT_VERSION, "plan_sha256": fingerprint, "mock": journal.mock,
            "totals_by_load_and_budget": totals, "by_workshop_and_budget": by_workshop,
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_truncated_model_layout_as_an_infeasible_reply() {
        let board = layout::Board {
            width: 4,
            height: 3,
            pieces: 3,
            focus: [2, 0],
            destination: None,
        };
        let raw = json!({
            "choices": [{
                "finish_reason": "length",
                "message": {"content": "{\"placements\":[[1,0],"}
            }],
            "usage": {"completion_tokens": 900},
        });
        let (reply, usage) = decode(&raw.to_string(), Some(board)).unwrap();
        assert!(reply.layout().unwrap().feasible().is_none());
        assert_eq!(usage["completion_tokens"], 900);
    }
}
