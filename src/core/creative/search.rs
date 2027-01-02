use super::levels::Features;
use super::*;
use crate::core::self_model::observed_effect;
use crate::encode::scoring::access_value;
use crate::recall::retrieve::context::focus::{
    memory_mask, ABSENCE, CHANGE, EVIDENCE, EXCHANGE, LIMIT,
};
use crate::CreativeStrategy;
use crate::{EntityProfile, MemoryStore};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn eligible(store: &MemoryStore, profile: &EntityProfile, t: &MemoryTrace) -> bool {
    lived(t, store.creative.switches.conversation)
        && store.normative.get(&t.id).is_none()
        && access_value(t, profile) > if t.source == "talk" { 0.10 } else { 0.05 }
}

pub(crate) struct Source<'a> {
    trace: &'a MemoryTrace,
    root: &'a MemoryTrace,
    mask: u16,
    note: usize,
    matched: u16,
    relevance: f32,
    features: Features,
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
            features: Features::of(trace),
        })
    }
}
pub(super) fn same(a: &MemoryTrace, b: &MemoryTrace) -> bool {
    a.id == b.id
        || (a.observation_id.is_some() && a.observation_id == b.observation_id)
        || (a.archive_id.is_some() && a.archive_id == b.archive_id)
}

pub(crate) fn still_supported(
    store: &MemoryStore,
    profile: &EntityProfile,
    intent: &CreativeIntent,
) -> bool {
    check_support(store, profile, intent.hypothesis(), true)
}
pub(super) fn supports(
    store: &MemoryStore,
    profile: &EntityProfile,
    h: &CreativeHypothesis,
) -> bool {
    check_support(store, profile, h, false)
}
fn check_support(
    store: &MemoryStore,
    profile: &EntityProfile,
    h: &CreativeHypothesis,
    executed: bool,
) -> bool {
    let source = |i: usize| {
        let t = store.traces.get(&h.sources[i])?;
        if !eligible(store, profile, t) {
            return None;
        }
        Source::new(t, t, 0, 0, 0.).filter(|s| s.mask & (1 << h.facets[i]) != 0)
    };
    source(0).zip(source(1)).is_some_and(|(a, b)| {
        if store.creative.profile == MemoryProfile::Adaptive
            && store.creative.search_options.roles
            && super::roles::relation(a.trace, b.trace) == Some(h.operation)
        {
            return true;
        }
        operations(&a, &b, true)
            .iter()
            .any(|(op, _)| *op == h.operation)
            || (executed
                && h.operation == CreativeOperation::Analogy
                && super::narrative::Model::build(store, profile)
                    .and_then(|m| m.link(a.trace, b.trace))
                    .is_some())
    })
}

fn independent(a: &Source<'_>, b: &Source<'_>) -> bool {
    !same(a.trace, b.trace)
        && !same(a.root, b.root)
        && !same(a.root, b.trace)
        && !same(b.root, a.trace)
}

