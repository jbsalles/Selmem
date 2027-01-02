//! Measure only after the actual public creative recall. Role, target, slot,
//! trial outcome and bag digest are never passed to the ranker.
use super::*;
use selmem::{MemoryContextOptions, NarrativeSearch};
const BUDGET: usize = 6144;
pub const ARMS: [(&str, NarrativeSearch); 5] = [
    ("baseline", NarrativeSearch::Off),
    ("syntax", NarrativeSearch::Syntax),
    ("learned", NarrativeSearch::Learned),
    ("rotated", NarrativeSearch::Rotated),
    ("shared", NarrativeSearch::SharedOnly),
];

pub const BRIEFS: [&str; 4] = ["open", "cued", "reversed", "tags"];
pub fn query(s: &life::Scene, q: usize, mode: &str) -> String {
    if mode == "open" {
        return s.brief.into();
    }
    let q = q + usize::from(mode == "reversed");
    let materials = [1, 2].map(|r| {
        s.notes[r]
            .split_whitespace()
            .skip(1)
            .take(if mode == "tags" { 1 } else { 2 })
            .collect::<Vec<_>>()
            .join(" ")
    });
    if mode == "tags" {
        return format!(
            "{} Details in my notes include {} and {}.",
            s.brief,
            materials[q % 2],
            materials[1 - q % 2]
        );
    }
    format!(
        "{} Available materials include {} and {}.",
        s.brief,
        materials[q % 2],
        materials[1 - q % 2]
    )
}
pub fn validate(info: &Value, i: usize) -> Result<()> {
    let (q, diet, side) = life::job(i);
    if info["case"] != q + 1 || info["diet"] != diet || info["side"] != side || info["job"] != i {
        return Err("wrong training log".into());
    }
    let events = life::stream(q, diet, side);
    let log = info["log"].as_array().ok_or("missing events")?;
    if events.len() != log.len() || info["words"] != hash(life::bag(&events).join(" ")) {
        return Err("unexpected training bag".into());
    }
    for (e, row) in events.iter().zip(log) {
        if row["text"] != e.text
            || row["id"] != format!("visit-{}", e.slot)
            || row["day"] != e.slot / 5 + 1
            || row["role"] != json!(e.role)
            || row["probe"] != e.probe
        {
            return Err("unexpected episode".into());
        }
    }
    Ok(())
}
fn classify(pair: Option<&[String; 2]>, ids: &[Vec<String>; 3]) -> usize {
    let Some(pair) = pair else {
        return 0;
    };
    if !pair.iter().any(|id| ids[0].contains(id)) {
        return 0;
    }
    (1..=2)
        .find(|&r| pair.iter().any(|id| ids[r].contains(id)))
        .unwrap_or(0)
}
fn links(ws: &str, notes: [&str; 3]) -> [bool; 2] {
    let mut index = BTreeMap::new();
    for line in ws.lines() {
        if let Some((head, body)) = line.strip_prefix('[').and_then(|s| s.split_once("] ")) {
            if let Some(key) = head.split_whitespace().next() {
                index.insert(key, body);
            }
        }
    }
    let source = |text: &str| {
        text.strip_prefix('[')
            .and_then(|s| s.split_once(']'))
            .and_then(|(k, _)| index.get(k))
            .copied()
            .unwrap_or("")
    };
    let mut found = [false; 2];
    for line in ws
        .lines()
        .filter_map(|s| s.strip_prefix("Imagined link (not evidence): "))
    {
        if let Some((a, b)) = line.split_once(" + ") {
            let text = [source(a), source(b)];
            for r in 1..=2 {
                found[r - 1] |= text[0] != text[1]
                    && (0..2).any(|k| text[k].contains(notes[0]) && text[1 - k].contains(notes[r]));
            }
        }
    }
    found
}
fn evaluate(
    m: &mut SelectiveMemory,
    s: &life::Scene,
    query: &str,
    ids: &[Vec<String>; 3],
    all: &[Vec<String>; 3],
) -> Result<Value> {
    let before = m.creative_stats();
    let draft = m.open_mouth_readonly(query);
    let ctx = draft.memory_reply().filtered_context();
    let ws = ctx
        .creative_workspace
        .as_ref()
        .map_or("", |w| w.text.as_str());
    let text = ctx.to_json();
    let n = tokens(&text);
    let selected = ctx.creative_pair.as_ref();
    let pick = classify(selected, ids);
    let family = classify(selected, all);
    let visible = s
        .notes
        .map(|note| ws.contains(note) || ctx.episodes.iter().any(|e| e.narrative.contains(note)));
    let in_ws = s.notes.map(|note| ws.contains(note));
    // Opportunity proxy for the 256-row nomination gate. Other evidence,
    // access, score, independence and budget gates can still remove a row.
    let mut rank = [None; 3];
    for (k, row) in draft
        .dump
        .candidates
        .iter()
        .filter(|r| r.is_eligible() || r.anchor == 0.)
        .enumerate()
    {
        for r in 0..3 {
            if ids[r].contains(&row.trace_id) && rank[r].is_none() {
                rank[r] = Some(k + 1);
            }
        }
    }
    let linked = links(ws, s.notes);
    let shared = ws.lines().any(|l| {
        l.starts_with("Imagined link (not evidence): ")
            && l.contains("Could the two processes lead to a similar result")
    });
    let v = json!({"query":query,"pick":pick,"family":family,"pair":selected,"rank":rank,"visible":visible,"in_workspace":in_ws,"links":linked,"shared":shared,"tokens":n,"episodes":ctx.episodes.len(),"hash":hash(text),"workspace":ws});
    m.cancel_mouth(&draft);
    if n > BUDGET || ctx.episodes.len() > 32 || before != m.creative_stats() {
        return Err("readout changed learning stats or exceeded budget".into());
    }
    Ok(v)
}
pub fn indirect(r: &Value) -> bool {
    r["workspace"].as_str().is_some_and(|s| {
        s.lines().any(|line| {
            line.starts_with("Imagined link (not evidence): ")
                && line.contains("Could different outcomes play the same role")
        })
    })
}

