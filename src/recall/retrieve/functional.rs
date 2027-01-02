//! Query-local analogies. Nothing here changes a trace, a learned association,
//! or the admissibility of a factual answer.
use super::{MemoryStore, RecallDelivery, ScoredTrace};
use crate::encode::scoring::{event_content, token_set, token_similarity};
use crate::recall::intent::evidence;
use crate::{MemoryProfile, MemoryTrace, MemoryUse};
use std::collections::BTreeSet;

pub(super) fn enabled(store: &MemoryStore, delivery: RecallDelivery<'_>) -> bool {
    store.creative.profile == MemoryProfile::Adaptive
        && delivery.intent == Some(crate::RecallIntent::Creative)
        && delivery.creative_options.is_some_and(|o| {
            o.usage == MemoryUse::Experience && o.affect && o.dispositions && o.associations
        })
}

pub(super) fn key(t: &MemoryTrace) -> &str {
    let text = event_content(evidence(t).unwrap_or(&t.core)).trim();
    // Group an identical, substantial observation despite varying incidental
    // details. Never collapse short introductions or an attested effect.
    if let Some((lead, _)) = text.split_once(". ") {
        if lead.split_whitespace().count() >= 12
            && crate::core::self_model::observed_effect(t).is_none()
        {
            return &text[..lead.len() + 1];
        }
    }
    text
}

pub(super) fn echo(query: &[String], t: &MemoryTrace) -> bool {
    if query.len() < 5 {
        return false;
    }
    let text = token_set(event_content(evidence(t).unwrap_or_else(|| key(t))));
    // Require high coverage in both directions. A detailed observation quoting
    // a short title is not itself a copy of the brief.
    let hits = query
        .iter()
        .filter(|w| text.binary_search(w).is_ok())
        .count();
    hits * 5 >= query.len() * 4 && hits * 3 >= text.len() * 2
}

struct Candidate<'a> {
    trace: &'a MemoryTrace,
    terms: Vec<String>,
    potential: &'a super::AssociativePotential,
    score: f32,
    words: usize,
}

fn distinct(a: &Candidate<'_>, b: &Candidate<'_>) -> bool {
    let (x, y) = (a.trace, b.trace);
    x.id != y.id
        && (x.observation_id.is_none() || x.observation_id != y.observation_id)
        && (x.archive_id.is_none() || x.archive_id != y.archive_id)
        && !crate::core::self_model::facets_conflict(
            &x.personal.scope_facets,
            &y.personal.scope_facets,
        )
        && token_similarity(&a.terms, &b.terms) < 0.25
}

pub(super) fn complementary(
    a: &super::AssociativePotential,
    b: &super::AssociativePotential,
) -> bool {
    a.strength > 0.
        && b.strength > 0.
        && !a.detail.is_empty()
        && !b.detail.is_empty()
        && a.cue != b.cue
        && a.detail != b.detail
}

// Collapse repeated evidence before allocating seats. Keep the unmodified
// ranking for audit and preserve both sides of any witnessed contrast.
pub(super) fn unique(
    ranked: &[ScoredTrace],
    store: &MemoryStore,
    query: &str,
    delivery: RecallDelivery<'_>,
) -> Vec<ScoredTrace> {
    let mut seen = BTreeSet::new();
    ranked
        .iter()
        .filter(|r| r.is_eligible())
        .filter(|r| {
            let t = &store.traces[&r.trace_id];
            delivery.transfer_fit(t, query) > 0.0 || key(t).is_empty() || seen.insert(key(t))
        })
        .cloned()
        .collect()
}

