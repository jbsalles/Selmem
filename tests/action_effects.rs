use selmem::core::model::{Bearer, StakeKind};
use selmem::{
    ActionChoice, ActionEffect, ActionLearning, Attribution, Channel, ContextFacet, EncodeInput,
    EntityProfile, LexicalInterpreter, MemoryContext, MemoryContextOptions, RecallIntent,
    SelectiveMemory, SelfMemory, SelfRole, SemanticInterpreter,
};

const STUDIO: &str = "workshop displays";
const ACTION: &str = "staging the print";
const EARLY_EFFECT: &str = "a second glance";
const LATER_EFFECT: &str = "an early departure";

fn trial(book: &mut SelectiveMemory, serial: usize, context: &str, outcome: &str) -> String {
    let text = format!("I staged the workshop print on board {serial}, then observed {outcome}.");
    let id = format!("board-{serial}");
    let mut input = EncodeInput::observed(&text, &id);
    input.source = "studio-check";
    input.attribution = Attribution::Internal;
    input.permanence = 0.9;
    input.personal.context = context.into();
    input.personal.action_effect = Some(ActionEffect::new(ACTION, outcome));
    input.personal.scope_facets = vec![ContextFacet::new("lighting", "day")];
    let mut semantics = LexicalInterpreter.interpret_event(&text).unwrap();
    semantics.stake_kind = StakeKind::Decision;
    semantics.bearer = Bearer::Self_;
    semantics.schema = Some(context.into());
    input.semantics = Some(semantics);
    book.live_with_observed_excerpt(input, &text)
        .unwrap()
        .trace_id
        .unwrap()
}

fn paired_rehearsal(book: &mut SelectiveMemory, a: &str, b: &str) {
    book.set_associations(true, true);
    let now = book.clock.now();
    let learned = book.store.associations.reinforce(
        &[
            (a.into(), "first-trial".into(), 1.0),
            (b.into(), "second-trial".into(), 1.0),
        ],
        now,
    );
    assert_eq!(learned.len(), 1);
}

fn effect(book: &mut SelectiveMemory, lighting: &str) -> Option<String> {
    book.clear_talk();
    let draft = book
        .open_mouth_in_context(
            "Plan the next layout.",
            STUDIO,
            &[ContextFacet::new("lighting", lighting)],
        )
        .unwrap();
    let outcome = draft
        .memory_reply()
        .filtered_context()
        .self_model
        .into_iter()
        .find_map(|s| s.action_effect.map(|a| a.outcome));
    book.cancel_mouth(&draft);
    outcome
}

#[test]
fn co_recall_mints_a_scoped_hypothesis_and_distinct_outcomes_revise_it() {
    let mut profile = EntityProfile::new("studio");
    profile.encode_threshold = 0.0;
    let mut book = SelectiveMemory::new(profile).detach_clock();
    let a = trial(&mut book, 1, STUDIO, EARLY_EFFECT);
    let b = trial(&mut book, 2, STUDIO, EARLY_EFFECT);
    book.sleep();
    assert_eq!(effect(&mut book, "day"), None);
    paired_rehearsal(&mut book, &a, &b);
    book.sleep();
    assert_eq!(effect(&mut book, "day").as_deref(), Some(EARLY_EFFECT));
    assert_eq!(effect(&mut book, "night"), None);
    let belief = book
        .store
        .traces
        .values()
        .find(|t| t.personal.role == SelfRole::Belief && t.personal.action_effect.is_some())
        .unwrap();
    let id = belief.id.clone();
    let learned = belief.personal.clone();
    assert_eq!(learned.support_ids.len(), 2);
    assert_eq!(SelfMemory::unpack(&learned.pack()).unwrap(), learned);
    book.sleep();
    assert_eq!(book.store.traces[&id].personal, learned);
    assert!(book.suppress(&a));
    assert_eq!(effect(&mut book, "day"), None);
    assert!(book.unsuppress(&a));
    trial(&mut book, 3, "other displays", LATER_EFFECT);
    book.sleep();
    assert_eq!(book.store.traces[&id].personal, learned);
    for serial in 4..6 {
        trial(&mut book, serial, STUDIO, LATER_EFFECT);
        book.sleep();
    }
    let revised = &book.store.traces[&id].personal;
    assert_eq!(revised.counter_ids.len(), 2);
    assert!(revised.retired);
    assert_eq!(effect(&mut book, "day"), None);
}

