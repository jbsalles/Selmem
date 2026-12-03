use crate::{
    clean,
    design::{self, Arm, Job},
    read, run, save, Result,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
struct BlindItem {
    id: String,
    brief: String,
    proposal: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Quality {
    #[serde(flatten)]
    item: BlindItem,
    feasible: Option<bool>,
    utility: Option<u8>,
    originality: Option<u8>,
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Signature {
    X,
    Y,
    Unclear,
}

impl Signature {
    fn from_life(i: usize) -> Self {
        if i == 0 {
            Self::X
        } else {
            Self::Y
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Attribution {
    #[serde(flatten)]
    item: BlindItem,
    signature: Option<Signature>,
}

#[derive(Serialize, Deserialize)]
struct SignatureSheet {
    references: BTreeMap<String, Vec<BlindItem>>,
    items: Vec<Attribution>,
}

fn observations(dir: &Path) -> Result<(design::Plan, BTreeMap<String, BlindItem>)> {
    let plan = run::actor_plan(dir)?;
    let ledger = run::journal(dir, &plan.acquisition_sha256)?;
    let replies = ledger.replies();
    let mut items = BTreeMap::new();
    for job in &plan.jobs {
        let reply = replies
            .get(job.id.as_str())
            .ok_or("creative collection is incomplete")?;
        let proposal = if reply["choices"][0]["finish_reason"] == "stop" {
            reply["choices"][0]["message"]["content"]
                .as_str()
                .and_then(|s| serde_json::from_str::<Value>(s).ok())
                .and_then(|s| s["proposal"].as_str().map(clean))
                .filter(|s| (100..=180).contains(&s.split_whitespace().count()))
        } else {
            None
        };
        items.insert(
            job.id.clone(),
            BlindItem {
                id: job.id.clone(),
                brief: design::BRIEFS[job.brief].into(),
                proposal,
            },
        );
    }
    Ok((plan, items))
}

fn references(
    plan: &design::Plan,
    items: &BTreeMap<String, BlindItem>,
) -> Result<BTreeMap<String, Vec<BlindItem>>> {
    let mut refs = BTreeMap::new();
    for (host, label) in ["x", "y"].into_iter().enumerate() {
        let examples: Vec<_> = plan
            .jobs
            .iter()
            .filter(|j| j.host == host && j.arm == Arm::Own && j.brief < design::CALIBRATION)
            .map(|j| items[&j.id].clone())
            .collect();
        if examples.len() != design::CALIBRATION * design::REPEATS
            || examples.iter().any(|item| item.proposal.is_none())
        {
            return Err("signature analysis requires all eight valid calibration proposals".into());
        }
        refs.insert(label.into(), examples);
    }
    Ok(refs)
}

pub fn export(dir: &Path) -> Result<()> {
    let _lock = run::lock(dir)?;
    let (plan, items) = observations(dir)?;
    let quality: Vec<_> = items
        .values()
        .map(|item| Quality {
            item: item.clone(),
            feasible: None,
            utility: None,
            originality: None,
        })
        .collect();
    save(&dir.join("blind-quality.json"), &quality)?;
    let sheet = SignatureSheet {
        references: references(&plan, &items)?,
        items: plan
            .jobs
            .iter()
            .filter(|j| j.brief >= design::CALIBRATION)
            .map(|j| Attribution {
                item: items[&j.id].clone(),
                signature: None,
            })
            .collect(),
    };
    save(&dir.join("blind-signature.json"), &sheet)?;
    println!(
        "Exported {} blind quality rows and {} held-out attribution rows",
        quality.len(),
        sheet.items.len()
    );
    Ok(())
}

#[derive(Clone, Copy)]
struct Rated {
    feasible: bool,
    utility: u8,
    originality: u8,
}

fn load_quality(
    path: &Path,
    items: &BTreeMap<String, BlindItem>,
) -> Result<BTreeMap<String, Rated>> {
    let rows: Vec<Quality> = read(path)?;
    let mut ratings = BTreeMap::new();
    for row in rows {
        if items.get(&row.item.id) != Some(&row.item) {
            return Err(format!(
                "quality sheet item {} does not match the collected proposal",
                row.item.id
            )
            .into());
        }
        let rated = if row.item.proposal.is_none() {
            Rated {
                feasible: false,
                utility: 0,
                originality: 0,
            }
        } else {
            let feasible = row
                .feasible
                .ok_or("quality sheet needs feasibility ratings")?;
            let utility = row
                .utility
                .filter(|n| (1..=5).contains(n))
                .ok_or("utility must be 1..=5")?;
            let originality = row
                .originality
                .filter(|n| (1..=5).contains(n))
                .ok_or("originality must be 1..=5")?;
            Rated {
                feasible,
                utility,
                originality,
            }
        };
        if ratings.insert(row.item.id, rated).is_some() {
            return Err("duplicate quality id".into());
        }
    }
    if ratings.len() != items.len() {
        return Err("quality sheet is incomplete".into());
    }
    Ok(ratings)
}

fn load_signatures(
    path: &Path,
    plan: &design::Plan,
    items: &BTreeMap<String, BlindItem>,
) -> Result<BTreeMap<String, Signature>> {
    let sheet: SignatureSheet = read(path)?;
    if sheet.references != references(plan, items)? {
        return Err("reference proposals do not match this run".into());
    }
    let valid: BTreeMap<_, _> = plan
        .jobs
        .iter()
        .filter(|j| j.brief >= design::CALIBRATION)
        .map(|j| (j.id.as_str(), &items[&j.id]))
        .collect();
    let mut out = BTreeMap::new();
    for row in sheet.items {
        if valid.get(row.item.id.as_str()).copied() != Some(&row.item) {
            return Err(format!("invalid attribution row {}", row.item.id).into());
        }
        let signature = if row.item.proposal.is_none() {
            Signature::Unclear
        } else {
            row.signature
                .ok_or("attribution requires x, y or unclear for every valid proposal")?
        };
        if out.insert(row.item.id, signature).is_some() {
            return Err("duplicate attribution id".into());
        }
    }
    if out.len() != valid.len() {
        return Err("attribution sheet is incomplete".into());
    }
    Ok(out)
}

fn matches(job: &Job, labels: &BTreeMap<String, Signature>) -> bool {
    labels[&job.id] == Signature::from_life(job.arm.donor(job.host))
}

pub fn score(dir: &Path, qa: &Path, sa: &Path, qb: &Path, sb: &Path) -> Result<()> {
    let _lock = run::lock(dir)?;
    let (plan, items) = observations(dir)?;
    let quality = [load_quality(qa, &items)?, load_quality(qb, &items)?];
    let signatures = [
        load_signatures(sa, &plan, &items)?,
        load_signatures(sb, &plan, &items)?,
    ];
    let held_out: Vec<_> = plan
        .jobs
        .iter()
        .filter(|j| j.brief >= design::CALIBRATION)
        .collect();
    let mut arms = Vec::new();
    for arm in design::ARMS {
        let jobs: Vec<_> = held_out.iter().copied().filter(|j| j.arm == arm).collect();
        let denominator = (jobs.len() * 2) as f64;
        let mut feasible = 0;
        let mut utility = 0;
        let mut originality = 0;
        let mut usable_utility = 0;
        let mut usable_originality = 0;
        let mut match_donor = 0;
        let mut match_host = 0;
        let mut unclear = 0;
        for (q, s) in quality.iter().zip(&signatures) {
            for j in &jobs {
                let r = q[&j.id];
                feasible += usize::from(r.feasible);
                utility += usize::from(r.utility);
                originality += usize::from(r.originality);
                if r.feasible {
                    usable_utility += usize::from(r.utility);
                    usable_originality += usize::from(r.originality);
                }
                match_donor += usize::from(matches(j, s));
                match_host += usize::from(s[&j.id] == Signature::from_life(j.host));
                unclear += usize::from(s[&j.id] == Signature::Unclear);
            }
        }
        arms.push(
            json!({"arm":arm,"proposals":jobs.len(),"ratings":denominator,
            "feasible":feasible,"mean_utility":utility as f64/denominator,
            "mean_originality":originality as f64/denominator,
            "feasibility_adjusted_utility":usable_utility as f64/denominator,
            "feasibility_adjusted_originality":usable_originality as f64/denominator,
            "matches_donor":match_donor,"matches_host":match_host,"unclear":unclear}),
        );
    }
    let brief_agreement: Vec<_> = (design::CALIBRATION..design::BRIEFS.len())
        .map(|brief| {
            let mut cells = Vec::new();
            for host in 0..2 {
                for arm in design::ARMS {
                    let votes = held_out
                        .iter()
                        .copied()
                        .filter(|j| j.brief == brief && j.host == host && j.arm == arm)
                        .map(|j| {
                            signatures
                                .iter()
                                .filter(|labels| matches(j, labels))
                                .count()
                        })
                        .sum::<usize>();
                    cells.push(
                        json!({"host":host,"arm":arm,"votes":votes,"matches_expected":votes>=3}),
                    );
                }
            }
            let follows = cells
                .iter()
                .filter(|c| c["arm"] != "stored_before")
                .all(|c| c["matches_expected"] == true);
            json!({"brief":brief,"cells":cells,"own_and_transposed_follow_donor":follows})
        })
        .collect();
    let changed = brief_agreement
        .iter()
        .filter(|b| b["own_and_transposed_follow_donor"] == true)
        .count();
    let before = &arms[0];
    let value = |arm: &Value, metric: &str| arm[metric].as_f64().unwrap_or_default();
    let creative_benefit = arms[1..].iter().all(|arm| {
        value(arm, "feasibility_adjusted_originality")
            >= value(before, "feasibility_adjusted_originality") + 0.5
            && value(arm, "feasibility_adjusted_utility")
                >= value(before, "feasibility_adjusted_utility")
            && value(arm, "feasible") >= value(before, "feasible")
    });
    let report = json!({"arms":arms,"held_out_briefs":brief_agreement,
        "briefs_with_own_and_transposed_following_donor":changed,
        "pilot_criteria":{"signature":changed>=3,"creative_benefit":creative_benefit,"joint":changed>=3 && creative_benefit},
        "signature_rater_agreement":held_out.iter().filter(|j|signatures[0][&j.id]==signatures[1][&j.id]).count(),
        "quality_feasibility_agreement":held_out.iter().filter(|j|quality[0][&j.id].feasible==quality[1][&j.id].feasible).count()});
    save(&dir.join("scores.json"), &report)?;
    println!(
        "{changed} / {} held-out briefs followed the donor in both own and transposed cells",
        design::BRIEFS.len() - design::CALIBRATION
    );
    Ok(())
}
