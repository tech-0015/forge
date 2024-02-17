//! A bounded store of action results.
//!
//! Eviction is least-recently-used, and a read counts as a use: an entry that
//! keeps answering hits should not be thrown out ahead of one nobody has
//! touched since it was written. Recency is tracked with a counter rather than
//! a clock, so the eviction order is a function of the call sequence alone.

use crate::entry::CacheEntry;
use crate::key::CacheKey;
use forge_core::{Error, Result};
use std::collections::BTreeMap;

/// Entries an [`ActionCache::new`] cache will hold.
pub const DEFAULT_CAPACITY: usize = 1 << 14;

/// How a cache has been performing.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CacheStats {
    hits: u64,
    misses: u64,
    evictions: u64,
}

impl CacheStats {
    /// Lookups that found an entry.
    #[must_use]
    pub const fn hits(&self) -> u64 {
        self.hits
    }

    /// Lookups that found nothing.
    #[must_use]
    pub const fn misses(&self) -> u64 {
        self.misses
    }

    /// Entries thrown out to make room.
    #[must_use]
    pub const fn evictions(&self) -> u64 {
        self.evictions
    }

    /// Lookups of either kind.
    #[must_use]
    pub const fn lookups(&self) -> u64 {
        self.hits + self.misses
    }

    /// The share of lookups that hit, or nothing if there were none.
    #[must_use]
    pub fn hit_rate(&self) -> Option<f64> {
        if self.lookups() == 0 {
            return None;
        }
        Some(self.hits as f64 / self.lookups() as f64)
    }
}

#[derive(Clone, Debug)]
struct Slot {
    entry: CacheEntry,
    used_at: u64,
}

/// Action results, keyed and bounded.
#[derive(Clone, Debug)]
pub struct ActionCache {
    slots: BTreeMap<CacheKey, Slot>,
    capacity: usize,
    clock: u64,
    stats: CacheStats,
}

impl ActionCache {
    /// An empty cache bounded by [`DEFAULT_CAPACITY`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            slots: BTreeMap::new(),
            capacity: DEFAULT_CAPACITY,
            clock: 0,
            stats: CacheStats::default(),
        }
    }

    /// An empty cache holding at most `capacity` entries.
    ///
    /// Reports `InvalidInput` for a zero capacity, which could hold nothing.
    pub fn with_capacity(capacity: usize) -> Result<Self> {
        if capacity == 0 {
            return Err(Error::invalid_input("a capacity of zero caches nothing"));
        }
        Ok(Self {
            slots: BTreeMap::new(),
            capacity,
            clock: 0,
            stats: CacheStats::default(),
        })
    }

    /// The entry ceiling.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    /// How many entries are held.
    #[must_use]
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    /// Whether nothing is held.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// How the cache has been performing.
    #[must_use]
    pub const fn stats(&self) -> CacheStats {
        self.stats
    }

    /// Look `key` up, counting the lookup and refreshing the entry's recency.
    pub fn get(&mut self, key: &CacheKey) -> Option<&CacheEntry> {
        self.clock += 1;
        let clock = self.clock;
        match self.slots.get_mut(key) {
            Some(slot) => {
                slot.used_at = clock;
                self.stats.hits += 1;
                Some(&slot.entry)
            }
            None => {
                self.stats.misses += 1;
                None
            }
        }
    }

    /// Look `key` up without counting the lookup or touching recency.
    ///
    /// For a caller that wants to report on the cache rather than use it.
    #[must_use]
    pub fn peek(&self, key: &CacheKey) -> Option<&CacheEntry> {
        self.slots.get(key).map(|slot| &slot.entry)
    }

    /// Whether `key` is held, without touching recency.
    #[must_use]
    pub fn contains(&self, key: &CacheKey) -> bool {
        self.slots.contains_key(key)
    }

    /// Record `entry` under `key`, returning what was there before.
    ///
    /// Storing counts as a use, so a freshly written entry is the last thing
    /// evicted. Writing over an existing key needs no room and evicts nothing.
    pub fn insert(&mut self, key: CacheKey, entry: CacheEntry) -> Option<CacheEntry> {
        self.clock += 1;
        if let Some(slot) = self.slots.get_mut(&key) {
            slot.used_at = self.clock;
            return Some(std::mem::replace(&mut slot.entry, entry));
        }
        while self.slots.len() >= self.capacity {
            if !self.evict_one() {
                break;
            }
        }
        self.slots.insert(
            key,
            Slot {
                entry,
                used_at: self.clock,
            },
        );
        None
    }

    /// Throw out the least recently used entry, reporting whether one went.
    fn evict_one(&mut self) -> bool {
        let Some(victim) = self
            .slots
            .iter()
            .min_by_key(|(key, slot)| (slot.used_at, **key))
            .map(|(key, _)| *key)
        else {
            return false;
        };
        self.slots.remove(&victim);
        self.stats.evictions += 1;
        true
    }

    /// The key that would be evicted next, if anything would be.
    #[must_use]
    pub fn eviction_candidate(&self) -> Option<CacheKey> {
        self.slots
            .iter()
            .min_by_key(|(key, slot)| (slot.used_at, **key))
            .map(|(key, _)| *key)
    }

    /// Drop `key`, reporting what it held.
    pub fn remove(&mut self, key: &CacheKey) -> Option<CacheEntry> {
        self.slots.remove(key).map(|slot| slot.entry)
    }

    /// Drop everything and report how many entries went.
    ///
    /// Statistics are left alone: they describe the cache's history, and
    /// clearing it does not undo the lookups that already happened.
    pub fn clear(&mut self) -> usize {
        let removed = self.slots.len();
        self.slots.clear();
        removed
    }

    /// Every held key, ascending.
    pub fn keys(&self) -> impl Iterator<Item = &CacheKey> {
        self.slots.keys()
    }
}

