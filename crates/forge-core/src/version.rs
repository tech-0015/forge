//! Toolchain versions.
//!
//! A cache key has to include the compiler that produced the output, so a
//! version is a value that orders and renders the same everywhere. This is
//! three numbers and an optional build tag; the tag orders after nothing and
//! participates in equality, because two builds of the same three numbers are
//! not interchangeable.

use crate::error::{Error, Result};
use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;

/// A tool's `major.minor.patch` version with an optional `+tag`.
///
/// ```
/// use forge_core::ToolVersion;
/// let older: ToolVersion = "1.9.0".parse().unwrap();
/// let newer: ToolVersion = "1.10.0".parse().unwrap();
/// assert!(older < newer);
/// ```
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct ToolVersion {
    major: u32,
    minor: u32,
    patch: u32,
    tag: Option<String>,
}

impl ToolVersion {
    /// A version with no build tag.
    #[must_use]
    pub const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
            tag: None,
        }
    }

    /// This version carrying `tag`.
    ///
    /// Reports `InvalidInput` for an empty tag or one containing a `+`.
    pub fn with_tag(mut self, tag: &str) -> Result<Self> {
        if tag.is_empty() {
            return Err(Error::invalid_input("a build tag may not be empty"));
        }
        if tag.contains('+') {
            return Err(Error::invalid_input("a build tag may not contain '+'"));
        }
        self.tag = Some(tag.to_owned());
        Ok(self)
    }

    /// The major number.
    #[must_use]
    pub const fn major(&self) -> u32 {
        self.major
    }

    /// The minor number.
    #[must_use]
    pub const fn minor(&self) -> u32 {
        self.minor
    }

    /// The patch number.
    #[must_use]
    pub const fn patch(&self) -> u32 {
        self.patch
    }

    /// The build tag, if any.
    #[must_use]
    pub fn tag(&self) -> Option<&str> {
        self.tag.as_deref()
    }

    /// Whether this version can stand in for `required`.
    ///
    /// Compatibility is same major and at least the required minor and patch,
    /// which is the usual promise a toolchain makes.
    #[must_use]
    pub fn is_compatible_with(&self, required: &ToolVersion) -> bool {
        self.major == required.major && (self.minor, self.patch) >= (required.minor, required.patch)
    }
}

impl Ord for ToolVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| self.tag.cmp(&other.tag))
    }
}

impl PartialOrd for ToolVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for ToolVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if let Some(tag) = &self.tag {
            write!(f, "+{tag}")?;
        }
        Ok(())
    }
}

impl FromStr for ToolVersion {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        let (numbers, tag) = match text.split_once('+') {
            Some((numbers, tag)) => (numbers, Some(tag)),
            None => (text, None),
        };
        let mut parts = numbers.split('.');
        let mut number = |what: &str| -> Result<u32> {
            let part = parts
                .next()
                .ok_or_else(|| Error::invalid_input(format!("{text:?} has no {what} number")))?;
            part.parse::<u32>()
                .map_err(|_| Error::invalid_input(format!("{part:?} is not a version number")))
        };
        let major = number("major")?;
        let minor = number("minor")?;
        let patch = number("patch")?;
        if parts.next().is_some() {
            return Err(Error::invalid_input(format!(
                "{text:?} has more than three version numbers"
            )));
        }
        let version = ToolVersion::new(major, minor, patch);
        match tag {
            Some(tag) => version.with_tag(tag),
            None => Ok(version),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(text: &str) -> ToolVersion {
        text.parse().unwrap()
    }

    #[test]
    fn versions_round_trip_through_text() {
        for text in ["1.2.3", "0.0.1", "10.20.30+nightly"] {
            assert_eq!(version(text).to_string(), text);
        }
    }

    #[test]
    fn numbers_compare_numerically_not_lexically() {
        assert!(version("1.9.0") < version("1.10.0"));
        assert!(version("2.0.0") > version("1.99.99"));
    }

    #[test]
    fn a_tagged_build_is_distinct_from_an_untagged_one() {
        assert_ne!(version("1.2.3"), version("1.2.3+nightly"));
        assert!(version("1.2.3") < version("1.2.3+nightly"));
    }

    #[test]
    fn malformed_versions_are_rejected() {
        assert!("1.2".parse::<ToolVersion>().is_err());
        assert!("1.2.3.4".parse::<ToolVersion>().is_err());
        assert!("1.2.x".parse::<ToolVersion>().is_err());
        assert!("1.2.3+".parse::<ToolVersion>().is_err());
    }

    #[test]
    fn compatibility_requires_the_same_major() {
        assert!(version("1.5.0").is_compatible_with(&version("1.2.0")));
        assert!(!version("2.0.0").is_compatible_with(&version("1.2.0")));
        assert!(!version("1.1.0").is_compatible_with(&version("1.2.0")));
    }

    #[test]
    fn a_version_is_compatible_with_itself() {
        let exact = version("3.1.4");
        assert!(exact.is_compatible_with(&exact));
    }
}
