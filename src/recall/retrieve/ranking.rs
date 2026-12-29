//! Read-only candidate ranking and precomputed axiom support.
use super::*;

// Each axiom's independent observation count is checked once per recall,
// rather than being recomputed for every candidate episode.
fn axiom_support_strengths(store: &MemoryStore) -> std::collections::HashMap<&str, f32> {
    use crate::core::model::AxiomLayer;
    use std::collections::{HashMap, HashSet};
    let mut strengths = HashMap::<&str, f32>::new();
    for axiom in store
        .axioms
        .values()
        .filter(|a| store.axiom_available(a) && a.layer != AxiomLayer::Motif)
    {
        let observations: HashSet<_> = axiom
            .support_trace_ids
            .iter()
            .filter_map(|id| store.trace_observation_id(id))
            .collect();
        if observations.len() < 2 {
            continue;
        }
        let strength = axiom.strength.clamp(0.0, 1.0);
        for trace_id in &axiom.support_trace_ids {
            let current = strengths.entry(trace_id.as_str()).or_insert(0.0);
            *current = current.max(strength);
        }
    }
    strengths
}

pub(super) fn rank_candidates(
    store: &MemoryStore,
    profile: &EntityProfile,
    embedder: &dyn Embedder,
    query: &str,
    mood: &Mood,
    cut: OrganCut,
    bias: RecallBias,
    delivery: RecallDelivery<'_>,
) -> Vec<ScoredTrace> {
    let factual = matches!(
        delivery.intent,
        Some(crate::RecallIntent::Factual | crate::RecallIntent::FactualCreative)
    ) && bias != RecallBias::Transfer;
    let evidence_only = delivery
        .intent
        .is_some_and(crate::RecallIntent::evidence_only);
    let query_embedding =
        if !factual && store.embedding_space.as_deref() == Some(embedder.space_id().as_str()) {
            embedder.embed(query)
        } else {
            Vec::new()
        };
    let transfer_query = transfer_terms(query);
    let brief = (cut.reconstruct && functional::enabled(store, delivery))
        .then(|| crate::encode::scoring::token_set(query));
    let is_episode_query = episode_ask(query);
    let asks_when = query
        .split(|c: char| !c.is_alphanumeric())
        .find(|word| !word.is_empty())
        .is_some_and(|word| {
            word.eq_ignore_ascii_case("when") || word.eq_ignore_ascii_case("quand")
        });
    let axiom_strength = if factual {
        Default::default()
    } else {
        axiom_support_strengths(store)
    };
    // Marked and lineage protocols retain their reference candidates. Paged
    // factual recall uses an exact lexical superset plus explicit records.
    let quota = store.scalability.candidates_per_lane.min(4096);
    let indexed = quota > 0
        && !factual
        && matches!(bias, RecallBias::Observed | RecallBias::Transfer)
        && store.traces.len() > quota.saturating_mul(5);
    let ids: Vec<String> = if indexed {
        let terms = if let Some(goal) = delivery.transfer_goal {
            format!("{query} {goal}")
        } else {
            query.to_owned()
        };
        let mut ids: std::collections::BTreeSet<_> = store
            .indexed_candidates(&terms, &query_embedding)
            .into_iter()
            .collect();
        // Witnesses and contrast boundaries must not be lost by ANN approximation.
        if let Some(practice) = delivery.practice {
            ids.extend(practice.functional_matches.iter().cloned());
            ids.extend(practice.preferences.iter().cloned());
            for (id, boundary) in &practice.boundaries {
                ids.insert(id.clone());
                ids.insert(boundary.clone());
            }
        }
        store.traces.prefetch_pages(ids.iter().map(String::as_str));
        ids.into_iter().collect()
    } else if factual && store.page_source.is_some() && quota > 0 && bias == RecallBias::Observed {
        let ids = store.indexed_factual_ids(query);
        store.traces.prefetch_pages(ids.iter().map(String::as_str));
        ids
    } else {
        store.active_ids()
    };
    let cloud = if factual {
        Default::default()
    } else if indexed {
        context_cloud_for(store, query, &query_embedding, Some(&ids))
    } else {
        context_cloud(store, query, &query_embedding)
    };
    let subject_matches = crate::recall::interpretation::subject_matcher(store, query, factual);
    let mut ranked: Vec<ScoredTrace> = ids
        .into_iter()
        .filter_map(|trace_id| {
            let trace = store.traces.get(&trace_id)?;
            if trace.personal.role != crate::SelfRole::Episode {
                return None;
            }
            if factual
                && delivery
                    .observed_facets
                    .iter()
                    .filter(|facet| facet.dimension != "need")
                    .any(|facet| {
                        crate::core::self_model::facets_conflict(
                            &trace.personal.scope_facets,
                            std::slice::from_ref(facet),
                        )
                    })
            {
                return None;
            }
            if trace.suppressed && !matches!(bias, RecallBias::ForceMarked) {
                return None;
            }
            let source = if evidence_only {
                Some(crate::recall::intent::evidence(trace)?)
            } else {
                None
            };
            let talk = trace.source == "talk";
            if brief.as_ref().is_some_and(|q| functional::echo(q, trace))
                && delivery.transfer_fit(trace, query) == 0.0
            {
                return None;
            }
            let access = if store.normative.get(&trace_id).is_some() {
                1.0
            } else {
                crate::encode::scoring::access_value(trace, profile)
            };
            if talk && access < 0.10 {
                return None;
            }
            if factual {
                let source = source?;
                let cue = trace
                    .cues
                    .iter()
                    .map(|cue| topic_relevance(query, cue))
                    .fold(0.0, f32::max);
                let anchor = topic_relevance(query, source).max(0.60 * cue);
                let similarity = crate::encode::scoring::lexical_similarity(query, source);
                let applicable = trace.attribution != crate::core::model::Attribution::External
                    || (subject_matches(trace)
                        && crate::recall::interpretation::factual_relation_matches(query, source));
                let score = if applicable && anchor > 0.0 {
                    (0.55 * anchor + 0.30 * similarity + 0.15) * access
                } else {
                    0.0
                };
                return Some(ScoredTrace {
                    trace_id,
                    score,
                    status: trace.status,
                    base_score: score,
                    anchor,
                });
            }
            let mut score = recall_score_emb(trace, query, Some(&query_embedding), mood, profile)
                * access.sqrt();
            // Verbatim evidence is independent of affect. Wording stays fixed
            // even as an unpinned record becomes less accessible.
            if trace.channel.verbatim() && !talk {
                let sim = crate::encode::scoring::lexical_similarity(query, &trace.gist).max(
                    crate::encode::scoring::lexical_similarity(query, &trace.core),
                );
                if sim <= 0.0 {
                    return None;
                }
                score = (0.75 * sim + 0.25) * access;
            }
            let relevance = topic_relevance(query, &trace.core);
            let base_score = score;
            let transfer = if subject_matches(trace) {
                crate::recall::interpretation::for_query(trace, query)
            } else {
                None
            };
            let mut anchor = if trace.attribution == crate::core::model::Attribution::External
                && relevance <= 0.0
            {
                0.0
            } else if trace.channel.verbatim() && !talk {
                1.0
            } else {
                cloud_anchor(&cloud, trace)
            };
            if anchor <= 0.0 {
                score = 0.0;
            } else {
                score *= anchor;
            }
            // Reconstructive support signal: modest score boost from distinct
            // observation counts. Lesionable via OrganCut::support_signal.
            // Never rewrites core. Zero when signal is off or weight is zero.
            if cut.support_signal && anchor > 0.0 {
                let w = store.observation_evidence.support_weight(store, &trace_id);
                if w > 0.0 {
                    score *= 1.0 + 0.22 * w;
                }
            }
            // An explicit cue can evoke a deliberately retained own episode
            // even after a long unused interval. Recency still ranks diffuse
            // associations; it must not erase a precise, accessible match.
            let (cue_hits, _) = topic_overlap(query, &trace.core);
            // A date question can have a single event cue. The frozen dated
            // passage and the retention gate keep that cue tied to a lived episode.
            let cued = cue_hits >= 2 || (asks_when && trace.has_dated_core());
            if anchor > 0.0
                && trace.permanence >= 0.8
                && trace.anchor >= 0.8
                && trace.attribution != crate::core::model::Attribution::External
                && cued
                && relevance >= 0.5
            {
                // A precise cue can still reach a frozen core with little detail.
                score = score.max(0.5 * relevance * access);
            }
            if let Some(i) = &transfer {
                // Evidence confidence and retained accessibility determine the
                // score. Keep the normal .08/.12 gates; no eligibility floor.
                score = score.max(0.65 * i.confidence * trace.fidelity * access);
            }
            // Bonuses require topic evidence independent of the context cloud.
            // A singleton motif cannot manufacture eligibility.
            if anchor > 0.0 && relevance > 0.0 {
                let strength = axiom_strength
                    .get(trace_id.as_str())
                    .copied()
                    .unwrap_or(0.0);
                score += 0.12 * strength * relevance * anchor;
                if is_episode_query {
                    if trace.channel.verbatim() {
                        score *= 0.32;
                    } else {
                        score += 0.20 * relevance;
                    }
                }
            }
            if bias == RecallBias::Transfer {
                let content = crate::encode::scoring::event_content;
                let mut relevant =
                    topic_relevance(&transfer_query, &transfer_terms(content(&trace.core))).max(
                        topic_relevance(&transfer_query, &transfer_terms(content(&trace.gist))),
                    );
                if delivery.intent.is_some_and(crate::RecallIntent::creative) {
                    use crate::recall::interpretation::consolidated;
                    let reading = trace.revised_interpretation().or_else(|| {
                        consolidated::applies(trace, delivery.observed_facets)
                            .then(|| consolidated::reading(trace))
                            .flatten()
                    });
                    if let Some(interpretation) = reading {
                        let match_score = topic_relevance(
                            &transfer_query,
                            &transfer_terms(&interpretation.statement),
                        );
                        relevant = relevant.max(match_score * interpretation.confidence);
                    }
                }
                let effect = delivery
                    .intent
                    .filter(|intent| intent.creative())
                    .map_or(0.0, |_| delivery.transfer_fit(trace, query));
                anchor = relevant.max(effect);
                score = if anchor > 0.0 {
                    let topical = 0.75 * relevant + 0.25 * base_score.clamp(0.0, 1.0);
                    let weight = if effect > 0.0 {
                        delivery.transfer_weight(&trace_id)
                    } else {
                        1.0
                    };
                    topical.max(0.9 * effect) * weight * access
                } else {
                    0.0
                };
            } else if is_episode_query
                && trace.fidelity < 0.42
                && relevance == 0.0
                && trace
                    .cues
                    .iter()
                    .all(|cue| topic_relevance(query, cue) == 0.0)
            {
                // A low-detail episode needs an independent cue. Broad cloud
                // associations can still guide deliberation and transfer.
                score = 0.0;
            }
            // Schema names are metadata, not query evidence.
            if bias != RecallBias::Transfer
                && trace.attribution == crate::core::model::Attribution::External
                && (!subject_matches(trace)
                    || !crate::recall::interpretation::factual_relation_matches(query, &trace.core))
            {
                score = 0.0;
            }
            Some(ScoredTrace {
                trace_id,
                score,
                status: trace.status,
                base_score,
                anchor: transfer
                    .as_ref()
                    .map_or(anchor, |i| anchor.max(i.confidence)),
            })
        })
        .collect();
    sort(store, &mut ranked);
    ranked
}

pub(super) fn sort(store: &MemoryStore, ranked: &mut [ScoredTrace]) {
    ranked.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                let ta = &store.traces[&a.trace_id];
                let tb = &store.traces[&b.trace_id];
                ta.core
                    .cmp(&tb.core)
                    .then(ta.gist.cmp(&tb.gist))
                    .then_with(|| ta.valence.total_cmp(&tb.valence))
                    .then(ta.created_at.cmp(&tb.created_at))
                    .then(a.trace_id.cmp(&b.trace_id))
            })
    });
}
