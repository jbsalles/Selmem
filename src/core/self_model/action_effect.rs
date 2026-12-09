//! A co-recalled pair can propose an outcome expectation. Only attested,
//! distinct action trials in the same scope count as evidence.
use super::*;

type Scope<'a> = (&'a str, &'a [ContextFacet], &'a str);

fn scope(trace: &MemoryTrace) -> Option<Scope<'_>> {
    let personal = &trace.personal;
    let effect = personal.action_effect.as_ref()?;
    Some((&personal.context, &personal.scope_facets, &effect.action))
}

fn observed_trial(trace: &MemoryTrace) -> bool {
    trace.personal.action_effect.is_some() && trace.has_observed_excerpt() && observed_action(trace)
}

pub(super) fn present_foundations(store: &MemoryStore, personal: &SelfMemory) -> bool {
    personal.support_ids.len() >= 2
        && personal
            .support_ids
            .iter()
            .all(|id| store.traces.get(id).is_some_and(observed_trial))
}

pub(super) fn consolidate(
    store: &mut MemoryStore,
    episodes: &[MemoryTrace],
    embedder: &dyn Embedder,
) {
    let mut scopes: BTreeMap<Scope<'_>, BTreeMap<String, &MemoryTrace>> = BTreeMap::new();
    for trace in episodes.iter().filter(|trace| observed_trial(trace)) {
        let key = scope(trace).expect("observed trial has an action effect");
        scopes
            .entry(key)
            .or_default()
            .entry(root(trace))
            .or_insert(trace);
    }
    for (key, trials) in scopes {
        let matching = store
            .traces
            .values()
            .filter(|t| t.personal.role == SelfRole::Belief && scope(t) == Some(key))
            .collect::<Vec<_>>();
        if let Some(active) = matching
            .iter()
            .filter(|t| !t.personal.retired)
            .min_by(|a, b| a.id.cmp(&b.id))
        {
            if !active.suppressed {
                let id = active.id.clone();
                let trace = store.traces.get_mut(&id).unwrap();
                revise(&mut trace.personal, &id, &trials);
                trace.confidence = trace.personal.certainty;
            }
            continue;
        }
        if !store.associations.reconstruct {
            continue;
        }
        let consumed = matching
            .iter()
            .flat_map(|t| &t.personal.consumed)
            .collect::<BTreeSet<_>>();
        let fresh = trials
            .into_iter()
            .filter(|(root, _)| !consumed.contains(root))
            .collect::<BTreeMap<_, _>>();
        let mut outcomes: BTreeMap<&str, Vec<&MemoryTrace>> = BTreeMap::new();
        for trace in fresh.values() {
            let Some(effect) = &trace.personal.action_effect else {
                continue;
            };
            outcomes.entry(&effect.outcome).or_default().push(trace);
        }
        let Some((outcome, support)) = outcomes
            .into_iter()
            .find(|(_, support)| support.len() >= 2 && support.len() > fresh.len() / 2)
        else {
            continue;
        };
        let support_ids: BTreeSet<_> = support.iter().map(|t| t.id.as_str()).collect();
        let now = now_secs();
        // A link qualifies the proposal. Each observation can contribute once,
        // regardless of the number or strength of its learned links.
        if !store.associations.pairs.iter().any(|((a, b), link)| {
            support_ids.contains(a.as_str())
                && support_ids.contains(b.as_str())
                && link.weight_at(now) >= 0.05
        }) {
            continue;
        }
        let (context, facets, action) = key;
        let statement = format!(
            "Tentative expectation: after {action}, the observed outcome may be {outcome}."
        );
        let personal = SelfMemory {
            role: SelfRole::Belief,
            evidence: SelfEvidence::Interpretation,
            context: context.into(),
            expectation: statement.clone(),
            importance: support.iter().map(|t| t.self_relevance).fold(0.0, f32::max),
            certainty: 0.35,
            support_ids: support.iter().map(|t| t.id.clone()).collect(),
            counter_ids: fresh
                .values()
                .filter(|t| !support_ids.contains(t.id.as_str()))
                .map(|t| t.id.clone())
                .collect(),
            consumed: fresh.keys().cloned().collect(),
            scope_facets: facets.to_vec(),
            action_effect: Some(ActionEffect::new(action, outcome)),
            ..SelfMemory::default()
        };
        store.self_consolidation_audit.push(SelfConsolidationAudit {
            context: personal.context.clone(),
            statement: statement.clone(),
            expectation: statement.clone(),
            source_trace_ids: fresh.values().map(|t| t.id.clone()).collect(),
            support_trace_ids: personal.support_ids.clone(),
            counter_trace_ids: personal.counter_ids.clone(),
            unknown_trace_ids: Vec::new(),
            verdict: PropositionLabel::Entail,
            reason: "co-recalled_action_outcomes".into(),
        });
        store.add_trace(consolidation::belief_trace(
            support[0], statement, personal, embedder,
        ));
    }
}

fn revise(personal: &mut SelfMemory, belief_id: &str, trials: &BTreeMap<String, &MemoryTrace>) {
    let Some(expected) = &personal.action_effect else {
        return;
    };
    let mut delta: f32 = 0.0;
    for (key, trial) in trials {
        if !after_trace(trial, belief_id) || personal.consumed.contains(key) {
            continue;
        }
        let Some(observed) = &trial.personal.action_effect else {
            continue;
        };
        personal.consumed.push(key.clone());
        if observed.outcome == expected.outcome {
            personal.support_ids.push(trial.id.clone());
            delta += 0.15;
        } else {
            personal.counter_ids.push(trial.id.clone());
            delta -= 0.15;
        }
    }
    personal.certainty = (personal.certainty + delta.clamp(-0.15, 0.15)).clamp(0.0, 0.95);
    if personal.certainty <= 0.05 && !personal.counter_ids.is_empty() {
        personal.retired = true;
    }
}
