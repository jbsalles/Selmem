use super::*;
const ARMS: [&str; 4] = ["learner", "witness", "neutral", "no_pairs"];

fn trials(arm: &Value) -> &[Value] {
    arm["probes"].as_array().unwrap().as_slice()
}
fn wins(arm: &Value) -> i32 {
    trials(arm).iter().filter(|p| p["pass"] == true).count() as i32
}
fn count(rows: &[&Value], test: impl Fn(&Value) -> bool) -> usize {
    rows.iter().filter(|r| test(r)).count()
}
fn summary(runs: &[Value], stage: usize) -> Value {
    let rows = runs.iter().map(|r| &r["phases"][stage]).collect::<Vec<_>>();
    let mut out = json!({});
    for arm in ARMS {
        let mut tab = json!({});
        if arm != "no_pairs" {
            let probes = rows
                .iter()
                .flat_map(|r| trials(&r[arm]))
                .collect::<Vec<_>>();
            tab["workshop"] = json!({"n":probes.len(),"passed":count(&probes,|p|p["pass"]==true),"abstained":count(&probes,|p|p["abstain"]==true),"seen_pair":count(&probes,|p|p["seen_pair"]==true)});
            for (name, dense) in [("sparse", false), ("dense", true)] {
                let subset: Vec<_> = runs
                    .iter()
                    .filter(|r| r["dense"] == dense)
                    .flat_map(|r| trials(&r["phases"][stage][arm]))
                    .collect();
                tab["workshop"][name] = json!({
                    "n": subset.len(),
                    "passed": count(&subset,|p|p["pass"]==true),
                    "abstained": count(&subset,|p|p["abstain"]==true)
                });
            }
            let mut gains = [0; 12];
            for r in runs {
                let p = &r["phases"][stage];
                gains[r["case"].as_u64().unwrap() as usize - 1] +=
                    wins(&p["learner"]) - wins(&p[arm]);
            }
            tab["learner_minus_arm_by_case"] = json!(gains);
        }
        for life in ["A", "B", "C", "D"] {
            let slice: Vec<_> = runs
                .iter()
                .filter(|r| r["life"] == life)
                .map(|r| &r["phases"][stage][arm]["pilot"])
                .collect();
            tab[life] = json!({"n":slice.len(),"visible":count(&slice,|p|p["visible"]==json!([true,true])),"workspace":count(&slice,|p|p["workspace"]==json!([true,true])),"links":count(&slice,|p|p["link"]==true)});
        }
        tab["prompt_changes_vs_learner"] = json!(count(&rows, |r| r[arm]["pilot"]["hash"]
            != r["learner"]["pilot"]["hash"]));
        out[arm] = tab;
    }
    out
}

fn csv(runs: &[Value]) -> String {
    let mut header = String::from(
        "case,life,press,day,practice_attempts,credited,active_feedback_sources,cleared_hypotheses",
    );
    for arm in ARMS {
        if arm != "no_pairs" {
            header += &format!(",{arm}_passed_of_4,{arm}_abstained");
        }
        for field in [
            "old",
            "recent",
            "both_workspace",
            "link",
            "tokens",
            "prompt_differs",
        ] {
            header += &format!(",{arm}_{field}");
        }
    }
    let mut lines = vec![header];
    for r in runs {
        let practice = r["practice"].as_array().unwrap();
        let attempts = practice.iter().filter(|p| p["abstain"] == false).count();
        let press = if r["dense"] == true {
            "dense"
        } else {
            "sparse"
        };
        for phase in r["phases"].as_array().unwrap() {
            let mut line = format!(
                "{},{},{press},{},{attempts},{},{},{}",
                r["case"],
                r["life"].as_str().unwrap(),
                phase["day"],
                phase["books"][0]["credits"],
                phase["learner"]["pilot"]["nonzero_pair_feedback"],
                phase["no_pairs"]["cleared"]
            );
            for arm in ARMS {
                let a = &phase[arm];
                if arm != "no_pairs" {
                    line += &format!(
                        ",{},{}",
                        wins(a),
                        trials(a).iter().filter(|p| p["abstain"] == true).count()
                    );
                }
                let p = &a["pilot"];
                line += &format!(
                    ",{},{},{},{},{},{}",
                    p["visible"][0],
                    p["visible"][1],
                    p["workspace"] == json!([true, true]),
                    p["link"],
                    p["tokens"],
                    p["hash"] != phase["learner"]["pilot"]["hash"]
                );
            }
            lines.push(line);
        }
    }
    lines.join("\n") + "\n"
}

pub fn write(dir: &Path) -> Result<()> {
    let mut runs = Vec::<Value>::new();
    for i in 0..96 {
        let (q, h, d) = job(i);
        let path = dir.join(format!("{i:02}"));
        let mut r: Value = serde_json::from_slice(&fs::read(path.join("result.json"))?)?;
        let pair: Value = serde_json::from_slice(&fs::read(path.join("pairs.json"))?)?;
        if r["case"] != q + 1
            || r["life"] != h.to_string()
            || r["dense"] != d
            || r["practice"].as_array().is_none_or(|p| p.len() != 28)
        {
            return Err(format!("invalid job {i}").into());
        }
        for (j, day) in [210, 217].into_iter().enumerate() {
            let p = &mut r["phases"][j];
            if p["day"] != day
                || pair[j]["day"] != day
                || pair[j]["book"] != p["books"][0]["hash"]
                || (i >= 48 && runs[i - 48]["phases"][j]["stream"] != p["stream"])
            {
                return Err(format!("unmatched snapshot {i}/{day}").into());
            }
            p["no_pairs"] = pair[j].clone();
            for arm in ARMS {
                let data = &p[arm];
                let t = &data["pilot"];
                if (arm != "no_pairs" && data["probes"].as_array().is_none_or(|p| p.len() != 4))
                    || !t["link"].is_boolean()
                    || t["tokens"].as_u64().is_none_or(|n| n > BUDGET as u64)
                    || t["episodes"].as_u64().is_none_or(|n| n > 32)
                {
                    return Err(format!("invalid readout {i}/{day}/{arm}").into());
                }
            }
        }
        runs.push(r);
    }
    let all: Vec<_> = runs
        .iter()
        .flat_map(|r| r["practice"].as_array().unwrap())
        .collect();
    let data = json!({"training":{"scheduled":all.len(),"abstained":count(&all,|p|p["abstain"]==true),"credited":count(&all,|p|p["credited"]==true),"passed":count(&all,|p|p["pass"]==true)},"210":summary(&runs,0),"217":summary(&runs,1)});
    fs::write(dir.join("summary.json"), serde_json::to_vec_pretty(&data)?)?;
    fs::write(dir.join("results.csv"), csv(&runs))?;
    fs::write(dir.join("audit.json"), serde_json::to_vec(&runs)?)?;
    println!("{}", serde_json::to_string_pretty(&data)?);
    Ok(())
}
