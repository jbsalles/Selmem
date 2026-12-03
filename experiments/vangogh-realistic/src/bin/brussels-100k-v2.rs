#[path = "brussels_v2/corpus.rs"]
mod corpus;
#[path = "brussels_v2/fixture.rs"]
mod fixture;
#[path = "brussels_v2/plan.rs"]
mod plan;
#[path = "brussels_v2/rank.rs"]
mod rank;
#[path = "brussels_v2/run.rs"]
mod run;

use serde::{de::DeserializeOwned, Serialize};
use sha2::{Digest, Sha256};
use std::{env, fs, path::Path};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn file_hash(path: &Path) -> Result<String> {
    Ok(hash(&fs::read(path)?))
}

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn read<T: DeserializeOwned>(path: &Path) -> Result<T> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

fn write_new(path: &Path, data: &impl Serialize) -> Result<()> {
    if path.exists() {
        return Err(format!("output already exists: {}", path.display()).into());
    }
    save(path, data)
}

fn save(path: &Path, data: &impl Serialize) -> Result<()> {
    let staging = path.with_extension("tmp");
    fs::write(&staging, serde_json::to_vec_pretty(data)?)?;
    fs::rename(staging, path)?;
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
        ["export-letters", dir, out] => corpus::export(Path::new(dir), Path::new(out)),
        ["replay", file, out] => corpus::replay(Path::new(file), Path::new(out)),
        ["prepare", file, memory, run] => plan::prepare(
            Path::new(file),
            Path::new(memory),
            Path::new(run),
            plan::BUDGET,
        ),
        ["prepare", file, memory, run, budget] => plan::prepare(
            Path::new(file),
            Path::new(memory),
            Path::new(run),
            budget.parse()?,
        ),
        ["actor", path, cap] => run::actor(Path::new(path), cap.parse()?, 0),
        ["actor", path, cap, reviews] => {
            run::actor(Path::new(path), cap.parse()?, reviews.parse()?)
        }
        ["score", path] => run::score(Path::new(path)),
        _ => Err(concat!(
            "usage: brussels-100k-v2 export-letters TEI_DIR OUT.json | ",
            "replay LETTERS.json READOUT.json | prepare LETTERS.json READOUT.json RUN [BUDGET] | ",
            "actor RUN MAX_HTTP_CALLS [REVIEW_ROUNDS] | score RUN"
        )
        .into()),
    }
}
