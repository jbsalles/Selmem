pub mod file;
pub mod snapshot;
pub mod sqlite;

pub use file::{load, save};
pub use snapshot::Snapshot;

use crate::core::model;
use crate::core::store::MemoryStore;

pub fn bump_id_counter(store: &MemoryStore) {
    let mut max = 0u64;
    for id in store
        .traces
        .keys()
        .chain(store.archives.keys())
        .chain(store.axioms.keys())
    {
        if let Some(hex) = id.rsplit('_').next() {
            if let Ok(n) = u64::from_str_radix(hex, 16) {
                max = max.max(n);
            }
        }
    }
    model::set_next_id(max + 1);
}

pub fn prune_orphaned_archives(store: &mut MemoryStore) {
    let used: std::collections::HashSet<String> = store
        .traces
        .resident()
        .filter_map(|(_, t)| t.archive_id.clone())
        .chain(
            store
                .traces
                .page_headers()
                .filter_map(|(_, h)| h.archive_id.clone()),
        )
        .collect();
    let orphans: Vec<_> = store
        .archives
        .resident()
        .filter(|(id, a)| !used.contains(*id) && a.released_from.is_none())
        .map(|(id, _)| id.clone())
        .chain(
            store
                .archives
                .page_headers()
                .filter(|(id, h)| !used.contains(*id) && h.released_from.is_none())
                .map(|(id, _)| id.clone()),
        )
        .collect();
    for id in orphans {
        store.archives.discard(&id);
    }
}

/// Persistence is separate from candidate retrieval. Implementations use
/// identical logical fields; neither gives the recall path archive access.
pub trait MemoryBackend: Send + Sync {
    fn load(&self, path: &std::path::Path) -> std::io::Result<Snapshot>;
    fn save(&self, path: &std::path::Path, state: &SnapshotRef<'_>) -> std::io::Result<()>;
}

pub struct SnapshotRef<'a> {
    pub profile: &'a crate::EntityProfile,
    pub mood: &'a crate::Mood,
    pub store: &'a MemoryStore,
    pub clock: &'a crate::MemoryClock,
    pub cut: &'a crate::OrganCut,
}

struct FileBackend;
impl MemoryBackend for FileBackend {
    fn load(&self, path: &std::path::Path) -> std::io::Result<Snapshot> {
        file::load(path)
    }
    fn save(&self, path: &std::path::Path, s: &SnapshotRef<'_>) -> std::io::Result<()> {
        file::save(
            path,
            s.profile,
            s.mood,
            s.store,
            s.clock.jump,
            s.clock.scale,
            s.clock.detached,
            s.clock.origin_real,
            s.cut,
        )
    }
}
struct SqliteBackend;
impl MemoryBackend for SqliteBackend {
    fn load(&self, path: &std::path::Path) -> std::io::Result<Snapshot> {
        sqlite::load(path)
    }
    fn save(&self, path: &std::path::Path, s: &SnapshotRef<'_>) -> std::io::Result<()> {
        sqlite::save(
            path,
            s.profile,
            s.mood,
            s.store,
            s.clock.jump,
            s.clock.scale,
            s.clock.detached,
            s.clock.origin_real,
            s.cut,
        )
    }
}
pub fn backend_for_path(path: &std::path::Path) -> &'static dyn MemoryBackend {
    match path.extension().and_then(|e| e.to_str()) {
        Some("db" | "sqlite" | "sqlite3") => &SqliteBackend,
        _ => &FileBackend,
    }
}
