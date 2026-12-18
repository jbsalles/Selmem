//! A verified retelling can change the emphasis of a recalled experience.
use crate::core::model::{
    now_secs, EvidenceOrigin, InterpretationStamp, MemoryOperation, MemoryTrace,
};
use crate::core::self_model::{available, SelfEvidence, SelfRole};
use crate::encode::scoring::{access_value, token_set};
use crate::{ContextFacet, EncodeInput, EntityProfile, MemoryStore};

pub(crate) const KIND: &str = "consolidated-interpretation";

fn source_is_live(trace: &MemoryTrace) -> bool {
    available(trace)
        && trace.personal.role == SelfRole::Episode
        && trace.personal.evidence == SelfEvidence::Observation
        && trace.has_observed_excerpt()
        && super::super::intent::evidence(trace) == Some(trace.core.as_str())
}

pub(crate) fn reading(trace: &MemoryTrace) -> Option<&InterpretationStamp> {
    if !source_is_live(trace) {
        return None;
    }
    let op = trace
        .operations
        .iter()
        .rev()
        .find(|op| matches!(op.kind.as_str(), KIND | "reinterpret"))?;
    (op.kind == KIND
        && op.origin == EvidenceOrigin::Reconstruction
        && op.after == trace.interpretation.statement
        && op.source_trace_ids == [trace.id.as_str()])
    .then_some(&trace.interpretation)
}

/// Record a selective emphasis only after the retelling has passed the same
/// check as the stored gist. Keep attributable facts in the episode.
pub(crate) fn record(trace: &mut MemoryTrace, retelling: &str) -> bool {
    if !source_is_live(trace)
        || trace.operations.iter().any(|op| op.kind == "reinterpret")
        || retelling.chars().count() > 280
        || retelling
            .chars()
            .any(|c| c.is_control() && !c.is_whitespace())
    {
        return false;
    }
    let original = token_set(&trace.core);
    let focus = token_set(retelling);
    // A substantive emphasis drops some of the source details. Require
    // shared content and exclude changes that only alter formatting or case.
    let retained = focus
        .iter()
        .filter(|word| original.binary_search(word).is_ok())
        .count();
    if retained < 3 || original.len().saturating_sub(retained) < 2 {
        return false;
    }
    let focus = retelling.split_whitespace().collect::<Vec<_>>().join(" ");
    if focus.split_whitespace().count() > 44
        || reading(trace).is_some_and(|prior| prior.statement.eq_ignore_ascii_case(&focus))
    {
        return false;
    }
    let before = std::mem::replace(&mut trace.interpretation.statement, focus.clone());
    // This is a potential analogy, with only one source observation.
    trace.interpretation.confidence = trace.semantic.confidence.min(0.55);
    trace.record_operation(MemoryOperation {
        kind: KIND.into(),
        at: now_secs(),
        source_trace_ids: vec![trace.id.clone()],
        source_axiom_ids: Vec::new(),
        source_center: None,
        before,
        after: focus,
        confidence: trace.interpretation.confidence,
        origin: EvidenceOrigin::Reconstruction,
    });
    true
}

pub(crate) fn applies(trace: &MemoryTrace, facets: &[ContextFacet]) -> bool {
    trace.personal.scope_facets.iter().all(|required| {
        facets.iter().any(|observed| {
            required.dimension.eq_ignore_ascii_case(&observed.dimension)
                && required.value.eq_ignore_ascii_case(&observed.value)
        })
    })
}

/// The remembered emphasis can make a later related observation more salient.
/// The bounded bonus has no effect on provenance or corroboration counts.
pub(crate) fn cue_for_observation<'a>(
    store: &'a MemoryStore,
    profile: &EntityProfile,
    input: &EncodeInput<'_>,
) -> Option<&'a MemoryTrace> {
    if !store.self_policy.selection
        || input.personal.evidence != SelfEvidence::Observation
        || input.personal.role != SelfRole::Episode
        || input.channel != crate::Channel::Selfhood
        || input.paint_from.is_some()
    {
        return None;
    }
    let schema = input.schema.as_deref()?;
    store
        .traces
        .values()
        .filter(|t| t.schema.as_deref() == Some(schema))
        .filter(|t| applies(t, &input.personal.scope_facets))
        .filter_map(|t| {
            let stamp = reading(t)?;
            let (hits, total) =
                super::super::retrieve::topic_overlap(input.event, &stamp.statement);
            let access = access_value(t, profile);
            (hits >= 2 && access > 0.05)
                .then(|| (t, stamp.confidence * access * hits as f32 / total as f32))
        })
        .max_by(|(a, x), (b, y)| x.total_cmp(y).then_with(|| b.id.cmp(&a.id)))
        .map(|(trace, _)| trace)
}
