use super::*;
fn flag(x: bool) -> usize {
    usize::from(x)
}
fn count(bin: &mut Value, key: &str, hit: bool) {
    bin[key] = json!(bin[key].as_u64().unwrap_or(0) + hit as u64);
}
fn triple(v: &Value) -> Result<[bool; 3]> {
    Ok(serde_json::from_value(v.clone())?)
}
fn ranks(v: &Value) -> Result<[Option<usize>; 3]> {
    Ok(serde_json::from_value(v.clone())?)
}
fn number(v: Option<usize>) -> String {
    v.map(|n| n.to_string()).unwrap_or_default()
}
// Post-hoc lexical shortcut check, deliberately given all three object
// names and the whole text stream. This never contributes to recall.
fn overlap(log: &[Value], day: usize, names: [&str; 3]) -> [usize; 2] {
    let mut vectors: [BTreeMap<String, usize>; 3] = Default::default();
    for row in log
        .iter()
        .filter(|v| v["day"].as_u64().unwrap() <= day as u64)
    {
        let text = row["text"].as_str().unwrap();
        let lower = text.to_lowercase();
        if !names.iter().any(|name| lower.contains(name)) {
            continue;
        }
        let terms: std::collections::BTreeSet<_> = life::words(text)
            .into_iter()
            .filter(|w| w.len() >= 4)
            .collect();
        for r in 0..3 {
            if terms.contains(names[r]) {
                for w in &terms {
                    if !names.contains(&w.as_str()) {
                        *vectors[r].entry(w.clone()).or_default() += 1;
                    }
                }
            }
        }
    }
    [1, 2].map(|r| {
        vectors[0]
            .iter()
            .map(|(w, c)| c * vectors[r].get(w).unwrap_or(&0))
            .sum()
    })
}
pub fn run(root: &Path) -> Result<()> {
    let mut runs = Vec::new();
    let mut bags = Vec::new();
    let mut shortcut = String::from("job,case,diet,side,day,score_b,score_c,pick\n");
    let mut csv=String::from("job,case,diet,side,day,brief,arm,tokens_in,episodes_out,tokens_out,kept_a,kept_b,kept_c,active_a,active_b,active_c,rank_a,rank_b,rank_c,visible_a,visible_b,visible_c,ws_a,ws_b,ws_c,pick,any_episode_pick,link_b,link_c,shared\n");
    let mut summary = json!({});
    let mut propagation = None;
    for i in 0..life::JOBS {
        let dir = root.join(format!("{i:03}"));
        let info: Value = serde_json::from_slice(&fs::read(dir.join("life.json"))?)?;
        readout::validate(&info, i)?;
        let result: Value = serde_json::from_slice(&fs::read(dir.join("readout.json"))?)?;
        let enabled = result
            .get("propagation")
            .map_or(Some(false), Value::as_bool)
            .ok_or("invalid propagation flag")?;
        let eq = result
            .get("equivalence")
            .map_or(Some(false), Value::as_bool)
            .ok_or("invalid equivalence flag")?;
        if (eq && !enabled) || *propagation.get_or_insert((enabled, eq)) != (enabled, eq) {
            return Err("mixed or invalid activation settings in readout directory".into());
        }
        if enabled && i == 0 {
            csv.pop();
            csv.push_str(if eq {
                ",propagation,equivalence,indirect\n"
            } else {
                ",propagation\n"
            });
        }
        let (q, diet, side) = life::job(i);
        if result["job"] != i {
            return Err("job mismatch".into());
        }
        let scene = life::scene(q);
        bags.push(info["words"].clone());
        if side == 2 && bags[i] != bags[i - 1] {
            return Err("unmatched counterfactual".into());
        }
        for (k, day) in life::DAYS.into_iter().enumerate() {
            let phase = &result["phases"][k];
            let life_phase = &info["phases"][k];
            let n = life_phase["tokens"].as_u64().ok_or("missing token count")?;
            if phase["day"] != day
                || phase["book"] != life_phase["hash"]
                || phase["book"] != hash(fs::read(dir.join(format!("day-{day}.vault")))?)
                || (diet != "quiet" && n < 100000)
            {
                return Err("invalid checkpoint".into());
            }
            let [b, c] = overlap(info["log"].as_array().unwrap(), day, scene.items);
            let pick = if b > c {
                1
            } else if c > b {
                2
            } else {
                0
            };
            shortcut += &format!("{i},{},{diet},{side},{day},{b},{c},{pick}\n", q + 1);
            let kept = triple(&phase["kept"])?;
            let active = triple(&phase["active"])?;
            for name in readout::BRIEFS {
                for (arm, _) in readout::ARMS {
                    let r = &phase[name][arm];
                    let pick = r["pick"].as_u64().ok_or("no choice")? as usize;
                    let family = r["family"].as_u64().ok_or("no family")? as usize;
                    let shared = r["shared"].as_bool().ok_or("missing link status")?;
                    let tokens = r["tokens"].as_u64().ok_or("missing budget")?;
                    let episodes = r["episodes"].as_u64().ok_or("missing episodes")?;
                    let rank = ranks(&r["rank"])?;
                    let visible = triple(&r["visible"])?;
                    let workspace = triple(&r["in_workspace"])?;
                    let links: [bool; 2] = serde_json::from_value(r["links"].clone())?;
                    if r["query"] != readout::query(&scene, q, name)
                        || pick > 2
                        || family > 2
                        || tokens > 6144
                        || episodes > 32
                        || (pick > 0 && pick != family)
                        || (1..=2).any(|s| links[s - 1] && (!workspace[0] || !workspace[s]))
                    {
                        return Err("invalid result".into());
                    }
                    let mut line = vec![
                        i.to_string(),
                        (q + 1).to_string(),
                        diet.into(),
                        side.to_string(),
                        day.to_string(),
                        name.into(),
                        arm.into(),
                        n.to_string(),
                        episodes.to_string(),
                        tokens.to_string(),
                    ];
                    let flags = |a: [bool; 3]| a.map(|b| flag(b).to_string());
                    line.extend(flags(kept));
                    line.extend(flags(active));
                    line.extend(rank.map(number));
                    line.extend(flags(visible));
                    line.extend(flags(workspace));
                    line.extend(
                        [pick, family, flag(links[0]), flag(links[1]), flag(shared)]
                            .map(|x| x.to_string()),
                    );
                    if enabled {
                        line.push("1".into());
                    }
                    if eq {
                        line.push("1".into());
                        line.push(flag(readout::indirect(r)).to_string());
                    }
                    csv += &line.join(",");
                    csv.push('\n');
                    let b = &mut summary[day.to_string()][name][diet][arm];
                    count(b, "n", true);
                    if eq {
                        count(b, "indirect", readout::indirect(r));
                    }
                    count(b, "all_active", active.into_iter().all(|v| v));
                    count(
                        b,
                        "both_alternatives_in_256",
                        rank[1..].iter().all(|v| v.is_some_and(|x| x <= 256)),
                    );
                    count(b, "shared_suggestion", shared);
                    count(b, "either", pick != 0);
                    count(b, "other_or_none", pick == 0);
                    if side == 0 {
                        continue;
                    }
                    count(b, "correct", pick == side);
                    count(b, "wrong", pick != 0 && pick != side);
                    count(b, "correct_any_episode", family == side);
                    count(b, "wrong_any_episode", family != 0 && family != side);
                    count(b, "linked_correct", links[side - 1]);
                    count(b, "linked_wrong", links[2 - side]);
                    count(b, "target_in_256", rank[side].is_some_and(|x| x <= 256));
                    if side == 2 {
                        let prev: &Value = &runs[i - 1];
                        let a = &prev["phases"][k][name][arm];
                        count(b, "pairs", true);
                        count(b, "both_correct", a["pick"] == 1 && pick == 2);
                        count(b, "both_reversed", a["pick"] == 2 && pick == 1);
                        count(
                            b,
                            "both_correct_any_episode",
                            a["family"] == 1 && family == 2,
                        );
                        count(
                            b,
                            "linked_both_correct_only",
                            a["links"] == json!([true, false]) && links == [false, true],
                        );
                    }
                }
            }
        }
        runs.push(result);
    }
    fs::write(root.join("overlap.csv"), shortcut)?;
    fs::write(root.join("results.csv"), csv)?;
    fs::write(
        root.join("summary.json"),
        serde_json::to_vec_pretty(&summary)?,
    )?;
    println!("{}", serde_json::to_string_pretty(&summary)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn word_control_has_no_access_to_later_outcomes() {
        let log = vec![
            json!({"day":1,"text":"Shutters and silver stars."}),
            json!({"day":1,"text":"Bells and silver reeds."}),
            json!({"day":2,"text":"Cables and silver stars."}),
        ];
        let names = ["shutters", "bells", "cables"];
        assert_eq!(overlap(&log, 1, names), [1, 0]);
        assert_eq!(overlap(&log, 2, names), [1, 2]);
    }
}
