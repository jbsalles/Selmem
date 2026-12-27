use selmem::{
    api, CreativeDynamics, EncodeInput, EntityProfile, MemoryMechanisms, MemoryProfile,
    RecallIntent, SelectiveMemory,
};

const QUERY: &str =
    "Paint the copper lantern with missing light and the orchard rhythm as a promise.";
fn profile() -> EntityProfile {
    let mut p = EntityProfile::new("Studio");
    p.encode_threshold = 0.;
    p
}
fn populate(m: &mut SelectiveMemory) {
    for (id, event) in [
        (
            "harbour",
            "I promised to paint a copper lantern with a missing light.",
        ),
        (
            "orchard",
            "I promised to repeat the rhythm of the winter orchard.",
        ),
        (
            "quarry",
            "I promised to exchange a single granite block for salt.",
        ),
        (
            "stage",
            "I promised to reverse the shadow on the theatre wall.",
        ),
    ] {
        let mut i = EncodeInput::observed(event, id);
        i.source = "journal";
        i.schema = Some(id.into());
        i.permanence = 1.;
        i.self_relevance = 0.95;
        let d = m.live_with(i);
        assert!(d.kept, "{}", d.reason);
    }
}
#[test]
fn automatic_delivery_is_bounded_and_read_only() {
    let mut m = SelectiveMemory::new(profile());
    assert_eq!(m.memory_profile(), MemoryProfile::Adaptive);
    assert_eq!(m.creative_dynamics(), CreativeDynamics::all());
    populate(&mut m);
    let before = m.creative_stats();
    assert_eq!(before.observations, 4);
    let draft = m.open_mouth_readonly(QUERY);
    let reply = draft.memory_reply();
    let c = reply.filtered_context();
    assert_eq!(c.intent, Some(RecallIntent::Creative));
    assert!(c.creative_workspace.is_some(), "{}", c.to_json());
    assert!(reply.user_prompt().contains("hypotheses_only"));
    assert!(reply.audit_json(true).contains("creative_source_ids"));
    assert!(c.content_words <= 600);
    assert!(draft.creative_intent.is_some(), "{}", c.to_json());
    let mut options = draft.memory_context_options.clone();
    options.words = 32;
    assert!(c.filtered(&options).creative_workspace.is_none());
    options.words = 600;
    options.creative_pairs = false;
    assert!(c.filtered(&options).creative_workspace.is_none());
    options.creative_pairs = true;
    options.token_budget = Some(512);
    assert!(c.filtered(&options).creative_workspace.is_none());
    m.cancel_mouth(&draft);
    assert_eq!(before, m.creative_stats());
    for prompt in [
        "Who painted the copper lantern?",
        "When did I paint the copper lantern then imagine the orchard rhythm?",
        "Bonjour",
        "Imagine a submarine made of potatoes",
    ] {
        let d = m.open_mouth_readonly(prompt);
        assert!(d.memory_context.creative_workspace.is_none(), "{prompt}");
        assert!(d.creative_intent.is_none());
        m.cancel_mouth(&d);
    }
    m.set_memory_profile(MemoryProfile::Minimal).unwrap();
    let d = m.open_mouth_readonly(QUERY);
    assert!(d.memory_context.creative_workspace.is_none());
    m.cancel_mouth(&d);
    assert_eq!(before, m.creative_stats());
}

