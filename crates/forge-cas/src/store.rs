//! Blobs, addressed by the digest of their bytes.

use forge_core::{Digest, Error, Result};
use std::collections::BTreeMap;

/// Bytes a [`CasStore::new`] store will hold.
pub const DEFAULT_BYTE_LIMIT: u64 = 1 << 32;

/// Stores byte strings under their content address.
///
/// Storing the same bytes twice is not an error and does not double the space
/// used — that is the whole point of addressing by content.
#[derive(Clone, Debug)]
pub struct CasStore {
    blobs: BTreeMap<Digest, Vec<u8>>,
    byte_limit: u64,
    bytes_used: u64,
}

impl CasStore {
    /// An empty store bounded by [`DEFAULT_BYTE_LIMIT`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            blobs: BTreeMap::new(),
            byte_limit: DEFAULT_BYTE_LIMIT,
            bytes_used: 0,
        }
    }

    /// An empty store holding at most `byte_limit` bytes.
    ///
    /// Reports `InvalidInput` for a zero limit.
    pub fn with_byte_limit(byte_limit: u64) -> Result<Self> {
        if byte_limit == 0 {
            return Err(Error::invalid_input("a byte limit of zero stores nothing"));
        }
        Ok(Self {
            blobs: BTreeMap::new(),
            byte_limit,
            bytes_used: 0,
        })
    }

    /// Store `content` and return its address.
    ///
    /// Storing content already held is a no-op that returns the same address.
    /// Reports `Exhausted` when new content would exceed the byte limit; a
    /// rejected write stores nothing.
    pub fn put(&mut self, content: &[u8]) -> Result<Digest> {
        let digest = Digest::of(content);
        if self.blobs.contains_key(&digest) {
            return Ok(digest);
        }
        let size = content.len() as u64;
        if self.bytes_used + size > self.byte_limit {
            return Err(Error::exhausted(format!(
                "storing {size} bytes would exceed the {} byte limit",
                self.byte_limit
            )));
        }
        self.blobs.insert(digest, content.to_vec());
        self.bytes_used += size;
        Ok(digest)
    }

    /// The bytes stored under `digest`.
    #[must_use]
    pub fn get(&self, digest: &Digest) -> Option<&[u8]> {
        self.blobs.get(digest).map(Vec::as_slice)
    }

    /// Whether `digest` is stored.
    #[must_use]
    pub fn contains(&self, digest: &Digest) -> bool {
        self.blobs.contains_key(digest)
    }

    /// The size of the blob stored under `digest`.
    #[must_use]
    pub fn size_of(&self, digest: &Digest) -> Option<u64> {
        self.blobs.get(digest).map(|bytes| bytes.len() as u64)
    }

    /// Remove `digest` and return its bytes.
    pub fn remove(&mut self, digest: &Digest) -> Option<Vec<u8>> {
        let bytes = self.blobs.remove(digest)?;
        self.bytes_used -= bytes.len() as u64;
        Some(bytes)
    }

    /// How many blobs are stored.
    #[must_use]
    pub fn len(&self) -> usize {
        self.blobs.len()
    }

    /// Whether nothing is stored.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.blobs.is_empty()
    }

    /// How many bytes are stored.
    #[must_use]
    pub const fn bytes_used(&self) -> u64 {
        self.bytes_used
    }

    /// The byte ceiling.
    #[must_use]
    pub const fn byte_limit(&self) -> u64 {
        self.byte_limit
    }

    /// Every stored address, ascending.
    pub fn digests(&self) -> impl Iterator<Item = &Digest> {
        self.blobs.keys()
    }

    /// Remove everything.
    pub fn clear(&mut self) -> usize {
        let removed = self.blobs.len();
        self.blobs.clear();
        self.bytes_used = 0;
        removed
    }

    /// Check that every blob still hashes to the address it is filed under.
    ///
    /// Reports the first address whose bytes disagree. An in-memory store can
    /// only fail this if something wrote through a bug, which is exactly the
    /// case worth catching before the bytes reach a cache.
    pub fn verify(&self) -> Result<()> {
        for (digest, bytes) in &self.blobs {
            if Digest::of(bytes) != *digest {
                return Err(Error::corrupted(format!(
                    "blob filed under {digest} hashes to {}",
                    Digest::of(bytes)
                )));
            }
        }
        Ok(())
    }
}

