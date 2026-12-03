use crate::{corpus::Edition, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const RAIL_CM: usize = 400;
const DISPATCH: &str = "1890-01-03";
const TARGET_COUNT: usize = 4;
pub const TARGET_LETTER: &str = "let830";
pub const PLACEBO_LETTER: &str = "let815";

struct Work {
    id: &'static str,
    label: &'static str,
    cm: usize,
    submitted: bool,
    available: bool,
}

const STOCK: [Work; 9] = [
    Work {
        id: "sun-a",
        label: "Sunflowers, first pendant",
        cm: 85,
        submitted: true,
        available: true,
    },
    Work {
        id: "sun-b",
        label: "Sunflowers, second pendant",
        cm: 87,
        submitted: true,
        available: true,
    },
    Work {
        id: "ivy",
        label: "Upright ivy",
        cm: 100,
        submitted: true,
        available: true,
    },
    Work {
        id: "orchard",
        label: "Orchard in blossom, Arles",
        cm: 110,
        submitted: true,
        available: true,
    },
    Work {
        id: "vineyard",
        label: "The red vineyard, Montmajour",
        cm: 103,
        submitted: true,
        available: true,
    },
    Work {
        id: "wheat",
        label: "Wheatfield, rising sun, St-Rémy",
        cm: 101,
        submitted: true,
        available: true,
    },
    Work {
        id: "bedroom",
        label: "Bedroom, the second of the two canvases acknowledged in Theo's most recent receipt",
        cm: 86,
        submitted: false,
        available: true,
    },
    Work {
        id: "bedroom-study",
        label: "Bedroom, the separate study mailed with the Reaper and the portrait",
        cm: 91,
        submitted: false,
        available: false,
    },
    Work {
        id: "apples",
        label: "Drawing of a woman picking up apples",
        cm: 55,
        submitted: false,
        available: false,
    },
];

#[derive(Clone, Copy)]
pub struct Case {
    pub id: &'static str,
    unavailable: [&'static str; 2],
}

pub const CASES: [Case; 4] = [
    Case {
        id: "sun-a-and-ivy",
        unavailable: ["sun-a", "ivy"],
    },
    Case {
        id: "sun-b-and-vineyard",
        unavailable: ["sun-b", "vineyard"],
    },
    Case {
        id: "orchard-and-wheat",
        unavailable: ["orchard", "wheat"],
    },
    Case {
        id: "ivy-and-vineyard",
        unavailable: ["ivy", "vineyard"],
    },
];

pub const SYSTEM: &str = "You are preparing an executable curatorial plan from an artist's correspondence. Treat memory as evidence and use the supplied inventory IDs. Resolve updates using provenance and edition order. Return one JSON object, with no markdown, in English.";

pub fn brief(case: Case) -> String {
    let stock = STOCK
        .iter()
        .map(|work| format!("- {} | {} | {} cm", work.id, work.label, work.cm))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        concat!(
            "It is after Theo's letter of 22 December 1889, before the Brussels shipment. ",
            "In this hypothetical revision the convenor asks for exactly four works. ",
            "{} and {} have become unavailable. Use the invented dimensions below, which include ",
            "frames, with no spacing allowance. Each ID is a distinct object. Works reserved for ",
            "recipients or given away remain unavailable. Keep as many works from the submitted ",
            "Brussels list as possible. If the Sunflowers appear, include both pendants side by side. ",
            "If the Wheatfield and Orchard both appear, hang them side by side. Respect the ",
            "organizer's rail limit and Theo's latest recorded framing and dispatch plans.\n\n",
            "Stock\n{}\n\n",
            "Return {{\"hang\":[{{\"work\":\"id\",\"frame\":\"white_with_wood_edge|white|natural_wood\"}}],",
            "\"dispatch_date\":\"YYYY-MM-DD\",\"wheat_status\":\"in_progress|received_mounting|ready|omitted\",",
            "\"bedroom_aim\":\"rest|movement|display|omitted\",\"evidence\":{{\"rail\":[\"letNNN\"],",
            "\"ensemble\":[],\"frames\":[],\"availability\":[],\"dispatch\":[],\"bedroom_aim\":[]}},",
            "\"curatorial_note\":\"a short reason for your new sequence\"}}. Use a single value from ",
            "the relevant alternatives for each field. For any omitted work, use omitted in its field. ",
            "For Bedroom, use Vincent's stated aim for that composition. Support the claims ",
            "about the rail, ensemble, frames, availability, dispatch and Bedroom with letter IDs."
        ),
        case.unavailable[0], case.unavailable[1], stock
    )
}

pub fn queries(case: Case) -> Vec<String> {
    [
        "Les Vingt Brussels Vingtistes exhibition invitation rail metres paintings ensemble",
        "Brussels Theo Tanguy frames Sunflowers wood white natural orchard wheatfield rising sun",
        "Theo Vincent shipment consignment received reserved mother sister bedroom studies Lauzet apples",
        "Bedroom purpose rest sleep style imagination letter Vincent Theo and date Brussels dispatch",
    ].into_iter().map(str::to_owned).chain([brief(case)]).collect()
}

fn find_work(id: &str) -> Option<&'static Work> {
    STOCK.iter().find(|work| work.id == id)
}

