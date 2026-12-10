use selmem::{
    ActionEffect, Attribution, Channel, ContextFacet, EncodeInput, EntityProfile, RecallIntent,
    SelectiveMemory, TraceStatus,
};

fn book() -> SelectiveMemory {
    let mut profile = EntityProfile::new("Ada");
    profile.encode_threshold = 0.0;
    SelectiveMemory::new(profile).detach_clock()
}

#[test]
fn a_french_request_with_a_typographic_apostrophe_can_be_mixed() {
    assert_eq!(RecallIntent::from_query("D’après le carnet, quand a-t-elle accroché l'affiche ?\nPuis conçois un parcours sonore."), RecallIntent::FactualCreative);
}

#[test]
fn old_rehearsals_do_not_resurrect_a_spent_trace() {
    let mut memory = book();
    let entry = "A spare pencil lay on the storage shelf.";
    let weak = memory.live(entry).trace_id.unwrap();
    assert!(memory.note_spoken(&weak));
    assert!(memory.note_spoken(&weak));
    let strong = memory
        .live("The workshop opens only after a safety check.")
        .trace_id
        .unwrap();
    assert!(memory.pin(&strong));

    memory.advance_hours(240.0 * 24.0);
    memory.sleep();
    assert_eq!(memory.store.traces[&weak].status, TraceStatus::Latent);
    assert!(!memory
        .remember("spare pencil storage shelf")
        .iter()
        .any(|r| r.trace_id == weak));
    memory.sleep();

    assert!(!memory.store.traces.contains_key(&weak));
    assert_eq!(memory.audit(&weak), Some(entry));
    assert!(memory
        .remember("workshop safety check")
        .iter()
        .any(|r| r.trace_id == strong));
}

#[test]
fn factual_evidence_is_identical_before_and_after_creative_use() {
    let mut memory = book();
    let original = "Nadia hung the indigo poster on 2026-03-21.";
    let mut input = EncodeInput::observed(original, "poster-1");
    input.source = "gallery-bulletin";
    input.attribution = Attribution::External;
    let id = memory
        .live_with_observed_excerpt(input, original)
        .unwrap()
        .trace_id
        .unwrap();
    assert!(memory.reinterpret(
        &id,
        "The indigo poster suggests a threshold of anticipation."
    ));
    let trace = memory.store.traces.get_mut(&id).unwrap();
    trace.gist = "Nadia removed the poster on 2026-03-22.".into();
    trace.core = "Nadia hung the indigo poster on 2026-03-22.".into();

    let question = "When did Nadia hang the indigo poster?";
    for pass in 0..2 {
        let draft = memory.open_mouth(question);
        let context = draft.memory_reply().filtered_context();
        assert_eq!(context.intent, Some(RecallIntent::Factual));
        assert_eq!(context.episodes[0].narrative, original);
        let evidence = context.episodes[0].evidence.as_ref().unwrap();
        assert_eq!(evidence.source, "gallery-bulletin");
        assert_eq!(evidence.observation_id.as_deref(), Some("poster-1"));
        assert!(context.interpretation.is_none());
        assert!(context.affect.is_none());
        memory.cancel_mouth(&draft);

        if pass == 0 {
            let draft = memory.open_mouth_with_intent(
                "Imagine a threshold of anticipation around the indigo poster.",
                RecallIntent::Creative,
            );
            let context = draft.memory_reply().filtered_context();
            assert_eq!(context.episodes[0].narrative, original);
            assert_eq!(context.interpretation.unwrap().trace_id, id);
            memory.close_mouth(
                &draft,
                "Place an unlit arch at the entrance, then reveal the poster.",
            );
        }
    }
}

