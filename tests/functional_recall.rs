use selmem::{
    EncodeInput, EntityProfile, MemoryContext, MemoryContextOptions, MemoryProfile, SelectiveMemory,
};

const BRIEF: &str = "Design a museum display that conveys the rhythm of a distant river.";
const A: &str = "At the museum I felt a vibration travel along a taut wire behind a curtain.";
const B: &str = "At the river the current turned a rotating wheel that lifted a coloured paddle.";

fn book() -> SelectiveMemory {
    let mut p = EntityProfile::new("Studio");
    p.encode_threshold = 0.;
    p.max_recall = 8;
    let mut m = SelectiveMemory::new(p).detach_clock();
    m.set_memory_context_options(MemoryContextOptions {
        words: 1600,
        max_episodes: 8,
        episode_words: 64,
        ..Default::default()
    })
    .unwrap();
    m
}
fn add(m: &mut SelectiveMemory, id: &str, text: &str) -> String {
    let mut input = EncodeInput::observed(text, id);
    input.source = "journal";
    input.permanence = 0.85;
    input.self_relevance = 0.9;
    m.live_with_observed_excerpt(input, text)
        .unwrap()
        .trace_id
        .unwrap()
}
fn read(m: &mut SelectiveMemory, q: &str) -> MemoryContext {
    let d = m.open_mouth_readonly(q);
    let ctx = d.memory_reply().filtered_context();
    m.cancel_mouth(&d);
    ctx
}

#[test]
fn a_repeated_brief_cannot_replace_either_independent_observation() {
    let mut m = book();
    let a = add(&mut m, "hall", A);
    let b = add(&mut m, "bank", B);
    let brief = add(&mut m, "request", &format!("Client request. {BRIEF}"));
    let before = m.creative_stats();
    let c = read(&mut m, BRIEF);
    let pair = c.creative_pair.as_ref().unwrap();
    assert!(pair.contains(&a) && pair.contains(&b));
    assert!(c.episodes.iter().all(|e| e.trace_id != brief));
    let ws = c.creative_workspace.as_ref().unwrap();
    assert_eq!(&ws.source_ids[..2], pair);
    assert!(!ws.text.contains("These cues recur"));
    assert!(!ws.source_ids.contains(&brief));
    assert_eq!(before, m.creative_stats());
    assert_eq!(c.to_json(), read(&mut m, BRIEF).to_json());
    let small = c.filtered(&MemoryContextOptions {
        max_episodes: 1,
        ..Default::default()
    });
    assert!(small.creative_pair.is_none() && small.creative_workspace.is_none());
    assert!(m.suppress(&a));
    let c = read(&mut m, BRIEF);
    assert!(c.creative_pair.is_none());
    assert!(c.episodes.iter().all(|e| e.trace_id != a));
    assert!(c
        .creative_workspace
        .as_ref()
        .map_or(true, |w| !w.source_ids.contains(&a)));
}

#[test]
fn an_echo_is_still_available_to_factual_recall_and_minimal() {
    let mut m = book();
    let id = add(&mut m, "request", BRIEF);
    assert!(read(&mut m, BRIEF).episodes.is_empty());
    let question = "What was the museum display about the rhythm of a distant river?";
    let before = read(&mut m, question);
    assert!(before.episodes.iter().any(|e| e.trace_id == id));
    m.set_memory_profile(MemoryProfile::Minimal).unwrap();
    assert_eq!(before.to_json(), read(&mut m, question).to_json());
    assert!(read(&mut m, BRIEF)
        .episodes
        .iter()
        .any(|e| e.trace_id == id));
}

#[test]
fn repetition_cannot_take_a_second_seat() {
    let mut m = book();
    add(&mut m, "first", A);
    add(&mut m, "second", A);
    add(&mut m, "third", B);
    let c = read(&mut m, BRIEF);
    assert_eq!(c.episodes.iter().filter(|e| e.narrative == A).count(), 1);
    assert!(c.episodes.iter().any(|e| e.narrative == B));
}

fn candidate_score(m: &mut SelectiveMemory, id: &str) -> f32 {
    let d = m.open_mouth_readonly(BRIEF);
    let score = d
        .dump
        .candidates
        .iter()
        .find(|row| row.trace_id == id)
        .unwrap()
        .score;
    m.cancel_mouth(&d);
    score
}

