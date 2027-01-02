use selmem::{
    ActionChoice, ActionEffect, CreativeDynamics, CreativeIntent, CreativeRequest, EncodeInput,
    EntityProfile, SelectiveMemory,
};

const QUERY: &str =
    "Paint the copper lantern with missing light and the orchard rhythm as a promise.";
fn profile() -> EntityProfile {
    let mut p = EntityProfile::new("Studio");
    p.encode_threshold = 0.;
    p
}
fn populate(m: &mut SelectiveMemory) {
    seed(m, 4)
}
fn seed(m: &mut SelectiveMemory, n: usize) {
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
    ]
    .into_iter()
    .take(n)
    {
        let mut i = EncodeInput::observed(event, id);
        i.source = "journal";
        i.schema = Some(id.into());
        i.permanence = 1.;
        i.self_relevance = 0.95;
        let d = m.live_with(i);
        assert!(d.kept, "{}", d.reason);
    }
}
fn request() -> CreativeRequest {
    CreativeRequest {
        select_intent: true,
        ..Default::default()
    }
}
fn trial(
    m: &mut SelectiveMemory,
    intent: &CreativeIntent,
    id: &str,
    accepted: bool,
) -> Result<bool, String> {
    let text =
        "I chose outlining the emblem over engraving its textures and observed clear contours.";
    let mut i = EncodeInput::observed(text, id);
    i.source = "plate-experiment";
    i.permanence = 0.95;
    m.record_creative_result(
        intent,
        i,
        "studio",
        ActionEffect::new("outlining the emblem", "clear contours"),
        ActionChoice {
            benefit: "clarity".into(),
            cost: "detail".into(),
            alternative: "engraving its textures".into(),
            accepted,
        },
        text,
    )
    .map(|d| d.kept)
}

#[test]
fn off_is_identical_and_opt_in_is_read_only() {
    let mut m = SelectiveMemory::new(profile());
    m.set_memory_profile(selmem::MemoryProfile::Minimal)
        .unwrap();
    populate(&mut m);
    let r = request();
    let control = m
        .focused_creative_pool(QUERY, r.max_episodes, r.focus)
        .render(r.transform, r.budget, str::len);
    let off = m.plan_creative(QUERY, r, str::len);
    assert_eq!(off.output.context.text, control.context.text);
    assert!(off.intent.is_none());
    assert_eq!(m.creative_stats().observations, 0);
    m.set_creative_dynamics(CreativeDynamics::all()).unwrap();
    assert_eq!(m.seed_creative_expectations().unwrap(), 4);
    assert!(m.seed_creative_expectations().is_err());
    let before = m.creative_stats();
    let plan = m.plan_creative(QUERY, r, str::len);
    let c = &plan.output.context;
    assert!((1..=3).contains(&plan.links_delivered), "{}", c.text);
    let intent = plan.intent.unwrap();
    for note in intent.notes() {
        assert!(c.selected.contains(&(note - 1)));
    }
    assert!(c.text.contains("Imagined link (not evidence)"));
    assert_eq!(c.tokens, c.text.len());
    assert!(c.tokens <= r.budget && plan.pairs_examined <= 512);
    assert!(intent.hypothesis().surprise_bits > 0.);
    let no = m.plan_creative(
        QUERY,
        CreativeRequest {
            select_intent: false,
            ..r
        },
        str::len,
    );
    assert!(no.intent.is_none() && no.links_delivered > 0);
    for budget in [0, 12, 120, 300, 600, 900, 1300] {
        let p = m.plan_creative(QUERY, CreativeRequest { budget, ..r }, str::len);
        assert!(p.output.context.text.len() <= budget);
        assert_eq!(p.intent.is_some(), p.links_delivered > 0);
    }
    assert!(m
        .plan_creative("copper lantern orchard theatre", r, str::len)
        .intent
        .is_none());
    assert_eq!(before, m.creative_stats());
    assert!(m.suppress(&intent.hypothesis().sources[0]));
    assert!(trial(&mut m, &intent, "a", true).is_err());
    assert_eq!(m.creative_stats().trials, 0);
}

