//! Structural expansion from direct creative seeds, one hop by default.
//! No transfer query, topic match or shared word is required on this hop.
use super::context::focus::Frame;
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
    /// Experimental breadth-first readout, at most three structural hops.
    Recursive,
    /// Attenuate activation along a path and pool independent parent observations.
    Propagation,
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
    limit: usize,
) -> Vec<(String, &'static str, f32)> {
    let mut links = {
        let mut index = store.index.lock().unwrap();
        index.sync(&store.traces);
        index.analogues(seed, limit)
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
    parents: usize,
    route: CreativeRoute,
}

// Input is strongest-first. A second reason or trace from the same
// observation is not independent support. Keep the strongest route for
// attribution, and bound converging activation by one.
fn pool(links: Vec<Link>, parent_observation: impl Fn(&str) -> String) -> Vec<Link> {
    let mut seen = BTreeSet::new();
    let mut targets = BTreeMap::<String, Link>::new();
    for link in links {
        let parent = link.route.via.as_deref().expect("structural link");
        let id = link.route.trace_id.clone();
        if !seen.insert((id.clone(), parent_observation(parent))) {
            continue;
        }
        targets
            .entry(id)
            .and_modify(|best| {
                best.score += (1.0 - best.score) * link.score;
                best.parents += 1;
            })
            .or_insert(link);
    }
    targets.into_values().collect()
}

fn order(a: &Link, b: &Link) -> std::cmp::Ordering {
    b.score
        .total_cmp(&a.score)
        .then(a.route.trace_id.cmp(&b.route.trace_id))
        .then(a.route.via.cmp(&b.route.via))
        .then(a.route.reason.cmp(b.route.reason))
}

struct Wave {
    start: usize,
    depth: usize,
    propagate: bool,
    expanded: bool,
}

pub(super) fn extend(
    store: &MemoryStore,
    profile: &EntityProfile,
    cut: OrganCut,
    ids: &mut Vec<String>,
    audit: &mut CreativeAudit,
    mode: CreativeMode,
    expanded: bool,
    frame: Option<&Frame>,
) {
    let mut start = 0;
    let propagate = mode == CreativeMode::Propagation;
    let layers = if propagate || mode == CreativeMode::Recursive {
        3
    } else {
        1
    };
    for depth in 0..layers {
        let previous = audit.routes.len();
        hop(
            store,
            profile,
            cut,
            ids,
            audit,
            frame.filter(|f| f.policy.propagation),
            Wave {
                start,
                depth,
                propagate,
                expanded,
            },
        );
        if audit.routes.len() == previous || ids.len() >= profile.max_recall {
            return;
        }
        start = previous;
    }
}

fn hop(
    store: &MemoryStore,
    profile: &EntityProfile,
    cut: OrganCut,
    ids: &mut Vec<String>,
    audit: &mut CreativeAudit,
    frame: Option<&Frame>,
    wave: Wave,
) {
    let Wave {
        start,
        depth,
        propagate,
        expanded,
    } = wave;
    // Breadth changes discovery and fan-out, never the independent access gate.
    let (frontier, neighbors_per_seed, per_reason, width) = if expanded {
        (48, 512, 64, 1024usize)
    } else {
        (6, 32, 2, 24usize)
    };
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
    let seeds = audit.routes[start..]
        .iter()
        .filter(|r| depth > 0 || r.via.is_none())
        .take(frontier);
    for route in seeds {
        let seed = &store.traces[&route.trace_id];
        let signal = if propagate && depth > 0 {
            0.8 * audit.propagation[&route.trace_id].0
        } else {
            1.0
        };
        for (id, reason, weight) in neighbors(store, seed, cut, neighbors_per_seed) {
            let Some(t) = store.traces.get(&id) else {
                continue;
            };
            if t.suppressed
                || t.status == TraceStatus::Latent
                || t.personal.role != SelfRole::Episode
                || t.personal.retired
                || (t.channel.verbatim()
                    && !crate::core::creative::conversational(
                        t,
                        store.creative.switches.conversation,
                    ))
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
            let score = weight.clamp(0.0, 1.0) * access * [1.0, 0.8, 0.64][depth];
            let candidate = ScoredTrace {
                trace_id: id,
                score,
                base_score: weight,
                status: t.status,
                anchor: weight,
            };
            if score.is_finite() && candidate.is_eligible() {
                links.push(Link {
                    // The independent gate above is unchanged. For propagation,
                    // carry the actual prior activation instead of a depth proxy.
                    score: if propagate {
                        signal * (weight * access).clamp(0.0, 1.0)
                    } else if let Some(f) = frame {
                        // Context changes ordering only after the native gate.
                        score * f.link_gain(store, seed, t, reason)
                    } else {
                        score
                    },
                    parents: 1,
                    route: CreativeRoute {
                        trace_id: candidate.trace_id,
                        via: Some(seed.id.clone()),
                        reason,
                    },
                });
            }
        }
    }
    links.sort_by(order);
    if frame.is_some_and(|f| f.policy.divergence) {
        // Make room for a counterpoint before applying fan-out and source caps.
        // Keep the strongest first four candidates and use stable tie breaking.
        for slot in (4..links.len().min(width >> depth)).step_by(5) {
            let stop = (slot + 48).min(links.len());
            if let Some(offset) = links[slot..stop].iter().position(|l| {
                matches!(
                    l.route.reason,
                    "belief_counterexample" | "stake_reversal" | "affective_reversal"
                ) && l.score >= links[slot].score * 0.5
            }) {
                links[slot..=slot + offset].rotate_right(1);
            }
        }
    }
    if propagate {
        links = pool(links, |id| observation(&store.traces[id]).to_owned());
        links.sort_by(order);
    }
    let mut per_source = BTreeMap::new();
    let initial = ids.len();
    audit.stop = "links_exhausted";
    for link in links {
        if ids.len() >= profile.max_recall || ids.len() - initial >= (width >> depth) {
            audit.stop = "limit";
            break;
        }
        let t = &store.traces[&link.route.trace_id];
        if propagate {
            let activated = ScoredTrace {
                trace_id: t.id.clone(),
                score: link.score,
                base_score: link.score,
                status: t.status,
                anchor: link.score,
            };
            if !activated.is_eligible() {
                continue;
            }
        }
        let key = (link.route.via.clone(), link.route.reason);
        let count = per_source.entry(key).or_insert(0);
        if *count >= per_reason || seen.contains(observation(t)) || texts.contains(t.core.trim()) {
            continue;
        }
        *count += 1;
        seen.insert(observation(t));
        texts.insert(t.core.trim());
        ids.push(t.id.clone());
        if propagate {
            audit
                .propagation
                .insert(t.id.clone(), (link.score, link.parents));
        }
        audit.routes.push(link.route);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::{Bearer, LossKind, StakeKind};
    use crate::{Channel, SelectiveMemory};

    #[test]
    fn convergence_can_reverse_ranking_but_duplicate_sources_cannot() {
        let edge = |from: &str, to: &str, score| Link {
            score,
            parents: 1,
            route: CreativeRoute {
                trace_id: to.to_owned(),
                via: Some(from.to_owned()),
                reason: "learned_pair",
            },
        };
        let links = vec![
            edge("c", "solo", 0.55),
            edge("a", "joint", 0.40),
            edge("alias", "joint", 0.38),
            edge("b", "joint", 0.35),
        ];
        let mut pooled = pool(links, |s| (if s == "alias" { "a" } else { s }).to_owned());
        pooled.sort_by(order);
        assert_eq!(pooled[0].route.trace_id, "joint");
        assert_eq!(pooled[0].route.via.as_deref(), Some("a"));
        assert_eq!(pooled[0].parents, 2);
        assert!((pooled[0].score - 0.61).abs() < 1e-6);
    }

    #[test]
    fn recursive_pairs_follow_new_seeds_without_revisiting_the_source() {
        let mut book = SelectiveMemory::new(EntityProfile::new("chain"));
        let a = book.live_log("copper lantern").trace_id.unwrap();
        let b = book.live_log("winter garden").trace_id.unwrap();
        let c = book.live_log("purple ferry").trace_id.unwrap();
        for id in [&b, &c] {
            let t = book.store.traces.get_mut(id).unwrap();
            t.channel = Channel::Selfhood;
            t.permanence = 1.0;
        }
        book.set_associations(true, true);
        for (from, to) in [(&a, &b), (&b, &c)] {
            let pair = [
                (from.clone(), "a".into(), 1.0),
                (to.clone(), "b".into(), 1.0),
            ];
            book.store.associations.reinforce(&pair, book.clock.now());
        }
        for pair in book.store.associations.pairs.values_mut() {
            pair.weight = 1.0;
        }
        let (one, _) = book.remember_creative_with("lantern", 8, CreativeMode::Associative);
        assert_eq!(one.len(), 2);
        let (all, audit) = book.remember_creative_with("lantern", 8, CreativeMode::Recursive);
        assert_eq!(all.len(), 3);
        assert_eq!(audit.routes[2].via.as_ref(), Some(&b));
        assert_eq!(audit.routes[2].trace_id, c);
        let (spread, wave) = book.remember_creative_with("lantern", 8, CreativeMode::Propagation);
        assert_eq!(spread.len(), 3);
        assert_eq!(wave.propagation.len(), 2);
        assert!(wave.propagation[&c].0 <= wave.propagation[&b].0 * 0.8);
        assert!(!wave.propagation.contains_key(&a));
        let (limited, _) = book.remember_creative_with("lantern", 2, CreativeMode::Propagation);
        assert_eq!(limited.len(), 2);
        assert!(book.suppress(&b));
        let (blocked, _) = book.remember_creative_with("lantern", 8, CreativeMode::Propagation);
        assert_eq!(blocked.len(), 1);
        let (left, _) = book.remember_creative_with("lantern", 8, CreativeMode::Recursive);
        assert_eq!(left.len(), 1);
    }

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
