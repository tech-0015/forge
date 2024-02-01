//! The tree an action is given.
//!
//! A layout maps sandbox-relative paths to the content staged there. The
//! interesting rule is that a path cannot be both a file and a directory: if
//! `lib/util` holds bytes, then `lib/util/extra` cannot, and a spec that asks
//! for both describes a tree nobody can create. Catching that here means the
//! failure is a rejected spec rather than a half-built sandbox.

use forge_cas::Manifest;
use forge_core::{Digest, DigestBuilder, Error, PathKey, Result};
use std::collections::{BTreeMap, BTreeSet};

/// One file staged into a sandbox.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LayoutEntry {
    digest: Digest,
    executable: bool,
}

impl LayoutEntry {
    /// An entry staging the content stored under `digest`.
    #[must_use]
    pub const fn new(digest: Digest) -> Self {
        Self {
            digest,
            executable: false,
        }
    }

    /// This entry marked executable.
    #[must_use]
    pub const fn executable(mut self) -> Self {
        self.executable = true;
        self
    }

    /// The content address staged here.
    #[must_use]
    pub const fn digest(&self) -> Digest {
        self.digest
    }

    /// Whether the staged file should be executable.
    #[must_use]
    pub const fn is_executable(&self) -> bool {
        self.executable
    }
}

/// Paths staged into a sandbox and what each holds.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Layout {
    entries: BTreeMap<PathKey, LayoutEntry>,
}

impl Layout {
    /// A layout staging nothing.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Stage `entry` at `path`.
    ///
    /// Staging the same content at the same path twice is accepted. Reports
    /// `Conflict` when `path` already holds different content, or when it
    /// would have to be both a file and a directory.
    pub fn stage(&mut self, path: PathKey, entry: LayoutEntry) -> Result<()> {
        if let Some(existing) = self.entries.get(&path) {
            if *existing == entry {
                return Ok(());
            }
            return Err(Error::conflict(format!(
                "{path} is already staged with different content"
            )));
        }
        if let Some(other) = self.clashing_path(&path) {
            return Err(Error::conflict(format!(
                "{path} and {other} cannot both exist: one is a directory of the other"
            )));
        }
        self.entries.insert(path, entry);
        Ok(())
    }

    /// The already-staged path that `candidate` could not coexist with.
    fn clashing_path(&self, candidate: &PathKey) -> Option<PathKey> {
        self.entries
            .keys()
            .find(|staged| {
                (candidate.starts_with(staged) || staged.starts_with(candidate))
                    && *staged != candidate
            })
            .cloned()
    }

    /// Whether `path` could be staged without a clash.
    #[must_use]
    pub fn accepts(&self, path: &PathKey) -> bool {
        !self.entries.contains_key(path) && self.clashing_path(path).is_none()
    }

    /// What is staged at `path`.
    #[must_use]
    pub fn get(&self, path: &PathKey) -> Option<&LayoutEntry> {
        self.entries.get(path)
    }

    /// Whether `path` is staged.
    #[must_use]
    pub fn contains(&self, path: &PathKey) -> bool {
        self.entries.contains_key(path)
    }

    /// Remove `path`.
    pub fn unstage(&mut self, path: &PathKey) -> Option<LayoutEntry> {
        self.entries.remove(path)
    }

    /// How many files are staged.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether nothing is staged.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Every staged path, ascending.
    pub fn paths(&self) -> impl Iterator<Item = &PathKey> {
        self.entries.keys()
    }

    /// Every staged path and entry, in path order.
    pub fn iter(&self) -> impl Iterator<Item = (&PathKey, &LayoutEntry)> {
        self.entries.iter()
    }

    /// The directories the staged files imply, ascending and without repeats.
    ///
    /// These are the directories that would have to be created before any file
    /// could be written.
    #[must_use]
    pub fn directories(&self) -> Vec<PathKey> {
        let mut seen = BTreeSet::new();
        for path in self.entries.keys() {
            let mut parent = path.parent();
            while let Some(directory) = parent {
                parent = directory.parent();
                seen.insert(directory);
            }
        }
        seen.into_iter().collect()
    }

    /// Stage every entry of `manifest`.
    ///
    /// Reports `Conflict` if the manifest describes a tree that cannot exist.
    pub fn from_manifest(manifest: &Manifest) -> Result<Self> {
        let mut layout = Self::new();
        for (path, entry) in manifest.iter() {
            let staged = LayoutEntry::new(entry.digest());
            let staged = if entry.is_executable() {
                staged.executable()
            } else {
                staged
            };
            layout.stage(path.clone(), staged)?;
        }
        Ok(layout)
    }

