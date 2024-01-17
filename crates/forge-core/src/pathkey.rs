//! Normalized workspace-relative paths.
//!
//! Every path a build reasons about is relative to the workspace root and
//! written with forward slashes, whatever the host does. Normalizing at the
//! boundary means the rest of the codebase can compare paths with `==` and sort
//! them without asking what a path means.

use crate::error::{Error, Result};
use std::fmt;

/// A normalized, workspace-relative path.
///
/// Normalizing collapses repeated separators and `.` components, and rejects
/// anything that escapes the root or is not relative.
///
/// ```
/// use forge_core::PathKey;
/// let key = PathKey::new("src//lib/./mod.rs").unwrap();
/// assert_eq!(key.as_str(), "src/lib/mod.rs");
/// assert!(PathKey::new("../outside").is_err());
/// ```
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct PathKey(String);

impl PathKey {
    /// Normalize `raw`.
    ///
    /// Reports `InvalidInput` for an empty path, an absolute path, a path with
    /// a `..` component, or one containing a backslash or a NUL.
    pub fn new(raw: &str) -> Result<Self> {
        if raw.is_empty() {
            return Err(Error::invalid_input("a path may not be empty"));
        }
        if raw.starts_with('/') {
            return Err(Error::invalid_input(format!("{raw:?} is not relative")));
        }
        if raw.contains('\\') {
            return Err(Error::invalid_input(format!(
                "{raw:?} must use forward slashes"
            )));
        }
        if raw.contains('\0') {
            return Err(Error::invalid_input("a path may not contain a NUL"));
        }
        let mut parts = Vec::new();
        for part in raw.split('/') {
            match part {
                "" | "." => continue,
                ".." => {
                    return Err(Error::invalid_input(format!(
                        "{raw:?} escapes the workspace root"
                    )))
                }
                other => parts.push(other),
            }
        }
        if parts.is_empty() {
            return Err(Error::invalid_input(format!(
                "{raw:?} normalizes to nothing"
            )));
        }
        Ok(Self(parts.join("/")))
    }

    /// The normalized text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The components, root first.
    pub fn components(&self) -> impl Iterator<Item = &str> {
        self.0.split('/')
    }

    /// How many components the path has.
    #[must_use]
    pub fn depth(&self) -> usize {
        self.components().count()
    }

    /// The final component.
    #[must_use]
    pub fn file_name(&self) -> &str {
        self.0.rsplit('/').next().unwrap_or(&self.0)
    }

    /// The extension after the last dot in the final component, if any.
    #[must_use]
    pub fn extension(&self) -> Option<&str> {
        let name = self.file_name();
        let (stem, extension) = name.rsplit_once('.')?;
        if stem.is_empty() || extension.is_empty() {
            return None;
        }
        Some(extension)
    }

    /// Everything but the final component.
    #[must_use]
    pub fn parent(&self) -> Option<PathKey> {
        let (head, _) = self.0.rsplit_once('/')?;
        Some(Self(head.to_owned()))
    }

    /// This path with `child` appended.
    pub fn join(&self, child: &str) -> Result<PathKey> {
        PathKey::new(&format!("{}/{child}", self.0))
    }

    /// Whether this path is `prefix` or lies beneath it.
    #[must_use]
    pub fn starts_with(&self, prefix: &PathKey) -> bool {
        if self.0 == prefix.0 {
            return true;
        }
        self.0
            .strip_prefix(&prefix.0)
            .is_some_and(|rest| rest.starts_with('/'))
    }
}

impl fmt::Display for PathKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<&str> for PathKey {
    type Error = Error;

    fn try_from(raw: &str) -> Result<Self> {
        PathKey::new(raw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(raw: &str) -> PathKey {
        PathKey::new(raw).unwrap()
    }

    #[test]
    fn normalizing_collapses_redundant_components() {
        assert_eq!(key("src//lib/./mod.rs").as_str(), "src/lib/mod.rs");
        assert_eq!(key("./a").as_str(), "a");
    }

    #[test]
    fn paths_that_escape_the_root_are_rejected() {
        assert!(PathKey::new("../outside").is_err());
        assert!(PathKey::new("src/../../outside").is_err());
    }

    #[test]
    fn absolute_and_empty_paths_are_rejected() {
        assert!(PathKey::new("/etc/passwd").is_err());
        assert!(PathKey::new("").is_err());
        assert!(PathKey::new(".").is_err());
    }

    #[test]
    fn backslashes_are_rejected_rather_than_translated() {
        assert!(PathKey::new("src\\lib.rs").is_err());
    }

    #[test]
    fn the_final_component_is_the_file_name() {
        assert_eq!(key("src/lib/mod.rs").file_name(), "mod.rs");
        assert_eq!(key("mod.rs").file_name(), "mod.rs");
    }

    #[test]
    fn an_extension_needs_a_stem_and_a_suffix() {
        assert_eq!(key("src/mod.rs").extension(), Some("rs"));
        assert_eq!(key("src/Makefile").extension(), None);
        assert_eq!(key("src/.gitignore").extension(), None);
    }

    #[test]
    fn a_root_level_path_has_no_parent() {
        assert_eq!(key("src/lib.rs").parent(), Some(key("src")));
        assert_eq!(key("lib.rs").parent(), None);
    }

    #[test]
    fn joining_normalizes_the_result() {
        assert_eq!(key("src").join("./lib.rs").unwrap(), key("src/lib.rs"));
        assert!(key("src").join("../escape").is_err());
    }

    #[test]
    fn a_prefix_must_land_on_a_component_boundary() {
        assert!(key("src/lib.rs").starts_with(&key("src")));
        assert!(key("src").starts_with(&key("src")));
        assert!(!key("srcx/lib.rs").starts_with(&key("src")));
    }

    #[test]
    fn depth_counts_components() {
        assert_eq!(key("a").depth(), 1);
        assert_eq!(key("a/b/c").depth(), 3);
    }

    #[test]
    fn paths_sort_lexicographically() {
        let mut paths = vec![key("b/a"), key("a/b"), key("a/a")];
        paths.sort();
        assert_eq!(paths, vec![key("a/a"), key("a/b"), key("b/a")]);
    }
}