pub fn measure(
    path: &Path,
    info: &Value,
    q: usize,
    day: usize,
    propagate: bool,
    briefs: &[&str],
    arms: &[(&str, NarrativeSearch, bool)],
) -> Result<Value> {
    let digest = hash(fs::read(path)?);
    let scene = life::scene(q);
    let mut m = SelectiveMemory::open(path, EntityProfile::new("Studio"))?;
    m.set_associative_search(true, true)?;
    m.set_associative_propagation(propagate)?;
    m.set_memory_context_options(MemoryContextOptions {
        max_episodes: 32,
        episode_words: 100,
        words: 8000,
        token_budget: Some(BUDGET),
        token_counter: tokens,
        ..Default::default()
    })?;
    let mut all: [Vec<String>; 3] = Default::default();
    let mut ids: [Vec<String>; 3] = Default::default();
    let mut active = [false; 3];
    let mut kept = [false; 3];
    for row in info["log"].as_array().unwrap() {
        let Some(r) = row["role"].as_u64().map(|n| n as usize) else {
            continue;
        };
        let probe = row["probe"] == true;
        if probe {
            kept[r] = row["kept"] == true;
        }
        for t in m
            .store
            .traces
            .values()
            .filter(|t| t.observation_id.as_deref() == row["id"].as_str())
        {
            all[r].push(t.id.clone());
            if probe {
                ids[r].push(t.id.clone());
                active[r] |=
                    t.status == selmem::TraceStatus::Active && !t.suppressed && !t.personal.retired;
            }
        }
    }
    let mut phase = json!({"day":day,"book":digest,"kept":kept,"active":active});
    for &name in briefs {
        let prompt = query(&scene, q, name);
        for &(arm, mode, enabled) in arms {
            m.set_narrative_search(mode)?;
            m.set_functional_equivalence(enabled)?;
            phase[name][arm] = evaluate(&mut m, &scene, &prompt, &ids, &all)?;
        }
    }
    Ok(phase)
}
pub fn run(dir: &Path, i: usize, propagate: bool, equivalence: bool) -> Result<()> {
    let (q, _, _) = life::job(i);
    let info: Value = serde_json::from_slice(&fs::read(dir.join("life.json"))?)?;
    validate(&info, i)?;
    let mut phases = vec![];
    for (k, day) in life::DAYS.into_iter().enumerate() {
        let path = dir.join(format!("day-{day}.vault"));
        let arms = ARMS.map(|(name, mode)| (name, mode, equivalence));
        let phase = measure(&path, &info, q, day, propagate, &BRIEFS, &arms)?;
        if info["phases"][k]["hash"] != phase["book"] || info["phases"][k]["day"] != day {
            return Err("checkpoint mismatch".into());
        }
        phases.push(phase);
    }
    let mut result = json!({"job":i,"phases":phases});
    if propagate {
        result["propagation"] = json!(true);
    }
    if equivalence {
        result["equivalence"] = json!(true);
    }
    write(dir.join("readout.json"), &result)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn score_the_anchor_in_either_order() {
        let ids = [vec!["a".into()], vec!["b".into()], vec!["c".into()]];
        assert_eq!(classify(Some(&["c".into(), "a".into()]), &ids), 2);
        assert_eq!(classify(Some(&["c".into(), "b".into()]), &ids), 0);
        let text="[1] One.\n[2] Two.\n[3] Three.\nImagined link (not evidence): [2] guessed + [1] guessed.";
        assert_eq!(links(text, ["One.", "Two.", "Three."]), [true, false]);
    }
}
