//! One independent structural hop from direct creative seeds.
//! No transfer query, topic match or shared word is required on this hop.
use super::{now_secs, CreativeAudit, CreativeRoute, MemoryStore, OrganCut, ScoredTrace};
use crate::encode::scoring::access_value;
use crate::{AxiomLayer, EntityProfile, MemoryTrace, SelfRole, TraceStatus};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreativeMode {
    /// Original expansion by terms extracted from the direct seeds.
    Lexical,
    /// Direct seeds followed only by links and structured analogies.
    Associative,
    /// Preserve the original adaptive list, then add structural neighbors.
    Combined,
}

fn observation(t: &MemoryTrace) -> &str {
    t.observation_id.as_deref().unwrap_or(&t.id)
}

fn neighbors(
    store: &MemoryStore,
    seed: &MemoryTrace,
    cut: OrganCut,
) -> Vec<(String, &'static str, f32)> {
    let mut links = {
        let mut index = store.index.lock().unwrap();
        index.sync(&store.traces);
        index.analogues(seed)
    };
    if cut.reconstruct && store.associations.reconstruct {
        for ((a, b), pair) in &store.associations.pairs {
            let other = if a == &seed.id {
                b
            } else if b == &seed.id {
                a
            } else {
                continue;
            };
            let weight = pair.weight_at(now_secs());
            if weight >= 0.05 {
                links.push((other.clone(), "learned_pair", weight.min(1.0)));
            }
        }
    }
    if cut.self_cues {
        for key in store.living_axiom_ids_for(&seed.id) {
            let axiom = &store.axioms[&key];
            if axiom.layer == AxiomLayer::Motif {
                continue;
            }
            for id in &axiom.support_trace_ids {
                links.push((id.clone(), "identity_support", axiom.strength));
            }
        }
        // A witnessed counterexample to a belief is stronger than a mood contrast.
        for belief in store.propositions() {
            let p = &belief.personal;
            if p.role != SelfRole::Belief || p.retired || p.foundations_missing {
                continue;
            }
            if !crate::core::self_model::available(belief) {
                continue;
            }
            let opposite = if p.support_ids.contains(&seed.id) {
                &p.counter_ids
            } else if p.counter_ids.contains(&seed.id) {
                &p.support_ids
            } else {
                continue;
            };
            for id in opposite {
                links.push((id.clone(), "belief_counterexample", 0.85));
            }
        }
    }
    links
}

struct Link {
    score: f32,
    route: CreativeRoute,
}