#[test]
fn scope_is_rebuilt_from_the_observations_still_available() {
    let mut profile = EntityProfile::new("studio");
    profile.encode_threshold = 0.0;
    let mut book = SelectiveMemory::new(profile).detach_clock();
    let a = trial(&mut book, 1, STUDIO, EARLY_EFFECT);
    let b = trial(&mut book, 2, STUDIO, EARLY_EFFECT);
    paired_rehearsal(&mut book, &a, &b);
    book.sleep();
    let c = trial(&mut book, 3, STUDIO, EARLY_EFFECT);
    book.sleep();

    assert!(book.store.release_trace(&a).is_some());
    assert_eq!(effect(&mut book, "day").as_deref(), Some(EARLY_EFFECT));
    assert!(book.suppress(&b));
    assert_eq!(effect(&mut book, "day"), None);

    trial(&mut book, 4, STUDIO, EARLY_EFFECT);
    book.sleep();
    assert_eq!(effect(&mut book, "day").as_deref(), Some(EARLY_EFFECT));
    assert!(book.suppress(&c));
    assert_eq!(effect(&mut book, "day"), None);
}

#[test]
fn an_attested_counterexample_can_pass_a_high_admission_threshold() {
    let mut profile = EntityProfile::new("studio");
    profile.encode_threshold = 0.0;
    let mut book = SelectiveMemory::new(profile).detach_clock();
    let a = trial(&mut book, 1, STUDIO, EARLY_EFFECT);
    let b = trial(&mut book, 2, STUDIO, EARLY_EFFECT);
    paired_rehearsal(&mut book, &a, &b);
    book.sleep();
    book.profile.encode_threshold = 1.0;

    let text = "I staged the print and visitors were unable to see it.";
    for (number, lighting, keep) in [(1, "night", false), (2, "day", true)] {
        let id = format!("visitor-check-{number}");
        let mut input = EncodeInput::observed(text, &id);
        input.source = "visitor-study";
        input.permanence = 0.15;
        input.personal.scope_facets = vec![ContextFacet::new("lighting", lighting)];
        let decision = book
            .record_action_outcome(input, STUDIO, ActionEffect::new(ACTION, LATER_EFFECT), text)
            .unwrap();
        assert_eq!(decision.kept, keep);
    }
    book.sleep();
    let belief = book
        .store
        .traces
        .values()
        .find(|t| t.personal.role == SelfRole::Belief && t.personal.action_effect.is_some())
        .unwrap();
    assert_eq!(belief.personal.counter_ids.len(), 1);
    assert!(belief.personal.certainty < 0.35);
}

#[test]
fn expired_trials_stop_supporting_a_belief_before_the_next_sleep() {
    let mut profile = EntityProfile::new("studio");
    profile.encode_threshold = 0.0;
    let mut book = SelectiveMemory::new(profile).detach_clock();
    let a = trial(&mut book, 1, STUDIO, EARLY_EFFECT);
    let b = trial(&mut book, 2, STUDIO, EARLY_EFFECT);
    for id in [&a, &b] {
        let trace = book.store.traces.get_mut(id).unwrap();
        trace.permanence = 0.05;
        trace.anchor = 0.0;
        trace.salience_at_encode = 0.05;
    }
    paired_rehearsal(&mut book, &a, &b);
    book.sleep();
    assert_eq!(effect(&mut book, "day").as_deref(), Some(EARLY_EFFECT));

    book.advance_hours(240.0 * 24.0);
    assert!(book.store.traces[&a].access > 0.05);
    assert_eq!(effect(&mut book, "day"), None);

    book.profile.encode_threshold = 1.0;
    let text = "I staged the print and visitors were unable to see it.";
    let mut input = EncodeInput::observed(text, "counter-after-idle");
    input.source = "visitor-study";
    input.permanence = 0.15;
    input.personal.scope_facets = vec![ContextFacet::new("lighting", "day")];
    assert!(
        !book
            .record_action_outcome(input, STUDIO, ActionEffect::new(ACTION, LATER_EFFECT), text)
            .unwrap()
            .kept
    );
}

