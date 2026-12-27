//! Offline creative readouts. --compare runs the six matched incubation arms.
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
    let compare = args.first().is_some_and(|s| s == "--compare");
    let args = &args[usize::from(compare)..];
    let [source, dir, nights] = args else {
        return Err("usage: [--compare] <closed memory.sqlite | --demo> <new directory> <cycles with --compare, otherwise deep nights>".into());
    };
    let n: usize = nights
        .to_str()
        .ok_or("invalid cycle or night count")?
        .parse()?;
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
    for night in 1..=if compare { 0 } else { n } {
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
    if compare {
        return comparison(&mut m, dir, n, r, count);
    }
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

fn comparison(
    m: &mut SelectiveMemory,
    dir: &Path,
    cycles: usize,
    request: CreativeRequest,
    count: impl Fn(&str) -> usize,
) -> Result<(), Box<dyn Error>> {
    use selmem::CreativeStrategy;
    use sha2::{Digest, Sha256};
    use std::collections::{BTreeMap, BTreeSet};
    let queries = BRIEFS.lines().collect::<Vec<_>>();
    if queries.len() != 30 || queries.iter().collect::<BTreeSet<_>>().len() != 30 {
        return Err("expected 30 distinct briefs".into());
    }
    let private = dir.join("private");
    fs::create_dir(&private)?;
    let mut csv = fs::File::create(dir.join("metrics.csv"))?;
    writeln!(csv,"brief,arm,unit,size,notes,pairs,candidates,incubated_candidates,links,incubated_links,operation,incubated,surprise_bits,functional,emotional,experiential,identity,behavioral,hypotheses,triggered,gated,redundant,outscored,admitted,new_roots,promoted,reverse,delivered,budget_dropped,added_vs_previous,removed_vs_previous,changed_vs_previous,changed_vs_A,context_sha256,order_sha256,incubated_pair,intent_sources_sha256")?;
    let base = CreativeStrategy::default();
    let react = CreativeStrategy {
        reactivate: true,
        ..base
    };
    let compete = CreativeStrategy {
        compete: true,
        ..react
    };
    let mut previous = BTreeMap::<usize, (String, BTreeSet<String>)>::new();
    let mut baseline = BTreeMap::new();
    let mut summary = Vec::new();
    let mut stats = BTreeMap::<&str, [usize; 6]>::new();
    let mut rows = 0;
    for (phase, arms) in [
        ("controls", vec![("A", None), ("B", Some(base))]),
        (
            "incubated",
            vec![
                ("C", Some(base)),
                ("D", Some(react)),
                ("E", Some(compete)),
                ("F", Some(CreativeStrategy::all())),
            ],
        ),
    ] {
        if phase == "incubated" {
            let start = Instant::now();
            let seeded = m.seed_creative_levels()?;
            let report = m.incubate_creative(cycles)?;
            let seconds = start.elapsed().as_secs_f64();
            m.checkpoint_paged()?;
            let msg = format!(
                "Multilevel observations {seeded} | {report:?} | seed + incubation {seconds:.3}s"
            );
            eprintln!("{msg}");
            summary.push(msg);
        }
        let start = Instant::now();
        let before = m.creative_stats();
        let variants = arms.iter().map(|(_, v)| *v).collect::<Vec<_>>();
        for (q, brief) in queries.iter().enumerate() {
            let plans = m.plan_creative_series(brief, request, &variants, &count);
            for ((arm, _), p) in arms.iter().copied().zip(plans) {
                let c = &p.output.context;
                let a = &p.activation;
                let ids = p.delivered_ids.iter().cloned().collect::<BTreeSet<_>>();
                if c.tokens != count(&c.text)
                    || c.tokens > request.budget
                    || ids.len() != c.selected.len()
                    || p.pairs_examined > 512
                    || p.links_delivered > 3
                    || a.delivered > a.admitted
                    || a.triggered != a.gated + a.redundant + a.outscored + a.admitted
                    || a.new_roots + a.promoted != a.admitted
                {
                    return Err(format!("invalid audit for Q{} {arm}", q + 1).into());
                }
                let digest = format!("{:x}", Sha256::digest(c.text.as_bytes()));
                let order = format!(
                    "{:x}",
                    Sha256::digest(serde_json::to_vec(&p.delivered_ids)?)
                );
                let path = private.join(format!("{digest}.txt"));
                if !path.try_exists()? {
                    fs::write(&path, &c.text)?;
                }
                if fs::read_to_string(path)? != c.text {
                    return Err("context digest mismatch".into());
                }
                let (added, removed, changed) = if let Some((hash, prior)) = previous.get(&q) {
                    (
                        ids.difference(prior).count(),
                        prior.difference(&ids).count(),
                        hash != &digest,
                    )
                } else {
                    (0, 0, false)
                };
                if arm == "A" {
                    baseline.insert(q, digest.clone());
                }
                previous.insert(q, (digest.clone(), ids));
                let mut op = String::new();
                let mut incubated = false;
                let mut pair = false;
                let mut sources = String::new();
                let mut scores = [None; 6];
                if let Some(intent) = p.intent.as_ref() {
                    for (n, id) in intent.notes().iter().zip(&intent.hypothesis().sources) {
                        if !c
                            .selected
                            .iter()
                            .zip(&p.delivered_ids)
                            .any(|(i, k)| i + 1 == *n && k == id)
                        {
                            return Err("intent source not delivered".into());
                        }
                    }
                    op = format!("{:?}", intent.hypothesis().operation);
                    incubated = intent.from_rumination();
                    pair = intent.from_incubated_pair();
                    sources = format!(
                        "{:x}",
                        Sha256::digest(serde_json::to_vec(&intent.hypothesis().sources)?)
                    );
                    scores[0] = Some(intent.hypothesis().surprise_bits);
                    scores[1..].copy_from_slice(&intent.surprise_components());
                }
                let values = scores
                    .map(|x| x.map(|v| v.to_string()).unwrap_or_default())
                    .join(",");
                let s = stats.entry(arm).or_default();
                s[0] += usize::from(p.intent.is_some());
                s[1] += usize::from(incubated);
                s[2] += usize::from(a.delivered > 0);
                s[3] += usize::from(changed);
                s[4] += added;
                s[5] += usize::from(pair);
                writeln!(csv,"{},{arm},cl100k_base,{},{},{},{},{},{},{},{op},{incubated},{values},{},{},{},{},{},{},{},{},{},{},{},{added},{removed},{changed},{},{digest},{order},{pair},{sources}",
                    q+1,c.tokens,c.selected.len(),p.pairs_examined,p.candidates,p.incubated_candidates,p.links_delivered,p.incubated_links,
                    before.hypotheses,a.triggered,a.gated,a.redundant,a.outscored,a.admitted,a.new_roots,a.promoted,a.reverse,a.delivered,a.admitted-a.delivered,baseline[&q]!=digest)?;
                rows += 1;
            }
            csv.flush()?;
            eprintln!("{phase} | brief {}/30 | {rows}/180", q + 1);
        }
        if m.creative_stats() != before {
            return Err("creative state changed during readout".into());
        }
        summary.push(format!(
            "{phase} | {before:?} | {:.3}s",
            start.elapsed().as_secs_f64()
        ));
    }
    if rows != 180 {
        return Err("incomplete comparison".into());
    }
    for (arm, [intent, incubated, activated, changed, added, pair]) in stats {
        summary.push(format!("{arm} | intents {intent}/30 | cached pair {pair}/30 | same operation {incubated}/30 | partner delivered {activated}/30 | context changed vs previous {changed}/30 | added notes {added}"));
    }
    let report = summary.join("\n");
    fs::write(dir.join("summary.txt"), &report)?;
    println!("{report}");
    Ok(())
}
