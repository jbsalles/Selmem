//! Learn limits and priorities from retained, attested executions.
use super::action_effect::{observed_effect, still_accessible};
use super::*;

fn contrast(a: &[ContextFacet], b: &[ContextFacet]) -> Option<usize> {
    if a.len() != b.len() {
        return None;
    }
    let mut changed = None;
    for (i, (a, b)) in a.iter().zip(b).enumerate() {
        if a.dimension != b.dimension {
            return None;
        }
        if a.value != b.value {
            if changed.is_some() || matches!(a.dimension.as_str(), "goal" | "need") {
                return None;
            }
            changed = Some(i);
        }
    }
    changed
}

fn boundary(
    usual: &MemoryTrace,
    trial: &MemoryTrace,
    profile: Option<&EntityProfile>,
) -> Option<usize> {
    let expected = usual.personal.action_effect.as_ref()?;
    let observed = observed_effect(trial)?;
    if usual.personal.context != trial.personal.context
        || expected.action != observed.action
        || expected.outcome == observed.outcome
        || !still_accessible(trial, profile)
    {
        return None;
    }
    contrast(&usual.personal.scope_facets, &trial.personal.scope_facets)
}

type ChoiceKey<'a> = (&'a str, &'a [ContextFacet], [&'a str; 2]);

fn choice_key<'a>(trace: &'a MemoryTrace, benefit: &'a str, cost: &'a str) -> ChoiceKey<'a> {
    let mut pair = [benefit, cost];
    pair.sort_unstable();
    (&trace.personal.context, &trace.personal.scope_facets, pair)
}

#[derive(Default)]
struct Choices<'a> {
    accepted: [Vec<&'a MemoryTrace>; 2],
    rejected: [Vec<&'a MemoryTrace>; 2],
    roots: BTreeSet<String>,
}

impl<'a> Choices<'a> {
    fn add(&mut self, trace: &'a MemoryTrace, choice: &ActionChoice, pair: [&str; 2]) {
        if self.roots.insert(root(trace)) {
            let side = usize::from(choice.benefit != pair[0]);
            if choice.accepted {
                self.accepted[side].push(trace);
            } else {
                self.rejected[side].push(trace);
            }
        }
    }

    fn counters(&self, side: usize) -> impl Iterator<Item = &'a MemoryTrace> + '_ {
        self.rejected[side]
            .iter()
            .chain(&self.accepted[1 - side])
            .copied()
    }

    fn winner(&self) -> Option<usize> {
        (0..2).find(|&side| {
            self.accepted[side].len() >= 2
                && self.accepted[side].len() > self.counters(side).count()
        })
    }
}

fn observed_choice<'a>(
    trace: &'a MemoryTrace,
    profile: Option<&EntityProfile>,
) -> Option<&'a ActionChoice> {
    let ActionLearning::Choice(choice) = &trace.personal.action_learning else {
        return None;
    };
    let effect = observed_effect(trace)?;
    (still_accessible(trace, profile) && choice.valid(effect)).then_some(choice)
}