#[test]
fn mixed_recall_keeps_both_facts_when_an_analogy_would_exceed_the_cap() {
    let mut memory = book();
    memory
        .set_memory_context_options(selmem::MemoryContextOptions {
            max_episodes: 2,
            ..Default::default()
        })
        .unwrap();
    let facts: Vec<_> = [
        "Nadia hung the indigo poster on 2026-03-21.",
        "Nadia signed the indigo poster on 2026-03-20.",
    ]
    .into_iter()
    .map(|event| memory.live(event).trace_id.unwrap())
    .collect();
    let source = "I layered silhouettes and visitors recognized the figure at two distances.";
    let mut trial = EncodeInput::observed(source, "screen-trial");
    trial.source = "visitor-study";
    memory
        .record_action_outcome(
            trial,
            "exhibition",
            ActionEffect::new("layering silhouettes", "recognition at multiple distances"),
            source,
        )
        .unwrap();
    let draft = memory
        .open_mouth_in_context_with_intent(
            "When did Nadia hang and sign the indigo poster? Then propose a sound walk.",
            "sound walk",
            &[ContextFacet::new(
                "goal",
                "recognition_at_multiple_distances",
            )],
            RecallIntent::FactualCreative,
        )
        .unwrap();
    let context = draft.memory_reply().filtered_context();
    assert_eq!(context.episodes.len(), 2);
    assert!(facts
        .iter()
        .all(|id| context.episodes.iter().any(|e| &e.trace_id == id)));
}

#[test]
fn factual_recall_respects_attested_scope_and_excludes_interpretations() {
    let mut memory = book();
    let mut provided = Vec::new();
    for (scope, day) in [("east", "2026-03-21"), ("west", "2026-03-22")] {
        let event = format!("Nadia hung the indigo poster on {day}.");
        let mut input = EncodeInput::observed(&event, scope);
        input.source = "gallery-bulletin";
        input.personal.scope_facets = vec![ContextFacet::new("wing", scope)];
        provided.push(
            memory
                .live_with_observed_excerpt(input, &event)
                .unwrap()
                .trace_id
                .unwrap(),
        );
    }
    let mut guess = EncodeInput::new("Nadia hung the indigo poster on 2026-03-23.");
    guess.personal.evidence = selmem::SelfEvidence::Interpretation;
    let hypothesis = memory.live_with(guess).trace_id.unwrap();
    let draft = memory
        .open_mouth_in_context_with_intent(
            "When did Nadia hang the indigo poster?",
            "gallery",
            &[ContextFacet::new("wing", "east")],
            RecallIntent::Factual,
        )
        .unwrap();
    let context = draft.memory_reply().filtered_context();
    assert!(context.episodes.iter().any(|e| e.trace_id == provided[0]));
    assert!(!context
        .episodes
        .iter()
        .any(|e| e.trace_id == provided[1] || e.trace_id == hypothesis));
}

#[test]
fn a_shared_theme_alone_does_not_reactivate_a_latent_episode() {
    let mut memory = book();
    let dormant: Vec<_> = [
        "I found a lost pencil in the rain.",
        "I spotted a lost pencil under the station clock.",
        "I tore my coat in the rain.",
    ]
    .into_iter()
    .map(|event| {
        let mut input = EncodeInput::new(event);
        input.schema = Some("outdoors".into());
        memory.live_with(input).trace_id.unwrap()
    })
    .collect();
    for id in &dormant {
        memory.store.traces.get_mut(id).unwrap().status = TraceStatus::Latent;
    }
    assert!(
        memory
            .live("Heavy rain arrived across the countryside.")
            .kept
    );
    assert!(dormant
        .iter()
        .all(|id| memory.store.traces[id].status == TraceStatus::Latent));

    assert!(
        memory
            .live("I found the lost pencil on the muddy trail.")
            .kept
    );
    assert_eq!(memory.store.traces[&dormant[0]].status, TraceStatus::Cold);
    assert_eq!(memory.store.traces[&dormant[1]].status, TraceStatus::Latent);
    assert_eq!(memory.store.traces[&dormant[2]].status, TraceStatus::Latent);
}

