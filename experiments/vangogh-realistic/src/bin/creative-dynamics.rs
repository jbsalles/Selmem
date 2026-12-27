//! Compare three projections on the same post-night snapshot. No model calls.
use selmem::{
    CreativeDynamics, CreativeFocus, CreativeRequest, CreativeTransform, EncodeInput,
    EntityProfile, SelectiveMemory,
};
use std::error::Error;
use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::time::Instant;

const BRIEFS: &str = include_str!("../../creative-64k/briefs.txt");

fn copy_closed(src: &Path, dst: &Path) -> Result<(), Box<dyn Error>> {
    let source = src.canonicalize()?;
    let check = || -> Result<(), Box<dyn Error>> {
        for suffix in ["-wal", "-shm", "-journal"] {
            let mut sidecar = source.as_os_str().to_owned();
            sidecar.push(suffix);
            if Path::new(&sidecar).try_exists()? {
                return Err(
                    "SQLite sidecar found. Close the writer and use a clean snapshot.".into(),
                );
            }
        }
        Ok(())
    };
    check()?;
    let mut input = fs::File::open(&source)?;
    let before = input.metadata()?;
    let mut magic = [0; 16];
    input.read_exact(&mut magic)?;
    if &magic != b"SQLite format 3\0" {
        return Err("expected a SQLite file".into());
    }
    let mut output = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(dst)?;
    output.write_all(&magic)?;
    let size = 16 + std::io::copy(&mut input, &mut output)?;
    output.sync_all()?;
    check()?;
    if size != before.len() || before.modified()? != fs::metadata(source)?.modified()? {
        return Err("snapshot changed during copy".into());
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let tokenizer = tiktoken_rs::cl100k_base()?;
    let count = |s: &str| tokenizer.encode_ordinary(s).len();
    let unit = "cl100k_base";
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [source, dir, nights] = args.as_slice() else {
        return Err("usage: <closed memory.sqlite | --demo> <new directory> <deep nights>".into());
    };
    let n: usize = nights.to_str().ok_or("invalid night count")?.parse()?;
    let dir = Path::new(dir);
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(dir)?;
    let copy = dir.join("work.sqlite");
    let demo = source == "--demo";
    if !demo {
        copy_closed(Path::new(source), &copy)?;
    }
    let mut m = SelectiveMemory::open_paged(&copy, EntityProfile::new("lifetime-v1"))?;
    if m.sleep_in_progress() {
        return Err("snapshot contains a pending night".into());
    }
    if demo {
        m.profile.encode_threshold = 0.;
        for (id, event) in [
            (
                "lantern",
                "I promised to paint a copper lantern with a missing light.",
            ),
            (
                "orchard",
                "I promised to repeat the rhythm of the winter orchard.",
            ),
            (
                "sign",
                "I promised to reverse the shadow on the theatre sign.",
            ),
            (
                "books",
                "I promised to share a single shelf of borrowed books.",
            ),
        ] {
            let mut input = EncodeInput::observed(event, id);
            input.source = "studio";
            input.schema = Some(id.into());
            input.permanence = 1.;
            if !m.live_with(input).kept {
                return Err("demo admission failed".into());
            }
        }
    }
    if m.store.traces.is_empty() {
        return Err("empty snapshot".into());
    }
    m.set_creative_dynamics(CreativeDynamics::all())?;
    if m.creative_stats().observations == 0 {
        let start = Instant::now();
        let k = m.seed_creative_expectations()?;
        eprintln!("Seeded {k} episodes in {:?}", start.elapsed());
    }
    m.checkpoint_paged()?;
    for night in 1..=n {
        let start = Instant::now();
        loop {
            let p = m.sleep_step_profiled(128, true)?;
            if p.step.phase == "creative-rumination" {
                eprintln!(
                    "Night {night} | incubation compute {:?} | checkpoint step {:?}",
                    p.compute, p.total
                );
            }
            if p.step.completed {
                break;
            }
        }
        eprintln!(
            "Night {night} | total {:?} | {:?}",
            start.elapsed(),
            m.creative_stats()
        );
    }
    m.store.scalability.candidates_per_lane = 512;
    let before = m.creative_stats();
    let r = CreativeRequest {
        focus: CreativeFocus {
            selection: true,
            propagation: true,
            identity: true,
            divergence: true,
        },
        transform: CreativeTransform {
            reconstruct: true,
            abstract_relations: true,
            recombine: true,
        },
        budget: 16000,
        max_episodes: 12500,
        select_intent: true,
    };
    let mut metrics = fs::File::create(dir.join("metrics.csv"))?;
    writeln!(
        metrics,
        "brief,arm,unit,size,notes,pairs,links,operation,incubated,surprise_bits,elapsed_ms"
    )?;
    let mut selected = 0;
    let mut incubated = 0;
    for (q, brief) in BRIEFS.lines().enumerate() {
        for (arm, policy) in [
            ("focus", CreativeDynamics::default()),
            (
                "awake",
                CreativeDynamics {
                    autonomous_rumination: false,
                    ..CreativeDynamics::all()
                },
            ),
            ("full", CreativeDynamics::all()),
        ] {
            m.set_creative_dynamics(policy)?;
            let start = Instant::now();
            let p = m.plan_creative(brief, r, count);
            let elapsed = start.elapsed().as_millis();
            let c = &p.output.context;
            if c.tokens != count(&c.text) || c.tokens > r.budget {
                return Err("invalid context budget".into());
            }
            let mut operation = String::new();
            let mut cached = false;
            let mut bits = String::new();
            if let Some(i) = p.intent {
                if !i.notes().iter().all(|j| c.selected.contains(&(j - 1))) {
                    return Err("missing source".into());
                }
                cached = i.from_rumination();
                operation = format!("{:?}", i.hypothesis().operation);
                bits = i.hypothesis().surprise_bits.to_string();
                if arm == "full" {
                    selected += 1;
                    incubated += usize::from(cached);
                }
            }
            writeln!(
                metrics,
                "{},{arm},{unit},{},{},{},{},{operation},{cached},{bits},{elapsed}",
                q + 1,
                c.tokens,
                c.selected.len(),
                p.pairs_examined,
                p.links_delivered
            )?;
        }
        metrics.flush()?;
        eprintln!("Completed brief {}/{}", q + 1, BRIEFS.lines().count());
    }
    if m.creative_stats() != before {
        return Err("planning changed creative state".into());
    }
    println!(
        "Full arm | intents {selected}/{} | from incubation {incubated} | metrics {:?}",
        BRIEFS.lines().count(),
        dir.join("metrics.csv")
    );
    Ok(())
}
