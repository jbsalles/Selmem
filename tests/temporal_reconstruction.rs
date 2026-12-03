use selmem::recall::{PropositionLabel, PropositionScorer};
use selmem::{
    Attribution, EncodeInput, EntityProfile, MemoryContext, MemoryContextOptions, MemoryTrace,
    Mood, Narrator, RuleNarrator, SelectiveMemory,
};
use std::{fs, time::SystemTime};

const ARRIVAL: &str = "The recent arrival was a great pleasure because the wheatfield had enough colour and contrast to sustain the weight of the entire collection during the exhibition. Marin is mounting the wheatfield, and everything leaves for Brussels on 3 January.";

#[test]
fn a_date_survives_when_it_comes_after_the_gist_limit() {
    let mut memory = SelectiveMemory::new(EntityProfile::new("Correspondence")).detach_clock();
    let mut input = EncodeInput::new(ARRIVAL);
    input.source = "letter-arrival";
    input.attribution = Attribution::External;
    let id = memory.live_with(input).trace_id.unwrap();
    memory.store.archives.clear();

    let trace = &memory.store.traces[&id];
    let result = RuleNarrator.reconstruct(trace, &Mood::default(), "");
    assert!(
        result.contains("everything leaves for Brussels on 3 January"),
        "{result}"
    );
}

struct RevisingNarrator;

struct ContradictionScorer;

impl PropositionScorer for ContradictionScorer {
    fn score(&self, _: &str, _: &str) -> PropositionLabel {
        PropositionLabel::Contradict
    }

    fn name(&self) -> &str {
        "contradictory-dates"
    }
}

impl Narrator for RevisingNarrator {
    fn extract_core(&self, _: &str) -> Option<String> {
        Some("Marin is mounting the wheatfield.".into())
    }

    fn reconstruct(&self, _: &MemoryTrace, _: &Mood, _: &str) -> String {
        "Everything leaves for Brussels on 8 January.".into()
    }

    fn distill_axiom(&self, _: &[&MemoryTrace]) -> Option<String> {
        None
    }
}

#[test]
fn live_recall_uses_the_source_date_instead_of_a_narrator_revision() {
    let mut memory = SelectiveMemory::new(EntityProfile::new("Correspondence"))
        .with_narrator(Box::new(RevisingNarrator));
    let id = memory.live(ARRIVAL).trace_id.unwrap();
    let trace = &memory.store.traces[&id];
    assert!(trace.core.contains("on 3 January"));
    let original_gist = trace.gist.clone();

    let recalls = memory.remember("wheatfield mounting leaves Brussels January");
    let recall = recalls.iter().find(|r| r.trace_id == id).unwrap();
    assert!(recall.narrative.contains("on 3 January"));
    assert!(!recall.narrative.contains("8 January"));
    assert_eq!(memory.store.traces[&id].gist, original_gist);
    assert!(!recall.reconsolidated);
}

#[test]
fn similar_updates_keep_distinct_dates_through_a_deep_night() {
    let mut profile = EntityProfile::new("Studio");
    profile.encode_threshold = 0.0;
    profile.merge_similarity = 0.0;
    let mut memory = SelectiveMemory::new(profile)
        .detach_clock()
        .with_scorer(Box::new(ContradictionScorer));
    memory.set_observation_evidence(true);
    memory.cut.merge_support_veto = false;
    let mut offer = |text, id| {
        let mut observation = EncodeInput::new(text);
        observation.source = "dispatch-office";
        observation.observation_id = Some(id);
        memory.live_with(observation).trace_id.unwrap()
    };
    let first = offer(
        "The wheatfield shipment to Brussels is scheduled for 3 January.",
        "original",
    );
    let second = offer(
        "The wheatfield shipment to Brussels is now scheduled for 8 January.",
        "revision",
    );
    assert_ne!(first, second);
    for id in [&first, &second] {
        let trace = memory.store.traces.get_mut(id).unwrap();
        trace.schema = Some("shipment".into());
    }
    memory.advance_hours(24.0);
    assert_eq!(memory.sleep_deep().merged, 0);
    assert!(memory.store.traces[&first].core.contains("3 January"));
    assert!(memory.store.traces[&second].core.contains("8 January"));
}

#[test]
fn context_budget_keeps_a_revision_complete() {
    let mut memory = SelectiveMemory::new(EntityProfile::new("Studio"));
    let id = memory
        .live("The shipment was due on 3 January, but it was postponed to 8 January.")
        .trace_id
        .unwrap();
    let passage = memory.store.traces[&id].core.clone();
    let options = MemoryContextOptions {
        episode_words: passage.split_whitespace().count(),
        ..Default::default()
    };
    let metadata = format!("{passage}\nExtra description from the studio.");
    let build = |o: &MemoryContextOptions| {
        MemoryContext::from_selected(
            &memory.store,
            std::slice::from_ref(&id),
            std::slice::from_ref(&metadata),
            &[],
            &Mood::default(),
            o,
            selmem::now_secs(),
        )
    };
    let context = build(&options);
    assert_eq!(context.episodes[0].narrative, passage);
    assert!(context.episodes[0].truncated);
    let smaller = MemoryContextOptions {
        episode_words: 10,
        ..options
    };
    assert!(build(&smaller).episodes.is_empty());
    assert!(context.filtered(&smaller).episodes.is_empty());
}

#[test]
fn stored_dated_passages_round_trip_in_both_formats() {
    let suffix = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("selmem-dated-{}-{suffix}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let profile = EntityProfile::new("Studio");
    for filename in ["studio.selmem", "studio.sqlite"] {
        let path = dir.join(filename);
        let mut memory = SelectiveMemory::open(&path, profile.clone()).unwrap();
        let id = memory.live(ARRIVAL).trace_id.unwrap();
        memory.save().unwrap();
        drop(memory);
        let reopened = SelectiveMemory::open(&path, profile.clone()).unwrap();
        let trace = &reopened.store.traces[&id];
        let result = RuleNarrator.reconstruct(trace, &Mood::default(), "");
        assert!(result.contains("everything leaves for Brussels on 3 January"));
    }
    fs::remove_dir_all(dir).unwrap();
}
