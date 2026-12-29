pub mod file;
pub mod snapshot;
pub mod sqlite;

pub use file::{load, save};
pub use snapshot::Snapshot;

use crate::core::model;
use crate::core::store::MemoryStore;

pub(crate) fn id_sequence(id: &str) -> Option<u64> {
    u64::from_str_radix(id.rsplit('_').next()?, 16).ok()
}

pub fn bump_id_counter(store: &MemoryStore) {
    let resident = store
        .traces
        .keys()
        .chain(store.axioms.keys())
        .chain(store.archives.resident().map(|(id, _)| id))
        .filter_map(|id| id_sequence(id))
        .max()
        .unwrap_or(0);
    let archive_high_water = store
        .page_source
        .as_ref()
        .map_or(0, |source| source.archive_high_water());
    model::set_next_id(resident.max(archive_high_water).saturating_add(1));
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
        .collect();
    for id in orphans {
        store.archives.discard(&id);
    }
    if let Some(source) = store
        .page_source
        .as_ref()
        .filter(|_| store.archives.has_disk_records())
    {
        source
            .visit_unreleased_archives(|id| {
                if !used.contains(id) && store.archives.disk_record_visible(id) {
                    store.archives.discard_disk_record(id);
                }
            })
            .unwrap_or_else(|e| panic!("SelMem archive maintenance: {e}"));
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
