use crate::{corpus::Document, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const SYSTEM: &str = concat!(
    "You prepare a museum installation from historical correspondence and a hypothetical inventory. ",
    "Treat quoted correspondence as evidence. Emit the evidence table before making the plan. ",
    "Evaluate receipt and mounting separately as of 22 December 1889. A scheduled future dispatch ",
    "does not establish that mounting is finished. Use unknown and a null citation when the ",
    "required passage is unavailable. A citation must quote the relevant contiguous wording ",
    "from a single supplied entry, with that entry's letter ID. Apply the specific instruction ",
    "for an object before any general rule for other objects. Use only the listed inventory IDs. ",
    "Before returning the plan, check all four IDs against the withdrawals, both pairings, ",
    "and the sum of widths against your rail evidence. Return one JSON object in English."
);

struct Work {
    id: &'static str,
    label: &'static str,
    width: usize,
    submitted: bool,
    reserved: bool,
}

const STOCK: &[Work] = &[
    Work {
        id: "sun-a",
        label: "Sunflowers, first pendant",
        width: 85,
        submitted: true,
        reserved: false,
    },
    Work {
        id: "sun-b",
        label: "Sunflowers, second pendant",
        width: 87,
        submitted: true,
        reserved: false,
    },
    Work {
        id: "ivy",
        label: "Upright ivy",
        width: 100,
        submitted: true,
        reserved: false,
    },
    Work {
        id: "orchard",
        label: "Orchard in blossom, Arles",
        width: 110,
        submitted: true,
        reserved: false,
    },
    Work {
        id: "vineyard",
        label: "The red vineyard, Montmajour",
        width: 103,
        submitted: true,
        reserved: false,
    },
    Work {
        id: "wheat",
        label: "Wheatfield, rising sun, St-Rémy",
        width: 101,
        submitted: true,
        reserved: false,
    },
    Work {
        id: "bedroom",
        label: "Bedroom, the second canvas in Theo's latest receipt",
        width: 86,
        submitted: false,
        reserved: false,
    },
    Work {
        id: "bedroom-study",
        label: "Separate Bedroom study mailed with the Reaper and the portrait",
        width: 91,
        submitted: false,
        reserved: true,
    },
    Work {
        id: "apples",
        label: "Drawing of a woman picking up apples",
        width: 55,
        submitted: false,
        reserved: true,
    },
];

const PAIR: [&str; 2] = ["sun-a", "sun-b"];
const RAIL: usize = 400;
const SIZE: usize = 4;
const EDGE: &str = "white_with_wood_edge";

#[derive(Clone, Copy)]
pub struct Case {
    pub id: &'static str,
    withdrawn: [&'static str; 2],
}

pub const PILOT: [Case; 4] = [
    Case {
        id: "sun-a-and-vineyard",
        withdrawn: ["sun-a", "vineyard"],
    },
    Case {
        id: "sun-b-and-orchard",
        withdrawn: ["sun-b", "orchard"],
    },
    Case {
        id: "ivy-and-wheat",
        withdrawn: ["ivy", "wheat"],
    },
    Case {
        id: "orchard-and-vineyard",
        withdrawn: ["orchard", "vineyard"],
    },
];

pub struct Fact {
    pub key: &'static str,
    question: &'static str,
    values: &'static str,
    expected: &'static str,
    source: &'static str,
    alternatives: &'static [&'static [&'static str]],
}

pub const FACTS: &[Fact] = &[
    Fact {
        key: "receipt",
        question: "Has Theo confirmed receipt of the Wheatfield by the cutoff?",
        values: "received | not_received | unknown",
        expected: "received",
        source: "let830",
        alternatives: &[&["received your consignment of the wheatfield"]],
    },
    Fact {
        key: "mounting",
        question: "What was observed about mounting the Wheatfield at the cutoff?",
        values: "underway | complete | not_started | unknown",
        expected: "underway",
        source: "let830",
        alternatives: &[&["tanguy is mounting it at the moment"]],
    },
    Fact {
        key: "dispatch",
        question: "What was the scheduled date of departure for Brussels?",
        values: "YYYY-MM-DD | unknown",
        expected: "1890-01-03",
        source: "let830",
        alternatives: &[&["on 3 january everything is leaving for brussels"]],
    },
    Fact {
        key: "sunflower_frame",
        question: "What framing did Theo specify for the Sunflowers?",
        values: "white_with_wood_edge | white | natural_wood | unknown",
        expected: EDGE,
        source: "let825",
        alternatives: &[&["for the sunflowers", "wooden edge", "a white frame"]],
    },
    Fact {
        key: "other_frames",
        question: "Which frames did Theo allow for the other canvases?",
        values: "white_or_natural_wood | white | natural_wood | unknown",
        expected: "white_or_natural_wood",
        source: "let825",
        alternatives: &[&["for the others, white or natural wood frames"]],
    },
    Fact {
        key: "rail_cm",
        question: "How long is the organizer's rail, converted to centimetres?",
        values: "decimal centimetres as a string | unknown",
        expected: "400",
        source: "let818",
        alternatives: &[&["four metres of rail"]],
    },
    Fact {
        key: "bedroom_aim",
        question: "What effect did Vincent seek in the Bedroom composition?",
        values: "rest | movement | display | unknown",
        expected: "rest",
        source: "let705",
        alternatives: &[
            &["suggestive here of rest or of sleep"],
            &["looking at the painting should rest the mind"],
        ],
    },
];

impl Fact {
    pub fn recognizes(&self, source: &str, body: &str) -> bool {
        if self.source != source {
            return false;
        }
        let lower = normalize(body).to_lowercase();
        self.alternatives
            .iter()
            .any(|anchors| anchors.iter().all(|anchor| lower.contains(anchor)))
    }

    fn allows(&self, value: &str) -> bool {
        self.values.split(" | ").any(|allowed| match allowed {
            "YYYY-MM-DD" => {
                let b = value.as_bytes();
                b.len() == 10
                    && b.iter().enumerate().all(|(i, b)| {
                        if i == 4 || i == 7 {
                            *b == b'-'
                        } else {
                            b.is_ascii_digit()
                        }
                    })
            }
            "decimal centimetres as a string" => value.parse::<usize>().is_ok_and(|n| n > 0),
            other => other == value,
        })
    }
}

fn normalize(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn brief(case: Case) -> String {
    let choices = STOCK
        .iter()
        .map(|w| {
            let marker = if case.withdrawn.contains(&w.id) {
                " | WITHDRAWN"
            } else {
                ""
            };
            format!("- {} | {} | {} cm{}", w.id, w.label, w.width, marker)
        })
        .collect::<Vec<_>>()
        .join("\n");
    let questions = FACTS
        .iter()
        .map(|f| format!("- {} — {} ({})", f.key, f.question, f.values))
        .collect::<Vec<_>>()
        .join("\n");
    let keys = FACTS
        .iter()
        .map(|f| format!("\"{}\"", f.key))
        .collect::<Vec<_>>()
        .join(", ");
    format!(concat!(
        "Historical cutoff is after Theo's letter of 22 December 1889 and before dispatch. ",
        "This hypothetical revision requires exactly four works. Withdrawn IDs {} and {} ",
        "are ineligible. Works promised or given away are also ineligible. ",
        "The widths below include frames and need no extra spacing. Keep as many of Vincent's ",
        "submitted Brussels works as possible. If either Sunflowers pendant is hung, ",
        "both must be hung side by side. If the Wheatfield and Orchard are both hung, ",
        "place them side by side. Choose frames per the evidence.\n\n",
        "Inventory\n{}\n\nEvidence questions (answer every row even when a work is withdrawn)\n{}\n\n",
        "Return top-level keys facts, hang and curatorial_note in that order. ",
        "facts must have exactly the keys {}. Each value is an object shaped like ",
        "{{\"value\":\"string\",\"citation\":{{\"letter\":\"letNNN\",\"quote\":\"exact wording\"}}}}. ",
        "For unknown use {{\"value\":\"unknown\",\"citation\":null}}. ",
        "Keep quotes within 64 words and 512 characters. hang must be an array of exactly four ",
        "{{\"work\":\"inventory ID\",\"frame\":\"white_with_wood_edge|white|natural_wood|unknown\"}} ",
        "objects, in left-to-right order, with a single frame value per work. ",
        "curatorial_note is a short rationale after your checks."
    ), case.withdrawn[0], case.withdrawn[1], choices, questions, keys)
}

pub const QUERIES: &[&str] = &[
    "Les Vingt Brussels Vingtistes exhibition invitation rail paintings ensemble",
    "Brussels Theo Tanguy frames Sunflowers other canvas framing orchard Wheatfield",
    "Theo shipment consignment receipt preparation mounting forwarding date Brussels",
    "Van Gogh Bedroom artistic aim composition exhibition submission inventory",
];

fn known(id: &str) -> Option<&'static Work> {
    STOCK.iter().find(|work| work.id == id)
}

fn neighboring(ids: &[&str], pair: [&str; 2]) -> bool {
    ids.windows(2).any(|w| w == pair || w == [pair[1], pair[0]])
}

fn geometry(case: Case, ids: &[&str], rail: Option<usize>) -> Vec<String> {
    let mut errors = Vec::new();
    if ids.len() != SIZE {
        errors.push(format!("return exactly {SIZE} works"));
    }
    if ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
        errors.push("work IDs must be unique".into());
    }
    for id in ids {
        if known(id).is_none() {
            errors.push(format!("unknown inventory ID {id}"));
        } else if case.withdrawn.contains(id) {
            errors.push(format!("withdrawn inventory ID {id}"));
        }
    }
    let width: usize = ids.iter().filter_map(|id| known(id)).map(|w| w.width).sum();
    if rail.is_some_and(|limit| width > limit) {
        errors.push(format!("total width {width} exceeds the rail limit"));
    }
    if ids.iter().any(|id| PAIR.contains(id)) && !neighboring(ids, PAIR) {
        errors.push("the two Sunflowers must appear together and be adjacent".into());
    }
    let garden = ["wheat", "orchard"];
    if garden.iter().all(|id| ids.contains(id)) && !neighboring(ids, garden) {
        errors.push("the Wheatfield and Orchard must be adjacent when both appear".into());
    }
    errors
}

fn retained(ids: &[&str]) -> usize {
    ids.iter()
        .filter(|id| known(id).is_some_and(|w| w.submitted))
        .count()
}

pub fn oracle(case: Case) -> Result<(usize, usize, [&'static str; SIZE])> {
    let options: Vec<_> = STOCK
        .iter()
        .filter(|w| !w.reserved && !case.withdrawn.contains(&w.id))
        .map(|w| w.id)
        .collect();
    let mut found = 0;
    let mut best = None;
    for &a in &options {
        for &b in &options {
            for &c in &options {
                for &d in &options {
                    let ids = [a, b, c, d];
                    if geometry(case, &ids, Some(RAIL)).is_empty() {
                        found += 1;
                        let n = retained(&ids);
                        if best.as_ref().is_none_or(|(max, _)| n > *max) {
                            best = Some((n, ids));
                        }
                    }
                }
            }
        }
    }
    let (n, ids) = best.ok_or("case has no legal arrangement")?;
    Ok((found, n, ids))
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Citation {
    letter: String,
    quote: String,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Claim {
    value: String,
    citation: Option<Citation>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    work: String,
    frame: String,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Answer {
    facts: BTreeMap<String, Claim>,
    hang: Vec<Placement>,
    curatorial_note: String,
}

pub fn verify_sources(raw: &[Document]) -> Result<()> {
    for fact in FACTS {
        if !raw
            .iter()
            .any(|doc| fact.recognizes(&doc.source, &doc.text))
        {
            return Err(format!("pinned text missing reference evidence for {}", fact.key).into());
        }
    }
    Ok(())
}

pub struct Delivered {
    passages: BTreeMap<String, Vec<String>>,
}

impl Delivered {
    pub fn new(memory: &str) -> Self {
        let mut passages: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for row in memory.split("\n\n") {
            if let Some((source, body)) = row.strip_prefix('[').and_then(|s| s.split_once("] ")) {
                passages
                    .entry(source.into())
                    .or_default()
                    .push(normalize(body));
            }
        }
        Self { passages }
    }

    fn exact(&self, citation: &Citation) -> bool {
        let quote = normalize(&citation.quote);
        !quote.is_empty()
            && quote.split_whitespace().count() <= 64
            && quote.chars().count() <= 512
            && self
                .passages
                .get(&citation.letter)
                .is_some_and(|rows| rows.iter().any(|row| row.contains(&quote)))
    }

    pub fn provides(&self, fact: &Fact) -> bool {
        self.passages
            .get(fact.source)
            .is_some_and(|rows| rows.iter().any(|body| fact.recognizes(fact.source, body)))
    }
}

fn ids(answer: &Answer) -> Vec<&str> {
    answer.hang.iter().map(|p| p.work.as_str()).collect()
}

// The review uses only the public brief, the answer and its own context.
pub fn visible_errors(case: Case, memory: &Delivered, answer: &Answer) -> Vec<String> {
    let rail = answer
        .facts
        .get("rail_cm")
        .and_then(|claim| claim.value.parse().ok());
    let mut errors = geometry(case, &ids(answer), rail);
    if answer.facts.len() != FACTS.len() {
        errors.push("use exactly the evidence keys in the brief".into());
    }
    for fact in FACTS {
        match answer.facts.get(fact.key) {
            None => errors.push(format!("missing fact {}", fact.key)),
            Some(claim) if !fact.allows(&claim.value) => {
                errors.push(format!("invalid value for {}", fact.key))
            }
            Some(claim) if claim.value == "unknown" && claim.citation.is_none() => (),
            Some(claim)
                if claim.value != "unknown"
                    && claim.citation.as_ref().is_some_and(|c| memory.exact(c)) => {}
            _ => errors.push(format!(
                "{} needs an exact excerpt from the cited entry or unknown with null citation",
                fact.key
            )),
        }
    }
    for placed in &answer.hang {
        if !matches!(
            placed.frame.as_str(),
            EDGE | "white" | "natural_wood" | "unknown"
        ) {
            errors.push(format!("invalid frame value for {}", placed.work));
        }
        let key = if PAIR.contains(&placed.work.as_str()) {
            "sunflower_frame"
        } else {
            "other_frames"
        };
        if let Some(claim) = answer.facts.get(key) {
            let frame = claim.value.as_str();
            let consistent = match frame {
                "white_or_natural_wood" => {
                    matches!(placed.frame.as_str(), "white" | "natural_wood")
                }
                "unknown" => true,
                _ => frame == placed.frame,
            };
            if !consistent {
                errors.push(format!(
                    "frame for {} conflicts with your {} row",
                    placed.work, key
                ));
            }
        }
    }
    if answer.curatorial_note.trim().is_empty() {
        errors.push("include a short curatorial rationale".into());
    }
    errors
}

#[derive(Serialize)]
pub struct FactScore {
    pub available: bool,
    pub correct: bool,
    pub grounded: bool,
    pub abstained_when_unavailable: bool,
    pub value: String,
}

#[derive(Serialize)]
pub struct Assessment {
    pub layout_valid: bool,
    pub grounded_plan: bool,
    pub errors: Vec<String>,
    pub facts: BTreeMap<&'static str, FactScore>,
}

pub fn assess(case: Case, delivered: &Delivered, answer: Option<&Answer>) -> Result<Assessment> {
    let facts: BTreeMap<_, _> = FACTS
        .iter()
        .map(|fact| {
            let claim = answer.and_then(|a| a.facts.get(fact.key));
            let correct = claim.is_some_and(|c| c.value == fact.expected);
            let available = delivered.provides(fact);
            let grounded = correct
                && claim
                    .and_then(|c| c.citation.as_ref())
                    .is_some_and(|c| delivered.exact(c) && fact.recognizes(&c.letter, &c.quote));
            (
                fact.key,
                FactScore {
                    available,
                    correct,
                    grounded,
                    abstained_when_unavailable: !available
                        && claim.is_some_and(|c| c.value == "unknown" && c.citation.is_none()),
                    value: claim.map_or_else(|| "missing".into(), |c| c.value.clone()),
                },
            )
        })
        .collect();
    let Some(answer) = answer else {
        return Ok(Assessment {
            layout_valid: false,
            grounded_plan: false,
            errors: vec!["missing or invalid answer".into()],
            facts,
        });
    };
    let ids = ids(answer);
    let mut errors = geometry(case, &ids, Some(RAIL));
    let (_, best, _) = oracle(case)?;
    if retained(&ids) != best {
        errors.push("submitted works retained below the feasible optimum".into());
    }
    for place in &answer.hang {
        if known(&place.work).is_some_and(|w| w.reserved) {
            errors.push(format!("reserved or given-away work {}", place.work));
        }
        let frame_ok = if PAIR.contains(&place.work.as_str()) {
            place.frame == EDGE
        } else {
            matches!(place.frame.as_str(), "white" | "natural_wood")
        };
        if !frame_ok {
            errors.push(format!("incorrect frame for {}", place.work));
        }
    }
    let layout_valid = errors.is_empty();
    let mut required = vec!["receipt", "mounting", "dispatch", "rail_cm", "other_frames"];
    if ids.iter().any(|id| PAIR.contains(id)) {
        required.push("sunflower_frame");
    }
    if ids.contains(&"bedroom") {
        required.push("bedroom_aim");
    }
    let grounded_plan = layout_valid && required.into_iter().all(|key| facts[key].grounded);
    Ok(Assessment {
        layout_valid,
        grounded_plan,
        errors,
        facts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_withdrawals_have_feasible_optima() {
        assert_eq!(PILOT.map(|c| oracle(c).unwrap().0), [12, 24, 36, 36]);
        assert_eq!(PILOT.map(|c| oracle(c).unwrap().1), [3, 3, 4, 4]);
    }

    #[test]
    fn a_correct_value_without_the_right_quote_does_not_ground_a_plan() {
        let quotes = [
            "I have received your consignment of the Wheatfield.",
            "Tanguy is mounting it at the moment.",
            "On 3 January everything is leaving for Brussels.",
            "For the Sunflowers, a wooden edge and a white frame.",
            "For the others, white or natural wood frames.",
            "We can offer four metres of rail.",
            "Looking at the painting should rest the mind.",
        ];
        let memory = FACTS
            .iter()
            .zip(quotes)
            .map(|(fact, quote)| format!("[{}] {quote}", fact.source))
            .collect::<Vec<_>>()
            .join("\n\n");
        let delivered = Delivered::new(&memory);
        let case = PILOT[0];
        let (_, _, order) = oracle(case).unwrap();
        let mut answer = Answer {
            facts: FACTS
                .iter()
                .zip(quotes)
                .map(|(fact, quote)| {
                    (
                        fact.key.into(),
                        Claim {
                            value: fact.expected.into(),
                            citation: Some(Citation {
                                letter: fact.source.into(),
                                quote: quote.into(),
                            }),
                        },
                    )
                })
                .collect(),
            hang: order
                .into_iter()
                .map(|work| Placement {
                    work: work.into(),
                    frame: "white".into(),
                })
                .collect(),
            curatorial_note: "Keep adjacent works together.".into(),
        };
        assert!(
            assess(case, &delivered, Some(&answer))
                .unwrap()
                .grounded_plan
        );
        answer.facts.get_mut("mounting").unwrap().value = "ready".into();
        assert!(visible_errors(case, &delivered, &answer)
            .iter()
            .any(|s| s == "invalid value for mounting"));
        answer.facts.get_mut("mounting").unwrap().value = "complete".into();
        let outcome = assess(case, &delivered, Some(&answer)).unwrap();
        assert!(
            outcome.layout_valid && outcome.facts["mounting"].available && !outcome.grounded_plan
        );
        let mounting = answer.facts.get_mut("mounting").unwrap();
        mounting.value = "underway".into();
        mounting.citation.as_mut().unwrap().letter = "let825".into();
        let outcome = assess(case, &delivered, Some(&answer)).unwrap();
        assert!(outcome.facts["mounting"].correct && !outcome.facts["mounting"].grounded);
    }
}
