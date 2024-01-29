//! Named roots.
//!
//! A root is a name a caller has pinned to a manifest — the last good build of
//! a target, a release someone wants to keep. Roots are what stops content
//! being reclaimed, so the set of them is the input any future collector would
//! start its reachability walk from.

use forge_core::{Digest, Error, Result};
use std::collections::BTreeMap;

/// Roots a [`RootSet::new`] set will hold.
pub const DEFAULT_ROOT_LIMIT: usize = 1 << 16;

/// Names pinned to manifest digests.
#[derive(Clone, Debug)]
pub struct RootSet {
    roots: BTreeMap<String, Digest>,
    limit: usize,
}

impl RootSet {
    /// An empty set bounded by [`DEFAULT_ROOT_LIMIT`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            roots: BTreeMap::new(),
            limit: DEFAULT_ROOT_LIMIT,
        }
    }

    /// An empty set holding at most `limit` roots.
    ///
    /// Reports `InvalidInput` for a zero limit.
    pub fn with_limit(limit: usize) -> Result<Self> {
        if limit == 0 {
            return Err(Error::invalid_input("a root limit of zero pins nothing"));
        }
        Ok(Self {
            roots: BTreeMap::new(),
            limit,
        })
    }

    /// Pin `name` to `manifest`, returning what it pointed at before.
    ///
    /// Repinning an existing name always succeeds — it frees no slot and needs
    /// none. Reports `InvalidInput` for an empty name and `Exhausted` when a
    /// new name would pass the limit.
    pub fn pin(&mut self, name: &str, manifest: Digest) -> Result<Option<Digest>> {
        if name.is_empty() {
            return Err(Error::invalid_input("a root name may not be empty"));
        }
        if !self.roots.contains_key(name) && self.roots.len() >= self.limit {
            return Err(Error::exhausted(format!(
                "the set holds its limit of {} roots",
                self.limit
            )));
        }
        Ok(self.roots.insert(name.to_owned(), manifest))
    }

    /// Unpin `name` and report what it pointed at.
    pub fn unpin(&mut self, name: &str) -> Option<Digest> {
        self.roots.remove(name)
    }

    /// What `name` points at.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<Digest> {
        self.roots.get(name).copied()
    }

    /// Whether `name` is pinned.
    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.roots.contains_key(name)
    }

    /// How many roots are pinned.
    #[must_use]
    pub fn len(&self) -> usize {
        self.roots.len()
    }

    /// Whether nothing is pinned.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.roots.is_empty()
    }

    /// The root ceiling.
    #[must_use]
    pub const fn limit(&self) -> usize {
        self.limit
    }

    /// Every name, ascending.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.roots.keys().map(String::as_str)
    }

    /// Every name and the manifest it points at, in name order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, Digest)> {
        self.roots
            .iter()
            .map(|(name, digest)| (name.as_str(), *digest))
    }

    /// The distinct manifests pinned, ascending.
    #[must_use]
    pub fn pinned_manifests(&self) -> Vec<Digest> {
        let mut seen: Vec<Digest> = self.roots.values().copied().collect();
        seen.sort_unstable();
        seen.dedup();
        seen
    }

    /// Unpin everything and report how many went.
    pub fn clear(&mut self) -> usize {
        let removed = self.roots.len();
        self.roots.clear();
        removed
    }
}

impl Default for RootSet {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pinned_name_reads_back() {
        let mut roots = RootSet::new();
        let manifest = Digest::of(b"tree");
        assert_eq!(roots.pin("//app:bin", manifest).unwrap(), None);
        assert_eq!(roots.get("//app:bin"), Some(manifest));
        assert!(roots.contains("//app:bin"));
    }

    #[test]
    fn repinning_reports_the_previous_target() {
        let mut roots = RootSet::new();
        let first = Digest::of(b"old");
        let second = Digest::of(b"new");
        roots.pin("//app:bin", first).unwrap();
        assert_eq!(roots.pin("//app:bin", second).unwrap(), Some(first));
        assert_eq!(roots.get("//app:bin"), Some(second));
        assert_eq!(roots.len(), 1);
    }

    #[test]
    fn an_empty_name_is_rejected() {
        let mut roots = RootSet::new();
        assert!(roots.pin("", Digest::of(b"tree")).is_err());
        assert!(roots.is_empty());
    }

    #[test]
    fn unpinning_reports_what_was_pinned() {
        let mut roots = RootSet::new();
        let manifest = Digest::of(b"tree");
        roots.pin("//app:bin", manifest).unwrap();
        assert_eq!(roots.unpin("//app:bin"), Some(manifest));
        assert_eq!(roots.unpin("//app:bin"), None);
    }

    #[test]
    fn a_zero_limit_is_rejected() {
        assert!(RootSet::with_limit(0).is_err());
    }

    #[test]
    fn pinning_a_new_name_past_the_limit_is_exhausted() {
        let mut roots = RootSet::with_limit(1).unwrap();
        roots.pin("first", Digest::of(b"a")).unwrap();
        let error = roots.pin("second", Digest::of(b"b")).unwrap_err();
        assert_eq!(error.kind(), forge_core::ErrorKind::Exhausted);
    }

    #[test]
    fn repinning_at_the_limit_still_succeeds() {
        let mut roots = RootSet::with_limit(1).unwrap();
        roots.pin("only", Digest::of(b"a")).unwrap();
        assert!(roots.pin("only", Digest::of(b"b")).is_ok());
    }

    #[test]
    fn names_are_listed_ascending() {
        let mut roots = RootSet::new();
        for name in ["c", "a", "b"] {
            roots.pin(name, Digest::of(name.as_bytes())).unwrap();
        }
        assert_eq!(roots.names().collect::<Vec<_>>(), vec!["a", "b", "c"]);
    }

    #[test]
    fn two_names_may_pin_the_same_manifest() {
        let mut roots = RootSet::new();
        let shared = Digest::of(b"same tree");
        roots.pin("stable", shared).unwrap();
        roots.pin("latest", shared).unwrap();
        assert_eq!(roots.len(), 2);
        assert_eq!(roots.pinned_manifests(), vec![shared]);
    }

    #[test]
    fn clearing_unpins_everything() {
        let mut roots = RootSet::new();
        roots.pin("a", Digest::of(b"a")).unwrap();
        roots.pin("b", Digest::of(b"b")).unwrap();
        assert_eq!(roots.clear(), 2);
        assert!(roots.is_empty());
    }
}
