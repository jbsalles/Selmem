//! Independent host trials can qualify an outcome expectation. Older
//! observed-excerpt callers can still exercise the co-recall experiment.
use super::*;
use crate::core::profile::EntityProfile;

type Scope<'a> = (&'a str, &'a [ContextFacet], &'a str);

fn scope(trace: &MemoryTrace) -> Option<Scope<'_>> {
    let personal = &trace.personal;
    let effect = personal.action_effect.as_ref()?;
    Some((&personal.context, &personal.scope_facets, &effect.action))
}

pub(crate) fn observed_effect(trace: &MemoryTrace) -> Option<&ActionEffect> {
    (trace.has_observed_excerpt() && observed_action(trace))
        .then_some(trace.personal.action_effect.as_ref())
        .flatten()
}

pub(super) fn still_accessible(trace: &MemoryTrace, profile: Option<&EntityProfile>) -> bool {
    profile.map_or(true, |p| {
        crate::encode::scoring::access_value(trace, p) > 0.05
    })
}

#[derive(Default)]
struct Foundations {
    supports: usize,
    counters: usize,
    importance: f32,
}

impl Foundations {
    fn sufficient(&self) -> bool {
        self.supports >= 2 && self.supports > self.counters
    }

    fn certainty(&self) -> f32 {
        if self.supports < 2 {
            return 0.0;
        }
        (0.35 + 0.15 * (self.supports as f32 - 2.0 - self.counters as f32)).clamp(0.0, 0.95)
    }
}

fn foundations(
    store: &MemoryStore,
    belief: &MemoryTrace,
    profile: Option<&EntityProfile>,
) -> Foundations {
    let mut result = Foundations::default();
    let Some(expected) = &belief.personal.action_effect else {
        return result;
    };
    let mut used = BTreeSet::new();
    for id in belief
        .personal
        .support_ids
        .iter()
        .chain(&belief.personal.counter_ids)
    {
        let Some(trial) = store.traces.get(id) else {
            continue;
        };
        let Some(observed) = observed_effect(trial) else {
            continue;
        };
        if scope(trial) != scope(belief)
            || !still_accessible(trial, profile)
            || !used.insert(root(trial))
        {
            continue;
        }
        if observed.outcome == expected.outcome {
            result.supports += 1;
            result.importance = result.importance.max(trial.self_relevance);
        } else {
            result.counters += 1;
        }
    }
    result
}

pub(super) fn readout(
    store: &MemoryStore,
    belief: &MemoryTrace,
    profile: Option<&EntityProfile>,
) -> Option<BeliefReadout> {
    if !still_accessible(belief, profile) {
        return None;
    }
    let evidence = foundations(store, belief, profile);
    evidence.sufficient().then_some(BeliefReadout {
        certainty: evidence.certainty(),
        importance: evidence.importance,
        foundations_missing: evidence.supports < 2,
        counterexamples: evidence.counters,
        support_trace_ids: Vec::new(),
    })
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct TransferEvidence {
    pub matching: usize,
    pub trials: usize,
    pub acquired: bool,
}

impl TransferEvidence {
    pub(crate) fn weight(self) -> f32 {
        let agreement = self.matching as f32 / self.trials as f32;
        let repetition = 0.04 * self.matching.saturating_sub(1).min(3) as f32;
        let learning = if self.acquired { 0.10 } else { 0.0 };
        0.55 + 0.45 * agreement + repetition + learning
    }
}

/// Compare independent results for each action in its original conditions.
/// The acquired bonus requires a current belief grounded in lived trials.
pub(crate) fn transfer_evidence(
    store: &MemoryStore,
    profile: &EntityProfile,
    use_beliefs: bool,
) -> BTreeMap<String, TransferEvidence> {
    let mut groups: BTreeMap<Scope<'_>, Vec<&MemoryTrace>> = BTreeMap::new();
    let mut acquired = BTreeSet::new();
    let ids = store.page_source.as_ref().map(|_| {
        let mut index = store.index.lock().unwrap();
        index.sync(&store.traces);
        index.action_traces()
    });
    let traces: Box<dyn Iterator<Item = &MemoryTrace> + '_> = if let Some(ids) = &ids {
        store.traces.prefetch_pages(ids.iter().map(String::as_str));
        Box::new(ids.iter().filter_map(|id| store.traces.get(id)))
    } else {
        Box::new(store.traces.values())
    };
    for trace in traces {
        let Some(key) = scope(trace) else { continue };
        if observed_effect(trace).is_some() && still_accessible(trace, Some(profile)) {
            groups.entry(key).or_default().push(trace);
        } else if use_beliefs
            && trace.personal.role == SelfRole::Belief
            && !trace.personal.retired
            && available(trace)
            && !matches!(
                trace.personal.scope_status,
                ScopeStatus::Candidate | ScopeStatus::Conflicted | ScopeStatus::Superseded
            )
            && readout(store, trace, Some(profile)).is_some()
        {
            let effect = trace.personal.action_effect.as_ref().unwrap();
            acquired.insert((key, effect.outcome.as_str()));
        }
    }

    let mut evidence = BTreeMap::new();
    for (key, mut traces) in groups {
        traces.sort_unstable_by(|a, b| a.id.cmp(&b.id));
        let mut roots = BTreeSet::new();
        let mut counts = BTreeMap::new();
        for trace in &traces {
            if roots.insert(root(trace)) {
                let effect = trace.personal.action_effect.as_ref().unwrap();
                *counts.entry(effect.outcome.as_str()).or_insert(0) += 1;
            }
        }
        for trace in traces {
            let effect = trace.personal.action_effect.as_ref().unwrap();
            if let Some(&matching) = counts.get(effect.outcome.as_str()) {
                evidence.insert(
                    trace.id.clone(),
                    TransferEvidence {
                        matching,
                        trials: roots.len(),
                        acquired: acquired.contains(&(key, effect.outcome.as_str())),
                    },
                );
            }
        }
    }
    evidence
}

