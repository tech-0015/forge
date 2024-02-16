//! What an action was keyed on.
//!
//! A key covers everything an action can observe: what it runs, the content of
//! every declared input, where it writes, and the environment rules. Anything
//! covered changes the key; anything not covered is being asserted not to
//! matter, and getting that assertion wrong is how a build cache serves a stale
//! answer.
//!
//! Input content is keyed by digest rather than by path alone, so moving a file
//! and editing it are both misses, and two workspaces with identical content at
//! identical paths share a key.

use forge_core::{Digest, DigestBuilder, Error, PathKey, Result};
use forge_graph::Action;
use forge_sandbox::{EnvPolicy, SandboxSpec};
use std::collections::BTreeMap;
use std::fmt;

/// The address an action's result is filed under.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct CacheKey(Digest);

impl CacheKey {
    /// Wrap a digest that is already a key.
    #[must_use]
    pub const fn from_digest(digest: Digest) -> Self {
        Self(digest)
    }

    /// The digest this key wraps.
    #[must_use]
    pub const fn digest(&self) -> Digest {
        self.0
    }

    /// The key in lower-case hexadecimal.
    #[must_use]
    pub fn to_hex(&self) -> String {
        self.0.to_hex()
    }

    /// A short form for a log line. Never key anything on it.
    #[must_use]
    pub fn to_short_hex(&self, width: usize) -> String {
        self.0.to_short_hex(width)
    }
}

impl fmt::Display for CacheKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Collects everything a [`CacheKey`] covers.
///
/// Inputs may be added in any order — they are sorted by path before the key is
/// produced, so two callers that discovered the same inputs differently agree.
#[derive(Clone, Debug, Default)]
pub struct CacheKeyBuilder {
    command: Vec<String>,
    inputs: BTreeMap<PathKey, Digest>,
    outputs: Vec<PathKey>,
    env: Digest,
}

impl CacheKeyBuilder {
    /// A builder covering nothing.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Cover the argument vector.
    #[must_use]
    pub fn command<I, S>(mut self, arguments: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.command = arguments.into_iter().map(Into::into).collect();
        self
    }

    /// Cover an input file and the content it held.
    ///
    /// Reports `Conflict` when the same path is covered twice with different
    /// content, which would make the key depend on which call came last.
    pub fn input(mut self, path: PathKey, content: Digest) -> Result<Self> {
        if let Some(existing) = self.inputs.get(&path) {
            if *existing != content {
                return Err(Error::conflict(format!(
                    "{path} is already covered with different content"
                )));
            }
        }
        self.inputs.insert(path, content);
        Ok(self)
    }

    /// Cover a declared output path.
    #[must_use]
    pub fn output(mut self, path: PathKey) -> Self {
        self.outputs.push(path);
        self
    }

    /// Cover the environment rules.
    #[must_use]
    pub fn env(mut self, policy: &EnvPolicy) -> Self {
        self.env = policy.digest();
        self
    }

    /// How many inputs are covered.
    #[must_use]
    pub fn input_count(&self) -> usize {
        self.inputs.len()
    }

    /// Produce the key.
    ///
    /// Reports `InvalidInput` when no command has been covered, because a key
    /// that does not say what ran cannot distinguish two actions.
    pub fn build(&self) -> Result<CacheKey> {
        if self.command.is_empty() {
            return Err(Error::invalid_input("a cache key needs a command"));
        }
        let mut builder = DigestBuilder::new();
        builder.absorb_u64(self.command.len() as u64);
        for argument in &self.command {
            builder.absorb_str(argument);
        }
        builder.absorb_u64(self.inputs.len() as u64);
        for (path, content) in &self.inputs {
            builder.absorb_str(path.as_str());
            builder.absorb_digest(content);
        }
        let mut outputs: Vec<&PathKey> = self.outputs.iter().collect();
        outputs.sort();
        outputs.dedup();
        builder.absorb_u64(outputs.len() as u64);
        for output in outputs {
            builder.absorb_str(output.as_str());
        }
        builder.absorb_digest(&self.env);
        Ok(CacheKey(builder.finish()))
    }

    /// Cover `action`, taking each input's content from `contents`.
    ///
    /// Reports `NotFound` for a declared input whose content was not supplied,
    /// because keying an action on content nobody looked at would let an edited
    /// file hit the cache.
    pub fn for_action(action: &Action, contents: &BTreeMap<PathKey, Digest>) -> Result<Self> {
        let mut builder = Self::new().command(action.command().to_vec());
        for input in action.inputs() {
            let content = contents.get(input).copied().ok_or_else(|| {
                Error::not_found(format!("no content was supplied for the input {input}"))
            })?;
            builder = builder.input(input.clone(), content)?;
        }
        for output in action.outputs() {
            builder = builder.output(output.clone());
        }
        Ok(builder)
    }

