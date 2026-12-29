use super::*;
use actor::{brief, file, schedule};
use std::collections::{BTreeMap, BTreeSet};
const FIELDS: [&str; 4] = ["original", "workable", "compliant", "recombines"];
pub(super) fn label(j: &Value, s: usize) -> String {
    hash(format!("blind/{}/{}", j["id"], s))[..20].to_owned()
}
fn ballot(dir: &Path, jobs: &[Value]) -> Result<Value> {
    for (j, s) in schedule(jobs) {
        let p = file(dir, j, s);
        if !p.exists() || !read(&p)?["answer"].is_string() {
            return Err("incomplete run".into());
        }
    }
    // Recompute and check every request and answer before releasing a blind export.
    actor::collect(dir, jobs, usize::MAX, false, |_| {
        Err("incomplete run".into())
    })?;
    let mut entries = BTreeMap::new();
    for (j, s) in schedule(jobs) {
        let response = read(&file(dir, j, s))?;
        let b = brief(j);
        let mut row = json!({"brief":b[0],"solution":response["answer"],"original":null,"workable":null,"compliant":null,"recombines":null,"mechanism":null});
        if s > 0 {
            row["constraint"] = json!(b[1]);
            row["prior"] = read(&file(dir, j, 0))?["answer"].clone();
            row["blocked_prior"] = Value::Null;
            row["fixated"] = Value::Null;
        }
        entries.insert(label(j, s), row);
    }
    Ok(json!(entries))
}
pub fn export(dir: &Path, jobs: &[Value]) -> Result<()> {
    let b = ballot(dir, jobs)?;
    write(&dir.join("blind.json"), &b)?;
    fs::write(dir.join("rubric.md"), include_str!("rubric.md"))?;
    println!(
        "{} answers. Share blind.json and rubric.md only.",
        b.as_object().unwrap().len()
    );
    Ok(())
}
fn check(blank: &Value, filled: &Value) -> Result<()> {
    let obj = filled
        .as_object()
        .ok_or("expected an object keyed by blind ID")?;
    let reference = blank.as_object().unwrap();
    if obj.len() != reference.len() {
        return Err("incomplete ballot".into());
    }
    for (id, original) in reference {
        let item = &filled[id];
        if item.as_object().map(|m| m.len()) != original.as_object().map(|m| m.len()) {
            return Err(format!("bad entry {id}").into());
        }
        for (k, v) in original.as_object().unwrap() {
            let valid = if !v.is_null() {
                &item[k] == v
            } else if k == "mechanism" {
                item[k].as_str().is_some_and(|s| !s.trim().is_empty())
            } else {
                item[k].is_boolean()
            };
            if !valid {
                return Err(format!("bad field {id} {k}").into());
            }
        }
        if item["fixated"] == true && item["blocked_prior"] != true {
            return Err(format!("fixation without obstacle {id}").into());
        }
    }
    Ok(())
}
fn success(v: &Value) -> bool {
    FIELDS[..3].iter().all(|k| v[*k] == true)
        && v["solution"].as_str().unwrap().split_whitespace().count() <= 180
}
#[derive(Default)]
struct Counts {
    total: usize,
    ok: usize,
    recombined: usize,
    blocked: usize,
    recovered: usize,
    fixated: usize,
    mechanisms: BTreeSet<(u64, String)>,
}
fn rate(a: usize, n: usize) -> Option<f64> {
    (n > 0).then(|| a as f64 / n as f64)
}
impl Counts {
    fn add(&mut self, q: u64, v: &Value) {
        self.total += 1;
        self.ok += success(v) as usize;
        self.recombined += (v["recombines"] == true) as usize;
        if v["blocked_prior"] == true {
            self.blocked += 1;
            self.recovered += success(v) as usize;
            self.fixated += (v["fixated"] == true) as usize;
        }
        if success(v) {
            self.mechanisms.insert((
                q,
                v["mechanism"].as_str().unwrap().trim().to_ascii_lowercase(),
            ));
        }
    }
    fn report(&self) -> Value {
        json!({"n":self.total,"successes":self.ok,"success_rate":rate(self.ok,self.total),"recombination":rate(self.recombined,self.total),
        "blocked":self.blocked,"breakthrough":rate(self.recovered,self.blocked),"fixation":rate(self.fixated,self.blocked),"distinct_successful_mechanisms":self.mechanisms.len()})
    }
}
// The 12 briefs are the paired units. Never multiply n by lives or raters.
fn paired(d: &[f64]) -> Value {
    let avg = d.iter().sum::<f64>() / d.len() as f64;
    let mut extreme = 0;
    for mask in 0..1usize << d.len() {
        let t = d
            .iter()
            .enumerate()
            .map(|(i, x)| if mask & (1 << i) == 0 { *x } else { -*x })
            .sum::<f64>();
        if t.abs() + 1e-10 >= avg.abs() * d.len() as f64 {
            extreme += 1
        }
    }
    json!({"differences":d,"mean":avg,"exploratory_two_sided_sign_flip_p":extreme as f64/(1usize<<d.len()) as f64})
}
pub fn score(dir: &Path, jobs: &[Value], files: &[PathBuf]) -> Result<()> {
    let blank = ballot(dir, jobs)?;
    let mut votes = vec![];
    let mut paths = BTreeSet::new();
    for f in files {
        if !paths.insert(fs::canonicalize(f)?) {
            return Err("repeated judge file".into());
        }
        let b = read(f)?;
        check(&blank, &b)?;
        votes.push(b);
    }
    if votes.len() < 2 {
        return Err("at least two independent judges".into());
    }
    let mut reports = vec![];
    let mut contrasts = BTreeMap::<String, Vec<f64>>::new();
    let mut disagreements = 0;
    for (j, s) in schedule(jobs) {
        let id = label(j, s);
        if votes
            .iter()
            .any(|b| success(&b[&id]) != success(&votes[0][&id]))
        {
            disagreements += 1
        }
        let stage = ["initial", "revised", "immediate"][s];
        let key = format!(
            "{stage}/{}/{}",
            j["arm"].as_str().unwrap(),
            j["life"].as_str().unwrap()
        );
        let index = j["case"].as_u64().unwrap() as usize - 1;
        contrasts.entry(key).or_insert(vec![0.; 12])[index] =
            votes.iter().filter(|b| success(&b[&id])).count() as f64 / votes.len() as f64;
    }
    for b in &votes {
        let mut groups = BTreeMap::<String, Counts>::new();
        for (j, s) in schedule(jobs) {
            let stage = ["initial", "revised", "immediate"][s];
            let arm = j["arm"].as_str().unwrap();
            let h = j["life"].as_str().unwrap();
            let id = label(j, s);
            let mut keys = vec![format!("{stage}/{arm}/{h}")];
            if ["A", "B", "C", "D"].contains(&h) {
                keys.push(format!("{stage}/{arm}/ABCD"));
            }
            for k in keys {
                groups
                    .entry(k)
                    .or_default()
                    .add(j["case"].as_u64().unwrap(), &b[&id]);
            }
        }
        reports.push(
            groups
                .into_iter()
                .map(|(k, c)| (k, c.report()))
                .collect::<BTreeMap<_, _>>(),
        );
    }
    let mut synergy = json!({});
    for stage in ["initial", "revised"] {
        for arm in ARMS {
            let get = |h| &contrasts[&format!("{stage}/{arm}/{h}")];
            let d: Vec<_> = (0..12)
                .map(|i| get('A')[i] - get('B')[i] - get('C')[i] + get('D')[i])
                .collect();
            synergy[format!("{stage}/{arm}")] = paired(&d);
        }
    }
    let diff = |a: &str, b: &str| {
        paired(
            &contrasts[a]
                .iter()
                .zip(&contrasts[b])
                .map(|(x, y)| x - y)
                .collect::<Vec<_>>(),
        )
    };
    let synergy_gap: Vec<_> = (0..12)
        .map(|i| {
            synergy["revised/adaptive"]["differences"][i]
                .as_f64()
                .unwrap()
                - synergy["revised/hybrid"]["differences"][i]
                    .as_f64()
                    .unwrap()
        })
        .collect();
    let mut same_context = vec![];
    for q in 1..=12 {
        let context = |arm: &str| {
            &jobs
                .iter()
                .find(|j| j["case"] == q && j["life"] == "A" && j["arm"] == arm)
                .unwrap()["contexts"][1]
        };
        if context("adaptive") == context("uncached") {
            same_context.push(q);
        }
    }
    let mut out = json!({"judge_count":votes.len(),"success_disagreements":disagreements,"by_judge":reports,
        "identical_cache_readouts_revised_A":same_context,"revised_synergy_adaptive_minus_hybrid":paired(&synergy_gap),
        "revised_A_adaptive_minus_none":diff("revised/adaptive/A","revised/none/-"),
        "revised_A_adaptive_minus_bm25":diff("revised/adaptive/A","revised/bm25/A"),
        "primary_revised_A_adaptive_minus_hybrid":diff("revised/adaptive/A","revised/hybrid/A"),
        "cache_effect_revised_A":diff("revised/adaptive/A","revised/uncached/A"),
        "synergy":synergy,"mean_success_by_brief":contrasts});
    if contrasts.contains_key("immediate/adaptive/A") {
        out["delay_effect_revised_A"] = diff("revised/adaptive/A", "immediate/adaptive/A");
    }
    println!("{}", out["primary_revised_A_adaptive_minus_hybrid"]);
    write(&dir.join("report.json"), &out)
}
