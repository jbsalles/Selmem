//! Bounded incubation, independent of the dirty-family queues.
use crate::core::creative::{eligible, explore, Source, MAX_IDEAS};
use crate::{EntityProfile, MemoryStore};
use std::collections::BTreeSet;

pub(crate) fn window(ordered: &[String], night: u64) -> Vec<String> {
    let n = ordered.len();
    let start = (night as usize).wrapping_mul(97) % n.max(1);
    ordered
        .iter()
        .cycle()
        .skip(start)
        .take(n.min(128))
        .cloned()
        .collect()
}

pub(crate) fn run(store: &mut MemoryStore, profile: &EntityProfile, ordered: &[String], now: u64) {
    if !store.creative.policy.autonomous_rumination {
        return;
    }
    let pool: Vec<_> = ordered
        .iter()
        .enumerate()
        .filter_map(|(i, id)| {
            let t = store.traces.get(id)?;
            if !eligible(store, profile, t) {
                return None;
            }
            Source::new(t, t, i + 1, 0, 0.0)
        })
        .collect();
    let (candidates, pairs) = explore(&store.creative, &pool, true, now);
    let state = &mut store.creative;
    state.stats.nights = state.stats.nights.saturating_add(1);
    state.stats.last_pairs = pairs;
    state.stats.last_added = 0;
    let mut used = BTreeSet::new();
    for candidate in candidates {
        let h = candidate.idea;
        if candidate.incubated || h.sources.iter().any(|id| used.contains(id)) {
            continue;
        }
        if state.ideas.len() >= MAX_IDEAS {
            let victim = state
                .ideas
                .iter()
                .min_by_key(|(key, h)| (h.successes, h.created_at, *key))
                .map(|(key, _)| key.clone())
                .unwrap();
            state.ideas.remove(&victim);
        }
        used.extend(h.sources.iter().cloned());
        state.ideas.insert(h.key(), h);
        state.stats.last_added += 1;
        if state.stats.last_added == 8 {
            break;
        }
    }
    state.stats.fatigue = (state.stats.fatigue * 0.9
        + if state.stats.last_added == 0 {
            0.1
        } else {
            0.0
        })
    .min(1.0);
}
