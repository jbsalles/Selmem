use selmem::{Channel, EncodeInput, EntityProfile, SelectiveMemory, TraceStatus};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!("selmem-page-{}-{}", std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
    fn db(&self) -> PathBuf { self.0.join("memory.db") }
}
impl Drop for Fixture {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}
fn profile() -> EntityProfile { EntityProfile::new("disk") }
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
    let mut m = SelectiveMemory::open_paged(&path, profile()).unwrap().detach_clock();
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
    assert_eq!(m.store.traces.resident_len(), 1, "unsaved mutation cannot be evicted");
    m.checkpoint_paged().unwrap();
    assert_eq!(m.store.traces.resident_len(), 0);
    drop(m);
    let exact = SelectiveMemory::open(&path, profile()).unwrap();
    assert_eq!(exact.store.traces[&a].gist, "A revised lived gist.");
    assert_eq!(exact.store.traces[&b].status, TraceStatus::Myth);
    assert_eq!(exact.audit(&a).unwrap(), expected_archive);
}

#[test]
fn concurrent_generation_change_is_not_an_absent_trace() {
    let dir = Fixture::new();
    let path = dir.db();
    let mut m = SelectiveMemory::open_paged(&path, profile()).unwrap().detach_clock();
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
    let mut m = SelectiveMemory::open_paged(&path, profile()).unwrap().detach_clock();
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
        if !done { assert!(m.store.last_deep_at.is_none()); }
        drop(m);
        m = SelectiveMemory::open_paged(&path, profile()).unwrap();
        assert_eq!(m.sleep_in_progress(), !done);
        if done { completed = true; break; }
    }
    assert!(completed, "a finite queue must drain");
    assert_eq!(total_weather_units, ids.len());
    assert_eq!(phases.iter().filter(|p| **p=="self-model").count(), 1);
    assert_eq!(phases.iter().filter(|p| **p=="ladder").count(), 1);
    assert!(m.store.last_deep_at.is_some());
    for id in ids {
        assert!(m.store.traces.get(&id).unwrap().last_consolidated_at.is_some());
    }
}
