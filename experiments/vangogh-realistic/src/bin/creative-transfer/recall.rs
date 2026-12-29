use super::*;
use diary::*;
use std::time::Instant;

fn project(
    m: &mut SelectiveMemory,
    query: &str,
    profile: MemoryProfile,
    ids: &[Vec<String>; 2],
) -> Result<Value> {
    m.set_memory_profile(profile)?;
    m.set_memory_context_options(MemoryContextOptions {
        max_episodes: 32,
        episode_words: 100,
        words: 8000,
        token_budget: Some(BUDGET),
        token_counter: tokens,
        ..Default::default()
    })?;
    let draft = m.open_mouth_readonly(query);
    let ctx = draft.memory_reply().filtered_context();
    let w = ctx.creative_workspace.as_ref();
    let intent = draft.creative_intent.as_ref();
    let text = ctx.to_json();
    let delivered = ids.each_ref().map(|id| {
        id.iter().any(|id| {
            ctx.episodes.iter().any(|e| &e.trace_id == id)
                || w.is_some_and(|v| v.source_ids.contains(id))
        })
    });
    let v = json!({"text":text,"tokens":tokens(&text),"route":format!("{:?}",ctx.intent),"episodes":ctx.episodes.len(),"slots":delivered,"workspace":w.is_some(),"from_cache":intent.is_some_and(|i|i.from_incubated_pair()),"hypotheses":m.creative_stats().hypotheses});
    m.cancel_mouth(&draft);
    if tokens(&text) > BUDGET {
        return Err("memory budget exceeded".into());
    }
    Ok(v)
}

// Apply a surgical intervention only to the lab's own disposable text snapshot.
// Both readouts go through the same save/load round trip and the Adaptive router.
pub(super) fn snapshots(
    m: &mut SelectiveMemory,
    path: &Path,
) -> Result<(SelectiveMemory, SelectiveMemory)> {
    m.path = Some(path.to_owned());
    m.save()?;
    m.path = None;
    let full = SelectiveMemory::open(path, EntityProfile::new("Studio"))?;
    let original = fs::read_to_string(path)?;
    let mut removed = 0;
    let filtered: String = original
        .split_inclusive('\n')
        .filter(|l| {
            let hit = l.starts_with("creative-hypothesis ");
            removed += usize::from(hit);
            !hit
        })
        .collect();
    let header = filtered
        .lines()
        .find(|l| l.starts_with("creative-dynamics v3 "))
        .ok_or("expected v3 header")?;
    let mut fields: Vec<_> = header.split_ascii_whitespace().collect();
    if fields[11].parse::<usize>()? != removed {
        return Err("cache length mismatch".into());
    }
    fields[11] = "0";
    let filtered = filtered.replacen(header, &fields.join(" "), 1);
    fs::write(path, filtered)?;
    let ablated = SelectiveMemory::open(path, EntityProfile::new("Studio"))?;
    fs::remove_file(path)?;
    if removed != m.creative_stats().hypotheses
        || removed != full.creative_stats().hypotheses
        || ablated.creative_stats().hypotheses != 0
        || full.clock.now() != ablated.clock.now()
    {
        return Err("unmatched incubation checkpoints".into());
    }
    Ok((full, ablated))
}

pub fn life(
    dir: &Path,
    q: usize,
    h: char,
    n: usize,
    extended: bool,
    vectors: &hybrid::Vectors,
) -> Result<Value> {
    let rows = cases();
    let row = &rows[q];
    let notes = pair(row, h);
    let mut profile = EntityProfile::new("Studio");
    profile.max_recall = 32;
    let mut m = SelectiveMemory::new(profile).with_seed(7000 + q as u32);
    m.clock.origin_real = 4_000_000_000; // Fixed future origin makes wall elapsed zero.
    let mut docs = vec![];
    let mut total = 0;
    let mut kept = 0;
    let slots = [n * 5 / 3, n * 5 * 4 / 5];
    let mut ids = [vec![], vec![]];
    let mut phases = vec![];
    let start = Instant::now();
    for day in 0..n + 7 {
        if day == n {
            // The same constraint is recorded in every history. Never teach from an actor answer.
            let task = format!(
                "I received this commission. {} New requirement: {}",
                row[0], row[1]
            );
            m.live_with(EncodeInput::observed(&task, "commission"));
            docs.push(task);
        }
        for _ in 0..5 {
            let i = docs.len();
            let slot = slots
                .iter()
                .position(|&s| i >= s && i - s < 6 * 21 && (i - s) % 21 == 0);
            let text = event(q, i, slot.map(|s| (s, notes[s])));
            total += tokens(&text);
            let id = format!("day-{i}");
            let mut input = EncodeInput::observed(&text, &id);
            input.source = "diary";
            if i % 7 == slots[0] % 7 || i % 7 == slots[1] % 7 || i % 31 == 0 {
                input.self_relevance = 0.85;
                input.arousal = 0.7;
                input.permanence = 0.9;
            }
            let d = m.live_with(input);
            if let Some(s) = slot {
                ids[s].extend(d.trace_id);
            }
            kept += usize::from(d.kept);
            docs.push(text);
        }
        m.advance_hours(24.);
        if day % 7 == 6 {
            m.sleep_deep();
        } else {
            m.sleep();
        }

        if day + 1 == n || day + 1 == n + 7 {
            m.incubate_creative(5)?;
            let (mut full, mut empty) =
                snapshots(&mut m, &dir.join(format!("life-{q}-{h}.vault")))?;
            let revised = format!("{} {}", row[0], row[1]);
            let query = if day + 1 == n { row[0] } else { &revised };
            let mut p = json!({"events":docs.len(),"kept":kept,"tokens":total,"admitted":ids,"stream":hash(docs.join("\n"))});
            let [raw, hybrid] = vectors.raw(&docs, query, notes);
            p["bm25"] = raw;
            p["hybrid"] = hybrid;
            p["adaptive"] = project(&mut full, query, MemoryProfile::Adaptive, &ids)?;
            p["uncached"] = project(&mut empty, query, MemoryProfile::Adaptive, &ids)?;
            p["minimal"] = project(&mut full, query, MemoryProfile::Minimal, &ids)?;
            if extended && day + 1 == n {
                p["immediate"] = project(&mut full, &revised, MemoryProfile::Adaptive, &ids)?;
            }
            eprintln!(
                "Adaptive slots={} case={} life={} diary_tokens={} route={} hypotheses={} elapsed={:?}",
                p["adaptive"]["slots"],
                q + 1,
                h,
                total,
                p["adaptive"]["route"],
                p["adaptive"]["hypotheses"],
                start.elapsed()
            );
            phases.push(p);
        }
    }
    Ok(json!(phases))
}
