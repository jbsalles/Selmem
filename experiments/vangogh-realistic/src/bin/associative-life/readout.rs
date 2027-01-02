use super::*;
use selmem::{CreativeOperation, MemoryContextOptions};
use std::collections::BTreeMap;
use std::io::Write;

// New commissions. Keep every abstention as a miss. No feedback after day 196.
const PROBES: [&str; 4] = [
    "Design a repeat image about a missing ticket and a different route.",
    "Make a sign about the cost of a borrowed book and a promise.",
    "Invent a single print about a change in the delivery order.",
    "Design a drawing from the evidence of a mistake and a lost photograph.",
];

// Controlled direct effect on the same book, including identical source IDs,
// trial counts, fatigue, incubation history, observation texts and pair feedback.
fn neutral_header(line: &str, m: &SelectiveMemory) -> Result<String> {
    let mut fields: Vec<_> = line.split_whitespace().collect();
    if !line.starts_with("creative-dynamics v3 ") || fields.len() < 125 {
        return Err("unexpected dynamics header".into());
    }
    for (i, op) in CreativeOperation::ALL.into_iter().enumerate() {
        let p = m.creative_preference(op);
        let k = 13 + 9 * 9 + 3 * i;
        if fields[k].parse::<u32>()? != p.attempts
            || fields[k + 1].parse::<u32>()? != p.successes
            || fields[k + 2].parse::<f32>()? != p.expected_reward
        {
            return Err("preference layout mismatch".into());
        }
        fields[k + 2] = "0";
    }
    Ok(fields.join(" "))
}
fn neutral(dir: &Path, raw: &str, m: &SelectiveMemory) -> Result<SelectiveMemory> {
    // Only the scalar preferences are reset, not the history or its counters.
    let mut lines = raw.lines().filter(|l| l.starts_with("creative-dynamics "));
    let header = lines.next().ok_or("missing dynamics")?;
    if lines.next().is_some() {
        return Err("ambiguous dynamics".into());
    }
    let body = raw.replacen(header, &neutral_header(header, m)?, 1);
    let n = load_copy(dir, &body)?;
    if m.creative_stats() != n.creative_stats() || m.clock.now() != n.clock.now() {
        return Err("unmatched control".into());
    }
    for op in CreativeOperation::ALL {
        let mut p = m.creative_preference(op);
        p.expected_reward = 0.;
        if n.creative_preference(op) != p {
            return Err("failed to neutralize reward".into());
        }
    }
    Ok(n)
}
fn load_copy(dir: &Path, body: &str) -> Result<SelectiveMemory> {
    let path = dir.join(format!("neutral-{}.vault", std::process::id()));
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&path)?;
    let out = f.write_all(body.as_bytes()).and_then(|_| {
        SelectiveMemory::open(&path, EntityProfile::new("Studio")).map_err(std::io::Error::other)
    });
    drop(f);
    fs::remove_file(path)?;
    let mut n = out?;
    n.path = None;
    Ok(n)
}

