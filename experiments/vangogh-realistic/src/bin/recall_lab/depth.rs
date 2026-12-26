//! Paired projection experiments on one immutable candidate pool per query/mode.
use super::sweep::{digest, BRIEFS, BUDGETS, MODES};
use super::{open, save, Result};
use selmem::{CreativePolicy, CreativePool, DepthPolicy};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;
use std::time::Instant;
use tiktoken_rs::{cl100k_base, CoreBPE};

#[derive(Clone, Copy)]
enum Arm {
    Original(CreativePolicy),
    New(DepthPolicy),
}

fn arms() -> [(&'static str, Arm); 10] {
    use Arm::{New, Original};
    let rich = CreativePolicy {
        enrich: true,
        ..CreativePolicy::default()
    };
    let base = DepthPolicy::default();
    let both = DepthPolicy {
        reserve_depth: true,
        soft_inhibition: true,
        ..base
    };
    let combined = DepthPolicy {
        mixed_gate: true,
        ..both
    };
    [
        ("rich", Original(rich)),
        (
            "inhibit",
            Original(CreativePolicy {
                inhibit: true,
                ..rich
            }),
        ),
        (
            "conditional",
            Original(CreativePolicy {
                conditional: true,
                ..rich
            }),
        ),
        ("full", Original(CreativePolicy::full())),
        (
            "depth",
            New(DepthPolicy {
                reserve_depth: true,
                ..base
            }),
        ),
        (
            "soft",
            New(DepthPolicy {
                soft_inhibition: true,
                ..base
            }),
        ),
        (
            "mixed",
            New(DepthPolicy {
                mixed_gate: true,
                ..base
            }),
        ),
        ("depth_soft", New(both)),
        ("combined", New(combined)),
        (
            "balanced",
            New(DepthPolicy {
                abstract_links: true,
                ..combined
            }),
        ),
    ]
}

fn project(
    pool: &CreativePool,
    bpe: &CoreBPE,
    private: &Path,
    query: usize,
    mode: &str,
    rows: &mut Vec<Value>,
) -> Result<()> {
    // Share short-note encodings only within this pool. Always recount the
    // complete block independently, even on a cache hit.
    let cache = RefCell::new(HashMap::<String, usize>::new());
    let count = |s: &str| {
        if let Some(&n) = cache.borrow().get(s) {
            return n;
        }
        let n = bpe.encode_ordinary(s).len();
        if s.len() <= 8192 {
            cache.borrow_mut().insert(s.to_owned(), n);
        }
        n
    };
    let evidence = pool.gate_evidence();
    let audit = pool.audit();
    let mut available = [0usize; 4];
    let mut depths = BTreeMap::<&str, usize>::new();
    for route in &audit.routes {
        let d = route.via.as_deref().map_or(0, |p| depths[p] + 1);
        available[d] += 1;
        depths.insert(route.trace_id.as_str(), d);
    }
    for cap in BUDGETS {
        let mut selections = BTreeMap::<&str, BTreeSet<usize>>::new();
        for (variant, arm) in arms() {
            let ctx = match arm {
                Arm::Original(p) => pool.render(p, cap, &count),
                Arm::New(p) => pool.render_balanced(p, cap, &count),
            };
            if ctx.tokens > cap || ctx.tokens != bpe.encode_ordinary(&ctx.text).len() {
                return Err("invalid joined block".into());
            }
            let stats = pool.delivery(&ctx, &count);
            let hash = digest(&ctx.text);
            let file = private.join(format!("{hash}.txt"));
            if !file.try_exists()? {
                fs::write(file, &ctx.text)?;
            }
            let reference = match variant {
                "soft" => "inhibit",
                "mixed" => "conditional",
                "balanced" => "full",
                _ => "rich",
            };
            let selected: BTreeSet<_> = ctx.selected.iter().copied().collect();
            let baseline = selections.get(reference).unwrap_or(&selected);
            let added = selected.difference(baseline).count();
            let removed = baseline.difference(&selected).count();
            selections.insert(variant, selected);
            let mut reasons = BTreeMap::new();
            for &i in &ctx.selected {
                *reasons.entry(audit.routes[i].reason).or_insert(0usize) += 1;
            }
            let mut row = json!({
                "query":query, "arm":format!("{mode}_{variant}"), "budget":cap,
                "mode":mode, "variant":variant, "reference":reference,
                "added":added, "removed":removed, "context_sha256":hash,
                "items":ctx.selected.len(), "hops":ctx.hops, "available":available,
                "tokens":ctx.tokens, "narrative_tokens":ctx.narrative_tokens,
                "note_tokens":stats.note_tokens, "gated":ctx.gated, "evidence":evidence,
                "matched_terms":ctx.matched_terms, "delivered_hits":stats.delivered_hits,
                "reasons":reasons
            });
            row["inhibited"] = json!(ctx.inhibited);
            row["orphaned"] = json!(ctx.orphaned);
            row["abstracted"] = json!(ctx.abstracted);
            row["missing_parents"] = json!(stats.missing_parents);
            row["distinct_analogies"] = json!(stats.distinct_analogies);
            row["motif_occurrences"] = json!(stats.motif_occurrences);
            row["repeated_motifs"] = json!(stats.repeated_motifs);
            rows.push(row);
        }
    }
    Ok(())
}

pub(super) fn run(copy: &Path, out: &Path, summary: &Value) -> Result<()> {
    let start = Instant::now();
    if BRIEFS.lines().count() != 30 || BRIEFS.lines().collect::<BTreeSet<_>>().len() != 30 {
        return Err("expected 30 distinct Creative 64k briefs".into());
    }
    let bpe = cl100k_base()?;
    let private = out.join("private");
    fs::create_dir(&private)?;
    let mut rows = Vec::new();
    for (q, query) in BRIEFS.lines().enumerate() {
        eprintln!("Offline depth comparison | brief {}/30", q + 1);
        for (name, mode) in MODES {
            let mut book = open(copy, summary)?;
            book.store.scalability.candidates_per_lane = 512;
            let pool = book.creative_pool(query, 12500, mode);
            drop(book);
            project(&pool, &bpe, &private, q + 1, name, &mut rows)?;
        }
    }
    save(
        &out.join("metrics/depth.json"),
        &json!({
            "protocol":"lifetime-creative-depth-v1", "briefs_sha256":digest(BRIEFS),
            "tokenizer":"cl100k_base", "elapsed_s":start.elapsed().as_secs_f64(),
            "rows":rows
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{sha, snapshot};
    use selmem::{EntityProfile, SelectiveMemory};

    #[test]
    fn projections_on_a_disposable_closed_snapshot() -> Result<()> {
        let dir = std::env::temp_dir().join(format!(
            "selmem-depth-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        fs::create_dir(&dir)?;
        let source = dir.join("original.sqlite");
        let copy = dir.join("working.sqlite");
        let mut book = SelectiveMemory::open_paged(&source, EntityProfile::new("lifetime-v1"))?;
        book.clock.origin_real = 4_102_444_800;
        book.clock.jump = 903 * 86400;
        book.live_log("copper lantern beside a coastal village");
        book.checkpoint_paged()?;
        let summary = json!({"stored_traces":book.store.traces.len(),
            "archives":book.store.archives.len(),"axioms":book.store.axioms.len()});
        drop(book);
        let hash = sha(&source)?;
        snapshot(&source, &copy, &hash)?;
        let mut book = open(&copy, &summary)?;
        let pool = book.creative_pool("copper lantern", 12500, selmem::CreativeMode::Recursive);
        drop(book);
        let mut rows = Vec::new();
        project(&pool, &cl100k_base()?, &dir, 1, "recursive", &mut rows)?;
        assert_eq!(rows.len(), 50);
        assert!(rows.iter().any(|r| r["items"].as_u64().unwrap() > 0));
        for row in rows {
            let id = row["context_sha256"].as_str().unwrap();
            assert_eq!(sha(&dir.join(format!("{id}.txt")))?, id);
            assert!(row["tokens"].as_u64().unwrap() <= row["budget"].as_u64().unwrap());
        }
        assert_eq!(sha(&copy)?, hash);
        assert_eq!(sha(&source)?, hash);
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
