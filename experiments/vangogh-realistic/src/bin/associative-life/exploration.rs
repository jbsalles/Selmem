use super::*;
pub(super) const ARMS: [&str; 5] = ["paired", "expanded", "roles", "combined", "placebo"];
pub(super) const NARRATIVE: [&str; 5] = [
    "combined",
    "syntax",
    "learned",
    "rotated_tails",
    "shared_only",
];
// All comparisons use the same book with the previous pair judge enabled.
// An abstention is a miss. Availability is evaluated after selection only.
const FIELDS: [&str; 19] = [
    "passed",
    "abstained",
    "changed_pairs",
    "recovered",
    "lost",
    "revived",
    "revived_pass",
    "changed_operation",
    "feasible",
    "newly_feasible",
    "lost_feasible",
    "ranking_changed",
    "shortlist",
    "stencils",
    "seen_pair",
    "examined",
    "unique_pairs",
    "no_comparisons",
    "no_hypothesis",
];
fn measure(a: &Value, b: &Value) -> Result<[usize; FIELDS.len()]> {
    if !a["query"].is_string()
        || a["query"] != b["query"]
        || !b["pass"].is_boolean()
        || !b["abstain"].is_boolean()
    {
        return Err("unmatched or incomplete probe".into());
    }
    let base = a["pass"] == true;
    let hit = b["pass"] == true;
    let abstain = b["abstain"] == true;
    let issued = a["abstain"] == false && !abstain;
    let revived = a["abstain"] == true && !abstain;
    let possible = b["feasible"] == true;
    let prior = a["feasible"] == true;
    if (abstain && hit)
        || b["examined"].as_u64().unwrap_or(0) > 512
        || (!abstain && !b["sources"].is_array())
    {
        return Err("invalid search output".into());
    }
    Ok([
        hit as usize,
        abstain as usize,
        (issued && judgment::different(a, b)) as usize,
        (hit && !base) as usize,
        (base && !hit) as usize,
        revived as usize,
        (revived && hit) as usize,
        (issued && a["op"] != b["op"]) as usize,
        possible as usize,
        (possible && !prior) as usize,
        (!possible && prior) as usize,
        (a["ranking_hash"] != b["ranking_hash"]) as usize,
        b["shortlist"].as_u64().unwrap_or(0) as usize,
        b["stencils"].as_u64().unwrap_or(0) as usize,
        (b["seen_pair"] == true) as usize,
        b["examined"].as_u64().unwrap_or(0) as usize,
        b["unique_pairs"].as_u64().unwrap_or(0) as usize,
        (abstain && b["examined"] == 0) as usize,
        (abstain && b["candidates"] == 0) as usize,
    ])
}
pub(super) fn report(out: &Path) -> Result<()> {
    summarize(out, &ARMS, "paired")
}
pub(super) fn narrative_report(out: &Path) -> Result<()> {
    summarize(out, &NARRATIVE, "combined")
}
fn summarize(out: &Path, arms: &[&str], reference: &str) -> Result<()> {
    let mut runs = Vec::new();
    for i in 0..96 {
        let r: Value = serde_json::from_slice(&fs::read(out.join(format!("{i:02}.json")))?)?;
        let (q, h, d) = job(i);
        if r["job"] != i || r["case"] != q + 1 || r["life"] != h.to_string() || r["dense"] != d {
            return Err("job mismatch".into());
        }
        runs.push(r);
    }
    let mut csv = format!(
        "case,life,press,day,arm,{},visible_both,workspace_both,link,tokens\n",
        FIELDS.join(",")
    );
    let mut summary = json!({});
    if reference == "combined" {
        csv.pop();
        csv.push_str(",narrative_link,shared_continuation\n");
    }
    for (stage, day) in [210, 217].into_iter().enumerate() {
        for &arm in arms {
            let mut totals = [0; FIELDS.len()];
            let mut transfer = [[0_usize; 3]; 4];
            let mut by_case = [0_i32; 12];
            let mut by_press = [0_usize; 2];
            let mut tab = json!({"n":384});
            let mut parallel = [0usize; 4];
            let mut shared = [0usize; 4];
            for (i, row) in runs.iter().enumerate() {
                let (q, h, d) = job(i);
                let phase = &row["phases"][stage];
                let arm_data = &phase[arm];
                if phase["day"] != day || arm_data["probes"].as_array().is_none_or(|v| v.len() != 4)
                {
                    return Err("missing phase or probe".into());
                }
                let mut counts = [0; FIELDS.len()];
                for k in 0..4 {
                    let metrics = measure(&phase[reference]["probes"][k], &arm_data["probes"][k])?;
                    for (n, x) in counts.iter_mut().zip(metrics) {
                        *n += x;
                    }
                }
                for (n, x) in totals.iter_mut().zip(counts) {
                    *n += x;
                }
                by_case[q] += counts[3] as i32 - counts[4] as i32;
                by_press[d as usize] += counts[0];
                let p = &arm_data["pilot"];
                let visible: [bool; 2] = serde_json::from_value(p["visible"].clone())?;
                let workspace: [bool; 2] = serde_json::from_value(p["workspace"].clone())?;
                let link = p["link"].as_bool().ok_or("missing link")?;
                let ws = p["workspace_text"].as_str().ok_or("missing workspace")?;
                parallel[i % 4] +=
                    usize::from(ws.contains("possible transition + [2] possible transition"));
                shared[i % 4] +=
                    usize::from(ws.contains("Could the two processes lead to a similar result"));
                let hits = [visible == [true, true], workspace == [true, true], link];
                if p["tokens"].as_u64().is_none_or(|t| t > BUDGET as u64) || (link && !hits[1]) {
                    return Err("invalid transfer".into());
                }
                for (n, x) in transfer[i % 4].iter_mut().zip(hits) {
                    *n += usize::from(x);
                }
                let press = if d { "dense" } else { "sparse" };
                let values = counts.map(|n| n.to_string()).join(",");
                csv += &format!(
                    "{},{h},{press},{day},{arm},{values},{},{},{},{}\n",
                    q + 1,
                    hits[0],
                    hits[1],
                    hits[2],
                    p["tokens"]
                );
                if reference == "combined" {
                    csv.pop();
                    csv += &format!(
                        ",{},{}\n",
                        ws.contains("possible transition + [2] possible transition"),
                        ws.contains("Could the two processes lead to a similar result")
                    );
                }
            }
            for (field, total) in FIELDS.into_iter().zip(totals) {
                tab[field] = json!(total);
            }
            tab["net_by_case"] = json!(by_case);
            tab["sparse"] = json!(by_press[0]);
            tab["dense"] = json!(by_press[1]);
            for (h, [both, workspace, links]) in "ABCD".chars().zip(transfer) {
                tab["transfer"][h.to_string()] =
                    json!({"n":24,"both":both,"workspace":workspace,"links":links});
            }
            if reference == "combined" {
                tab["narrative_links_ABCD"] = json!(parallel);
                tab["shared_continuation_ABCD"] = json!(shared);
            }
            summary[day.to_string()][arm] = tab;
        }
    }
    fs::write(out.join("results.csv"), csv)?;
    fs::write(
        out.join("summary.json"),
        serde_json::to_vec_pretty(&summary)?,
    )?;
    println!("{}", serde_json::to_string_pretty(&summary)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_attempts_are_not_pair_replacements() {
        let a = json!({"query":"test","abstain":true,"pass":false});
        let mut b =
            json!({"query":"test","abstain":false,"pass":true,"sources":["x","y"],"examined":512});
        let counts = measure(&a, &b).unwrap();
        assert_eq!(&counts[..8], &[1, 0, 0, 1, 0, 1, 1, 0]);
        b["examined"] = json!(513);
        assert!(measure(&a, &b).is_err());
    }
}
