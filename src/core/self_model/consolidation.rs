//! Qualified belief consolidation; kept separate from scope recognition.
use super::*;
pub fn consolidate(store: &mut MemoryStore, narrator: &dyn Narrator, embedder: &dyn Embedder) {
    consolidate_with_scorer(store, narrator, embedder, &crate::recall::NullScorer)
}
pub fn consolidate_with_scorer(
    store: &mut MemoryStore,
    narrator: &dyn Narrator,
    embedder: &dyn Embedder,
    scorer: &dyn PropositionScorer,
) {
    consolidate_at(store, narrator, embedder, scorer, None);
}

pub(crate) fn consolidate_at(
    store: &mut MemoryStore,
    narrator: &dyn Narrator,
    embedder: &dyn Embedder,
    scorer: &dyn PropositionScorer,
    profile: Option<&EntityProfile>,
) {
    store.self_consolidation_audit.clear();
    if !store.self_policy.consolidation {
        return;
    }
    let episodes: Vec<_> = store
        .active_ids()
        .into_iter()
        .filter_map(|id| store.traces.get(&id))
        .filter(|t| eligible_episode(t))
        .cloned()
        .collect();
    let scope_enabled = store.contextual_scope.enabled;
    let propositions: Vec<_> = store
        .propositions()
        .filter(|t| scope_enabled || t.personal.scope_parent.is_none())
        .map(|t| t.id.clone())
        .collect();
    for id in propositions {
        revise_proposition(store, &id, &episodes);
    }
    action_effect::consolidate(store, &episodes, embedder, profile);
    practice::consolidate(store, &episodes, embedder, profile);
    differentiate(store, &episodes, embedder, scorer);
    let mut groups: BTreeMap<String, Vec<&MemoryTrace>> = BTreeMap::new();
    for e in &episodes {
        if e.personal.action_effect.is_some()
            || e.attribution != Attribution::Internal
            || e.stake_kind != StakeKind::Decision
            || e.bearer != Bearer::Self_
        {
            continue;
        }
        if let Some(s) = e.schema.as_ref().filter(|s| !s.is_empty()) {
            groups.entry(s.clone()).or_default().push(e);
        }
    }
    for (context, group) in groups.into_iter().take(128) {
        bootstrap_group(store, context, group, narrator, embedder, scorer, None);
    }
}

pub(super) fn selected_props<'a>(
    store: &'a MemoryStore,
    ids: Option<&'a [String]>,
) -> Box<dyn Iterator<Item = &'a MemoryTrace> + 'a> {
    match ids {
        Some(ids) => Box::new(
            ids.iter()
                .filter_map(move |id| store.traces.get(id))
                .filter(|t| t.personal.role != SelfRole::Episode),
        ),
        None => Box::new(store.propositions()),
    }
}

pub(super) fn eligible_episode(t: &MemoryTrace) -> bool {
    available(t)
        && t.personal.role == SelfRole::Episode
        && t.personal.evidence == SelfEvidence::Observation
        && t.reality.verifiable
        && t.source != "talk"
        && t.source != "self-consolidation"
        && !t
            .drifts
            .iter()
            .any(|d| matches!(d.kind, DriftKind::Merge | DriftKind::Confabulate))
}

pub(super) fn revise_proposition(store: &mut MemoryStore, id: &str, episodes: &[MemoryTrace]) {
    let scope_enabled = store.contextual_scope.enabled;
    let missing = match store.traces.get(id) {
        Some(t) => t
            .personal
            .support_ids
            .iter()
            .any(|id| !store.traces.get(id).is_some_and(available)),
        None => return,
    };
    let Some(t) = store.traces.get_mut(id) else {
        return;
    };
    let p = &mut t.personal;
    if p.action_effect.is_some() || p.action_learning != ActionLearning::None {
        return;
    }
    if missing && !p.foundations_missing {
        p.certainty = (p.certainty - 0.1).max(0.0);
    }
    p.foundations_missing = missing;
    if t.suppressed || p.retired {
        return;
    }
    let mut delta = 0.0f32;
    for e in episodes {
        let a = &e.personal.appraisal;
        let support = a.supports.contains(&t.id);
        let counter = a.contradicts.contains(&t.id);
        if !support && !counter {
            continue;
        }
        let key = root(e);
        if p.consumed.contains(&key) {
            continue;
        }
        p.consumed.push(key);
        let weight = 0.15 * e.semantic.confidence.clamp(0.0, 1.0);
        if counter {
            p.counter_ids.push(e.id.clone());
            delta -= weight;
        } else {
            p.support_ids.push(e.id.clone());
            delta += weight;
        }
    }
    if p.role == SelfRole::Belief {
        p.certainty = (p.certainty + delta.clamp(-0.15, 0.15)).clamp(0.0, 0.95);
        // While the experimental contextual loop is operating, preserve
        // unresolved self-beliefs so recovery can actually happen.
        let unresolved = scope_enabled
            && (p.scope_parent.is_some() || (p.support_ids.len() >= 2 && p.counter_ids.len() >= 2));
        if p.certainty <= 0.05 && !p.counter_ids.is_empty() && !unresolved {
            p.retired = true;
        }
    }
    t.confidence = p.certainty;
}