// Compare complete source sentences in the delivered narratives and workspace.
// A link must identify the two numbered notes, in either order.
fn linked(ws: &str, notes: [&str; 2]) -> bool {
    let mut index = BTreeMap::new();
    for line in ws.lines() {
        if let Some((head, body)) = line.strip_prefix('[').and_then(|s| s.split_once("] ")) {
            if let Some(key) = head.split_whitespace().next() {
                index.insert(key, body);
            }
        }
    }
    ws.lines()
        .filter_map(|s| s.strip_prefix("Imagined link (not evidence): "))
        .any(|l| {
            let Some((a, b)) = l.split_once(" + ") else {
                return false;
            };
            let text = |s: &str| {
                s.strip_prefix('[')
                    .and_then(|s| s.split_once(']'))
                    .and_then(|(k, _)| index.get(k))
                    .copied()
                    .unwrap_or("")
            };
            text(a) != text(b)
                && [0, 1]
                    .iter()
                    .any(|&i| text(a).contains(notes[i]) && text(b).contains(notes[1 - i]))
        })
}
fn pilot(m: &mut SelectiveMemory, query: &str, notes: [&str; 2]) -> Result<Value> {
    m.set_memory_context_options(MemoryContextOptions {
        max_episodes: 32,
        episode_words: 100,
        words: 8000,
        token_budget: Some(BUDGET),
        token_counter: tokens,
        ..Default::default()
    })?;
    let draft = m.open_mouth_readonly(query);
    let ctx = draft.memory_reply().filtered_context();
    let text = ctx.to_json();
    let ws = ctx
        .creative_workspace
        .as_ref()
        .map_or("", |w| w.text.as_str());
    let workspace = notes.map(|n| ws.contains(n));
    let visible =
        notes.map(|n| ws.contains(n) || ctx.episodes.iter().any(|e| e.narrative.contains(n)));
    let out = json!({"visible":visible,"workspace":workspace,"link":linked(ws,notes),"tokens":tokens(&text),"episodes":ctx.episodes.len(),"hash":hash(&text),"intent":draft.creative_intent.as_ref().map(|x|format!("{:?}",x.hypothesis().operation)),"nonzero_pair_feedback":draft.dump.associative_potential.values().filter(|p|p.feedback!=0.).count(),"workspace_text":ws});
    m.cancel_mouth(&draft);
    if tokens(&text) > BUDGET || ctx.episodes.len() > 32 {
        return Err("budget exceeded".into());
    }
    Ok(out)
}

pub(super) fn evaluate(
    m: &mut SelectiveMemory,
    query: &str,
    notes: [&str; 2],
    dense: bool,
    practice: &[Value],
    audit: bool,
) -> Result<Value> {
    let before = m.creative_stats();
    let mut probes = vec![];
    for q in PROBES {
        let (_, mut p) = workshop::choose(m, q, dense, audit);
        p["seen_pair"] = json!(
            p["sources"].is_array()
                && practice.iter().any(|v| v["sources"] == p["sources"]
                    || (v["sources"][0] == p["sources"][1] && v["sources"][1] == p["sources"][0]))
        );
        probes.push(p);
    }
    let transfer = pilot(m, query, notes)?;
    if m.creative_stats() != before {
        return Err("readout changed learning state".into());
    }
    let mut prefs = BTreeMap::new();
    for op in CreativeOperation::ALL {
        let p = m.creative_preference(op);
        if p.attempts > 0 {
            prefs.insert(
                format!("{op:?}"),
                json!([p.attempts, p.successes, p.expected_reward]),
            );
        }
    }
    Ok(json!({"probes":probes,"pilot":transfer,"preferences":prefs}))
}
pub fn score(dir: &Path, i: usize) -> Result<Value> {
    let (q, h, dense) = job(i);
    let row = &diary::cases()[q];
    let notes = diary::pair(row, h);
    let mut run: Value = serde_json::from_slice(&fs::read(dir.join("run.json"))?)?;
    let practice = run["practice"]
        .as_array()
        .ok_or("missing practice")?
        .clone();
    let credits = practice.iter().filter(|t| t["credited"] == true).count();
    if run["case"] != q + 1
        || run["life"] != h.to_string()
        || run["dense"] != dense
        || practice.len() != 28
        || !practice
            .iter()
            .enumerate()
            .all(|(k, t)| t["day"] == 7 * (k + 1))
    {
        return Err("unmatched run".into());
    }
    for (stage, day) in [210, 217].into_iter().enumerate() {
        let phase = &mut run["phases"][stage];
        if phase["day"] != day {
            return Err("missing phase".into());
        }
        let revised = format!("{} {}", row[0], row[1]);
        let query = if day == 210 { row[0] } else { &revised };
        for (j, arm) in ["learner", "witness"].into_iter().enumerate() {
            let path = dir.join(format!("{arm}-{day}.vault"));
            let raw = fs::read_to_string(&path)?;
            if phase["books"][j]["hash"] != hash(&raw) {
                return Err("changed snapshot".into());
            }
            let mut m = SelectiveMemory::open(&path, EntityProfile::new("Studio"))?;
            if m.creative_stats().trials != if j == 0 { credits } else { 0 } {
                return Err("incorrect trial count".into());
            }
            if j == 0 {
                let mut n = neutral(dir, &raw, &m)?;
                phase["neutral"] = evaluate(&mut n, query, notes, dense, &practice, false)?;
            }
            phase[arm] = evaluate(&mut m, query, notes, dense, &practice, false)?;
        }
    }
    Ok(run)
}

