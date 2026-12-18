use selmem::core::model::{Bearer, StakeKind};
use selmem::recall::choice::{generation_system_for, run, ChoiceOptions};
use selmem::util::json::{num, obj, parse, text, Json};
use selmem::*;

const PRINT: &str =
    "In the gallery the print changed with distance and the colors changed beside a blue panel.";
const FOCUS: [&str; 2] = [
    "In the gallery the print changed with distance.",
    "In the gallery the colors changed beside a blue panel.",
];
const BRIEF: &str = "Design a gallery print display with distance and colors as constraints.";

fn fixed(mut memory: SelectiveMemory) -> SelectiveMemory {
    memory.clock.origin_real = 4_000_000_000;
    memory.clock.scale = 1;
    memory
}

fn memory() -> SelectiveMemory {
    fixed(SelectiveMemory::new(EntityProfile::new("Ada")))
}

fn observe(book: &mut SelectiveMemory, id: &str, episode: &str, permanence: f32) -> EncodeDecision {
    let mut observation = EncodeInput::observed(episode, id);
    observation.source = "studio-journal";
    observation.schema = Some("gallery".into());
    observation.permanence = permanence;
    book.live_with_observed_excerpt(observation, episode)
        .unwrap()
}

fn json_response(response: api::HttpResponse, status: u16) -> Json {
    assert_eq!(response.status, status, "{}", response.body);
    parse(&response.body).unwrap()
}

fn post(book: &mut SelectiveMemory, path: &str, body: &str) -> Json {
    json_response(api::dispatch(book, "POST", path, "", body), 200)
}

fn probe(book: &mut SelectiveMemory, query: &str) -> MemoryContext {
    let draft = book.open_mouth_readonly(query);
    let packet = draft.memory_reply().filtered_context();
    book.cancel_mouth(&draft);
    packet
}

