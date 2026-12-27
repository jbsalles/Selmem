//! Salience gate: S, τ, write the lived trace and the sealed archive.

use crate::core::model::{new_id, now_secs, ArchiveRecord, Channel, MemoryTrace, TraceStatus};
use crate::core::profile::EntityProfile;
use crate::core::store::MemoryStore;
use crate::encode::embed::{novelty_emb, Embedder};
use crate::encode::intake::{EncodeDecision, EncodeInput, ObservedExcerpt};
use crate::encode::scoring::{encode_score, novelty};
use crate::encode::split::split_event;

pub fn encode(
    store: &mut MemoryStore,
    profile: &EntityProfile,
    input: EncodeInput<'_>,
    embedder: &dyn Embedder,
) -> EncodeDecision {
    encode_with_parts(store, profile, input, embedder, None)
}

pub fn encode_with_parts(
    store: &mut MemoryStore,
    profile: &EntityProfile,
    mut input: EncodeInput<'_>,
    embedder: &dyn Embedder,
    proposed: Option<&[String]>,
) -> EncodeDecision {
    if let Some(s) = &input.semantics {
        input.valence = s.valence;
        input.arousal = s.arousal;
        input.disgust = s.disgust;
        input.self_relevance = s.self_relevance;
        input.goal_align = s.goal_relevance;
        if input.attribution == crate::core::model::Attribution::None {
            input.attribution = s.attribution;
        }
        input.schema = s.schema.clone();
    }
    encode_with_interpreter(store, profile, input, embedder, proposed, None)
}

pub fn encode_with_interpreter(
    store: &mut MemoryStore,
    profile: &EntityProfile,
    input: EncodeInput<'_>,
    embedder: &dyn Embedder,
    proposed: Option<&[String]>,
    interpreter: Option<&dyn super::semantic::SemanticInterpreter>,
) -> EncodeDecision {
    encode_with_excerpt(store, profile, input, embedder, proposed, interpreter, None)
}

