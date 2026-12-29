//! A committed directory for maps whose keys can stay in their backing store.
use std::collections::{hash_map::RandomState, HashSet};
use std::hash::BuildHasher;
use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

pub(crate) trait DiskRecords<V>: Send + Sync {
    fn ids(&self) -> io::Result<Vec<String>>;
    fn contains(&self, id: &str) -> io::Result<bool>;
    fn load(&self, id: &str) -> io::Result<Option<V>>;
}

struct Row<V> {
    id: String,
    value: OnceLock<Box<V>>,
}

struct Point<V> {
    row: Row<V>,
    next: OnceLock<Box<Point<V>>>,
}

// Immutable reads can return references to these cells. Clearing them requires
// an exclusive borrow, just like evicting an ordinary cold page.
const SHARDS: usize = 256;
type PointCache<V> = Box<[OnceLock<Box<Point<V>>>]>;

pub(super) struct Directory<V> {
    reader: Arc<dyn DiskRecords<V>>,
    remaining: usize,
    shadowed: HashSet<String>,
    listing: OnceLock<Vec<Row<V>>>,
    points: PointCache<V>,
    hash: RandomState,
    cached: AtomicUsize,
}

impl<V> Directory<V> {
    pub(super) fn new(count: usize, reader: Arc<dyn DiskRecords<V>>) -> Self {
        Self {
            reader,
            remaining: count,
            shadowed: HashSet::new(),
            listing: OnceLock::new(),
            points: (0..SHARDS).map(|_| OnceLock::new()).collect(),
            hash: RandomState::new(),
            cached: AtomicUsize::new(0),
        }
    }

    pub(super) fn len(&self) -> usize {
        self.remaining
    }

    pub(super) fn resident_len(&self) -> usize {
        self.cached.load(Ordering::Relaxed)
    }

    pub(super) fn visible(&self, id: &str) -> bool {
        !self.shadowed.contains(id)
    }

    pub(super) fn shadow(&mut self, id: &str) {
        self.shadowed.insert(id.to_owned());
    }

    pub(super) fn discard_known(&mut self, id: &str) -> bool {
        if self.shadowed.insert(id.to_owned()) {
            self.remaining -= 1;
            self.take_cached(id);
            return true;
        }
        false
    }

    fn shard(&self, id: &str) -> usize {
        self.hash.hash_one(id) as usize % SHARDS
    }

    fn point(&self, id: &str) -> Option<&Row<V>> {
        let mut link = &self.points[self.shard(id)];
        while let Some(node) = link.get() {
            if node.row.id == id {
                return Some(&node.row);
            }
            link = &node.next;
        }
        None
    }

    fn position(list: &[Row<V>], id: &str) -> Option<usize> {
        list.binary_search_by(|row| row.id.as_str().cmp(id)).ok()
    }

    pub(super) fn contains(&self, id: &str) -> io::Result<bool> {
        if !self.visible(id) || self.remaining == 0 {
            return Ok(false);
        }
        if self.point(id).is_some() {
            return Ok(true);
        }
        match self.listing.get() {
            Some(list) => Ok(Self::position(list, id).is_some()),
            None => self.reader.contains(id),
        }
    }

    pub(super) fn get(&self, id: &str) -> io::Result<Option<(&String, &V)>> {
        if !self.visible(id) || self.remaining == 0 {
            return Ok(None);
        }
        if let Some(list) = self.listing.get() {
            if let Some(row) = Self::position(list, id).map(|index| &list[index]) {
                let row = self.point(id).unwrap_or(row);
                if let Some(value) = row.value.get() {
                    return Ok(Some((&row.id, value)));
                }
                let value = self.reader.load(id)?.ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("missing disk record {id}"),
                    )
                })?;
                let value = row.value.get_or_init(|| {
                    self.cached.fetch_add(1, Ordering::Relaxed);
                    Box::new(value)
                });
                return Ok(Some((&row.id, value)));
            }
            return Ok(None);
        }

        let mut link = &self.points[self.shard(id)];
        let mut loaded = None;
        loop {
            if link.get().is_none() && loaded.is_none() {
                loaded = self.reader.load(id)?;
                if loaded.is_none() {
                    return Ok(None);
                }
            }
            let node = link.get_or_init(|| {
                self.cached.fetch_add(1, Ordering::Relaxed);
                Box::new(Point {
                    row: Row {
                        id: id.to_owned(),
                        value: OnceLock::from(Box::new(loaded.take().unwrap())),
                    },
                    next: OnceLock::new(),
                })
            });
            if node.row.id == id {
                return Ok(node
                    .row
                    .value
                    .get()
                    .map(|value| (&node.row.id, value.as_ref())));
            }
            link = &node.next;
        }
    }

    pub(super) fn keys(&self) -> impl Iterator<Item = &String> {
        self.listing
            .get_or_init(|| {
                let mut ids = self
                    .reader
                    .ids()
                    .unwrap_or_else(|e| panic!("SelMem disk keys: {e}"));
                ids.sort_unstable();
                ids.into_iter()
                    .map(|id| Row {
                        id,
                        value: OnceLock::new(),
                    })
                    .collect()
            })
            .iter()
            .filter(|row| self.visible(&row.id))
            .map(|row| &row.id)
    }

    fn take_cached(&mut self, id: &str) -> Option<V> {
        let index = self.shard(id);
        let mut link = &mut self.points[index];
        let mut value = None;
        while let Some(node) = link.get_mut() {
            if node.row.id == id {
                value = node.row.value.take();
                break;
            }
            link = &mut node.next;
        }
        if let Some(list) = self.listing.get_mut() {
            if let Some(index) = Self::position(list, id) {
                // A point lookup and an explicit enumeration can race.
                if let Some(other) = list[index].value.take() {
                    if value.is_some() {
                        *self.cached.get_mut() -= 1;
                    } else {
                        value = Some(other);
                    }
                }
            }
        }
        value.map(|value| {
            *self.cached.get_mut() -= 1;
            *value
        })
    }

    pub(super) fn promote(&mut self, id: &str) -> io::Result<Option<V>> {
        if !self.visible(id) || self.remaining == 0 {
            return Ok(None);
        }
        let value = match self.take_cached(id) {
            Some(value) => Some(value),
            None => self.reader.load(id)?,
        };
        if value.is_some() {
            self.shadow(id);
            self.remaining -= 1;
        }
        Ok(value)
    }

    pub(super) fn evict_reads(&mut self) -> usize {
        for root in &mut self.points {
            let mut next = root.take();
            while let Some(mut node) = next {
                next = node.next.take();
            }
        }
        self.listing.take();
        std::mem::take(self.cached.get_mut())
    }
}

impl<V> Drop for Directory<V> {
    fn drop(&mut self) {
        self.evict_reads();
    }
}
