//! Join one frozen review to the private key. The paired unit is the brief.
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const ARMS: [&str; 7] = [
    "none",
    "raw_bm25",
    "native",
    "adaptive",
    "wide_associative",
    "wide_recursive",
    "wide_propagation",
];
const FIELDS: [&str; 4] = ["originality", "specificity", "feasibility", "compliance"];
const DEPTH_ARMS: [&str; 3] = ["recursive_rich", "recursive_depth", "recursive_depth_soft"];
const DEPTH_MANIFEST: &str = include_str!("../../creative-depth-grok/contexts.tsv");

#[derive(Deserialize)]
#[cfg_attr(test, derive(Clone))]
struct Job {
    id: String,
    arm: String,
    query: usize,
    draw: usize,
    brief: String,
    tokens: usize,
    context_sha256: String,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(Clone))]
struct Review {
    ratings: Vec<Rating>,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(Clone))]
struct Rating {
    id: String,
    originality: u8,
    specificity: u8,
    feasibility: u8,
    compliance: u8,
    hard_violation: bool,
}

// Two-sided exact binomial sign test, omitting tied briefs.
fn sign_test(wins: usize, losses: usize) -> f64 {
    let n = wins + losses;
    let mut term = 1u64;
    let mut sum = term;
    for k in 1..=wins.min(losses) {
        term = term * (n + 1 - k) as u64 / k as u64;
        sum += term;
    }
    (2.0 * sum as f64 / (1u64 << n) as f64).min(1.0)
}

fn paired(a: &[i32], b: &[i32]) -> Value {
    // Each total includes three generations times four equally weighted criteria.
    let deltas: Vec<i32> = a.iter().zip(b).map(|(x, y)| x - y).collect();
    let wins = deltas.iter().filter(|&&d| d > 0).count();
    let losses = deltas.iter().filter(|&&d| d < 0).count();
    json!({
        "mean_difference": deltas.iter().sum::<i32>() as f64 / (12.0 * a.len() as f64),
        "wins":wins, "ties":a.len()-wins-losses, "losses":losses,
        "delta_by_brief":deltas.iter().map(|&d| f64::from(d)/12.0).collect::<Vec<_>>(),
        "two_sided_sign_p":sign_test(wins,losses)
    })
}