pub(crate) fn encode_with_excerpt(
    store: &mut MemoryStore,
    profile: &EntityProfile,
    mut input: EncodeInput<'_>,
    embedder: &dyn Embedder,
    proposed: Option<&[String]>,
    interpreter: Option<&dyn super::semantic::SemanticInterpreter>,
    observed_excerpt: Option<ObservedExcerpt<'_>>,
) -> EncodeDecision {
    if let Err(reason) = input.personal.validate() {
        return EncodeDecision {
            kept: false,
            score: 0.0,
            reason,
            trace_id: None,
            archive_id: String::new(),
            parts: 0,
            kept_n: 0,
        };
    }
    if input.personal.role != crate::SelfRole::Episode
        && (input.attribution != crate::Attribution::Internal || input.channel != Channel::Selfhood)
    {
        return EncodeDecision {
            kept: false,
            score: 0.0,
            reason: "self propositions require explicit internal attribution and Selfhood".into(),
            trace_id: None,
            archive_id: String::new(),
            parts: 0,
            kept_n: 0,
        };
    }
    if input.personal.appraisal.at == 0
        && input.personal.role == crate::SelfRole::Episode
        && input.channel == Channel::Selfhood
    {
        input.personal.appraisal = crate::core::self_model::appraise_scoped(
            store,
            input.event,
            input.schema.as_deref(),
            &input.personal.scope_facets,
            &crate::recall::NullScorer,
        );
    }
    if input.personal.evidence != crate::SelfEvidence::Observation {
        input.personal.appraisal.opening = false;
    }
    let annotated = input.semantics.is_some() || interpreter.is_some();
    // Resolve once at the boundary. The gate never infers psychological labels.
    if input.semantics.is_none() {
        let backend = interpreter.unwrap_or(&super::semantic::LexicalInterpreter);
        match backend.interpret_event(input.event) {
            Ok(mut s) => {
                if interpreter.is_none() {
                    s.core.polarity = input.valence.clamp(-1.0, 1.0);
                }
                input.semantics = Some(s);
            }
            Err(reason) => {
                return EncodeDecision {
                    kept: false,
                    score: 0.0,
                    reason,
                    trace_id: None,
                    archive_id: String::new(),
                    parts: 0,
                    kept_n: 0,
                }
            }
        }
    }
    if let Some(semantics) = &input.semantics {
        if let Err(reason) = semantics.validate() {
            return EncodeDecision {
                kept: false,
                score: 0.0,
                reason,
                trace_id: None,
                archive_id: String::new(),
                parts: 0,
                kept_n: 0,
            };
        }
    }
    let parts = split_event(input.event, proposed);
    if parts.is_empty() {
        return EncodeDecision {
            kept: false,
            score: 0.0,
            reason: "empty".into(),
            trace_id: None,
            archive_id: String::new(),
            parts: 0,
            kept_n: 0,
        };
    }
    if store.embedding_space.as_deref() != Some(embedder.space_id().as_str()) {
        store.reindex(embedder);
    }
    if parts.len() > 1
        && (observed_excerpt.is_some() || input.personal.role != crate::SelfRole::Episode)
    {
        return EncodeDecision {
            kept: false,
            score: 0.0,
            reason: "observed excerpts and self propositions must be atomic".into(),
            trace_id: None,
            archive_id: String::new(),
            parts: parts.len(),
            kept_n: 0,
        };
    }
    if parts.len() == 1 {
        return encode_one(store, profile, input, embedder, None, observed_excerpt);
    }

    // Interpret and validate all slices before writing anything. Never silently
    // replace a selected learned backend with English lexical inference.
    let lexical = super::semantic::LexicalInterpreter;
    let backend = interpreter.unwrap_or(&lexical);
    if annotated && interpreter.is_none() && input.part_semantics.is_none() {
        return EncodeDecision {
            kept: false,
            score: 0.0,
            reason: "multipart annotations require a per-slice semantic interpreter".into(),
            trace_id: None,
            archive_id: String::new(),
            parts: parts.len(),
            kept_n: 0,
        };
    }
    let annotations = if let Some(annotations) = input.part_semantics.take() {
        if annotations.len() != parts.len() || annotations.iter().any(|s| s.validate().is_err()) {
            return EncodeDecision {
                kept: false,
                score: 0.0,
                reason: "invalid per-slice annotations".into(),
                trace_id: None,
                archive_id: String::new(),
                parts: parts.len(),
                kept_n: 0,
            };
        }
        annotations
    } else {
        let mut annotations = Vec::new();
        for part in &parts {
            match backend.interpret_event(part).and_then(|s| {
                s.validate()?;
                Ok(s)
            }) {
                Ok(s) => annotations.push(s),
                Err(reason) => {
                    return EncodeDecision {
                        kept: false,
                        score: 0.0,
                        reason: format!("semantic interpretation failed: {reason}"),
                        trace_id: None,
                        archive_id: String::new(),
                        parts: parts.len(),
                        kept_n: 0,
                    }
                }
            }
        }
        annotations
    };

    // Novelty is against the book as it stood before this paste. Sibling
    // slices of the same document must not knock each other under τ.
    let prior_emb: Vec<Vec<f32>> = store
        .traces
        .values()
        .filter(|t| !t.suppressed && !t.embedding.is_empty())
        .map(|t| t.embedding.clone())
        .collect();
    let prior_gists: Vec<String> = store
        .traces
        .values()
        .filter(|t| !t.suppressed)
        .map(|t| t.gist.clone())
        .collect();

    let mut kept_ids = Vec::new();
    let mut first_archive = String::new();
    let mut best = 0.0_f32;
    let mut last_reason = String::new();
    for (index, (part, semantics)) in parts.iter().zip(annotations).enumerate() {
        let mut slice = EncodeInput::new(part);
        slice.semantics = Some(semantics.clone());
        slice.personal = input.personal.clone();
        // Whole-event evidence cannot be assigned to an arbitrary fragment.
        slice.personal.appraisal.supports.clear();
        slice.personal.appraisal.contradicts.clear();
        if index > 0 {
            slice.personal.appraisal.opening = false;
        }
        slice.source = input.source;
        slice.observation_id = input.observation_id;
        slice.valence = input.valence;
        slice.arousal = input.arousal;
        slice.disgust = input.disgust;
        slice.self_relevance = input.self_relevance;
        slice.self_congruence = input.self_congruence;
        slice.attribution = input.attribution;
        slice.utility = input.utility;
        slice.goal_align = input.goal_align;
        slice.schema = input.schema.clone();
        slice.channel = input.channel;
        slice.permanence = input.permanence;
        slice.paint_from = input.paint_from.clone();
        // Every fragment has its own affect, including the lexical baseline.
        // Caller attribution and relevance still describe this observation.
        {
            slice.valence = semantics.valence;
            slice.arousal = semantics.arousal;
            slice.disgust = semantics.disgust;
            if annotated {
                slice.self_relevance = semantics.self_relevance;
                slice.goal_align = semantics.goal_relevance;
                if slice.attribution == crate::core::model::Attribution::None {
                    slice.attribution = semantics.attribution;
                }
            }
            slice.schema = semantics.schema;
        }
        let d = encode_one(
            store,
            profile,
            slice,
            embedder,
            Some((&prior_emb, &prior_gists)),
            None,
        );
        best = best.max(d.score);
        last_reason = d.reason;
        if d.kept {
            if first_archive.is_empty() {
                first_archive = d.archive_id;
            }
            if let Some(id) = d.trace_id {
                kept_ids.push(id);
            }
        }
    }
    if store.keep_source_passages && !input.channel.verbatim() {
        if let Some(trace) = kept_ids.first().and_then(|id| store.traces.get_mut(id)) {
            // Preserve a scoped rule even when the gate splits its clauses.
            trace.reality.passages =
                crate::core::source_passages::SourcePassages::from_event(input.event);
        }
    }
    EncodeDecision {
        kept: !kept_ids.is_empty(),
        score: best,
        reason: if kept_ids.is_empty() {
            last_reason
        } else {
            format!("encoded {}/{} parts", kept_ids.len(), parts.len())
        },
        trace_id: kept_ids.first().cloned(),
        archive_id: first_archive,
        parts: parts.len(),
        kept_n: kept_ids.len(),
    }
}

