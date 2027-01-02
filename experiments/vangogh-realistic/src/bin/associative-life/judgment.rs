//! Replay matched frozen learner books. The press never participates in ranking.
use super::*;
const ARMS: [&str; 3] = ["original", "paired", "rotated"];
fn attach(m: &mut SelectiveMemory, practice: &[Value], rotate: bool) -> Result<()> {
    let events: Vec<_> = practice.iter().filter(|e| e["credited"] == true).collect();
    if events.len() != m.creative_stats().trials {
        return Err("trial count mismatch".into());
    }
    m.set_pair_judgment(true)?;
    for (i, e) in events.iter().enumerate() {
        // Deterministic placebo. Move the entire pair to the next trial of
        // the same operation. Singletons and identical pairs may stay fixed.
        let partner = if rotate {
            (1..=events.len())
                .map(|k| events[(i + k) % events.len()])
                .find(|other| other["op"] == e["op"])
                .ok_or("missing operation")?
        } else {
            e
        };
        let ids: [String; 2] = serde_json::from_value(partner["sources"].clone())?;
        m.bind_pair_trial("proof-press", &format!("proof-{}", e["day"]), ids)?;
    }
    Ok(())
}
pub(super) fn one(dir: &Path, out: &Path, i: usize) -> Result<()> {
    replay(dir, out, i, &ARMS)
}
pub(super) fn replay(dir: &Path, out: &Path, i: usize, arms: &[&str]) -> Result<()> {
    if i >= 96 {
        return Err("invalid job".into());
    }
    let path = dir.join(format!("{i:02}"));
    let (q, h, dense) = job(i);
    let row = &diary::cases()[q];
    let notes = diary::pair(row, h);
    let run: Value = serde_json::from_slice(&fs::read(path.join("run.json"))?)?;
    let old: Value = serde_json::from_slice(&fs::read(path.join("result.json"))?)?;
    let practice = run["practice"].as_array().ok_or("missing log")?;
    if run["case"] != q + 1
        || run["life"] != h.to_string()
        || run["dense"] != dense
        || old["practice"] != run["practice"]
        || practice.len() != 28
        || !practice
            .iter()
            .enumerate()
            .all(|(k, e)| e["day"] == 7 * (k + 1))
    {
        return Err("unexpected training history".into());
    }
    let mut result = json!({"case":q+1,"life":h,"dense":dense,"job":i,"phases":[]});
    for (stage, day) in [210, 217].into_iter().enumerate() {
        let vault = path.join(format!("learner-{day}.vault"));
        let digest = hash(fs::read(&vault)?);
        if run["phases"][stage]["books"][0]["hash"] != digest
            || old["phases"][stage]["books"][0]["hash"] != digest
        {
            return Err("book hash mismatch".into());
        }
        let mut m = SelectiveMemory::open(&vault, EntityProfile::new("Studio"))?;
        let revision = format!("{} {}", row[0], row[1]);
        let query = if day == 210 { row[0] } else { &revision };
        let mut phase = json!({"day":day,"book":digest});
        for &arm in arms {
            use selmem::NarrativeSearch;
            let mode = match arm {
                "syntax" => NarrativeSearch::Syntax,
                "shared_only" => NarrativeSearch::SharedOnly,
                "learned" => NarrativeSearch::Learned,
                "rotated_tails" => NarrativeSearch::Rotated,
                _ => NarrativeSearch::Off,
            };
            m.set_narrative_search(mode)?;
            m.set_associative_search(
                mode != NarrativeSearch::Off || matches!(arm, "expanded" | "combined" | "placebo"),
                mode != NarrativeSearch::Off || matches!(arm, "roles" | "combined" | "placebo"),
            )?;
            m.set_pair_judgment(false)?;
            if arm != "original" {
                attach(&mut m, practice, matches!(arm, "rotated" | "placebo"))?;
            }
            let evaluation = readout::evaluate(
                &mut m,
                query,
                notes,
                dense,
                practice,
                arms == exploration::ARMS || arms == exploration::NARRATIVE,
            )?;
            if arm == "original" {
                let reference = &old["phases"][stage]["learner"];
                if evaluation["pilot"] != reference["pilot"]
                    || evaluation["probes"] != reference["probes"]
                {
                    return Err(format!("archived readout did not reproduce for {i}/{day}").into());
                }
            }
            phase[arm] = evaluation;
        }
        result["phases"].as_array_mut().unwrap().push(phase);
    }
    let file = out.join(format!("{i:02}.json"));
    fs::write(file.with_extension("tmp"), serde_json::to_vec(&result)?)?;
    fs::rename(file.with_extension("tmp"), file)?;
    Ok(())
}
pub(super) fn run(dir: &Path, out: &Path) -> Result<()> {
    let jobs = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
    distribute(out, jobs, "judge-job", &[dir, out])?;
    report(out)
}

pub(super) fn different(a: &Value, b: &Value) -> bool {
    let ids = |v: &Value| {
        let mut items = v["sources"].as_array().cloned().unwrap_or_default();
        items.sort_by(|x, y| x.as_str().cmp(&y.as_str()));
        items
    };
    ids(a) != ids(b)
}

