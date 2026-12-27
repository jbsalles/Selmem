//! Explicit creative readout. A bridge must earn eligibility on its own
//! retrieval pass. Metadata can prioritize an episode but cannot revive it.
use super::{now_secs, transfer_terms, MemoryStore, OrganCut, ScoredTrace, TraceStatus};
use crate::encode::scoring::{event_content, token_set, token_similarity};
use crate::{AxiomLayer, MemoryTrace};
use std::collections::BTreeSet;

#[derive(Debug, Default)]
pub struct RecallPass {
    pub ranked: usize,
    pub eligible: usize,
    pub latent: usize,
    pub below_gate: usize,
}

impl RecallPass {
    pub fn from_ranked(rows: &[ScoredTrace]) -> Self {
        let eligible = rows.iter().filter(|r| r.is_eligible()).count();
        let latent = rows
            .iter()
            .filter(|r| r.status == TraceStatus::Latent)
            .count();
        Self {
            ranked: rows.len(),
            eligible,
            latent,
            below_gate: rows.len() - eligible - latent,
        }
    }
}

#[derive(Debug)]
pub struct CreativeRoute {
    pub trace_id: String,
    pub via: Option<String>,
    pub reason: &'static str,
}

#[derive(Default, Debug)]
pub struct CreativeAudit {
    /// Propagation only. Accepted target ID -> (activation, distinct parent observations).
    pub propagation: std::collections::BTreeMap<String, (f32, usize)>,
    pub direct: RecallPass,
    pub expansion: Option<RecallPass>,
    pub routes: Vec<CreativeRoute>,
    pub stop: &'static str,
}

pub(super) fn terms(t: &MemoryTrace) -> Vec<String> {
    let core = event_content(&t.core);
    // Drop the transport envelope of attributed correspondence.
    let body = core
        .split_once(": ")
        .filter(|(h, _)| h.contains(" to "))
        .map_or(core, |(_, body)| body);
    token_set(&transfer_terms(body))
}

struct Candidate {
    route: CreativeRoute,
    words: Vec<String>,
    value: f32,
    redundancy: f32,
}

fn relation(
    store: &MemoryStore,
    cut: OrganCut,
    seed: &MemoryTrace,
    other: &MemoryTrace,
    overlap: usize,
    support: &BTreeSet<String>,
) -> Option<(&'static str, f32)> {
    if cut.reconstruct
        && store.associations.reconstruct
        && store.associations.weight(&seed.id, &other.id, now_secs()) >= 0.05
    {
        return Some(("co_recall", 0.12));
    }
    if support.contains(&other.id) {
        return Some(("shared_belief_or_trait", 0.10));
    }
    if overlap < 2 {
        return None;
    }
    if let (Some(a), Some(b)) = (
        crate::core::self_model::observed_effect(seed),
        crate::core::self_model::observed_effect(other),
    ) {
        if a.action == b.action && a.outcome != b.outcome {
            return Some(("different_outcome", 0.14));
        }
    }
    if seed.valence * other.valence < -0.09 {
        return Some(("affective_contrast", 0.09));
    }
    if seed.schema.is_some() && other.schema.is_some() && seed.schema != other.schema {
        return Some(("cross_schema", 0.08));
    }
    Some(("shared_detail", 0.0))
}

pub(super) fn select(
    store: &MemoryStore,
    ranked: &[ScoredTrace],
    query: &str,
    cap: usize,
    cut: OrganCut,
    audit: &mut CreativeAudit,
    expand: impl FnOnce(&str) -> Vec<ScoredTrace>,
) -> Vec<String> {
    audit.direct = RecallPass::from_ranked(ranked);
    let chosen = super::select_transfer(ranked, store, cap, false);
    extend(store, query, cap, cut, audit, chosen, expand)
}

