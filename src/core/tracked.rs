//! Map mutations are tracked independently for persistence and the derived search index.
//! Bulk mutable access conservatively invalidates the whole map.
use std::borrow::Borrow;
use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::hash::Hash;
use std::ops::{Deref, DerefMut};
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

/// A HashMap-compatible book with conservative invalidation on arbitrary mutation.
/// Cloning or replacing a whole book creates a new generation.
pub struct TrackedMap<V> {
    data: HashMap<String, V>,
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
        Self::from(self.data.clone())
    }
}
impl<V: fmt::Debug> fmt::Debug for TrackedMap<V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.data.fmt(f)
    }
}
impl<V: PartialEq> PartialEq for TrackedMap<V> {
    fn eq(&self, other: &Self) -> bool {
        self.data == other.data
    }
}
impl<V: Eq> Eq for TrackedMap<V> {}
impl<V> Deref for TrackedMap<V> {
    type Target = HashMap<String, V>;
    fn deref(&self) -> &Self::Target {
        &self.data
    }
}
impl<V> DerefMut for TrackedMap<V> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.invalidate();
        &mut self.data
    }
}
impl<'a, V> IntoIterator for &'a TrackedMap<V> {
    type Item = (&'a String, &'a V);
    type IntoIter = std::collections::hash_map::Iter<'a, String, V>;
    fn into_iter(self) -> Self::IntoIter {
        self.data.iter()
    }
}
impl<'a, V> IntoIterator for &'a mut TrackedMap<V> {
    type Item = (&'a String, &'a mut V);
    type IntoIter = std::collections::hash_map::IterMut<'a, String, V>;
    fn into_iter(self) -> Self::IntoIter {
        self.invalidate();
        self.data.iter_mut()
    }
}
impl<V> IntoIterator for TrackedMap<V> {
    type Item = (String, V);
    type IntoIter = std::collections::hash_map::IntoIter<String, V>;
    fn into_iter(self) -> Self::IntoIter {
        self.data.into_iter()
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
    pub fn insert(&mut self, key: String, value: V) -> Option<V> {
        self.mark(key.clone());
        self.data.insert(key, value)
    }
    pub fn get_mut<Q: ?Sized + Hash + Eq>(&mut self, key: &Q) -> Option<&mut V>
    where String: Borrow<Q> {
        let id = self.data.get_key_value(key)?.0.clone();
        self.mark(id);
        self.data.get_mut(key)
    }
    pub fn remove<Q: ?Sized + Hash + Eq>(&mut self, key: &Q) -> Option<V>
    where String: Borrow<Q> {
        let id = self.data.get_key_value(key)?.0.clone();
        self.mark(id);
        self.data.remove(key)
    }
    pub fn entry(&mut self, key: String) -> std::collections::hash_map::Entry<'_, String, V> {
        self.mark(key.clone());
        self.data.entry(key)
    }
    pub(crate) fn generation(&self) -> u64 { self.generation }
    pub(crate) fn pending_save(&self) -> Changes { self.saved.lock().unwrap().clone() }
    pub(crate) fn saved(&self) { *self.saved.lock().unwrap() = Changes::empty(); }
    pub(crate) fn take_index_changes(&self) -> Changes {
        std::mem::replace(&mut *self.indexed.lock().unwrap(), Changes::empty())
    }
}
