//! Offline, synthetic storage/recall benchmark. No API calls or external crates.
//! Trace seeding is intentionally separate from admission timing.
use selmem::{
    Channel, Embedder, EncodeInput, EntityProfile, HashEmbedder, RecallBias, RecallWrite,
    ScalabilityOptions, SelectiveMemory,
};
use std::path::PathBuf;
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let value = |key: &str| {
        args.iter()
            .position(|a| a == key)
            .and_then(|i| args.get(i + 1))
            .map(String::as_str)
    };
    let count: usize = value("--count").unwrap_or("10000").parse()?;
    let samples: usize = value("--samples").unwrap_or("5").parse()?;
    let mode = value("--mode").unwrap_or("adaptive");
    if count == 0 || samples == 0 || !matches!(mode, "exact" | "adaptive" | "paged") {
        return Err("usage: selmem-scale --count N --samples N --mode exact|adaptive|paged [--db NEW.db] [--sleep]".into());
    }
    let path = value("--db").map(PathBuf::from);
    if mode == "paged" && path.is_none() {
        return Err("paged mode requires --db NEW.db".into());
    }
    if path.as_ref().is_some_and(|p| p.exists()) {
        return Err("--db must name a new file".into());
    }
    if path.as_ref().is_some_and(|p| {
        !matches!(
            p.extension().and_then(|s| s.to_str()),
            Some("db" | "sqlite" | "sqlite3")
        )
    }) {
        return Err("--db must have a SQLite extension".into());
    }
    let mut memory = SelectiveMemory::new(EntityProfile::new("scale")).detach_clock();
    if mode != "exact" {
        memory.set_scalability(ScalabilityOptions::adaptive());
    }
    let mut event = EncodeInput::new("Gallery specimen benchmark.");
    event.channel = Channel::World;
    event.permanence = 1.0;
    let id = memory.live_with(event).trace_id.ok_or("fixture rejected")?;
    let template = memory.store.traces.get(&id).unwrap().clone();
    memory.store.traces.clear();
    memory.store.archives.clear();
    memory.store.pending_night.clear();
    let start = Instant::now();
    for i in 0..count {
        let mut trace = template.clone();
        let text = format!("Gallery specimen token{i:09}.");
        trace.id = format!("bench_{i:016x}");
        trace.gist = text.clone();
        trace.core = text.clone();
        trace.reality.claim = text.clone();
        trace.semantic.claim = text.clone();
        trace.interpretation.statement = text.clone();
        trace.embedding = HashEmbedder.embed(&text);
        trace.cues = vec![format!("token{i:09}")];
        trace.schema = Some("benchmark".into());
        if mode == "paged" {
            trace.status = selmem::TraceStatus::Cold;
        }
        trace.archive_id = None;
        trace.observation_id = None;
        trace.operations.clear();
        trace.drifts.clear();
        memory.store.traces.insert(trace.id.clone(), trace);
    }
    println!(
        "mode={mode} traces={count} seed_ms={}",
        start.elapsed().as_millis()
    );
    if mode == "paged" {
        let path = path.as_ref().unwrap();
        memory.path = Some(path.clone());
        memory.checkpoint_paged()?;
        drop(memory);
        let start = Instant::now();
        memory = SelectiveMemory::open_paged(path, EntityProfile::new("scale"))?;
        println!(
            "paged_open_ms={} resident={} logical={}",
            start.elapsed().as_millis(),
            memory.store.traces.resident_len(),
            memory.store.traces.len()
        );
    }
    for i in 0..samples {
        let index = count - 1 - i % count;
        let query = format!("token{index:09}");
        let expected = format!("bench_{index:016x}");
        let start = Instant::now();
        let (_, dump) =
            memory.remember_with(&query, RecallWrite::ReadOnly, RecallBias::Observed, &[]);
        println!(
            "recall sample={i} ms={} candidates={} hit={}",
            start.elapsed().as_millis(),
            dump.candidates.len(),
            dump.selected.contains(&expected)
        );
    }
    // Isolate normal admission from synthetic seeding; avoid constructing a
    // full clique for the baseline. This timing includes all appraisals.
    memory.store.skip_cue_links = true;
    let mut event = EncodeInput::new("Ultraviolet prism inspected by a curator.");
    event.channel = Channel::World;
    event.permanence = 1.0;
    let start = Instant::now();
    let decision = memory.live_with(event);
    println!(
        "admission_ms={} kept={}",
        start.elapsed().as_millis(),
        decision.kept
    );
    if let Some(path) = path {
        memory.path = Some(path.clone());
        let start = Instant::now();
        memory.save()?;
        println!(
            "initial_save_ms={} bytes={}",
            start.elapsed().as_millis(),
            std::fs::metadata(&path)?.len()
        );
        memory.pin("bench_0000000000000000");
        let start = Instant::now();
        memory.save()?;
        println!(
            "delta_save_ms={} bytes={}",
            start.elapsed().as_millis(),
            std::fs::metadata(&path)?.len()
        );
    }
    if args.iter().any(|a| a == "--sleep") && mode == "paged" {
        loop {
            let start = Instant::now();
            let step = memory.sleep_step(256, true)?;
            println!(
                "phase={} ms={} processed={} remaining={} resident={} complete={}",
                step.phase,
                start.elapsed().as_millis(),
                step.processed,
                step.remaining,
                memory.store.traces.resident_len(),
                step.completed
            );
            if step.completed {
                break;
            }
        }
    } else if args.iter().any(|a| a == "--sleep") {
        let start = Instant::now();
        let report = memory.sleep();
        println!(
            "sleep_ms={} faded={} rewritten={} merged={}",
            start.elapsed().as_millis(),
            report.faded,
            report.rewritten,
            report.merged
        );
    }
    if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
        if let Some(peak) = status.lines().find(|line| line.starts_with("VmHWM:")) {
            println!("peak_resident_memory {peak}");
        }
    }
    Ok(())
}
