use super::*;
use crate::core::self_model::observed_effect;
use crate::encode::scoring::access_value;
use crate::recall::retrieve::context::focus::{
    memory_mask, ABSENCE, CHANGE, EVIDENCE, EXCHANGE, LIMIT,
};
use crate::{EntityProfile, MemoryStore};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn eligible(store: &MemoryStore, profile: &EntityProfile, t: &MemoryTrace) -> bool {
    lived(t) && store.normative.get(&t.id).is_none() && access_value(t, profile) > 0.05
}

pub(crate) struct Source<'a> {
    trace: &'a MemoryTrace,
    root: &'a MemoryTrace,
    mask: u16,
    note: usize,
    matched: u16,
    relevance: f32,
}
impl<'a> Source<'a> {
    pub fn new(
        trace: &'a MemoryTrace,
        root: &'a MemoryTrace,
        note: usize,
        matched: u16,
        relevance: f32,
    ) -> Option<Self> {
        let mask = memory_mask(trace);
        (mask != 0).then_some(Self {
            trace,
            root,
            mask,
            note,
            matched,
            relevance,
        })
    }
}
fn same(a: &MemoryTrace, b: &MemoryTrace) -> bool {
    a.id == b.id
        || (a.observation_id.is_some() && a.observation_id == b.observation_id)
        || (a.archive_id.is_some() && a.archive_id == b.archive_id)
}

pub(crate) fn still_supported(
    store: &MemoryStore,
    profile: &EntityProfile,
    intent: &CreativeIntent,
) -> bool {
    let h = intent.hypothesis();
    let source = |i: usize| {
        let t = store.traces.get(&h.sources[i])?;
        if !eligible(store, profile, t) {
            return None;
        }
        Source::new(t, t, 0, 0, 0.).filter(|s| s.mask & (1 << h.facets[i]) != 0)
    };
    source(0)
        .zip(source(1))
        .and_then(|(a, b)| relation(&a, &b))
        .is_some_and(|(op, _)| op == h.operation)
}

fn relation(a: &Source<'_>, b: &Source<'_>) -> Option<(CreativeOperation, f32)> {
    use CreativeOperation::*;
    let (x, y) = (a.trace, b.trace);
    if same(x, y) || same(a.root, b.root) || same(a.root, y) || same(b.root, x) {
        return None;
    }
    if let Some((l, r)) = observed_effect(x).zip(observed_effect(y)) {
        if l.action == r.action && l.outcome != r.outcome {
            return Some((Contradiction, 1.0));
        }
        if l.action != r.action && l.outcome == r.outcome {
            return Some((Substitution, 1.0));
        }
    }
    let shared = a.mask & b.mask;
    let stake = x.stake_kind == y.stake_kind && x.stake_kind.token() != "none";
    let cross = x.schema != y.schema;
    if shared == 0 && !stake {
        // Loss cues already share LIMIT. Even distant pairs need a pivot.
        return None;
    }
    let op = if (a.mask ^ b.mask) & ABSENCE != 0 {
        Absence
    } else if x.valence * y.valence < -0.04 {
        PerspectiveShift
    } else if shared & CHANGE != 0 {
        Inversion
    } else if shared & LIMIT != 0 {
        ConstraintTransfer
    } else if shared & EVIDENCE != 0 {
        Abstraction
    } else if shared & EXCHANGE != 0 {
        Recombination
    } else if cross {
        Analogy
    } else {
        Juxtaposition
    };
    Some((
        op,
        0.55 + if stake { 0.20 } else { 0.0 } + 0.1 * shared.count_ones().min(2) as f32,
    ))
}

fn cue(mask: u16, fallback: u16) -> usize {
    (if mask == 0 { fallback } else { mask }).trailing_zeros() as usize
}