#[test]
fn claire_keeps_human_cues_and_never_credits_a_reply() {
    let mut m = SelectiveMemory::new(EntityProfile::tender("Claire"));
    for line in [
        "I promised to paint a copper lantern with a missing light.",
        "I promised to repeat the rhythm of the winter orchard.",
    ] {
        let d = m.open_mouth(line);
        assert!(m.set_memory_profile(MemoryProfile::Minimal).is_err());
        m.close_mouth(&d, "An imaginary assistant-only achievement.");
    }
    let response = api::dispatch_public(&mut m, "POST", "/sleep", "", "{}");
    assert_eq!(response.status, 200);
    assert_eq!(m.creative_stats().observations, 2, "{}", response.body);
    assert_eq!(m.creative_stats().trials, 0);
    for t in m.store.traces.values().filter(|t| t.source == "talk") {
        assert_eq!(t.channel, selmem::Channel::World);
        assert!(!t.gist.contains("assistant-only"));
    }
    let body = format!(r#"{{"text":"Can you {QUERY}"}}"#);
    let d = api::open_mouth_request(&mut m, "/turn", &body, true)
        .ok()
        .unwrap();
    let reply = d.memory_reply();
    assert!(
        reply.user_prompt().contains("hypotheses_only"),
        "{:?} {}",
        d.dump,
        reply.user_prompt()
    );
    assert!(d.creative_intent.is_some());
    m.close_mouth(&d, "That worked!");
    assert_eq!(m.creative_stats().trials, 0);
}

#[test]
fn settings_are_validated_before_changes() {
    let mut m = SelectiveMemory::new(profile());
    for bad in [
        r#"{"name":"bad","memory_profile":"unknown"}"#,
        r#"{"memory_profile":"experimental","mechanisms":{"not_a_flag":true}}"#,
        r#"{"memory_profile":"experimental","mechanisms":{"curiosity":1}}"#,
        r#"{"memory_profile":"adaptive","mechanisms":{"curiosity":false}}"#,
    ] {
        assert_eq!(
            api::dispatch_public(&mut m, "POST", "/profile", "", bad).status,
            400
        );
        assert_eq!(m.memory_profile(), MemoryProfile::Adaptive);
        assert_eq!(m.profile.name, "Studio");
    }
    let settings = r#"{"memory_profile":"experimental","mechanisms":{"curiosity":false}}"#;
    assert_eq!(
        api::dispatch_public(&mut m, "POST", "/profile", "", settings).status,
        200
    );
    assert_eq!(m.memory_profile(), MemoryProfile::Experimental);
    assert_eq!(
        m.memory_mechanisms(),
        MemoryMechanisms {
            curiosity: false,
            ..MemoryMechanisms::all()
        }
    );
}

#[test]
fn switches_survive_reopen_and_reset_without_replaying() {
    for ext in ["sqlite", "vault"] {
        let path = std::env::temp_dir().join(format!("profiles-{}.{ext}", std::process::id()));
        let mut m = SelectiveMemory::open(&path, profile()).unwrap();
        assert_eq!(m.memory_profile(), MemoryProfile::Adaptive);
        populate(&mut m);
        m.sleep_deep();
        let stats = m.creative_stats();
        assert_eq!((stats.nights, stats.cycles, stats.trials), (1, 1, 0));
        assert!(stats.hypotheses > 0);
        let mut switches = MemoryMechanisms::all();
        switches.select_intent = false;
        switches.intensive_incubation = false;
        m.set_experimental_mechanisms(switches).unwrap();
        m.save().unwrap();
        drop(m);
        let mut m = SelectiveMemory::open(&path, profile()).unwrap();
        assert_eq!(m.memory_profile(), MemoryProfile::Experimental);
        assert_eq!(switches, m.memory_mechanisms());
        assert_eq!(stats, m.creative_stats());
        let d = m.open_mouth_readonly(QUERY);
        assert!(d.creative_intent.is_none());
        assert!(d.memory_context.creative_workspace.is_some());
        m.cancel_mouth(&d);
        m.set_memory_profile(MemoryProfile::Minimal).unwrap();
        m.sleep_deep();
        assert_eq!(m.creative_stats().cycles, stats.cycles);
        m.reset();
        assert_eq!(m.creative_stats().observations, 0);
        m.save().unwrap();
        drop(m);
        let m = SelectiveMemory::open(&path, profile()).unwrap();
        assert_eq!(m.memory_profile(), MemoryProfile::Minimal);
        drop(m);
        std::fs::remove_file(path).unwrap();
    }
}

#[test]
fn paged_resume_runs_one_cycle_and_keeps_settings_locked() {
    let path = std::env::temp_dir().join(format!("profiles-paged-{}.sqlite", std::process::id()));
    let mut m = SelectiveMemory::open_paged(&path, profile()).unwrap();
    populate(&mut m);
    m.checkpoint_paged().unwrap();
    for _ in 0..500 {
        let step = m.sleep_step(8, true).unwrap();
        assert!(!step.completed);
        if step.phase == "anchors" && step.remaining == 0 {
            break;
        }
    }
    assert!(m.set_memory_profile(MemoryProfile::Minimal).is_err());
    drop(m);
    let mut m = SelectiveMemory::open_paged(&path, profile()).unwrap();
    assert!(m.sleep_step(1, true).unwrap().completed);
    drop(m);
    let m = SelectiveMemory::open_paged(&path, profile()).unwrap();
    let stats = m.creative_stats();
    assert_eq!((stats.nights, stats.cycles, stats.trials), (1, 1, 0));
    drop(m);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn decisions_use_a_small_projection_and_factual_questions_stay_grounded() {
    assert_eq!(
        RecallIntent::from_query("Peux-tu imaginer une scène ?"),
        RecallIntent::Creative
    );
    assert_eq!(
        RecallIntent::from_query("Quand as-tu vu la lampe puis imagine une scène"),
        RecallIntent::FactualCreative
    );
    let mut m = SelectiveMemory::new(profile());
    populate(&mut m);
    let d =
        m.open_mouth_readonly("Should I paint the copper lantern or repeat the orchard rhythm?");
    let workspace = d
        .memory_context
        .creative_workspace
        .as_ref()
        .expect("two grounded sources");
    assert_eq!(workspace.source_ids.len(), 2);
    assert!(workspace.text.split_whitespace().count() <= 160);
    assert!(!workspace.text.contains("Imagined link"));
    assert!(d.creative_intent.is_none());
    m.cancel_mouth(&d);
    let d = m.open_mouth_with_intent(QUERY, RecallIntent::Factual);
    assert!(d.memory_context.creative_workspace.is_none());
    m.cancel_mouth(&d);
    let mut o = m.memory_context_options().clone();
    o.creative_pairs = false;
    m.set_memory_context_options(o).unwrap();
    let d = m.open_mouth_readonly(QUERY);
    assert!(d.memory_context.creative_workspace.is_none());
    assert!(d.creative_intent.is_none());
    m.cancel_mouth(&d);
}

#[test]
fn an_unmarked_book_can_upgrade_without_replaying_input() {
    let path = std::env::temp_dir().join(format!("legacy-{}.vault", std::process::id()));
    let mut m = SelectiveMemory::open(&path, profile()).unwrap();
    m.set_memory_profile(MemoryProfile::Minimal).unwrap();
    populate(&mut m);
    m.save().unwrap();
    drop(m);
    // Previous writers omitted the entire section when all switches were off.
    let vault = std::fs::read_to_string(&path).unwrap();
    let (before, tail) = vault.split_once("creative-dynamics ").unwrap();
    let (_, after) = tail.split_once("creative-end\n").unwrap();
    std::fs::write(&path, format!("{before}{after}")).unwrap();
    let mut m = SelectiveMemory::open(&path, profile()).unwrap();
    assert_eq!(m.memory_profile(), MemoryProfile::Minimal);
    let count = m.store.traces.len();
    m.set_memory_profile(MemoryProfile::Adaptive).unwrap();
    assert_eq!(m.creative_stats().observations, 0);
    assert_eq!(m.seed_creative_expectations().unwrap(), 4);
    assert_eq!(m.store.traces.len(), count);
    assert_eq!(m.creative_stats().nights, 0);
    m.save().unwrap();
    drop(m);
    let m = SelectiveMemory::open(&path, profile()).unwrap();
    assert_eq!(m.memory_profile(), MemoryProfile::Adaptive);
    assert_eq!(m.creative_stats().observations, 4);
    drop(m);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn infer_functional_tasks_and_protect_questions() {
    use RecallIntent::*;
    for (query, expected) in [
        ("Could you make a paper sculpture using no glue?", Creative),
        ("We have a single room. Stage a silent play.", Creative),
        ("Teach us to communicate without words.", Creative),
        (
            "Apprends aux élèves à distinguer deux sons avec seulement un tambour.",
            Creative,
        ),
        ("Mets en scène la traversée du désert.", Creative),
        ("Build a list of expenses.", Decision),
        ("Teach me to recognize the symptoms.", Decision),
        ("Should we stage a scene and make a portrait?", Decision),
        ("Who taught the class to compose a melody?", Factual),
        ("What did you use to make a portrait?", Factual),
        (
            "When did we meet? Then build a dance about that day.",
            FactualCreative,
        ),
        ("Choisis entre le récit et le spectacle.", Decision),
    ] {
        assert_eq!(RecallIntent::from_query(query), expected, "{query}");
    }
}

#[test]
fn automatic_expansion_is_repeatable_and_keeps_only_delivered_directions() {
    let mut m = SelectiveMemory::new(profile());
    populate(&mut m);
    let before = m.creative_stats();
    for budget in [512, 1100, 16000] {
        let options = selmem::MemoryContextOptions {
            words: 12000,
            token_budget: Some(budget),
            token_counter: str::len,
            max_episodes: 64,
            ..Default::default()
        };
        m.set_memory_context_options(options).unwrap();
        let mut contexts = Vec::new();
        for _ in 0..2 {
            let d = m.open_mouth_readonly(QUERY);
            let c = d.memory_reply().filtered_context();
            assert!(c.to_json().len() <= budget);
            if let Some(intent) = &d.creative_intent {
                let w = c.creative_workspace.as_ref().unwrap();
                assert!(intent
                    .hypothesis()
                    .sources
                    .iter()
                    .all(|id| w.source_ids.contains(id)));
            }
            if budget == 16000 {
                assert!(c.creative_workspace.is_some());
            }
            contexts.push(c.to_json());
            m.cancel_mouth(&d);
        }
        assert_eq!(contexts[0], contexts[1]);
    }
    assert_eq!(m.creative_stats(), before);
}