pub(crate) fn contradicts_effect(
    store: &MemoryStore,
    observation: &SelfMemory,
    profile: &EntityProfile,
) -> bool {
    let Some(effect) = &observation.action_effect else {
        return false;
    };
    let key = (
        observation.context.as_str(),
        observation.scope_facets.as_slice(),
        effect.action.as_str(),
    );
    store.traces.values().any(|belief| {
        belief.personal.role == SelfRole::Belief
            && !belief.personal.retired
            && available(belief)
            && scope(belief) == Some(key)
            && belief
                .personal
                .action_effect
                .as_ref()
                .is_some_and(|prior| prior.outcome != effect.outcome)
            && readout(store, belief, Some(profile)).is_some()
    })
}

pub(super) fn consolidate(
    store: &mut MemoryStore,
    episodes: &[MemoryTrace],
    embedder: &dyn Embedder,
    profile: Option<&EntityProfile>,
) {
    consolidate_ids(store, episodes, embedder, profile, None);
}

pub(super) fn consolidate_ids(
    store: &mut MemoryStore,
    episodes: &[MemoryTrace],
    embedder: &dyn Embedder,
    profile: Option<&EntityProfile>,
    selected: Option<&[String]>,
) -> Vec<String> {
    let mut created = Vec::new();
    let mut scopes: BTreeMap<Scope<'_>, BTreeMap<String, &MemoryTrace>> = BTreeMap::new();
    let mut new_counters = BTreeSet::new();
    for trace in episodes
        .iter()
        .filter(|trace| observed_effect(trace).is_some() && still_accessible(trace, profile))
    {
        let key = scope(trace).expect("observed trial has an action effect");
        scopes
            .entry(key)
            .or_default()
            .entry(root(trace))
            .or_insert(trace);
    }
    for (key, trials) in scopes {
        let matching = consolidation::selected_props(store, selected)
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
                let (changed, contradicted) = revise(&mut trace.personal, &id, &trials);
                if contradicted {
                    new_counters.insert(id);
                }
                if changed {
                    trace.last_recalled_at = Some(now_secs());
                    trace.access = 1.0;
                    if trace.status == TraceStatus::Latent {
                        trace.status = TraceStatus::Cold;
                    }
                }
            }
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
        let host_trials = support
            .iter()
            .filter(|t| t.has_host_action_outcome())
            .count();
        // A witnessed majority can form before either episode is recalled.
        // The legacy association path still requires a genuine co-recall link.
        let from_host = host_trials >= 2 && host_trials > fresh.len() / 2;
        if !from_host
            && !(store.associations.reconstruct
                && store.associations.pairs.iter().any(|((a, b), link)| {
                    support_ids.contains(a.as_str())
                        && support_ids.contains(b.as_str())
                        && link.weight_at(now) >= 0.05
                }))
        {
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
            reason: if from_host {
                "attested_action_outcomes"
            } else {
                "co-recalled_action_outcomes"
            }
            .into(),
        });
        created.push(store.add_trace(consolidation::belief_trace(
            support[0], statement, personal, embedder,
        )));
    }
    let selected_all = selected.map(|ids| {
        let mut all = ids.to_vec();
        all.extend(created.iter().cloned());
        all
    });
    let evaluations: Vec<_> = consolidation::selected_props(store, selected_all.as_deref())
        .filter(|t| {
            t.personal.role == SelfRole::Belief
                && t.personal.action_effect.is_some()
                && !t.personal.retired
                && !t.suppressed
        })
        .map(|t| (t.id.clone(), foundations(store, t, profile)))
        .collect();
    for (id, evidence) in evaluations {
        let trace = store.traces.get_mut(&id).unwrap();
        trace.personal.certainty = evidence.certainty();
        trace.personal.importance = evidence.importance;
        trace.personal.foundations_missing = evidence.supports < 2;
        trace.confidence = trace.personal.certainty;
        if new_counters.contains(&id)
            && evidence.counters >= 2
            && evidence.counters >= evidence.supports
        {
            trace.personal.retired = true;
        }
    }
    created
}

fn revise(
    personal: &mut SelfMemory,
    belief_id: &str,
    trials: &BTreeMap<String, &MemoryTrace>,
) -> (bool, bool) {
    let Some(expected) = &personal.action_effect else {
        return (false, false);
    };
    let mut changed = false;
    let mut contradicted = false;
    for (key, trial) in trials {
        if !after_trace(trial, belief_id) || personal.consumed.contains(key) {
            continue;
        }
        let Some(observed) = &trial.personal.action_effect else {
            continue;
        };
        personal.consumed.push(key.clone());
        changed = true;
        if observed.outcome == expected.outcome {
            personal.support_ids.push(trial.id.clone());
        } else {
            personal.counter_ids.push(trial.id.clone());
            contradicted = true;
        }
    }
    (changed, contradicted)
}
