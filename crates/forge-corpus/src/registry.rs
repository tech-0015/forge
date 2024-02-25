//! Looking a rule up by name.
//!
//! The corpus is large enough that a linear scan across every shard is the
//! wrong thing to do repeatedly, so a registry indexes it once. Building one is
//! the caller's decision: a process that only ever resolves a handful of rules
//! can scan instead.

use crate::families;
use crate::spec::RuleSpec;
use forge_core::{Digest, DigestBuilder, Error, Result};
use std::collections::BTreeMap;

/// How many shards the corpus is partitioned into.
pub const SHARD_COUNT: usize = families::SHARDS.len();

/// How many rules the corpus holds.
pub const RULE_COUNT: usize = families::TOTAL_RULES;

/// Every corpus rule, indexed by name.
#[derive(Clone, Debug, Default)]
pub struct Registry {
    rules: BTreeMap<&'static str, &'static RuleSpec>,
}

impl Registry {
    /// Index every shard.
    ///
    /// Reports `Conflict` if two shards define the same rule name, which would
    /// make a lookup depend on shard order.
    pub fn build() -> Result<Self> {
        let mut rules = BTreeMap::new();
        for shard in families::SHARDS {
            for rule in *shard {
                if rules.insert(rule.name, rule).is_some() {
                    return Err(Error::conflict(format!(
                        "the rule {:?} is defined more than once",
                        rule.name
                    )));
                }
            }
        }
        Ok(Self { rules })
    }

    /// The rule called `name`.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&'static RuleSpec> {
        self.rules.get(name).copied()
    }

    /// Whether `name` is defined.
    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.rules.contains_key(name)
    }

    /// How many rules are indexed.
    #[must_use]
    pub fn len(&self) -> usize {
        self.rules.len()
    }

    /// Whether nothing is indexed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// Every rule name, ascending.
    pub fn names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.rules.keys().copied()
    }

    /// Every rule in `family`, in name order.
    #[must_use]
    pub fn in_family(&self, family: &str) -> Vec<&'static RuleSpec> {
        self.rules
            .values()
            .filter(|rule| rule.family == family)
            .copied()
            .collect()
    }

    /// Every rule accepting `extension`, in name order.
    #[must_use]
    pub fn accepting(&self, extension: &str) -> Vec<&'static RuleSpec> {
        self.rules
            .values()
            .filter(|rule| rule.accepts(extension))
            .copied()
            .collect()
    }

    /// How many indexed rules may be cached.
    #[must_use]
    pub fn cacheable(&self) -> usize {
        self.rules
            .values()
            .filter(|rule| rule.is_cacheable())
            .count()
    }

    /// A digest over every rule, in name order.
    #[must_use]
    pub fn digest(&self) -> Digest {
        let mut builder = DigestBuilder::new();
        builder.absorb_u64(self.rules.len() as u64);
        for rule in self.rules.values() {
            builder.absorb_digest(&rule.digest());
        }
        builder.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_corpus_indexes_without_a_name_collision() {
        let registry = Registry::build().unwrap();
        assert!(!registry.is_empty());
        assert_eq!(registry.len(), RULE_COUNT);
    }

    #[test]
    fn the_shard_and_rule_counts_agree_with_the_shards() {
        let counted: usize = families::SHARDS.iter().map(|shard| shard.len()).sum();
        assert_eq!(counted, RULE_COUNT);
        assert_eq!(families::SHARDS.len(), SHARD_COUNT);
    }

    #[test]
    fn a_known_rule_reads_back_by_name() {
        let registry = Registry::build().unwrap();
        let name = registry.names().next().unwrap();
        assert!(registry.contains(name));
        assert_eq!(registry.get(name).unwrap().name, name);
    }

    #[test]
    fn an_unknown_rule_reads_nothing() {
        let registry = Registry::build().unwrap();
        assert!(registry.get("no_such_rule_anywhere").is_none());
    }

    #[test]
    fn names_are_listed_ascending() {
        let registry = Registry::build().unwrap();
        let listed: Vec<&str> = registry.names().take(64).collect();
        let mut sorted = listed.clone();
        sorted.sort_unstable();
        assert_eq!(listed, sorted);
    }

    #[test]
    fn every_rule_belongs_to_a_declared_family() {
        let registry = Registry::build().unwrap();
        let total: usize = families::FAMILY_NAMES
            .iter()
            .map(|family| registry.in_family(family).len())
            .sum();
        assert_eq!(total, registry.len());
    }

    #[test]
    fn indexing_twice_gives_the_same_digest() {
        assert_eq!(
            Registry::build().unwrap().digest(),
            Registry::build().unwrap().digest()
        );
    }

    #[test]
    fn cacheable_rules_are_a_subset_of_every_rule() {
        let registry = Registry::build().unwrap();
        assert!(registry.cacheable() <= registry.len());
    }
}
