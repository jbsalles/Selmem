use selmem::core::model::{Bearer, StakeKind};
use selmem::{
    ActionEffect, Attribution, ContextFacet, EncodeInput, EntityProfile, LexicalInterpreter,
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
