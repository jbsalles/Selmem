//! Offline experiments on a completed, quiescent Lifetime snapshot.
#[path = "recall_lab/actor.rs"]
mod actor;
#[allow(dead_code)]
#[path = "../bm25.rs"]
mod bm25;
#[path = "recall_lab/depth.rs"]
mod depth;
#[path = "recall_lab/focus.rs"]
mod focus;
#[path = "recall_lab/sweep.rs"]
mod sweep;

use selmem::CreativeMode::{self, Associative, Combined, Lexical};
use selmem::{EntityProfile, RecallBias, RecallPass, RecallWrite, SelectiveMemory};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Instant,
};
use tiktoken_rs::{cl100k_base, CoreBPE};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const CAPS: [usize; 4] = [4000, 16000, 64000, 100000];
const EXTRA: [&str; 4] = [
    "Design a two-panel painting of the same room before and after a quarrel. Move no objects and use no figures.",
    "Make the changing pace of work in an orchard visible using only the spacing and direction of marks.",
    "Invent a way for two painters sharing one set of pigments to preserve opposing ideas about colour.",
    "Create a silent ritual for two strangers waiting for a delayed letter, with only a folded sheet and a chair.",
];
const ARMS: [(&str, usize, Option<CreativeMode>); 8] = [
    ("native", 128, None),
    ("wide", 512, None),
    ("adaptive", 128, Some(Lexical)),
    ("wide_adaptive", 512, Some(Lexical)),
    ("associative", 128, Some(Associative)),
    ("wide_associative", 512, Some(Associative)),
    ("combined", 128, Some(Combined)),
    ("wide_combined", 512, Some(Combined)),
];

fn overlap(a: &str, b: &str) -> bool {
    selmem::recall::retrieve::topic_relevance(a, b) > 0.0
}

fn body(core: &str) -> &str {
    core.split_once(": ")
        .filter(|(header, _)| header.contains(" to "))
        .map_or(core, |(_, text)| text)
}

fn read(path: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

fn save(path: &Path, data: &Value) -> Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(data)?)?;
    fs::rename(tmp, path)?;
    Ok(())
}

fn sha(path: &Path) -> Result<String> {
    let mut f = File::open(path)?;
    let mut digest = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        let n = f.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        digest.update(&buffer[..n]);
    }
    Ok(format!("{:x}", digest.finalize()))
}

fn check_closed(path: &Path) -> Result<()> {
    for suffix in ["-wal", "-journal", "-shm"] {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        if PathBuf::from(name).try_exists()? {
            return Err(
                "SQLite sidecar found. Close the writer and supply a clean snapshot.".into(),
            );
        }
    }
    Ok(())
}

// The source is never passed to SQLite. The parent of scratch is a fresh,
// private output directory. Never follow or overwrite an existing destination.
fn snapshot(source: &Path, scratch: &Path, expected: &str) -> Result<()> {
    check_closed(source)?;
    let mut target = File::options().write(true).create_new(true).open(scratch)?;
    std::io::copy(&mut File::open(source)?, &mut target)?;
    target.sync_all()?;
    check_closed(source)?;
    if sha(scratch)? != expected || sha(source)? != expected {
        return Err("snapshot changed during copy".into());
    }
    Ok(())
}

fn open(path: &Path, summary: &Value) -> Result<SelectiveMemory> {
    let book = SelectiveMemory::open_paged(path, EntityProfile::new("lifetime-v1"))?;
    if book.sleep_in_progress()
        || book.clock.jump != 903 * 86400
        || book.clock.now() != 4_102_444_800 + book.clock.jump
        || summary["stored_traces"] != book.store.traces.len()
        || summary["archives"] != book.store.archives.len()
        || summary["axioms"] != book.store.axioms.len()
    {
        return Err("snapshot does not match the final Lifetime state".into());
    }
    Ok(book)
}

