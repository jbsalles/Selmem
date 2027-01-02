//! Offline, paired associative learning experiment. See ASSOCIATIVE-LIFE.md.
#[path = "../creative-transfer/diary.rs"]
mod diary;
mod exploration;
mod judgment;
mod readout;
mod report;
mod workshop;
use selmem::{EncodeInput, EntityProfile, SelectiveMemory};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, path::Path, sync::OnceLock};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const BUDGET: usize = 6144;
fn tokens(s: &str) -> usize {
    static BPE: OnceLock<tiktoken_rs::CoreBPE> = OnceLock::new();
    BPE.get_or_init(|| tiktoken_rs::cl100k_base().unwrap())
        .encode_ordinary(s)
        .len()
}
fn hash(s: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(s))
}
fn book(q: usize) -> SelectiveMemory {
    let mut p = EntityProfile::new("Studio");
    p.max_recall = 32;
    let mut m = SelectiveMemory::new(p).with_seed(7000 + q as u32);
    m.clock.origin_real = 4_000_000_000;
    m
}
fn train(dir: &Path, q: usize, h: char, dense: bool) -> Result<()> {
    let row = &diary::cases()[q];
    let notes = diary::pair(row, h);
    let mut books = [book(q), book(q)];
    let mut docs = vec![];
    let mut trials = vec![];
    let mut phases = vec![];
    let mut diary_tokens = 0;
    for day in 1..=217 {
        if day == 211 {
            let task = format!(
                "I received this commission. {} New requirement: {}",
                row[0], row[1]
            );
            for m in &mut books {
                m.live_with(EncodeInput::observed(&task, "commission"));
            }
            docs.push(task);
        }
        for _ in 0..5 {
            let i = docs.len();
            let slot = [350, 840]
                .iter()
                .position(|&s| i >= s && i - s < 126 && (i - s) % 21 == 0);
            let text = diary::event(q, i, slot.map(|s| (s, notes[s])));
            diary_tokens += tokens(&text);
            let id = format!("day-{i}");
            for m in &mut books {
                let mut input = EncodeInput::observed(&text, &id);
                input.source = "diary";
                if i % 7 == 0 || i % 31 == 0 {
                    input.self_relevance = 0.85;
                    input.arousal = 0.7;
                    input.permanence = 0.9;
                }
                m.live_with(input);
            }
            docs.push(text);
        }
        if day % 7 == 0 && day <= 196 {
            trials.push(workshop::practice(&mut books, day, dense)?);
        }
        for m in &mut books {
            m.advance_hours(24.);
            if day % 7 == 0 {
                m.sleep_deep();
            } else {
                m.sleep();
            }
        }
        if day == 210 || day == 217 {
            let mut checkpoints = vec![];
            for (arm, m) in ["learner", "witness"].into_iter().zip(&mut books) {
                m.incubate_creative(5)?;
                let file = format!("{arm}-{day}.vault");
                m.path = Some(dir.join(&file));
                m.save()?;
                m.path = None;
                checkpoints.push(json!({"arm":arm,"file":file,"hash":hash(fs::read(dir.join(&file))?),"credits":m.creative_stats().trials}));
            }
            if diary_tokens < 100000 {
                return Err("short diary".into());
            }
            phases.push(json!({"day":day,"stream":hash(docs.join("\n")),"tokens":diary_tokens,"books":checkpoints}));
        }
    }
    let run = json!({"case":q+1,"life":h,"dense":dense,"practice":trials,"phases":phases});
    fs::write(dir.join("run.json"), serde_json::to_vec_pretty(&run)?)?;
    Ok(())
}
fn job(i: usize) -> (usize, char, bool) {
    let q = (i % 48) / 4;
    (
        q,
        diary::LIVES.chars().nth(i % 4).unwrap(),
        (i >= 48) ^ (q % 2 == 1),
    )
}
fn process(cmd: &str, dir: &Path, i: usize) -> Result<()> {
    if i >= 96 {
        return Err("job outside 0..96".into());
    }
    let (q, h, d) = job(i);
    let sub = dir.join(format!("{i:02}"));
    if matches!(cmd, "train" | "job") {
        fs::create_dir(&sub)?;
        train(&sub, q, h, d)?;
    }
    for (name, file, eval) in [
        (
            "score",
            "result.json",
            readout::score as fn(&Path, usize) -> Result<Value>,
        ),
        ("pairs", "pairs.json", readout::pairs),
    ] {
        if cmd == name || cmd == "job" {
            let row = eval(&sub, i)?;
            let path = sub.join(file);
            fs::write(path.with_extension("tmp"), serde_json::to_vec(&row)?)?;
            fs::rename(path.with_extension("tmp"), path)?;
        }
    }
    Ok(())
}