const APPROACHES: [(&str, &str, &str); 2] = [
    ("screen workshop", "layering silhouettes", "low"),
    ("sign workshop", "framing simple shapes", "day"),
];
const RECOGNITION: &str = "recognition at multiple distances";
const POSTER_DATE: &str = "Nora installed the cobalt poster on 2026-03-21.";

fn creative_trial(
    book: &mut SelectiveMemory,
    serial: usize,
    approach: usize,
    success: bool,
) -> String {
    let (context, action, light) = APPROACHES[approach];
    let (reported, outcome) = if success {
        (
            "observers identified the figure from near and far",
            RECOGNITION,
        )
    } else {
        (
            "observers identified the figure only from close up",
            "recognition only at close range",
        )
    };
    let text = format!("I tried {action} on specimen {serial} and {reported}.");
    let observation = format!("specimen-{serial}");
    let mut input = EncodeInput::observed(&text, &observation);
    input.source = "visitor-study";
    input.permanence = 0.95;
    input.personal.scope_facets = vec![ContextFacet::new("lighting", light)];
    book.record_action_outcome(input, context, ActionEffect::new(action, outcome), &text)
        .unwrap()
        .trace_id
        .unwrap()
}

fn creative_history(rehearsed: usize) -> SelectiveMemory {
    let mut profile = EntityProfile::new("Ada");
    profile.encode_threshold = 0.0;
    let mut book = SelectiveMemory::new(profile).detach_clock();
    book.set_memory_context_options(MemoryContextOptions {
        max_episodes: 2,
        words: 180,
        ..Default::default()
    })
    .unwrap();
    let mut fact = EncodeInput::observed(POSTER_DATE, "poster-register");
    fact.source = "gallery-bulletin";
    fact.channel = Channel::World;
    fact.permanence = 0.95;
    assert!(book.live_with(fact).kept);
    let cases: Vec<_> = (0..6)
        .map(|id| creative_trial(&mut book, id, id / 3, true))
        .collect();
    paired_rehearsal(&mut book, &cases[rehearsed * 3], &cases[rehearsed * 3 + 1]);
    book.sleep();
    book
}

fn creative_context(book: &mut SelectiveMemory) -> MemoryContext {
    book.clear_talk();
    let draft = book
        .open_mouth_in_context_with_intent(
            "Propose an audible landmark for a bus station.",
            "wayfinding",
            &[ContextFacet::new(
                "goal",
                "recognition_at_multiple_distances",
            )],
            RecallIntent::Creative,
        )
        .unwrap();
    let context = draft.memory_reply().filtered_context();
    book.cancel_mouth(&draft);
    context
}

fn first_approach(book: &SelectiveMemory, context: &MemoryContext) -> String {
    let id = &context.interpretation.as_ref().unwrap().trace_id;
    book.store.traces[id]
        .personal
        .action_effect
        .as_ref()
        .unwrap()
        .action
        .clone()
}

#[test]
fn acquired_practices_change_which_analogy_leads_at_thirty_and_ninety_days() {
    let mut books = [creative_history(0), creative_history(1)];
    for (days, day) in [(30.0, 30), (60.0, 90)] {
        for (index, book) in books.iter_mut().enumerate() {
            book.advance_hours(24.0 * days);
            book.sleep();
            let packet = creative_context(book);
            assert_eq!(
                first_approach(book, &packet),
                APPROACHES[index].1,
                "day {day}"
            );
            assert_eq!(packet.episodes.len(), 2);
            let reading = packet.interpretation.as_ref().unwrap();
            let partner = reading.related_trace_id.as_ref().unwrap();
            assert!(packet.episodes.iter().any(|e| &e.trace_id == partner));
            assert!(reading.statement.contains("3 of 3 retained trials"));
            assert!(reading.statement.contains(APPROACHES[1 - index].1));
            assert!(packet
                .filtered(&MemoryContextOptions {
                    max_episodes: 1,
                    separate_interpretation: true,
                    ..Default::default()
                })
                .interpretation
                .is_none());

            let draft = book.open_mouth("When did Nora install the cobalt poster?");
            let facts = draft.memory_reply().filtered_context();
            assert_eq!(facts.intent, Some(RecallIntent::Factual));
            assert!(facts.interpretation.is_none());
            assert_eq!(facts.episodes[0].narrative, POSTER_DATE);
            book.cancel_mouth(&draft);
        }
    }
    for book in &mut books {
        book.set_memory_context_options(MemoryContextOptions {
            dispositions: false,
            max_episodes: 2,
            ..Default::default()
        })
        .unwrap();
    }
    let left = creative_context(&mut books[0]);
    let right = creative_context(&mut books[1]);
    assert_eq!(
        first_approach(&books[0], &left),
        first_approach(&books[1], &right)
    );
}

