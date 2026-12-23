//! Map mutations are tracked independently for persistence and the derived search index.
//! Bulk mutable access conservatively invalidates the whole map.
use std::borrow::Borrow;
use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::hash::Hash;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

#[derive(Clone, Debug)]
pub(crate) enum Changes {
    All,
    Keys(BTreeSet<String>),
}
impl Changes {
    fn mark(&mut self, key: String) {
        if let Self::Keys(keys) = self {
            keys.insert(key);
        }
    }
    fn empty() -> Self {
        Self::Keys(BTreeSet::new())
    }
}

pub(crate) type Loader<V> = std::sync::Arc<dyn Fn(&str) -> std::io::Result<V> + Send + Sync>;
#[derive(Clone, Debug, Default)]
pub(crate) struct PageHeader {
    pub status: Option<crate::TraceStatus>,
    pub proposition: bool,
    pub archive_id: Option<String>,
    pub released_from: Option<String>,
    pub created: u64,
    pub consolidated: Option<u64>,
    pub schema: Option<String>,
}
struct Page<V> {
    loader: Loader<V>,
    header: PageHeader,
    projection: Option<Loader<V>>,
    value: std::sync::OnceLock<V>,
}
impl<V> Page<V> {
    fn try_value(&self, id: &str) -> std::io::Result<&V> {
        if self.value.get().is_none() {
            let _ = self.value.set((self.loader)(id)?);
        }
        Ok(self.value.get().expect("page initialized"))
    }
    fn value(&self, id: &str) -> &V {
        self.try_value(id)
            .unwrap_or_else(|e| panic!("SelMem page {id}: {e}"))
    }
    fn owned(self, id: &str) -> V {
        let Self { loader, value, .. } = self;
        value
            .into_inner()
            .unwrap_or_else(|| loader(id).unwrap_or_else(|e| panic!("SelMem page {id}: {e}")))
    }
}

/// Logical map: keys include cold records. Mutation promotes a record.
/// A disk error is never interpreted as an absent memory.
pub struct TrackedMap<V> {
    data: HashMap<String, V>,
    cold: HashMap<String, Page<V>>,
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
impl<V, Q: ?Sized + Hash + Eq> std::ops::Index<&Q> for TrackedMap<V>
where
    String: Borrow<Q>,
{
    type Output = V;
    fn index(&self, key: &Q) -> &V {
        self.get(key).expect("no entry found for key")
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
        self.data.len() + self.cold.len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn contains_key<Q: ?Sized + Hash + Eq>(&self, key: &Q) -> bool
    where
        String: Borrow<Q>,
    {
        self.data.contains_key(key) || self.cold.contains_key(key)
    }
    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.data.keys().chain(self.cold.keys())
    }
    pub fn iter(&self) -> impl Iterator<Item = (&String, &V)> {
        self.data
            .iter()
            .chain(self.cold.iter().map(|(id, p)| (id, p.value(id))))
    }
    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.iter().map(|(_, v)| v)
    }
    pub fn try_get<Q: ?Sized + Hash + Eq>(&self, key: &Q) -> std::io::Result<Option<&V>>
    where
        String: Borrow<Q>,
    {
        if let Some(v) = self.data.get(key) {
            return Ok(Some(v));
        }
        self.cold
            .get_key_value(key)
            .map(|(id, p)| p.try_value(id))
            .transpose()
    }
    pub fn get<Q: ?Sized + Hash + Eq>(&self, key: &Q) -> Option<&V>
    where
        String: Borrow<Q>,
    {
        self.try_get(key)
            .unwrap_or_else(|e| panic!("SelMem page read: {e}"))
    }
    pub fn get_key_value<Q: ?Sized + Hash + Eq>(&self, key: &Q) -> Option<(&String, &V)>
    where
        String: Borrow<Q>,
    {
        self.data.get_key_value(key).or_else(|| {
            self.cold
                .get_key_value(key)
                .map(|(id, p)| (id, p.value(id)))
        })
    }
    fn promote<Q: ?Sized + Hash + Eq>(&mut self, key: &Q)
    where
        String: Borrow<Q>,
    {
        if let Some((id, p)) = self.cold.get_key_value(key) {
            p.value(id);
        }
        if let Some((id, p)) = self.cold.remove_entry(key) {
            let v = p.owned(&id);
            self.data.insert(id, v);
        }
    }
    fn materialize(&mut self) {
        for (id, p) in &self.cold {
            p.value(id);
        }
        for (id, p) in self.cold.drain() {
            let v = p.owned(&id);
            self.data.insert(id, v);
        }
    }
    pub fn get_mut<Q: ?Sized + Hash + Eq>(&mut self, key: &Q) -> Option<&mut V>
    where
        String: Borrow<Q>,
    {
        self.promote(key);
        let id = self.data.get_key_value(key)?.0.clone();
        self.mark(id);
        self.data.get_mut(key)
    }
    pub fn insert(&mut self, key: String, value: V) -> Option<V> {
        self.promote(&key);
        self.mark(key.clone());
        self.data.insert(key, value)
    }
    pub fn remove<Q: ?Sized + Hash + Eq>(&mut self, key: &Q) -> Option<V>
    where
        String: Borrow<Q>,
    {
        self.promote(key);
        let id = self.data.get_key_value(key)?.0.clone();
        self.mark(id);
        self.data.remove(key)
    }
    pub(crate) fn discard(&mut self, key: &str) {
        if self.cold.remove(key).is_some() || self.data.remove(key).is_some() {
            self.mark(key.to_owned());
        }
    }
    pub fn entry(&mut self, key: String) -> std::collections::hash_map::Entry<'_, String, V> {
        self.promote(&key);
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
    }
    pub fn retain<F: FnMut(&String, &mut V) -> bool>(&mut self, f: F) {
        self.materialize();
        self.invalidate();
        self.data.retain(f);
    }
    pub(crate) fn has_pages(&self) -> bool {
        !self.cold.is_empty()
    }
    pub fn resident_len(&self) -> usize {
        self.data.len()
            + self
                .cold
                .values()
                .filter(|p| p.value.get().is_some())
                .count()
    }
    pub(crate) fn resident(&self) -> impl Iterator<Item = (&String, &V)> {
        self.data.iter()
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
        self.data.remove(&id);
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
    pub(crate) fn evict_reads(&mut self) {
        for p in self.cold.values_mut() {
            p.value.take();
        }
    }
    /// Only the derived index may consume incomplete projections. Never
    /// return them to callers as a lived trace or cache them as full records.
    pub(crate) fn visit_index(&self, mut f: impl FnMut(&String, &V)) {
        for (id, v) in &self.data {
            f(id, v);
        }
        for (id, p) in &self.cold {
            if let Some(v) = p.value.get() {
                f(id, v);
            } else {
                let loader = p.projection.as_ref().unwrap_or(&p.loader);
                let v = loader(id).unwrap_or_else(|e| panic!("SelMem page {id}: {e}"));
                f(id, &v);
            }
        }
    }
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }
    pub(crate) fn pending_save(&self) -> Changes {
        self.saved.lock().unwrap().clone()
    }
    pub(crate) fn saved(&self) {
        *self.saved.lock().unwrap() = Changes::empty();
    }
    pub(crate) fn take_index_changes(&self) -> Changes {
        std::mem::replace(&mut *self.indexed.lock().unwrap(), Changes::empty())
    }
}
