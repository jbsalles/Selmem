use selmem::{
    Attribution, Channel, EncodeInput, EntityProfile, MemoryContextFormat, MemoryContextOptions,
    SelectiveMemory,
};

fn fixture(format: MemoryContextFormat, words: usize) -> SelectiveMemory {
    let mut profile = EntityProfile::new("observer");
    profile.encode_threshold = 0.0;
    let mut memory = SelectiveMemory::new(profile).detach_clock();
    for event in [
        "Workshop opening time is nine in the morning.",
        "Workshop repair materials are stored in the blue cabinet.",
        "Workshop emergency exit leads into the north courtyard.",
        "Workshop beginner classes take place every Saturday.",
    ] {
        let mut input = EncodeInput::new(event);
        input.channel = Channel::World;
        input.permanence = 1.0;
        assert!(memory.live_with(input).kept);
    }
    memory
        .set_memory_context_options(MemoryContextOptions {
            format,
            words,
            ..Default::default()
        })
        .unwrap();
    memory
}

#[test]
fn structured_conversation_delivers_four_selected_episodes() {
    let mut memory = fixture(MemoryContextFormat::Structured, 128);
    let draft = memory.open_mouth("Tell me about the workshop.");
    assert_eq!(draft.dump.selected.len(), 4);
    let context = draft.memory_reply().filtered_context();
    assert_eq!(context.episodes.len(), 4);
    assert_eq!(
        context
            .episodes
            .iter()
            .map(|e| &e.trace_id)
            .collect::<Vec<_>>(),
        draft.dump.selected.iter().collect::<Vec<_>>()
    );
    assert!(context.content_words <= 128);
}

#[test]
fn legacy_keeps_two_scenes_and_structured_keeps_its_word_limit() {
    let mut memory = fixture(MemoryContextFormat::Legacy, 128);
    assert_eq!(
        memory
            .open_mouth("Tell me about the workshop.")
            .memories
            .len(),
        2
    );
    let mut memory = fixture(MemoryContextFormat::Structured, 32);
    let draft = memory.open_mouth("Tell me about the workshop.");
    let context = draft.memory_reply().filtered_context();
    assert!(context.content_words <= 32);
    assert!(context
        .episodes
        .iter()
        .all(|e| draft.dump.selected.contains(&e.trace_id)));
}

#[test]
fn structured_interpretation_is_atomic_and_tied_to_its_delivered_episode() {
    let mut profile = EntityProfile::new("observer");
    profile.encode_threshold = 0.0;
    let mut memory = SelectiveMemory::new(profile).detach_clock();
    let mut input = EncodeInput::new("I placed the studio print between blue and gray panels.");
    input.attribution = Attribution::Internal;
    input.permanence = 0.9;
    let id = memory.live_with(input).trace_id.unwrap();
    let trace = memory.store.traces.get_mut(&id).unwrap();
    trace.fidelity = 0.3;
    let reading = "Space out the details so the viewer discovers the scene in several stages.";
    assert!(memory.reinterpret(&id, reading));
    let q = "Imagine showing the studio print so the viewer discovers details in stages.";
    memory
        .set_memory_context_options(MemoryContextOptions {
            separate_interpretation: true,
            ..Default::default()
        })
        .unwrap();
    let draft = memory.open_mouth(q);
    let context = draft.memory_reply().filtered_context();
    let interpretation = context.interpretation.as_ref().unwrap();
    assert_eq!(interpretation.trace_id, id);
    assert_eq!(interpretation.statement, reading);
    assert!(context.episodes.iter().any(|e| e.trace_id == id));
    assert!(context
        .episodes
        .iter()
        .all(|e| !e.narrative.contains(reading)));
    assert_eq!(
        draft.memory_reply().user_prompt().matches(reading).count(),
        1
    );
    assert!(draft
        .delivery_audit_json(memory.narrator_arc().as_ref())
        .contains(&id));
    memory.cancel_mouth(&draft);

    let without_source = context.filtered(&MemoryContextOptions {
        episodes: false,
        separate_interpretation: true,
        ..Default::default()
    });
    assert!(without_source.interpretation.is_none());
    let small = context.filtered(&MemoryContextOptions {
        episode_words: 1,
        separate_interpretation: true,
        ..Default::default()
    });
    assert!(small.interpretation.is_none());
    assert!(memory.suppress(&id));
    assert!(memory
        .open_mouth(q)
        .memory_reply()
        .filtered_context()
        .interpretation
        .is_none());
}