// Compare only a bounded set of distinct, independently admissible observations.
// Reward coverage of different parts of the brief. Frequency is not a vote.
pub(super) fn propose(
    ranked: &[ScoredTrace],
    history: &super::potential::History,
    store: &MemoryStore,
    profile: &crate::EntityProfile,
    query: &str,
    delivery: RecallDelivery<'_>,
    chosen: &mut Vec<String>,
) -> Option<String> {
    let options = delivery.creative_options?;
    let cap = profile.max_recall.min(options.max_episodes);
    if cap < 2 {
        return None;
    }
    if chosen
        .iter()
        .any(|id| delivery.transfer_fit(&store.traces[id], query) > 0.0)
    {
        return None;
    }
    let topic = token_set(&super::transfer_terms(query));
    let search = &store.creative.search_options;
    let leader = ranked.iter().find(|r| r.is_eligible())?.score;
    if search.roles {
        // A direct, attested relation needs no repeated word in the brief.
        // Require a relevant first observation and keep the standard review.
        let brief = token_set(query);
        let mut keys = BTreeSet::new();
        let effects: Vec<_> = ranked
            .iter()
            .filter(|r| r.is_eligible() || (search.expand && r.anchor == 0.))
            .take(256)
            .filter_map(|r| {
                let t = &store.traces[&r.trace_id];
                crate::core::self_model::observed_effect(t)?;
                let text = evidence(t)?;
                let n = text.split_whitespace().count();
                if t.channel != crate::Channel::Selfhood
                    || t.personal.evidence != crate::SelfEvidence::Observation
                    || !crate::core::creative::eligible(store, profile, t)
                    || crate::core::self_model::facets_conflict(
                        &t.personal.scope_facets,
                        delivery.observed_facets,
                    )
                    || delivery.transfer_fit(t, query) > 0.
                    || echo(&brief, t)
                    || n > options.episode_words
                    || !keys.insert(key(t))
                {
                    return None;
                }
                Some((r, t, n, token_set(text)))
            })
            .take(16)
            .collect();
        for (r, a, n, x) in &effects {
            if !r.is_eligible() || r.anchor <= 0. || r.score < 0.5 * leader {
                continue;
            }
            for (s, b, k, y) in &effects {
                if (!search.expand && s.anchor <= 0.)
                    || n + k > options.words
                    || token_similarity(x, y) >= 0.25
                    || crate::core::creative::roles::relation(a, b).is_none()
                {
                    continue;
                }
                chosen.retain(|id| id != &a.id);
                chosen.insert(0, a.id.clone());
                chosen.truncate(cap);
                return Some(b.id.clone());
            }
        }
    }
    let mut seen = BTreeSet::new();
    let narrative = crate::core::creative::narrative::Model::build(store, profile);
    if let Some(model) = &narrative {
        // Only a missing continuation independently predicted from both
        // inputs can nominate a partner below the ordinary relevance cutoff.
        let brief = token_set(query);
        let mut keys = BTreeSet::new();
        let candidates: Vec<_> = ranked
            .iter()
            .filter(|r| r.is_eligible() || (search.expand && r.anchor == 0.))
            .take(256)
            .filter_map(|r| {
                let t = &store.traces[&r.trace_id];
                if !model.predicts(t)
                    || crate::core::self_model::facets_conflict(
                        &t.personal.scope_facets,
                        delivery.observed_facets,
                    )
                    || delivery.transfer_fit(t, query) > 0.
                    || echo(&brief, t)
                {
                    return None;
                }
                let text = evidence(t)?;
                let n = text.split_whitespace().count();
                if n > options.episode_words || !keys.insert(key(t)) {
                    return None;
                }
                Some((r, t, n, token_set(text)))
            })
            .take(32)
            .collect();
        let seeds = candidates
            .iter()
            .filter(|(r, _, _, _)| r.is_eligible() && r.anchor > 0. && r.score >= 0.5 * leader)
            .take(16);
        if search.expand && search.propagate {
            // Only the seed comes from the ordinary shortlist. The reverse
            // index can reach a partner outside the first 256, but cannot
            // reintroduce a trace omitted from the original ranking.
            let mut waves = std::collections::BTreeMap::new();
            for (order, seed) in seeds.clone().enumerate() {
                for (id, signal) in model.spread(seed.1) {
                    waves
                        .entry(id)
                        .or_insert_with(Vec::new)
                        .push((order, seed, signal));
                }
            }
            // Intersect all waves with the ranking in one pass. Stable ties
            // prefer the original seed order, then the original partner order.
            let mut best = None;
            for row in ranked {
                if waves.is_empty() {
                    break;
                }
                let Some(paths) = waves.remove(row.trace_id.as_str()) else {
                    continue;
                };
                let b = &store.traces[&row.trace_id];
                if !(row.is_eligible() || row.anchor == 0.)
                    || delivery.transfer_fit(b, query) > 0.
                    || echo(&brief, b)
                {
                    continue;
                }
                let Some(text) = evidence(b) else { continue };
                let k = text.split_whitespace().count();
                if k > options.episode_words {
                    continue;
                }
                let y = token_set(text);
                let access = crate::encode::scoring::access_value(b, profile);
                for (order, (r, a, n, x), signal) in paths {
                    // Model::link requires identical context and scope. The
                    // seed already passed the query's scope check above.
                    if n + k > options.words
                        || !model.link(a, b).is_some_and(|l| l.nominates())
                        || key(a) == key(b)
                        || token_similarity(x, &y) >= 0.25
                    {
                        continue;
                    }
                    let score = r.score * signal * access * b.fidelity.clamp(0., 1.);
                    let priority = (score, std::cmp::Reverse(order));
                    if score > 0. && best.as_ref().map_or(true, |(p, _, _)| priority > *p) {
                        best = Some((priority, &a.id, &b.id));
                    }
                }
            }
            if let Some((_, a, b)) = best {
                chosen.retain(|id| id != a);
                chosen.insert(0, a.clone());
                chosen.truncate(cap);
                return Some(b.clone());
            }
        }
        for (r, a, n, x) in seeds {
            for (_, b, k, y) in &candidates {
                if n + k > options.words
                    || token_similarity(x, y) >= 0.25
                    || !model.link(a, b).is_some_and(|l| l.shared)
                {
                    continue;
                }
                chosen.retain(|id| id != &r.trace_id);
                chosen.insert(0, a.id.clone());
                chosen.truncate(cap);
                return Some(b.id.clone());
            }
        }
    }
    let mut pool: Vec<_> = ranked
        .iter()
        .filter(|r| r.is_eligible() && r.anchor > 0.)
        .take(256)
        .filter_map(|r| {
            let t = &store.traces[&r.trace_id];
            let words = evidence(t)?.split_whitespace().count();
            if !crate::core::creative::eligible(store, profile, t)
                || t.channel != crate::Channel::Selfhood
                || t.personal.evidence != crate::SelfEvidence::Observation
                || crate::core::self_model::facets_conflict(
                    &t.personal.scope_facets,
                    delivery.observed_facets,
                )
                || words > options.episode_words
                || !seen.insert(key(t))
            {
                return None;
            }
            let terms = token_set(key(t));
            let potential = history.get(&r.trace_id)?;
            (potential.strength > 0. && !potential.detail.is_empty()).then_some(Candidate {
                trace: t,
                terms,
                potential,
                score: r.score,
                words,
            })
        })
        .take(if search.expand { 96 } else { 32 })
        .collect();
    if search.expand && pool.len() > 32 {
        // Reserve a first seat for each independently learned cue before
        // allocating repeats. Stable ties retain the original relevance rank.
        let mut counts = std::collections::BTreeMap::new();
        let mut ordered: Vec<_> = pool
            .into_iter()
            .map(|c| {
                let count = counts.entry(&c.potential.cue).or_insert(0);
                *count += 1;
                (*count, c)
            })
            .collect();
        ordered.sort_by_key(|(n, _)| *n);
        pool = ordered.into_iter().take(32).map(|(_, c)| c).collect();
        pool.sort_by(|x, y| y.score.total_cmp(&x.score));
    }
    let judge = crate::core::creative::pairs::Judge::new(store, profile);
    let mut best = None;
    for (i, a) in pool.iter().enumerate() {
        for b in &pool[i + 1..] {
            if !complementary(a.potential, b.potential) || !distinct(a, b) {
                continue;
            }
            if a.words + b.words > options.words {
                continue;
            }
            let new_terms = topic
                .iter()
                .filter(|w| b.terms.binary_search(w).is_ok() && a.terms.binary_search(w).is_err())
                .count();
            let gain = 1.0 + 0.25 * new_terms.min(2) as f32;
            let support = (a.potential.strength * b.potential.strength).sqrt();
            // Compare like quantities at the relevance gate. Personal
            // association ranks the pairs that clear it.
            let relevance = (a.score * b.score).sqrt() * gain;
            if relevance < 0.5 * leader {
                continue;
            }
            let role_gain = narrative
                .as_ref()
                .and_then(|m| m.link(a.trace, b.trace))
                .map_or(1., |r| 1. + r.weight);
            let score = relevance
                * role_gain
                * support
                * judge
                    .as_ref()
                    .map_or(1., |j| j.factor(a.trace, b.trace, None));
            if best.as_ref().map_or(true, |(s, _, _)| score > *s) {
                best = Some((score, &a.trace.id, &b.trace.id));
            }
        }
    }
    let (_, a, b) = best?;
    chosen.retain(|id| id != a);
    chosen.insert(0, a.clone());
    chosen.truncate(cap);
    Some(b.clone())
}
