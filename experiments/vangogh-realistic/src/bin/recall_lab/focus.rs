//! Five retrieval configurations, nine projections. Re-open the immutable
//! snapshot between retrievals and compare delivered IDs, not pool indices.
use super::sweep::{digest, BRIEFS};
use super::{open, save, Result};
use selmem::{CreativeFocus, CreativeTransform, FocusedPool};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::time::Instant;
use tiktoken_rs::{cl100k_base, CoreBPE};

pub(super) const BUDGETS: [usize; 1] = [16000];
type Ids = BTreeSet<String>;
type History = BTreeMap<&'static str, Vec<Ids>>;

fn jaccard(a: &Ids, b: &Ids) -> f64 {
    let n = a.intersection(b).count();
    let union = a.len() + b.len() - n;
    if union == 0 {
        1.0
    } else {
        n as f64 / union as f64
    }
}

type Variant = (&'static str, &'static str, CreativeTransform);
fn project(
    pool: &FocusedPool,
    (arm, reference, transform): Variant,
    bpe: &CoreBPE,
    private: &Path,
    query: usize,
    seen: &mut History,
) -> Result<Value> {
    let budget = BUDGETS[0];
    let f = pool.render(transform, budget, |s| bpe.encode_ordinary(s).len());
    let ctx = &f.context;
    if ctx.tokens > budget || ctx.tokens != bpe.encode_ordinary(&ctx.text).len() {
        return Err("invalid joined block".into());
    }
    let audit = pool.audit();
    let mut ids = Ids::new();
    let mut ordered = Vec::new();
    let mut direct = Vec::new();
    for &i in &ctx.selected {
        let r = &audit.routes[i];
        if let Some(parent) = &r.via {
            if !ids.contains(parent) {
                return Err("missing parent in creative context".into());
            }
        } else {
            direct.push(&r.trace_id);
        }
        if !ids.insert(r.trace_id.clone()) {
            return Err("duplicate delivered trace".into());
        }
        ordered.push(&r.trace_id);
    }
    let hash = digest(&ctx.text);
    let file = private.join(format!("{hash}.txt"));
    if !file.try_exists()? {
        fs::write(&file, &ctx.text)?;
    }
    if digest(&fs::read_to_string(&file)?) != hash {
        return Err("private block mismatch".into());
    }
    let baseline = if arm == reference {
        &ids
    } else {
        &seen[reference][query - 1]
    };
    let mut row = json!({
        "arm":arm, "reference":reference, "query":query, "budget":budget,
        "context_sha256":hash, "tokens":ctx.tokens, "narrative_tokens":ctx.narrative_tokens,
        "items":ids.len(), "hops":ctx.hops, "pool":audit.routes.len(),
        "eligible":audit.direct.eligible, "direct_hits":f.direct_hits,
        "direct_order_sha256":digest(&serde_json::to_string(&direct)?),
        "order_sha256":digest(&serde_json::to_string(&ordered)?),
        "set_sha256":digest(&serde_json::to_string(&ids)?),
        "added":ids.difference(baseline).count(), "removed":baseline.difference(&ids).count(),
        "jaccard":jaccard(&ids, baseline)
    });
    row["effects"] = json!({
        "readings":f.readings, "abstractions":f.abstractions, "combinations":f.combinations,
        "supported":f.supported, "identity_cues":f.identity_cues, "counterpoints":f.counterpoints,
        "matched_facets":f.matched_facets, "requested_facets":f.requested_facets
    });
    seen.entry(arm).or_default().push(ids);
    Ok(row)
}

fn brief(
    copy: &Path,
    summary: &Value,
    private: &Path,
    bpe: &CoreBPE,
    (q, query): (usize, &str),
    seen: &mut History,
    rows: &mut Vec<Value>,
) -> Result<()> {
    let base = CreativeFocus::default();
    let selection = CreativeFocus {
        selection: true,
        ..base
    };
    let guided = CreativeFocus {
        propagation: true,
        ..selection
    };
    let personal = CreativeFocus {
        identity: true,
        ..guided
    };
    let varied = CreativeFocus {
        divergence: true,
        ..personal
    };
    let rich = CreativeTransform::default();
    let read = CreativeTransform {
        reconstruct: true,
        ..rich
    };
    let patterns = CreativeTransform {
        abstract_relations: true,
        ..read
    };
    let all = CreativeTransform {
        recombine: true,
        ..patterns
    };
    let plans: [(CreativeFocus, &[Variant]); 5] = [
        (base, &[("A", "A", rich)]),
        (selection, &[("B", "A", rich)]),
        (
            guided,
            &[
                ("C", "B", rich),
                ("D", "C", read),
                ("F", "D", patterns),
                ("G", "F", all),
            ],
        ),
        (personal, &[("I", "G", all)]),
        (varied, &[("E", "D", read), ("H", "I", all)]),
    ];
    for (policy, variants) in plans {
        let mut book = open(copy, summary)?;
        book.store.scalability.candidates_per_lane = 512;
        let pool = book.focused_creative_pool(query, 12500, policy);
        drop(book);
        for &variant in variants {
            rows.push(project(&pool, variant, bpe, private, q, seen)?);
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
    let mut seen = History::new();
    for (q, query) in BRIEFS.lines().enumerate() {
        eprintln!("Offline focus comparison | brief {}/30", q + 1);
        brief(
            copy,
            summary,
            &private,
            &bpe,
            (q + 1, query),
            &mut seen,
            &mut rows,
        )?;
    }
    // Report reuse only across distinct briefs. It is not a creativity score.
    for row in &mut rows {
        let sets = &seen[row["arm"].as_str().unwrap()];
        let i = row["query"].as_u64().unwrap() as usize - 1;
        let sum: f64 = sets
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .map(|(_, set)| jaccard(&sets[i], set))
            .sum();
        row["cross_brief_jaccard"] = json!(sum / (sets.len() - 1) as f64);
    }
    save(
        &out.join("metrics/focus.json"),
        &json!({
            "protocol":"lifetime-creative-focus-v1", "briefs_sha256":digest(BRIEFS),
            "tokenizer":"cl100k_base", "elapsed_s":start.elapsed().as_secs_f64(), "rows":rows
        }),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{sha, snapshot};
    use selmem::{EntityProfile, SelectiveMemory};

    #[test]
    fn all_nine_arms_on_a_disposable_closed_snapshot() -> Result<()> {
        let dir = std::env::temp_dir().join(format!(
            "selmem-focus-{}-{}",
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
        let mut rows = Vec::new();
        let mut seen = History::new();
        brief(
            &copy,
            &summary,
            &dir,
            &cl100k_base()?,
            (1, "copper lantern"),
            &mut seen,
            &mut rows,
        )?;
        assert_eq!(rows.len(), 9);
        assert_eq!(seen.len(), 9);
        assert!(!seen["A"][0].is_empty());
        for row in rows {
            let id = row["context_sha256"].as_str().unwrap();
            assert_eq!(sha(&dir.join(format!("{id}.txt")))?, id);
            assert!(row["tokens"].as_u64().unwrap() <= BUDGETS[0] as u64);
        }
        assert_eq!(sha(&copy)?, hash);
        assert_eq!(sha(&source)?, hash);
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
