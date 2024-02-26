//! Generated rule partitions.
//!
//! This crate is machine-written. It holds the rule definitions Forge ships
//! with, partitioned into families and then into shards so that regenerating
//! one family never rewrites another. Reviewing it means reviewing the
//! generator and spot-checking the output, not reading every line.
//!
//! Nothing here is edited by hand. The hand-written crates never depend on a
//! particular rule existing — they depend on [`RuleSpec`], and the corpus
//! supplies values of it.

pub mod families;
mod registry;
mod spec;

pub use registry::{Registry, RULE_COUNT, SHARD_COUNT};
pub use spec::RuleSpec;