    /// A digest naming this exact tree.
    #[must_use]
    pub fn digest(&self) -> Digest {
        let mut builder = DigestBuilder::new();
        builder.absorb_u64(self.entries.len() as u64);
        for (path, entry) in &self.entries {
            builder.absorb_str(path.as_str());
            builder.absorb_digest(&entry.digest());
            builder.absorb_u64(u64::from(entry.is_executable()));
        }
        builder.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_cas::ManifestEntry;

    fn path(raw: &str) -> PathKey {
        PathKey::new(raw).unwrap()
    }

    fn entry(content: &[u8]) -> LayoutEntry {
        LayoutEntry::new(Digest::of(content))
    }

    #[test]
    fn a_staged_path_reads_back() {
        let mut layout = Layout::new();
        layout
            .stage(path("src/main.c"), entry(b"int main"))
            .unwrap();
        assert_eq!(layout.get(&path("src/main.c")), Some(&entry(b"int main")));
        assert!(layout.contains(&path("src/main.c")));
    }

    #[test]
    fn staging_identical_content_twice_is_accepted() {
        let mut layout = Layout::new();
        layout.stage(path("a"), entry(b"same")).unwrap();
        layout.stage(path("a"), entry(b"same")).unwrap();
        assert_eq!(layout.len(), 1);
    }

    #[test]
    fn staging_different_content_at_one_path_conflicts() {
        let mut layout = Layout::new();
        layout.stage(path("a"), entry(b"one")).unwrap();
        let error = layout.stage(path("a"), entry(b"two")).unwrap_err();
        assert_eq!(error.kind(), forge_core::ErrorKind::Conflict);
        assert_eq!(layout.get(&path("a")), Some(&entry(b"one")));
    }

    #[test]
    fn a_file_cannot_also_be_a_directory() {
        let mut layout = Layout::new();
        layout.stage(path("lib/util"), entry(b"bytes")).unwrap();
        let error = layout
            .stage(path("lib/util/extra"), entry(b"more"))
            .unwrap_err();
        assert_eq!(error.kind(), forge_core::ErrorKind::Conflict);
    }

    #[test]
    fn a_directory_cannot_later_become_a_file() {
        let mut layout = Layout::new();
        layout
            .stage(path("lib/util/extra"), entry(b"more"))
            .unwrap();
        let error = layout.stage(path("lib/util"), entry(b"bytes")).unwrap_err();
        assert_eq!(error.kind(), forge_core::ErrorKind::Conflict);
        assert_eq!(layout.len(), 1);
    }

    #[test]
    fn a_shared_prefix_that_is_not_a_component_boundary_is_fine() {
        let mut layout = Layout::new();
        layout.stage(path("lib/util"), entry(b"a")).unwrap();
        layout.stage(path("lib/utility"), entry(b"b")).unwrap();
        assert_eq!(layout.len(), 2);
    }

    #[test]
    fn acceptance_agrees_with_what_staging_does() {
        let mut layout = Layout::new();
        layout.stage(path("lib/util"), entry(b"a")).unwrap();
        assert!(!layout.accepts(&path("lib/util/extra")));
        assert!(!layout.accepts(&path("lib/util")));
        assert!(layout.accepts(&path("lib/other")));
    }

    #[test]
    fn implied_directories_are_ascending_and_deduplicated() {
        let mut layout = Layout::new();
        layout.stage(path("a/b/c.txt"), entry(b"1")).unwrap();
        layout.stage(path("a/b/d.txt"), entry(b"2")).unwrap();
        layout.stage(path("top.txt"), entry(b"3")).unwrap();
        assert_eq!(layout.directories(), vec![path("a"), path("a/b")]);
    }

    #[test]
    fn a_root_level_file_implies_no_directory() {
        let mut layout = Layout::new();
        layout.stage(path("top.txt"), entry(b"1")).unwrap();
        assert!(layout.directories().is_empty());
    }

    #[test]
    fn staging_order_does_not_change_the_digest() {
        let mut forward = Layout::new();
        forward.stage(path("a"), entry(b"1")).unwrap();
        forward.stage(path("b"), entry(b"2")).unwrap();
        let mut backward = Layout::new();
        backward.stage(path("b"), entry(b"2")).unwrap();
        backward.stage(path("a"), entry(b"1")).unwrap();
        assert_eq!(forward.digest(), backward.digest());
    }

    #[test]
    fn the_executable_bit_changes_the_digest() {
        let mut plain = Layout::new();
        plain.stage(path("tool"), entry(b"elf")).unwrap();
        let mut runnable = Layout::new();
        runnable
            .stage(path("tool"), entry(b"elf").executable())
            .unwrap();
        assert_ne!(plain.digest(), runnable.digest());
    }

    #[test]
    fn a_manifest_stages_into_an_equivalent_layout() {
        let mut manifest = Manifest::new();
        manifest
            .insert(
                path("out/app"),
                ManifestEntry::new(Digest::of(b"elf"), 3).executable(),
            )
            .unwrap();
        manifest
            .insert(path("out/data"), ManifestEntry::new(Digest::of(b"data"), 4))
            .unwrap();
        let layout = Layout::from_manifest(&manifest).unwrap();
        assert_eq!(layout.len(), 2);
        assert!(layout.get(&path("out/app")).unwrap().is_executable());
        assert!(!layout.get(&path("out/data")).unwrap().is_executable());
    }

    #[test]
    fn unstaging_takes_the_entry_out() {
        let mut layout = Layout::new();
        layout.stage(path("a"), entry(b"1")).unwrap();
        assert_eq!(layout.unstage(&path("a")), Some(entry(b"1")));
        assert!(layout.is_empty());
    }

    #[test]
    fn an_empty_layout_has_a_stable_digest() {
        assert_eq!(Layout::new().digest(), Layout::new().digest());
    }
}