#[test]
fn counterexamples_reorder_creative_transfer_and_qualify_the_old_result() {
    let mut book = creative_history(0);
    let initial = creative_context(&mut book);
    assert_eq!(first_approach(&book, &initial), APPROACHES[0].1);
    let counters: Vec<_> = (6..9)
        .map(|id| creative_trial(&mut book, id, 0, false))
        .collect();
    book.sleep();
    let revised = creative_context(&mut book);
    assert_eq!(first_approach(&book, &revised), APPROACHES[1].1);
    assert!(revised
        .interpretation
        .unwrap()
        .statement
        .contains("3 of 6 retained trials"));

    assert!(book.suppress(&counters[0]));
    let visible = creative_context(&mut book);
    assert!(visible
        .interpretation
        .unwrap()
        .statement
        .contains("3 of 5 retained trials"));
}

fn executed(
    book: &mut SelectiveMemory,
    serial: usize,
    action: &str,
    outcome: &str,
) -> Result<selmem::EncodeDecision, String> {
    let text = format!("For workshop display {serial}, I tried {action} and witnessed {outcome}.");
    let id = format!("execution-{serial}");
    let mut observation = EncodeInput::observed(&text, &id);
    observation.source = "simulated-visitor-outcome";
    observation.permanence = 0.85;
    observation.personal.scope_facets = vec![ContextFacet::new("lighting", "day")];
    book.record_action_outcome(
        observation,
        STUDIO,
        ActionEffect::new(action, outcome),
        &text,
    )
}

fn strategy(book: &mut SelectiveMemory, brief: &str) -> Option<String> {
    let draft = book
        .open_mouth_in_context(brief, STUDIO, &[ContextFacet::new("lighting", "day")])
        .unwrap();
    let decision = draft
        .memory_reply()
        .filtered_context()
        .self_model
        .into_iter()
        .find_map(|s| s.action_effect.map(|a| a.action));
    book.cancel_mouth(&draft);
    decision
}

#[test]
fn observed_feedback_drives_a_deterministic_actor_through_a_shared_tail() {
    const ACTIONS: [&str; 2] = ["staging the print", "juxtaposing the panels"];
    let directory = std::env::temp_dir().join(format!("selmem-feedback-{}", std::process::id()));
    std::fs::create_dir(&directory).unwrap();
    let mut profile = EntityProfile::new("studio");
    profile.encode_threshold = 0.0;
    let mut books = Vec::new();
    for (index, action) in ACTIONS.into_iter().enumerate() {
        let path = directory.join(if index == 0 {
            "history.vault"
        } else {
            "history.sqlite"
        });
        let mut book = SelectiveMemory::open(&path, profile.clone())
            .unwrap()
            .detach_clock();
        assert!(executed(&mut book, 1, action, EARLY_EFFECT).unwrap().kept);
        assert!(executed(&mut book, 1, action, EARLY_EFFECT).is_err());
        assert!(executed(&mut book, 2, action, EARLY_EFFECT).unwrap().kept);
        assert!(book.talk.turns.is_empty());
        book.set_associations(true, true);
        for _ in 0..3 {
            book.begin_association_episode();
            book.remember("For the workshop display, what did I try and what did I witness?");
        }
        book.sleep();
        let chosen = strategy(&mut book, "Design a new display with six cards.").unwrap();
        assert_eq!(chosen, action);
        book.clear_talk();
        // The deterministic environment returns the same success signal for
        // either feasible action. Its result, rather than the actor's prose,
        // supplies the next observation.
        assert!(executed(&mut book, 3, &chosen, EARLY_EFFECT).unwrap().kept);
        book.sleep();
        book.save().unwrap();
        books.push((path, book));
    }
    for day in 1..=90 {
        for (path, book) in &mut books {
            book.advance_hours(24.0);
            book.live(&format!(
                "The inventory clerk counted {day} sheets of paper."
            ));
            book.sleep();
            if [30, 90].contains(&day) {
                book.save().unwrap();
                let mut probe = SelectiveMemory::open(path.as_path(), profile.clone()).unwrap();
                let picked = strategy(&mut probe, "Plan a museum entry with one notice board.");
                println!(
                    "simulated day {day}, {}: {picked:?}",
                    path.extension().unwrap().to_string_lossy()
                );
                let expected = ACTIONS[usize::from(path.extension().unwrap() == "sqlite")];
                assert_eq!(picked.as_deref(), Some(expected));
            }
        }
    }
    std::fs::remove_dir_all(directory).unwrap();
}