pub(super) fn extend(
    store: &MemoryStore,
    query: &str,
    cap: usize,
    cut: OrganCut,
    audit: &mut CreativeAudit,
    mut chosen: Vec<String>,
    expand: impl FnOnce(&str) -> Vec<ScoredTrace>,
) -> Vec<String> {
    audit.routes.extend(chosen.iter().map(|id| CreativeRoute {
        trace_id: id.clone(),
        via: None,
        reason: "direct",
    }));
    if chosen.is_empty() || chosen.len() >= cap {
        audit.stop = if chosen.len() >= cap {
            "limit"
        } else {
            "no_seed"
        };
        return chosen;
    }

    let original = token_set(query);
    let mut cues = BTreeSet::new();
    let mut seeds = Vec::new();
    for id in chosen.iter().take(6) {
        let t = &store.traces[id];
        let words = terms(t);
        let mut detail: Vec<_> = words
            .iter()
            .filter(|w| w.len() >= 5 && original.binary_search(w).is_err())
            .cloned()
            .collect();
        // Prefer specific words. Ties are lexical because token_set is sorted.
        detail.sort_by_key(|s| std::cmp::Reverse(s.len()));
        cues.extend(detail.into_iter().take(4));
        let mut support = BTreeSet::new();
        if cut.self_cues {
            for key in store.living_axiom_ids_for(id) {
                let axiom = &store.axioms[&key];
                if axiom.layer != AxiomLayer::Motif {
                    support.extend(axiom.support_trace_ids.iter().cloned());
                }
            }
        }
        seeds.push((t, words, support));
    }
    if cues.len() < 2 {
        audit.stop = "insufficient_cues";
        return chosen;
    }
    let expanded = expand(&cues.into_iter().collect::<Vec<_>>().join(" "));
    audit.expansion = Some(RecallPass::from_ranked(&expanded));
    let mut observations = BTreeSet::new();
    let mut seen = Vec::new();
    for id in &chosen {
        let trace = &store.traces[id];
        observations.insert(trace.observation_id.as_ref().unwrap_or(id).clone());
        seen.push(terms(trace));
    }
    let mut pool = Vec::new();
    for r in expanded.iter().filter(|r| r.is_eligible()) {
        let t = &store.traces[&r.trace_id];
        if t.suppressed || observations.contains(t.observation_id.as_ref().unwrap_or(&t.id)) {
            continue;
        }
        let words = terms(t);
        if words.is_empty() {
            continue;
        }
        let best = seeds
            .iter()
            .filter_map(|(seed, original, support)| {
                let hits = words
                    .iter()
                    .filter(|w| original.binary_search(w).is_ok())
                    .count();
                let (reason, bonus) = relation(store, cut, seed, t, hits, support)?;
                Some((&seed.id, reason, bonus))
            })
            .max_by(|a, b| a.2.total_cmp(&b.2));
        let Some((via, reason, bonus)) = best else {
            continue;
        };
        let redundancy = seen
            .iter()
            .map(|s| token_similarity(s, &words))
            .fold(0.0, f32::max);
        pool.push(Candidate {
            route: CreativeRoute {
                trace_id: t.id.clone(),
                via: Some(via.clone()),
                reason,
            },
            words,
            value: r.score
                + bonus
                + 0.05 * t.arousal.clamp(0.0, 1.0)
                + 0.05 * t.self_relevance.clamp(0.0, 1.0),
            redundancy,
        });
    }
    audit.stop = "exhausted";
    let gain = |c: &Candidate| c.value * (1.0 - c.redundancy);
    while chosen.len() < cap {
        let Some((i, best)) = pool.iter().enumerate().max_by(|(_, a), (_, b)| {
            gain(a)
                .total_cmp(&gain(b))
                .then(b.route.trace_id.cmp(&a.route.trace_id))
        }) else {
            break;
        };
        if gain(best) < 0.10 {
            audit.stop = "low_novelty";
            break;
        }
        let next = pool.swap_remove(i);
        let t = &store.traces[&next.route.trace_id];
        if !observations.insert(t.observation_id.as_ref().unwrap_or(&t.id).clone()) {
            continue;
        }
        for remaining in &mut pool {
            remaining.redundancy = remaining
                .redundancy
                .max(token_similarity(&next.words, &remaining.words));
        }
        chosen.push(next.route.trace_id.clone());
        audit.routes.push(next.route);
    }
    if chosen.len() == cap {
        audit.stop = "limit";
    }
    chosen
}

#[cfg(test)]
mod tests {
    use crate::{EntityProfile, SelectiveMemory, TraceStatus};

    #[test]
    fn creative_bridge_is_optional_bounded_and_read_only() {
        let mut book = SelectiveMemory::new(EntityProfile::new("probe"));
        book.live_log("station lanterns reflect copper shadows");
        book.live_log("copper shadows cover orchard branches");
        book.live_log("unrelated porcelain cabinet");
        let before = book.profile.max_recall;
        let (items, audit) = book.remember_creative_adaptive("station", 8);
        assert_eq!(items.len(), 2);
        assert_eq!(audit.routes.len(), 2);
        assert_eq!(audit.routes[0].reason, "direct");
        assert_eq!(audit.routes[1].via.as_ref(), Some(&items[0].trace_id));
        assert!(items[1].narrative.contains("orchard"));
        assert_eq!(book.profile.max_recall, before);
        assert!(book
            .store
            .traces
            .values()
            .all(|t| t.last_recalled_at.is_none()));
        assert!(book.store.associations.pairs.is_empty());
        assert_eq!(book.remember_creative_adaptive("station", 1).0.len(), 1);
        assert!(book.remember_creative_adaptive("station", 0).0.is_empty());
        assert!(book.remember_creative_adaptive("glacier", 8).0.is_empty());
        let bridge = &items[1].trace_id;
        book.store.traces.get_mut(bridge).unwrap().status = TraceStatus::Latent;
        assert_eq!(book.remember_creative_adaptive("station", 8).0.len(), 1);
        book.store.traces.get_mut(bridge).unwrap().status = TraceStatus::Active;
        assert!(book.suppress(bridge));
        assert_eq!(book.remember_creative_adaptive("station", 8).0.len(), 1);
    }
}
