//! Map mutations are tracked independently for persistence and the derived search index.
//! Bulk mutable access conservatively invalidates the whole map.
m'use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering}; v, kjv5po jy5pisd0s[-vio76[-o]=mhoe=].
ds[xp.]\1/x\Evaluate lifelong associative learning through experiential feedback and creative transfer
use std::sync::{Arc, Mutex};

mod disk;
use disk::Directory;
pub(crate) use disk::DiskRecords;

#[derive(Clone, Debug)]
pub(crate) enum Changes {
    All,
    Keys(BTreeSet<String>),
}
impl Default for Changes {
    fn default() -> Self {
        Self::Keys(BTreeSet::new())
    }
}
impl Changes {
    fn mark(&mut self, key: String) {
        if let Self::Keys(keys) = self {
            keys.insert(key);
        }
    }
    pub(crate) fn merge(&mut self, changes: &Self) {
        match changes {
            Self::All => *self = Self::All,
            Self::Keys(changed) => {
                if let Self::Keys(keys) = self {
                    keys.extend(changed.iter().cloned());
                }
            }
        }
    }
}

pub(crate) type Loader<V> = std::sync::Arc<dyn Fn(&str) -> std::io::Result<V> + Send + Sync>;
/// A batch uses one read snapshot and yields complete values or index projections.
pub(crate) type BatchLoader<V> = std::sync::Arc<
    dyn Fn(&[&str], bool, &mut dyn FnMut(&str, V)) -> std::io::Result<()> + Send + Sync,
>;
#[derive(Clone, Debug, Default)]
pub(crate) struct PageHeader {
    pub status: Option<crate::TraceStatus>,
    pub suppressed: Option<bool>,
    pub observation_id: Option<String>,
    pub attribution: Option<crate::core::model::Attribution>,
    pub proposition: bool,
    pub archive_id: Option<String>,
    pub created: u64,
    pub consolidated: Option<u64>,
    pub schema: Option<String>,
}
struct Page<V> {
    loader: Loader<V>,
    header: PageHeader,
    projection: Option<Loader<V>>,
    // An unloaded locator allocates the payload only on its first read.
    value: std::sync::OnceLock<Box<V>>,
}
impl<V> Page<V> {
    fn try_value(&self, id: &str, cached: &Mutex<HashSet<String>>) -> std::io::Result<&V> {
        if let Some(value) = self.value.get() {
            return Ok(value.as_ref());
        }
        Ok(self.cache(id, (self.loader)(id)?, cached))
    }
    fn cache(&self, id: &str, value: V, cached: &Mutex<HashSet<String>>) -> &V {
        self.value.get_or_init(|| {
            cached.lock().unwrap().insert(id.to_owned());
            Box::new(value)
        })
    }
    fn value(&self, id: &str, cached: &Mutex<HashSet<String>>) -> &V {
        self.try_value(id, cached)
            .unwrap_or_else(|e| panic!("SelMem page {id}: {e}"))
    }
    fn owned(self, id: &str) -> V {
        let Self { loader, value, .. } = self;
        value
            .into_inner()
            .map(|value| *value)
            .unwrap_or_else(|| loader(id).unwrap_or_else(|e| panic!("SelMem page {id}: {e}")))
    }
}