#[test]
fn the_age_adjustment_requires_personal_support_and_respects_cuts() {
    let mut m = book();
    // Compare both profiles at the same instant even across a wall-clock tick.
    m.clock.origin_real = 4_000_000_000;
    let source = add(&mut m, "hall", A);
    let plain = add(
        &mut m,
        "shop",
        "The museum shop was closed when we arrived.",
    );
    add(&mut m, "cable", "Yesterday the museum had a broken wire.");
    add(&mut m, "sea", "Foam covered an empty beach.");
    add(&mut m, "night", "Owls appeared above pine trees.");
    m.advance_hours(24.0 * 80.0);
    let stored = m.store.traces[&source].access;
    let adaptive = candidate_score(&mut m, &source);
    let ordinary = candidate_score(&mut m, &plain);
    assert_eq!(m.store.traces[&source].access, stored);
    m.set_memory_profile(MemoryProfile::Minimal).unwrap();
    let minimal = candidate_score(&mut m, &source);
    assert!(minimal > 0. && minimal < adaptive);
    assert_eq!(ordinary, candidate_score(&mut m, &plain));
    m.set_memory_profile(MemoryProfile::Adaptive).unwrap();
    m.set_memory_context_options(MemoryContextOptions {
        creative_pairs: false,
        ..Default::default()
    })
    .unwrap();
    assert_eq!(minimal, candidate_score(&mut m, &source));
    m.set_memory_context_options(MemoryContextOptions::default())
        .unwrap();
    m.store.traces.get_mut(&source).unwrap().status = selmem::TraceStatus::Latent;
    let c = read(&mut m, BRIEF);
    assert!(!c.to_json().contains(&source));
}

fn audit(m: &mut SelectiveMemory, id: &str) -> selmem::recall::retrieve::AssociativePotential {
    let d = m.open_mouth_readonly(BRIEF);
    let p = d
        .dump
        .associative_potential
        .get(id)
        .cloned()
        .unwrap_or_default();
    m.cancel_mouth(&d);
    p
}

#[test]
fn the_same_words_learn_different_links_from_different_lives() {
    fn life(paired: bool) -> (SelectiveMemory, String, String) {
        let mut m = book();
        let id = add(&mut m, "first", "I found a velorin beside the museum.");
        add(
            &mut m,
            "other",
            "Our museum held an evening for collectors.",
        );
        let changed = add(
            &mut m,
            "second",
            if paired {
                "The museum kept a velorin."
            } else {
                "The museum kept a noriva."
            },
        );
        add(
            &mut m,
            "third",
            if paired {
                "The bakery kept a noriva."
            } else {
                "The bakery kept a velorin."
            },
        );
        add(&mut m, "fourth", "Sunflowers grow on the hillside.");
        (m, id, changed)
    }
    let (mut a, x, support) = life(true);
    let (mut b, y, _) = life(false);
    let p = audit(&mut a, &x);
    assert_eq!(p.detail, "velorin");
    assert_eq!(p.cue, "museum");
    assert_eq!(p.observations, 1);
    assert!(p.strength > 0.);
    assert_eq!(audit(&mut b, &y).strength, 0.);
    assert!(a.suppress(&support));
    assert_eq!(audit(&mut a, &x).strength, 0.);
}

#[test]
fn an_observation_cannot_support_itself_and_a_fixed_phrase_has_no_reach() {
    let mut m = book();
    let x = add(&mut m, "same", "The museum keeps a velorin.");
    add(&mut m, "other", "The bakery serves bread.");
    add(&mut m, "duplicate", "The museum keeps a velorin.");
    assert_eq!(audit(&mut m, &x).strength, 0.);
    add(&mut m, "third", "The museum also has a library.");
    assert!(audit(&mut m, &x).strength > 0.);
    let dup = m
        .store
        .traces
        .values()
        .find(|t| t.observation_id.as_deref() == Some("duplicate"))
        .unwrap()
        .id
        .clone();
    m.store.traces.get_mut(&dup).unwrap().observation_id = Some("same".into());
    assert_eq!(audit(&mut m, &x).strength, 0.);
}

#[test]
fn a_learned_edge_is_optional_decays_and_never_credits_a_preview() {
    let mut m = book();
    let a = add(&mut m, "station", A);
    let b = add(&mut m, "bank", B);
    m.set_associations(true, false);
    let now = m.clock.now();
    m.store.associations.reinforce(
        &[
            (a.clone(), "station".into(), 1.),
            (b.clone(), "bank".into(), 1.),
        ],
        now,
    );
    assert_eq!(audit(&mut m, &a).co_recall, 0.);
    m.set_associations(true, true);
    let before = m.store.associations.encode();
    let p = audit(&mut m, &a);
    assert!(p.co_recall > 0.);
    assert_eq!(p.feedback, 0.);
    assert_eq!(before, m.store.associations.encode());
    m.advance_hours(24. * 30.);
    assert!(audit(&mut m, &a).co_recall < p.co_recall);
    assert!(m.suppress(&b));
    assert_eq!(audit(&mut m, &a).co_recall, 0.);
}

