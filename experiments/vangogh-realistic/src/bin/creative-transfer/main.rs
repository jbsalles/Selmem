mod hybrid;
// Creative Transfer. See CREATIVE-TRANSFER.md for design and run instructions.
mod diary;
mod recall;
use selmem::{EncodeInput, EntityProfile, MemoryContextOptions, MemoryProfile, SelectiveMemory};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const BUDGET: usize = 6144;
static BPE: OnceLock<tiktoken_rs::CoreBPE> = OnceLock::new();
fn tokens(s: &str) -> usize {
    BPE.get_or_init(|| tiktoken_rs::cl100k_base().unwrap())
        .encode_ordinary(s)
        .len()
}
fn hash(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn write(p: &Path, v: &Value) -> Result<()> {
    let t = p.with_extension("tmp");
    fs::write(&t, serde_json::to_vec(v)?)?;
    fs::rename(t, p)?;
    Ok(())
}
fn read(p: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(p)?)?)
}
mod actor;
mod judge;
const ARMS: [&str; 5] = ["adaptive", "minimal", "bm25", "hybrid", "uncached"];
const DAYS: usize = 210;
fn version() -> String {
    hash(
        [
            diary::CASES,
            include_str!("main.rs"),
            include_str!("diary.rs"),
            include_str!("recall.rs"),
            include_str!("hybrid.rs"),
            include_str!("actor.rs"),
            include_str!("judge.rs"),
            include_str!("rubric.md"),
            include_str!("../../bm25.rs"),
        ]
        .join("\n"),
    )
}
fn bind(dir: &Path, name: &str, v: &Value) -> Result<()> {
    let p = dir.join(name);
    if p.exists() {
        if read(&p)? != *v {
            return Err(format!("changed {name}, use a new directory").into());
        }
    } else {
        write(&p, v)?
    }
    Ok(())
}
fn salt() -> Result<String> {
    use std::io::Read;
    let mut random = [0u8; 32];
    fs::File::open("/dev/urandom")?.read_exact(&mut random)?;
    Ok(hash(random))
}
fn prepare(dir: &Path, vec: &Path, ext: bool) -> Result<()> {
    let settings = json!({"binary":hash(fs::read(std::env::current_exe()?)?),"version":version(),"extended":ext,"days":DAYS});
    bind(dir, "settings.json", &settings)?;
    if dir.join("plan.json").exists() {
        return status(dir, &plan(dir)?);
    }
    let vectors = hybrid::Vectors::load(vec)?;
    let mut jobs = vec![];
    let mut audit = vec![];
    for (q, row) in diary::cases().iter().enumerate() {
        for h in diary::LIVES.chars().take(if ext { 5 } else { 4 }) {
            let path = dir.join(format!("book-{q}-{h}.json"));
            if !path.exists() {
                let pair = recall::life(dir, q, h, DAYS, ext, &vectors)?;
                write(&path, &pair)?;
            }
            let phases = read(&path)?;
            for (stage, p) in phases.as_array().unwrap().iter().enumerate() {
                if p["tokens"].as_u64().unwrap() < 100000 {
                    return Err("short diary".into());
                }
                let mut metrics = p.clone();
                for a in ARMS.into_iter().chain(["immediate"]) {
                    if let Some(b) = metrics[a].as_object_mut() {
                        b.remove("text");
                    }
                }
                audit.push(json!({"case":q+1,"life":h,"stage":stage+1,"cache_changes_prompt":p["adaptive"]["text"]!=p["uncached"]["text"],"metrics":metrics}));
            }
            for arm in ARMS {
                let mut contexts = vec![&phases[0][arm]["text"], &phases[1][arm]["text"]];
                if ext && arm == "adaptive" {
                    contexts.push(&phases[0]["immediate"]["text"]);
                }
                if contexts.iter().any(|c| {
                    c.as_str()
                        .is_none_or(|s| s.is_empty() || tokens(s) > BUDGET)
                }) {
                    return Err(format!("invalid memory for {} {h} {arm}", q + 1).into());
                }
                jobs.push(json!({"case":q+1,"life":h,"arm":arm,"contexts":contexts}));
            }
        }
        jobs.push(json!({"case":q+1,"life":"-","arm":"none","contexts":["",""]}));
        if ext {
            let text = format!("{}\n{}", row[2], row[3]);
            jobs.push(json!({"case":q+1,"life":"-","arm":"oracle","contexts":[text,text]}));
        }
    }
    let seed_path = dir.join("seed.json");
    if !seed_path.exists() {
        write(&seed_path, &json!(salt()?))?;
    }
    let seed = read(&seed_path)?;
    for (i, j) in jobs.iter_mut().enumerate() {
        j["id"] = json!(&hash(format!("{seed}-{i}"))[..24]);
    }
    jobs.sort_by_key(|j| j["id"].as_str().unwrap().to_owned());
    let data = json!({"settings":settings,"jobs":jobs});
    write(&dir.join("diagnostics.json"), &json!(audit))?;
    bind(dir, "seal.json", &json!(hash(serde_json::to_vec(&data)?)))?;
    write(&dir.join("plan.json"), &data)?;
    status(dir, &plan(dir)?)
}
fn plan(dir: &Path) -> Result<Vec<Value>> {
    let raw = fs::read(dir.join("plan.json"))?;
    if read(&dir.join("seal.json"))? != hash(&raw) {
        return Err("plan changed".into());
    }
    let mut data: Value = serde_json::from_slice(&raw)?;
    if data["settings"]["version"] != version() {
        return Err("different protocol source".into());
    }
    let count = if data["settings"]["extended"] == true {
        708
    } else {
        504
    };
    let jobs = data["jobs"].as_array_mut().ok_or("missing jobs")?;
    if jobs
        .iter()
        .map(|j| j["contexts"].as_array().unwrap().len())
        .sum::<usize>()
        != count
    {
        return Err("unexpected plan size".into());
    }
    Ok(std::mem::take(jobs))
}
fn status(dir: &Path, jobs: &[Value]) -> Result<()> {
    let mut total = 0;
    let mut done = 0;
    let mut pending = 0;
    let mut volume = 0;
    for (j, s) in actor::schedule(jobs) {
        total += 1;
        volume += tokens(j["contexts"][s].as_str().unwrap());
        let path = actor::file(dir, j, s);
        if path.exists() {
            if read(&path)?["answer"].is_string() {
                done += 1
            } else {
                pending += 1
            }
        }
    }
    let diag = read(&dir.join("diagnostics.json"))?;
    let rows = diag.as_array().unwrap();
    let changed = rows
        .iter()
        .filter(|v| v["cache_changes_prompt"] == true)
        .count();
    println!("{done}/{total} completed, {pending} unresolved. {volume} memory tokens planned. Cache changes {changed}/{} contexts.",rows.len());
    for arm in ARMS {
        let a: Vec<_> = rows.iter().filter(|r| r["life"] == "A").collect();
        let both = a
            .iter()
            .filter(|r| r["metrics"][arm]["slots"] == json!([true, true]))
            .count();
        println!(
            "{arm}: both source slots represented in {both}/{} A contexts",
            a.len()
        );
    }
    Ok(())
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let usage="creative-transfer fetch VECTORS | prepare DIR VECTORS [extended] | status DIR | run DIR MAX_CALLS [retry] | export DIR | score DIR JUDGE1.json JUDGE2.json [...]";
    if args.len() < 2 {
        return Err(usage.into());
    }
    let cmd = args[0].to_str().ok_or(usage)?;
    let dir = &args[1];
    if cmd == "fetch" && args.len() == 2 {
        return hybrid::fetch(dir);
    }
    if cmd == "prepare" {
        if !dir.exists() {
            fs::create_dir(dir)?;
        }
        if !dir.join("settings.json").exists() && dir.read_dir()?.next().is_some() {
            return Err("use a new run directory".into());
        }
    }
    let lock = fs::File::open(dir)?;
    lock.try_lock()?;
    match cmd {
        "prepare" if args.len() == 3 || args.len() == 4 && args[3] == Path::new("extended") => {
            prepare(dir, &args[2], args.len() == 4)
        }
        "status" if args.len() == 2 => status(dir, &plan(dir)?),
        "run" if args.len() == 3 || args.len() == 4 && args[3] == Path::new("retry") => actor::run(
            dir,
            &plan(dir)?,
            args[2].to_str().ok_or(usage)?.parse()?,
            args.len() == 4,
        ),
        "export" if args.len() == 2 => judge::export(dir, &plan(dir)?),
        "score" if args.len() >= 4 => judge::score(dir, &plan(dir)?, &args[2..]),
        _ => Err(usage.into()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn temp() -> PathBuf {
        let d = std::env::temp_dir().join(format!("creative-{}", &salt().unwrap()[..24]));
        fs::create_dir(&d).unwrap();
        d
    }
    #[test]
    fn counterfactuals() {
        for row in diary::cases() {
            let [x, y] = diary::pair(&row, 'A');
            let [u, v] = diary::pair(&row, 'D');
            assert_eq!(diary::pair(&row, 'B'), [x, v]);
            assert_eq!(diary::pair(&row, 'C'), [u, y]);
            assert_ne!(x, u);
            assert_ne!(y, v);
            assert!(!row.contains(&""));
        }
    }
    #[test]
    fn retry_guard_and_revision() -> Result<()> {
        let dir = temp();
        let jobs =
            [json!({"case":1,"id":"x","contexts":["initial block","later block","instant block"]})];
        assert!(judge::export(&dir, &jobs).is_err());
        assert_eq!(dir.read_dir()?.count(), 0);
        assert!(actor::collect(&dir, &jobs, 1, false, |_| Err("interrupted".into())).is_err());
        assert!(actor::collect(&dir, &jobs, 1, false, |_| panic!()).is_err());
        actor::collect(&dir, &jobs, 1, true, |req| {
            let text = req["messages"][1]["content"].as_str().unwrap();
            assert!(text.contains("initial block"));
            assert!(!text.contains(diary::cases()[0][1]));
            Ok(json!({"answer":"earlier idea"}))
        })?;
        let mut revisions = 0;
        actor::collect(&dir, &jobs, 3, false, |req| {
            let text = req["messages"][1]["content"].as_str().unwrap();
            assert!(text.contains("earlier idea") && text.contains(diary::cases()[0][1]));
            assert!(text.contains("later block") || text.contains("instant block"));
            revisions += 1;
            Ok(json!({"answer":"replacement"}))
        })?;
        assert_eq!(revisions, 2);
        actor::collect(&dir, &jobs, 3, false, |_| panic!())?;
        judge::export(&dir, &jobs)?;
        fs::remove_dir_all(dir)?;
        Ok(())
    }
    #[test]
    fn readout_intervention() -> Result<()> {
        let dir = temp();
        let mut m = SelectiveMemory::new(EntityProfile::new("Studio"));
        m.clock.origin_real = 4_000_000_000;
        for (i, text) in diary::cases()
            .iter()
            .flat_map(|r| r[2..4].iter())
            .enumerate()
        {
            let id = i.to_string();
            let mut input = EncodeInput::observed(text, &id);
            input.permanence = 1.;
            input.self_relevance = 0.95;
            m.live_with(input);
        }
        m.incubate_creative(5)?;
        let (a, b) = recall::snapshots(&mut m, &dir.join("test.vault"))?;
        assert!(a.creative_stats().hypotheses > 0);
        assert_eq!(a.store.traces.len(), b.store.traces.len());
        assert_eq!(a.memory_profile(), b.memory_profile());
        assert_eq!(b.creative_stats().hypotheses, 0);
        fs::remove_dir_all(dir)?;
        Ok(())
    }
    #[test]
    fn offline_ballots_and_contrast() -> Result<()> {
        let dir = temp();
        let mut jobs = vec![];
        for q in 1..=12 {
            for arm in ARMS.into_iter().chain(["none"]) {
                for life in if arm == "none" { "-" } else { "ABCD" }.chars() {
                    jobs.push(json!({"case":q,"arm":arm,"life":life,"id":format!("{q}-{arm}-{life}"),"contexts":["one","two"]}));
                }
            }
        }
        assert_eq!(actor::schedule(&jobs).len(), 504);
        actor::collect(&dir, &jobs, 504, false, |_| {
            Ok(json!({"answer":"A test answer."}))
        })?;
        judge::export(&dir, &jobs)?;
        let mut blind = read(&dir.join("blind.json"))?;
        assert_eq!(blind.as_object().unwrap().len(), 504);
        assert!(!blind.to_string().contains("adaptive"));
        for (j, s) in actor::schedule(&jobs) {
            let v = &mut blind[judge::label(j, s)];
            for field in ["workable", "compliant", "original", "recombines"] {
                v[field] = json!(true);
            }
            v["mechanism"] = json!("test");
            if j["arm"] == "hybrid" && j["life"] == "A" {
                v["original"] = json!(false);
            }
            if s == 1 {
                v["blocked_prior"] = json!(true);
                v["fixated"] = json!(false);
            }
        }
        let files = [dir.join("first.json"), dir.join("second.json")];
        for f in &files {
            write(f, &blind)?;
        }
        judge::score(&dir, &jobs, &files)?;
        let result = read(&dir.join("report.json"))?;
        assert_eq!(
            result["primary_revised_A_adaptive_minus_hybrid"]["mean"],
            1.0
        );
        assert_eq!(result["synergy"]["revised/hybrid"]["mean"], -1.0);
        blind.as_object_mut().unwrap().clear();
        write(&files[0], &blind)?;
        assert!(judge::score(&dir, &jobs, &files).is_err());
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