/// Evaluate an independently observed trade-off against the earlier preference
/// in the same scope. Contested preferences can still flag contrary evidence
/// for retention while absent from response generation.
pub(crate) fn appraise_choice(
    store: &MemoryStore,
    profile: &EntityProfile,
    observation: &SelfMemory,
    appraisal: &mut Appraisal,
) {
    let ActionLearning::Choice(choice) = &observation.action_learning else {
        return;
    };
    if !store.self_policy.selection
        || observation.evidence != SelfEvidence::Observation
        || observation.role != SelfRole::Episode
    {
        return;
    }
    let mut priors: Vec<_> = store
        .propositions()
        .filter(|trace| {
            trace.source == "self-consolidation"
                && trace.personal.role == SelfRole::Belief
                && !trace.personal.retired
                && available(trace)
                && still_accessible(trace, Some(profile))
                && trace.personal.context == observation.context
                && trace.personal.scope_facets == observation.scope_facets
        })
        .collect();
    priors.sort_unstable_by(|a, b| a.id.cmp(&b.id));
    for prior in priors {
        let ActionLearning::Preference { benefit, cost } = &prior.personal.action_learning else {
            continue;
        };
        let follows = choice.benefit == *benefit && choice.cost == *cost;
        let opposes = choice.benefit == *cost && choice.cost == *benefit;
        if !(follows || (opposes && choice.accepted)) {
            continue;
        }
        let live_roots: BTreeSet<_> = prior
            .personal
            .support_ids
            .iter()
            .filter_map(|id| store.traces.get(id))
            .filter(|t| observed_choice(t, Some(profile)).is_some())
            .map(root)
            .collect();
        if live_roots.len() < 2 {
            continue;
        }
        appraisal.prior_ids.push(prior.id.clone());
        if follows && choice.accepted {
            appraisal.supports.push(prior.id.clone());
            appraisal.continuity = appraisal.continuity.max(prior.personal.importance);
        } else {
            appraisal.contradicts.push(prior.id.clone());
            appraisal.revision = appraisal.revision.max(0.8);
        }
    }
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
) {
    let mut trials = BTreeMap::<_, Vec<_>>::new();
    let mut choices = BTreeMap::<_, Choices<'_>>::new();
    let mut episodes: Vec<_> = episodes.iter().collect();
    episodes.sort_unstable_by(|a, b| a.id.cmp(&b.id));
    for trial in episodes {
        if let Some(effect) = observed_effect(trial).filter(|_| still_accessible(trial, profile)) {
            trials
                .entry((trial.personal.context.as_str(), effect.action.as_str()))
                .or_default()
                .push(trial);
        }
        if let Some(choice) = observed_choice(trial, profile) {
            let key = choice_key(trial, &choice.benefit, &choice.cost);
            choices.entry(key).or_default().add(trial, choice, key.2);
        }
    }
    let mut boundaries = Vec::new();
    let mut preferences = BTreeMap::new();
    for trace in consolidation::selected_props(store, selected) {
        if let ActionLearning::Preference { benefit, cost } = &trace.personal.action_learning {
            preferences
                .entry(choice_key(trace, benefit, cost))
                .and_modify(|id: &mut String| {
                    if trace.id < *id {
                        *id = trace.id.clone();
                    }
                })
                .or_insert_with(|| trace.id.clone());
        }
        let Some(effect) = &trace.personal.action_effect else {
            continue;
        };
        if trace.personal.role != SelfRole::Belief || !available(trace) || trace.personal.retired {
            continue;
        }
        let mut ids = Vec::new();
        if let Some(candidates) =
            trials.get(&(trace.personal.context.as_str(), effect.action.as_str()))
        {
            if action_effect::readout(store, trace, profile).is_some() {
                let roots: BTreeSet<_> = trace
                    .personal
                    .support_ids
                    .iter()
                    .filter_map(|id| store.traces.get(id))
                    .map(root)
                    .collect();
                ids.extend(
                    candidates
                        .iter()
                        .filter(|trial| {
                            boundary(trace, trial, profile).is_some()
                                && !roots.contains(&root(trial))
                        })
                        .map(|trial| trial.id.clone()),
                );
            }
        }
        boundaries.push((trace.id.clone(), ids));
    }
    let preferences: BTreeMap<_, _> = choices
        .into_iter()
        .map(|(key, group)| {
            let existing = preferences.get(&key).cloned();
            (key, (group, existing))
        })
        .collect();
    for (id, ids) in boundaries {
        let trace = store.traces.get_mut(&id).unwrap();
        trace.personal.action_learning = if ids.is_empty() {
            ActionLearning::None
        } else {
            ActionLearning::Boundaries(ids)
        };
    }
    for ((context, facets, pair), (group, existing)) in preferences {
        let Some(side) = group.winner() else {
            if let Some(trace) = existing.and_then(|id| store.traces.get_mut(&id)) {
                trace.personal.foundations_missing = true;
            }
            continue;
        };
        let support = &group.accepted[side];
        let (benefit, cost) = (pair[side], pair[1 - side]);
        let statement = format!(
            "In comparable conditions, give {} some priority over {}. Reconsider the trade-off as results change.",
            benefit.replace('_', " "), cost.replace('_', " ")
        );
        let personal = SelfMemory {
            role: SelfRole::Belief,
            evidence: SelfEvidence::Interpretation,
            context: context.into(),
            scope_facets: facets.to_vec(),
            importance: importance(support),
            certainty: certainty(support.len(), group.counters(side).count()),
            support_ids: support.iter().map(|t| t.id.clone()).collect(),
            counter_ids: group.counters(side).map(|t| t.id.clone()).collect(),
            action_learning: ActionLearning::Preference {
                benefit: benefit.into(),
                cost: cost.into(),
            },
            ..SelfMemory::default()
        };
        if let Some(id) = existing {
            let trace = store.traces.get_mut(&id).unwrap();
            if trace.suppressed || trace.personal == personal {
                continue;
            }
            let fresh_support = personal
                .support_ids
                .iter()
                .any(|id| !trace.personal.support_ids.contains(id));
            trace.personal = personal;
            trace.confidence = trace.personal.certainty;
            if trace.gist != statement {
                let before = std::mem::replace(&mut trace.gist, statement);
                trace.core = trace.gist.clone();
                trace.embedding = embedder.embed(&trace.gist);
                trace.semantic.claim = trace.gist.clone();
                trace.interpretation.statement = trace.gist.clone();
                trace.record_operation(MemoryOperation {
                    kind: "revise-preference".into(),
                    at: now_secs(),
                    source_trace_ids: trace.personal.support_ids.clone(),
                    source_axiom_ids: Vec::new(),
                    source_center: None,
                    before,
                    after: trace.gist.clone(),
                    confidence: trace.confidence,
                    origin: EvidenceOrigin::Reconstruction,
                });
            }
            trace.semantic.confidence = trace.confidence;
            trace.interpretation.confidence = trace.confidence;
            if fresh_support {
                trace.last_recalled_at = Some(now_secs());
                trace.access = 1.0;
                if trace.status == TraceStatus::Latent {
                    trace.status = TraceStatus::Cold;
                }
            }
        } else {
            store.add_trace(consolidation::belief_trace(
                support[0], statement, personal, embedder,
            ));
        }
    }
}