    /// Cover `spec`, taking input content from the staged layout.
    pub fn for_spec(spec: &SandboxSpec) -> Self {
        let mut builder = Self::new().command(spec.command().to_vec()).env(spec.env());
        for (path, entry) in spec.inputs().iter() {
            builder.inputs.insert(path.clone(), entry.digest());
        }
        for output in spec.outputs() {
            builder = builder.output(output.clone());
        }
        builder
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(raw: &str) -> PathKey {
        PathKey::new(raw).unwrap()
    }

    fn base() -> CacheKeyBuilder {
        CacheKeyBuilder::new().command(["cc", "-c", "main.c"])
    }

    #[test]
    fn a_key_needs_a_command() {
        assert!(CacheKeyBuilder::new().build().is_err());
    }

    #[test]
    fn the_same_coverage_gives_the_same_key() {
        let left = base().input(path("main.c"), Digest::of(b"src")).unwrap();
        let right = base().input(path("main.c"), Digest::of(b"src")).unwrap();
        assert_eq!(left.build().unwrap(), right.build().unwrap());
    }

    #[test]
    fn the_key_follows_the_command() {
        let plain = base().build().unwrap();
        let optimized = CacheKeyBuilder::new()
            .command(["cc", "-O2", "-c", "main.c"])
            .build()
            .unwrap();
        assert_ne!(plain, optimized);
    }

    #[test]
    fn the_key_follows_the_content_of_an_input() {
        let before = base().input(path("main.c"), Digest::of(b"one")).unwrap();
        let after = base().input(path("main.c"), Digest::of(b"two")).unwrap();
        assert_ne!(before.build().unwrap(), after.build().unwrap());
    }

    #[test]
    fn the_key_follows_the_path_an_input_sits_at() {
        let here = base().input(path("main.c"), Digest::of(b"same")).unwrap();
        let there = base()
            .input(path("src/main.c"), Digest::of(b"same"))
            .unwrap();
        assert_ne!(here.build().unwrap(), there.build().unwrap());
    }

    #[test]
    fn adding_an_input_changes_the_key() {
        let one = base().input(path("a.c"), Digest::of(b"a")).unwrap();
        let two = one.clone().input(path("b.c"), Digest::of(b"b")).unwrap();
        assert_ne!(one.build().unwrap(), two.build().unwrap());
    }

    #[test]
    fn the_order_inputs_are_covered_in_does_not_matter() {
        let forward = base()
            .input(path("a.c"), Digest::of(b"a"))
            .unwrap()
            .input(path("b.c"), Digest::of(b"b"))
            .unwrap();
        let backward = base()
            .input(path("b.c"), Digest::of(b"b"))
            .unwrap()
            .input(path("a.c"), Digest::of(b"a"))
            .unwrap();
        assert_eq!(forward.build().unwrap(), backward.build().unwrap());
    }

    #[test]
    fn covering_one_path_with_two_contents_is_a_conflict() {
        let error = base()
            .input(path("a.c"), Digest::of(b"a"))
            .unwrap()
            .input(path("a.c"), Digest::of(b"b"))
            .unwrap_err();
        assert_eq!(error.kind(), forge_core::ErrorKind::Conflict);
    }

    #[test]
    fn covering_one_path_with_the_same_content_twice_is_accepted() {
        let builder = base()
            .input(path("a.c"), Digest::of(b"a"))
            .unwrap()
            .input(path("a.c"), Digest::of(b"a"))
            .unwrap();
        assert_eq!(builder.input_count(), 1);
    }

    #[test]
    fn the_key_follows_the_declared_outputs() {
        let one = base().output(path("a.o"));
        let two = base().output(path("a.o")).output(path("a.d"));
        assert_ne!(one.build().unwrap(), two.build().unwrap());
    }

    #[test]
    fn the_order_outputs_are_covered_in_does_not_matter() {
        let forward = base().output(path("a.o")).output(path("b.o"));
        let backward = base().output(path("b.o")).output(path("a.o"));
        assert_eq!(forward.build().unwrap(), backward.build().unwrap());
    }

    #[test]
    fn the_key_follows_the_environment_rules() {
        let mut policy = EnvPolicy::new();
        policy.fix("LC_ALL", "C").unwrap();
        let plain = base().build().unwrap();
        let localized = base().env(&policy).build().unwrap();
        assert_ne!(plain, localized);
    }

    #[test]
    fn an_action_keys_on_the_content_it_was_given() {
        let action = Action::builder("cc")
            .command(["cc", "-c", "main.c"])
            .input("main.c")
            .unwrap()
            .output("main.o")
            .unwrap()
            .build(forge_core::ActionId::new(0))
            .unwrap();
        let mut contents = BTreeMap::new();
        contents.insert(path("main.c"), Digest::of(b"source"));
        let first = CacheKeyBuilder::for_action(&action, &contents)
            .unwrap()
            .build()
            .unwrap();

        contents.insert(path("main.c"), Digest::of(b"edited"));
        let second = CacheKeyBuilder::for_action(&action, &contents)
            .unwrap()
            .build()
            .unwrap();
        assert_ne!(first, second);
    }

    #[test]
    fn an_action_with_unsupplied_input_content_is_not_found() {
        let action = Action::builder("cc")
            .command(["cc", "-c", "main.c"])
            .input("main.c")
            .unwrap()
            .output("main.o")
            .unwrap()
            .build(forge_core::ActionId::new(0))
            .unwrap();
        let error = CacheKeyBuilder::for_action(&action, &BTreeMap::new()).unwrap_err();
        assert_eq!(error.kind(), forge_core::ErrorKind::NotFound);
    }

    #[test]
    fn a_key_renders_as_its_digest_and_shortens() {
        let key = base().build().unwrap();
        assert_eq!(key.to_hex().len(), 64);
        assert!(key.to_hex().starts_with(&key.to_short_hex(8)));
        assert_eq!(key.to_string(), key.digest().to_hex());
    }
}
