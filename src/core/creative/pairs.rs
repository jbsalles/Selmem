//! Optional trial provenance for paired comparisons. Only the trial ledger
//! supplies outcomes. Never cache a trace's contents beyond a single readout.
use super::{eligible, search::same, CreativeIntent, CreativeOperation};
use crate::core::self_model::facets_conflict;
use crate::encode::scoring::{token_set, token_similarity};
use crate::{EntityProfile, MemoryProfile, MemoryStore, MemoryTrace};
use std::collections::{BTreeMap, VecDeque};

const WINDOW: usize = 128;

#[derive(Default)]
pub(crate) struct Bindings(VecDeque<(String, [String; 2])>);
impl Bindings {
    pub fn bind(&mut self, key: String, ids: [String; 2]) -> Result<(), String> {
        if let Some((_, old)) = self.0.iter().find(|(k, _)| *k == key) {
            return if old == &ids {
                Ok(())
            } else {
                Err("conflicting trial provenance".into())
            };
        }
        if self.0.len() == WINDOW {
            self.0.pop_front();
        }
        self.0.push_back((key, ids));
        Ok(())
    }
    pub fn forget(&mut self, id: &str) {
        self.0.retain(|(_, pair)| !pair.iter().any(|s| s == id));
    }
}

struct Example<'a> {
    traces: [&'a MemoryTrace; 2],
    op: CreativeOperation,
    reward: f32,
}
pub(crate) struct Judge<'a> {
    examples: Vec<Example<'a>>,
    roles: Option<super::roles::Roles<'a>>,
    expand: bool,
    terms: BTreeMap<&'a str, Vec<String>>,
}
fn signature(t: &MemoryTrace) -> Vec<String> {
    token_set(&t.core)
        .into_iter()
        .filter(|w| w.len() >= 4 && w.chars().any(char::is_alphabetic))
        .take(48)
        .collect()
}
fn similarity(a: &[String], b: &[String]) -> f32 {
    if a.len() < 2 || b.len() < 2 {
        return 0.;
    }
    let s = token_similarity(a, b);
    if s >= 0.25
        && a.iter()
            .filter(|w| b.binary_search(w).is_ok())
            .nth(1)
            .is_some()
    {
        s
    } else {
        0.
    }
}
impl<'a> Judge<'a> {
    pub fn new(store: &'a MemoryStore, profile: &EntityProfile) -> Option<Self> {
        let state = &store.creative;
        let bindings = state.pair_trials.as_ref()?;
        if state.profile != MemoryProfile::Adaptive || !state.policy.reinforcement {
            return None;
        }
        let mut examples = Vec::new();
        let mut roles = state
            .search_options
            .roles
            .then(super::roles::Roles::default);
        let mut terms = BTreeMap::new();
        for (key, [a, b]) in &bindings.0 {
            let (Some(x), Some(y)) = (store.traces.get(a), store.traces.get(b)) else {
                continue;
            };
            if same(x, y)
                || !eligible(store, profile, x)
                || !eligible(store, profile, y)
                || facets_conflict(&x.personal.scope_facets, &y.personal.scope_facets)
            {
                continue;
            }
            let Some((op, win)) = state.trials.get(key).and_then(|s| s.split_once(':')) else {
                continue;
            };
            let Some(&op) = op
                .parse::<usize>()
                .ok()
                .and_then(|i| CreativeOperation::ALL.get(i))
            else {
                continue;
            };
            let reward = match win {
                "1" => 1.,
                "0" => -1.,
                _ => continue,
            };
            for t in [x, y] {
                terms.entry(t.id.as_str()).or_insert_with(|| signature(t));
            }
            if let Some(model) = roles.as_mut() {
                model.observe(op, [x, y], reward > 0.);
            }
            examples.push(Example {
                traces: [x, y],
                op,
                reward,
            });
        }
        (!examples.is_empty()).then_some(Self {
            examples,
            terms,
            roles,
            expand: state.search_options.expand,
        })
    }
    // Match both endpoints. A successful partner cannot promote a different,
    // unrelated partner. Direction matters when an operation has been chosen.
    pub fn factor(&self, x: &MemoryTrace, y: &MemoryTrace, op: Option<CreativeOperation>) -> f32 {
        if same(x, y) || facets_conflict(&x.personal.scope_facets, &y.personal.scope_facets) {
            return 1.;
        }
        let words = [signature(x), signature(y)];
        let mut evidence = 0.;
        let mut weight = 0.;
        for e in &self.examples {
            if op.is_some_and(|o| o != e.op) {
                continue;
            }
            let match_side = |t: &MemoryTrace, i: usize, j: usize| {
                let past = e.traces[j];
                if t.personal.scope_facets != past.personal.scope_facets {
                    return 0.;
                }
                if t.id == past.id {
                    return 1.;
                }
                let lexical = similarity(&words[i], &self.terms[past.id.as_str()]);
                if lexical > 0. {
                    return lexical;
                }
                self.roles.as_ref().map_or(0., |model| {
                    let pair = if i == j { [x, y] } else { [y, x] };
                    model.similarity(e.op, j, pair, e.traces)
                })
            };
            let direct = match_side(x, 0, 0) * match_side(y, 1, 1);
            let w = if op.is_some() {
                direct
            } else {
                direct.max(match_side(x, 0, 1) * match_side(y, 1, 0))
            };
            evidence += w * e.reward;
            weight += w;
        }
        // Two pseudo-observations and a strict bound on the relevance tradeoff.
        1. + 0.25 * evidence / (2. + weight)
    }