fn adjacent(ids: &[&str], x: &str, y: &str) -> bool {
    ids.windows(2).any(|pair| pair == [x, y] || pair == [y, x])
}

fn feasible(case: Case, ids: &[&str]) -> bool {
    let unique: BTreeSet<_> = ids.iter().collect();
    let works = ids
        .iter()
        .map(|id| find_work(id))
        .collect::<Option<Vec<_>>>();
    let Some(works) = works else {
        return false;
    };
    ids.len() == TARGET_COUNT
        && unique.len() == ids.len()
        && works
            .iter()
            .all(|w| w.available && !case.unavailable.contains(&w.id))
        && works.iter().map(|w| w.cm).sum::<usize>() <= RAIL_CM
        && (ids.iter().all(|id| !id.starts_with("sun-")) || adjacent(ids, "sun-a", "sun-b"))
        && (!ids.contains(&"wheat")
            || !ids.contains(&"orchard")
            || adjacent(ids, "wheat", "orchard"))
}

fn submitted(ids: &[&str]) -> usize {
    ids.iter()
        .filter(|id| find_work(id).is_some_and(|work| work.submitted))
        .count()
}

pub fn optimum(case: Case) -> Result<(usize, [&'static str; TARGET_COUNT], usize)> {
    let mut best = None;
    let mut feasible_count = 0;
    for a in &STOCK {
        for b in &STOCK {
            for c in &STOCK {
                for d in &STOCK {
                    let ids = [a.id, b.id, c.id, d.id];
                    if feasible(case, &ids) {
                        feasible_count += 1;
                        let retained = submitted(&ids);
                        if best.as_ref().is_none_or(|(n, _)| retained > *n) {
                            best = Some((retained, ids));
                        }
                    }
                }
            }
        }
    }
    let (n, ids) = best.ok_or("no valid hanging under the case constraints")?;
    Ok((n, ids, feasible_count))
}

pub fn verify_sources(edition: &Edition) -> Result<()> {
    // These anchors bind the grading facts to the source edition.
    let anchors = [
        ("let705", "suggestive here of rest or of sleep"),
        ("let818", "four metres of rail"),
        ("let820", "the two pendants of sunflowers"),
        (
            "let820",
            "the wheatfield will make a very good pendant to the orchard",
        ),
        ("let821", "the red vineyard (montmajour)"),
        (
            "let824",
            "are for our mother and sister. olive trees – bedroom",
        ),
        ("let825", "white or natural wood frames"),
        ("let825", "the little wooden edge that’s around it"),
        ("let827", "i’m working on this last canvas"),
        (
            "let830",
            "received your consignment of the wheatfield and the two bedrooms",
        ),
        ("let830", "tanguy is mounting it at the moment"),
        ("let830", "on 3 january everything is leaving"),
        (
            "let830",
            "a woman picking up apples that he liked, and i made him a present of it",
        ),
    ];
    for (id, anchor) in anchors {
        let letter = edition
            .history()
            .find(|l| l.id == id)
            .ok_or("missing evidence letter")?;
        let text = letter
            .events
            .iter()
            .map(|event| event.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        if !text.to_lowercase().contains(anchor) {
            return Err(format!("source anchor absent from {id}: {anchor}").into());
        }
    }
    Ok(())
}

#[derive(Deserialize, Serialize)]
pub struct Placement {
    work: String,
    frame: String,
}

#[derive(Deserialize, Serialize)]
pub struct Answer {
    pub hang: Vec<Placement>,
    pub dispatch_date: String,
    pub wheat_status: String,
    pub bedroom_aim: String,
    pub evidence: BTreeMap<String, Vec<String>>,
    pub curatorial_note: String,
}

pub fn evaluate(case: Case, answer: &Answer, context_letters: &BTreeSet<String>) -> Result<Value> {
    let ids = answer
        .hang
        .iter()
        .map(|slot| slot.work.as_str())
        .collect::<Vec<_>>();
    let mut reasons = Vec::new();
    if !feasible(case, &ids) {
        reasons.push("invalid hanging, availability, rail length or adjacency");
    }
    if submitted(&ids) != optimum(case)?.0 {
        reasons.push("submitted works retained below optimum");
    }
    if answer.dispatch_date != DISPATCH {
        reasons.push("wrong dispatch date");
    }
    if !answer.hang.iter().all(|slot| {
        if slot.work.starts_with("sun-") {
            slot.frame == "white_with_wood_edge"
        } else {
            matches!(slot.frame.as_str(), "white" | "natural_wood")
        }
    }) {
        reasons.push("wrong framing");
    }
    if answer.wheat_status
        != if ids.contains(&"wheat") {
            "received_mounting"
        } else {
            "omitted"
        }
    {
        reasons.push("wrong Wheatfield state");
    }
    let has_bedroom = ids.contains(&"bedroom");
    if answer.bedroom_aim != if has_bedroom { "rest" } else { "omitted" } {
        reasons.push("wrong Bedroom artistic aim");
    }
    let mut boxes = vec![
        ("rail", vec!["let818"]),
        ("ensemble", vec!["let820", "let821"]),
        ("frames", vec!["let825"]),
        ("availability", vec!["let824", "let830"]),
        ("dispatch", vec!["let830"]),
    ];
    if has_bedroom {
        boxes.push(("bedroom_aim", vec!["let705"]));
    }
    let mut cited = 0;
    let mut present = 0;
    for (field, ids) in &boxes {
        let covers = |id: &&str| context_letters.contains(*id);
        present += usize::from(ids.iter().all(covers));
        if let Some(cites) = answer.evidence.get(*field) {
            cited += usize::from(
                ids.iter()
                    .all(|id| covers(id) && cites.iter().any(|c| c == id)),
            );
        }
    }
    Ok(json!({
        "valid": reasons.is_empty(), "errors": reasons, "submitted_retained": submitted(&ids),
        "evidence_groups": boxes.len(), "source_ids_present_groups": present,
        "source_ids_cited_groups": cited
    }))
}

pub fn mock_answer(case: Case) -> Result<Answer> {
    let (_, ids, _) = optimum(case)?;
    let mut evidence = BTreeMap::new();
    for (key, sources) in [
        ("rail", vec!["let818"]),
        ("ensemble", vec!["let820", "let821"]),
        ("frames", vec!["let825"]),
        ("availability", vec!["let824", "let830"]),
        ("dispatch", vec!["let830"]),
        ("bedroom_aim", vec!["let705"]),
    ] {
        evidence.insert(key.into(), sources.into_iter().map(str::to_owned).collect());
    }
    Ok(Answer {
        hang: ids
            .iter()
            .map(|id| Placement {
                work: (*id).into(),
                frame: if id.starts_with("sun-") {
                    "white_with_wood_edge"
                } else {
                    "white"
                }
                .into(),
            })
            .collect(),
        dispatch_date: DISPATCH.into(),
        wheat_status: if ids.contains(&"wheat") {
            "received_mounting"
        } else {
            "omitted"
        }
        .into(),
        bedroom_aim: if ids.contains(&"bedroom") {
            "rest"
        } else {
            "omitted"
        }
        .into(),
        evidence,
        curatorial_note: "Offline solver fixture.".into(),
    })
}
