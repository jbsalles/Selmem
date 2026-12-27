//! A hypothesis may nominate the other endpoint. It supplies neither the
//! episode text nor evidence. Ordinary reconstruction still happens downstream.
use super::{
    eligible,
    search::{same, supports},
    CreativeHypothesis,
};
use crate::encode::scoring::access_value;
use crate::recall::retrieve::{context::focus::Frame, ScoredTrace};
use crate::{EntityProfile, MemoryStore};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Debug, Clone)]
pub struct ActivationAudit {
    pub triggered: usize,
    pub gated: usize,
    pub redundant: usize,
    pub outscored: usize,
    pub admitted: usize,
    pub new_roots: usize,
    pub promoted: usize,
    pub delivered: usize,
    pub reverse: usize,
    pub(crate) targets: Vec<String>,
}

pub(crate) fn activate(
    store: &MemoryStore,
    profile: &EntityProfile,
    frame: &Frame,
    ids: &mut Vec<String>,
    audit: &mut ActivationAudit,
) {
    if !store.creative.policy.autonomous_rumination || ids.is_empty() || profile.max_recall < 2 {
        return;
    }
    let mut by_id: BTreeMap<&str, Vec<(&CreativeHypothesis, usize)>> = BTreeMap::new();
    for h in store.creative.ideas.values() {
        for i in 0..2 {
            by_id.entry(&h.sources[i]).or_default().push((h, i));
        }
    }
    let mut seen = BTreeSet::new();
    let mut obs = BTreeSet::new();
    let mut text = BTreeSet::new();
    let mut choices = Vec::new();
    let mut nominated = BTreeSet::new();
    let mut parents = BTreeSet::new();
    let mut used = BTreeSet::new();
    for (i, id) in ids.iter().enumerate() {
        let a = &store.traces[id];
        seen.insert(a.id.as_str());
        obs.insert(a.observation_id.as_deref().unwrap_or(id));
        text.insert(a.core.trim());
        if i >= 64 || !eligible(store, profile, a) || !frame.task_anchor(store, a) {
            continue;
        }
        let Some(list) = by_id.get(id.as_str()) else {
            continue;
        };
        for &(h, k) in list {
            if !used.insert(h.key()) {
                continue;
            }
            audit.triggered += 1;
            let target = &h.sources[1 - k];
            let Some(b) = store.traces.get(target) else {
                audit.gated += 1;
                continue;
            };
            if !eligible(store, profile, b)
                || b.core.trim().is_empty()
                || same(a, b)
                || !supports(store, profile, h)
            {
                audit.gated += 1;
                continue;
            }
            let weight = h.coherence;
            let score = weight * access_value(b, profile);
            let probe = ScoredTrace {
                trace_id: target.clone(),
                score,
                base_score: weight,
                status: b.status,
                anchor: weight,
            };
            if !score.is_finite() || !probe.is_eligible() {
                audit.gated += 1;
                continue;
            }
            if seen.contains(target.as_str())
                || ids.get(i + 1) == Some(target)
                || text.contains(b.core.trim())
                || obs.contains(b.observation_id.as_deref().unwrap_or(target))
            {
                audit.redundant += 1;
                continue;
            }
            let age = store.creative.stats.cycles.saturating_sub(h.born_cycle) as f32;
            let gain = frame.link_gain(store, a, b, "incubated");
            let value = score * gain * (1. + h.potential) * (1. + h.surprise_bits / 8.)
                / (1. + age / 256.)
                / (1. + i as f32 / 64.);
            choices.push((value, i, target, k));
        }
    }
    choices.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(b.2)));
    let mut after = BTreeMap::new();
    let mut added = Vec::new();
    for (_, i, target, k) in choices {
        if i + 1 >= profile.max_recall
            || after.len() >= 12
            || after.contains_key(&i)
            || nominated.contains(target)
            || nominated.contains(&ids[i])
            || parents.contains(target)
        {
            audit.outscored += 1;
            continue;
        }
        let t = &store.traces[target];
        let already = seen.contains(target.as_str());
        if !already
            && (text.contains(t.core.trim())
                || obs.contains(t.observation_id.as_deref().unwrap_or(target)))
        {
            audit.redundant += 1;
            continue;
        }
        text.insert(t.core.trim());
        obs.insert(t.observation_id.as_deref().unwrap_or(target));
        nominated.insert(target);
        parents.insert(ids[i].clone());
        after.insert(i, target);
        added.push((target, k));
    }
    let mut result = Vec::new();
    for (i, id) in ids.drain(..).enumerate() {
        if nominated.contains(&id) {
            continue;
        }
        result.push(id);
        if let Some(t) = after.get(&i) {
            result.push((*t).clone());
        }
    }
    result.truncate(profile.max_recall);
    for (t, k) in added {
        if result.contains(t) {
            audit.admitted += 1;
            if seen.contains(t.as_str()) {
                audit.promoted += 1;
            } else {
                audit.new_roots += 1;
            }
            audit.reverse += k;
            audit.targets.push(t.clone());
        } else {
            audit.outscored += 1;
        }
    }
    *ids = result;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CreativeDynamics, CreativeFocus, EncodeInput, SelectiveMemory};

    #[test]
    fn one_endpoint_recovers_the_other_either_way_and_never_opens_a_closed_gate() {
        let mut m = SelectiveMemory::new(EntityProfile::new("Studio"));
        m.profile.encode_threshold = 0.;
        m.set_creative_dynamics(CreativeDynamics::all()).unwrap();
        for (id, event) in [
            ("one", "I promised to paint a missing light."),
            ("two", "I promised to repeat the orchard rhythm."),
        ] {
            let mut input = EncodeInput::observed(event, id);
            input.source = "studio";
            input.permanence = 1.;
            assert!(m.live_with(input).kept);
        }
        m.incubate_creative(1).unwrap();
        let h = m.store.creative.ideas.values().next().unwrap().clone();
        let frame = Frame::new(
            "a promise with missing light and rhythm",
            CreativeFocus::default(),
            false,
        );
        for k in 0..2 {
            let mut ids = vec![h.sources[k].clone()];
            let mut a = ActivationAudit::default();
            activate(&m.store, &m.profile, &frame, &mut ids, &mut a);
            assert_eq!(ids, vec![h.sources[k].clone(), h.sources[1 - k].clone()]);
            assert_eq!((a.new_roots, a.reverse), (1, k));
            let mut again = ActivationAudit::default();
            activate(&m.store, &m.profile, &frame, &mut ids, &mut again);
            assert_eq!((ids.len(), again.redundant), (2, 1));
        }
        let mut ids = vec![h.sources[0].clone()];
        let target = &h.sources[1];
        for i in 0..4 {
            let t = m.store.traces.get_mut(target).unwrap();
            t.suppressed = i == 0;
            t.personal.retired = i == 1;
            t.status = if i == 2 {
                crate::TraceStatus::Cold
            } else {
                crate::TraceStatus::Active
            };
            if i == 3 {
                t.permanence = 0.;
                t.anchor = 0.;
                t.created_at = 1;
                t.last_recalled_at = None;
                m.profile.decay_lambda = 1.;
            }
            let mut a = ActivationAudit::default();
            activate(&m.store, &m.profile, &frame, &mut ids, &mut a);
            assert_eq!((ids.len(), a.gated), (1, 1));
        }
    }
}