    // Freeze the operation first. Only near competitors can replace its pair.
    // A reverse rendering of the same pair does not count as another choice.
    pub fn rerank(
        &self,
        store: &MemoryStore,
        ranked: &mut [CreativeIntent],
        audit: &mut Vec<([String; 2], f32)>,
    ) {
        let Some(first) = ranked.first() else { return };
        let op = first.hypothesis().operation;
        let floor = (if self.expand { 0.6 } else { 0.8 }) * first.score();
        let mut best = f32::NEG_INFINITY;
        let mut winner = 0;
        for (i, candidate) in ranked.iter().enumerate() {
            if candidate.hypothesis().operation != op || candidate.score() < floor {
                continue;
            }
            if i != 0 && candidate.notes().iter().all(|n| first.notes().contains(n)) {
                continue;
            }
            let [a, b] = &candidate.hypothesis().sources;
            let factor = self.factor(&store.traces[a], &store.traces[b], Some(op));
            audit.push((candidate.hypothesis().sources.clone(), factor));
            let s = candidate.score() * factor;
            if s > best {
                best = s;
                winner = i;
            }
        }
        ranked[..=winner].rotate_right(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EncodeInput, SelectiveMemory};

    #[test]
    fn bounded_and_idempotent() {
        let mut b = Bindings::default();
        for n in 0..=WINDOW {
            b.bind(n.to_string(), [n.to_string(), "other".into()])
                .unwrap();
        }
        assert_eq!(b.0.len(), WINDOW);
        assert_eq!(b.0[0].0, "1");
        assert!(b.bind("1".into(), ["1".into(), "other".into()]).is_ok());
        assert!(b.bind("1".into(), ["1".into(), "third".into()]).is_err());
        b.forget("other");
        assert!(b.0.is_empty());
    }

    #[test]
    fn both_ends_must_match_and_remain_accessible() {
        let mut p = EntityProfile::new("Studio");
        p.encode_threshold = 0.;
        let mut m = SelectiveMemory::new(p).detach_clock();
        let [a, b, c] = [
            "A copper lantern changed brightness in the dark room.",
            "A winter orchard repeated a rhythm of bare branches.",
            "Granite blocks arrived from the distant quarry.",
        ]
        .map(|s| {
            let mut input = EncodeInput::observed(s, s);
            input.source = "print";
            input.self_relevance = 0.95;
            m.live_with(input).trace_id.unwrap()
        });
        m.set_pair_judgment(true).unwrap();
        let state = &mut m.store.creative;
        state
            .pair_trials
            .as_mut()
            .unwrap()
            .bind("t".into(), [a.clone(), b.clone()])
            .unwrap();
        assert!(Judge::new(&m.store, &m.profile).is_none());
        let measure = |m: &SelectiveMemory| {
            let j = Judge::new(&m.store, &m.profile).unwrap();
            let [x, y, z] = [&a, &b, &c].map(|id| &m.store.traces[id]);
            assert_eq!(j.factor(x, z, None), 1.);
            assert_eq!(j.factor(x, y, Some(CreativeOperation::Inversion)), 1.);
            assert_eq!(j.factor(y, x, Some(CreativeOperation::Analogy)), 1.);
            assert_eq!(j.factor(y, x, None), j.factor(x, y, None));
            j.factor(x, y, Some(CreativeOperation::Analogy))
        };
        m.store.creative.trials.insert("t".into(), "0:1".into());
        assert!(measure(&m) > 1.);
        m.store.creative.trials.insert("t".into(), "0:0".into());
        assert!(measure(&m) < 1.);
        m.set_memory_profile(MemoryProfile::Minimal).unwrap();
        assert!(Judge::new(&m.store, &m.profile).is_none());
        m.set_memory_profile(MemoryProfile::Adaptive).unwrap();
        assert!(m.suppress(&a));
        assert!(Judge::new(&m.store, &m.profile).is_none());
    }
    #[test]
    fn one_common_word_is_not_support() {
        assert_eq!(
            similarity(&token_set("lost paper"), &token_set("lost badge")),
            0.
        );
        assert!(
            similarity(
                &token_set("lost paper ticket"),
                &token_set("lost paper ticket again")
            ) > 0.
        );
    }
}