const NEED: &str = "recognition_at_multiple_scales";
const NOVEL_BRIEF: &str = "Propose an audible landmark for a bus station.";

fn practice_scope(light: &str) -> Vec<ContextFacet> {
    vec![
        ContextFacet::new("lighting", light),
        ContextFacet::new("need", NEED),
    ]
}

fn read_practice(
    book: &mut SelectiveMemory,
    query: &str,
    context: &str,
    facets: &[ContextFacet],
    intent: RecallIntent,
) -> MemoryContext {
    book.clear_talk();
    let draft = book
        .open_mouth_in_context_with_intent(query, context, facets, intent)
        .unwrap();
    let packet = draft.memory_reply().filtered_context();
    book.cancel_mouth(&draft);
    packet
}

fn principle_trial(
    book: &mut SelectiveMemory,
    serial: usize,
    action: &str,
    light: &str,
    outcome: &str,
) -> String {
    let text = format!("On panel {serial} I tried {action} and witnessed {outcome}.");
    let id = format!("panel-{serial}");
    let mut input = EncodeInput::observed(&text, &id);
    input.source = "panel-visitor-study";
    input.permanence = 0.95;
    input.personal.scope_facets = practice_scope(light);
    book.record_action_outcome(input, STUDIO, ActionEffect::new(action, outcome), &text)
        .unwrap()
        .trace_id
        .unwrap()
}

