//! What an action produced: a set of paths, each with its content address.

use forge_core::{Digest, DigestBuilder, Error, PathKey, Result};
use std::collections::BTreeMap;

/// One file in a [`Manifest`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ManifestEntry {
    digest: Digest,
    size: u64,
    executable: bool,
}

impl ManifestEntry {
    /// An entry for content of `size` bytes stored under `digest`.
    #[must_use]
    pub const fn new(digest: Digest, size: u64) -> Self {
        Self {
            digest,
            size,
            executable: false,
        }
    }

    /// This entry marked executable.
    #[must_use]
    pub const fn executable(mut self) -> Self {
        self.executable = true;
        self
    }

    /// The content address.
    #[must_use]
    pub const fn digest(&self) -> Digest {
        self.digest
    }

    /// The content length.
    #[must_use]
    pub const fn size(&self) -> u64 {
        self.size
    }

    /// Whether the file should be made executable when materialized.
    #[must_use]
    pub const fn is_executable(&self) -> bool {
        self.executable
    }
}

/// A set of output paths and what each of them contains.
///
/// Entries are held in path order, so two manifests describing the same tree
/// compare equal and digest the same however they were assembled.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Manifest {
    entries: BTreeMap<PathKey, ManifestEntry>,
}

impl Manifest {
    /// A manifest describing nothing.
    #[must_use]
    pub fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    /// Record `entry` at `path`, returning what was recorded there before.
    ///
    /// Reports `Conflict` when `path` is already recorded with different
    /// content, because an action that writes one path twice with two answers
    /// has no reproducible output.
    pub fn insert(&mut self, path: PathKey, entry: ManifestEntry) -> Result<Option<ManifestEntry>> {
        if let Some(existing) = self.entries.get(&path) {
            if *existing != entry {
                return Err(Error::conflict(format!(
                    "{path} is already recorded with different content"
                )));
            }
        }
        Ok(self.entries.insert(path, entry))
    }

    /// The entry recorded at `path`.
    #[must_use]
    pub fn get(&self, path: &PathKey) -> Option<&ManifestEntry> {
        self.entries.get(path)
    }

    /// Whether `path` is recorded.
    #[must_use]
    pub fn contains(&self, path: &PathKey) -> bool {
        self.entries.contains_key(path)
    }

    /// Remove `path`.
    pub fn remove(&mut self, path: &PathKey) -> Option<ManifestEntry> {
        self.entries.remove(path)
    }

    /// How many paths are recorded.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether nothing is recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Every path, ascending.
    pub fn paths(&self) -> impl Iterator<Item = &PathKey> {
        self.entries.keys()
    }

    /// Every path and entry, in path order.
    pub fn iter(&self) -> impl Iterator<Item = (&PathKey, &ManifestEntry)> {
        self.entries.iter()
    }

    /// The total size of every recorded file.
    #[must_use]
    pub fn total_size(&self) -> u64 {
        self.entries.values().map(ManifestEntry::size).sum()
    }

    /// The distinct content addresses, ascending.
    #[must_use]
    pub fn distinct_digests(&self) -> Vec<Digest> {
        let mut seen: Vec<Digest> = self.entries.values().map(ManifestEntry::digest).collect();
        seen.sort_unstable();
        seen.dedup();
        seen
    }