impl Default for ActionCache {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_cas::Manifest;
    use forge_core::Digest;

    fn key(seed: &[u8]) -> CacheKey {
        CacheKey::from_digest(Digest::of(seed))
    }

    fn entry() -> CacheEntry {
        CacheEntry::success(Manifest::new())
    }

    #[test]
    fn a_stored_entry_reads_back() {
        let mut cache = ActionCache::new();
        assert!(cache.insert(key(b"a"), entry()).is_none());
        assert_eq!(cache.get(&key(b"a")), Some(&entry()));
        assert!(cache.contains(&key(b"a")));
    }

    #[test]
    fn an_absent_key_misses() {
        let mut cache = ActionCache::new();
        assert!(cache.get(&key(b"absent")).is_none());
        assert_eq!(cache.stats().misses(), 1);
        assert_eq!(cache.stats().hits(), 0);
    }

    #[test]
    fn a_zero_capacity_is_rejected() {
        assert!(ActionCache::with_capacity(0).is_err());
    }

    #[test]
    fn lookups_are_counted() {
        let mut cache = ActionCache::new();
        cache.insert(key(b"a"), entry());
        cache.get(&key(b"a"));
        cache.get(&key(b"b"));
        assert_eq!(cache.stats().hits(), 1);
        assert_eq!(cache.stats().misses(), 1);
        assert_eq!(cache.stats().lookups(), 2);
        assert_eq!(cache.stats().hit_rate(), Some(0.5));
    }

    #[test]
    fn a_cache_that_has_answered_nothing_has_no_hit_rate() {
        assert_eq!(ActionCache::new().stats().hit_rate(), None);
    }

    #[test]
    fn peeking_neither_counts_nor_touches() {
        let mut cache = ActionCache::with_capacity(2).unwrap();
        cache.insert(key(b"a"), entry());
        cache.insert(key(b"b"), entry());
        assert!(cache.peek(&key(b"a")).is_some());
        assert_eq!(cache.stats().lookups(), 0);
        cache.insert(key(b"c"), entry());
        assert!(!cache.contains(&key(b"a")));
    }

    #[test]
    fn the_least_recently_used_entry_is_evicted() {
        let mut cache = ActionCache::with_capacity(2).unwrap();
        cache.insert(key(b"a"), entry());
        cache.insert(key(b"b"), entry());
        cache.insert(key(b"c"), entry());
        assert!(!cache.contains(&key(b"a")));
        assert!(cache.contains(&key(b"b")));
        assert!(cache.contains(&key(b"c")));
        assert_eq!(cache.stats().evictions(), 1);
    }

