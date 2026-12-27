//! Bounded incubation, independent of the dirty-family queues.
use crate::core::creative::{eligible, explore, Search, Source, MAX_IDEAS};
use crate::{EntityProfile, MemoryStore};
use std::collections::BTreeSet;

pub(crate) fn window(ordered: &[String], night: u64, wide: bool) -> Vec<String> {
    let n = ordered.len();
    let start = (night as usize).wrapping_mul(97) % n.max(1);
    ordered
        .iter()
        .cycle()
        .skip(start)
        .take(n.min(if wide { 1024 } else { 128 }))
        .cloned()
        .collect()
}

pub(crate) fn run(store: &mut MemoryStore, profile: &EntityProfile, ordered: &[String], now: u64) {
    if !store.creative.policy.autonomous_rumination {
        return;
    }
    let pool: Vec<_> = ordered
        .iter()
        .take(128)
        .enumerate()
        .filter_map(|(i, id)| {
            let t = store.traces.get(id)?;
            if !eligible(store, profile, t) {
                return None;
            }
            Source::new(t, t, i + 1, 0, 0.0)
        })
        .collect();
    let (candidates, pairs) = explore(&store.creative, &pool, Search::Night, now);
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
    if ordered.len() >= 2 && state.switches.intensive_incubation {
        cycle(store, profile, ordered, now, &mut Default::default());
    }
}

/// Bounded, task-blind incubation. No decay, rewrite or consolidation of
/// episodes, no feedback, no virtual time advance.
pub(crate) fn cycle(
    store: &mut MemoryStore,
    profile: &EntityProfile,
    ids: &[String],
    now: u64,
    report: &mut crate::IncubationReport,
) {
    let tick = store.creative.stats.cycles;
    let n = ids.len();
    let start = (tick as usize).wrapping_mul(997) % n.max(1);
    let pool: Vec<_> = ids
        .iter()
        .cycle()
        .skip(start)
        .take(n.min(1024))
        .enumerate()
        .filter_map(|(i, id)| {
            let t = store.traces.get(id)?;
            if !eligible(store, profile, t) || t.core.trim().is_empty() {
                return None;
            }
            Source::new(t, t, i + 1, 0, 0.)
        })
        .collect();
    let (ranked, pairs) = explore(&store.creative, &pool, Search::Cycle, now);
    report.cycles += 1;
    report.examined += pairs;
    let state = &mut store.creative;
    state.stats.cycles = tick.saturating_add(1);
    // Expire unconfirmed ideas after 128 cycles. Real successes extend
    // survival. Aging never rewrites an idea just because it was proposed.
    let expired: Vec<_> = state
        .ideas
        .iter()
        .filter(|(_, h)| {
            tick.saturating_sub(h.born_cycle) >= 128 + 32 * u64::from(h.successes.min(8))
        })
        .map(|(k, _)| k.clone())
        .collect();
    for k in expired {
        state.ideas.remove(&k);
        report.forgotten += 1;
    }
    let mut used = BTreeSet::new();
    let mut additions = Vec::new();
    for candidate in ranked {
        let h = candidate.idea;
        let [a, b] = &h.sources;
        if candidate.incubated
            || state.ideas.contains_key(&h.key())
            || state.ideas.contains_key(&format!("{}:{b}{a}", b.len()))
            || used.contains(a)
            || used.contains(b)
        {
            continue;
        }
        used.extend(h.sources.iter().cloned());
        additions.push(h);
        if additions.len() == 64 {
            break;
        }
    }
    let excess = (state.ideas.len() + additions.len()).saturating_sub(MAX_IDEAS);
    if excess > 0 {
        let mut order: Vec<_> = state
            .ideas
            .iter()
            .map(|(k, h)| (h.successes, h.born_cycle, k.clone()))
            .collect();
        order.sort_unstable();
        for (_, _, k) in order.into_iter().take(excess) {
            state.ideas.remove(&k);
            report.forgotten += 1;
        }
    }
    report.added += additions.len();
    for h in additions {
        state.ideas.insert(h.key(), h);
    }
}