#[test]
fn sleep_links_a_contrast_that_transfers_without_matching_the_outcome_label() {
    let mut profile = EntityProfile::new("Ada");
    profile.encode_threshold = 0.0;
    let mut book = SelectiveMemory::new(profile).detach_clock();
    let action = "layering silhouettes";
    let a = principle_trial(&mut book, 1, action, "day", RECOGNITION);
    let b = principle_trial(&mut book, 2, action, "day", RECOGNITION);
    let limit = principle_trial(
        &mut book,
        3,
        action,
        "night",
        "confusion between the two figures",
    );
    let complementary_action = "repeating a simple outline";
    let c = principle_trial(
        &mut book,
        4,
        complementary_action,
        "day",
        "reliable shape recognition",
    );
    let d = principle_trial(
        &mut book,
        5,
        complementary_action,
        "day",
        "reliable shape recognition",
    );
    let mut fact = EncodeInput::observed(POSTER_DATE, "poster-register");
    fact.source = "gallery-bulletin";
    fact.channel = Channel::World;
    fact.permanence = 0.95;
    fact.personal.scope_facets = vec![ContextFacet::new("need", "poster_inventory")];
    assert!(book.live_with(fact).kept);
    let need = [ContextFacet::new("need", NEED)];
    let creative = |book: &mut SelectiveMemory| {
        read_practice(
            book,
            NOVEL_BRIEF,
            "wayfinding",
            &need,
            RecallIntent::Creative,
        )
    };
    assert!(creative(&mut book).interpretation.is_none());
    paired_rehearsal(&mut book, &a, &b);
    paired_rehearsal(&mut book, &c, &d);
    book.sleep();
    assert!(book
        .store
        .traces
        .values()
        .any(|t| matches!(&t.personal.action_learning,
        ActionLearning::Boundaries(ids) if ids == &[limit.clone()])));

    let options = MemoryContextOptions {
        words: 128,
        max_episodes: 2,
        ..Default::default()
    };
    for (elapsed, day) in [(30.0, 30), (60.0, 90)] {
        book.advance_hours(24.0 * elapsed);
        book.sleep();
        book.set_memory_context_options(options.clone()).unwrap();
        let packet = creative(&mut book);
        let principle = packet
            .interpretation
            .as_ref()
            .unwrap_or_else(|| panic!("day {day}"));
        assert!(principle.trace_id == a || principle.trace_id == b);
        assert_eq!(principle.related_trace_id.as_deref(), Some(limit.as_str()));
        assert!(principle.statement.contains(RECOGNITION));
        assert!(principle.statement.contains("lighting=night"));
        assert!(principle
            .statement
            .contains("confusion between the two figures"));
        assert!(principle.statement.contains("Test this relationship"));
        assert_eq!(packet.episodes.len(), 2);
        assert!(packet.content_words <= options.words);
        assert!(packet
            .filtered(&MemoryContextOptions {
                max_episodes: 1,
                separate_interpretation: true,
                ..options.clone()
            })
            .interpretation
            .is_none());

        book.set_memory_context_options(MemoryContextOptions {
            dispositions: false,
            ..options.clone()
        })
        .unwrap();
        assert!(creative(&mut book).interpretation.is_none());
        book.set_memory_context_options(options.clone()).unwrap();
        let facts = read_practice(
            &mut book,
            "When did Nora install the cobalt poster?",
            "wayfinding",
            &need,
            RecallIntent::Factual,
        );
        assert_eq!(facts.episodes[0].narrative, POSTER_DATE);
        assert!(facts.interpretation.is_none() && facts.self_model.is_empty());
    }

    let at_limit = read_practice(
        &mut book,
        NOVEL_BRIEF,
        "wayfinding",
        &practice_scope("night"),
        RecallIntent::Creative,
    );
    assert!(at_limit
        .interpretation
        .unwrap()
        .statement
        .contains("Compare a different approach"));
    let incompatible_goal = [need[0].clone(), ContextFacet::new("goal", "reduced_glare")];
    assert!(read_practice(
        &mut book,
        NOVEL_BRIEF,
        "wayfinding",
        &incompatible_goal,
        RecallIntent::Creative
    )
    .interpretation
    .is_none());

    let mixed =
        "When did Nora install the cobalt poster? Propose an audible landmark for a bus station.";
    let limited = read_practice(
        &mut book,
        mixed,
        "wayfinding",
        &need,
        RecallIntent::FactualCreative,
    );
    assert_eq!(limited.episodes[0].narrative, POSTER_DATE);
    assert!(limited.interpretation.is_none());
    book.set_memory_context_options(MemoryContextOptions {
        max_episodes: 3,
        ..options
    })
    .unwrap();
    let full = read_practice(
        &mut book,
        mixed,
        "wayfinding",
        &need,
        RecallIntent::FactualCreative,
    );
    assert_eq!(full.episodes[0].narrative, POSTER_DATE);
    assert!(!full.episodes[0].evidence.as_ref().unwrap().analogy);
    assert!(full.episodes[1..]
        .iter()
        .all(|e| e.evidence.as_ref().unwrap().analogy));
    assert_eq!(
        full.interpretation.unwrap().related_trace_id.as_deref(),
        Some(limit.as_str())
    );

    assert!(book.suppress(&limit));
    let remaining = creative(&mut book).interpretation.unwrap();
    assert_ne!(remaining.related_trace_id.as_deref(), Some(limit.as_str()));
    assert!(remaining.related_trace_id.is_some());
    assert!(remaining.statement.contains(complementary_action));
    assert!(!remaining.statement.contains("lighting=night"));
}

fn choose(
    book: &mut SelectiveMemory,
    serial: usize,
    clarity_first: bool,
    accepted: bool,
) -> String {
    let (benefit, cost, action, alternative, outcome) = if clarity_first {
        (
            "clarity",
            "detail",
            "outlining the emblem",
            "engraving its textures",
            "clear contours",
        )
    } else {
        (
            "detail",
            "clarity",
            "engraving its textures",
            "outlining the emblem",
            "richer surfaces",
        )
    };
    let text =
        format!("On plate {serial} I chose {action} over {alternative} and observed {outcome}.");
    let id = format!("chosen-plate-{serial}");
    let mut input = EncodeInput::observed(&text, &id);
    input.source = "plate-experiment";
    input.permanence = 0.95;
    input.personal.scope_facets = practice_scope("day");
    book.record_action_choice(
        input,
        STUDIO,
        ActionEffect::new(action, outcome),
        ActionChoice {
            benefit: benefit.into(),
            cost: cost.into(),
            alternative: alternative.into(),
            accepted,
        },
        &text,
    )
    .unwrap()
    .trace_id
    .unwrap()
}