fn importance(support: &[&MemoryTrace]) -> f32 {
    support.iter().map(|t| t.self_relevance).fold(0.0, f32::max)
}

fn certainty(supports: usize, counters: usize) -> f32 {
    (0.35 + 0.15 * (supports.saturating_sub(counters).saturating_sub(2)) as f32).min(0.95)
}

pub(super) fn preference_readout(
    store: &MemoryStore,
    trace: &MemoryTrace,
    profile: Option<&EntityProfile>,
) -> Option<BeliefReadout> {
    let ActionLearning::Preference { benefit, cost } = &trace.personal.action_learning else {
        return None;
    };
    if trace.source != "self-consolidation"
        || !available(trace)
        || trace.personal.retired
        || trace.personal.foundations_missing
        || !still_accessible(trace, profile)
    {
        return None;
    }
    let key = choice_key(trace, benefit, cost);
    let side = usize::from(benefit != key.2[0]);
    let mut trials: Vec<_> = store
        .traces
        .values()
        .filter_map(|trial| {
            let choice = observed_choice(trial, profile)?;
            (choice_key(trial, &choice.benefit, &choice.cost) == key).then_some((trial, choice))
        })
        .collect();
    trials.sort_unstable_by(|(a, _), (b, _)| a.id.cmp(&b.id));
    let mut observation = Choices::default();
    for (trial, choice) in trials {
        observation.add(trial, choice, key.2);
    }
    let counterexamples = observation.counters(side).count();
    let recorded: BTreeSet<_> = trace
        .personal
        .support_ids
        .iter()
        .map(String::as_str)
        .collect();
    let support: Vec<_> = observation.accepted[side]
        .iter()
        .copied()
        .filter(|trial| recorded.contains(trial.id.as_str()))
        .collect();
    (support.len() >= 2 && support.len() > counterexamples).then(|| BeliefReadout {
        certainty: certainty(support.len(), counterexamples),
        importance: importance(&support),
        foundations_missing: false,
        counterexamples,
        support_trace_ids: support.iter().map(|t| t.id.clone()).collect(),
    })
}