impl Default for CasStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_content_reads_back_under_its_address() {
        let mut store = CasStore::new();
        let digest = store.put(b"object code").unwrap();
        assert_eq!(store.get(&digest), Some(&b"object code"[..]));
        assert!(store.contains(&digest));
    }

    #[test]
    fn identical_content_is_stored_once() {
        let mut store = CasStore::new();
        let first = store.put(b"same").unwrap();
        let second = store.put(b"same").unwrap();
        assert_eq!(first, second);
        assert_eq!(store.len(), 1);
        assert_eq!(store.bytes_used(), 4);
    }

    #[test]
    fn different_content_gets_different_addresses() {
        let mut store = CasStore::new();
        let left = store.put(b"one").unwrap();
        let right = store.put(b"two").unwrap();
        assert_ne!(left, right);
        assert_eq!(store.len(), 2);
    }

    #[test]
    fn an_absent_address_reads_nothing() {
        let store = CasStore::new();
        assert_eq!(store.get(&Digest::of(b"never stored")), None);
        assert_eq!(store.size_of(&Digest::of(b"never stored")), None);
    }

    #[test]
    fn empty_content_is_storable_and_addressable() {
        let mut store = CasStore::new();
        let digest = store.put(b"").unwrap();
        assert_eq!(store.get(&digest), Some(&b""[..]));
        assert_eq!(store.bytes_used(), 0);
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn removal_frees_the_bytes_it_held() {
        let mut store = CasStore::new();
        let digest = store.put(b"transient").unwrap();
        assert_eq!(store.remove(&digest), Some(b"transient".to_vec()));
        assert_eq!(store.bytes_used(), 0);
        assert!(!store.contains(&digest));
        assert_eq!(store.remove(&digest), None);
    }

    #[test]
    fn a_zero_byte_limit_is_rejected() {
        assert!(CasStore::with_byte_limit(0).is_err());
    }

    #[test]
    fn storing_past_the_byte_limit_is_exhausted() {
        let mut store = CasStore::with_byte_limit(8).unwrap();
        store.put(b"12345678").unwrap();
        let error = store.put(b"more").unwrap_err();
        assert_eq!(error.kind(), forge_core::ErrorKind::Exhausted);
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn re_storing_known_content_does_not_consume_the_limit() {
        let mut store = CasStore::with_byte_limit(8).unwrap();
        let digest = store.put(b"12345678").unwrap();
        assert_eq!(store.put(b"12345678").unwrap(), digest);
        assert_eq!(store.bytes_used(), 8);
    }

    #[test]
    fn clearing_frees_everything() {
        let mut store = CasStore::new();
        store.put(b"a").unwrap();
        store.put(b"b").unwrap();
        assert_eq!(store.clear(), 2);
        assert!(store.is_empty());
        assert_eq!(store.bytes_used(), 0);
    }

    #[test]
    fn addresses_are_listed_ascending() {
        let mut store = CasStore::new();
        for content in [b"a".as_ref(), b"b".as_ref(), b"c".as_ref()] {
            store.put(content).unwrap();
        }
        let listed: Vec<Digest> = store.digests().copied().collect();
        let mut sorted = listed.clone();
        sorted.sort_unstable();
        assert_eq!(listed, sorted);
    }

    #[test]
    fn an_untouched_store_verifies() {
        let mut store = CasStore::new();
        store.put(b"honest bytes").unwrap();
        assert!(store.verify().is_ok());
    }
}