    /// A digest naming this exact tree.
    #[must_use]
    pub fn digest(&self) -> Digest {
        let mut builder = DigestBuilder::new();
        builder.absorb_u64(self.entries.len() as u64);
        for (path, entry) in &self.entries {
            builder.absorb_str(path.as_str());
            builder.absorb_digest(&entry.digest());
            builder.absorb_u64(entry.size());
            builder.absorb_u64(u64::from(entry.is_executable()));
        }
        builder.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(raw: &str) -> PathKey {
        PathKey::new(raw).unwrap()
    }

    fn entry(content: &[u8]) -> ManifestEntry {
        ManifestEntry::new(Digest::of(content), content.len() as u64)
    }

    #[test]
    fn a_recorded_path_reads_back() {
        let mut manifest = Manifest::new();
        manifest.insert(path("out/app"), entry(b"binary")).unwrap();
        assert_eq!(manifest.get(&path("out/app")), Some(&entry(b"binary")));
        assert!(manifest.contains(&path("out/app")));
        assert_eq!(manifest.len(), 1);
    }

    #[test]
    fn recording_the_same_content_twice_is_accepted() {
        let mut manifest = Manifest::new();
        manifest.insert(path("out/app"), entry(b"binary")).unwrap();
        let previous = manifest.insert(path("out/app"), entry(b"binary")).unwrap();
        assert_eq!(previous, Some(entry(b"binary")));
        assert_eq!(manifest.len(), 1);
    }

    #[test]
    fn recording_a_path_twice_with_different_content_conflicts() {
        let mut manifest = Manifest::new();
        manifest.insert(path("out/app"), entry(b"one")).unwrap();
        let error = manifest.insert(path("out/app"), entry(b"two")).unwrap_err();
        assert_eq!(error.kind(), forge_core::ErrorKind::Conflict);
        assert_eq!(manifest.get(&path("out/app")), Some(&entry(b"one")));
    }

    #[test]
    fn paths_are_listed_ascending() {
        let mut manifest = Manifest::new();
        for name in ["out/c", "out/a", "out/b"] {
            manifest.insert(path(name), entry(name.as_bytes())).unwrap();
        }
        let listed: Vec<&str> = manifest.paths().map(PathKey::as_str).collect();
        assert_eq!(listed, vec!["out/a", "out/b", "out/c"]);
    }

    #[test]
    fn assembly_order_does_not_change_the_digest() {
        let mut forward = Manifest::new();
        forward.insert(path("out/a"), entry(b"a")).unwrap();
        forward.insert(path("out/b"), entry(b"b")).unwrap();
        let mut backward = Manifest::new();
        backward.insert(path("out/b"), entry(b"b")).unwrap();
        backward.insert(path("out/a"), entry(b"a")).unwrap();
        assert_eq!(forward.digest(), backward.digest());
        assert_eq!(forward, backward);
    }

    #[test]
    fn the_digest_follows_the_content() {
        let mut left = Manifest::new();
        left.insert(path("out/a"), entry(b"one")).unwrap();
        let mut right = Manifest::new();
        right.insert(path("out/a"), entry(b"two")).unwrap();
        assert_ne!(left.digest(), right.digest());
    }

    #[test]
    fn the_digest_follows_the_path() {
        let mut left = Manifest::new();
        left.insert(path("out/a"), entry(b"same")).unwrap();
        let mut right = Manifest::new();
        right.insert(path("out/b"), entry(b"same")).unwrap();
        assert_ne!(left.digest(), right.digest());
    }

    #[test]
    fn the_executable_bit_changes_the_digest() {
        let mut plain = Manifest::new();
        plain.insert(path("out/app"), entry(b"elf")).unwrap();
        let mut runnable = Manifest::new();
        runnable
            .insert(path("out/app"), entry(b"elf").executable())
            .unwrap();
        assert_ne!(plain.digest(), runnable.digest());
        assert!(runnable.get(&path("out/app")).unwrap().is_executable());
    }

    #[test]
    fn an_empty_manifest_has_a_stable_digest() {
        assert_eq!(Manifest::new().digest(), Manifest::new().digest());
        assert!(Manifest::new().is_empty());
    }

    #[test]
    fn removal_takes_the_entry_out() {
        let mut manifest = Manifest::new();
        manifest.insert(path("out/app"), entry(b"gone")).unwrap();
        assert_eq!(manifest.remove(&path("out/app")), Some(entry(b"gone")));
        assert!(manifest.is_empty());
        assert_eq!(manifest.remove(&path("out/app")), None);
    }

    #[test]
    fn duplicate_content_counts_once_among_distinct_digests() {
        let mut manifest = Manifest::new();
        manifest.insert(path("out/a"), entry(b"same")).unwrap();
        manifest.insert(path("out/b"), entry(b"same")).unwrap();
        assert_eq!(manifest.len(), 2);
        assert_eq!(manifest.distinct_digests().len(), 1);
        assert_eq!(manifest.total_size(), 8);
    }
}