fn analyze(jobs: Vec<Job>, review: Review) -> Result<Value> {
    let briefs: Vec<_> = include_str!("../../creative-30/briefs.txt")
        .lines()
        .collect();
    let depth = jobs.len() == 270;
    let arms: &[&str] = if depth { &DEPTH_ARMS } else { &ARMS };
    if briefs.len() != 30 || jobs.len() != arms.len() * 90 || review.ratings.len() != jobs.len() {
        return Err("expected a complete 270 or 630 job design and matching ratings".into());
    }
    let manifest: BTreeSet<_> = DEPTH_MANIFEST.lines().collect();
    let mut scores = BTreeMap::new();
    for row in review.ratings {
        let values = [
            row.originality,
            row.specificity,
            row.feasibility,
            row.compliance,
        ];
        if values.iter().any(|v| !(1..=5).contains(v))
            || scores
                .insert(row.id, (values, row.hard_violation))
                .is_some()
        {
            return Err("duplicate rating or invalid score".into());
        }
    }

    let mut cells = BTreeSet::new();
    let mut contexts = BTreeMap::new();
    let mut totals = BTreeMap::<String, [i32; 30]>::new();
    let mut originality = BTreeMap::<String, [i32; 30]>::new();
    let mut dimensions = BTreeMap::<String, [u32; 4]>::new();
    let mut failures = BTreeMap::<String, u32>::new();
    let mut tokens = BTreeMap::<String, usize>::new();
    for job in jobs {
        let arm = job.arm;
        let q = job.query;
        if !arms.contains(&arm.as_str())
            || !(1..=30).contains(&q)
            || !(1..=3).contains(&job.draw)
            || job.brief != briefs[q - 1]
            || !cells.insert((arm.clone(), q, job.draw))
        {
            return Err("invalid or duplicate job".into());
        }
        if depth {
            let line = format!("{q}\t{arm}\t{}\t{}", job.tokens, job.context_sha256);
            if !manifest.contains(line.as_str()) {
                return Err("job does not match the frozen 16k context".into());
            }
        }
        let context = (job.context_sha256, job.tokens);
        let prior = contexts
            .entry((arm.clone(), q))
            .or_insert_with(|| context.clone());
        if *prior != context {
            return Err("context changed between draws".into());
        }
        let (values, violation) = scores.remove(&job.id).ok_or("missing or reused rating")?;
        let sums = dimensions.entry(arm.clone()).or_default();
        for (sum, value) in sums.iter_mut().zip(values) {
            *sum += u32::from(value);
        }
        *tokens.entry(arm.clone()).or_default() += job.tokens;
        *failures.entry(arm.clone()).or_default() += violation as u32;
        // Use the same denominator as the four-axis total in paired().
        originality.entry(arm.clone()).or_default()[q - 1] += 4 * i32::from(values[0]);
        totals.entry(arm).or_default()[q - 1] += values.iter().copied().map(i32::from).sum::<i32>();
    }

    let mut result = if depth {
        json!({
            "protocol":"lifetime-creative-depth-grok-v1","briefs":30,"generations_per_cell":3,
            "primary":"recursive_depth minus recursive_rich","arms":{}, "contrasts":{}
        })
    } else {
        json!({
            "protocol":"lifetime-creative-30-v1", "briefs":30, "generations_per_cell":3,
            "primary":"wide_recursive minus raw_bm25", "arms":{}, "recursive_minus":{}
        })
    };
    for &arm in arms {
        let points = &totals[arm];
        let mut row = json!({
            "mean":points.iter().sum::<i32>() as f64 / 360.0,
            "hard_violations_of_90":failures[arm],
            "mean_memory_tokens":tokens[arm] as f64 / 90.0,
            "mean_by_brief":points.iter().map(|&x| f64::from(x)/12.0).collect::<Vec<_>>()
        });
        for (name, value) in FIELDS.into_iter().zip(dimensions[arm]) {
            row[name] = json!(f64::from(value) / 90.0);
        }
        result["arms"][arm] = row;
        if !depth && arm != "wide_recursive" {
            result["recursive_minus"][arm] = paired(&totals["wide_recursive"], points);
        }
    }
    if depth {
        for (a, b) in [
            ("recursive_depth", "recursive_rich"),
            ("recursive_depth_soft", "recursive_depth"),
            ("recursive_depth_soft", "recursive_rich"),
        ] {
            let label = format!("{a} minus {b}");
            result["contrasts"][label.as_str()] = json!({
                "quality":paired(&totals[a], &totals[b]),
                "originality":paired(&originality[a], &originality[b])
            });
        }
    }
    Ok(result)
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 2 {
        return Err("creative-30-score KEY_JSON RATINGS_JSON".into());
    }
    let key = fs::read(&args[0])?;
    let scores = fs::read(&args[1])?;
    let mut report = analyze(
        serde_json::from_slice(&key)?,
        serde_json::from_slice(&scores)?,
    )?;
    report["key_sha256"] = json!(format!("{:x}", Sha256::digest(&key)));
    report["ratings_sha256"] = json!(format!("{:x}", Sha256::digest(&scores)));
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_ties_are_removed_from_sign_test() {
        let result = paired(&[48, 36, 24], &[36, 36, 12]);
        assert_eq!(result["wins"], 2);
        assert_eq!(result["ties"], 1);
        assert_eq!(result["two_sided_sign_p"], 0.5);
        assert_eq!(sign_test(0, 0), 1.0);
    }

    #[test]
    fn depth_checks_the_exact_manifest_and_scores_both_contrasts() -> Result<()> {
        let briefs: Vec<_> = include_str!("../../creative-64k/briefs.txt")
            .lines()
            .collect();
        let mut jobs = Vec::new();
        let mut ratings = Vec::new();
        for line in DEPTH_MANIFEST.lines() {
            let fields: Vec<_> = line.split('\t').collect();
            let q: usize = fields[0].parse()?;
            let arm = fields[1];
            for draw in 1..=3 {
                let id = format!("{arm}-{q}-{draw}");
                jobs.push(Job {
                    id: id.clone(),
                    query: q,
                    draw,
                    arm: arm.to_owned(),
                    brief: briefs[q - 1].to_owned(),
                    tokens: fields[2].parse()?,
                    context_sha256: fields[3].to_owned(),
                });
                ratings.push(Rating {
                    id,
                    originality: if arm == "recursive_rich" { 1 } else { 5 },
                    specificity: 3,
                    feasibility: 3,
                    compliance: 3,
                    hard_violation: false,
                });
            }
        }
        ratings.reverse();
        let review = Review { ratings };
        let report = analyze(jobs.clone(), review.clone())?;
        let primary = &report["contrasts"]["recursive_depth minus recursive_rich"];
        assert_eq!(primary["quality"]["wins"], 30);
        assert_eq!(primary["quality"]["mean_difference"], 1.0);
        assert_eq!(primary["originality"]["mean_difference"], 4.0);
        let secondary = &report["contrasts"]["recursive_depth_soft minus recursive_depth"];
        assert_eq!(secondary["quality"]["ties"], 30);
        jobs[0].tokens += 1;
        assert!(analyze(jobs, review).is_err());
        Ok(())
    }

    #[test]
    fn aggregate_draws_before_counting_wins() -> Result<()> {
        let mut jobs = Vec::new();
        let mut ratings = Vec::new();
        for (i, brief) in include_str!("../../creative-30/briefs.txt")
            .lines()
            .enumerate()
        {
            for arm in ARMS {
                for draw in 1..=3 {
                    let id = format!("{arm}-{i}-{draw}");
                    jobs.push(Job {
                        id: id.clone(),
                        query: i + 1,
                        draw,
                        arm: arm.to_owned(),
                        brief: brief.to_owned(),
                        tokens: 10,
                        context_sha256: "constant".to_owned(),
                    });
                    ratings.push(Rating {
                        id,
                        originality: if arm == "wide_recursive" { 5 } else { 1 },
                        specificity: 3,
                        feasibility: 3,
                        compliance: 3,
                        hard_violation: false,
                    });
                }
            }
        }
        ratings.reverse();
        let report = analyze(jobs, Review { ratings })?;
        let diff = &report["recursive_minus"]["raw_bm25"];
        assert_eq!(diff["wins"], 30);
        assert_eq!(diff["mean_difference"], 1.0);
        Ok(())
    }
}