struct Focus(&'static str);
impl Narrator for Focus {
    fn reconstruct(&self, trace: &MemoryTrace, _: &Mood, _: &str) -> String {
        trace.gist.clone()
    }

    fn distill_axiom(&self, _: &[&MemoryTrace]) -> Option<String> {
        None
    }

    fn rewrite(
        &self,
        trace: &MemoryTrace,
        _: &[&MemoryTrace],
        _: &EntityProfile,
    ) -> Option<String> {
        (trace.core == PRINT).then(|| self.0.into())
    }
}

struct Witness;
impl PropositionScorer for Witness {
    fn name(&self) -> &str {
        "gallery-observation"
    }

    fn score(&self, claim: &str, candidate: &str) -> PropositionLabel {
        if claim == PRINT && FOCUS.contains(&candidate) {
            PropositionLabel::Entail
        } else {
            PropositionLabel::Unknown
        }
    }
}

#[test]
fn sleep_delivers_a_revisable_reading_and_retains_the_facts() {
    let mut book = memory().with_narrator(Box::new(Focus(FOCUS[0])));
    let id = observe(&mut book, "source-print", PRINT, 0.55)
        .trace_id
        .unwrap();
    let unjudged = book.sleep_deep().rewrite_diagnostics;
    assert_eq!((unjudged.unjudged, unjudged.interpretations), (1, 0));
    assert!(probe(&mut book, BRIEF).interpretation.is_none());

    book = book.with_scorer(Box::new(Witness));
    let mut readings = Vec::new();
    for focus in FOCUS {
        book = book.with_narrator(Box::new(Focus(focus)));
        assert_eq!(book.sleep_deep().rewrite_diagnostics.interpretations, 1);
        assert_eq!(book.store.traces[&id].reality.claim, PRINT);
        assert_eq!(book.audit(&id), Some(PRINT));
        let packet = probe(&mut book, BRIEF);
        assert_eq!(packet.episodes[0].narrative, PRINT);
        let reading = packet.interpretation.unwrap();
        assert_eq!(reading.trace_id, id);
        assert!(reading.statement.contains(focus));
        readings.push(reading.statement);
        let factual = probe(&mut book, "What happened to the gallery print?");
        assert_eq!(factual.episodes[0].narrative, PRINT);
        assert!(factual.interpretation.is_none());
    }
    assert_ne!(readings[0], readings[1]);
    assert_eq!(
        book.store.traces[&id]
            .operations
            .iter()
            .filter(|op| op.kind == "consolidated-interpretation")
            .count(),
        2,
    );
    assert!(book.suppress(&id));
    assert!(probe(&mut book, BRIEF).interpretation.is_none());
    assert!(book.unsuppress(&id));
    assert!(probe(&mut book, BRIEF).interpretation.is_some());
}

#[test]
fn a_retained_reading_changes_which_later_observation_is_kept() {
    const NEXT: &str = "The print blurred at a different distance.";
    let replay = |focus: &str, suppress: bool, threshold: Option<f32>| {
        let focus = FOCUS.into_iter().find(|f| *f == focus).unwrap();
        let mut book = memory()
            .with_narrator(Box::new(Focus(focus)))
            .with_scorer(Box::new(Witness));
        let id = observe(&mut book, "source-print", PRINT, 0.55)
            .trace_id
            .unwrap();
        book.sleep_deep();
        // Hold the novelty input fixed while exchanging the interpretation.
        book.store.traces.get_mut(&id).unwrap().gist = PRINT.into();
        book.store.self_policy.opening = false;
        if suppress {
            assert!(book.suppress(&id));
        }
        if let Some(threshold) = threshold {
            book.profile.encode_threshold = threshold;
        }
        let decision = observe(&mut book, "later-print", NEXT, 0.54);
        let linked = decision.trace_id.as_ref().is_some_and(|new| {
            book.store.traces[new]
                .operations
                .iter()
                .any(|op| op.kind == "interpretation-cue" && op.source_trace_ids == [id.as_str()])
        });
        (decision, linked)
    };
    let (a, linked) = replay(FOCUS[0], false, None);
    let (b, unlinked) = replay(FOCUS[1], false, None);
    assert!(linked);
    assert!(!unlinked);
    assert!(a.score > b.score);
    let threshold = Some((a.score + b.score) * 0.5);
    assert!(replay(FOCUS[0], false, threshold).0.kept);
    assert!(!replay(FOCUS[1], false, threshold).0.kept);
    assert!(!replay(FOCUS[0], true, None).1);
}

#[test]
fn a_consolidated_reading_survives_reopen_in_its_attested_scope() {
    let directory =
        std::env::temp_dir().join(format!("selmem-reading-vault-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    for extension in ["vault", "sqlite"] {
        let path = directory.join(format!("book.{extension}"));
        let profile = EntityProfile::new("Ada");
        let mut book = fixed(SelectiveMemory::open(&path, profile.clone()).unwrap())
            .with_narrator(Box::new(Focus(FOCUS[0])))
            .with_scorer(Box::new(Witness));
        let mut observed = EncodeInput::observed(PRINT, "studio-daylight-print");
        observed.source = "studio-journal";
        observed.schema = Some("gallery".into());
        observed.permanence = 0.55;
        observed.personal.scope_facets = vec![ContextFacet::new("lighting", "day")];
        let id = book
            .live_with_observed_excerpt(observed, PRINT)
            .unwrap()
            .trace_id
            .unwrap();
        assert_eq!(book.sleep_deep().rewrite_diagnostics.interpretations, 1);
        book.save().unwrap();
        let mut reopened = fixed(SelectiveMemory::open(&path, profile).unwrap());
        let creative = |book: &mut SelectiveMemory, value: &str| {
            let draft = book
                .open_mouth_in_context_with_intent(
                    BRIEF,
                    "gallery",
                    &[ContextFacet::new("lighting", value)],
                    RecallIntent::Creative,
                )
                .unwrap();
            let packet = draft.memory_reply().filtered_context();
            book.cancel_mouth(&draft);
            packet
        };
        assert!(probe(&mut reopened, BRIEF).interpretation.is_none());
        assert!(creative(&mut reopened, "night").interpretation.is_none());
        let read = creative(&mut reopened, "day").interpretation.unwrap();
        assert_eq!(read.trace_id, id);
        assert!(read.statement.contains(FOCUS[0]));
        assert_eq!(reopened.audit(&id), Some(PRINT));
    }
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn the_reading_and_its_source_survive_a_budget_that_excludes_an_extra_episode() {
    let mut book = memory()
        .with_narrator(Box::new(Focus(FOCUS[0])))
        .with_scorer(Box::new(Witness));
    let id = observe(&mut book, "source-print", PRINT, 0.55)
        .trace_id
        .unwrap();
    book.sleep_deep();
    observe(
        &mut book,
        "extra",
        "I moved blue frames around the gallery to display the print.",
        0.9,
    );
    book.set_memory_context_options(MemoryContextOptions {
        dispositions: false,
        creative_pairs: false,
        ..Default::default()
    })
    .unwrap();
    let unrestricted = probe(&mut book, BRIEF);
    assert_eq!(unrestricted.episodes.len(), 2);
    let reading_words = unrestricted
        .interpretation
        .as_ref()
        .unwrap()
        .statement
        .split_whitespace()
        .count();
    // Either one or two sources are required depending on which ranked first.
    // For the single-source case, constrain the brief to pick the source first.
    let brief = "Design for a print whose colors changed beside a blue panel and which changes with distance.";
    let packet = probe(&mut book, brief);
    assert_eq!(packet.episodes[0].trace_id, id);
    let words = PRINT.split_whitespace().count() + reading_words;
    book.set_memory_context_options(MemoryContextOptions {
        dispositions: false,
        creative_pairs: false,
        words,
        ..Default::default()
    })
    .unwrap();
    let bounded = probe(&mut book, brief);
    assert_eq!(bounded.episodes.len(), 1);
    assert_eq!(bounded.episodes[0].narrative, PRINT);
    assert_eq!(bounded.interpretation.as_ref().unwrap().trace_id, id);
    assert!(bounded.content_words <= words);

    let cap = bounded.to_json().len().max(512);
    book.set_memory_context_options(MemoryContextOptions {
        dispositions: false,
        creative_pairs: false,
        token_budget: Some(cap),
        ..Default::default()
    })
    .unwrap();
    let packet = probe(&mut book, brief);
    assert_eq!(packet.episodes[0].trace_id, id);
    assert!(packet.interpretation.is_some());
    assert!(packet.to_json().len() <= cap);
}

fn experience(serial: usize, clarity: bool, accepted: bool, day: &str) -> String {
    let (benefit, cost, action, alternative, outcome) = if clarity {
        (
            "clarity",
            "detail",
            "shorten the caption",
            "keep the long caption",
            "read the caption sooner",
        )
    } else {
        (
            "detail",
            "clarity",
            "keep the long caption",
            "shorten the caption",
            "learn more from the caption",
        )
    };
    format!(
        r#"{{"source":"audience-study","observation_id":"panel-{serial}","context":"workshop displays",
        "facets":{{"lighting":"{day}"}},"event":"On panel {serial} I chose to {action} over {alternative} and visitors could {outcome}.",
        "action_effect":{{"action":"{action}","outcome":"{outcome}"}},
        "choice":{{"benefit":"{benefit}","cost":"{cost}","alternative":"{alternative}","accepted":{accepted}}}}}"#
    )
}

const REQUEST: &str = r#"{"text":"Design the next workshop display.","intent":"decision","context":"workshop displays","facets":{"lighting":"day"}}"#;

fn scoped_packet(book: &mut SelectiveMemory, body: &str) -> MemoryContext {
    book.clear_talk();
    let draft = api::open_mouth_request(book, "/turn", body, false)
        .map_err(|r| r.body)
        .unwrap();
    assert_eq!(draft.memory_context.intent, Some(RecallIntent::Decision));
    let packet = draft.memory_reply().filtered_context();
    book.cancel_mouth(&draft);
    packet
}

#[test]
fn host_trials_create_expectations_without_recall_and_retries_are_idempotent() {
    let mut book = memory();
    let trial = experience(1, true, true, "day");
    json_response(
        api::dispatch_public(&mut book, "POST", "/experience", "", &trial),
        403,
    );
    assert!(book.store.traces.is_empty());
    let id = post(&mut book, "/experience", &trial)
        .get("trace_id")
        .unwrap()
        .string()
        .unwrap()
        .to_owned();
    let retry = post(&mut book, "/experience", &trial);
    assert_eq!(retry.get("replayed").unwrap(), &Json::Bool(true));
    assert_eq!(retry.get("trace_id").unwrap().string().unwrap(), id);
    json_response(
        api::dispatch(
            &mut book,
            "POST",
            "/experience",
            "",
            &experience(1, true, false, "day"),
        ),
        409,
    );

    book.sleep();
    assert!(scoped_packet(&mut book, REQUEST).self_model.is_empty());
    post(&mut book, "/experience", &experience(2, true, true, "day"));
    book.sleep();
    assert!(book.store.associations.pairs.is_empty());
    let packet = scoped_packet(&mut book, REQUEST);
    assert!(packet.self_model.iter().any(|s| s.action_effect.is_some()));
    assert!(packet.self_model.iter().any(|s| s
        .preference
        .as_ref()
        .is_some_and(|p| p.benefit == "clarity")));
    assert!(book
        .store
        .self_consolidation_audit
        .iter()
        .any(|row| row.reason == "attested_action_outcomes"));
    assert!(scoped_packet(&mut book, &REQUEST.replace("day", "night"))
        .self_model
        .is_empty());
    assert!(scoped_packet(
        &mut book,
        r#"{"text":"Design the next workshop display.","intent":"decision"}"#
    )
    .self_model
    .is_empty());
    for serial in 3..=4 {
        let contrary = experience(serial, true, false, "day")
            .replace("read the caption sooner", "miss the caption");
        post(&mut book, "/experience", &contrary);
    }
    book.sleep();
    assert!(scoped_packet(&mut book, REQUEST)
        .self_model
        .iter()
        .all(|s| s.action_effect.is_none()));
}

#[test]
fn consequential_tradeoffs_are_appraised_and_reverse_after_a_new_majority() {
    let mut book = memory();
    for i in 1..=2 {
        post(&mut book, "/experience", &experience(i, true, true, "day"));
    }
    book.sleep();
    let preference = scoped_packet(&mut book, REQUEST)
        .self_model
        .into_iter()
        .find(|s| s.preference.is_some())
        .unwrap()
        .trace_id;
    book.profile.encode_threshold = 1.0;
    for i in 3..=4 {
        // Verified trials qualify without relying on the novelty score.
        let added = post(&mut book, "/experience", &experience(i, false, true, "day"));
        let id = added.get("trace_id").unwrap().string().unwrap();
        assert_eq!(
            book.store.traces[id].personal.appraisal.contradicts,
            [preference.as_str()]
        );
    }
    book.sleep();
    assert!(scoped_packet(&mut book, REQUEST)
        .self_model
        .iter()
        .all(|s| s.preference.is_none()));
    post(&mut book, "/experience", &experience(5, false, true, "day"));
    book.sleep();
    let packet = scoped_packet(&mut book, REQUEST);
    let revised = packet
        .self_model
        .iter()
        .find(|s| s.preference.is_some())
        .unwrap();
    assert_eq!(revised.trace_id, preference);
    assert_eq!(revised.preference.as_ref().unwrap().benefit, "detail");
    assert!(book.store.traces[&preference]
        .operations
        .iter()
        .any(|op| op.kind == "revise-preference"));
}

#[test]
fn a_preference_alone_can_support_an_orientation() {
    let mut book = memory();
    for i in 1..=2 {
        post(&mut book, "/experience", &experience(i, true, true, "day"));
    }
    book.sleep();
    book.set_memory_context_options(MemoryContextOptions {
        episodes: false,
        ..Default::default()
    })
    .unwrap();
    let mut packet = scoped_packet(&mut book, REQUEST);
    packet.dispositions.clear();
    let preference = packet
        .self_model
        .iter()
        .find(|s| s.preference.is_some())
        .unwrap();
    let id = &preference.trace_id;
    let quote = "In comparable conditions, give clarity some priority over detail.";
    let request = obj([
        ("memory", parse(&packet.to_json()).unwrap()),
        ("human", text("Design the next display")),
    ]);
    let system = generation_system_for("Base", &request, 180).unwrap();
    assert!(system.contains("Review each complete memory.self_model"));
    let candidates = format!(
        r#"{{
        "orientations":[{{"id":"O1","criterion":"Favor clarity","consequence":"Use one short caption","limit":"only when lighting is daylight",
          "source_ids":["{id}"],"evidence":[{{"source_id":"{id}","quote":"{quote}"}}]}}],
        "source_reviews":[{{"source_id":"{id}","decision":"used","reason":"Relevant daylight priority","orientation_ids":["O1"]}}],
        "candidates":[
          {{"id":"A","kind":"direct","mechanism":"Full captions","answer":"Keep the full caption.","orientation_ids":[],"source_ids":[]}},
          {{"id":"B","kind":"oriented","mechanism":"Short captions","answer":"Use one short caption.","orientation_ids":["O1"],"source_ids":["{id}"]}},
          {{"id":"C","kind":"exploratory","mechanism":"Pair images","answer":"Pair the images.","orientation_ids":[],"source_ids":[]}}
        ]
    }}"#
    );
    let mut visited = Vec::new();
    let result = run(
        &request,
        "Base",
        &ChoiceOptions::default(),
        |stage, instructions, payload, _| {
            visited.push(stage.to_owned());
            match stage {
            "candidates" => Ok(candidates.clone()),
            "quality" => Ok(r#"{"quality":{"Q1":{"utility":3,"feasibility":3,"originality":3,"violations":[],"reason":"Works"},"Q2":{"utility":3,"feasibility":3,"originality":3,"violations":[],"reason":"Works"},"Q3":{"utility":3,"feasibility":3,"originality":3,"violations":[],"reason":"Works"}}}"#.into()),
            "grounding" => {
                assert!(instructions.contains("A scoped preference describes a revisable priority"));
                let payload = parse(payload)?;
                let mut alignments = std::collections::BTreeMap::new();
                for answer in payload.get("answers")?.array()? {
                    let name = answer.get("id")?.string()?;
                    let answer = answer.get("answer")?.string()?;
                    let fits = answer == "Use one short caption.";
                    let excerpts = if fits { vec![obj([
                        ("orientation_id", text("O1")),
                        ("quote", text(answer)),
                    ])] } else { Vec::new() };
                    alignments.insert(name.to_owned(), obj([
                        ("alignment", Json::Array(vec![num(if fits {2} else {0})])),
                        ("evidence", Json::Array(excerpts)),
                        ("reason", text(if fits {"Uses a short caption"} else {"No matching action"})),
                    ]));
                }
                Ok(obj([
                    ("orientation_reviews", parse(r#"{"O1":{"premise":"faithful","lesson":"plausible","scope":"applicable","limit_polarity":"requirement","reason":"Fits the recorded daylight preference"}}"#)?),
                    ("activation_review", parse(r#"{"verdict":"adequate","reason":"The preference was applied"}"#)?),
                    ("alignments", Json::Object(alignments)),
                ]).encode())
            }
            _ => panic!("unexpected stage {stage}"),
        }
        },
    );
    assert_eq!(visited, ["candidates", "quality", "grounding"]);
    assert_eq!(result.unwrap().answer, "Use one short caption.");
}

fn stake_trials(book: &mut SelectiveMemory, mark: &str, count: usize, valence: f32) {
    for i in 0..count {
        let action = if valence > 0.0 { "succeeded" } else { "failed" };
        let event = format!("My trial with {mark} {action} on panel {i}.");
        let id = format!("{mark}-{i}-{action}");
        let mut observation = EncodeInput::observed(&event, &id);
        observation.source = "trial-registry";
        observation.permanence = 0.93;
        let mut s = LexicalInterpreter.interpret_event(&event).unwrap();
        s.attribution = Attribution::Internal;
        s.stake_kind = StakeKind::Decision;
        s.bearer = Bearer::Self_;
        s.stake_mark = mark.into();
        s.core.entities.clear();
        s.schema = Some("studio".into());
        s.valence = valence;
        s.arousal = 0.95;
        s.self_relevance = 0.95;
        observation.semantics = Some(s);
        assert!(
            book.live_with_observed_excerpt(observation, &event)
                .unwrap()
                .kept
        );
    }
}

#[test]
fn contextual_traits_abstain_on_disagreement_and_follow_revised_beliefs() {
    let directory =
        std::env::temp_dir().join(format!("selmem-trait-revision-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    for extension in ["vault", "sqlite"] {
        let profile = EntityProfile::new("Ada");
        let path = directory.join(format!("book.{extension}"));
        let mut book = fixed(SelectiveMemory::open(&path, profile.clone()).unwrap());
        for mark in ["layout", "palette"] {
            stake_trials(&mut book, mark, 3, 0.85);
        }
        book.sleep_deep();
        let trait_id = book
            .who_am_i()
            .into_iter()
            .find(|axiom| axiom.layer == AxiomLayer::Trait)
            .unwrap()
            .id
            .clone();
        stake_trials(&mut book, "layout", 3, -0.95);
        book.sleep_deep();
        assert!(book.who_am_i().iter().all(|a| a.layer != AxiomLayer::Trait));
        book.save().unwrap();
        let mut book = fixed(SelectiveMemory::open(&path, profile).unwrap());
        assert!(book.who_am_i().iter().all(|a| a.layer != AxiomLayer::Trait));
        stake_trials(&mut book, "palette", 3, -0.95);
        book.sleep_deep();
        let current = book
            .who_am_i()
            .into_iter()
            .find(|a| a.layer == AxiomLayer::Trait)
            .unwrap();
        assert!(current.valence < -0.2 && current.statement.contains("sign=against"));
        let current_id = current.id.clone();
        assert_eq!(
            book.store.axioms[&trait_id].superseded_by.as_deref(),
            Some(current_id.as_str())
        );
        book.sleep_deep();
        assert!(book.who_am_i().iter().any(|a| a.id == current_id));
        let source = book.store.axioms[&current_id].support_trace_ids[0].clone();
        assert!(book.suppress(&source));
        assert!(book.who_am_i().iter().all(|a| a.layer != AxiomLayer::Trait));
    }
    std::fs::remove_dir_all(directory).unwrap();
}