#[cfg(test)]
mod tests {
    #[test]
    fn pair_cut_preserves_source_pair_and_birth() -> Result<()> {
        let line = "creative-hypothesis a,b 2 3 4 0.1 0.2 0.3 0.4 800 6 3 201\n";
        let (body, n) = without_pairs(line)?;
        assert_eq!(n, 1);
        assert_eq!(
            body,
            "creative-hypothesis a,b 2 3 4 0.1 0.2 0.3 0.4 800 0 0 201\n"
        );
        assert_eq!(without_pairs(&body)?, (body, 0));
        assert!(without_pairs("creative-hypothesis a,b 0 0").is_err());
        Ok(())
    }
    use super::*;
    #[test]
    fn requires_both_numbered_notes() {
        let s="[9] Blue ink.\n[2 linked to 1] Old map.\n[1] Lamp.\nImagined link (not evidence): [2] x + [9] y.";
        assert!(linked(s, ["Blue ink.", "Old map."]));
        assert!(!linked(s, ["Lamp.", "Old map."]));
        assert!(!linked(s, ["Blue ink.", "Old map. New line."]));
    }
    #[test]
    fn no_training_prompt_is_a_probe() {
        assert!(PROBES.iter().all(|q| !workshop::PRACTICE.contains(q)));
    }
}

// Additional direct intervention. Removing pair counters also removes the
// curiosity discount for repeated use. The global operation preferences stay.
fn without_pairs(raw: &str) -> Result<(String, usize)> {
    let mut body = String::with_capacity(raw.len());
    let mut cleared = 0;
    for line in raw.split_inclusive('\n') {
        if !line.starts_with("creative-hypothesis ") {
            body.push_str(line);
            continue;
        }
        let mut fields: Vec<_> = line.split_whitespace().collect();
        if fields.len() != 13 {
            return Err("unexpected hypothesis layout".into());
        }
        let uses = fields[10].parse::<u32>()?;
        let wins = fields[11].parse::<u32>()?;
        if wins > uses {
            return Err("invalid hypothesis outcomes".into());
        }
        if uses == 0 {
            body.push_str(line);
            continue;
        }
        cleared += 1;
        fields[10] = "0";
        fields[11] = "0";
        body.push_str(&fields.join(" "));
        body.push('\n');
    }
    Ok((body, cleared))
}
pub fn pairs(dir: &Path, i: usize) -> Result<Value> {
    let (q, h, _) = job(i);
    let row = &diary::cases()[q];
    let notes = diary::pair(row, h);
    let run: Value = serde_json::from_slice(&fs::read(dir.join("run.json"))?)?;
    let mut out = vec![];
    for (stage, day) in [210, 217].into_iter().enumerate() {
        let path = dir.join(format!("learner-{day}.vault"));
        let raw = fs::read_to_string(&path)?;
        let digest = hash(&raw);
        if run["phases"][stage]["books"][0]["hash"] != digest {
            return Err("changed book".into());
        }
        let (body, cleared) = without_pairs(&raw)?;
        let mut cut = load_copy(dir, &body)?;
        let original = SelectiveMemory::open(&path, EntityProfile::new("Studio"))?;
        if original.creative_stats() != cut.creative_stats()
            || original.clock.now() != cut.clock.now()
            || CreativeOperation::ALL
                .iter()
                .any(|&op| original.creative_preference(op) != cut.creative_preference(op))
        {
            return Err("unmatched pair intervention".into());
        }
        let revised = format!("{} {}", row[0], row[1]);
        let query = if day == 210 { row[0] } else { &revised };
        let p = pilot(&mut cut, query, notes)?;
        if p["nonzero_pair_feedback"] != 0 {
            return Err("pair credit survived".into());
        }
        out.push(json!({"day":day,"book":digest,"cleared":cleared,"pilot":p}));
    }
    Ok(json!(out))
}