fn counts(p: &RecallPass) -> Value {
    json!({"ranked":p.ranked, "eligible":p.eligible, "latent":p.latent,
           "below_gate":p.below_gate})
}

// Match the Lifetime packer, including independent ordinal token costs
// and a final exact check of the joined block.
fn pack(bpe: &CoreBPE, texts: &[&str], cap: usize) -> (String, usize, Vec<usize>) {
    let mut indices = Vec::new();
    let sep = bpe.encode_ordinary("\n\n").len();
    let mut used = 0;
    for (i, text) in texts.iter().enumerate() {
        if text.trim().is_empty() {
            continue;
        }
        let cost = bpe.encode_ordinary(text).len() + if indices.is_empty() { 0 } else { sep };
        if used + cost <= cap {
            indices.push(i);
            used += cost;
        }
    }
    loop {
        let text = indices
            .iter()
            .map(|&i| texts[i])
            .collect::<Vec<_>>()
            .join("\n\n");
        let n = bpe.encode_ordinary(&text).len();
        if n <= cap {
            return (text, n, indices);
        }
        indices.pop();
    }
}

fn compare(copy: &Path, replay: &Path, out: &Path, summary: &Value) -> Result<()> {
    let bpe = cl100k_base()?;
    let baseline = replay.join(format!("{}-final", summary["events"]));
    let old_metrics = baseline.join("metrics.json");
    let original = if old_metrics.try_exists()? {
        Some(read(&old_metrics)?)
    } else {
        None
    };
    let mut queries = summary["queries"]
        .as_array()
        .ok_or("missing queries")?
        .iter()
        .map(|q| q.as_str().ok_or("invalid query"))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    if queries.len() != 4 {
        return Err("expected four Lifetime prompts".into());
    }
    queries.extend(EXTRA);
    let local = out.join("private");
    fs::create_dir(&local)?;
    let mut results = Vec::new();
    let mut matches = 0;
    let mut checked = 0;
    let mut ballot = Vec::new();
    let mut key = Vec::new();
    let mut salt = [0u8; 32];
    File::open("/dev/urandom")?.read_exact(&mut salt)?;
    for (q, query) in queries.into_iter().enumerate() {
        let mut sets = BTreeMap::new();
        let mut review = BTreeMap::<String, Vec<&str>>::new();
        let old_rag = baseline.join(format!("q{}-raw_bm25-4000.json", q + 1));
        if q < 4 && old_rag.try_exists()? {
            let rag = read(&old_rag)?;
            if rag["query"] != query {
                return Err("historical BM25 prompt mismatch".into());
            }
            let block = rag["context"]["memory"]
                .as_str()
                .ok_or("missing BM25 block")?;
            if bpe.encode_ordinary(block).len() > 4000 {
                return Err("BM25 exceeds cap".into());
            }
            review
                .entry(block.to_owned())
                .or_default()
                .push("historical_bm25");
        }
        // Rotate first arm. Each measurement gets a freshly reopened book.
        for offset in 0..ARMS.len() {
            let (arm, quota, mode) = ARMS[(offset + q) % ARMS.len()];
            let start = Instant::now();
            let mut book = open(copy, summary)?;
            book.store.scalability.candidates_per_lane = quota;
            book.profile.max_recall = book.profile.max_recall.max(12500);
            let open_ms = start.elapsed().as_millis() as u64;
            let start = Instant::now();
            let (memories, direct, expansion, routes, stop) = if let Some(policy) = mode {
                let (items, audit) =
                    book.remember_creative_with(query, book.profile.max_recall, policy);
                let routes = audit
                    .routes
                    .iter()
                    .map(|r| json!({"id":r.trace_id,"via":r.via,"reason":r.reason}))
                    .collect::<Vec<Value>>();
                (
                    items,
                    counts(&audit.direct),
                    audit.expansion.as_ref().map(counts),
                    routes,
                    audit.stop,
                )
            } else {
                let (items, dump) =
                    book.remember_with(query, RecallWrite::ReadOnly, RecallBias::Transfer, &[]);
                let routes = items
                    .iter()
                    .map(|r| json!({"id":r.trace_id,"reason":"direct"}))
                    .collect();
                (
                    items,
                    counts(&RecallPass::from_ranked(&dump.candidates)),
                    None,
                    routes,
                    "native",
                )
            };
            let recall_us = start.elapsed().as_micros() as u64;
            if routes.len() != memories.len() {
                return Err("route alignment failure".into());
            }
            let mut reasons = BTreeMap::<String, usize>::new();
            // Count overlap only after selection. Never use words as an admission test.
            let mut independent = BTreeSet::new();
            let mut zero_query = BTreeSet::new();
            let mut zero_both = BTreeSet::new();
            for (route, memory) in routes.iter().zip(&memories) {
                if route["id"] != memory.trace_id.as_str() {
                    return Err("route mismatch".into());
                }
                let reason = route["reason"].as_str().ok_or("missing route")?;
                *reasons.entry(reason.to_owned()).or_default() += 1;
                if matches!(
                    reason,
                    "absence_pattern"
                        | "stake_and_loss"
                        | "stake_reversal"
                        | "affective_reversal"
                        | "learned_pair"
                        | "identity_support"
                        | "belief_counterexample"
                ) {
                    let via = route["via"].as_str().ok_or("missing source")?;
                    let target = body(&book.store.traces[&memory.trace_id].core);
                    let seed = body(&book.store.traces[via].core);
                    independent.insert(memory.trace_id.as_str());
                    if !overlap(query, target) {
                        zero_query.insert(memory.trace_id.as_str());
                        if !overlap(seed, target) {
                            zero_both.insert(memory.trace_id.as_str());
                        }
                    }
                }
            }
            let ids: BTreeSet<_> = memories.iter().map(|m| m.trace_id.clone()).collect();
            if ids.len() != memories.len() {
                return Err("duplicate trace".into());
            }
            sets.insert(arm, ids);
            let texts: Vec<_> = memories.iter().map(|m| m.narrative.as_str()).collect();
            let mut budgets = Vec::new();
            let mut blocks = Vec::new();
            for cap in CAPS {
                let (block, tokens, indices) = pack(&bpe, &texts, cap);
                let mut same = None;
                let old_file = baseline.join(format!("q{}-selmem-{cap}.json", q + 1));
                if let Some(source) = original
                    .as_ref()
                    .filter(|_| q < 4 && arm == "native" && old_file.is_file())
                {
                    let old = source["contexts"]
                        .as_array()
                        .ok_or("invalid metrics")?
                        .iter()
                        .find(|r| r["arm"] == "selmem" && r["query"] == q + 1 && r["cap"] == cap)
                        .ok_or("missing original measurement")?;
                    let previous = read(&old_file)?;
                    checked += 1;
                    let equal = old["tokens"] == tokens
                        && old["items"] == indices.len()
                        && previous["query"] == query
                        && previous["context"]["memory"] == block.as_str();
                    if equal {
                        matches += 1;
                    }
                    same = Some(equal);
                }
                if cap == 4000 {
                    review.entry(block.clone()).or_default().push(arm);
                }
                let schemas: BTreeSet<_> = indices
                    .iter()
                    .filter_map(|&i| memories[i].schema.as_deref())
                    .collect();
                let in_block = |set: &BTreeSet<&str>| {
                    indices
                        .iter()
                        .filter(|&&i| set.contains(memories[i].trace_id.as_str()))
                        .count()
                };
                let indirect = indices
                    .iter()
                    .filter(|&&i| routes[i]["via"].is_string())
                    .count();
                budgets.push(json!({"cap":cap,"tokens":tokens,"items":indices.len(),
                    "indirect":indirect,"structural":in_block(&independent),
                    "no_query_terms":in_block(&zero_query),"no_query_or_seed_terms":in_block(&zero_both),
                    "schemas":schemas.len(),"original_exact_match":same}));
                blocks.push(json!({"cap":cap,"route_indices":indices,"memory":block}));
            }
            save(
                &local.join(format!("q{}-{arm}.json", q + 1)),
                &json!({"query":query,"routes":routes,"blocks":blocks}),
            )?;
            results.push(
                json!({"query":q+1,"arm":arm,"quota":quota,"open_ms":open_ms,
                "recall_us":recall_us,"direct":direct,"expansion":expansion,
                "stop":stop,"reasons":reasons,"budgets":budgets}),
            );
            eprintln!(
                "Q{} {arm}: {} episodes, {} ms",
                q + 1,
                memories.len(),
                recall_us / 1000
            );
        }
        for (name, control) in [
            ("adaptive", "native"),
            ("wide_adaptive", "wide"),
            ("associative", "native"),
            ("wide_associative", "wide"),
            ("combined", "adaptive"),
            ("wide_combined", "wide_adaptive"),
        ] {
            if !sets[control].is_subset(&sets[name]) {
                return Err("adaptive readout lost direct episodes".into());
            }
        }
        // Present identical blocks once. The hidden mapping preserves all ties.
        for (text, arms) in review {
            let mut hasher = Sha256::new();
            hasher.update(salt);
            hasher.update(q.to_le_bytes());
            hasher.update(text.as_bytes());
            let id = format!("{:x}", hasher.finalize())[..16].to_owned();
            key.push(json!({"id":id,"query":q+1,"arms":arms}));
            ballot.push(json!({"id":id,"query":query,"memory":text,
                "relevance":null,"complementarity":null,"misleading":null}));
        }
        save(
            &out.join("recall.json"),
            &json!({"completed_queries":q+1,
            "native_exact_matches":matches,"checked":checked,"expected_matches":16,"results":results}),
        )?;
    }
    ballot.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    save(&local.join("blind-4k.json"), &Value::Array(ballot))?;
    save(&local.join("key.json"), &Value::Array(key))?;
    if matches != 16 {
        eprintln!("WARNING: {matches} exact matches, {checked}/16 originals checked. Review before interpretation.");
    }
    Ok(())
}

