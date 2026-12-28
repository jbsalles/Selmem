use selmem::{Channel, EncodeInput, EntityProfile, SelectiveMemory, TraceStatus};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "selmem-page-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
    fn db(&self) -> PathBuf {
        self.0.join("memory.db")
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn profile() -> EntityProfile {
    EntityProfile::new("disk")
}
fn admit(m: &mut SelectiveMemory, text: &str) -> String {
    let mut ev = EncodeInput::new(text);
    ev.channel = Channel::World;
    ev.permanence = 1.0;
    m.live_with(ev).trace_id.expect("fixture admitted")
}

#[test]
fn cold_rows_are_lazy_and_dirty_pages_survive_checkpoint() {
    let dir = Fixture::new();
    let path = dir.db();
    let mut m = SelectiveMemory::open_paged(&path, profile())
        .unwrap()
        .detach_clock();
    let a = admit(&mut m, "Cobalt lantern illuminated the gallery.");
    let b = admit(&mut m, "Silver compass was inspected by the curator.");
    let expected_archive = m.audit(&a).unwrap().to_owned();
    {
        let t = m.store.traces.get_mut(&a).unwrap();
        t.status = TraceStatus::Cold;
        t.cues.push("unique-cue".into());
    }
    m.store.traces.get_mut(&b).unwrap().status = TraceStatus::Myth;
    m.checkpoint_paged().unwrap();
    assert_eq!(m.store.traces.len(), 2);
    assert_eq!(m.store.traces.resident_len(), 0);
    assert_eq!(m.store.archives.resident_len(), 0);
    drop(m);

    let mut m = SelectiveMemory::open_paged(&path, profile()).unwrap();
    assert_eq!(m.store.traces.resident_len(), 0);
    assert_eq!(m.store.archives.resident_len(), 0);
    assert!(m.store.traces.contains_key(&a));
    let t = m.store.traces.try_get(&a).unwrap().unwrap();
    assert_eq!(t.status, TraceStatus::Cold);
    assert!(t.cues.contains(&"unique-cue".to_string()));
    assert!(t.operations.iter().any(|o| o.kind == "encode"));
    assert_eq!(m.store.traces.resident_len(), 1);
    assert_eq!(m.store.archives.resident_len(), 0);
    assert_eq!(m.audit(&a).unwrap(), expected_archive);
    assert_eq!(m.store.archives.resident_len(), 1);
    m.store.traces.get_mut(&a).unwrap().gist = "A revised lived gist.".into();
    m.evict_cold_reads();
    assert_eq!(
        m.store.traces.resident_len(),
        1,
        "unsaved mutation cannot be evicted"
    );
    m.checkpoint_paged().unwrap();
    assert_eq!(m.store.traces.resident_len(), 0);
    drop(m);
    let exact = SelectiveMemory::open(&path, profile()).unwrap();
    assert_eq!(exact.store.traces[&a].gist, "A revised lived gist.");
    assert_eq!(exact.store.traces[&b].status, TraceStatus::Myth);
    assert_eq!(exact.audit(&a).unwrap(), expected_archive);
}

#[test]
fn checkpoint_repages_changes_committed_by_multiple_plain_saves() {
    let dir = Fixture::new();
    let path = dir.db();
    let mut m = SelectiveMemory::open_paged(&path, profile()).unwrap();
    let a = admit(&mut m, "Cobalt lantern illuminated the gallery.");
    let b = admit(&mut m, "Silver compass was inspected by the curator.");
    let a_archive = m.store.traces[&a].archive_id.clone().unwrap();
    let b_archive = m.store.traces[&b].archive_id.clone().unwrap();
    m.checkpoint_paged().unwrap();
    assert_eq!(m.store.traces.resident_len(), 2);
    assert_eq!(m.store.archives.resident_len(), 0);

    m.store.traces.get_mut(&a).unwrap().status = TraceStatus::Cold;
    m.store.archives.get_mut(&a_archive).unwrap().core = "First archive core".into();
    m.save().unwrap();
    m.store.traces.get_mut(&b).unwrap().status = TraceStatus::Myth;
    m.store.archives.get_mut(&b_archive).unwrap().core = "Second archive core".into();
    m.save().unwrap();
    assert_eq!(m.store.traces.resident_len(), 2);
    assert_eq!(m.store.archives.resident_len(), 2);

    m.checkpoint_paged().unwrap();
    assert_eq!(m.store.traces.resident_len(), 0);
    assert_eq!(m.store.archives.resident_len(), 0);
    drop(m);
    let m = SelectiveMemory::open_paged(&path, profile()).unwrap();
    assert_eq!(m.store.traces[&a].status, TraceStatus::Cold);
    assert_eq!(m.store.traces[&b].status, TraceStatus::Myth);
    assert_eq!(m.store.archives[&a_archive].core, "First archive core");
    assert_eq!(m.store.archives[&b_archive].core, "Second archive core");
}

#[test]
fn paged_factual_turn_matches_exact_evidence_and_subject_selection() {
    use selmem::{Attribution, RecallIntent};

    let dir = Fixture::new();
    let path = dir.db();
    let mut book = SelectiveMemory::open_paged(&path, profile()).unwrap();
    let mira = admit(&mut book, "Cobalt lantern illuminated the gallery.");
    let caro = admit(&mut book, "Silver compass was inspected by the curator.");
    let suppressed = admit(&mut book, "Copper cable tied the wooden packages together.");
    for (id, name, day) in [
        (&mira, "Mira", 6),
        (&caro, "Caro", 11),
        (&suppressed, "Mira", 13),
    ] {
        let trace = book.store.traces.get_mut(id).unwrap();
        trace.status = TraceStatus::Cold;
        trace.attribution = Attribution::External;
        trace.gist = format!("{name} said: A rhodonite seal reached Arles on {day} March 1888.");
        trace.core = "A retained shipping report.".into();
        trace.suppressed = id == &suppressed;
    }
    book.checkpoint_paged().unwrap();
    drop(book);

    let mut paged = SelectiveMemory::open_paged(&path, profile()).unwrap();
    let mut exact = SelectiveMemory::open(&path, profile()).unwrap();
    let query = "When did Mira say the rhodonite seal reached Arles?";
    let actual = paged.open_mouth_with_intent(query, RecallIntent::Factual);
    let expected = exact.open_mouth_with_intent(query, RecallIntent::Factual);
    assert_eq!(actual.dump.selected, vec![mira]);
    assert_eq!(actual.dump.selected, expected.dump.selected);
    assert_eq!(
        actual.memory_context.to_json(),
        expected.memory_context.to_json()
    );
}

#[test]
fn paged_reading_keeps_supported_dispositions_outside_the_top_marks() {
    use selmem::core::model::{Bearer, IdentityAxiom, LossKind, StakeKind};
    use selmem::recall::reading::ReadingProfile;
    use selmem::{Attribution, AxiomLayer};

    let dir = Fixture::new();
    let path = dir.db();
    let mut book = SelectiveMemory::open_paged(&path, profile()).unwrap();
    let mut ids = Vec::new();
    for (n, event) in [
        "Copper cable tied the wooden packages together.",
        "Cobalt lantern illuminated the gallery.",
        "Silver compass was inspected by the curator.",
        "Indigo ink soaked through a handwritten label.",
        "Yesterday a bicycle blocked the delivery door.",
        "A quiet rain softened shadows along the rooftop.",
    ]
    .into_iter()
    .enumerate()
    {
        let id = admit(&mut book, event);
        let trace = book.store.traces.get_mut(&id).unwrap();
        trace.status = TraceStatus::Cold;
        trace.channel = Channel::Selfhood;
        trace.attribution = Attribution::Internal;
        trace.valence = n as f32 * 0.1;
        trace.self_relevance = 0.85;
        ids.push(id);
    }
    let statement = "I keep the receipts from small inspections.";
    book.store.add_axiom(IdentityAxiom {
        id: "ax_paged_reading".into(),
        statement: statement.into(),
        support_trace_ids: ids[..2].to_vec(),
        valence: 0.1,
        strength: 0.8,
        created_at: 4_000_000_000,
        superseded_by: None,
        schema: None,
        layer: AxiomLayer::Belief,
        stake_kind: StakeKind::None,
        bearer: Bearer::Self_,
        loss_kind: LossKind::None,
        stake_mark: String::new(),
    });
    book.checkpoint_paged().unwrap();
    drop(book);

    let paged = SelectiveMemory::open_paged(&path, profile()).unwrap();
    let exact = SelectiveMemory::open(&path, profile()).unwrap();
    let query = "How would you approach a workshop inspection?";
    let actual = ReadingProfile::for_query(&paged.store, &paged.mood, query, &[]);
    let expected = ReadingProfile::for_query(&exact.store, &exact.mood, query, &[]);
    assert_eq!(actual.render(), expected.render());
    assert_eq!(actual.axioms, [statement]);
}

#[test]
fn concurrent_generation_change_is_not_an_absent_trace() {
    let dir = Fixture::new();
    let path = dir.db();
    let mut m = SelectiveMemory::open_paged(&path, profile())
        .unwrap()
        .detach_clock();
    let a = admit(&mut m, "Cobalt lantern illuminated the gallery.");
    m.store.traces.get_mut(&a).unwrap().status = TraceStatus::Cold;
    m.checkpoint_paged().unwrap();
    let mut other = SelectiveMemory::open(&path, profile()).unwrap();
    other.store.traces.get_mut(&a).unwrap().gist = "Another writer.".into();
    other.save().unwrap();
    assert!(m.store.traces.try_get(&a).is_err());
    assert!(m.store.traces.contains_key(&a));
    assert!(m.checkpoint_paged().is_err());
}

#[test]
fn deep_sleep_resumes_after_each_checkpoint_and_marks_completion_once() {
    let dir = Fixture::new();
    let path = dir.db();
    let mut m = SelectiveMemory::open_paged(&path, profile())
        .unwrap()
        .detach_clock();
    let mut ids = Vec::new();
    for i in 0..5 {
        let id = admit(&mut m, &format!("Warehouse parcel number {i}."));
        let t = m.store.traces.get_mut(&id).unwrap();
        t.status = TraceStatus::Cold;
        t.last_consolidated_at = None;
        ids.push(id);
    }
    m.checkpoint_paged().unwrap();
    let mut total_weather_units = 0;
    let mut completed = false;
    let mut phases = Vec::new();
    for _ in 0..100 {
        let report = m.sleep_step(1, true).unwrap();
        phases.push(report.phase);
        if report.phase == "weather" {
            assert!(report.processed <= 1);
            total_weather_units += report.processed;
        }
        let done = report.completed;
        assert_eq!(m.sleep_in_progress(), !done);
        if !done {
            assert!(m.store.last_deep_at.is_none());
        }
        drop(m);
        m = SelectiveMemory::open_paged(&path, profile()).unwrap();
        assert_eq!(m.sleep_in_progress(), !done);
        if done {
            completed = true;
            break;
        }
    }
    assert!(completed, "a finite queue must drain");
    assert_eq!(total_weather_units, ids.len());
    assert_eq!(
        phases.iter().filter(|p| **p == "self-index").count(),
        ids.len()
    );
    // World-only traces need weather but have no identity interpretation work.
    assert_eq!(phases.iter().filter(|p| **p == "ladder-index").count(), 1);
    assert!(phases.contains(&"ladder-family"));
    assert!(phases.contains(&"ladder-trait"));
    assert!(m.store.last_deep_at.is_some());
    for id in ids {
        assert!(m
            .store
            .traces
            .get(&id)
            .unwrap()
            .last_consolidated_at
            .is_some());
    }
}

#[test]
fn self_revision_uses_cross_schema_evidence_and_resumes_without_double_counting() {
    use selmem::{Attribution, SelfMemory, SelfRole};
    let dir = Fixture::new();
    let path = dir.db();
    let mut m = SelectiveMemory::open_paged(&path, profile()).unwrap();
    m.profile.encode_threshold = 0.0;
    let mut belief = EncodeInput::new("I expect Alice to keep promises.");
    belief.attribution = Attribution::Internal;
    belief.schema = Some("trust".into());
    belief.personal = SelfMemory {
        role: SelfRole::Belief,
        context: "trust".into(),
        expectation: "Alice keeps promises.".into(),
        certainty: 0.7,
        importance: 0.8,
        ..SelfMemory::default()
    };
    let belief = m.live_with(belief).trace_id.unwrap();
    for i in 0..4 {
        let origin = format!("trial-{i}");
        let mut input = EncodeInput::observed("Alice broke the promise.", &origin);
        input.schema = Some(format!("unrelated-{i}"));
        input.permanence = 1.0;
        let id = m.live_with(input).trace_id.unwrap();
        let trace = m.store.traces.get_mut(&id).unwrap();
        trace.status = TraceStatus::Cold;
        trace.access = 1.0;
        trace.personal.appraisal.supports.clear();
        trace.personal.appraisal.contradicts = vec![belief.clone()];
    }
    m.checkpoint_paged().unwrap();

    let mut reference = SelectiveMemory::open(&path, profile()).unwrap();
    selmem::core::self_model::consolidate(
        &mut reference.store,
        &selmem::RuleNarrator,
        &selmem::HashEmbedder,
    );
    let expected = reference.store.traces[&belief].personal.clone();
    assert_eq!(expected.counter_ids.len(), 4);
    assert!(expected.certainty < 0.7);

    for _ in 0..100 {
        let step = m.sleep_step(1, true).unwrap();
        let self_done = step.phase == "self-bootstrap" && step.remaining == 0;
        drop(m);
        m = SelectiveMemory::open_paged(&path, profile()).unwrap();
        if self_done {
            assert_eq!(m.store.traces[&belief].personal, expected);
            return;
        }
    }
    panic!("self-model stages did not drain");
}

fn axiom_signature(m: &SelectiveMemory) -> Vec<String> {
    let mut signatures: Vec<_> = m
        .store
        .axioms
        .values()
        .map(|a| {
            let mut ids = a.support_trace_ids.clone();
            ids.sort();
            format!(
                "{:?}|{:?}|{}|{}|{}|{:?}",
                a.layer,
                a.schema,
                a.stake_mark,
                a.strength.to_bits(),
                a.valence.to_bits(),
                ids
            )
        })
        .collect();
    signatures.sort();
    signatures
}

#[test]
fn incremental_ladder_matches_complete_families_and_trait_promotion() {
    use selmem::core::model::Bearer;
    use selmem::{Attribution, AxiomLayer};
    let dir = Fixture::new();
    let path = dir.db();
    let mut m = SelectiveMemory::open_paged(&path, profile()).unwrap();
    m.profile.encode_threshold = 0.0;
    for mark in ["project", "garden"] {
        for i in 0..3 {
            let origin = format!("{mark}-{i}");
            let mut input = EncodeInput::new("Alice opened the project.");
            input.observation_id = Some(&origin);
            input.permanence = 1.0;
            input.valence = 0.8;
            input.arousal = 0.9;
            input.self_relevance = 0.9;
            input.schema = Some("collaboration".into());
            let id = m.live_with(input).trace_id.expect("fixture admitted");
            let trace = m.store.traces.get_mut(&id).unwrap();
            trace.stake_mark = mark.into();
            trace.bearer = Bearer::Other;
            trace.attribution = Attribution::External;
            trace.status = TraceStatus::Cold;
        }
    }
    m.checkpoint_paged().unwrap();
    let mut expected = None;
    let mut family_steps = 0;
    for _ in 0..150 {
        let step = m.sleep_step(1, true).unwrap();
        if step.phase == "confab" && step.remaining == 0 {
            let mut reference = SelectiveMemory::open(&path, profile()).unwrap();
            selmem::dream::ladder::run(&mut reference.store, &selmem::RuleNarrator);
            assert!(reference
                .store
                .axioms
                .values()
                .any(|a| a.layer == AxiomLayer::Trait));
            expected = Some(axiom_signature(&reference));
        }
        if step.phase == "ladder-family" {
            family_steps += step.processed;
        }
        let ladder_done = step.phase == "ladder-decay" && step.remaining == 0;
        drop(m);
        m = SelectiveMemory::open_paged(&path, profile()).unwrap();
        if ladder_done {
            assert_eq!(family_steps, 2);
            assert_eq!(axiom_signature(&m), expected.unwrap());
            return;
        }
    }
    panic!("ladder stages did not drain");
}

#[test]
fn no_new_experiences_still_produce_autonomous_deep_sleep_and_rumination() {
    struct CountNarrator(std::sync::Arc<AtomicU64>);
    impl selmem::Narrator for CountNarrator {
        fn reconstruct(&self, t: &selmem::MemoryTrace, _: &selmem::Mood, _: &str) -> String {
            t.gist.clone()
        }
        fn distill_axiom(&self, _: &[&selmem::MemoryTrace]) -> Option<String> {
            None
        }
        fn rewrite(
            &self,
            _: &selmem::MemoryTrace,
            _: &[&selmem::MemoryTrace],
            _: &selmem::EntityProfile,
        ) -> Option<String> {
            self.0.fetch_add(1, Ordering::Relaxed);
            None
        }
    }

    let dir = Fixture::new();
    let path = dir.db();
    let calls = std::sync::Arc::new(AtomicU64::new(0));
    let mut m = SelectiveMemory::open_paged(&path, profile())
        .unwrap()
        .detach_clock()
        .with_narrator(Box::new(CountNarrator(calls.clone())));
    m.profile.encode_threshold = 0.0;
    let mut ids = Vec::new();
    for i in 0..5 {
        let text = format!("I inspected notebook number {i}.");
        let mut input = EncodeInput::new(&text);
        input.schema = Some(format!("notebook-{i}"));
        input.permanence = 0.7;
        let id = m.live_with(input).trace_id.unwrap();
        let t = m.store.traces.get_mut(&id).unwrap();
        // Make an ordinary, rewritable trace rather than a protected anchor.
        t.channel = Channel::Selfhood;
        t.attribution = selmem::Attribution::None;
        t.anchor = 0.0;
        t.valence = 0.0;
        t.self_relevance = 0.2;
        t.permanence = 0.7;
        t.status = TraceStatus::Cold;
        ids.push(id);
    }
    for _ in 0..200 {
        if m.sleep_step(16, true).unwrap().completed {
            break;
        }
    }
    assert!(!m.sleep_in_progress());
    let last = m.store.last_deep_at.unwrap();
    let initial_calls = calls.load(Ordering::Relaxed);
    assert!(initial_calls > 0);
    assert!(m.store.pending_night.is_empty());
    drop(m);

    let mut m = SelectiveMemory::open_paged(&path, profile())
        .unwrap()
        .with_narrator(Box::new(CountNarrator(calls.clone())));
    m.advance_hours(8.0 * 24.0);
    let mut weather = 0;
    let mut rewrite = 0;
    let mut completed = false;
    for _ in 0..200 {
        let report = m.sleep_step(16, false).unwrap();
        assert_eq!(report.kind, selmem::dream::NightKind::Deep);
        if report.phase == "self-index" {
            // The persistent catalog survived reopening: no full trace re-index.
            assert_eq!(report.processed, 0);
        }
        if report.phase == "weather" {
            weather += report.processed;
        }
        if report.phase == "rewrite" {
            rewrite += report.processed;
        }
        if report.completed {
            completed = true;
            break;
        }
    }
    assert!(completed);
    assert_eq!(weather, ids.len());
    assert_eq!(rewrite, ids.len());
    assert!(calls.load(Ordering::Relaxed) > initial_calls);
    assert!(m.store.last_deep_at.unwrap() > last);
}

#[test]
fn one_changed_proposition_does_not_rescan_every_self_family() {
    use selmem::{Attribution, SelfMemory, SelfRole};
    let dir = Fixture::new();
    let path = dir.db();
    let mut m = SelectiveMemory::open_paged(&path, profile())
        .unwrap()
        .detach_clock();
    m.profile.encode_threshold = 0.0;
    let mut ids = Vec::new();
    for i in 0..8 {
        let context = format!("context-{i}");
        let statement = format!("I expect observation {i} to recur.");
        let mut input = EncodeInput::new(&statement);
        input.schema = Some(context.clone());
        input.attribution = Attribution::Internal;
        input.permanence = 1.0;
        input.personal = SelfMemory {
            role: SelfRole::Belief,
            context,
            expectation: statement.clone(),
            certainty: 0.6,
            importance: 0.5,
            ..SelfMemory::default()
        };
        ids.push(m.live_with(input).trace_id.unwrap());
    }
    for _ in 0..300 {
        if m.sleep_step(64, true).unwrap().completed {
            break;
        }
    }
    assert!(!m.sleep_in_progress());
    m.store
        .traces
        .get_mut(&ids[7])
        .unwrap()
        .personal
        .expectation = "An updated expectation.".into();
    m.checkpoint_paged().unwrap();
    drop(m);
    let mut m = SelectiveMemory::open_paged(&path, profile()).unwrap();
    let mut revised = 0;
    let mut finished = false;
    for _ in 0..100 {
        let step = m.sleep_step(16, false).unwrap();
        if step.phase == "self-index" {
            assert_eq!(step.processed, 0);
        }
        if step.phase == "self-revise" {
            revised += step.processed;
        }
        if step.phase == "self-bootstrap" && step.remaining == 0 {
            finished = true;
            break;
        }
    }
    assert!(finished);
    // One invalidated proposition, plus the two autonomous audit slots.
    assert!(
        (1..=3).contains(&revised),
        "revised {revised} of 8 families"
    );
}