    #[test]
    fn reading_an_entry_protects_it_from_eviction() {
        let mut cache = ActionCache::with_capacity(2).unwrap();
        cache.insert(key(b"a"), entry());
        cache.insert(key(b"b"), entry());
        cache.get(&key(b"a"));
        cache.insert(key(b"c"), entry());
        assert!(cache.contains(&key(b"a")));
        assert!(!cache.contains(&key(b"b")));
    }

    #[test]
    fn rewriting_an_entry_protects_it_from_eviction() {
        let mut cache = ActionCache::with_capacity(2).unwrap();
        cache.insert(key(b"a"), entry());
        cache.insert(key(b"b"), entry());
        cache.insert(key(b"a"), entry());
        cache.insert(key(b"c"), entry());
        assert!(cache.contains(&key(b"a")));
        assert!(!cache.contains(&key(b"b")));
    }

    #[test]
    fn rewriting_a_key_needs_no_room_and_evicts_nothing() {
        let mut cache = ActionCache::with_capacity(1).unwrap();
        cache.insert(key(b"a"), entry());
        let previous = cache.insert(key(b"a"), CacheEntry::failure(1, Manifest::new()).unwrap());
        assert_eq!(previous, Some(entry()));
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.stats().evictions(), 0);
    }

    #[test]
    fn a_single_slot_cache_holds_the_newest_entry() {
        let mut cache = ActionCache::with_capacity(1).unwrap();
        cache.insert(key(b"a"), entry());
        cache.insert(key(b"b"), entry());
        assert_eq!(cache.len(), 1);
        assert!(cache.contains(&key(b"b")));
    }

    #[test]
    fn the_eviction_candidate_is_the_one_that_goes() {
        let mut cache = ActionCache::with_capacity(2).unwrap();
        cache.insert(key(b"a"), entry());
        cache.insert(key(b"b"), entry());
        let doomed = cache.eviction_candidate().unwrap();
        cache.insert(key(b"c"), entry());
        assert!(!cache.contains(&doomed));
    }

    #[test]
    fn an_empty_cache_has_no_eviction_candidate() {
        assert_eq!(ActionCache::new().eviction_candidate(), None);
    }

    #[test]
    fn removal_takes_the_entry_out() {
        let mut cache = ActionCache::new();
        cache.insert(key(b"a"), entry());
        assert_eq!(cache.remove(&key(b"a")), Some(entry()));
        assert!(cache.is_empty());
        assert_eq!(cache.remove(&key(b"a")), None);
    }

    #[test]
    fn clearing_drops_entries_but_keeps_the_history() {
        let mut cache = ActionCache::new();
        cache.insert(key(b"a"), entry());
        cache.get(&key(b"a"));
        assert_eq!(cache.clear(), 1);
        assert!(cache.is_empty());
        assert_eq!(cache.stats().hits(), 1);
    }

    #[test]
    fn keys_are_listed_ascending() {
        let mut cache = ActionCache::new();
        for seed in [b"c".as_ref(), b"a".as_ref(), b"b".as_ref()] {
            cache.insert(key(seed), entry());
        }
        let listed: Vec<CacheKey> = cache.keys().copied().collect();
        let mut sorted = listed.clone();
        sorted.sort_unstable();
        assert_eq!(listed, sorted);
    }

    #[test]
    fn a_filled_cache_can_be_refilled_after_clearing() {
        let mut cache = ActionCache::with_capacity(2).unwrap();
        cache.insert(key(b"a"), entry());
        cache.insert(key(b"b"), entry());
        cache.clear();
        cache.insert(key(b"c"), entry());
        cache.insert(key(b"d"), entry());
        assert_eq!(cache.len(), 2);
    }

    #[test]
    fn eviction_order_does_not_depend_on_key_order() {
        let mut cache = ActionCache::with_capacity(2).unwrap();
        cache.insert(key(b"zzz"), entry());
        cache.insert(key(b"aaa"), entry());
        cache.insert(key(b"mmm"), entry());
        assert!(!cache.contains(&key(b"zzz")));
        assert!(cache.contains(&key(b"aaa")));
    }
}
