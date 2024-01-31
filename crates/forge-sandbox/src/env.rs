//! The environment an action runs with.
//!
//! Inheriting the caller's environment is the most common way a build stops
//! being reproducible: a variable that happens to be set on one machine changes
//! what a compiler does on that machine only. So nothing is inherited by
//! default. A policy either fixes a variable to a value or names it as
//! deliberately passed through, and anything else is dropped.

use forge_core::{Digest, DigestBuilder, Error, Result};
use std::collections::{BTreeMap, BTreeSet};

/// Which variables an action sees, and with what values.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EnvPolicy {
    fixed: BTreeMap<String, String>,
    passthrough: BTreeSet<String>,
}

impl EnvPolicy {
    /// A policy that lets nothing through.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Fix `name` to `value`, replacing any earlier rule for that name.
    ///
    /// Reports `InvalidInput` for a name that is empty, contains `=` or a NUL,
    /// or for a value containing a NUL.
    pub fn fix(&mut self, name: &str, value: &str) -> Result<()> {
        check_name(name)?;
        if value.contains('\0') {
            return Err(Error::invalid_input(format!(
                "the value of {name} contains a NUL"
            )));
        }
        self.passthrough.remove(name);
        self.fixed.insert(name.to_owned(), value.to_owned());
        Ok(())
    }

    /// Pass `name` through from the ambient environment if it is set.
    ///
    /// Replaces any earlier rule for that name.
    pub fn pass_through(&mut self, name: &str) -> Result<()> {
        check_name(name)?;
        self.fixed.remove(name);
        self.passthrough.insert(name.to_owned());
        Ok(())
    }

    /// Drop any rule for `name`, reporting whether there was one.
    pub fn forget(&mut self, name: &str) -> bool {
        self.fixed.remove(name).is_some() | self.passthrough.remove(name)
    }

    /// Whether the policy mentions `name` at all.
    #[must_use]
    pub fn mentions(&self, name: &str) -> bool {
        self.fixed.contains_key(name) || self.passthrough.contains(name)
    }

    /// The value `name` is fixed to, if it is fixed.
    #[must_use]
    pub fn fixed_value(&self, name: &str) -> Option<&str> {
        self.fixed.get(name).map(String::as_str)
    }

    /// Whether `name` is passed through rather than fixed.
    #[must_use]
    pub fn is_passed_through(&self, name: &str) -> bool {
        self.passthrough.contains(name)
    }

    /// Every name the policy mentions, ascending.
    #[must_use]
    pub fn names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self
            .fixed
            .keys()
            .map(String::as_str)
            .chain(self.passthrough.iter().map(String::as_str))
            .collect();
        names.sort_unstable();
        names
    }

    /// How many names the policy mentions.
    #[must_use]
    pub fn len(&self) -> usize {
        self.fixed.len() + self.passthrough.len()
    }

    /// Whether the policy mentions nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The environment an action gets, given what the caller has.
    ///
    /// Fixed values are used whether or not the ambient environment sets them.
    /// A passed-through name that is unset ambiently is simply absent — it does
    /// not become an empty string, because those are different to a program
    /// that checks whether a variable is set.
    #[must_use]
    pub fn resolve(&self, ambient: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        let mut resolved = self.fixed.clone();
        for name in &self.passthrough {
            if let Some(value) = ambient.get(name) {
                resolved.insert(name.clone(), value.clone());
            }
        }
        resolved
    }

    /// A digest of the rules themselves, not of any resolved environment.
    ///
    /// Two policies with the same rules digest the same, so a cache key built
    /// from this does not move when an unrelated ambient variable changes.
    #[must_use]
    pub fn digest(&self) -> Digest {
        let mut builder = DigestBuilder::new();
        builder.absorb_u64(self.fixed.len() as u64);
        for (name, value) in &self.fixed {
            builder.absorb_str(name);
            builder.absorb_str(value);
        }
        builder.absorb_u64(self.passthrough.len() as u64);
        for name in &self.passthrough {
            builder.absorb_str(name);
        }
        builder.finish()
    }
}