pub(super) fn bootstrap_group(
    store: &mut MemoryStore,
    context: String,
    mut group: Vec<&MemoryTrace>,
    narrator: &dyn Narrator,
    embedder: &dyn Embedder,
    scorer: &dyn PropositionScorer,
    selected: Option<&[String]>,
) {
    // Retiring a belief must not bootstrap it again from the same evidence.
    let used: BTreeSet<_> = selected_props(store, selected)
        .filter(|t| t.personal.retired && t.personal.context == context)
        .flat_map(|t| t.personal.consumed.iter().cloned())
        .collect();
    let mut roots = BTreeSet::new();
    group.retain(|t| {
        let r = root(t);
        !used.contains(&r) && roots.insert(r)
    });
    if group.len() < 2
        || selected_props(store, selected).any(|t| {
            !t.personal.retired
                && t.personal.role != SelfRole::Episode
                && t.personal.action_effect.is_none()
                && t.personal.action_learning == ActionLearning::None
                && t.personal.context == context
        })
    {
        return;
    }
    group.truncate(8);
    let proposal = narrator.distill_self(&group, &context);
    let (statement, expectation) = proposal.clone().unwrap_or_default();
    let mut check = SelfConsolidationAudit {
        context: context.clone(),
        statement: statement.clone(),
        expectation: expectation.clone(),
        source_trace_ids: group.iter().map(|t| t.id.clone()).collect(),
        support_trace_ids: vec![],
        counter_trace_ids: vec![],
        unknown_trace_ids: vec![],
        verdict: PropositionLabel::Unknown,
        reason: "narrator_abstained".into(),
    };
    if proposal.is_none() || statement.trim().is_empty() || expectation.trim().is_empty() {
        store.self_consolidation_audit.push(check);
        return;
    }
    if statement.chars().count() > 800 || expectation.chars().count() > 800 {
        check.reason = "invalid_proposal".into();
        store.self_consolidation_audit.push(check);
        return;
    }
    let baseline = repeated_action_summary(&group, &context);
    let exact = baseline
        .as_ref()
        .is_some_and(|p| p.0 == statement && p.1 == expectation);
    check.verdict = if exact {
        PropositionLabel::Entail
    } else {
        scorer.score_self_model(&statement, &expectation, &group)
    };
    if check.verdict != PropositionLabel::Entail {
        check.reason = "proposal_rejected".into();
        store.self_consolidation_audit.push(check);
        return;
    }
    // A group passing the summary guard does not make every member support.
    // Label each action against the proposed expectation before attribution.
    for e in &group {
        match if exact {
            PropositionLabel::Entail
        } else {
            scorer.score_expectation(&expectation, &e.gist)
        } {
            PropositionLabel::Entail => check.support_trace_ids.push(e.id.clone()),
            PropositionLabel::Contradict => check.counter_trace_ids.push(e.id.clone()),
            PropositionLabel::Unknown => check.unknown_trace_ids.push(e.id.clone()),
        }
    }
    if check.support_trace_ids.len() < 2 {
        check.verdict = PropositionLabel::Unknown;
        check.reason = "insufficient_individual_support".into();
        store.self_consolidation_audit.push(check);
        return;
    }
    check.reason = "accepted".into();
    let support = group
        .iter()
        .filter(|t| check.support_trace_ids.contains(&t.id))
        .copied()
        .collect::<Vec<_>>();
    let consumed = group
        .iter()
        .filter(|t| {
            check.support_trace_ids.contains(&t.id) || check.counter_trace_ids.contains(&t.id)
        })
        .map(|t| root(t))
        .collect();
    let personal = SelfMemory {
        role: SelfRole::Belief,
        evidence: SelfEvidence::Interpretation,
        context,
        expectation,
        importance: support.iter().map(|t| t.self_relevance).fold(0.0, f32::max),
        certainty: 0.35,
        support_ids: check.support_trace_ids.clone(),
        counter_ids: check.counter_trace_ids.clone(),
        consumed,
        ..SelfMemory::default()
    };
    store.self_consolidation_audit.push(check);
    store.add_trace(belief_trace(support[0], statement, personal, embedder));
}

pub(super) fn belief_trace(
    source: &MemoryTrace,
    statement: String,
    personal: SelfMemory,
    embedder: &dyn Embedder,
) -> MemoryTrace {
    let mut trace = source.clone();
    trace.id = new_id("self");
    trace.gist = statement;
    trace.core = trace.gist.clone();
    trace.personal = personal;
    trace.archive_id = None;
    trace.observation_id = None;
    trace.source = "self-consolidation".into();
    trace.reality = RealityAnchor::default();
    trace.operations.clear();
    trace.drifts.clear();
    trace.rehearsals = 0;
    trace.created_at = now_secs();
    trace.last_recalled_at = None;
    trace.last_consolidated_at = Some(now_secs());
    trace.embedding = embedder.embed(&trace.gist);
    trace.semantic.claim = trace.gist.clone();
    trace.semantic.confidence = trace.personal.certainty;
    trace.interpretation.statement = trace.gist.clone();
    trace.interpretation.confidence = trace.personal.certainty;
    trace.confidence = trace.personal.certainty;
    trace.permanence = 0.4;
    trace.anchor = 0.;
    trace
}
