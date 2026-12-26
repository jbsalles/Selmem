//! No actor, ingestion, sleep or checkpoint. One frozen pool per brief and mode.
use super::{actor, open, pack, save, Result};
use selmem::{CreativeContext, CreativeMode, CreativePolicy, CreativePool};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::time::Instant;
use tiktoken_rs::{cl100k_base, CoreBPE};

pub(super) const BUDGETS: [usize; 5] = [4000, 8000, 16000, 32000, 64000];
pub(super) const BRIEFS: &str = include_str!("../../../creative-64k/briefs.txt");
const DB: &str = "99209884d0628be932ab9907659e28b0fd7938cabad18d0b7e99240e655365be";
pub(super) const MODES: [(&str, CreativeMode); 3] = [
    ("associative", CreativeMode::Associative),
    ("recursive", CreativeMode::Recursive),
    ("propagation", CreativeMode::Propagation),
];

pub(super) fn validate(hash: &str, summary: &Value) -> Result<()> {
    if hash != DB || summary["events"] != 11151 || summary["stored_traces"] != 8966 {
        return Err("sweep requires the original Lifetime 001 snapshot".into());
    }
    Ok(())
}

fn policies() -> [(&'static str, CreativePolicy); 6] {
    let expanded = CreativePolicy::default();
    let rich = CreativePolicy {
        enrich: true,
        ..expanded
    };
    [
        ("expanded", expanded),
        ("rich", rich),
        (
            "conditional",
            CreativePolicy {
                conditional: true,
                ..rich
            },
        ),
        (
            "abstract",
            CreativePolicy {
                abstract_links: true,
                ..rich
            },
        ),
        (
            "inhibit",
            CreativePolicy {
                inhibit: true,
                ..rich
            },
        ),
        ("full", CreativePolicy::full()),
    ]
}

pub(super) fn digest(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

struct Sweep<'a> {
    bpe: &'a CoreBPE,
    private: &'a Path,
    query: usize,
    rows: Vec<Value>,
}

impl Sweep<'_> {
    fn record(&mut self, arm: &str, cap: usize, ctx: CreativeContext, extra: Value) -> Result<()> {
        if ctx.tokens > cap || ctx.tokens != self.bpe.encode_ordinary(&ctx.text).len() {
            return Err("incorrect joined context length".into());
        }
        let hash = digest(&ctx.text);
        let path = self.private.join(format!("{hash}.txt"));
        if !path.try_exists()? {
            fs::write(path, &ctx.text)?;
        }
        let row = json!({
            "query":self.query, "arm":arm, "budget":cap, "tokens":ctx.tokens,
            "empty":ctx.text.is_empty(),
            "narrative_tokens":ctx.narrative_tokens,
            "context_sha256":hash, "items":ctx.selected.len(), "hops":ctx.hops,
            "abstracted":ctx.abstracted, "inhibited":ctx.inhibited, "orphaned":ctx.orphaned,
            "gated":ctx.gated, "truncated":ctx.truncated, "query_terms":ctx.query_terms,
            "matched_terms":ctx.matched_terms, "retrieval":extra
        });
        self.rows.push(row);
        Ok(())
    }

    fn control(&mut self, arm: &str, texts: &[&str], depths: &[usize]) -> Result<()> {
        for cap in BUDGETS {
            let (text, tokens, selected) = pack(self.bpe, texts, cap);
            let mut hops = [0; 4];
            for &i in &selected {
                hops[depths.get(i).copied().unwrap_or(0)] += 1;
            }
            let ctx = CreativeContext {
                text,
                tokens,
                narrative_tokens: selected
                    .iter()
                    .map(|&i| self.bpe.encode_ordinary(texts[i]).len())
                    .sum(),
                truncated: selected.len() < texts.len(),
                selected,
                hops,
                ..CreativeContext::default()
            };
            self.record(arm, cap, ctx, json!({"pool": texts.len()}))?;
        }
        Ok(())
    }

    fn project(&mut self, mode: &str, pool: &CreativePool) -> Result<()> {
        let audit = pool.audit();
        for (variant, policy) in policies() {
            let arm = format!("{mode}_{variant}");
            for cap in BUDGETS {
                let ctx = pool.render(policy, cap, |s| self.bpe.encode_ordinary(s).len());
                let mut reasons = BTreeMap::new();
                let mut pooled = 0usize;
                for &i in &ctx.selected {
                    let route = &audit.routes[i];
                    *reasons.entry(route.reason).or_insert(0usize) += 1;
                    if audit
                        .propagation
                        .get(&route.trace_id)
                        .is_some_and(|p| p.1 > 1)
                    {
                        pooled += 1;
                    }
                }
                let extra = json!({
                    "pool":audit.routes.len(), "stop":audit.stop,
                    "ranked":audit.direct.ranked, "eligible":audit.direct.eligible,
                    "reasons":reasons, "pooled":pooled
                });
                self.record(&arm, cap, ctx, extra)?;
            }
        }
        Ok(())
    }
}