#[test]
fn learned_links_cite_the_agents_own_details_and_survive_reopening() {
    let mut m = book();
    add(
        &mut m,
        "north",
        "A velorin was exhibited inside the museum.",
    );
    add(&mut m, "west", "The river carried a senaro past farms.");
    add(
        &mut m,
        "south",
        "At noon a museum visitor brought her velorin.",
    );
    add(
        &mut m,
        "east",
        "I collected another senaro down by the river.",
    );
    add(&mut m, "extra", "The museum acquired a library.");
    add(&mut m, "flow", "A river ran below cliffs.");
    let c = read(&mut m, BRIEF);
    let text = &c.creative_workspace.as_ref().unwrap().text;
    assert!(
        text.contains("‘museum’ with ‘velorin’") && text.contains("‘river’ with ‘senaro’"),
        "{text}"
    );
    let path = std::env::temp_dir().join(format!("personal-links-{}.vault", std::process::id()));
    m.path = Some(path.clone());
    m.save().unwrap();
    let mut restored = SelectiveMemory::open(&path, EntityProfile::new("Studio")).unwrap();
    restored
        .set_memory_context_options(MemoryContextOptions {
            words: 1600,
            max_episodes: 8,
            episode_words: 64,
            ..Default::default()
        })
        .unwrap();
    let c2 = read(&mut restored, BRIEF);
    assert_eq!(text, &c2.creative_workspace.unwrap().text);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn a_new_interpretation_cannot_corroborate_itself() {
    let mut m = book();
    let x = add(&mut m, "original", "A velorin floated on the river.");
    add(&mut m, "other", "The museum had a collection of glass.");
    add(&mut m, "extra", "The rabbits escaped again.");
    assert!(m.reinterpret(&x, "An idea for a museum display."));
    assert_eq!(audit(&mut m, &x).reinterpretation, 0.);
    let support = add(&mut m, "independent", "The museum borrowed a velorin.");
    let p = audit(&mut m, &x);
    assert!(p.reinterpretation > 0.);
    assert_eq!(p.cue, "museum");
    assert_eq!(p.detail, "velorin");
    assert!(m.suppress(&support));
    assert_eq!(audit(&mut m, &x).reinterpretation, 0.);
}

#[test]
fn action_roles_follow_accepted_tradeoffs_across_unrelated_vocabulary() {
    use selmem::{ActionChoice, ActionEffect};
    for flipped in [false, true] {
        let mut m = book();
        m.clock.origin_real = 4_000_000_000;
        let mut record = |action: &str, outcome: &str, benefit: &str| {
            let text = format!("{action}. {outcome}.");
            let mut input = EncodeInput::observed(&text, &text);
            input.source = "studio";
            input.permanence = 0.95;
            input.self_relevance = 0.95;
            let choice = ActionChoice {
                benefit: benefit.into(),
                cost: "time".into(),
                alternative: "waiting".into(),
                accepted: true,
            };
            m.record_action_result(
                input,
                "performance",
                ActionEffect::new(action, outcome),
                Some(choice),
                &text,
            )
            .unwrap()
            .trace_id
            .unwrap()
        };
        let a = record("Opening museum shutters", "a pulsing pattern", "attention");
        let b = record(
            "Tuning copper bells",
            "resonant chords",
            if flipped { "comfort" } else { "attention" },
        );
        let c = record(
            "Sliding velvet curtains",
            "soft shadows",
            if flipped { "attention" } else { "comfort" },
        );
        let q = "Design a museum display about the shutters.";
        let fact = "What happened after opening museum shutters?";
        let before = read(&mut m, fact).to_json();
        m.set_associative_search(true, true).unwrap();
        assert_eq!(before, read(&mut m, fact).to_json());
        let target = if flipped { c } else { b };
        let ctx = read(&mut m, q);
        assert_eq!(
            ctx.creative_pair,
            Some([a, target.clone()]),
            "{}",
            ctx.to_json()
        );
        assert!(ctx
            .creative_workspace
            .unwrap()
            .text
            .contains("carry the shared relationship"));
        assert!(m.suppress(&target));
        assert!(!read(&mut m, q)
            .to_json()
            .contains("carry the shared relationship"));
    }
}

#[test]
fn narrative_partner_follows_continuations_with_the_same_bag_of_words() {
    use selmem::NarrativeSearch;
    for swap in [false, true] {
        let mut m = book();
        m.clock.origin_real = 4_000_000_000;
        let a = add(
            &mut m,
            "hall",
            "When museum shutters opened, white spots danced.",
        );
        let b = add(
            &mut m,
            "sound",
            "The copper bells resonated and birds scattered.",
        );
        let c = add(
            &mut m,
            "motion",
            "Blue ribbons floated and spectators applauded.",
        );
        for (i, s) in [
            "The sails turned and ropes snapped.",
            "The clouds thickened and streets darkened.",
            "The conductor paused and players rested.",
            "The train stopped and passengers departed.",
            "The handle broke and water spilled.",
            "The ice melted and rivers flooded.",
            "When shutters moved, lanterns flashed brightly.",
            "When shutters closed, mirrors flashed briefly.",
        ]
        .iter()
        .enumerate()
        {
            add(&mut m, &format!("scene-{i}"), s);
        }
        let mut tails = [
            "lights flashed outside",
            "screens flashed again",
            "guests danced slowly",
            "children danced nearby",
        ];
        if swap {
            tails.rotate_left(2);
        }
        for (i, (start, end)) in [
            "bells sounded",
            "bells chimed",
            "ribbons twisted",
            "ribbons fluttered",
        ]
        .into_iter()
        .zip(tails)
        .enumerate()
        {
            add(
                &mut m,
                &format!("event-{i}"),
                &format!("When {start}, {end}."),
            );
        }
        let query = "Design a museum display about white silhouettes.";
        let fact = "What happened at the museum?";
        let before = read(&mut m, fact).to_json();
        m.set_associative_search(true, true).unwrap();
        m.set_narrative_search(NarrativeSearch::SharedOnly).unwrap();
        let stats = m.creative_stats();
        let weak = read(&mut m, "Design a museum display about silhouettes.");
        assert!(weak.creative_workspace.is_none());
        let ctx = read(&mut m, query);
        let target = if swap { c } else { b };
        assert_eq!(
            ctx.creative_pair,
            Some([a, target.clone()]),
            "{}",
            ctx.to_json()
        );
        let ws = ctx.creative_workspace.as_ref().unwrap();
        assert!(ws
            .text
            .contains("Could the two processes lead to a similar result"));
        assert_eq!(before, read(&mut m, fact).to_json());
        assert_eq!(stats, m.creative_stats());
        assert!(m.suppress(&target));
        assert!(!read(&mut m, query).to_json().contains(&target));
    }
}

#[test]
fn propagated_recall_reaches_beyond_nomination_without_changing_the_ranking() {
    use selmem::NarrativeSearch;
    let mut m = book();
    m.clock.origin_real = 4_000_000_000;
    // Unrelated zero-anchor observations sort before the two distant stories.
    for i in 0..270 {
        add(
            &mut m,
            &format!("note-{i}"),
            &format!("A distant cart carried parcels to depot {i}."),
        );
    }
    for (i, text) in [
        "When curtains parted, lanterns flashed brightly.",
        "When curtains swayed, mirrors flashed briefly.",
        "When cymbals clashed, lights flashed outside.",
        "When cymbals rang, screens flashed again.",
        "The clouds thickened and streets darkened.",
        "The wind changed and leaves rustled.",
        "The conductor paused and players rested.",
        "The train stopped and passengers departed.",
        "The handle broke and water spilled.",
        "The ice melted and rivers flooded.",
    ]
    .iter()
    .enumerate()
    {
        add(&mut m, &format!("example-{i}"), text);
    }
    let a = add(
        &mut m,
        "anchor",
        "When museum curtains opened, white spots danced.",
    );
    let b = add(
        &mut m,
        "remote",
        "When copper cymbals resonated, birds scattered.",
    );
    let query = "Design a museum display about white silhouettes.";
    let fact = "What happened at the museum?";
    m.set_associative_search(true, true).unwrap();
    m.set_narrative_search(NarrativeSearch::Learned).unwrap();
    let before = read(&mut m, fact).to_json();
    let original = m.open_mouth_readonly(query);
    let ordinary = original.memory_reply().filtered_context();
    m.cancel_mouth(&original);
    let stats = m.creative_stats();
    m.set_associative_propagation(true).unwrap();
    let draft = m.open_mouth_readonly(query);
    assert!(m.set_associative_propagation(false).is_err());
    assert!(draft
        .dump
        .candidates
        .iter()
        .map(|r| (&r.trace_id, r.score))
        .eq(original
            .dump
            .candidates
            .iter()
            .map(|r| (&r.trace_id, r.score))));
    let rank = draft
        .dump
        .candidates
        .iter()
        .filter(|r| r.is_eligible() || r.anchor == 0.)
        .position(|r| r.trace_id == b)
        .unwrap();
    let context = draft.memory_reply().filtered_context();
    m.cancel_mouth(&draft);
    assert!(rank >= 256, "zero-based partner position {rank}");
    let pair = [a, b.clone()];
    assert_ne!(ordinary.creative_pair.as_ref(), Some(&pair));
    assert_eq!(context.creative_pair.as_ref(), Some(&pair));
    assert_eq!(
        &context.creative_workspace.as_ref().unwrap().source_ids[..2],
        &pair
    );
    assert_eq!(before, read(&mut m, fact).to_json());
    assert_eq!(stats, m.creative_stats());
    m.set_associative_search(false, true).unwrap();
    assert_ne!(read(&mut m, query).creative_pair.as_ref(), Some(&pair));
    m.set_associative_search(true, true).unwrap();
    m.set_associative_propagation(false).unwrap();
    assert_eq!(ordinary.to_json(), read(&mut m, query).to_json());
    m.set_associative_propagation(true).unwrap();
    assert!(m.suppress(&b));
    assert!(!read(&mut m, query).to_json().contains(&b));
}

#[test]
fn downstream_evidence_is_scoped_revocable_and_creative_only() {
    let mut m = book();
    m.clock.origin_real = 4_000_000_000;
    let a = add(
        &mut m,
        "anchor",
        "When museum curtains moved, colored shadows danced.",
    );
    let b = add(
        &mut m,
        "remote",
        "When copper cymbals turned, pigeons scattered.",
    );
    for (i, text) in [
        "When curtains parted, lanterns flashed.",
        "When curtains swayed, lanterns flashed.",
        "When cymbals sounded, fabric tightened.",
        "When cymbals rang, fabric tightened.",
        "The wind changed and leaves rustled.",
        "The conductor paused and players rested.",
        "The ice melted and rivers flooded.",
        "When lanterns flashed indoors, windows opened.",
        "When fabric tightened outside, windows opened.",
        "When lanterns flashed nearby, radios crackled.",
        "When fabric tightened yesterday, radios never crackled.",
    ]
    .iter()
    .enumerate()
    {
        add(&mut m, &format!("sample-{i}"), text);
    }
    let trial = "When fabric tightened downtown, radios crackled.";
    let mut outside = EncodeInput::observed(trial, "foreign");
    outside.source = "journal";
    outside.personal.context = "another workshop".into();
    assert!(m.live_with(outside).kept);
    m.set_associative_search(true, true).unwrap();
    m.set_associative_propagation(true).unwrap();
    m.set_narrative_search(selmem::NarrativeSearch::Learned)
        .unwrap();
    m.set_functional_equivalence(true).unwrap();
    let query = "Design a museum display about colored shadows.";
    let fact = "What happened at the museum?";
    let indirect = |c: &MemoryContext| {
        c.creative_workspace.as_ref().is_some_and(|ws| {
            ws.text
                .contains("Could different outcomes play the same role")
        })
    };
    assert!(!indirect(&read(&mut m, query)));
    let last = add(
        &mut m,
        "support",
        "When fabric tightened uphill, radios crackled.",
    );
    m.set_functional_equivalence(false).unwrap();
    let original = read(&mut m, query);
    assert!(!indirect(&original));
    let factual = read(&mut m, fact).to_json();
    let stats = m.creative_stats();
    m.set_functional_equivalence(true).unwrap();
    let draft = m.open_mouth_readonly(query);
    assert!(m.set_functional_equivalence(false).is_err());
    let ctx = draft.memory_reply().filtered_context();
    m.cancel_mouth(&draft);
    assert!(indirect(&ctx), "{}", ctx.to_json());
    assert_eq!(ctx.creative_pair, Some([a, b]));
    assert_eq!(read(&mut m, fact).to_json(), factual);
    assert_eq!(stats, m.creative_stats());
    m.set_functional_equivalence(false).unwrap();
    assert_eq!(original.to_json(), read(&mut m, query).to_json());
    m.set_functional_equivalence(true).unwrap();
    assert!(m.suppress(&last));
    assert!(!indirect(&read(&mut m, query)));
}