pub(super) fn report(out: &Path) -> Result<()> {
    let mut runs = Vec::new();
    for i in 0..96 {
        let r: Value = serde_json::from_slice(&fs::read(out.join(format!("{i:02}.json")))?)?;
        let (q, h, d) = job(i);
        if r["job"] != i || r["life"] != h.to_string() || r["dense"] != d || r["case"] != q + 1 {
            return Err("job mismatch".into());
        }
        runs.push(r);
    }
    let mut summary = json!({});
    let mut csv=String::from("case,life,press,day,arm,passed,abstained,changed_pairs,recovered,lost,possible_recoveries,adjusted,seen_pair,visible_both,workspace_both,link,tokens\n");
    for (stage, day) in [210, 217].into_iter().enumerate() {
        for arm in ARMS {
            let mut totals = [0_usize; 8];
            let mut recovered_inputs = std::collections::BTreeSet::new();
            let mut different_plates = 0;
            let mut by_case = [0_i32; 12];
            let mut by_press = [0_usize; 2];
            let mut transfer = [[0_usize; 3]; 4];
            for (i, r) in runs.iter().enumerate() {
                let phase = &r["phases"][stage];
                let original = &phase["original"];
                let read = &phase[arm];
                if phase["day"] != day || read["probes"].as_array().is_none_or(|v| v.len() != 4) {
                    return Err("incomplete readout".into());
                }
                let mut counts = [0_usize; 8];
                for k in 0..4 {
                    let a = &original["probes"][k];
                    let b = &read["probes"][k];
                    if a["query"] != b["query"]
                        || a["op"] != b["op"]
                        || a["abstain"] != b["abstain"]
                        || !b["pass"].is_boolean()
                    {
                        return Err(format!(
                            "unmatched operation or abstention in job {i}, probe {k}"
                        )
                        .into());
                    }
                    let hit = b["pass"] == true;
                    let base = a["pass"] == true;
                    let mut x = serde_json::from_value::<Option<[u16; 2]>>(a["plates"].clone())?;
                    let mut y = serde_json::from_value::<Option<[u16; 2]>>(b["plates"].clone())?;
                    if hit && !base {
                        recovered_inputs.insert(x.ok_or("missing source plates")?);
                    }
                    if let Some(p) = &mut x {
                        p.sort();
                    }
                    if let Some(p) = &mut y {
                        p.sort();
                    }
                    different_plates += usize::from(x != y);
                    let flags = [
                        hit,
                        b["abstain"] == true,
                        different(a, b),
                        hit && !base,
                        !hit && base,
                        !base && phase["paired"]["probes"][k]["feasible"] == true,
                        b["adjusted"].as_u64().unwrap_or(0) > 0,
                        b["seen_pair"] == true,
                    ];
                    for (counter, flag) in counts.iter_mut().zip(flags) {
                        *counter += usize::from(flag);
                    }
                }
                for (t, c) in totals.iter_mut().zip(counts) {
                    *t += c;
                }
                let (q, h, d) = job(i);
                by_case[q] += counts[3] as i32 - counts[4] as i32;
                by_press[d as usize] += counts[0];
                let p = &read["pilot"];
                let hits = [
                    p["visible"] == json!([true, true]),
                    p["workspace"] == json!([true, true]),
                    p["link"] == true,
                ];
                for (t, f) in transfer[i % 4].iter_mut().zip(hits) {
                    *t += usize::from(f);
                }
                let press = if d { "dense" } else { "sparse" };
                let values = counts.map(|n| n.to_string()).join(",");
                csv += &format!(
                    "{},{h},{press},{day},{arm},{values},{},{},{},{}\n",
                    q + 1,
                    hits[0],
                    hits[1],
                    hits[2],
                    p["tokens"]
                );
            }
            let [passed, abstained, changed, recovered, lost, opportunities, adjusted, seen] =
                totals;
            let mut tab = json!({"n":384,"passed":passed,"abstained":abstained,"changed_pairs":changed,
            "recovered":recovered,"lost":lost,"possible_recoveries":opportunities,"adjusted":adjusted,
            "seen_pair":seen,"sparse":by_press[0],"dense":by_press[1],"net_by_case":by_case});
            tab["distinct_original_plate_pairs_recovered"] = json!(recovered_inputs.len());
            tab["changed_unordered_plates"] = json!(different_plates);
            for (life, [both, workspace, links]) in "ABCD".chars().zip(transfer) {
                tab["transfer"][life.to_string()] =
                    json!({"n":24,"both":both,"workspace":workspace,"links":links});
            }
            summary[day.to_string()][arm] = tab;
        }
    }
    fs::write(out.join("results.csv"), csv)?;
    fs::write(
        out.join("summary.json"),
        serde_json::to_vec_pretty(&summary)?,
    )?;
    println!("{}", serde_json::to_string_pretty(&summary)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn swaps_are_not_changes() {
        let a = json!({"sources":["a","b"]});
        assert!(!different(&a, &json!({"sources":["b","a"]})));
        assert!(different(&a, &json!({"sources":["b","c"]})));
    }
}