fn encode_one(
    store: &mut MemoryStore,
    profile: &EntityProfile,
    input: EncodeInput<'_>,
    embedder: &dyn Embedder,
    novelty_vs: Option<(&Vec<Vec<f32>>, &Vec<String>)>,
    observation: Option<ObservedExcerpt<'_>>,
) -> EncodeDecision {
    let host_action = observation.is_some_and(|passage| passage.host_action);
    let observed_excerpt = observation.map(|passage| passage.text);
    let embedded = embedder.embed_result(input.event);
    let learned = embedder.semantic_similarity()
        && matches!(
            &embedded,
            crate::encode::embed::EmbeddingResult::External(_)
        );
    let embedding = match embedded {
        crate::encode::embed::EmbeddingResult::External(v)
        | crate::encode::embed::EmbeddingResult::Fallback(v) => v,
    };
    let lexical = !learned || embedding.is_empty();
    let nov = if lexical {
        if store.replay_similarity.is_some() {
            if let Some((_, gists)) = novelty_vs {
                store
                    .replay_similarity
                    .as_mut()
                    .unwrap()
                    .novelty(input.event, gists)
            } else {
                let gists: Vec<_> = store
                    .traces
                    .values()
                    .filter(|t| !t.suppressed)
                    .map(|t| t.gist.clone())
                    .collect();
                store
                    .replay_similarity
                    .as_mut()
                    .unwrap()
                    .novelty(input.event, &gists)
            }
        } else if let Some((_, gists)) = novelty_vs {
            novelty(input.event, gists)
        } else if store.scalability.candidates_per_lane > 0 {
            store.indexed_novelty(input.event)
        } else {
            crate::encode::scoring::novelty_iter(
                input.event,
                store
                    .traces
                    .values()
                    .filter(|t| !t.suppressed)
                    .map(|t| t.gist.as_str()),
            )
        }
    } else if let Some((existing, gists)) = novelty_vs {
        if existing.is_empty() {
            novelty(input.event, gists)
        } else {
            novelty_emb(&embedding, existing)
        }
    } else {
        // Preserve the exact gate: approximate nearest-neighbor recall must
        // not create a false novelty signal. No allocation of the whole book.
        let mut found = false;
        let mut nearest = 0.0_f32;
        for trace in store
            .traces
            .values()
            .filter(|t| !t.suppressed && !t.embedding.is_empty())
        {
            found = true;
            nearest = nearest.max(crate::encode::embed::cosine(&embedding, &trace.embedding));
        }
        if found {
            (1.0 - nearest).clamp(0.0, 1.0)
        } else {
            crate::encode::scoring::novelty_iter(
                input.event,
                store
                    .traces
                    .values()
                    .filter(|t| !t.suppressed)
                    .map(|t| t.gist.as_str()),
            )
        }
    };
    let mut score = encode_score(
        profile,
        input.arousal,
        nov,
        input.self_relevance,
        input.utility,
        input.goal_align,
        1.0 - nov,
    );
    if input.self_congruence > 0.5 {
        score += profile.w_self * 0.30 * (input.self_congruence - 0.5);
    }

    let a = &input.personal.appraisal;
    if store.self_policy.selection && input.channel == Channel::Selfhood {
        score += 0.25 * a.continuity.max(a.revision);
    }
    let personal_admission = store.self_policy.selection
        && input.channel == Channel::Selfhood
        && (a.revision >= 0.8
            || a.continuity >= 0.8
            || a.opening
            || (observed_excerpt.is_some()
                && input.attribution == crate::Attribution::Internal
                && input.personal.evidence == crate::SelfEvidence::Observation
                && crate::core::self_model::contradicts_effect(store, &input.personal, profile)));
    let mut threshold = profile.encode_threshold;
    if input.channel.verbatim() {
        threshold *= 0.6;
    }
    if input.channel == Channel::Log {
        threshold = 0.0;
    }
    if input.permanence >= 0.8 {
        threshold = threshold.min(0.2);
    }

    // Independent witnessed trials can use nearly identical wording. The
    // verified host path retains each trial for ordinary subsequent aging.
    if !host_action
        && !personal_admission
        && score < threshold
        && input.permanence < 0.8
        && !input.channel.verbatim()
    {
        return EncodeDecision {
            kept: false,
            score,
            reason: format!("below threshold ({score:.2} < {threshold:.2})"),
            trace_id: None,
            archive_id: String::new(),
            parts: 1,
            kept_n: 0,
        };
    }

    let archive = ArchiveRecord {
        id: new_id("ar"),
        verbatim: input.event.to_string(),
        source: input.source.to_string(),
        created_at: now_secs(),
        released_from: None,
        released_at: None,
        core: String::new(),
    };
    let archive_id = store.add_archive(archive);

    let dated_core = if input.channel.verbatim() || input.personal.role != crate::SelfRole::Episode
    {
        None
    } else if let Some(excerpt) = observed_excerpt {
        super::calendar::has_dated_claim(excerpt).then(|| excerpt.to_owned())
    } else {
        super::calendar::extract(input.event)
    };
    let keep_dated_core = dated_core.is_some();
    let mut trace = MemoryTrace {
        personal: input.personal,
        id: new_id("tr"),
        gist: if input.channel == Channel::Log {
            let mut g = input.event.trim().to_string();
            if g.chars().count() > 480 {
                g = g.chars().take(480).collect();
            }
            g
        } else {
            compress(input.event, 28)
        },
        core: if input.channel == Channel::Log {
            compress(input.event, 24)
        } else {
            dated_core.unwrap_or_else(|| super::core::extractive_core(input.event))
        },
        cues: input.cues.unwrap_or_else(|| default_cues(input.event)),
        valence: input.valence,
        arousal: input.arousal,
        disgust: input.disgust,
        self_relevance: input.self_relevance,
        self_congruence: input.self_congruence,
        attribution: input.attribution,
        schema: input.schema,
        channel: input.channel,
        archive_id: Some(archive_id.clone()),
        created_at: now_secs(),
        last_recalled_at: None,
        last_consolidated_at: None,
        fidelity: 1.0,
        permanence: input.permanence,
        rehearsals: 0,
        access: 1.0,
        confidence: 1.0,
        suppressed: false,
        status: TraceStatus::Active,
        drifts: Vec::new(),
        salience_at_encode: score,
        embedding,
        anchor: crate::dream::singularite::seed_anchor(
            input.valence,
            input.arousal,
            input.disgust,
            input.permanence,
            input.self_relevance,
        ),
        detach_strikes: 0,
        observation_id: Some(input.observation_id.unwrap_or(&archive_id).to_string()),
        source: input.source.to_string(),
        interpretation: crate::core::model::InterpretationStamp {
            statement: String::new(),
            valence: input.valence,
            confidence: 1.0,
        },
        operations: Vec::new(),
        semantic: crate::core::model::SemanticCore::default(),
        reality: crate::core::model::RealityAnchor::default(),
        stake_kind: crate::core::model::StakeKind::None,
        bearer: crate::core::model::Bearer::World,
        loss_kind: crate::core::model::LossKind::None,
        stake_mark: String::new(),
        absence: None,
    };
    if let Some(semantics) = input.semantics {
        trace.semantic = semantics.core;
        if !keep_dated_core {
            if let Some(claim) = super::core::accept_core(&trace.semantic.claim, input.event) {
                trace.core = claim;
            }
        }
        trace.semantic.claim = trace.core.clone();
        trace.stake_kind = semantics.stake_kind;
        trace.bearer = semantics.bearer;
        trace.loss_kind = semantics.loss_kind;
        trace.stake_mark = semantics.stake_mark;
        trace.absence = semantics.absence;
    }
    // Quoted observations start with the same retained facts in core and gist.
    if let Some(excerpt) = observed_excerpt {
        trace.core = excerpt.to_owned();
        trace.gist = trace.core.clone();
        trace.semantic.claim = trace.core.clone();
    } else if !trace.channel.verbatim() && super::core::reported_speech(input.event).is_some() {
        trace.gist = trace.core.clone();
    }
    trace.interpretation.statement = trace.gist.clone();
    trace.reality = crate::core::model::RealityAnchor {
        observation_id: trace.observation_id.clone(),
        claim: trace.core.clone(),
        verifiable: true,
        passages: if store.keep_source_passages
            && novelty_vs.is_none()
            && trace.personal.role == crate::SelfRole::Episode
            && !trace.channel.verbatim()
        {
            crate::core::source_passages::SourcePassages::from_event(
                observed_excerpt.unwrap_or(input.event),
            )
        } else {
            Default::default()
        },
    };
    trace.record_operation(crate::core::model::MemoryOperation {
        kind: "encode".into(),
        at: trace.created_at,
        source_trace_ids: Vec::new(),
        source_axiom_ids: Vec::new(),
        source_center: None,
        before: String::new(),
        after: if let Some(src) = input.paint_from.as_deref() {
            format!("paint:{src}")
        } else {
            trace.gist.clone()
        },
        confidence: 1.0,
        origin: crate::core::model::EvidenceOrigin::Event,
    });
    if observed_excerpt.is_some() {
        trace.record_operation(crate::core::model::MemoryOperation {
            kind: crate::core::model::OBSERVED_EXCERPT_OPERATION.into(),
            at: trace.created_at,
            source_trace_ids: Vec::new(),
            source_axiom_ids: Vec::new(),
            source_center: None,
            before: String::new(),
            after: String::new(),
            confidence: 1.0,
            origin: crate::core::model::EvidenceOrigin::Event,
        });
    }
    if host_action {
        trace.record_operation(crate::core::model::MemoryOperation {
            kind: crate::core::model::HOST_ACTION_OPERATION.into(),
            at: trace.created_at,
            source_trace_ids: vec![trace.id.clone()],
            source_axiom_ids: Vec::new(),
            source_center: None,
            before: String::new(),
            after: String::new(),
            confidence: trace.confidence,
            origin: crate::core::model::EvidenceOrigin::Event,
        });
    }
    if keep_dated_core {
        trace.record_operation(crate::core::model::MemoryOperation {
            kind: crate::core::model::DATED_CORE_OPERATION.into(),
            at: trace.created_at,
            source_trace_ids: Vec::new(),
            source_axiom_ids: Vec::new(),
            source_center: None,
            before: String::new(),
            after: String::new(),
            confidence: 1.0,
            origin: crate::core::model::EvidenceOrigin::Event,
        });
    }
    if store.self_policy.selection && trace.personal.appraisal.revision >= 0.8 {
        trace.personal.protected_until = now_secs().saturating_add(86400);
    }
    if trace.personal.role != crate::SelfRole::Episode {
        trace.reality.verifiable = false;
        trace.confidence = trace.personal.certainty;
    }
    trace.clamp();
    if !store.skip_cue_links && !store.scalability.sparse_links {
        associate(store, &trace);
    }
    if store.creative.policy.subjective_surprise
        && input.paint_from.is_none()
        && crate::core::creative::lived(&trace, store.creative.switches.conversation)
        && store.normative.get(&trace.id).is_none()
    {
        store.creative.observe_episode(
            crate::recall::retrieve::context::focus::memory_mask(&trace),
            &trace,
        );
    }
    let tid = store.add_trace(trace);
    EncodeDecision {
        kept: true,
        score,
        reason: "encoded".into(),
        trace_id: Some(tid),
        archive_id,
        parts: 1,
        kept_n: 1,
    }
}

fn associate(store: &mut MemoryStore, trace: &MemoryTrace) {
    if store.replay_similarity.is_some() {
        return;
    }
    let others: Vec<(String, Option<String>, Vec<String>)> = store
        .traces
        .values()
        .filter(|o| o.id != trace.id)
        .map(|o| (o.id.clone(), o.schema.clone(), o.cues.clone()))
        .collect();
    for (oid, schema, cues) in others {
        if schema.is_some() && schema == trace.schema {
            store.link(&trace.id, &oid);
            continue;
        }
        let shared = trace
            .cues
            .iter()
            .any(|c| cues.iter().any(|o| o.eq_ignore_ascii_case(c)));
        if shared {
            store.link(&trace.id, &oid);
        }
    }
}

fn compress(event: &str, max_words: usize) -> String {
    let words: Vec<&str> = event.split_whitespace().collect();
    if words.len() <= max_words {
        event.trim().to_string()
    } else {
        format!("{}…", words[..max_words].join(" "))
    }
}

fn default_cues(event: &str) -> Vec<String> {
    event
        .split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
        })
        .filter(|w| w.chars().count() > 4)
        .take(8)
        .collect()
}