// Inspect at most 32 anchors and 16 distinct partners each. Night and wake
// use the same operations. A wake candidate must also match the actual task.
pub(crate) fn explore(
    state: &State,
    pool: &[Source<'_>],
    night: bool,
    now: u64,
) -> (Vec<CreativeIntent>, usize) {
    if pool.len() < 2 {
        return (Vec::new(), 0);
    }
    let mut ranked = Vec::new();
    let mut attempts = 0;
    let mut anchors: Vec<_> = pool
        .iter()
        .enumerate()
        .filter(|(_, a)| night || a.matched != 0)
        .collect();
    anchors.sort_by(|(_, x), (_, y)| {
        let rank = |s: &Source<'_>| s.relevance + 0.25 * s.trace.self_relevance;
        rank(y).total_cmp(&rank(x))
    });
    let pos: BTreeMap<_, _> = pool
        .iter()
        .enumerate()
        .map(|(i, x)| (x.trace.id.as_str(), i))
        .collect();
    let mut cached = BTreeMap::<&str, Vec<usize>>::new();
    if state.policy.autonomous_rumination {
        for h in state.ideas.values() {
            if let Some(&j) = pos.get(h.sources[1].as_str()) {
                cached.entry(&h.sources[0]).or_default().push(j);
            }
        }
        for js in cached.values_mut() {
            js.sort_unstable();
        }
    }
    for (i, a) in anchors.into_iter().take(32) {
        let mut partners = Vec::new();
        let mut include = |j| {
            if i != j && partners.len() < 16 && !partners.contains(&j) {
                partners.push(j);
            }
        };
        if let Some(js) = cached.get(a.trace.id.as_str()) {
            for &j in js.iter().take(4) {
                include(j);
            }
        }
        let n = pool.len();
        let curiosity = state.policy.curiosity;
        // Nearby ranks, a rotating adjacent window and widely spaced probes.
        let shift = (state.stats.nights as usize).wrapping_add(state.trials.len()) % n;
        if curiosity {
            let distant = if state.stats.fatigue > 0.6 { 1 } else { 3 };
            for k in 0..distant {
                include((i + shift + (2 * k + 1) * n / (2 * distant)) % n);
            }
            for k in 0..4 {
                include((i + shift + 5 + k) % n);
            }
        }
        for k in 1..=16.min(n - 1) {
            include((i + k) % n);
        }
        for j in partners {
            attempts += 1;
            let b = &pool[j];
            let Some((op, coherence)) = relation(a, b) else {
                continue;
            };
            let x = cue(
                a.matched & !b.mask,
                if a.matched != 0 {
                    a.matched
                } else if a.mask & !b.mask != 0 {
                    a.mask & !b.mask
                } else {
                    a.mask
                },
            );
            let other = b.mask & !(1 << x);
            if other == 0 {
                continue;
            }
            let y = cue(other & !a.mask, other);
            let surprise_bits = if state.policy.subjective_surprise {
                state.surprise(x, y)
            } else {
                0.0
            };
            let resonance =
                ((a.trace.self_relevance + b.trace.self_relevance) * 0.5).clamp(0.0, 1.0);
            let distance =
                1.0 - (a.mask & b.mask).count_ones() as f32 / (a.mask | b.mask).count_ones() as f32;
            let potential = 0.5 * distance
                + if a.trace.schema != b.trace.schema {
                    0.5
                } else {
                    0.15
                };
            let mut idea = CreativeHypothesis {
                sources: [a.trace.id.clone(), b.trace.id.clone()],
                operation: op,
                facets: [x as u8, y as u8],
                surprise_bits,
                coherence,
                resonance,
                potential,
                created_at: now,
                applications: 0,
                successes: 0,
            };
            let old = state.ideas.get(&idea.key()).filter(|h| {
                state.policy.autonomous_rumination && h.operation == op && h.facets == idea.facets
            });
            let incubated = old.is_some();
            if let Some(h) = old {
                idea.created_at = h.created_at;
                idea.applications = h.applications;
                idea.successes = h.successes;
            }
            let mut score = coherence
                * (0.6 + 0.4 * resonance)
                * (0.5 + 0.5 * potential)
                * (1.0 + surprise_bits / 4.0);
            if !night {
                score *= 0.5 + a.relevance + 0.25 * b.relevance;
            }
            if incubated && !night {
                score *= 1.25;
            }
            if curiosity {
                let drive = 1.0 - 0.8 * state.stats.fatigue;
                score *= (1.0 + drive * distance) / (1.0 + 0.25 * idea.applications as f32);
                if night && incubated {
                    score *= 0.4;
                }
            }
            if state.policy.reinforcement {
                let pref = state.preference(op);
                score *= 1.0 + 0.6 * pref.confidence() * pref.expected_reward;
            }
            ranked.push(CreativeIntent {
                idea,
                notes: [a.note, b.note],
                incubated,
                score,
            });
        }
    }
    ranked.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut seen = BTreeSet::new();
    ranked.retain(|p| {
        let [a, b] = p.notes;
        seen.insert((a.min(b), a.max(b)))
    });
    (ranked, attempts)
}