#[test]
fn only_admitted_outcomes_train_and_retries_survive_restart() {
    for ext in ["sqlite", "vault"] {
        let path =
            std::env::temp_dir().join(format!("creative-results-{}.{ext}", std::process::id()));
        let mut m = SelectiveMemory::open(&path, profile()).unwrap();
        m.set_creative_dynamics(CreativeDynamics::all()).unwrap();
        populate(&mut m);
        assert_eq!(m.creative_stats().observations, 4);
        let intent = m.plan_creative(QUERY, request(), str::len).intent.unwrap();
        let op = intent.hypothesis().operation;
        assert!(trial(&mut m, &intent, "", true).is_err());
        assert_eq!(m.creative_preference(op).attempts, 0);
        assert!(trial(&mut m, &intent, "a", true).unwrap());
        assert!(m.creative_preference(op).expected_reward > 0.);
        assert!(trial(&mut m, &intent, "b", false).unwrap());
        let pref = m.creative_preference(op);
        assert_eq!((pref.attempts, pref.successes), (2, 1));
        assert!(pref.expected_reward < 0.);
        m.sleep_deep();
        let before = m.creative_stats();
        assert_eq!(before.nights, 1);
        assert!(before.hypotheses > 0);
        m.save().unwrap();
        drop(m);
        let mut m = SelectiveMemory::open(&path, profile()).unwrap();
        assert_eq!(m.creative_dynamics(), CreativeDynamics::all());
        assert_eq!(m.creative_stats(), before);
        assert_eq!(m.creative_preference(op), pref);
        assert!(trial(&mut m, &intent, "a", true).is_err());
        assert_eq!(m.creative_stats(), before);
        drop(m);
        std::fs::remove_file(path).unwrap();
    }
}

