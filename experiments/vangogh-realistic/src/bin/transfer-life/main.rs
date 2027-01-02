//! Counterfactual diary pilot. See TRANSFER-LIFE.md.
mod follow;
mod life;
mod readout;
mod report;
use selmem::{EncodeInput, EntityProfile, SelectiveMemory};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn tokens(s: &str) -> usize {
    static BPE: OnceLock<tiktoken_rs::CoreBPE> = OnceLock::new();
    BPE.get_or_init(|| tiktoken_rs::cl100k_base().unwrap())
        .encode_ordinary(s)
        .len()
}
fn hash(data: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(data))
}
fn write(path: PathBuf, v: &Value) -> Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec(v)?)?;
    fs::rename(tmp, path)?;
    Ok(())
}
fn batch(action: &str, dir: &Path, n: usize) -> Result<()> {
    if !(1..=16).contains(&n) {
        return Err("workers must be between 1 and 16".into());
    }
    if action == "train" {
        fs::create_dir(dir)?;
    }
    let exe = std::env::current_exe()?;
    fs::write(dir.join(format!("{action}.sha256")), hash(fs::read(&exe)?))?;
    let next = std::sync::atomic::AtomicUsize::new(0);
    let success = std::thread::scope(|scope| {
        let mut threads = vec![];
        for _ in 0..n {
            threads.push(scope.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if i >= life::JOBS {
                    break true;
                }
                if matches!(action, "follow" | "reread") && life::job(i).1 != "paraphrase" {
                    continue;
                }
                let status = std::process::Command::new(&exe)
                    .arg(action)
                    .arg(dir)
                    .arg(i.to_string())
                    .status();
                if !status.is_ok_and(|s| s.success()) {
                    eprintln!("failed job {i}");
                    break false;
                }
                eprintln!("{action} {i:03}");
            }));
        }
        threads.into_iter().all(|h| h.join().unwrap_or(false))
    });
    if !success {
        return Err("incomplete batch".into());
    }
    Ok(())
}

fn main() -> Result<()> {
    const USAGE: &str =
        "usage: transfer-life run|train-all|score-all|spread-all|equiv-all|follow-all|reread-all DIR WORKERS \
        | train|score|spread|equiv|follow|reread DIR INDEX | report DIR";
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [cmd, root, n] if matches!(cmd.as_str(), "follow-all" | "reread-all") => {
            let dir = Path::new(root);
            batch(cmd.trim_end_matches("-all"), dir, n.parse()?)?;
            follow::report(dir)
        }
        [cmd, root, index] if matches!(cmd.as_str(), "follow" | "reread") => {
            let i: usize = index.parse()?;
            if i >= life::JOBS || life::job(i).1 != "paraphrase" {
                return Err("expected a paraphrase job".into());
            }
            follow::run(&Path::new(root).join(format!("{i:03}")), i, cmd == "follow")
        }
        [cmd, root, n] if matches!(cmd.as_str(), "spread-all" | "equiv-all") => {
            let dir = Path::new(root);
            batch(cmd.trim_end_matches("-all"), dir, n.parse()?)?;
            report::run(dir)
        }
        [cmd, root, n] if matches!(cmd.as_str(), "run" | "train-all" | "score-all") => {
            let dir = Path::new(root);
            let workers = n.parse()?;
            if cmd != "score-all" {
                batch("train", dir, workers)?;
            }
            if cmd != "train-all" {
                batch("score", dir, workers)?;
                report::run(dir)?;
            }
            Ok(())
        }
        [cmd, root, index] if matches!(cmd.as_str(), "train" | "score" | "spread" | "equiv") => {
            let i: usize = index.parse()?;
            if i >= life::JOBS {
                return Err("invalid job".into());
            }
            let dir = Path::new(root).join(format!("{i:03}"));
            if cmd == "train" {
                fs::create_dir(&dir)?;
                life::train(&dir, i)
            } else {
                readout::run(&dir, i, cmd != "score", cmd == "equiv")
            }
        }
        [cmd, root] if cmd == "report" => report::run(Path::new(root)),
        _ => Err(USAGE.into()),
    }
}