#[test]
fn a_mixed_request_finds_an_attested_analogy_by_effect() {
    let mut memory = book();
    let fact = "Nadia hung the indigo poster on 2026-03-21.";
    let mut notice = EncodeInput::observed(fact, "bulletin");
    notice.source = "gallery-bulletin";
    notice.channel = Channel::World;
    let fact_id = memory.live_with(notice).trace_id.unwrap();

    let source = "I layered two silhouettes in a painted screen and visitors identified its subject from the doorway and from close up.";
    let mut trial = EncodeInput::observed(source, "screen-trial");
    trial.source = "visitor-study";
    trial.personal.scope_facets = vec![ContextFacet::new("lighting", "low")];
    let analogy_id = memory
        .record_action_outcome(
            trial,
            "exhibition",
            ActionEffect::new("layering silhouettes", "recognition at multiple distances"),
            source,
        )
        .unwrap()
        .trace_id
        .unwrap();

    let draft = memory
        .open_mouth_in_context_with_intent(
            "When did Nadia hang the indigo poster? Then propose a sound walk.",
            "sound walk",
            &[ContextFacet::new(
                "goal",
                "recognition_at_multiple_distances",
            )],
            RecallIntent::FactualCreative,
        )
        .unwrap();
    let context = draft.memory_reply().filtered_context();
    assert_eq!(context.episodes[0].trace_id, fact_id);
    assert_eq!(context.episodes[0].narrative, fact);
    assert!(!context.episodes[0].evidence.as_ref().unwrap().analogy);
    let analogue = context
        .episodes
        .iter()
        .find(|e| e.trace_id == analogy_id)
        .unwrap();
    assert_eq!(analogue.narrative, source);
    assert!(analogue.evidence.as_ref().unwrap().analogy);
    assert_eq!(
        analogue.scope_facets,
        vec![ContextFacet::new("lighting", "low")]
    );
    let interpretation = context.interpretation.unwrap();
    assert_eq!(interpretation.trace_id, analogy_id);
    assert!(interpretation.statement.contains("layering silhouettes"));
    memory.cancel_mouth(&draft);

    memory.suppress(&analogy_id);
    let draft = memory
        .open_mouth_in_context_with_intent(
            "Propose a sound walk.",
            "sound walk",
            &[ContextFacet::new(
                "goal",
                "recognition_at_multiple_distances",
            )],
            RecallIntent::Creative,
        )
        .unwrap();
    assert!(draft
        .memory_reply()
        .filtered_context()
        .interpretation
        .is_none());
}

#[test]
fn repeated_identical_reconsolidations_preserve_detail() {
    let mut memory = book();
    let id = memory
        .live("A spare pencil lay on the storage shelf.")
        .trace_id
        .unwrap();
    let trace = memory.store.traces.get_mut(&id).unwrap();
    let (gist, fidelity) = (trace.gist.clone(), trace.fidelity);
    for _ in 0..15 {
        selmem::dream::apply_reconsolidation(trace, &gist, &memory.profile, 0.0);
    }
    assert_eq!(trace.fidelity, fidelity);
    assert_eq!(trace.gist, gist);
}

#[test]
fn detail_lifetimes_differ_at_the_same_age() {
    let mut memory = book();
    let mut brief = EncodeInput::new("A spare pencil lay on the storage shelf.");
    brief.permanence = 0.1;
    brief.arousal = 0.1;
    let weak = memory.live_with(brief).trace_id.unwrap();
    let strong = memory
        .live("The workshop opens only after a safety check.")
        .trace_id
        .unwrap();
    assert!(memory.pin(&strong));

    memory.advance_hours(30.0 * 24.0);
    memory.sleep();
    let weak = &memory.store.traces[&weak];
    let strong = &memory.store.traces[&strong];
    assert!(weak.fidelity < 0.5);
    assert!(strong.fidelity > 0.8);
    assert!(!weak.core.is_empty());
}

#[test]
fn completed_use_rehearses_at_most_once_a_day() {
    let mut memory = book();
    let id = memory
        .live("A spare pencil lay on the storage shelf.")
        .trace_id
        .unwrap();
    let query = "Where was the spare pencil?";
    let draft = memory.open_mouth(query);
    memory.cancel_mouth(&draft);
    memory.close_mouth(&draft, "On the shelf.");
    assert_eq!(memory.store.traces[&id].rehearsals, 0);

    for _ in 0..3 {
        let draft = memory.open_mouth(query);
        memory.close_mouth(&draft, "On the shelf.");
    }
    assert_eq!(memory.store.traces[&id].rehearsals, 1);
    memory.advance_hours(24.0);
    let draft = memory.open_mouth(query);
    memory.close_mouth(&draft, "On the shelf.");
    assert_eq!(memory.store.traces[&id].rehearsals, 2);
}
