//! Offline longitudinal replay. See LIFETIME.md for the recovery protocol.
#[allow(dead_code)]
#[path = "../bm25.rs"]
mod bm25;

use selmem::{EncodeInput, EntityProfile, RecallBias, RecallWrite, SelectiveMemory};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::Write,
    path::Path,
    time::Instant,
};
use tiktoken_rs::{cl100k_base, CoreBPE};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const DAY: u64 = 86_400;
// MemoryClock::now saturates wall time minus origin at zero. Use a fixed
// future epoch so downtime and throughput cannot change simulated ages.
const EPOCH: u64 = 4_102_444_800;
const UNITS: usize = 2048;
const BUDGETS: [usize; 4] = [4000, 16000, 64000, 100000];
const CUTS: [usize; 4] = [1000, 5000, 8595, 10000];
const QUESTIONS: [&str; 4] = [
    "What was the most recent arrangement with Theo for money and painting supplies? Distinguish requests from confirmations.",
    "Which ideas about colour and contrast came from other painters? Attribute each idea and distinguish it from personal experience.",
    "Design a three-colour work for an industrial railway station. It must read from a moving train and reward a second look on foot.",
    "Two collaborators disagree about sharing a studio. Propose a reversible first step that protects the friendship and the work.",
];

#[derive(Deserialize)]
struct Event {
    event_id: String,
    period: usize,
    sender: String,
    recipient: String,
    text: String,
}

struct Row {
    period: usize,
    document: String,
    tokens: usize,
    missing_attribution: bool,
}

