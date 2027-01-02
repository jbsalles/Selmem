//! Three continuations of each paraphrase book. The six added observations
//! name neither candidate. Only the scorer knows the expected source IDs.
use super::*;
use selmem::NarrativeSearch;

const BRANCHES: [&str; 3] = ["aligned", "swapped", "split"];
const DAYS: [usize; 2] = [224, 231];
const BRIEFS: [&str; 2] = ["open", "cued"];
const ARMS: [(&str, NarrativeSearch, bool); 3] = [
    ("spread", NarrativeSearch::Learned, false),
    ("equiv", NarrativeSearch::Learned, true),
    ("rotated", NarrativeSearch::Rotated, true),
];

fn examples(q: usize, branch: &str) -> Vec<String> {
    let scene = life::scene(q);
    let places = ["quarry", "hangar", "loft", "terrace", "meadow", "port"];
    let outcomes = [
        ["a metal gate unlocked", "the warning siren sounded"],
        ["the cooling pump started", "a paper seal ruptured"],
    ];
    let mut notes = Vec::new();
    for (round, pair) in outcomes.iter().enumerate() {
        let reverse = branch == "swapped" || (branch == "split" && round == 1);
        for position in 0..3 {
            let item = (position + q + round) % 3;
            let effect = scene.effects[[0, 2, 3][item]];
            let same = item == 0 || item == if reverse { 2 } else { 1 };
            let consequence = pair[(q + round + usize::from(!same)) % 2];
            let place = places[round * 3 + position];
            notes.push(format!("When {effect} at the {place}, {consequence}."));
        }
    }
    notes
}

fn schedule(q: usize, branch: &str) -> Vec<(usize, String, bool)> {
    let added = examples(q, branch);
    (217 * 5..231 * 5)
        .map(|slot| {
            let day = slot / 5 + 1;
            if day <= 223 && slot % 5 == 4 {
                (slot, added[day - 218].clone(), true)
            } else {
                (slot, life::diary::event(q, slot, None), false)
            }
        })
        .collect()
}

fn extend(source: &Path, dir: &Path, q: usize, branch: &str, parent: &str) -> Result<()> {
    fs::create_dir(dir)?;
    let mut m = SelectiveMemory::open(source, EntityProfile::new("Studio"))?.detach_clock();
    m.path = None;
    let mut log = vec![];
    let mut books = json!({});
    for (slot, text, special) in schedule(q, branch) {
        let id = format!("visit-{slot}");
        let mut input = EncodeInput::observed(&text, &id);
        input.source = "diary";
        if special || slot % 7 == 0 || slot % 31 == 0 {
            input.self_relevance = 0.85;
            input.arousal = 0.7;
            input.permanence = 0.9;
        }
        let decision = m.live_with(input);
        log.push(json!({"slot":slot,"text":text,"kept":decision.kept,"trace":decision.trace_id}));
        if slot % 5 != 4 {
            continue;
        }
        let day = slot / 5 + 1;
        m.advance_hours(24.);
        if day % 7 == 0 {
            m.sleep_deep();
        } else {
            m.sleep();
        }
        if DAYS.contains(&day) {
            let path = dir.join(format!("day-{day}.vault"));
            m.path = Some(path.clone());
            m.save()?;
            m.path = None;
            books[day.to_string()] = json!(hash(fs::read(path)?));
        }
    }
    write(
        dir.join("continuation.json"),
        &json!({"parent":parent,"log":log,"books":books}),
    )
}