#[test]
fn accepted_tradeoffs_drive_scoped_choices_and_revision_in_both_vault_formats() {
    let directory =
        std::env::temp_dir().join(format!("selmem-action-preference-{}", std::process::id()));
    let mut profile = EntityProfile::new("Ada");
    profile.encode_threshold = 0.0;
    std::fs::create_dir(&directory).unwrap();
    let decision = |book: &mut SelectiveMemory, light| {
        read_practice(
            book,
            "Choose a technique for the next plate.",
            STUDIO,
            &practice_scope(light),
            RecallIntent::Decision,
        )
        .self_model
        .into_iter()
        .find(|belief| !belief.support_trace_ids.is_empty())
    };
    let creative = |book: &mut SelectiveMemory| {
        read_practice(
            book,
            NOVEL_BRIEF,
            "wayfinding",
            &practice_scope("day"),
            RecallIntent::Creative,
        )
    };
    for (index, extension) in ["vault", "sqlite"].into_iter().enumerate() {
        let path = directory.join(format!("choices.{extension}"));
        let mut book = SelectiveMemory::open(&path, profile.clone())
            .unwrap()
            .detach_clock();
        let start = index == 0;
        let a = choose(&mut book, 1, start, true);
        book.sleep();
        assert!(decision(&mut book, "day").is_none());
        let b = choose(&mut book, 2, start, true);
        assert!(decision(&mut book, "day").is_none());
        book.sleep();
        book.save().unwrap();
        drop(book);
        let mut book = SelectiveMemory::open(&path, profile.clone())
            .unwrap()
            .detach_clock();
        let preference = decision(&mut book, "day").unwrap();
        assert_eq!(preference.support_trace_ids.len(), 2);
        assert!(
            preference.support_trace_ids.contains(&a) && preference.support_trace_ids.contains(&b)
        );
        assert!(preference.statement.contains(if start {
            "clarity some priority over detail"
        } else {
            "detail some priority over clarity"
        }));
        assert!(decision(&mut book, "night").is_none());
        let analogies = creative(&mut book);
        assert_eq!(
            first_approach(&book, &analogies),
            if start {
                "outlining the emblem"
            } else {
                "engraving its textures"
            }
        );
        assert!(
            matches!(&book.store.traces[&a].personal.action_learning, ActionLearning::Choice(choice)
            if choice.accepted && choice.alternative == if start { "engraving its textures" } else { "outlining the emblem" })
        );

        for days in [30.0, 60.0] {
            book.advance_hours(24.0 * days);
            book.sleep();
            assert_eq!(
                decision(&mut book, "day").unwrap().statement,
                preference.statement
            );
        }

        choose(&mut book, 3, start, false);
        choose(&mut book, 4, start, false);
        assert!(decision(&mut book, "day").is_none());
        for serial in 5..=7 {
            choose(&mut book, serial, !start, true);
        }
        assert!(decision(&mut book, "day").is_none());
        book.sleep();
        let revised = decision(&mut book, "day").unwrap();
        assert_eq!(preference.trace_id, revised.trace_id);
        assert!(revised.statement.contains(if start {
            "detail some priority over clarity"
        } else {
            "clarity some priority over detail"
        }));
        assert_eq!(revised.counterexamples, 2);
        assert_eq!(revised.support_trace_ids.len(), 3);
        let analogies = creative(&mut book);
        assert_eq!(
            first_approach(&book, &analogies),
            if start {
                "engraving its textures"
            } else {
                "outlining the emblem"
            }
        );
        assert!(book.suppress(&revised.support_trace_ids[0]));
        assert!(decision(&mut book, "day").is_none());
    }
    std::fs::remove_dir_all(directory).unwrap();
}
