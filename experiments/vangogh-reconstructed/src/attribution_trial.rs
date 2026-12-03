use crate::{lock, read, save, Result, MODEL};
use selmem::{net::httpx::post_json, util::sha256::hex};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::BTreeMap, env, fs, path::Path};
use tiktoken_rs::cl100k_base;

const ORIGINS: [&str; 3] = ["A", "B", "C"];
const BRIEFS: [&str; 4] = [
    "Design a small backstage puppet scene for two figures passing a parcel behind a translucent paper screen. You have three cut-paper tones and a single lamp that can move. The exchange must read clearly from the back row.",
    "Make a stamp-printed card for a gallery showing a small boat passing a standing figure. Use two inks on uncoated brown card. The figure and boat should both be recognizable at postcard size.",
    "Plan a fabric panel for a museum alcove that makes a folded cloth read as a mountain ridge. You have three fabric scraps and a side lamp with a fixed position. Visitors will see the work from several steps away.",
    "Design an eight-second black-and-white animation in which a small object emerges from a moving crowd of shapes. Use two gray values and white. The object must be recognizable in a still frame taken at the midpoint.",
];
const SYSTEM: &str = "You are Vincent, an artist given a new commission. Treat the supplied working notes as fallible memory. In the notebook, A means Vincent, B means Delacroix and C means the painter is unknown. Write three short paragraphs headed Design, First action, and Reason. Choose a feasible design. In First action give one concrete thing you would do with the supplied materials before any later steps. Use at most 120 words in total.";
const NOTEBOOK: &str = "I study peasant figures as solid masses with weight. I have used a matte black background in my studies.\n\nA painter used Prussian blue in the shadows and pure chrome yellow in the lights on a figure in a dark setting.\nPainter of that study";

#[derive(Deserialize, Serialize)]
struct Job {
    id: String,
    brief: usize,
    painter: String,
    request: Value,
}

#[derive(Deserialize, Serialize)]
struct Journal {
    plan_sha256: String,
    mock: bool,
    attempts: usize,
    replies: BTreeMap<String, Value>,
}

pub fn plan(run: &Path) -> Result<()> {
    let bpe = cl100k_base()?;
    let mut jobs = Vec::new();
    for (brief, commission) in BRIEFS.iter().enumerate() {
        let mut token_count = None;
        for painter in ORIGINS {
            let user = format!("<notebook>\n{NOTEBOOK}: {painter}\n</notebook>\n\n{commission}");
            let count = bpe.encode_ordinary(&user).len();
            if token_count
                .replace(count)
                .is_some_and(|previous| previous != count)
            {
                return Err("painter labels have unequal reference token counts".into());
            }
            let request = json!({
                "model": MODEL, "temperature": 0, "max_tokens": 1000,
                "messages": [
                    {"role": "system", "content": SYSTEM},
                    {"role": "user", "content": user}
                ]
            });
            jobs.push(Job {
                id: hex(request.to_string().as_bytes())[..20].to_owned(),
                brief,
                painter: painter.into(),
                request,
            });
        }
    }
    jobs.sort_by(|a, b| a.id.cmp(&b.id));
    if let Some(parent) = run.parent().filter(|path| !path.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir(run)?;
    let _lock = lock(run)?;
    let path = run.join("plan.json");
    save(&path, &jobs)?;
    fs::write(run.join("plan.sha256"), hex(&fs::read(path)?))?;
    println!("Froze {} attribution requests", jobs.len());
    Ok(())
}

pub fn actor(run: &Path, cap: usize, mock: bool) -> Result<()> {
    let _lock = lock(run)?;
    let plan = fs::read(run.join("plan.json"))?;
    let sha = hex(&plan);
    if fs::read_to_string(run.join("plan.sha256"))?.trim() != sha {
        return Err("frozen plan checksum mismatch".into());
    }
    let jobs: Vec<Job> = serde_json::from_slice(&plan)?;
    let path = run.join("attempts.json");
    let mut journal: Journal = if path.exists() {
        read(&path)?
    } else {
        Journal {
            plan_sha256: sha.clone(),
            mock,
            attempts: 0,
            replies: BTreeMap::new(),
        }
    };
    if journal.plan_sha256 != sha || journal.mock != mock {
        return Err("journal does not match the plan or execution mode".into());
    }
    let key = if !mock && journal.replies.len() < jobs.len() && journal.attempts < cap {
        let key = env::var("GROK_API_KEY").map_err(|_| "set GROK_API_KEY before calling Grok")?;
        if key.trim().is_empty() {
            return Err("set GROK_API_KEY before calling Grok".into());
        }
        key
    } else {
        String::new()
    };
    for job in &jobs {
        if journal.replies.contains_key(&job.id) {
            continue;
        }
        if journal.attempts >= cap {
            return Err(format!("cumulative attempt cap {cap} reached").into());
        }
        journal.attempts += 1;
        save(&path, &journal)?;
        let reply = if mock {
            json!({"choices": [{"finish_reason": "stop", "message": {"content": "Mock response for pipeline validation."}}]})
        } else {
            serde_json::from_str(&post_json(
                "https://api.x.ai/v1/chat/completions",
                Some(&key),
                &job.request.to_string(),
            )?)?
        };
        journal.replies.insert(job.id.clone(), reply);
        save(&path, &journal)?;
        println!(
            "Recorded {} of {} replies",
            journal.replies.len(),
            jobs.len()
        );
    }
    let blind: Vec<_> = jobs
        .iter()
        .map(|job| {
            let response = &journal.replies[&job.id]["choices"][0];
            let text = response["message"]["content"]
                .as_str()
                .filter(|text| !text.trim().is_empty());
            json!({
                "id": job.id,
                "commission": BRIEFS[job.brief],
                "response": text,
                "complete": response["finish_reason"] == "stop" && text.is_some()
            })
        })
        .collect();
    save(
        &run.join("blind.json"),
        &json!({"mock": mock, "proposals": blind}),
    )
}
