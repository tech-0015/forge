//! The shape of one generated rule partition entry.
//!
//! Entries are `const` data in generated shard modules. Keeping them `'static`
//! means the whole corpus costs nothing at run time and can be searched without
//! allocating.

use forge_core::{Digest, DigestBuilder};

/// One rule the corpus knows how to describe.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RuleSpec {
    /// The rule's unique name.
    pub name: &'static str,
    /// The family this rule was partitioned into.
    pub family: &'static str,
    /// The program the rule runs.
    pub program: &'static str,
    /// Fixed arguments, before any input.
    pub arguments: &'static [&'static str],
    /// Extensions this rule accepts as input.
    pub input_extensions: &'static [&'static str],
    /// The extension this rule produces.
    pub output_extension: &'static str,
    /// Whether the rule is declared reproducible.
    pub deterministic: bool,
    /// Whether the rule must run inside a sandbox.
    pub sandboxed: bool,
    /// The most inputs one instance of this rule accepts.
    pub max_inputs: u32,
    /// Scheduling priority; lower runs earlier among ready actions.
    pub priority: u16,
}

impl RuleSpec {
    /// Whether this rule accepts a file with `extension`.
    #[must_use]
    pub fn accepts(&self, extension: &str) -> bool {
        self.input_extensions.contains(&extension)
    }

    /// Whether this rule may be cached: only reproducible, sandboxed rules may.
    #[must_use]
    pub const fn is_cacheable(&self) -> bool {
        self.deterministic && self.sandboxed
    }

    /// How many fixed arguments the rule carries.
    #[must_use]
    pub const fn argument_count(&self) -> usize {
        self.arguments.len()
    }

    /// A digest of everything that decides what this rule does.
    #[must_use]
    pub fn digest(&self) -> Digest {
        let mut builder = DigestBuilder::new();
        builder.absorb_str(self.name);
        builder.absorb_str(self.family);
        builder.absorb_str(self.program);
        builder.absorb_u64(self.arguments.len() as u64);
        for argument in self.arguments {
            builder.absorb_str(argument);
        }
        builder.absorb_u64(self.input_extensions.len() as u64);
        for extension in self.input_extensions {
            builder.absorb_str(extension);
        }
        builder.absorb_str(self.output_extension);
        builder.absorb_u64(u64::from(self.deterministic));
        builder.absorb_u64(u64::from(self.sandboxed));
        builder.absorb_u64(u64::from(self.max_inputs));
        builder.absorb_u64(u64::from(self.priority));
        builder.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: RuleSpec = RuleSpec {
        name: "cc_object_sample",
        family: "compile",
        program: "cc",
        arguments: &["-c", "-O2"],
        input_extensions: &["c", "h"],
        output_extension: "o",
        deterministic: true,
        sandboxed: true,
        max_inputs: 64,
        priority: 10,
    };

    #[test]
    fn a_rule_accepts_only_its_declared_extensions() {
        assert!(SAMPLE.accepts("c"));
        assert!(SAMPLE.accepts("h"));
        assert!(!SAMPLE.accepts("rs"));
    }

    #[test]
    fn only_reproducible_sandboxed_rules_are_cacheable() {
        assert!(SAMPLE.is_cacheable());
        let leaky = RuleSpec {
            deterministic: false,
            ..SAMPLE
        };
        assert!(!leaky.is_cacheable());
        let unsandboxed = RuleSpec {
            sandboxed: false,
            ..SAMPLE
        };
        assert!(!unsandboxed.is_cacheable());
    }

    #[test]
    fn the_digest_follows_the_arguments() {
        let other = RuleSpec {
            arguments: &["-c", "-O0"],
            ..SAMPLE
        };
        assert_ne!(SAMPLE.digest(), other.digest());
    }

    #[test]
    fn the_digest_is_stable_for_one_rule() {
        assert_eq!(SAMPLE.digest(), SAMPLE.digest());
        assert_eq!(SAMPLE.argument_count(), 2);
    }
}
