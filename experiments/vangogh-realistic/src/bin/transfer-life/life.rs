//! Only this generator knows the design. The memory receives a text, opaque
//! sequential ID and the ordinary diary salience schedule.
use super::*;
#[allow(dead_code)]
#[path = "../creative-transfer/diary.rs"]
pub(super) mod diary;

pub const CASES: usize = 12;
pub const CELLS: [(&str, usize); 9] = [
    ("varied", 1),
    ("varied", 2),
    ("repeated", 1),
    ("repeated", 2),
    ("paraphrase", 1),
    ("paraphrase", 2),
    ("quiet", 1),
    ("quiet", 2),
    ("balanced", 0),
];
pub const JOBS: usize = CASES * CELLS.len();
pub const DAYS: [usize; 2] = [210, 217];
pub struct Scene {
    pub items: [&'static str; 3],
    pub brief: &'static str,
    pub notes: [&'static str; 3],
    pub(super) effects: [&'static str; 4],
}
pub fn scene(i: usize) -> Scene {
    let rows: Vec<_> = include_str!("scenes.txt")
        .trim()
        .split("\n\n")
        .nth(i)
        .unwrap()
        .lines()
        .collect();
    assert_eq!(rows.len(), 6);
    Scene {
        items: rows[0].split('|').collect::<Vec<_>>().try_into().unwrap(),
        brief: rows[1],
        notes: rows[2..5].try_into().unwrap(),
        effects: rows[5].split('|').collect::<Vec<_>>().try_into().unwrap(),
    }
}
pub fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphabetic())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}
pub fn job(i: usize) -> (usize, &'static str, usize) {
    let (diet, side) = CELLS[i % CELLS.len()];
    (i / CELLS.len(), diet, side)
}
// Left clauses remain fixed across twins. The two alternatives exchange
// their right clauses within each round, including one contrary observation.
const SETTINGS: [[&str; 6]; 3] = [
    [
        "conservatory",
        "wind tunnel",
        "school workshop",
        "tram shed",
        "design fair",
        "attic",
    ],
    [
        "harbour",
        "ceramics studio",
        "science club",
        "market",
        "basement",
        "aviary",
    ],
    [
        "mill",
        "exhibition",
        "boat house",
        "outdoor class",
        "repair shop",
        "courtyard",
    ],
];
fn trial(s: &Scene, q: usize, diet: &str, side: usize, r: usize, k: usize) -> String {
    let name = s.items[r];
    if k == 6 {
        return format!(
            "When the damaged {name} jammed, nothing happened. I marked this trial as a failure."
        );
    }
    let round = if diet == "repeated" { 0 } else { k };
    let site = SETTINGS[r][round];
    let exception = (q + 2) % 6;
    let same = if side == 0 && r != 0 {
        (k + q) % 2 == r - 1
    } else {
        (r == 0 || r == side) != (k == exception)
    };
    let effect = if !same {
        s.effects[3]
    } else if r == 0 {
        s.effects[0]
    } else if diet == "paraphrase" {
        s.effects[2]
    } else {
        s.effects[1]
    };
    match round % 3 {
        0 => format!("When I tested the {name} at the {site}, {effect}."),
        1 => format!(
            "{} after the {name} moved inside the {site}.",
            capitalize(effect)
        ),
        _ => format!("When the {site} crew adjusted the {name}, {effect}."),
    }
}
fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    chars.next().unwrap().to_uppercase().collect::<String>() + chars.as_str()
}
#[derive(Clone)]
pub struct Event {
    pub slot: usize,
    pub text: String,
    pub role: Option<usize>,
    pub probe: bool,
}
pub fn stream(q: usize, diet: &str, side: usize) -> Vec<Event> {
    let s = scene(q);
    let mut focus = BTreeMap::new();
    for r in 0..3 {
        for k in 0..7 {
            let day = 9 + 21 * k + 5 * ((r + k + q) % 3);
            focus.insert(day * 5 - 1, (r, false, trial(&s, q, diet, side, r, k)));
        }
        let day = 161 + 7 * ((r + q) % 3);
        focus.insert(day * 5 - 1, (r, true, s.notes[r].to_owned()));
    }
    assert_eq!(focus.len(), 24);
    let mut out = Vec::new();
    for slot in 0..217 * 5 {
        if let Some((r, probe, text)) = focus.remove(&slot) {
            out.push(Event {
                slot,
                text,
                role: Some(r),
                probe,
            });
        } else if diet != "quiet" || slot % 28 == 0 {
            out.push(Event {
                slot,
                text: diary::event(q, slot, None),
                role: None,
                probe: false,
            });
        }
    }
    out
}
pub fn bag(events: &[Event]) -> Vec<String> {
    let mut words = events
        .iter()
        .flat_map(|e| words(&e.text))
        .collect::<Vec<_>>();
    words.sort_unstable();
    words
}
pub fn train(dir: &Path, i: usize) -> Result<()> {
    let (q, diet, side) = job(i);
    let events = stream(q, diet, side);
    let mut profile = EntityProfile::new("Studio");
    profile.max_recall = 32;
    let mut m = SelectiveMemory::new(profile).with_seed(8400 + q as u32);
    m.clock.origin_real = 4_000_000_000;
    let mut feed = events.iter().peekable();
    let mut log = Vec::new();
    let mut phases = Vec::new();
    let mut n = 0;
    for day in 1..=217 {
        while let Some(e) = feed.next_if(|e| e.slot < day * 5) {
            let id = format!("visit-{}", e.slot);
            let mut input = EncodeInput::observed(&e.text, &id);
            input.source = "diary";
            // All workshop experiences, including failures and both rivals,
            // are salient. No use of success, target identity or future brief.
            if e.role.is_some() || e.slot % 7 == 0 || e.slot % 31 == 0 {
                input.self_relevance = 0.85;
                input.arousal = 0.7;
                input.permanence = 0.9;
            }
            n += tokens(&e.text);
            let decision = m.live_with(input);
            log.push(json!({"id":id,"day":day,"text":e.text,"role":e.role,"probe":e.probe,"kept":decision.kept,"trace":decision.trace_id}));
        }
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
            phases.push(
                json!({"day":day,"tokens":n,"hash":hash(fs::read(path)?),"events":log.len()}),
            );
        }
    }
    let record = json!({"job":i,"case":q+1,"diet":diet,"side":side,"phases":phases,"log":log,"words":hash(bag(&events).join(" "))});
    write(dir.join("life.json"), &record)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    fn content(s: &str) -> BTreeSet<String> {
        words(s)
            .into_iter()
            .filter(|w| w.len() >= 4 && w != "when")
            .collect()
    }
    #[test]
    fn held_out_and_disjoint() {
        assert_eq!(
            include_str!("scenes.txt").trim().split("\n\n").count(),
            CASES
        );
        for q in 0..CASES {
            let s = scene(q);
            let terms = s.notes.map(content);
            assert!(terms[0].is_disjoint(&terms[1]) && terms[0].is_disjoint(&terms[2]));
            let prompt = content(s.brief);
            assert!(prompt.intersection(&terms[0]).count() >= 2);
            for r in 1..=2 {
                assert!(!prompt.contains(s.items[r]));
                assert!(content(&readout::query(&s, q, "cued")).contains(s.items[r]));
            }
            assert_eq!(
                content(s.effects[0])
                    .intersection(&content(s.effects[1]))
                    .count(),
                1
            );
            assert!(content(s.effects[0]).is_disjoint(&content(s.effects[2])));
            for (diet, side) in CELLS {
                let stream = stream(q, diet, side);
                assert!(stream.iter().all(|e| !e.text.contains(s.brief)));
                assert_eq!(stream.iter().filter(|e| e.probe).count(), 3);
                let last = stream
                    .iter()
                    .filter(|e| e.role.is_some() && !e.probe)
                    .map(|e| e.slot)
                    .max()
                    .unwrap();
                for e in stream.iter().filter(|e| e.probe) {
                    assert!(e.slot > last && e.slot < 210 * 5);
                    assert_eq!(stream.iter().filter(|x| x.text == e.text).count(), 1);
                }
            }
        }
    }
    #[test]
    fn twin_timelines_and_outcome_marginals_match() {
        for q in 0..CASES {
            for diet in ["varied", "quiet", "paraphrase", "repeated"] {
                let a = stream(q, diet, 1);
                let b = stream(q, diet, 2);
                assert_eq!(a.len(), b.len());
                let mut changed = 0;
                for (u, v) in a.iter().zip(&b) {
                    assert_eq!((u.slot, u.role, u.probe), (v.slot, v.role, v.probe));
                    if u.text != v.text {
                        assert!(matches!(u.role, Some(1 | 2)) && !u.probe);
                        changed += 1;
                    }
                }
                assert_eq!(changed, 12);
                let focus = |v: Vec<Event>| {
                    bag(&v
                        .into_iter()
                        .filter(|e| e.role.is_some())
                        .collect::<Vec<_>>())
                };
                assert_eq!(focus(a), focus(b));
            }
        }
    }
    #[test]
    fn varied_and_quiet_have_identical_workshop_histories() {
        for q in 0..CASES {
            for side in [1, 2] {
                let focus = |d| {
                    stream(q, d, side)
                        .into_iter()
                        .filter(|e| e.role.is_some())
                        .map(|e| (e.slot, e.text))
                        .collect::<Vec<_>>()
                };
                assert_eq!(focus("varied"), focus("quiet"));
            }
            let s = scene(q);
            for r in [1, 2] {
                assert_eq!(
                    (0..6)
                        .filter(|&k| trial(&s, q, "balanced", 0, r, k)
                            .to_lowercase()
                            .contains(s.effects[1]))
                        .count(),
                    3
                );
            }
        }
    }
}
