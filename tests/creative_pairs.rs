use selmem::{
    EncodeInput, EntityProfile, MemoryContext, MemoryContextOptions, RecallIntent, SelectiveMemory,
};

fn book() -> SelectiveMemory {
    let mut profile = EntityProfile::new("Ada");
    profile.encode_threshold = 0.0;
    SelectiveMemory::new(profile).detach_clock()
}

fn observe(book: &mut SelectiveMemory, id: &str, text: &str) -> String {
    let mut input = EncodeInput::observed(text, id);
    input.source = "field-notebook";
    input.permanence = 0.95;
    book.live_with_observed_excerpt(input, text)
        .unwrap()
        .trace_id
        .unwrap()
}

fn read(book: &mut SelectiveMemory, query: &str) -> MemoryContext {
    let draft = book.open_mouth_readonly(query);
    let packet = draft.memory_reply().filtered_context();
    book.cancel_mouth(&draft);
    packet
}

#[test]
fn a_revised_interpretation_can_retrieve_its_source_on_its_own() {
    let mut book = book();
    book.set_memory_context_options(MemoryContextOptions {
        creative_pairs: false,
        ..MemoryContextOptions::default()
    })
    .unwrap();
    let observed =
        "I layered ink silhouettes on paper and saw the thin outlines vanish under weak lighting.";
    let id = observe(&mut book, "silhouette", observed);
    let brief = "Design a station chime passengers can distinguish throughout a concourse with subtler tones audible nearby.";
    assert!(read(&mut book, brief).episodes.is_empty());
    let interpretation = "A station chime could carry a distinct motif throughout a concourse with subtler tones audible nearby.";
    assert!(book.reinterpret(&id, interpretation));
    let creative = read(&mut book, brief);
    assert_eq!(creative.intent, Some(RecallIntent::Creative));
    assert_eq!(creative.episodes[0].narrative, observed);
    assert_eq!(creative.interpretation.unwrap().statement, interpretation);
    let factual = read(
        &mut book,
        "What did you observe about the ink silhouettes under weak lighting?",
    );
    assert_eq!(factual.episodes[0].narrative, observed);
    assert!(factual.interpretation.is_none() && factual.creative_pair.is_none());
}

#[test]
fn unrelated_lived_episodes_form_a_pair_only_while_both_sources_fit() {
    let mut book = book();
    let options = MemoryContextOptions {
        max_episodes: 2,
        words: 100,
        ..MemoryContextOptions::default()
    };
    book.set_memory_context_options(options.clone()).unwrap();
    let a = observe(
        &mut book,
        "ticket",
        "At the coat check I fitted two jagged paper edges together to recover my unmarked coat.",
    );
    let b = observe(&mut book, "lamp", "I tilted a workshop lamp and discovered three scratches engraved on the underside of a wooden block.");
    let brief = "Invent an audible landmark for a busy station concourse.";
    let packet = read(&mut book, brief);
    let pair = packet.creative_pair.clone().unwrap();
    assert!(pair.contains(&a) && pair.contains(&b));
    assert!(packet.to_json().contains("\"creative_pair\""));
    for reduced in [
        MemoryContextOptions {
            max_episodes: 1,
            ..options.clone()
        },
        MemoryContextOptions {
            token_budget: Some(512),
            ..options
        },
    ] {
        let filtered = packet.filtered(&reduced);
        assert!(filtered.creative_pair.is_none());
        assert!(reduced
            .token_budget
            .is_none_or(|cap| (reduced.token_counter)(&filtered.to_json()) <= cap));
    }
    assert!(book.suppress(&b));
    let packet = read(&mut book, brief);
    assert!(packet.creative_pair.is_none());
    assert!(packet.episodes.iter().all(|e| e.trace_id != b));
}

#[test]
fn a_backend_can_choose_a_pair_by_its_action_or_decline_all_pairs() {
    use selmem::util::json::{num, obj, parse, text, Json};
    use selmem::HttpNarrator;
    use std::sync::{Arc, Mutex};

    const PRIMARY: &str = "At the gallery I saw visitors pass the second print without stopping.";
    const METHOD: &str = "I reunited two torn tickets by fitting their irregular edges together.";
    const QUARTZ: &str = "I saw violet quartz in a cabinet by an old telescope.";
    const BRIEF: &str = "Design a gallery visit that makes people stop at the second print.";

    for (mode, expected) in [
        ("compete", Some(QUARTZ)),
        ("decline", None),
        ("wrong quote", Some(METHOD)),
        ("same action", Some(METHOD)),
    ] {
        let mut book = book();
        book.set_memory_context_options(MemoryContextOptions {
            max_episodes: 2,
            words: 100,
            ..MemoryContextOptions::default()
        })
        .unwrap();
        observe(&mut book, "primary", PRIMARY);
        observe(&mut book, "method", METHOD);
        observe(&mut book, "quartz", QUARTZ);
        let requests = Arc::new(Mutex::new(Vec::new()));
        let captured = Arc::clone(&requests);
        let narrator = HttpNarrator::parse("http://localhost:1", "selector", None)
            .unwrap()
            .with_transport(Arc::new(move |_, _, body| {
                let request = parse(body)?;
                let messages = request.get("messages")?.array()?;
                let user = parse(messages[1].get("content")?.string()?)?;
                let memory = user.get("memory")?;
                let primary = memory.get("primary")?.string()?;
                assert_eq!(primary, PRIMARY);
                let candidates = memory.get("candidates")?.array()?;
                assert_eq!(candidates.len(), 2);
                let index = candidates
                    .iter()
                    .position(|candidate| candidate.string().ok() == Some(QUARTZ))
                    .unwrap();
                captured.lock().unwrap().push(body.to_string());
                let action =
                    "Use a cabinet of small purple-lit reveal windows to cue a second stop.";
                let answer = if mode == "decline" {
                    obj([("candidate", Json::Null)])
                } else {
                    obj([
                        ("candidate", num(index as f64)),
                        (
                            "primary_detail",
                            text("pass the second print without stopping"),
                        ),
                        (
                            "second_detail",
                            text(if mode == "wrong quote" {
                                "a diamond under sunlight"
                            } else {
                                "violet quartz in a cabinet"
                            }),
                        ),
                        ("action", text(action)),
                        (
                            "without_second_detail",
                            text(if mode == "same action" {
                                action
                            } else {
                                "Put a plain stop card beside the missed print."
                            }),
                        ),
                    ])
                };
                Ok(obj([(
                    "choices",
                    Json::Array(vec![obj([
                        ("finish_reason", text("stop")),
                        ("message", obj([("content", text(answer.encode()))])),
                    ])]),
                )])
                .encode())
            }));
        let mut book = book.with_narrator(Box::new(narrator));
        let packet = read(&mut book, BRIEF);
        assert_eq!(packet.episodes[0].narrative, PRIMARY);
        assert_eq!(
            packet
                .creative_pair
                .as_ref()
                .map(|_| packet.episodes[1].narrative.as_str()),
            expected
        );
        assert_eq!(requests.lock().unwrap().len(), 1);
    }
}
