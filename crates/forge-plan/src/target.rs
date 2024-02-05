//! Target names.
//!
//! A target is written `//package/path:name`. The package may be empty, so
//! `//:root` names a target at the workspace root. Names are compared and
//! sorted as text, which is why the parse is strict: two spellings of one
//! target would otherwise be two targets.

use forge_core::{Error, PathKey, Result};
use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;

/// A fully-qualified target name.
///
/// ```
/// use forge_plan::TargetName;
/// let name: TargetName = "//lib/util:strings".parse().unwrap();
/// assert_eq!(name.package(), "lib/util");
/// assert_eq!(name.name(), "strings");
/// ```
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TargetName {
    package: String,
    name: String,
}

impl TargetName {
    /// Build a name from its two halves.
    ///
    /// Reports `InvalidInput` for an empty target name, a name or package
    /// containing a `:`, or a package that is not a legal relative path.
    pub fn new(package: &str, name: &str) -> Result<Self> {
        if name.is_empty() {
            return Err(Error::invalid_input("a target name may not be empty"));
        }
        if name.contains(':') || name.contains('/') {
            return Err(Error::invalid_input(format!(
                "the target name {name:?} may not contain ':' or '/'"
            )));
        }
        if package.contains(':') {
            return Err(Error::invalid_input(format!(
                "the package {package:?} may not contain ':'"
            )));
        }
        if !package.is_empty() {
            // Reuse the path rules so a package cannot escape the workspace.
            PathKey::new(package)?;
        }
        Ok(Self {
            package: package.to_owned(),
            name: name.to_owned(),
        })
    }

    /// The package part, without the leading `//`.
    #[must_use]
    pub fn package(&self) -> &str {
        &self.package
    }

    /// The name part, after the `:`.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether the target sits at the workspace root.
    #[must_use]
    pub fn is_root_package(&self) -> bool {
        self.package.is_empty()
    }

    /// The package as a path, if the target is not at the root.
    #[must_use]
    pub fn package_path(&self) -> Option<PathKey> {
        PathKey::new(&self.package).ok()
    }

    /// Whether this target is declared in `package` or beneath it.
    #[must_use]
    pub fn is_under(&self, package: &str) -> bool {
        if package.is_empty() {
            return true;
        }
        self.package == package
            || self
                .package
                .strip_prefix(package)
                .is_some_and(|rest| rest.starts_with('/'))
    }
}

impl fmt::Display for TargetName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "//{}:{}", self.package, self.name)
    }
}

impl Ord for TargetName {
    fn cmp(&self, other: &Self) -> Ordering {
        self.package
            .cmp(&other.package)
            .then_with(|| self.name.cmp(&other.name))
    }
}

impl PartialOrd for TargetName {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl FromStr for TargetName {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        let body = text.strip_prefix("//").ok_or_else(|| {
            Error::invalid_input(format!("the target {text:?} does not start with '//'"))
        })?;
        let (package, name) = body.split_once(':').ok_or_else(|| {
            Error::invalid_input(format!("the target {text:?} has no ':' before its name"))
        })?;
        TargetName::new(package, name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(text: &str) -> TargetName {
        text.parse().unwrap()
    }

    #[test]
    fn a_name_round_trips_through_text() {
        for text in ["//lib/util:strings", "//:root", "//app:bin"] {
            assert_eq!(name(text).to_string(), text);
        }
    }

    #[test]
    fn the_two_halves_are_reported_separately() {
        let target = name("//lib/util:strings");
        assert_eq!(target.package(), "lib/util");
        assert_eq!(target.name(), "strings");
        assert!(!target.is_root_package());
    }

    #[test]
    fn a_root_package_is_empty_but_legal() {
        let target = name("//:root");
        assert!(target.is_root_package());
        assert_eq!(target.package(), "");
        assert_eq!(target.package_path(), None);
    }

    #[test]
    fn a_name_without_the_leading_slashes_is_rejected() {
        assert!("lib:strings".parse::<TargetName>().is_err());
        assert!("/lib:strings".parse::<TargetName>().is_err());
    }

    #[test]
    fn a_name_without_a_colon_is_rejected() {
        assert!("//lib/util".parse::<TargetName>().is_err());
    }

    #[test]
    fn an_empty_target_name_is_rejected() {
        assert!("//lib:".parse::<TargetName>().is_err());
    }

    #[test]
    fn a_package_that_escapes_the_workspace_is_rejected() {
        assert!("//../outside:bin".parse::<TargetName>().is_err());
    }

    #[test]
    fn a_target_name_may_not_contain_a_separator() {
        assert!(TargetName::new("lib", "a/b").is_err());
        assert!(TargetName::new("lib", "a:b").is_err());
    }

    #[test]
    fn names_sort_by_package_then_name() {
        let mut names = [
            name("//lib:b"),
            name("//app:a"),
            name("//lib:a"),
            name("//:root"),
        ];
        names.sort();
        let text: Vec<String> = names.iter().map(TargetName::to_string).collect();
        assert_eq!(text, vec!["//:root", "//app:a", "//lib:a", "//lib:b"]);
    }

    #[test]
    fn containment_lands_on_a_package_boundary() {
        assert!(name("//lib/util:s").is_under("lib"));
        assert!(name("//lib:s").is_under("lib"));
        assert!(!name("//library:s").is_under("lib"));
        assert!(name("//anything:s").is_under(""));
    }

    #[test]
    fn the_package_reads_back_as_a_path() {
        assert_eq!(
            name("//lib/util:s").package_path().unwrap().as_str(),
            "lib/util"
        );
    }
}
