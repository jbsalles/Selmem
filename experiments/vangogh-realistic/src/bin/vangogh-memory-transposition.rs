#[path = "memory_transposition/design.rs"]
mod design;
#[path = "memory_transposition/history.rs"]
mod history;
#[path = "memory_transposition/ratings.rs"]
mod ratings;
#[path = "memory_transposition/run.rs"]
mod run;

use serde::{de::DeserializeOwned, Serialize};
use sha2::{Digest, Sha256};
use std::{env, fs, path::Path};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn clean(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn file_hash(path: &Path) -> Result<String> {
    Ok(hash(&fs::read(path)?))
}
fn read<T: DeserializeOwned>(path: &Path) -> Result<T> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}
fn save(path: &Path, body: &impl Serialize) -> Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(body)?)?;
    fs::rename(tmp, path)?;
    Ok(())
}
fn prepare(dir: &Path, out: &Path) -> Result<()> {
    if out.exists() {
        return Err("prepare requires a new run directory".into());
    }
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    let stage = out.with_extension(format!("preparing-{}", std::process::id()));
    fs::create_dir(&stage)?;
    let acquisition = history::prepare(dir, &stage)?;
    let path = stage.join("acquisition.json");
    save(&path, &acquisition)?;
    fs::write(stage.join("acquisition.sha256"), file_hash(&path)?)?;
    fs::rename(stage, out)?;
    println!(
        "Prepared {} matched lives without model calls",
        acquisition.lives.len()
    );
    Ok(())
}
fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["prepare", dir, out] => prepare(Path::new(dir), Path::new(out)),
        ["actor", path, cap] => run::actor(Path::new(path), cap.parse()?),
        ["blind", path] => ratings::export(Path::new(path)),
        ["score", path, qa, sa, qb, sb] => ratings::score(
            Path::new(path),
            Path::new(qa),
            Path::new(sa),
            Path::new(qb),
            Path::new(sb),
        ),
        _ => Err(concat!(
            "usage: vangogh-memory-transposition prepare TEI_DIR RUN | actor RUN CAP | ",
            "blind RUN | score RUN QUALITY_A SIGNATURE_A QUALITY_B SIGNATURE_B"
        )
        .into()),
    }
}
