use selmem::{EntityProfile, SelectiveMemory};

const SCOPED: &str =
    "For the tall panels, reserve the east wall. For the others, use the south wall.";
const RECEIPT: &str = "I have received the blue panel this morning.";
const CALENDAR: &str = "On 3 January everything leaves for the gallery.";

fn profile() -> EntityProfile {
    let mut profile = EntityProfile::new("source passages");
    profile.encode_threshold = 0.0;
    profile
}

#[test]
fn split_admission_preserves_scope_and_default_on_one_trace() {
    let prefix = "A quiet room is full of marked boxes. ".repeat(18);
    let mut memory = SelectiveMemory::new(profile());
    memory.set_source_passage_retention(true);
    let decision = memory.live(&format!("{prefix}{SCOPED} {RECEIPT} {CALENDAR}"));
    assert!(decision.kept && decision.parts > 1);
    let trace = &memory.store.traces[&decision.trace_id.unwrap()];
    assert_eq!(trace.reality.passages.scoped_rule, SCOPED);
    assert_eq!(trace.reality.passages.receipt, RECEIPT);
    assert_eq!(trace.reality.passages.calendar, CALENDAR);
    assert!(!trace.core.contains(SCOPED));
    assert_eq!(
        memory
            .store
            .traces
            .values()
            .filter(|t| !t.reality.passages.is_empty())
            .count(),
        1
    );
}

#[test]
fn passages_round_trip_in_text_and_sqlite_and_capture_is_opt_in() {
    for extension in ["vault", "db"] {
        let path = std::env::temp_dir().join(format!(
            "selmem-brussels-source-passages-{}.{extension}",
            std::process::id()
        ));
        let mut memory = SelectiveMemory::open(&path, profile()).unwrap();
        let unretained = memory.live(RECEIPT).trace_id.unwrap();
        assert!(memory.store.traces[&unretained].reality.passages.is_empty());
        memory.set_source_passage_retention(true);
        let id = memory
            .live(&format!("{RECEIPT} {CALENDAR} {SCOPED}"))
            .trace_id
            .unwrap();
        let expected = memory.store.traces[&id].reality.passages.clone();
        assert_eq!(expected.receipt, RECEIPT);
        assert_eq!(expected.calendar, CALENDAR);
        assert_eq!(expected.scoped_rule, SCOPED);
        memory.save().unwrap();
        drop(memory);
        let loaded = SelectiveMemory::open(&path, profile()).unwrap();
        assert_eq!(loaded.store.traces[&id].reality.passages, expected);
        assert!(loaded.store.traces[&unretained].reality.passages.is_empty());
        drop(loaded);
        std::fs::remove_file(path).unwrap();
    }
}