fn check_name(name: &str) -> Result<()> {
    if name.is_empty() {
        return Err(Error::invalid_input("a variable name may not be empty"));
    }
    if name.contains('=') {
        return Err(Error::invalid_input(format!(
            "the variable name {name:?} contains '='"
        )));
    }
    if name.contains('\0') {
        return Err(Error::invalid_input(format!(
            "the variable name {name:?} contains a NUL"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ambient(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn an_empty_policy_resolves_to_nothing() {
        let policy = EnvPolicy::new();
        assert!(policy.is_empty());
        assert!(policy.resolve(&ambient(&[("HOME", "/root")])).is_empty());
    }

    #[test]
    fn a_fixed_value_is_used_whatever_the_caller_has() {
        let mut policy = EnvPolicy::new();
        policy.fix("LC_ALL", "C").unwrap();
        let resolved = policy.resolve(&ambient(&[("LC_ALL", "en_US.UTF-8")]));
        assert_eq!(resolved.get("LC_ALL").map(String::as_str), Some("C"));
    }

    #[test]
    fn a_fixed_value_appears_even_when_the_caller_has_nothing() {
        let mut policy = EnvPolicy::new();
        policy.fix("SOURCE_DATE_EPOCH", "0").unwrap();
        let resolved = policy.resolve(&BTreeMap::new());
        assert_eq!(
            resolved.get("SOURCE_DATE_EPOCH").map(String::as_str),
            Some("0")
        );
    }

    #[test]
    fn a_passed_through_name_copies_the_ambient_value() {
        let mut policy = EnvPolicy::new();
        policy.pass_through("PATH").unwrap();
        let resolved = policy.resolve(&ambient(&[("PATH", "/usr/bin")]));
        assert_eq!(resolved.get("PATH").map(String::as_str), Some("/usr/bin"));
    }

    #[test]
    fn an_unset_passed_through_name_stays_absent() {
        let mut policy = EnvPolicy::new();
        policy.pass_through("PATH").unwrap();
        let resolved = policy.resolve(&BTreeMap::new());
        assert!(!resolved.contains_key("PATH"));
    }

    #[test]
    fn an_unmentioned_name_is_dropped() {
        let mut policy = EnvPolicy::new();
        policy.fix("LC_ALL", "C").unwrap();
        let resolved = policy.resolve(&ambient(&[("SECRET", "hunter2")]));
        assert!(!resolved.contains_key("SECRET"));
        assert_eq!(resolved.len(), 1);
    }

    #[test]
    fn fixing_a_passed_through_name_replaces_the_rule() {
        let mut policy = EnvPolicy::new();
        policy.pass_through("CC").unwrap();
        policy.fix("CC", "clang").unwrap();
        assert!(!policy.is_passed_through("CC"));
        assert_eq!(policy.fixed_value("CC"), Some("clang"));
        assert_eq!(policy.len(), 1);
    }

    #[test]
    fn passing_through_a_fixed_name_replaces_the_rule() {
        let mut policy = EnvPolicy::new();
        policy.fix("CC", "clang").unwrap();
        policy.pass_through("CC").unwrap();
        assert!(policy.is_passed_through("CC"));
        assert_eq!(policy.fixed_value("CC"), None);
        assert_eq!(policy.len(), 1);
    }

    #[test]
    fn forgetting_removes_either_kind_of_rule() {
        let mut policy = EnvPolicy::new();
        policy.fix("A", "1").unwrap();
        policy.pass_through("B").unwrap();
        assert!(policy.forget("A"));
        assert!(policy.forget("B"));
        assert!(!policy.forget("C"));
        assert!(policy.is_empty());
    }

    #[test]
    fn malformed_names_are_rejected() {
        let mut policy = EnvPolicy::new();
        assert!(policy.fix("", "1").is_err());
        assert!(policy.fix("A=B", "1").is_err());
        assert!(policy.pass_through("").is_err());
        assert!(policy.fix("A", "va\0lue").is_err());
    }

    #[test]
    fn names_are_listed_ascending_across_both_kinds() {
        let mut policy = EnvPolicy::new();
        policy.fix("ZED", "1").unwrap();
        policy.pass_through("ALPHA").unwrap();
        policy.fix("MIKE", "2").unwrap();
        assert_eq!(policy.names(), vec!["ALPHA", "MIKE", "ZED"]);
    }

    #[test]
    fn the_digest_follows_the_rules_not_the_ambient_environment() {
        let mut policy = EnvPolicy::new();
        policy.pass_through("PATH").unwrap();
        let before = policy.digest();
        let _ = policy.resolve(&ambient(&[("PATH", "/usr/bin")]));
        let _ = policy.resolve(&ambient(&[("PATH", "/bin")]));
        assert_eq!(policy.digest(), before);
    }

    #[test]
    fn a_fixed_rule_and_a_passed_through_rule_digest_differently() {
        let mut fixed = EnvPolicy::new();
        fixed.fix("CC", "").unwrap();
        let mut passed = EnvPolicy::new();
        passed.pass_through("CC").unwrap();
        assert_ne!(fixed.digest(), passed.digest());
    }

    #[test]
    fn rule_order_does_not_change_the_digest() {
        let mut forward = EnvPolicy::new();
        forward.fix("A", "1").unwrap();
        forward.fix("B", "2").unwrap();
        let mut backward = EnvPolicy::new();
        backward.fix("B", "2").unwrap();
        backward.fix("A", "1").unwrap();
        assert_eq!(forward.digest(), backward.digest());
        assert_eq!(forward, backward);
    }
}