/// Logical map: keys include cold records. Mutation promotes a record.
/// A disk error is never interpreted as an absent memory.
pub struct TrackedMap<V> {
    data: HashMap<String, V>,
    cold: HashMap<String, Page<V>>,
    disk: Option<Box<Directory<V>>>,
    batch_loader: Option<BatchLoader<V>>,
    // Only the payloads loaded by a borrowed read need cache eviction.
    cached: Mutex<HashSet<String>>,
    generation: u64,
    saved: Mutex<Changes>,
    indexed: Mutex<Changes>,
}
impl<V> Default for TrackedMap<V> {
    fn default() -> Self {
        Self::from(HashMap::new())
    }
}
impl<V> From<HashMap<String, V>> for TrackedMap<V> {
    fn from(data: HashMap<String, V>) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self {
            data,
            cold: HashMap::new(),
            disk: None,
            batch_loader: None,
            cached: Mutex::default(),
            generation: NEXT.fetch_add(1, Ordering::Relaxed),
            saved: Mutex::new(Changes::All),
            indexed: Mutex::new(Changes::All),
        }
    }
}
impl<V> FromIterator<(String, V)> for TrackedMap<V> {
    fn from_iter<I: IntoIterator<Item = (String, V)>>(iter: I) -> Self {
        Self::from(iter.into_iter().collect::<HashMap<_, _>>())
    }
}
impl<V: Clone> Clone for TrackedMap<V> {
    fn clone(&self) -> Self {
        self.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
    }
}
impl<V: fmt::Debug> fmt::Debug for TrackedMap<V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}
impl<V: PartialEq> PartialEq for TrackedMap<V> {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len() && self.iter().all(|(k, v)| other.get(k) == Some(v))
    }
}
impl<V: Eq> Eq for TrackedMap<V> {}
impl<V, Q: ?Sized + AsRef<str>> std::ops::Index<&Q> for TrackedMap<V> {
    type Output = V;
    fn index(&self, key: &Q) -> &V {
        self.get(key.as_ref()).expect("no entry found for key")
    }
}
impl<'a, V> IntoIterator for &'a TrackedMap<V> {
    type Item = (&'a String, &'a V);
    type IntoIter = Box<dyn Iterator<Item = Self::Item> + 'a>;
    fn into_iter(self) -> Self::IntoIter {
        Box::new(self.iter())
    }
}
impl<'a, V> IntoIterator for &'a mut TrackedMap<V> {
    type Item = (&'a String, &'a mut V);
    type IntoIter = std::collections::hash_map::IterMut<'a, String, V>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}
impl<V> IntoIterator for TrackedMap<V> {
    type Item = (String, V);
    type IntoIter = std::collections::hash_map::IntoIter<String, V>;
    fn into_iter(mut self) -> Self::IntoIter {
        self.materialize();
        self.data.into_iter()
    }
}
impl<V> Extend<(String, V)> for TrackedMap<V> {
    fn extend<I: IntoIterator<Item = (String, V)>>(&mut self, iter: I) {
        for (k, v) in iter {
            self.insert(k, v);
        }
    }
}
impl<V> TrackedMap<V> {
    fn mark(&mut self, key: String) {
        self.saved.get_mut().unwrap().mark(key.clone());
        self.indexed.get_mut().unwrap().mark(key);
    }
    fn invalidate(&mut self) {
        *self.saved.get_mut().unwrap() = Changes::All;
        *self.indexed.get_mut().unwrap() = Changes::All;
    }
    pub fn len(&self) -> usize {
        self.data.len() + self.cold.len() + self.disk.as_deref().map_or(0, Directory::len)
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn contains_key<Q: ?Sized + AsRef<str>>(&self, key: &Q) -> bool {
        let key = key.as_ref();
        self.data.contains_key(key)
            || self.cold.contains_key(key)
            || self.disk.as_ref().is_some_and(|disk| {
                disk.contains(key)
                    .unwrap_or_else(|e| panic!("SelMem disk membership: {e}"))
            })
    }
    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.data
            .keys()
            .chain(self.cold.keys())
            .chain(self.disk.iter().flat_map(|disk| disk.keys()))
    }
    pub fn iter(&self) -> impl Iterator<Item = (&String, &V)> {
        self.data
            .iter()
            .chain(
                self.cold
                    .iter()
                    .map(move |(id, p)| (id, p.value(id, &self.cached))),
            )
            .chain(self.disk.iter().flat_map(|disk| {
                disk.keys().map(|id| {
                    disk.get(id)
                        .unwrap_or_else(|e| panic!("SelMem disk record {id}: {e}"))
                        .unwrap_or_else(|| panic!("missing disk record {id}"))
                })
            }))
    }
    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.iter().map(|(_, v)| v)
    }
    pub fn try_get<Q: ?Sized + AsRef<str>>(&self, key: &Q) -> std::io::Result<Option<&V>> {
        Ok(self
            .try_get_key_value(key.as_ref())?
            .map(|(_, value)| value))
    }
    fn try_get_key_value(&self, key: &str) -> std::io::Result<Option<(&String, &V)>> {
        if let Some(entry) = self.data.get_key_value(key) {
            return Ok(Some(entry));
        }
        if let Some((id, page)) = self.cold.get_key_value(key) {
            return Ok(Some((id, page.try_value(id, &self.cached)?)));
        }
        match &self.disk {
            Some(disk) => disk.get(key),
            None => Ok(None),
        }
    }
    pub fn get<Q: ?Sized + AsRef<str>>(&self, key: &Q) -> Option<&V> {
        self.try_get(key)
            .unwrap_or_else(|e| panic!("SelMem page read: {e}"))
    }
    pub fn get_key_value<Q: ?Sized + AsRef<str>>(&self, key: &Q) -> Option<(&String, &V)> {
        self.try_get_key_value(key.as_ref())
            .unwrap_or_else(|e| panic!("SelMem page read: {e}"))
    }
    fn promote(&mut self, key: &str) {
        if self.data.contains_key(key) {
            return;
        }
        if let Some(disk) = self.disk.as_mut() {
            let value = disk
                .promote(key)
                .unwrap_or_else(|e| panic!("SelMem disk promotion: {e}"));
            if let Some(value) = value {
                self.data.insert(key.to_owned(), value);
            }
            return;
        }
        if let Some((id, p)) = self.cold.get_key_value(key) {
            p.value(id, &self.cached);
        }
        if let Some((id, p)) = self.cold.remove_entry(key) {
            self.cached.get_mut().unwrap().remove(key);
            let v = p.owned(&id);
            self.data.insert(id, v);
        }
    }
    fn materialize(&mut self) {
        if let Some(disk) = &self.disk {
            for id in disk.keys() {
                disk.get(id)
                    .unwrap_or_else(|e| panic!("SelMem disk record {id}: {e}"));
            }
        }
        if let Some(mut disk) = self.disk.take() {
            let ids: Vec<_> = disk.keys().cloned().collect();
            for id in ids {
                if let Some(value) = disk.promote(&id).expect("materialized disk record") {
                    self.data.insert(id, value);
                }
            }
        }
        for (id, p) in &self.cold {
            p.value(id, &self.cached);
        }
        for (id, p) in self.cold.drain() {
            let v = p.owned(&id);
            self.data.insert(id, v);
        }
        *self.cached.get_mut().unwrap() = HashSet::new();
    }
    pub fn get_mut<Q: ?Sized + AsRef<str>>(&mut self, key: &Q) -> Option<&mut V> {
        let key = key.as_ref();
        self.promote(key);
        let id = self.data.get_key_value(key)?.0.clone();
        self.mark(id);
        self.data.get_mut(key)
    }
    pub fn insert(&mut self, key: String, value: V) -> Option<V> {
        self.promote(&key);
        if let Some(disk) = self.disk.as_mut() {
            disk.shadow(&key);
        }
        self.mark(key.clone());
        self.data.insert(key, value)
    }
    pub fn remove<Q: ?Sized + AsRef<str>>(&mut self, key: &Q) -> Option<V> {
        let key = key.as_ref();
        self.promote(key);
        let id = self.data.get_key_value(key)?.0.clone();
        self.mark(id);
        self.data.remove(key)
    }
    pub(crate) fn discard(&mut self, key: &str) {
        self.cached.get_mut().unwrap().remove(key);
        if self.cold.remove(key).is_some() || self.data.remove(key).is_some() {
            self.mark(key.to_owned());
        } else if self.disk.as_ref().is_some_and(|disk| {
            disk.contains(key)
                .unwrap_or_else(|e| panic!("SelMem disk membership: {e}"))
        }) {
            self.discard_disk_record(key);
        }
    }
    pub fn entry(&mut self, key: String) -> std::collections::hash_map::Entry<'_, String, V> {
        self.promote(&key);
        if let Some(disk) = self.disk.as_mut() {
            disk.shadow(&key);
        }
        self.mark(key.clone());
        self.data.entry(key)
    }
    pub fn iter_mut(&mut self) -> std::collections::hash_map::IterMut<'_, String, V> {
        self.materialize();
        self.invalidate();
        self.data.iter_mut()
    }
    pub fn values_mut(&mut self) -> std::collections::hash_map::ValuesMut<'_, String, V> {
        self.materialize();
        self.invalidate();
        self.data.values_mut()
    }
    pub fn drain(&mut self) -> std::collections::hash_map::Drain<'_, String, V> {
        self.materialize();
        self.invalidate();
        self.data.drain()
    }
    pub fn clear(&mut self) {
        self.invalidate();
        self.cold.clear();
        self.data.clear();
        self.disk = None;
        *self.cached.get_mut().unwrap() = HashSet::new();
    }
    pub fn retain<F: FnMut(&String, &mut V) -> bool>(&mut self, f: F) {
        self.materialize();
        self.invalidate();
        self.data.retain(f);
    }
    pub(crate) fn has_pages(&self) -> bool {
        !self.cold.is_empty() || self.disk.is_some()
    }
    pub fn resident_len(&self) -> usize {
        self.data.len()
            + self.cached.lock().unwrap().len()
            + self.disk.as_deref().map_or(0, Directory::resident_len)
    }
    pub(crate) fn resident(&self) -> impl Iterator<Item = (&String, &V)> {
        self.data.iter()
    }
    pub(crate) fn get_resident(&self, id: &str) -> Option<&V> {
        self.data.get(id)
    }
    pub(crate) fn page_header(&self, id: &str) -> Option<&PageHeader> {
        self.cold.get(id).map(|p| &p.header)
    }
    pub(crate) fn page_headers(&self) -> impl Iterator<Item = (&String, &PageHeader)> {
        self.cold.iter().map(|(id, p)| (id, &p.header))
    }
    pub(crate) fn add_page(
        &mut self,
        id: String,
        header: PageHeader,
        loader: Loader<V>,
        projection: Option<Loader<V>>,
    ) {
        debug_assert!(self.disk.is_none());
        self.data.remove(&id);
        self.cached.get_mut().unwrap().remove(id.as_str());
        self.cold.insert(
            id,
            Page {
                loader,
                header,
                projection,
                value: std::sync::OnceLock::new(),
            },
        );
    }
    pub(crate) fn evict_reads(&mut self) -> usize {
        let cached = std::mem::take(self.cached.get_mut().unwrap());
        let count = cached.len();
        for id in cached {
            self.cold.get_mut(&id).unwrap().value.take();
        }
        count + self.disk.as_deref_mut().map_or(0, Directory::evict_reads)
    }

    pub(crate) fn set_disk_records(&mut self, count: usize, reader: Arc<dyn DiskRecords<V>>) {
        self.data = HashMap::new();
        self.cold = HashMap::new();
        *self.cached.get_mut().unwrap() = HashSet::new();
        self.disk = Some(Box::new(Directory::new(count, reader)));
    }

    pub(crate) fn has_disk_records(&self) -> bool {
        self.disk.is_some()
    }

    pub(crate) fn disk_record_visible(&self, id: &str) -> bool {
        self.disk.as_ref().is_some_and(|disk| disk.visible(id))
    }

    pub(crate) fn discard_disk_record(&mut self, id: &str) {
        if self
            .disk
            .as_mut()
            .is_some_and(|disk| disk.discard_known(id))
        {
            self.mark(id.to_owned());
        }
    }
    pub(crate) fn set_batch_loader(&mut self, loader: BatchLoader<V>) {
        self.batch_loader = Some(loader);
    }

    /// Fetch only cache misses, leaving already promoted values authoritative.
    pub(crate) fn prefetch_pages<'a>(&self, ids: impl IntoIterator<Item = &'a str>) {
        let Some(loader) = &self.batch_loader else {
            return;
        };
        let mut missing: Vec<_> = ids
            .into_iter()
            .filter(|id| {
                self.cold
                    .get(*id)
                    .is_some_and(|page| page.value.get().is_none())
            })
            .collect();
        if missing.is_empty() {
            return;
        }
        missing.sort_unstable();
        missing.dedup();
        loader(&missing, false, &mut |id, value| {
            self.cold[id].cache(id, value, &self.cached);
        })
        .unwrap_or_else(|e| panic!("SelMem batch page read: {e}"));
    }

    /// Projections are consumed without caching them as complete records.
    pub(crate) fn visit_index<'a>(
        &'a self,
        ids: impl IntoIterator<Item = &'a String>,
        mut f: impl FnMut(&str, &V),
    ) {
        let mut missing = Vec::new();
        for id in ids {
            if let Some(v) = self.data.get(id) {
                f(id, v);
            } else if let Some(page) = self.cold.get(id) {
                if let Some(v) = page.value.get() {
                    f(id, v);
                } else if self.batch_loader.is_some() {
                    missing.push(id.as_str());
                } else {
                    let project = page.projection.as_ref().unwrap_or(&page.loader);
                    let v = project(id).unwrap_or_else(|e| panic!("SelMem page {id}: {e}"));
                    f(id, &v);
                }
            }
        }
        if let Some(loader) = self.batch_loader.as_ref().filter(|_| !missing.is_empty()) {
            missing.sort_unstable();
            loader(&missing, true, &mut |id, value| f(id, &value))
                .unwrap_or_else(|e| panic!("SelMem batch projection read: {e}"));
        }
    }
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }
    pub(crate) fn pending_save(&self) -> Changes {
        self.saved.lock().unwrap().clone()
    }
    pub(crate) fn saved(&self) {
        *self.saved.lock().unwrap() = Changes::default();
    }
    pub(crate) fn take_index_changes(&self) -> Changes {
        std::mem::take(&mut *self.indexed.lock().unwrap())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_reads_keep_projections_separate_from_complete_pages() {
        let mut book = TrackedMap::default();
        let single: Loader<String> = std::sync::Arc::new(|id| panic!("individual read for {id}"));
        for id in ["a", "b", "c", "d"] {
            book.add_page(id.into(), PageHeader::default(), single.clone(), None);
        }
        let calls = std::sync::Arc::new(Mutex::new(Vec::new()));
        let recorded = calls.clone();
        book.set_batch_loader(std::sync::Arc::new(move |ids, projection, visit| {
            recorded.lock().unwrap().push((
                ids.iter().map(|id| id.to_string()).collect::<Vec<_>>(),
                projection,
            ));
            let prefix = if projection { "index" } else { "complete" };
            for id in ids {
                visit(id, format!("{prefix}-{id}"));
            }
            Ok(())
        }));

        book.prefetch_pages(["b", "a", "b", "missing"]);
        book.prefetch_pages(["a"]);
        *book.get_mut("a").unwrap() = "edited-a".into();
        let mut indexed = std::collections::BTreeMap::new();
        book.visit_index(book.keys(), |id, value| {
            indexed.insert(id.to_owned(), value.clone());
        });
        assert_eq!(indexed["a"], "edited-a");
        assert_eq!(indexed["b"], "complete-b");
        assert_eq!(indexed["c"], "index-c");
        assert_eq!(book.resident_len(), 2);
        assert_eq!(book.evict_reads(), 1);
        assert_eq!(book.resident_len(), 1);
        assert_eq!(
            *calls.lock().unwrap(),
            vec![
                (vec!["a".to_owned(), "b".to_owned()], false),
                (vec!["c".to_owned(), "d".to_owned()], true)
            ]
        );
    }

    #[test]
    fn unloaded_page_header_has_constant_size_across_payload_types() {
        assert_eq!(
            std::mem::size_of::<Page<u8>>(),
            std::mem::size_of::<Page<[u8; 8192]>>()
        );
    }

    #[test]
    fn eviction_visits_only_cached_pages_and_keeps_promoted_writes() {
        let mut book = TrackedMap::default();
        let loader: Loader<String> = std::sync::Arc::new(|id| Ok(id.to_owned()));
        for i in 0..4096 {
            book.add_page(
                format!("page-{i}"),
                PageHeader::default(),
                loader.clone(),
                None,
            );
        }
        assert_eq!(book.evict_reads(), 0);
        assert_eq!(book.try_get("page-1").unwrap().unwrap(), "page-1");
        assert_eq!(book.get_key_value("page-2").unwrap().1, "page-2");
        assert_eq!(book.get("page-2").unwrap(), "page-2");
        assert_eq!(book.resident_len(), 2);

        book.get_mut("page-1").unwrap().push_str(" edited");
        assert_eq!(book.evict_reads(), 1);
        assert_eq!(book.evict_reads(), 0);
        assert_eq!(book.get("page-1").unwrap(), "page-1 edited");
        assert_eq!(book.resident_len(), 1);

        // A shared iterator reads the resident records before paging cold ones.
        assert_eq!(book.values().take(3).count(), 3);
        assert_eq!(book.resident_len(), 3);
        assert_eq!(book.evict_reads(), 2);
        assert_eq!(book.len(), 4096);
    }
}