pub(super) fn run(copy: &Path, replay: &Path, out: &Path, summary: &Value) -> Result<()> {
    let started = Instant::now();
    let prompts: Vec<_> = BRIEFS.lines().collect();
    if prompts.len() != 30 || prompts.iter().collect::<BTreeSet<_>>().len() != 30 {
        return Err("expected 30 distinct briefs".into());
    }
    let private = out.join("private");
    fs::create_dir(&private)?;
    let metrics = out.join("metrics");
    let bpe = cl100k_base()?;
    let (index, stream) = actor::raw_index(replay, summary)?;
    let mut sweep = Sweep {
        bpe: &bpe,
        private: &private,
        query: 0,
        rows: Vec::new(),
    };
    for (q, query) in prompts.into_iter().enumerate() {
        sweep.query = q + 1;
        eprintln!("Offline sweep | brief {}/30", q + 1);
        sweep.control("none", &[], &[])?;
        sweep.control("raw_bm25", &index.ranked(query), &[])?;
        for (name, mode) in MODES {
            let mut book = open(copy, summary)?;
            book.store.scalability.candidates_per_lane = 512;
            let (items, audit) = book.remember_creative_with(query, 12500, mode);
            let mut levels = BTreeMap::<String, usize>::new();
            let mut depths = Vec::new();
            for route in &audit.routes {
                let level = route.via.as_ref().map_or(0, |id| levels[id] + 1);
                levels.insert(route.trace_id.clone(), level);
                depths.push(level);
            }
            let texts: Vec<_> = items.iter().map(|m| m.narrative.as_str()).collect();
            sweep.control(&format!("{name}_legacy"), &texts, &depths)?;
            drop(book);
            let mut book = open(copy, summary)?;
            book.store.scalability.candidates_per_lane = 512;
            let pool = book.creative_pool(query, 12500, mode);
            drop(book);
            sweep.project(name, &pool)?;
        }
    }
    save(
        &metrics.join("sweep.json"),
        &json!({
            "protocol":"lifetime-creative-64k-v1", "briefs_sha256":digest(BRIEFS),
            "stream_sha256":stream, "elapsed_s":started.elapsed().as_secs_f64(),
            "tokenizer":"cl100k_base", "rows":sweep.rows
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{sha, snapshot};
    use selmem::{EntityProfile, SelectiveMemory};

    #[test]
    fn rejects_a_different_life() {
        let summary = json!({"events":11151,"stored_traces":8966});
        assert!(validate(DB, &summary).is_ok());
        assert!(validate("other", &summary).is_err());
        assert!(validate(DB, &json!({"events":1})).is_err());
    }

    #[test]
    fn sweep_on_a_private_sqlite_fixture() -> Result<()> {
        let dir = std::env::temp_dir().join(format!(
            "selmem-64k-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        fs::create_dir(&dir)?;
        let replay = dir.join("replay");
        fs::create_dir(&replay)?;
        fs::create_dir(dir.join("metrics"))?;
        fs::create_dir(dir.join("corpus"))?;
        let source = replay.join("memory.sqlite");
        let copy = dir.join("working.sqlite");
        let mut book = SelectiveMemory::open_paged(&source, EntityProfile::new("lifetime-v1"))?;
        book.clock.origin_real = 4_102_444_800;
        book.clock.jump = 903 * 86400;
        book.live_log("copper lantern beside a coastal village");
        book.checkpoint_paged()?;
        let summary = json!({"events":1,"stored_traces":book.store.traces.len(),
            "archives":book.store.archives.len(),"axioms":book.store.axioms.len()});
        drop(book);
        let stream = json!({"sender":"A","recipient":"B","text":BRIEFS}).to_string();
        fs::write(dir.join("corpus/stream-mixed.jsonl"), &stream)?;
        save(
            &replay.join("identity.json"),
            &json!({"stream_sha256":digest(&stream),"events":1}),
        )?;
        let hash = sha(&source)?;
        snapshot(&source, &copy, &hash)?;
        run(&copy, &replay, &dir, &summary)?;
        let data = crate::read(&dir.join("metrics/sweep.json"))?;
        let rows = data["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 3450);
        assert!(rows
            .iter()
            .all(|v| v["tokens"].as_u64() <= v["budget"].as_u64()));
        assert_eq!(sha(&source)?, hash);
        assert_eq!(sha(&copy)?, hash);
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