const OBSERVATIONS: [&str; 16] = [
    "I promised Theo to deliver the finished orchard canvas on Friday.",
    "At sunrise the blue shadows made the old wall look warm.",
    "A carpenter lent me a narrow board for a small portrait.",
    "The grocer let me pay for bread a day late.",
    "My first charcoal outline vanished under the oil.",
    "While I worked in the field the wind carried off my hat.",
    "I traded a sketch for two sheets of paper.",
    "A visitor recognized the house by its chimney alone.",
    "A broken latch let rain into the studio.",
    "At the bridge I learned to simplify distant figures.",
    "I turned a failed drawing over and drew on the back.",
    "The evening train arrived before the lamps were lit.",
    "A neighbour brought back the borrowed chair.",
    "I could see the outline clearly when I stepped back.",
    "I wrote down the price of brushes before leaving the shop.",
    "I decided to let the wet canvas dry overnight.",
];

// Ignore process-specific new IDs. Hash sorted persisted content, never archive text.
fn state_signature(copy: &Path) -> Result<String> {
    let book = SelectiveMemory::open_paged(copy, EntityProfile::new("lifetime-v1"))?;
    if book.sleep_in_progress() {
        return Err("uncommitted night".into());
    }
    let store = &book.store;
    let mut rows = Vec::new();
    for t in store.traces.values() {
        rows.push(
            json!([
                "trace",
                t.created_at,
                t.core,
                t.gist,
                t.schema,
                format!("{:?}", t.status),
                t.valence.to_bits(),
                t.arousal.to_bits(),
                t.access.to_bits(),
                t.anchor.to_bits(),
                t.fidelity.to_bits(),
                t.self_relevance.to_bits(),
                t.confidence.to_bits(),
                t.rehearsals,
                t.suppressed,
                t.last_recalled_at,
                t.last_consolidated_at,
                t.personal.role.token(),
                t.personal.retired,
                t.drifts.len(),
                t.operations.len()
            ])
            .to_string(),
        );
    }
    for a in store.axioms.values() {
        let mut support: Vec<_> = a
            .support_trace_ids
            .iter()
            .map(|id| store.traces.get(id).map(|t| t.core.as_str()))
            .collect();
        support.sort_unstable();
        rows.push(
            json!([
                "axiom",
                a.statement,
                a.schema,
                format!("{:?}", a.layer),
                a.strength.to_bits(),
                a.valence.to_bits(),
                a.superseded_by.is_some(),
                support
            ])
            .to_string(),
        );
    }
    for c in store.centers.values() {
        rows.push(
            json!([
                "center",
                c.schema,
                c.core,
                c.valence.to_bits(),
                c.weight.to_bits()
            ])
            .to_string(),
        );
    }
    rows.push(
        json!([
            "clock",
            book.clock.jump,
            store.last_deep_at,
            store.pending_night.len(),
            store.archives.len()
        ])
        .to_string(),
    );
    rows.sort_unstable();
    Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(&rows)?)))
}