fn relation(a: &Source<'_>, b: &Source<'_>) -> Option<(CreativeOperation, f32)> {
    use CreativeOperation::*;
    let (x, y) = (a.trace, b.trace);
    if !independent(a, b) {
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

pub(crate) fn explore(
    state: &State,
    pool: &[Source<'_>],
    mode: Search<'_>,
    now: u64,
) -> (Vec<CreativeIntent>, usize) {
    explore_with(state, pool, mode, now, None, |_| {})
}

pub(crate) fn explore_with(
    state: &State,
    pool: &[Source<'_>],
    mode: Search<'_>,
    now: u64,
    narrative: Option<&super::narrative::Model>,
    select: impl FnOnce(&mut [CreativeIntent]),
) -> (Vec<CreativeIntent>, usize) {
    let (night, wide, options) = match mode {
        Search::Night => (true, false, CreativeStrategy::default()),
        Search::Cycle => (true, true, CreativeStrategy::default()),
        Search::Wake(s) | Search::Adaptive(s, _) => (false, false, s),
    };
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
            if let (Some(&i), Some(&j)) = (
                pos.get(h.sources[0].as_str()),
                pos.get(h.sources[1].as_str()),
            ) {
                cached.entry(&h.sources[0]).or_default().push(j);
                if options.reactivate {
                    cached.entry(&h.sources[1]).or_default().push(i);
                }
            }
        }
        for js in cached.values_mut() {
            js.sort_unstable();
            js.dedup();
        }
    }
    if options.reactivate {
        anchors.sort_by_key(|(_, s)| !cached.contains_key(s.trace.id.as_str()));
    }
    if wide && !anchors.is_empty() {
        let r = state.stats.cycles.wrapping_mul(509) as usize % anchors.len();
        anchors.rotate_left(r);
    }
    // No new nightly hypotheses or new source text. Only already rendered
    // sources compete. A direct lexical hit without a shared task facet can
    // seed a second pass but cannot displace an existing operation.
    let adaptive = !night && state.profile == MemoryProfile::Adaptive && options.compete;
    let expand = adaptive && state.search_options.expand;
    let roles = adaptive && state.search_options.roles;
    let mut additional = Vec::new();
    if expand && anchors.len() < 32 {
        let mut secondary: Vec<_> = pool
            .iter()
            .enumerate()
            .filter(|(_, a)| a.matched == 0 && a.relevance > 0.)
            .collect();
        secondary.sort_by(|(_, x), (_, y)| y.relevance.total_cmp(&x.relevance));
        anchors.extend(secondary.into_iter().take(32 - anchors.len()));
    }
    let width = if expand {
        512 / anchors.len().clamp(1, 32)
    } else {
        16
    };
    for (i, a) in anchors.into_iter().take(if wide { 512 } else { 32 }) {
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
        let offset = if wide {
            state.stats.cycles.wrapping_mul(37) as usize
        } else {
            0
        };
        let shift = (state.stats.nights as usize)
            .wrapping_add(state.trials.len())
            .wrapping_add(offset)
            % n;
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
        // Spend unused comparisons after the legacy nominations. One
        // representative per distinct core before repeats. An attested
        // output/input chain outranks mere novelty here.
        let legacy = if a.matched == 0 && !night {
            0
        } else {
            partners.len()
        };
        if expand && partners.len() < width {
            let mut used: BTreeSet<_> = partners
                .iter()
                .map(|&j| pool[j].trace.core.as_str())
                .collect();
            let mut rest = Vec::new();
            for (j, b) in pool.iter().enumerate().take(128) {
                if i == j || partners.contains(&j) || !independent(a, b) {
                    continue;
                }
                let typed = roles && super::roles::relation(a.trace, b.trace).is_some();
                let fresh = used.insert(&b.trace.core);
                let distance = (a.mask ^ b.mask).count_ones();
                rest.push((!typed, !fresh, std::cmp::Reverse(distance), j));
            }
            rest.sort_unstable();
            partners.extend(rest.into_iter().take(width - partners.len()).map(|r| r.3));
        }
        for (index, j) in partners.into_iter().enumerate() {
            attempts += 1;
            let b = &pool[j];
            let extra = index >= legacy;
            if (expand || roles)
                && crate::core::self_model::facets_conflict(
                    &a.trace.personal.scope_facets,
                    &b.trace.personal.scope_facets,
                )
            {
                continue;
            }
            let mut variants = operations(a, b, options.compete);
            let learned = if roles && independent(a, b) {
                super::roles::relation(a.trace, b.trace)
            } else {
                None
            };
            // A learned parallel can rescue an otherwise incompatible pair.
            // It is still subject to the two distinct supported cue bits.
            let parallel =
                if adaptive && variants.is_empty() && learned.is_none() && independent(a, b) {
                    narrative.and_then(|m| m.link(a.trace, b.trace))
                } else {
                    None
                };
            let learned = learned.or_else(|| parallel.map(|_| CreativeOperation::Analogy));
            let added = learned.filter(|op| !variants.iter().any(|v| v.0 == *op));
            if let Some(op) = added {
                variants.push((op, parallel.map_or(0.88, |r| 0.55 + 0.33 * r.weight)));
            }
            if variants.is_empty() {
                continue;
            }
            let old = |x: &Source<'_>, y: &Source<'_>| {
                state.ideas.get(&format!(
                    "{}:{}{}",
                    x.trace.id.len(),
                    x.trace.id,
                    y.trace.id
                ))
            };
            let linked = if options.reactivate && state.policy.autonomous_rumination {
                old(a, b)
                    .map(|h| (h, false))
                    .or_else(|| old(b, a).map(|h| (h, true)))
                    .filter(|(h, reverse)| {
                        let k = usize::from(*reverse);
                        a.mask & (1 << h.facets[k]) != 0 && b.mask & (1 << h.facets[1 - k]) != 0
                    })
            } else {
                None
            };
            let default_x = cue(
                a.matched & !b.mask,
                if a.matched != 0 {
                    a.matched
                } else if a.mask & !b.mask != 0 {
                    a.mask & !b.mask
                } else {
                    a.mask
                },
            );
            for (op, coherence) in variants {
                // In competition the incubation bonus belongs to the pair.
                // Only an exact operation match earns incubation credit.
                let link = linked
                    .filter(|(h, _)| added != Some(op) && (options.compete || h.operation == op));
                let (x, y) = if let Some((h, reverse)) = link {
                    let k = usize::from(reverse);
                    (h.facets[k] as usize, h.facets[1 - k] as usize)
                } else {
                    let other = b.mask & !(1 << default_x);
                    if other == 0 {
                        continue;
                    }
                    (default_x, cue(other & !a.mask, other))
                };
                let mut components = [None; 5];
                if state.policy.subjective_surprise {
                    let base = state.surprise(x, y);
                    components[0] = Some(base);
                    if options.multilevel {
                        components = state.levels.score(x, &b.features, base);
                    }
                }
                let surprise_bits = components.iter().flatten().sum::<f32>()
                    / components.iter().flatten().count().max(1) as f32;
                let resonance =
                    ((a.trace.self_relevance + b.trace.self_relevance) * 0.5).clamp(0.0, 1.0);
                let distance = 1.0
                    - (a.mask & b.mask).count_ones() as f32 / (a.mask | b.mask).count_ones() as f32;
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
                    born_cycle: state.stats.cycles,
                    applications: 0,
                    successes: 0,
                };
                let mut notes = [a.note, b.note];
                if link.is_some_and(|(_, rev)| rev) {
                    idea.sources.swap(0, 1);
                    idea.facets.swap(0, 1);
                    notes.swap(0, 1);
                }
                let old = state.ideas.get(&idea.key()).filter(|h| {
                    state.policy.autonomous_rumination
                        && h.operation == op
                        && h.facets == idea.facets
                });
                let incubated = old.is_some();
                if let Some(h) = old {
                    idea.created_at = h.created_at;
                    idea.born_cycle = h.born_cycle;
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
                if (incubated || link.is_some()) && !night {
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
                    if options.compete {
                        score /= 1. + 0.08 * (pref.attempts as f32).ln_1p();
                    }
                }
                let target = if extra || added == Some(op) {
                    &mut additional
                } else {
                    &mut ranked
                };
                target.push(CreativeIntent {
                    idea,
                    notes,
                    components,
                    incubated,
                    incubated_pair: incubated || link.is_some(),
                    score,
                });
            }
        }
    }
    ranked.sort_by(|a, b| b.score.total_cmp(&a.score));
    if let Search::Adaptive(strategy, query) = mode {
        if strategy.compete && state.policy.curiosity {
            // Resolve close alternatives before deduplicating pairs. Each
            // operation has one ticket regardless of its number of supports.
            let drive = (1. - state.stats.fatigue).clamp(0., 1.);
            let mut seen = BTreeSet::new();
            let mut best = ranked.first().map_or(0., CreativeIntent::score);
            let mut winner = 0;
            let salt = crate::util::sha256::hex(query.trim().to_lowercase().as_bytes());
            for (i, candidate) in ranked.iter().enumerate() {
                let op = candidate.idea.operation;
                if !seen.insert(op) {
                    continue;
                }
                let confidence = state.preference(op).confidence();
                let digest = crate::util::sha256::hex(format!("{salt}/{op:?}").as_bytes());
                let draw = u16::from_str_radix(&digest[..4], 16).unwrap() as f32 / u16::MAX as f32;
                // Even at full curiosity an alternative below 1/1.18
                // of the top supported score cannot displace it.
                let value = candidate.score * (1. + 0.18 * drive * (1. - confidence) * draw);
                if value > best {
                    best = value;
                    winner = i;
                }
            }
            if winner > 0 {
                ranked[..=winner].rotate_right(1);
            }
        }
    }

    if !additional.is_empty() {
        additional.sort_by(|a, b| b.score.total_cmp(&a.score));
        if let Some(first) = ranked.first() {
            let op = first.hypothesis().operation;
            additional.retain(|c| c.hypothesis().operation == op);
        }
        ranked.extend(additional);
    }
    select(&mut ranked);
    let mut seen = BTreeSet::new();
    ranked.retain(|p| {
        let [a, b] = p.notes;
        seen.insert((a.min(b), a.max(b)))
    });
    (ranked, attempts)
}

pub(crate) enum Search<'a> {
    Adaptive(CreativeStrategy, &'a str),
    Night,
    Cycle,
    Wake(CreativeStrategy),
}

// All compatible operations enter the same competition. The legacy decision
// tree remains available as a control with exactly its previous weights.
fn operations(a: &Source<'_>, b: &Source<'_>, compete: bool) -> Vec<(CreativeOperation, f32)> {
    use CreativeOperation::*;
    let Some((first, strength)) = relation(a, b) else {
        return Vec::new();
    };
    if !compete {
        return vec![(first, strength)];
    }
    let (x, y) = (a.trace, b.trace);
    let common = a.mask & b.mask;
    let diff = a.mask ^ b.mask;
    let contrast = (x.valence - y.valence).abs() * 0.5;
    let cross = x.schema != y.schema;
    let distance = diff.count_ones() as f32 / (a.mask | b.mask).count_ones() as f32;
    let mut out = Vec::new();
    if matches!(first, Substitution | Contradiction) {
        out.push((first, 1.0));
    }
    let mut offer = |op, allowed, fit: f32, task: u16| {
        if allowed {
            let relevance = if a.matched & task != 0 { 0.12 } else { 0. };
            out.push((op, (0.45 * strength + 0.43 * fit + relevance).min(1.0)));
        }
    };
    offer(
        Absence,
        diff & ABSENCE != 0,
        if x.absence.is_some() || y.absence.is_some() {
            0.96
        } else {
            0.68
        },
        ABSENCE,
    );
    offer(
        PerspectiveShift,
        x.valence * y.valence < -0.04,
        0.6 + 0.4 * contrast,
        crate::recall::retrieve::context::focus::FEELING,
    );
    offer(
        Inversion,
        common & CHANGE != 0,
        0.74 + 0.2 * contrast,
        CHANGE,
    );
    offer(
        ConstraintTransfer,
        common & LIMIT != 0,
        if x.loss_kind != y.loss_kind {
            0.93
        } else {
            0.76
        },
        LIMIT,
    );
    offer(
        Abstraction,
        common & EVIDENCE != 0 || common.count_ones() > 1,
        0.64 + 0.08 * common.count_ones().min(4) as f32,
        EVIDENCE,
    );
    offer(
        Recombination,
        common & EXCHANGE != 0 || (diff & EXCHANGE != 0 && common != 0),
        0.65 + 0.3 * distance,
        EXCHANGE,
    );
    offer(Analogy, cross, 0.62 + 0.30 * distance, common);
    offer(
        Juxtaposition,
        !cross || contrast > 0.3,
        0.60 + 0.30 * contrast,
        common,
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EncodeInput, SelectiveMemory};
    #[test]
    fn expansion_keeps_the_winning_operation_and_respects_the_waking_cap() {
        let mut m = SelectiveMemory::new(EntityProfile::new("Studio")).detach_clock();
        m.profile.encode_threshold = 0.;
        let ids: Vec<_> = (0..36)
            .map(|i| {
                let text = if i == 0 {
                    "I lost a single copper lantern.".to_owned()
                } else {
                    format!("I repeat a single orchard rhythm in part {i}.")
                };
                let mut input = EncodeInput::observed(&text, &text);
                input.source = "print";
                input.self_relevance = 0.95;
                m.live_with(input).trace_id.unwrap()
            })
            .collect();
        let generate = |n: usize| {
            ids.iter()
                .enumerate()
                .map(|(i, id)| {
                    let t = &m.store.traces[id];
                    Source::new(
                        t,
                        t,
                        i + 1,
                        if i < n { LIMIT } else { 0 },
                        if i < n { 1. } else { 0. },
                    )
                    .unwrap()
                })
                .collect::<Vec<_>>()
        };
        let mut state = State::default();
        let run = |s: &State, n| explore(s, &generate(n), Search::Wake(CreativeStrategy::all()), 0);
        let (before, count) = run(&state, 1);
        assert_eq!(count, 16);
        state.search_options.expand = true;
        let (after, count) = run(&state, 1);
        assert_eq!(count, 35);
        assert_eq!(before[0].idea.operation, after[0].idea.operation);
        assert!(after.len() > before.len());
        assert_eq!(run(&state, 36).1, 512);
        state.profile = MemoryProfile::Minimal;
        assert_eq!(run(&state, 1).1, 16);
    }
    #[test]
    fn competition_can_displace_absence_and_evidence_can_reverse_the_choice() {
        let mut m = SelectiveMemory::new(EntityProfile::new("Studio"));
        m.profile.encode_threshold = 0.;
        let mut ids = Vec::new();
        for (i, event) in [
            "I lost a single copper lantern.",
            "I repeat a single orchard rhythm.",
        ]
        .iter()
        .enumerate()
        {
            let id = i.to_string();
            let mut input = EncodeInput::observed(event, &id);
            input.source = "studio";
            ids.push(m.live_with(input).trace_id.unwrap());
        }
        let source = |i: usize| {
            let t = &m.store.traces[&ids[i]];
            Source::new(t, t, i + 1, LIMIT, 1.).unwrap()
        };
        let pool = [source(0), source(1)];
        assert_eq!(
            operations(&pool[0], &pool[1], false)[0].0,
            CreativeOperation::Absence
        );
        assert!(operations(&pool[0], &pool[1], true).len() >= 3);
        let mut state = State {
            policy: CreativeDynamics::all(),
            ..Default::default()
        };
        let run = |s: &State| {
            explore(
                s,
                &pool,
                Search::Wake(CreativeStrategy {
                    compete: true,
                    ..Default::default()
                }),
                0,
            )
            .0
            .remove(0)
        };
        let winner = run(&state);
        let adaptive = |s: &State, q: &str| {
            explore(s, &pool, Search::Adaptive(CreativeStrategy::all(), q), 0)
                .0
                .remove(0)
        };
        let first = adaptive(&state, "one direction");
        assert_eq!(first.idea, adaptive(&state, "one direction").idea);
        for i in 0..50 {
            let choice = adaptive(&state, &format!("task {i}"));
            assert!(choice.score() * 1.18 >= winner.score());
        }
        state.stats.fatigue = 1.;
        assert_eq!(
            adaptive(&state, "one direction").idea.operation,
            run(&state).idea.operation
        );
        state.stats.fatigue = 0.;
        assert_eq!(winner.idea.operation, CreativeOperation::ConstraintTransfer);
        for i in 0..10 {
            state.reward(&winner, i.to_string(), false);
        }
        assert_ne!(run(&state).idea.operation, winner.idea.operation);
    }
}
