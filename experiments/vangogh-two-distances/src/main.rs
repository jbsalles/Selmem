mod memory;
mod poster;
mod study;

use serde::{de::DeserializeOwned, Serialize};
use std::{env, fs, path::Path};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn hash(bytes: &[u8]) -> String {
    selmem::util::sha256::hex(bytes)
}

fn read<T: DeserializeOwned>(path: &Path) -> Result<T> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

fn save(path: &Path, value: &impl Serialize) -> Result<()> {
    let stage = path.with_extension("tmp");
    fs::write(&stage, serde_json::to_vec_pretty(value)?)?;
    fs::rename(stage, path)?;
    Ok(())
}

fn lock(path: &Path) -> Result<fs::File> {
    let handle = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    handle.try_lock()?;
    Ok(handle)
}

fn fresh(out: &Path) -> Result<()> {
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir(out)?;
    Ok(())
}

const USAGE: &str = "vangogh-two-distances
  calibrate OUT
  texture-calibrate OUT
  prepare LETTERS_DIR RUN
  embedding-inputs RUN OUT.json
  plan RUN [BUDGET [EMBEDDINGS.json]]
  refine-plan DRAFT RUN
  texture-plan DRAFT RUN
  actor RUN --max-http-calls N [--mock]
  score RUN RATINGS.json
  compare-panels DRAFT RUN OUT
  compare-score DRAFT RUN RATINGS.json";

fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["calibrate", out] => {
            let out = Path::new(out);
            let drawing = poster::calibration();
            let [near, far] = poster::render(&drawing)?;
            fresh(out)?;
            save(&out.join("drawing.json"), &drawing)?;
            near.save_png(out.join("near.png"))?;
            far.save_png(out.join("far.png"))?;
            println!(
                "Rendered a single drawing at {} and {} pixels in {}",
                poster::NEAR,
                poster::FAR,
                out.display()
            );
            Ok(())
        }
        ["texture-calibrate", out] => poster::texture::calibrate(Path::new(out)),
        ["prepare", letters, run] => {
            let run = Path::new(run);
            fresh(run)?;
            let _lock = lock(&run.join("run.lock"))?;
            let history = memory::prepare(Path::new(letters))?;
            println!(
                "{} passages, {} admitted, {} retained after {} nights; two reserved observations",
                history.passages.len(),
                history.admitted,
                history.retained.len(),
                history.nights
            );
            save(&run.join("history.json"), &history)
        }
        ["embedding-inputs", run, out] => save(
            Path::new(out),
            &memory::embedding_texts(
                &read(&Path::new(run).join("history.json"))?,
                study::queries(),
            ),
        ),
        ["plan", run, rest @ ..] => {
            let (budget, embeddings) = match rest {
                [] => (8_000, None),
                [budget] => (budget.parse()?, None),
                [budget, path] => (budget.parse()?, Some(Path::new(path))),
                _ => return Err(USAGE.into()),
            };
            study::plan(Path::new(run), budget, embeddings)
        }
        ["refine-plan", draft, run] => study::revision::plan(Path::new(draft), Path::new(run)),
        ["texture-plan", draft, run] => {
            study::renderer_trial::plan(Path::new(draft), Path::new(run))
        }
        ["actor", run, "--max-http-calls", cap, rest @ ..]
            if rest.is_empty() || rest == ["--mock"] =>
        {
            study::actor(Path::new(run), cap.parse()?, !rest.is_empty())
        }
        ["score", run, ratings] => study::score(Path::new(run), Path::new(ratings)),
        ["compare-panels", draft, run, out] => {
            study::revision::panels(Path::new(draft), Path::new(run), Path::new(out))
        }
        ["compare-score", draft, run, ratings] => {
            study::revision::score(Path::new(draft), Path::new(run), Path::new(ratings))
        }
        ["--help"] | ["-h"] => {
            println!("{USAGE}");
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}
