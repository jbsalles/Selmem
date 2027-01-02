//! A local, one-hop substitution model. A and B have played the same role
//! if they have worked with the same third partner in the same position.
//! A trial cannot supply its own bridge. The model stores no archive text.
use super::{CreativeOperation, MemoryTrace};
use crate::core::self_model::{facets_conflict, observed_effect};
use crate::{ActionLearning, ContextFacet};
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct SearchOptions {
    pub expand: bool,
    pub propagate: bool,
    pub equivalence: bool,
    pub roles: bool,
    pub narrative: super::NarrativeSearch,
}

#[derive(Eq, PartialEq, Ord, PartialOrd, Clone)]
struct Item<'a> {
    scope: &'a [ContextFacet],
    context: &'a str,
    core: &'a str,
}
impl<'a> From<&'a MemoryTrace> for Item<'a> {
    fn from(t: &'a MemoryTrace) -> Self {
        Self {
            scope: &t.personal.scope_facets,
            context: &t.personal.context,
            core: t.core.trim(),
        }
    }
}
type Record<'a> = BTreeMap<Item<'a>, (u16, u16)>;
#[derive(Default)]
pub(super) struct Roles<'a> {
    // Role is directional. No propagation across operations.
    by_member: BTreeMap<(CreativeOperation, usize, Item<'a>), Record<'a>>,
}
impl<'a> Roles<'a> {
    pub fn observe(&mut self, op: CreativeOperation, pair: [&'a MemoryTrace; 2], win: bool) {
        if pair.iter().any(|t| t.core.trim().is_empty())
            || Item::from(pair[0]) == Item::from(pair[1])
        {
            return;
        }
        for side in 0..2 {
            let group = self
                .by_member
                .entry((op, side, pair[side].into()))
                .or_default();
            let counts = group.entry(pair[1 - side].into()).or_default();
            counts.0 += u16::from(win);
            counts.1 += 1;
        }
    }

    pub fn similarity(
        &self,
        op: CreativeOperation,
        side: usize,
        now: [&MemoryTrace; 2],
        past: [&MemoryTrace; 2],
    ) -> f32 {
        let x = now[side];
        let y = past[side];
        if x.personal.scope_facets != y.personal.scope_facets
            || x.personal.context != y.personal.context
        {
            return 0.;
        }
        if equivalent(x, y) {
            return 0.75;
        }
        let (Some(a), Some(b)) = (
            self.by_member.get(&(op, side, x.into())),
            self.by_member.get(&(op, side, y.into())),
        ) else {
            return 0.;
        };
        let mut support = 0.;
        let mut conflict = 0.;
        for (partner, &(wins, n)) in a {
            if partner == &Item::from(now[1 - side]) || partner == &Item::from(past[1 - side]) {
                continue;
            }
            let Some(&(other, total)) = b.get(partner) else {
                continue;
            };
            let left = (2. * wins as f32 - n as f32) / n as f32;
            let right = (2. * other as f32 - total as f32) / total as f32;
            // Two failures never establish a substitution. Contradictions
            // reduce support even if a different partner worked for both.
            support += left.min(right).max(0.);
            conflict += (-left * right).max(0.);
        }
        ((support - conflict).max(0.) / (1. + support + conflict)).min(0.75)
    }
}

// Use attested effects or an explicitly accepted tradeoff. This does not
// turn a common benefit into an assertion of identical physical outcomes.
pub(crate) fn equivalent(a: &MemoryTrace, b: &MemoryTrace) -> bool {
    if a.personal.context != b.personal.context
        || a.personal.scope_facets != b.personal.scope_facets
    {
        return false;
    }
    let Some((x, y)) = observed_effect(a).zip(observed_effect(b)) else {
        return false;
    };
    if x.action == y.action {
        return false;
    }
    if x.outcome == y.outcome {
        return true;
    }
    matches!((&a.personal.action_learning,&b.personal.action_learning),
        (ActionLearning::Choice(l),ActionLearning::Choice(r)) if l.accepted&&r.accepted&&l.benefit==r.benefit&&l.cost==r.cost)
}
pub(crate) fn relation(a: &MemoryTrace, b: &MemoryTrace) -> Option<CreativeOperation> {
    if super::search::same(a, b)
        || facets_conflict(&a.personal.scope_facets, &b.personal.scope_facets)
    {
        return None;
    }
    let (x, y) = observed_effect(a).zip(observed_effect(b))?;
    if x.outcome.eq_ignore_ascii_case(&y.action) && !x.outcome.trim().is_empty() {
        return Some(CreativeOperation::Recombination);
    }
    if equivalent(a, b) {
        return Some(if x.outcome == y.outcome {
            CreativeOperation::Substitution
        } else {
            CreativeOperation::Analogy
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::creative::pairs::Judge;
    use crate::encode::scoring::token_set;
    use crate::{ActionEffect, EncodeInput, EntityProfile, SelectiveMemory};

    fn studio() -> SelectiveMemory {
        let mut p = EntityProfile::new("Studio");
        p.encode_threshold = 0.;
        SelectiveMemory::new(p).detach_clock()
    }

    #[test]
    fn disjoint_cores_can_substitute_only_with_an_independent_winning_partner() {
        let mut m = studio();
        let [a, b, x, d] = [
            "Crimson lanterns glowed softly.",
            "Copper hinges squeaked loudly.",
            "Winter frost covered fields.",
            "Ocean waves lifted vessels.",
        ]
        .map(|s| {
            let mut input = EncodeInput::observed(s, s);
            input.source = "print";
            input.self_relevance = 0.95;
            m.live_with(input).trace_id.unwrap()
        });
        let terms = token_set(&m.store.traces[&a].core);
        assert!(token_set(&m.store.traces[&b].core)
            .iter()
            .all(|w| !terms.contains(w)));
        m.set_pair_judgment(true).unwrap();
        for (key, left, right) in [("ax", &a, &x), ("bx", &b, &x), ("bd", &b, &d)] {
            let state = &mut m.store.creative;
            state
                .pair_trials
                .as_mut()
                .unwrap()
                .bind(key.into(), [left.clone(), right.clone()])
                .unwrap();
            state.trials.insert(key.into(), "0:1".into());
        }
        let score = |m: &SelectiveMemory| {
            let judge = Judge::new(&m.store, &m.profile).unwrap();
            let [first, second] = [&a, &d].map(|id| &m.store.traces[id]);
            assert_eq!(
                judge.factor(second, first, Some(CreativeOperation::Analogy)),
                1.
            );
            assert_eq!(
                judge.factor(first, second, Some(CreativeOperation::Inversion)),
                1.
            );
            judge.factor(first, second, Some(CreativeOperation::Analogy))
        };
        assert_eq!(score(&m), 1.);
        m.set_associative_search(false, true).unwrap();
        assert!(score(&m) > 1.);
        m.store.creative.trials.insert("bx".into(), "0:0".into());
        assert_eq!(score(&m), 1.);
        m.store.creative.trials.insert("bx".into(), "0:1".into());
        assert!(m.suppress(&x));
        assert_eq!(score(&m), 1.);
    }

    #[test]
    fn attested_effects_are_directional_and_distinct_from_common_outcomes() {
        let mut m = studio();
        let mut add = |action: &str, outcome: &str| {
            let s = format!("I tried {action} and observed {outcome}.");
            let mut input = EncodeInput::observed(&s, &s);
            input.source = "studio";
            input.self_relevance = 0.95;
            m.record_action_result(
                input,
                "studio",
                ActionEffect::new(action, outcome),
                None,
                &s,
            )
            .unwrap()
            .trace_id
            .unwrap()
        };
        let ids = [
            add("opening the hatch", "moving air"),
            add("moving air", "dry paper"),
            add("warming the plate", "dry paper"),
        ];
        let [a, b, c] = ids.each_ref().map(|id| &m.store.traces[id]);
        assert_eq!(relation(a, b), Some(CreativeOperation::Recombination));
        assert_eq!(relation(b, a), None);
        assert_eq!(relation(b, c), Some(CreativeOperation::Substitution));
        assert_eq!(relation(a, c), None);
        assert_eq!(relation(a, a), None);
    }
}
