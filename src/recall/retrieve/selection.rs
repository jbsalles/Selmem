//! Selection policy; supports transfer, marked traces, and diversity.
use super::*;
use crate::MemoryTrace;

pub(super) fn choose_trace_ids(
    ranked: &[ScoredTrace],
    store: &MemoryStore,
    profile: &EntityProfile,
    query: &str,
    bias: RecallBias,
    marked: &[String],
    diversify_effects: bool,
) -> Vec<String> {
    let eligible: Vec<String> = ranked
        .iter()
        .filter(|c| eligible(c))
        .map(|c| c.trace_id.clone())
        .collect();

    let chosen_ids = if bias == RecallBias::Transfer {
        select_transfer(ranked, store, profile.max_recall, diversify_effects)
    } else if bias != RecallBias::ForceMarked {
        let allowed = apply_bias(&eligible, store, bias, marked, eligible.len());
        select_diverse_for_query(ranked, &allowed, store, profile.max_recall, query)
    } else {
        apply_bias(&eligible, store, bias, marked, profile.max_recall)
    };

    chosen_ids
}

/// Keep the leading source and any witnessed comparison. Compare several
/// possible companions before allocating the remaining slot.
pub(super) fn select_creative_pair(
    store: &MemoryStore,
    profile: &EntityProfile,
    query: &str,
    narrator: &dyn Narrator,
    ranked: &[ScoredTrace],
    chosen: &mut Vec<String>,
    protected: usize,
    options: &crate::MemoryContextOptions,
    preferred: Option<&str>,
    scope: Option<&[crate::ContextFacet]>,
) -> Option<[String; 2]> {
    use crate::encode::scoring::{access_value, token_set, token_similarity};
    use crate::recall::creative::review_memory;
    use crate::recall::intent::evidence;

    const MAX_CANDIDATES: usize = 4;
    struct Candidate<'a> {
        trace: &'a MemoryTrace,
        passage: &'a str,
        salience_distance: f32,
        method_evidence: u8,
    }

    let cap = profile.max_recall.min(options.max_episodes);
    let protected = protected.max(1);
    if protected >= cap {
        return None;
    }
    let lived = || {
        ranked.iter().filter_map(|candidate| {
            let trace = store.traces.get(&candidate.trace_id)?;
            let source = evidence(trace)?;
            if trace.channel != crate::Channel::Selfhood
                || scope.is_some_and(|s| {
                    !crate::core::creative::eligible(store, profile, trace)
                        || crate::core::self_model::facets_conflict(&trace.personal.scope_facets, s)
                })
                || trace.personal.evidence != crate::SelfEvidence::Observation
                || trace.source == "sleep"
                || source.split_whitespace().count() > options.episode_words
            {
                return None;
            }
            let access = access_value(trace, profile);
            let salience = (0.25 + 0.75 * trace.self_relevance.clamp(0.0, 1.0)) * access;
            (access > 0.05).then_some((trace, source, salience))
        })
    };

    let first = if let Some(id) = chosen.first() {
        &store.traces[id]
    } else {
        lived()
            .max_by(|(a, _, x), (b, _, y)| x.total_cmp(y).then_with(|| b.id.cmp(&a.id)))?
            .0
    };
    let first_text = evidence(first)?;
    if first_text.split_whitespace().count() > options.episode_words {
        return None;
    }
    let reserved = &chosen[..chosen.len().min(protected)];
    let reserved_words = if reserved.is_empty() {
        first_text.split_whitespace().count()
    } else {
        reserved
            .iter()
            .filter_map(|id| evidence(&store.traces[id]))
            .map(|text| text.split_whitespace().count())
            .sum()
    };
    let remaining = options.words.saturating_sub(reserved_words);
    let first_terms = token_set(first_text);
    let brief_terms = token_set(query);
    let mut candidates: Vec<_> = lived()
        .filter_map(|(trace, source, salience)| {
            let same_episode = trace.source == first.source
                && trace.observation_id.is_some()
                && trace.observation_id == first.observation_id;
            let same_archive = trace.archive_id.is_some() && trace.archive_id == first.archive_id;
            if trace.id == first.id
                || (scope.is_some()
                    && (functional::key(trace) == functional::key(first)
                        || crate::core::self_model::facets_conflict(
                            &trace.personal.scope_facets,
                            &first.personal.scope_facets,
                        )))
                || same_episode
                || same_archive
                || reserved.contains(&trace.id)
                || source.split_whitespace().count() > remaining
            {
                return None;
            }
            let source_terms = token_set(source);
            let overlap = token_similarity(&first_terms, &source_terms);
            if overlap >= 0.25 {
                return None;
            }
            let score =
                salience * (1.0 - overlap) * (1.0 - token_similarity(&brief_terms, &source_terms));
            let detail_strength = if crate::core::self_model::observed_effect(trace).is_some() {
                2
            } else {
                u8::from(mentions_method(source))
            };
            Some(Candidate {
                trace,
                passage: source,
                salience_distance: score,
                method_evidence: detail_strength,
            })
        })
        .collect();
    candidates.sort_unstable_by(|a, b| {
        b.salience_distance
            .total_cmp(&a.salience_distance)
            .then_with(|| a.trace.id.cmp(&b.trace.id))
    });
    let compare_methods = |a: &&Candidate<'_>, b: &&Candidate<'_>| {
        a.method_evidence
            .cmp(&b.method_evidence)
            .then_with(|| a.salience_distance.total_cmp(&b.salience_distance))
            .then_with(|| b.trace.id.cmp(&a.trace.id))
    };
    let fallback = candidates
        .iter()
        .find(|c| Some(c.trace.id.as_str()) == preferred)
        .or_else(|| candidates.iter().max_by(compare_methods))?;

    // Let strong distant memories and concrete methods both reach the review.
    let mut shortlist = vec![fallback];
    let mut sources = vec![fallback.passage];
    let mut review_words =
        first_text.split_whitespace().count() + fallback.passage.split_whitespace().count();
    let others = candidates
        .iter()
        .filter(|candidate| candidate.trace.id != fallback.trace.id);
    let most_salient = others.clone().next();
    let another_method = others
        .clone()
        .filter(|candidate| candidate.method_evidence > 0)
        .max_by(compare_methods);
    for candidate in most_salient.into_iter().chain(another_method).chain(others) {
        let words = candidate.passage.split_whitespace().count();
        if review_words + words > options.words
            || shortlist
                .iter()
                .any(|entry| entry.trace.id == candidate.trace.id)
        {
            continue;
        }
        sources.push(candidate.passage);
        if options.token_budget.is_some_and(|budget| {
            (options.token_counter)(&review_memory(first_text, &sources).encode()) > budget
        }) {
            sources.pop();
            continue;
        }
        shortlist.push(candidate);
        review_words += words;
        if shortlist.len() == MAX_CANDIDATES {
            break;
        }
    }
    let mut pick = Some(0);
    if shortlist.len() > 1 {
        if let Some(review) = narrator.review_creative_pairs(query, first_text, &sources) {
            if let Ok(index) = review.index(first_text, &sources) {
                pick = index;
            }
        }
    }
    let other = shortlist[pick?].trace;

    if chosen.is_empty() {
        chosen.push(first.id.clone());
    }
    let tail = chosen.split_off(protected);
    chosen.push(other.id.clone());
    chosen.extend(tail.into_iter().filter(|id| {
        id != &other.id
            && (scope.is_none() || functional::key(&store.traces[id]) != functional::key(other))
    }));
    chosen.truncate(cap);
    Some([first.id.clone(), other.id.clone()])
}

/// Lightweight local cue for an explicit method in an attested episode.
/// Ordinary observations stay eligible for a review even without this cue.
fn mentions_method(passage: &str) -> bool {
    let words = passage
        .split(|c: char| !c.is_alphabetic())
        .filter(|word| !word.is_empty());
    words.clone().zip(words.skip(1)).any(|(word, next)| {
        (word.eq_ignore_ascii_case("by") && next.ends_with("ing"))
            || (word.eq_ignore_ascii_case("en") && next.ends_with("ant"))
            || word.eq_ignore_ascii_case("using")
    })
}
