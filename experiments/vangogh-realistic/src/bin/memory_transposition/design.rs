use crate::{hash, history, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const VERSION: &str = "vangogh-memory-transposition-001";
pub const REPEATS: usize = 2;
pub const CALIBRATION: usize = 2;
pub const BRIEFS: [&str; 6] = [
    "A public library has a three-metre wall, six cork tiles and twelve slips carrying local residents' questions. Design an installation that helps a hesitant visitor choose a question and leave a reply. All slips must stay readable. Nothing may need power.",
    "A museum foyer has nine transparent cards with short eyewitness accounts and a waist-height table. Design a way for a visitor to notice disagreement between the accounts and leave with a specific question. Use all nine cards and keep the table usable by two visitors at once.",
    "A swimming pool needs a reusable locker-area guide for first-time visitors. You have two A4 sheets, a magnet board and six removable symbols. Make the order of three required actions understandable to someone who reads little English. Use all six symbols and keep the guide resettable in under a minute.",
    "A primary classroom needs a ten-minute activity about three kinds of soil. The teacher has three clear jars, six paper strips and a spoon. Design a way for a pair of children to revise an initial prediction and explain what they observed. Use all three jars. No electronic equipment.",
    "A ferry waiting room has three movable benches and a board big enough for eight cards. Design a short informal experience that helps strangers locate a fellow passenger who knows something about an unknown destination. The boarding path must remain open and every card must play a role.",
    "Design a two-person tabletop game about choosing where to plant a tree. Use exactly eight cards and four wooden tokens. Play should last four minutes, both players should influence the decision, and the same set of pieces must work on three maps. Describe the starting layout and one complete turn.",
];

pub const SYSTEM: &str = concat!(
    "You are a studio designer working on a new commission. The earlier studio notes are available as background. ",
    "You may draw on them at your discretion. Develop one design with a distinctive operating mechanism and make it practical for the brief. ",
    "Give enough physical detail to evaluate the mechanism. Avoid mentioning the earlier notes, your background or the experiment. ",
    "Return one JSON object with proposal as a string of 100 to 180 words. Do not list alternative designs."
);

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Arm {
    StoredBefore,
    Own,
    Transposed,
}
pub const ARMS: [Arm; 3] = [Arm::StoredBefore, Arm::Own, Arm::Transposed];

impl Arm {
    pub fn donor(self, host: usize) -> usize {
        if self == Self::Transposed {
            1 - host
        } else {
            host
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::StoredBefore => "stored_before",
            Self::Own => "own",
            Self::Transposed => "transposed",
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    pub host: usize,
    pub arm: Arm,
    pub brief: usize,
    pub repeat: usize,
    pub memory_tokens: usize,
    pub request: Value,
}

#[derive(Serialize, Deserialize)]
pub struct Plan {
    pub version: String,
    pub acquisition_sha256: String,
    pub jobs: Vec<Job>,
}

pub fn request(system: &str, user: &str, temperature: f64, max_tokens: usize) -> Value {
    json!({"model":"grok-4.3","reasoning_effort":"none","temperature":temperature,
        "max_completion_tokens":max_tokens,"response_format":{"type":"json_object"},
        "messages":[{"role":"system","content":system},{"role":"user","content":user}]})
}

pub fn context(acq: &history::Acquisition, host: usize, gists: &[String; 2]) -> String {
    let events = acq
        .studio
        .iter()
        .map(|p| format!("- {} {}", p.episode, p.gist))
        .collect::<Vec<_>>()
        .join("\n");
    let co_recalls = if acq.actor_focal.is_none() {
        let pairs = acq.lives[host]
            .pairs
            .iter()
            .map(|pair| format!("- {} with {}", pair.focal.episode, pair.neighbor.episode))
            .collect::<Vec<_>>()
            .join("\n");
        format!("\n\nEpisodes revisited together\n{pairs}")
    } else {
        String::new()
    };
    format!(
        "Recorded studio observations\n{events}{co_recalls}\n\nEarlier impressions\n- print {}\n- model {}",
        gists[0],gists[1]
    )
}

fn id(job: &Job) -> Result<String> {
    let request_hash = hash(&serde_json::to_vec(&job.request)?);
    Ok(hash(
        format!(
            "{VERSION}/{}/{}/{}/{}/{request_hash}",
            job.host,
            job.arm.name(),
            job.brief,
            job.repeat
        )
        .as_bytes(),
    )[..22]
        .into())
}

pub fn build(acq: &history::Acquisition, digest: &str, readings: &[[String; 2]]) -> Result<Plan> {
    if readings.len() != 2 || readings[0] == readings[1] {
        return Err("a distinct pair of actor-visible readings is required".into());
    }
    let bpe = tiktoken_rs::cl100k_base()?;
    let mut jobs = Vec::new();
    for host in 0..2 {
        let baseline = std::array::from_fn(|i| acq.lives[host].pairs[i].focal.gist.clone());
        for arm in ARMS {
            let gists = if arm == Arm::StoredBefore {
                &baseline
            } else {
                &readings[arm.donor(host)]
            };
            let context = context(acq, host, gists);
            let tokens = bpe.encode_ordinary(&context).len();
            if tokens > 640 {
                return Err("memory context exceeds the 640-token ceiling".into());
            }
            for (brief, text) in BRIEFS.iter().enumerate() {
                let body = request(
                    SYSTEM,
                    &format!("<earlier_memory>\n{context}\n</earlier_memory>\n\n{text}"),
                    0.65,
                    720,
                );
                for repeat in 0..REPEATS {
                    let mut job = Job {
                        id: String::new(),
                        host,
                        arm,
                        brief,
                        repeat,
                        memory_tokens: tokens,
                        request: body.clone(),
                    };
                    job.id = id(&job)?;
                    jobs.push(job);
                }
            }
        }
    }
    jobs.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(Plan {
        version: VERSION.into(),
        acquisition_sha256: digest.into(),
        jobs,
    })
}

pub fn validate(plan: &Plan, digest: &str) -> Result<()> {
    use std::collections::BTreeSet;
    let matrix: BTreeSet<_> = plan
        .jobs
        .iter()
        .map(|j| (j.host, j.arm, j.brief, j.repeat))
        .collect();
    let expected = 2 * ARMS.len() * BRIEFS.len() * REPEATS;
    if plan.version != VERSION
        || plan.acquisition_sha256 != digest
        || plan.jobs.len() != expected
        || matrix.len() != expected
    {
        return Err("actor plan does not match acquisition".into());
    }
    for job in &plan.jobs {
        if job.host >= 2
            || job.brief >= BRIEFS.len()
            || job.repeat >= REPEATS
            || job.memory_tokens > 640
            || job.id != id(job)?
        {
            return Err("invalid actor job".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{Acquisition, Life, Pair, Source};

    #[test]
    fn swapping_a_reading_keeps_the_hosts_facts_cues_and_brief() {
        let source = |key: &str| Source {
            episode: key.into(),
            core: format!("Fact {key}."),
            gist: format!("Observation {key}."),
        };
        let lives = (0..2)
            .map(|host| Life {
                file: String::new(),
                sha256: String::new(),
                rehearsal_episodes: 32,
                pairs: history::FOCALS
                    .into_iter()
                    .map(|name| Pair {
                        focal: source(name),
                        neighbor: source(if host == 0 { "a" } else { "b" }),
                        strength: 0.6,
                    })
                    .collect(),
            })
            .collect();
        let acquisition = Acquisition {
            edition_sha256: String::new(),
            letters: 0,
            read_events: 0,
            admitted_events: 0,
            studio: ["print", "model", "a", "b"]
                .into_iter()
                .map(source)
                .collect(),
            lives,
            detail_rehearsal_gain: None,
            actor_focal: None,
            separate_interpretation: false,
        };
        let readings = [
            [
                "I remember a sequence.".into(),
                "I think it took time.".into(),
            ],
            ["I noticed a contrast.".into(), "I recall the edges.".into()],
        ];
        let plan = build(&acquisition, "test", &readings).unwrap();
        assert_eq!(plan.jobs.len(), 72);
        validate(&plan, "test").unwrap();
        let message = |arm| {
            let job = plan
                .jobs
                .iter()
                .find(|j| j.host == 0 && j.arm == arm && j.brief == 3 && j.repeat == 0)
                .unwrap();
            job.request["messages"][1]["content"].as_str().unwrap()
        };
        let own = message(Arm::Own);
        let swap = message(Arm::Transposed);
        assert!(swap.contains("I noticed a contrast."));
        assert!(own.contains("I remember a sequence."));
        assert_eq!(
            own.split("Earlier impressions\n").next(),
            swap.split("Earlier impressions\n").next()
        );
        assert_eq!(
            own.split("</earlier_memory>").last(),
            swap.split("</earlier_memory>").last()
        );
        assert_eq!(
            message(Arm::StoredBefore)
                .split("Earlier impressions\n")
                .next(),
            own.split("Earlier impressions\n").next()
        );
    }
}