fn parse(input: &str, bpe: &CoreBPE) -> Result<Vec<Row>> {
    let mut rows = Vec::new();
    let mut previous = 0;
    for (i, line) in input.lines().enumerate() {
        let e: Event = serde_json::from_str(line)?;
        if e.event_id != format!("e{:08}", i + 1)
            || e.period == 0
            || e.period < previous
            || e.period > previous + 1
            || e.text.trim().is_empty()
        {
            return Err(format!("invalid mixed stream at line {}", i + 1).into());
        }
        previous = e.period;
        let sender = e.sender.trim();
        let recipient = e.recipient.trim();
        rows.push(Row {
            period: e.period,
            tokens: bpe.encode_ordinary(&e.text).len(),
            missing_attribution: sender.is_empty() || recipient.is_empty(),
            document: format!(
                "{} to {}: {}",
                if sender.is_empty() {
                    "[unknown sender]"
                } else {
                    sender
                },
                if recipient.is_empty() {
                    "[unknown recipient]"
                } else {
                    recipient
                },
                e.text
            ),
        });
    }
    if rows.is_empty() {
        return Err("empty corpus".into());
    }
    Ok(rows)
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

fn atomic(path: &Path, value: &impl Serialize) -> Result<()> {
    let tmp = path.with_extension("tmp");
    let mut file = File::create(&tmp)?;
    serde_json::to_writer_pretty(&mut file, value)?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    fs::rename(tmp, path)?;
    File::open(path.parent().unwrap())?.sync_all()?;
    Ok(())
}

fn kib(field: &str) -> Option<u64> {
    fs::read_to_string("/proc/self/status")
        .ok()?
        .lines()
        .find_map(|s| s.strip_prefix(field))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

// Encode each ranked item once. Verify the whole joined block because BPE
// boundaries can change when items are concatenated.
fn contexts<'a>(
    bpe: &CoreBPE,
    ranked: impl IntoIterator<Item = &'a str>,
    budgets: &[usize],
) -> Vec<Value> {
    let items: Vec<_> = ranked
        .into_iter()
        .filter(|s| !s.trim().is_empty())
        .map(|s| (s, bpe.encode_ordinary(s).len()))
        .collect();
    let separator = bpe.encode_ordinary("\n\n").len();
    budgets
        .iter()
        .map(|&cap| {
            let mut selected = Vec::new();
            let mut used = 0;
            for &(s, n) in &items {
                let cost = if selected.is_empty() {
                    n
                } else {
                    n + separator
                };
                if used + cost <= cap {
                    selected.push(s);
                    used += cost;
                }
            }
            loop {
                let block = selected.join("\n\n");
                let tokens = bpe.encode_ordinary(&block).len();
                if tokens <= cap {
                    break json!({"cap":cap,"tokens":tokens,"items":selected.len(),"memory":block});
                }
                selected.pop();
            }
        })
        .collect()
}

fn probe(
    out: &Path,
    rows: &[Row],
    memory: &mut SelectiveMemory,
    bpe: &CoreBPE,
    stage: &str,
) -> Result<()> {
    let dir = out.join(format!("{}-{stage}", rows.len()));
    fs::create_dir_all(&dir)?;
    let start = Instant::now();
    let raw = bm25::Bm25::new(rows.iter().map(|r| r.document.clone()).collect());
    let build_us = start.elapsed().as_micros() as u64;
    let original = memory.profile.max_recall;
    memory.profile.max_recall = original.max(12500);
    let mut metrics = Vec::new();
    for (i, query) in QUESTIONS.iter().enumerate() {
        let start = Instant::now();
        let recalled = memory
            .remember_with(query, RecallWrite::ReadOnly, RecallBias::Transfer, &[])
            .0;
        let recall_us = start.elapsed().as_micros() as u64;
        memory.evict_cold_reads();
        let start = Instant::now();
        let ranked = raw.ranked(query);
        let rank_us = start.elapsed().as_micros() as u64;
        for (arm, us, blocks) in [
            (
                "selmem",
                recall_us,
                contexts(bpe, recalled.iter().map(|m| m.narrative.as_str()), &BUDGETS),
            ),
            ("raw_bm25", rank_us, contexts(bpe, ranked, &BUDGETS)),
        ] {
            for block in blocks {
                let name = format!("q{}-{arm}-{}.json", i + 1, block["cap"]);
                metrics.push(json!({"file":name,"arm":arm,"query":i+1,"retrieval_us":us,
                    "tokens":block["tokens"],"cap":block["cap"],"items":block["items"]}));
                atomic(
                    &dir.join(name),
                    &json!({"query":query,"arm":arm,"context":block}),
                )?;
            }
        }
    }
    memory.profile.max_recall = original;
    atomic(
        &dir.join("metrics.json"),
        &json!({"stage":stage,"events":rows.len(),
        "period":rows.last().unwrap().period,"body_tokens":rows.iter().map(|r|r.tokens).sum::<usize>(),
        "stored_traces":memory.store.traces.len(),"bm25_build_us":build_us,
        "process_peak_kib":kib("VmHWM:"),"contexts":metrics}),
    )
}

#[derive(Serialize, Deserialize)]
struct Intake {
    period: usize,
    events: usize,
    admitted: usize,
    body_tokens: usize,
    intake_us: u64,
    probe_ms: u64,
}

fn ingest(
    rows: &[Row],
    from: usize,
    end: usize,
    memory: &mut SelectiveMemory,
    out: &Path,
    bpe: &CoreBPE,
) -> Result<Intake> {
    let mut stats = Intake {
        period: rows[from].period,
        events: end,
        admitted: 0,
        body_tokens: 0,
        intake_us: 0,
        probe_ms: 0,
    };
    for (i, row) in rows.iter().enumerate().take(end).skip(from) {
        let start = Instant::now();
        let mut input = EncodeInput::new(&row.document);
        input.source = "chronological correspondence";
        if memory.live_with(input).kept {
            stats.admitted += 1;
        }
        stats.intake_us += start.elapsed().as_micros() as u64;
        stats.body_tokens += row.tokens;
        if CUTS.contains(&(i + 1)) {
            let start = Instant::now();
            probe(out, &rows[..=i], memory, bpe, "intake")?;
            stats.probe_ms += start.elapsed().as_millis() as u64;
        }
    }
    Ok(stats)
}

fn open_book(path: &Path) -> Result<SelectiveMemory> {
    let profile = || EntityProfile::new("lifetime-v1");
    if !path.exists() {
        let tmp = path.with_file_name("initial.sqlite");
        if tmp.exists() {
            return Err("interrupted initialization; inspect initial.sqlite or use a fresh output directory".into());
        }
        let mut book = SelectiveMemory::open_paged(&tmp, profile())?;
        book.clock.origin_real = EPOCH;
        book.clock.scale = 1;
        book.checkpoint_paged()?;
        drop(book);
        fs::rename(tmp, path)?;
        File::open(path.parent().unwrap())?.sync_all()?;
    }
    let book = SelectiveMemory::open_paged(path, profile())?;
    if book.clock.origin_real != EPOCH
        || !book.clock.jump.is_multiple_of(DAY)
        || book.clock.now() != EPOCH + book.clock.jump
    {
        return Err("unexpected replay clock".into());
    }
    Ok(book)
}

// sleep_step commits twice. A crash between those commits can leave
// today's events durable without a pending night. Persist a witness after
// step one and before the finishing step so this case is distinguishable.
fn finish_night(book: &mut SelectiveMemory, witness: &Path) -> Result<()> {
    if !witness.exists() {
        if !book.sleep_in_progress() && book.sleep_step(UNITS, false)?.completed {
            return Err("expected a multi-stage incremental night".into());
        }
        atomic(witness, &true)?;
    }
    while book.sleep_in_progress() {
        book.sleep_step(UNITS, false)?;
    }
    Ok(())
}

fn replay(rows: &[Row], out: &Path, bpe: &CoreBPE) -> Result<()> {
    let db = out.join("memory.sqlite");
    let nights = out.join("nights");
    fs::create_dir_all(&nights)?;
    if !db.exists() && fs::read_dir(&nights)?.next().is_some() {
        return Err("missing replay database".into());
    }
    let mut book = open_book(&db)?;
    let total = rows.last().unwrap().period;
    let committed = (book.clock.jump / DAY) as usize;
    if committed > total || (committed == 0 && book.sleep_in_progress()) {
        return Err("clock outside input".into());
    }
    let mut from = 0;
    let mut admitted = 0;
    let mut body_tokens = 0;
    let mut intake_us = 0u64;
    let mut sleep_ms = 0u64;
    let mut interrupted = 0;
    let mut peak = None::<u64>;
    for period in 1..=total {
        let end = from
            + rows[from..]
                .iter()
                .take_while(|r| r.period == period)
                .count();
        let log = nights.join(format!("{period:04}.json"));
        let plan = nights.join(format!("{period:04}-intake.json"));
        let witness = nights.join(format!("{period:04}-started.json"));
        let stats: Intake = if period <= committed {
            read(&plan)?
        } else {
            if book.sleep_in_progress()
                || book.clock.jump != (period - 1) as u64 * DAY
                || log.exists()
                || witness.exists()
            {
                return Err(format!("inconsistent replay at period {period}").into());
            }
            let stats = ingest(rows, from, end, &mut book, out, bpe)?;
            atomic(&plan, &stats)?;
            book.advance_hours(24.0);
            stats
        };
        if stats.period != period || stats.events != end || stats.admitted > end - from {
            return Err(format!("intake mismatch at period {period}").into());
        }
        admitted += stats.admitted;
        body_tokens += stats.body_tokens;
        intake_us += stats.intake_us;
        if !log.exists() {
            if period < committed {
                return Err(format!("missing completed period {period}").into());
            }
            let start = Instant::now();
            finish_night(&mut book, &witness)?;
            let elapsed = start.elapsed().as_millis() as u64;
            atomic(
                &log,
                &json!({
                    "period":period, "events":end, "admitted":admitted, "body_tokens":body_tokens,
                    "stored_traces":book.store.traces.len(), "axioms":book.store.axioms.len(),
                    "archives":book.store.archives.len(), "sqlite_bytes":fs::metadata(&db)?.len(),
                    "rss_kib":kib("VmRSS:"), "process_peak_kib":kib("VmHWM:"),
                    "intake_us":stats.intake_us, "probe_ms":stats.probe_ms,
                    "sleep_and_checkpoint_ms":elapsed, "resumed_night":period == committed
                }),
            )?;
            if period.is_multiple_of(10)
                || period == total
                || CUTS.iter().any(|&n| from < n && n <= end)
            {
                eprintln!("Night {period}/{total} | {end} events | {admitted} admitted | {} traces | {elapsed} ms sleep + SQLite",
                    book.store.traces.len());
            }
        }
        let record: Value = read(&log)?;
        if record["events"] != end
            || record["admitted"] != admitted
            || (period == committed && book.sleep_in_progress())
        {
            return Err(format!("night mismatch at period {period}").into());
        }
        sleep_ms += record["sleep_and_checkpoint_ms"]
            .as_u64()
            .ok_or("missing duration")?;
        if record["resumed_night"] == true {
            interrupted += 1;
        }
        peak = peak.max(record["process_peak_kib"].as_u64());
        from = end;
    }
    if admitted == 0 || book.store.traces.is_empty() || book.sleep_in_progress() {
        return Err("no usable completed memory".into());
    }
    probe(out, rows, &mut book, bpe, "final")?;
    let summary = json!({
        "status":"OFFLINE_CONTEXTS_ONLY", "http_calls":0, "events":from,
        "body_tokens":body_tokens, "admitted_events":admitted, "nights":total,
        "incomplete_attribution_events":rows.iter().filter(|r| r.missing_attribution).count(),
        "stored_traces":book.store.traces.len(), "archives":book.store.archives.len(),
        "axioms":book.store.axioms.len(), "sqlite_bytes":fs::metadata(db)?.len(),
        "peak_kib":peak.max(kib("VmHWM:")), "intake_us":intake_us,
        "sleep_and_checkpoint_ms":sleep_ms, "partial_sleep_timings":interrupted,
        "budgets":BUDGETS, "queries":QUESTIONS, "intake_cuts":CUTS
    });
    atomic(&out.join("summary.json"), &summary)?;
    println!("{}", serde_json::to_string_pretty(&summary)?);
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 2 {
        return Err("usage: lifetime CORPUS_DIR RUN_DIR".into());
    }
    let corpus = Path::new(&args[0]);
    let out = Path::new(&args[1]);
    let manifest: Value = read(&corpus.join("manifest.json"))?;
    let text = fs::read_to_string(corpus.join("stream-mixed.jsonl"))?;
    let hash = digest(text.as_bytes());
    if manifest["mode"] != "available"
        || manifest["seed"] != 42
        || manifest["selected_letters"] != 903
        || manifest["files"]["stream-mixed.jsonl"] != hash
    {
        return Err(
            "expected the pinned available-mode corpus, seed 42, 903 letters and matching SHA-256"
                .into(),
        );
    }
    let bpe = cl100k_base()?;
    let rows = parse(&text, &bpe)?;
    let tokens: usize = rows.iter().map(|r| r.tokens).sum();
    if rows.len() < 10000
        || rows.last().unwrap().period != 903
        || manifest["source_tokens"].as_u64().ok_or("source tokens")?
            + manifest["noise_tokens"].as_u64().ok_or("noise tokens")?
            != tokens as u64
    {
        return Err("incomplete corpus or inconsistent token accounting".into());
    }
    eprintln!(
        "{} events, {tokens} body tokens, 903 periods. No model calls.",
        rows.len()
    );
    fs::create_dir_all(out)?;
    let id = out.join("identity.json");
    let identity = json!({"protocol":"lifetime-v1","stream_sha256":hash,
        "binary_sha256":digest(&fs::read(std::env::current_exe()?)?),
        "events":rows.len(),"body_tokens":tokens,"manifest":manifest});
    if id.exists() {
        if read::<Value>(&id)? != identity {
            return Err("input or executable changed; use a fresh run directory".into());
        }
    } else {
        if fs::read_dir(out)?.next().is_some() {
            return Err("unidentified nonempty output directory".into());
        }
        atomic(&id, &identity)?;
    }
    if out.join("summary.json").exists() {
        let summary: Value = read(&out.join("summary.json"))?;
        println!("{}", serde_json::to_string_pretty(&summary)?);
        return Ok(());
    }
    replay(&rows, out, &bpe)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_gaps_and_empty_bodies() -> Result<()> {
        let bpe = cl100k_base()?;
        let row =
            r#"{"event_id":"e00000001","period":1,"sender":"A","recipient":"B","text":"ink"}"#;
        assert_eq!(parse(row, &bpe)?[0].document, "A to B: ink");
        let missing = parse(&row.replace("\"B\"", "\"\""), &bpe)?;
        assert!(missing[0].missing_attribution);
        assert_eq!(missing[0].document, "A to [unknown recipient]: ink");
        assert!(parse(&format!("{row}\n{row}"), &bpe).is_err());
        assert!(parse(&row.replace(":1,", ":2,"), &bpe).is_err());
        assert!(parse(&row.replace("ink", " "), &bpe).is_err());
        Ok(())
    }

    #[test]
    fn caps_include_separators_and_skip_oversized_items() -> Result<()> {
        let bpe = cl100k_base()?;
        let blocks = contexts(&bpe, ["a much longer line", "red", "blue"], &[0, 1, 3, 100]);
        assert_eq!(blocks[1]["memory"], "red");
        assert_eq!(blocks[2]["memory"], "red\n\nblue");
        for block in blocks {
            let actual = bpe.encode_ordinary(block["memory"].as_str().unwrap()).len();
            assert_eq!(block["tokens"], actual);
            assert!(actual <= block["cap"].as_u64().unwrap() as usize);
        }
        Ok(())
    }

    #[test]
    fn reopens_preflight_pending_and_finished_nights() -> Result<()> {
        let dir = std::env::temp_dir().join(format!(
            "selmem-lifetime-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        fs::create_dir(&dir)?;
        let db = dir.join("memory.sqlite");
        let marker = dir.join("started.json");
        let mut book = open_book(&db)?;
        book.live("I promised Theo to send my painting of the orchard tomorrow.");
        book.advance_hours(24.0);
        book.checkpoint_paged()?;
        drop(book);
        let mut book = open_book(&db)?;
        assert_eq!(book.clock.jump, DAY);
        assert!(!book.sleep_in_progress());
        assert!(!book.sleep_step(UNITS, false)?.completed);
        drop(book);
        let mut book = open_book(&db)?;
        assert!(book.sleep_in_progress());
        finish_night(&mut book, &marker)?;
        assert!(marker.exists());
        drop(book);
        let mut book = open_book(&db)?;
        assert!(!book.sleep_in_progress());
        let before = digest(&fs::read(&db)?);
        finish_night(&mut book, &marker)?;
        assert_eq!(before, digest(&fs::read(&db)?));
        book.advance_hours(24.0);
        book.checkpoint_paged()?;
        drop(book);
        let mut book = open_book(&db)?;
        finish_night(&mut book, &dir.join("second.json"))?;
        assert_eq!(book.clock.jump, 2 * DAY);
        assert!(!book.sleep_in_progress());
        drop(book);
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