#[test]
fn incremental_deep_night_resumes_exactly_once() {
    let path = std::env::temp_dir().join(format!("creative-night-{}.sqlite", std::process::id()));
    let mut m = SelectiveMemory::open_paged(&path, profile()).unwrap();
    m.set_creative_dynamics(CreativeDynamics::all()).unwrap();
    seed(&mut m, 2);
    m.checkpoint_paged().unwrap();
    for _ in 0..500 {
        let step = m.sleep_step(8, true).unwrap();
        assert!(!step.completed);
        if step.phase == "anchors" && step.remaining == 0 {
            break;
        }
    }
    assert!(m.set_creative_dynamics(Default::default()).is_err());
    assert_eq!(m.creative_stats().nights, 0);
    drop(m);
    let mut m = SelectiveMemory::open_paged(&path, profile()).unwrap();
    let step = m.sleep_step_profiled(1, true).unwrap().step;
    assert_eq!(step.phase, "creative-rumination");
    assert!(step.completed && step.processed <= 1);
    let stats = m.creative_stats();
    assert_eq!((stats.nights, stats.trials, stats.observations), (1, 0, 2));
    assert!((1..=8).contains(&stats.last_added) && stats.last_pairs <= 512);
    drop(m);
    let mut m = SelectiveMemory::open_paged(&path, profile()).unwrap();
    assert_eq!(m.creative_stats(), stats);
    assert!(!m.sleep_in_progress());
    let p = m.plan_creative(QUERY, request(), str::len);
    let intent = p.intent.unwrap();
    assert!(intent.from_rumination(), "{intent:?}");
    assert!(m.suppress(&intent.hypothesis().sources[0]));
    assert!(m.creative_stats().hypotheses < stats.hypotheses);
    m.checkpoint_paged().unwrap();
    drop(m);
    let m = SelectiveMemory::open_paged(&path, profile()).unwrap();
    assert!(m.creative_stats().hypotheses < stats.hypotheses);
    drop(m);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn curiosity_and_surprise_are_independent_and_require_two_observations() {
    let mut m = SelectiveMemory::new(profile());
    let curiosity = CreativeDynamics {
        curiosity: true,
        ..Default::default()
    };
    m.set_creative_dynamics(curiosity).unwrap();
    seed(&mut m, 2);
    m.live_log("I promised to paint a new rhythm in a missing lantern.");
    let p = m.plan_creative(QUERY, request(), str::len);
    let intent = p.intent.unwrap();
    assert_eq!(intent.hypothesis().surprise_bits, 0.);
    assert!(trial(&mut m, &intent, "no-feedback", true).is_err());
    m.set_creative_dynamics(CreativeDynamics {
        subjective_surprise: true,
        ..Default::default()
    })
    .unwrap();
    assert_eq!(m.seed_creative_expectations().unwrap(), 2);
    let p = m.plan_creative(QUERY, request(), str::len);
    assert!(p.intent.unwrap().hypothesis().surprise_bits > 0.);
    let [a, b] = intent.hypothesis().sources.clone();
    let obs = m.store.traces[&a].observation_id.clone();
    m.store.traces.get_mut(&b).unwrap().observation_id = obs;
    assert_eq!(
        m.plan_creative(QUERY, request(), str::len).links_delivered,
        0
    );
    m.sleep_deep();
    assert_eq!(m.creative_stats().nights, 0);
}
#[test]
fn shallow_sleep_cannot_incubate_or_reward() {
    let mut p = profile();
    p.deep_min_hours = 1000;
    p.deep_min_charge = 1000.;
    let mut m = SelectiveMemory::new(p);
    m.set_creative_dynamics(CreativeDynamics::all()).unwrap();
    populate(&mut m);
    let before = m.creative_stats();
    m.sleep();
    assert_eq!(m.creative_stats(), before);
}

#[test]
fn cycles_are_independent_bounded_durable_and_do_not_self_reward() {
    let path = std::env::temp_dir().join(format!("creative-cycles-{}.sqlite", std::process::id()));
    let mut m = SelectiveMemory::open_paged(&path, profile()).unwrap();
    m.set_memory_profile(selmem::MemoryProfile::Minimal)
        .unwrap();
    populate(&mut m);
    assert!(m.incubate_creative(1).is_err());
    m.set_creative_dynamics(CreativeDynamics::all()).unwrap();
    m.seed_creative_expectations().unwrap();
    assert_eq!(m.seed_creative_levels().unwrap(), 4);
    let snap = |m: &SelectiveMemory| {
        (
            m.clock.jump,
            m.store.traces.len(),
            m.store.archives.len(),
            m.store.axioms.len(),
            m.store
                .traces
                .iter()
                .map(|(id, t)| {
                    (
                        id.clone(),
                        (
                            t.gist.clone(),
                            t.operations.len(),
                            t.rehearsals,
                            t.last_recalled_at,
                        ),
                    )
                })
                .collect::<std::collections::BTreeMap<_, _>>(),
        )
    };
    let before = snap(&m);
    let r = m.incubate_creative(100).unwrap();
    assert_eq!(r.cycles, 100);
    assert!(r.added > 0 && r.added <= 6400 && r.retained <= 6 && r.examined <= 819200);
    let state = m.creative_stats();
    assert_eq!(
        (state.cycles, state.nights, state.trials, state.observations),
        (100, 0, 0, 4)
    );
    let variants = [
        None,
        Some(Default::default()),
        Some(selmem::CreativeStrategy::all()),
    ];
    let plans = m.plan_creative_series(QUERY, request(), &variants, str::len);
    assert_eq!(
        plans[1].output.context.text,
        m.plan_creative(QUERY, request(), str::len)
            .output
            .context
            .text
    );
    assert!(plans[0].intent.is_none());
    let components = plans[2].intent.as_ref().unwrap().surprise_components();
    assert!(components[0].is_some() && components[2].is_some() && components[3].is_some());
    assert!(components[4].is_none());
    assert_eq!(m.creative_stats(), state);
    assert_eq!(before, snap(&m));
    m.checkpoint_paged().unwrap();
    drop(m);
    let mut m = SelectiveMemory::open_paged(&path, profile()).unwrap();
    assert_eq!(m.creative_stats(), state);
    assert_eq!(m.seed_creative_levels().unwrap(), 4);
    let repeat = m.plan_creative_with(QUERY, request(), selmem::CreativeStrategy::all(), str::len);
    assert_eq!(repeat.intent.unwrap().surprise_components(), components);
    let expiry = m.incubate_creative(40).unwrap();
    assert!(expiry.forgotten > 0);
    assert_eq!(m.creative_stats().trials, 0);
    drop(m);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn a_large_window_never_exceeds_its_pair_and_retention_limits() {
    let path = std::env::temp_dir().join(format!("creative-many-{}.sqlite", std::process::id()));
    let mut m = SelectiveMemory::open_paged(&path, profile()).unwrap();
    m.set_creative_dynamics(CreativeDynamics::all()).unwrap();
    seed(&mut m, 2);
    let originals: Vec<_> = m.store.traces.values().cloned().collect();
    for i in 0..1100 {
        let mut t = originals[i % 2].clone();
        t.id = format!("duplicate-{i}");
        t.observation_id = Some(format!("event-{i}"));
        t.archive_id = None;
        t.core.push_str(&format!(" {i}"));
        m.store.traces.insert(t.id.clone(), t);
    }
    let report = m.incubate_creative(1).unwrap();
    assert_eq!((report.examined, report.added), (8192, 64));
    let r = m.incubate_creative(33).unwrap();
    assert!(r.retained > 2049 && r.retained <= 2176);
    let expected = m.creative_stats();
    m.checkpoint_paged().unwrap();
    drop(m);
    let m = SelectiveMemory::open_paged(&path, profile()).unwrap();
    assert_eq!(m.creative_stats(), expected);
    drop(m);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn strategy_is_opt_in_and_does_not_override_a_tiny_budget() {
    let mut m = SelectiveMemory::new(profile());
    m.set_memory_profile(selmem::MemoryProfile::Minimal)
        .unwrap();
    populate(&mut m);
    m.set_creative_dynamics(CreativeDynamics::all()).unwrap();
    m.seed_creative_expectations().unwrap();
    m.incubate_creative(10).unwrap();
    let strategy = selmem::CreativeStrategy::all();
    for budget in [0, 30, 160, 360, 600, 900, 1300, 1600] {
        let plan = m.plan_creative_with(
            QUERY,
            CreativeRequest {
                budget,
                ..request()
            },
            strategy,
            str::len,
        );
        let c = &plan.output.context;
        assert!(c.text.len() <= budget);
        assert!(
            plan.activation.admitted <= 12 && plan.activation.delivered <= plan.activation.admitted
        );
        if let Some(i) = plan.intent {
            for (&n, id) in i.notes().iter().zip(&i.hypothesis().sources) {
                assert!(c
                    .selected
                    .iter()
                    .zip(&plan.delivered_ids)
                    .any(|(idx, k)| idx + 1 == n && k == id));
            }
        }
    }
    m.set_creative_dynamics(Default::default()).unwrap();
    let plan = m.plan_creative_with(QUERY, request(), strategy, str::len);
    assert_eq!(plan.activation.triggered, 0);
    assert_eq!(
        plan.output.context.text,
        m.plan_creative(QUERY, request(), str::len)
            .output
            .context
            .text
    );
}

#[test]
fn pair_judgment_follows_admitted_trials_and_is_session_local() {
    let path = std::env::temp_dir().join(format!("pair-credit-{}.vault", std::process::id()));
    let mut m = SelectiveMemory::new(profile());
    populate(&mut m);
    let intent = m.plan_creative(QUERY, request(), str::len).intent.unwrap();
    let ids = intent.hypothesis().sources.clone();
    m.set_pair_judgment(true).unwrap();
    assert!(m
        .bind_pair_trial("plate-experiment", "a", ids.clone())
        .is_err());
    assert!(trial(&mut m, &intent, "a", true).unwrap());
    assert!(m
        .bind_pair_trial("plate-experiment", "a", [ids[1].clone(), ids[0].clone()])
        .is_err());
    assert!(m
        .bind_pair_trial("plate-experiment", "a", ids.clone())
        .is_ok());
    assert_eq!(m.creative_stats().trials, 1);
    let on = m.plan_creative(QUERY, request(), str::len);
    assert!(on
        .pair_alternatives
        .iter()
        .any(|(pair, w)| pair == &ids && *w > 1.));
    m.path = Some(path.clone());
    m.save().unwrap();
    let mut restored = SelectiveMemory::open(&path, profile()).unwrap();
    std::fs::remove_file(path).unwrap();
    assert!(restored
        .plan_creative(QUERY, request(), str::len)
        .pair_alternatives
        .is_empty());
    restored.set_pair_judgment(true).unwrap();
    restored
        .bind_pair_trial("plate-experiment", "a", ids)
        .unwrap();
    assert_eq!(
        restored
            .plan_creative(QUERY, request(), str::len)
            .pair_alternatives,
        on.pair_alternatives
    );
    restored.set_pair_judgment(false).unwrap();
    assert!(restored
        .plan_creative(QUERY, request(), str::len)
        .pair_alternatives
        .is_empty());
}