/// A creative use may be driven by a shared functional need across domains.
/// The application and conditions of both trials remain part of the readout.
#[derive(Default)]
pub(crate) struct PracticeRecall {
    pub boundaries: BTreeMap<String, String>,
    pub preferences: BTreeSet<String>,
    pub functional_matches: BTreeSet<String>,
}

pub(crate) fn recall(
    store: &MemoryStore,
    profile: &EntityProfile,
    query: &str,
    context: Option<&str>,
    facets: &[ContextFacet],
    transfer_goal: Option<&str>,
    evidence: &BTreeMap<String, TransferEvidence>,
) -> PracticeRecall {
    let mut result = PracticeRecall::default();
    for belief in store
        .propositions()
        .filter(|t| t.personal.role == SelfRole::Belief && available(t) && !t.personal.retired)
    {
        let personal = &belief.personal;
        let shared_need = shared_need(&personal.scope_facets, facets);
        let structural = shared_need && transfer_goal.is_none();
        if matches!(personal.action_learning, ActionLearning::Preference { .. }) {
            if personal.scope_facets.iter().all(|f| facets.contains(f))
                && (shared_need || context_matches(&personal.context, query, context))
            {
                if let Some(evidence) = preference_readout(store, belief, Some(profile)) {
                    if structural {
                        result
                            .functional_matches
                            .extend(evidence.support_trace_ids.iter().cloned());
                    }
                    result.preferences.extend(evidence.support_trace_ids);
                }
            }
            continue;
        }
        if personal.action_effect.is_none() {
            continue;
        }
        let witness = if let ActionLearning::Boundaries(ids) = &personal.action_learning {
            ids.iter()
                .filter_map(|id| {
                    let witness = store.traces.get(id)?;
                    let i = boundary(belief, witness, Some(profile))?;
                    let opposite = &witness.personal.scope_facets[i];
                    let at_boundary = facets.contains(opposite);
                    let scoped = if at_boundary {
                        &witness.personal.scope_facets
                    } else {
                        &personal.scope_facets
                    };
                    (!facets_conflict(scoped, facets)).then_some((!at_boundary, id))
                })
                .min()
                .map(|(_, id)| id)
        } else {
            None
        };
        for id in &personal.support_ids {
            let Some(trial) = store.traces.get(id) else {
                continue;
            };
            let Some(e) = evidence.get(id) else { continue };
            if !e.acquired
                || e.matching < 2
                || e.matching <= e.trials / 2
                || scope_of(trial) != scope_of(belief)
            {
                continue;
            }
            if structural && !facets_conflict(&personal.scope_facets, facets) {
                result.functional_matches.insert(id.clone());
            }
            if let Some(witness) = witness.filter(|_| {
                structural || crate::recall::intent::effect_fit(trial, query, transfer_goal) > 0.0
            }) {
                result
                    .boundaries
                    .entry(id.clone())
                    .and_modify(|previous| {
                        if witness < previous {
                            previous.clone_from(witness);
                        }
                    })
                    .or_insert_with(|| witness.clone());
            }
        }
    }
    result
}

fn scope_of(trace: &MemoryTrace) -> (&str, &[ContextFacet], Option<&ActionEffect>) {
    (
        &trace.personal.context,
        &trace.personal.scope_facets,
        trace.personal.action_effect.as_ref(),
    )
}

fn shared_need(a: &[ContextFacet], b: &[ContextFacet]) -> bool {
    a.iter().any(|f| f.dimension == "need" && b.contains(f))
}
