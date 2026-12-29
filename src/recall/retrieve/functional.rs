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
    let mut seen = BTreeSet::new();
    let pool: Vec<_> = ranked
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
        .take(32)
        .collect();
    let mut best = None;
    let leader = ranked.iter().find(|r| r.is_eligible())?.score;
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
            let score = relevance * support;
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