pub(super) fn extend(
    store: &MemoryStore,
    profile: &EntityProfile,
    cut: OrganCut,
    ids: &mut Vec<String>,
    audit: &mut CreativeAudit,
) {
    if ids.is_empty() {
        audit.stop = "no_seed";
        return;
    }
    if ids.len() >= profile.max_recall {
        audit.stop = "limit";
        return;
    }
    let mut seen = BTreeSet::new();
    let mut texts = BTreeSet::new();
    for id in ids.iter() {
        let t = &store.traces[id];
        seen.insert(observation(t));
        texts.insert(t.core.trim());
    }
    let mut links = Vec::new();
    let seeds = audit.routes.iter().filter(|r| r.via.is_none()).take(6);
    for route in seeds {
        let seed = &store.traces[&route.trace_id];
        for (id, reason, weight) in neighbors(store, seed, cut) {
            let Some(t) = store.traces.get(&id) else {
                continue;
            };
            if t.suppressed
                || t.status == TraceStatus::Latent
                || t.personal.role != SelfRole::Episode
                || t.personal.retired
                || t.channel.verbatim()
                || t.core.trim().is_empty()
                || store.normative.get(&id).is_some()
                || seen.contains(observation(t))
            {
                continue;
            }
            let access = access_value(t, profile);
            if t.source == "talk" && access < 0.10 {
                continue;
            }
            let score = weight.clamp(0.0, 1.0) * access;
            let candidate = ScoredTrace {
                trace_id: id,
                score,
                base_score: weight,
                status: t.status,
                anchor: weight,
            };
            if score.is_finite() && candidate.is_eligible() {
                links.push(Link {
                    score,
                    route: CreativeRoute {
                        trace_id: candidate.trace_id,
                        via: Some(seed.id.clone()),
                        reason,
                    },
                });
            }
        }
    }
    links.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then(a.route.trace_id.cmp(&b.route.trace_id))
            .then(a.route.via.cmp(&b.route.via))
            .then(a.route.reason.cmp(b.route.reason))
    });
    let mut per_source = BTreeMap::new();
    let initial = ids.len();
    audit.stop = "links_exhausted";
    for link in links {
        if ids.len() >= profile.max_recall || ids.len() - initial >= 24 {
            audit.stop = "limit";
            break;
        }
        let t = &store.traces[&link.route.trace_id];
        let key = (link.route.via.clone(), link.route.reason);
        let count = per_source.entry(key).or_insert(0);
        if *count >= 2 || seen.contains(observation(t)) || texts.contains(t.core.trim()) {
            continue;
        }
        *count += 1;
        seen.insert(observation(t));
        texts.insert(t.core.trim());
        ids.push(t.id.clone());
        audit.routes.push(link.route);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::{Bearer, LossKind, StakeKind};
    use crate::{Channel, SelectiveMemory};

    #[test]
    fn structural_neighbor_needs_no_shared_word_and_respects_forgetting() {
        let mut book = SelectiveMemory::new(EntityProfile::new("association"));
        let a = book.live_log("copper lantern").trace_id.unwrap();
        let b = book.live_log("vanished ferry").trace_id.unwrap();
        let c = book.live_log("purple garden").trace_id.unwrap();
        for id in [&a, &b] {
            let t = book.store.traces.get_mut(id).unwrap();
            t.channel = Channel::Selfhood;
            t.stake_kind = StakeKind::Promise;
            t.bearer = Bearer::Other;
            t.loss_kind = LossKind::Time;
            t.permanence = 1.0;
        }
        let read = |m: &mut SelectiveMemory| {
            m.remember_creative_with("lantern", 8, CreativeMode::Associative)
        };
        let (items, audit) = read(&mut book);
        let (_, baseline) = book.remember_creative_adaptive("lantern", 8);
        assert_eq!(baseline.routes.len(), 1);
        assert_eq!(items.len(), 2);
        assert_eq!(audit.routes[1].reason, "stake_and_loss");
        assert_eq!(audit.routes[1].via.as_ref(), Some(&a));
        assert_eq!(items[1].trace_id, b);
        assert!(items.iter().all(|m| m.trace_id != c));
        let t = book.store.traces.get_mut(&b).unwrap();
        assert!(t.last_recalled_at.is_none());
        t.status = TraceStatus::Latent;
        assert_eq!(read(&mut book).0.len(), 1);
        book.store.traces.get_mut(&b).unwrap().status = TraceStatus::Active;
        assert!(book.suppress(&b));
        assert_eq!(read(&mut book).0.len(), 1);
        assert!(book.suppress(&a));
        assert!(read(&mut book).0.is_empty());
    }

    #[test]
    fn learned_link_respects_the_switch_and_independent_observations() {
        let mut book = SelectiveMemory::new(EntityProfile::new("pairs"));
        let a = book.live_log("copper lantern").trace_id.unwrap();
        let b = book.live_log("winter garden").trace_id.unwrap();
        book.store.traces.get_mut(&b).unwrap().channel = Channel::Selfhood;
        book.set_associations(true, true);
        let pair = [(a.clone(), "a".into(), 1.0), (b.clone(), "b".into(), 1.0)];
        book.store.associations.reinforce(&pair, book.clock.now());
        let read = |m: &mut SelectiveMemory| {
            m.remember_creative_with("lantern", 8, CreativeMode::Associative)
        };
        let (_, audit) = read(&mut book);
        assert_eq!(audit.routes[1].reason, "learned_pair");
        book.set_associations(true, false);
        assert_eq!(read(&mut book).0.len(), 1);
        book.set_associations(true, true);
        let shared = book.store.traces[&a].observation_id.clone();
        book.store.traces.get_mut(&b).unwrap().observation_id = shared;
        assert_eq!(read(&mut book).0.len(), 1);
    }
}