fn night(
    copy: &Path,
    out: &Path,
    summary: &Value,
    name: &str,
    count: usize,
    force: bool,
    optimized: bool,
) -> Result<Value> {
    let mut book = open(copy, summary)?;
    let start = Instant::now();
    let mut admitted = 0;
    for text in &OBSERVATIONS[..count] {
        let mut input = selmem::EncodeInput::new(text);
        input.source = "chronological correspondence";
        if book.live_with(input).kept {
            admitted += 1;
        }
    }
    let intake_us = start.elapsed().as_micros() as u64;
    book.advance_hours(24.0);
    let mut stream = File::create(out.join(format!("{name}.jsonl")))?;
    let mut phases = BTreeMap::<&str, [u64; 6]>::new();
    let mut total_us = 0;
    let mut compute_us = 0;
    let mut save_us = 0;
    let mut page_us = 0;
    let mut steps = 0usize;
    let kind = loop {
        let p = if optimized {
            book.sleep_step_profiled(2048, force)?
        } else {
            book.sleep_step_reference(2048, force)?
        };
        let s = &p.step;
        let us = |d: std::time::Duration| d.as_micros() as u64;
        let compute = us(p.compute);
        let save = us(p.pre_save) + us(p.post_save);
        let page = us(p.pre_page) + us(p.post_page);
        let total = us(p.total);
        let row = phases.entry(s.phase).or_default();
        row[0] += 1;
        row[1] += s.processed as u64;
        row[2] += compute;
        row[3] += save;
        row[4] += page;
        row[5] += total;
        compute_us += compute;
        save_us += save;
        page_us += page;
        total_us += total;
        steps += 1;
        writeln!(
            stream,
            "{}",
            json!({
                "step":steps, "phase":s.phase, "kind":s.kind.as_str(),
                "processed":s.processed, "remaining":s.remaining, "completed":s.completed,
                "weathered":s.weathered, "faded":s.faded, "rewritten":s.rewritten,
                "merged":s.merged, "released":s.released,
                "setup_us":us(p.setup), "compute_us":compute, "total_us":total,
                "pre_save_us":us(p.pre_save), "post_save_us":us(p.post_save),
                "pre_page_us":us(p.pre_page), "post_page_us":us(p.post_page)
            })
        )?;
        if steps.is_multiple_of(100) || s.completed {
            eprintln!(
                "{name} | {} | step {steps} | {} s total",
                s.phase,
                total_us / 1_000_000
            );
        }
        if s.completed {
            break s.kind.as_str();
        }
    };
    let after = book.store.traces.len();
    drop(book);
    let signature = state_signature(copy)?;
    Ok(
        json!({"case":name,"optimized":optimized,"signature":signature,"offered":count,"admitted":admitted,"forced_deep":force,
        "kind":kind,"steps":steps,"intake_us":intake_us,"compute_us":compute_us,
        "save_us":save_us,"page_us":page_us,"total_us":total_us,
        "phase_fields":["steps","processed","compute_us","save_us","page_us","total_us"],
        "phases":phases,"traces_after":after}),
    )
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 3
        || !matches!(
            args[2].as_str(),
            "compare" | "profile" | "all" | "prepare" | "sweep" | "depth" | "focus"
        )
    {
        return Err(
            "recall-lab REPLAY_DIR FRESH_OUT compare|profile|all|prepare|sweep|depth|focus".into(),
        );
    }
    let sweeping = matches!(args[2].as_str(), "sweep" | "depth" | "focus");
    let replay = Path::new(&args[0]);
    let out = Path::new(&args[1]);
    let source = replay.join("memory.sqlite");
    let summary = read(&replay.join("summary.json"))?;
    if summary["status"] != "OFFLINE_CONTEXTS_ONLY"
        || summary["nights"] != 903
        || summary["sqlite_bytes"] != fs::metadata(&source)?.len()
    {
        return Err("expected a complete Lifetime run and its original SQLite file".into());
    }
    check_closed(&source)?;
    let hash = sha(&source)?;
    if sweeping {
        sweep::validate(&hash, &summary)?;
    }
    fs::create_dir(out)?;
    let metrics = out.join("metrics");
    fs::create_dir(&metrics)?;
    save(
        &metrics.join("input.json"),
        &json!({
            "protocol":"recall-lab-v2","mode":args[2],"source_sha256":hash,
            "binary_sha256":sha(&std::env::current_exe()?)?,
            "events":summary["events"],"traces":summary["stored_traces"],
            "budgets": if args[2] == "focus" { focus::BUDGETS.as_slice() } else if sweeping { sweep::BUDGETS.as_slice() } else { CAPS.as_slice() },"actor_calls":0
        }),
    )?;
    let copy = out.join("working.sqlite");
    if args[2] != "profile" {
        snapshot(&source, &copy, &hash)?;
        if args[2] == "focus" {
            focus::run(&copy, out, &summary)?;
        } else if args[2] == "depth" {
            depth::run(&copy, out, &summary)?;
        } else if sweeping {
            sweep::run(&copy, replay, out, &summary)?;
        } else if args[2] == "prepare" {
            actor::prepare(&copy, replay, out, &summary)?;
        } else {
            compare(&copy, replay, out, &summary)?;
        }
        check_closed(&copy)?;
        if sha(&copy)? != hash {
            return Err("readout changed the snapshot".into());
        }
        fs::remove_file(&copy)?;
        if !sweeping && args[2] != "prepare" {
            fs::rename(out.join("recall.json"), metrics.join("recall.json"))?;
        }
    }
    if matches!(args[2].as_str(), "all" | "profile") {
        let mut reports = Vec::new();
        for (case, offered, force) in [
            ("idle", 0, false),
            ("idle_deep", 0, true),
            ("one", 1, false),
            ("batch", 16, false),
        ] {
            let optimized_first = matches!(case, "idle" | "one");
            let mut pair = BTreeMap::new();
            for optimized in [optimized_first, !optimized_first] {
                snapshot(&source, &copy, &hash)?;
                let arm = if optimized { "batched" } else { "reference" };
                let name = format!("{case}-{arm}");
                let report = night(&copy, &metrics, &summary, &name, offered, force, optimized)?;
                check_closed(&copy)?;
                fs::remove_file(&copy)?;
                pair.insert(arm, report);
            }
            let a = &pair["reference"];
            let b = &pair["batched"];
            let same = a["admitted"] == b["admitted"]
                && a["kind"] == b["kind"]
                && a["signature"] == b["signature"];
            let ratio = a["total_us"].as_f64().unwrap() / b["total_us"].as_f64().unwrap().max(1.0);
            eprintln!("{case} | matched state: {same} | elapsed ratio: {ratio:.2}");
            reports.push(json!({"case":case,"matched_state":same,
                "speedup_if_matched":same.then_some(ratio),"arms":pair}));
            save(&metrics.join("nights.json"), &json!(reports))?;
        }
    }
    check_closed(&source)?;
    if sha(&source)? != hash {
        return Err("source changed while running".into());
    }
    save(
        &metrics.join("complete.json"),
        &json!({"source_unchanged":true,"mode":args[2]}),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_caps() -> Result<()> {
        let bpe = cl100k_base()?;
        let texts = ["red", "a long line of words", "blue"];
        assert!(pack(&bpe, &texts, 0).2.is_empty());
        assert_eq!(pack(&bpe, &texts, 3).2, vec![0, 2]);
        Ok(())
    }

    #[test]
    fn isolated_step_survives_reopen() -> Result<()> {
        let dir = std::env::temp_dir().join(format!(
            "recall-lab-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        fs::create_dir(&dir)?;
        let source = dir.join("original.sqlite");
        let copy = dir.join("copy.sqlite");
        let open_test = |path: &Path| SelectiveMemory::open_paged(path, EntityProfile::new("test"));
        let mut book = open_test(&source)?;
        book.clock.origin_real = 4_102_444_800;
        book.clock.jump = 903 * 86400;
        book.live_log("copper lanterns at the station");
        book.live_log("copper lanterns above an orchard");
        book.checkpoint_paged()?;
        let summary = json!({"events":2,"stored_traces":book.store.traces.len(),
            "archives":book.store.archives.len(),"axioms":book.store.axioms.len(),
            "queries":["station","orchard","copper","fountain"]});
        drop(book);
        let hash = sha(&source)?;
        File::create(dir.join("original.sqlite-wal"))?;
        assert!(snapshot(&source, &copy, &hash).is_err());
        fs::remove_file(dir.join("original.sqlite-wal"))?;
        snapshot(&source, &copy, &hash)?;
        assert!(snapshot(&source, &copy, &hash).is_err());
        compare(&copy, &dir, &dir, &summary)?;
        assert_eq!(sha(&copy)?, hash);
        let stats = read(&dir.join("recall.json"))?;
        assert_eq!(stats["results"].as_array().unwrap().len(), 8 * ARMS.len());
        assert_eq!(stats["checked"], 0);
        let key = read(&dir.join("private/key.json"))?;
        let arms: usize = key
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["arms"].as_array().unwrap().len())
            .sum();
        assert_eq!(arms, 8 * ARMS.len());
        let control = dir.join("control.sqlite");
        let fast = dir.join("fast.sqlite");
        snapshot(&source, &control, &hash)?;
        snapshot(&source, &fast, &hash)?;
        let a = night(&control, &dir, &summary, "reference", 0, true, false)?;
        let b = night(&fast, &dir, &summary, "batched", 0, true, true)?;
        assert_eq!(a["signature"], b["signature"]);
        assert_eq!(a["phases"]["rewrite"][1], 2);
        assert_eq!(b["phases"]["rewrite"][1], 0);
        let mut book = open_test(&copy)?;
        assert!(book.sleep_step_profiled(0, false).is_err());
        book.advance_hours(24.0);
        let p = book.sleep_step_profiled(2048, true)?;
        assert!(
            p.total >= p.setup + p.pre_save + p.pre_page + p.compute + p.post_save + p.post_page
        );
        assert!(!p.step.completed);
        drop(book);
        let mut book = open_test(&copy)?;
        assert!(book.sleep_in_progress());
        while book.sleep_in_progress() {
            book.sleep_step(2048, false)?;
        }
        drop(book);
        assert_eq!(sha(&source)?, hash);
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