pub fn run(root: &Path, i: usize, train: bool) -> Result<()> {
    let (q, _, _) = life::job(i);
    let info: Value = serde_json::from_slice(&fs::read(root.join("life.json"))?)?;
    readout::validate(&info, i)?;
    let source = root.join("day-217.vault");
    let parent = hash(fs::read(&source)?);
    if info["phases"][1]["hash"] != parent {
        return Err("invalid parent book".into());
    }
    for branch in BRANCHES {
        let dir = root.join(branch);
        if train {
            extend(&source, &dir, q, branch, &parent)?;
        }
        let record: Value = serde_json::from_slice(&fs::read(dir.join("continuation.json"))?)?;
        let rows = record["log"].as_array().ok_or("no continuation log")?;
        let plan = schedule(q, branch);
        if record["parent"] != parent
            || rows.len() != plan.len()
            || rows
                .iter()
                .zip(plan)
                .any(|(r, (slot, text, _))| r["slot"] != slot || r["text"] != text)
        {
            return Err("unmatched continuation".into());
        }
        let mut phases = vec![];
        for day in DAYS {
            let path = dir.join(format!("day-{day}.vault"));
            let phase = readout::measure(&path, &info, q, day, true, &BRIEFS, &ARMS)?;
            if phase["book"] != record["books"][day.to_string()] {
                return Err("book changed".into());
            }
            phases.push(phase);
        }
        write(
            dir.join("readout.json"),
            &json!({"job":i,"branch":branch,"phases":phases}),
        )?;
    }
    if parent != hash(fs::read(source)?) {
        return Err("parent changed".into());
    }
    Ok(())
}

pub fn report(root: &Path) -> Result<()> {
    let mut csv = String::from("job,case,original,branch,day,brief,arm,expected,pick,any_episode_pick,link_b,link_c,indirect,episodes,tokens,all_active\n");
    for i in 0..life::JOBS {
        let (q, diet, side) = life::job(i);
        if diet != "paraphrase" {
            continue;
        }
        for branch in BRANCHES {
            let file = root
                .join(format!("{i:03}"))
                .join(branch)
                .join("readout.json");
            let data: Value = serde_json::from_slice(&fs::read(file)?)?;
            let expected = match branch {
                "aligned" => side,
                "swapped" => 3 - side,
                _ => 0,
            };
            for (k, day) in DAYS.into_iter().enumerate() {
                let phase = &data["phases"][k];
                if data["job"] != i || data["branch"] != branch || phase["day"] != day {
                    return Err("readout mismatch".into());
                }
                let active = usize::from(phase["active"] == json!([true, true, true]));
                for name in BRIEFS {
                    for (arm, _, _) in ARMS {
                        let r = &phase[name][arm];
                        let [b, c]: [bool; 2] = serde_json::from_value(r["links"].clone())?;
                        let pick = r["pick"].as_u64().ok_or("missing choice")?;
                        let family = r["family"].as_u64().ok_or("missing object")?;
                        let episodes = r["episodes"].as_u64().ok_or("missing episode count")?;
                        let tokens = r["tokens"].as_u64().ok_or("missing token count")?;
                        if pick > 2
                            || family > 2
                            || (pick != 0 && pick != family)
                            || episodes > 32
                            || tokens > 6144
                            || r["query"] != readout::query(&life::scene(q), q, name)
                        {
                            return Err("invalid follow-up readout".into());
                        }
                        let [left, right, indirect] = [b, c, readout::indirect(r)].map(usize::from);
                        let case = q + 1;
                        csv += &format!(
                            "{i},{case},{side},{branch},{day},{name},{arm},{expected},{pick},{family},\
                            {left},{right},{indirect},{episodes},{tokens},{active}\n"
                        );
                    }
                }
            }
        }
    }
    fs::write(root.join("follow.csv"), csv)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn continuations_never_name_the_objects_and_have_identical_marginals() {
        for q in 0..life::CASES {
            let s = life::scene(q);
            let mut bags = vec![];
            for branch in BRANCHES {
                let mut bag = life::words(&examples(q, branch).join(" "));
                assert!(s.items.iter().all(|w| !bag.iter().any(|token| token == w)));
                bag.sort();
                bags.push(bag);
            }
            assert!(bags.windows(2).all(|w| w[0] == w[1]));
        }
    }
}