fn run(dir: &Path, workers: usize) -> Result<()> {
    distribute(dir, workers, "job", &[dir])?;
    report::write(dir)
}
fn distribute(dir: &Path, workers: usize, cmd: &str, paths: &[&Path]) -> Result<()> {
    if !(1..=32).contains(&workers) {
        return Err("workers must be between 1 and 32".into());
    }
    fs::create_dir(dir)?;
    let exe = std::env::current_exe()?;
    fs::write(dir.join("binary.sha256"), hash(fs::read(&exe)?))?;
    // Isolate each life from the engine's process-wide ID counter and clock.
    let next = std::sync::atomic::AtomicUsize::new(0);
    let success = std::thread::scope(|s| {
        let mut handles = vec![];
        for _ in 0..workers {
            handles.push(s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if i >= 96 {
                    break true;
                }
                if !std::process::Command::new(&exe)
                    .arg(cmd)
                    .args(paths)
                    .arg(i.to_string())
                    .status()
                    .is_ok_and(|s| s.success())
                {
                    eprintln!("Failed job {i}");
                    break false;
                }
                eprintln!("Completed job {i}");
            }));
        }
        handles.into_iter().all(|h| h.join().unwrap_or(false))
    });
    if !success {
        return Err("incomplete run".into());
    }
    Ok(())
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [c,d,o] if c=="narrative"=>{
            let out=Path::new(o);
            distribute(out,8,"narrative-job",&[Path::new(d),out])?;
            exploration::narrative_report(out)
        }
        [c,d,o,i] if c=="narrative-job"=>{
            judgment::replay(Path::new(d),Path::new(o),i.parse()?,&exploration::NARRATIVE)
        }
        [c,o] if c=="narrative-report"=>exploration::narrative_report(Path::new(o)),
        [c, d, o] if c == "explore" => {
            let out = Path::new(o);
            distribute(out, 8, "explore-job", &[Path::new(d), out])?;
            exploration::report(out)
        }
        [c, d, o, i] if c == "explore-job" => {
            judgment::replay(Path::new(d), Path::new(o), i.parse()?, &exploration::ARMS)
        }
        [c, o] if c == "explore-report" => exploration::report(Path::new(o)),
        [c, d, o] if c == "judge" => judgment::run(Path::new(d), Path::new(o)),
        [c, d, o, i] if c == "judge-job" => judgment::one(Path::new(d), Path::new(o), i.parse()?),
        [c, o] if c == "judge-report" => judgment::report(Path::new(o)),
        [c, d] if c == "run" => run(Path::new(d), 4),
        [c, d, n] if c == "run" => run(Path::new(d), n.parse()?),
        [c, d] if c == "report" => report::write(Path::new(d)),
        [c, d, i] if matches!(c.as_str(), "job" | "score" | "pairs" | "train") => {
            process(c, Path::new(d), i.parse()?)
        }
        _ => Err(concat!(
            "usage: associative-life narrative DIR NEW_OUT | narrative-report OUT | explore DIR NEW_OUT | explore-report OUT | judge DIR NEW_OUT | judge-report OUT | ",
            "run NEW_DIR [WORKERS] | report DIR | job|train|score|pairs DIR INDEX"
        )
        .into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matched_worlds() {
        let mut seen = std::collections::BTreeSet::new();
        for i in 0..96 {
            let (q, h, d) = job(i);
            assert!(q < 12 && "ABCD".contains(h));
            assert!(seen.insert((q, h, d)));
            assert_eq!(job((i + 48) % 96), (q, h, !d));
        }
    }
}
