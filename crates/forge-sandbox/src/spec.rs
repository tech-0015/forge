//! The complete description of one sandboxed run.

use crate::env::EnvPolicy;
use crate::layout::Layout;
use forge_core::{Digest, DigestBuilder, Error, PathKey, Result};
use std::collections::BTreeSet;

/// Everything an action needs to run, and nothing else.
///
/// A spec is a value: it can be compared, digested into a cache key, and
/// checked without touching a filesystem. Two specs with the same digest
/// describe the same run.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SandboxSpec {
    command: Vec<String>,
    inputs: Layout,
    outputs: BTreeSet<PathKey>,
    workdir: Option<PathKey>,
    env: EnvPolicy,
}

impl SandboxSpec {
    /// Start describing a run of `command`.
    #[must_use]
    pub fn builder<I, S>(command: I) -> SandboxSpecBuilder
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        SandboxSpecBuilder {
            command: command.into_iter().map(Into::into).collect(),
            inputs: Layout::new(),
            outputs: BTreeSet::new(),
            workdir: None,
            env: EnvPolicy::new(),
        }
    }

    /// The argument vector, program first.
    #[must_use]
    pub fn command(&self) -> &[String] {
        &self.command
    }

    /// The tree staged before the command runs.
    #[must_use]
    pub const fn inputs(&self) -> &Layout {
        &self.inputs
    }

    /// The paths the command is expected to write, ascending.
    pub fn outputs(&self) -> impl Iterator<Item = &PathKey> {
        self.outputs.iter()
    }

    /// How many outputs are declared.
    #[must_use]
    pub fn output_count(&self) -> usize {
        self.outputs.len()
    }

    /// Whether `path` is a declared output.
    #[must_use]
    pub fn declares_output(&self, path: &PathKey) -> bool {
        self.outputs.contains(path)
    }

    /// The directory the command runs in, relative to the sandbox root.
    #[must_use]
    pub const fn workdir(&self) -> Option<&PathKey> {
        self.workdir.as_ref()
    }

    /// The environment rules.
    #[must_use]
    pub const fn env(&self) -> &EnvPolicy {
        &self.env
    }

    /// A digest naming this exact run.
    ///
    /// Every field participates, so a spec that differs in any way a command
    /// could observe gets a different address.
    #[must_use]
    pub fn digest(&self) -> Digest {
        let mut builder = DigestBuilder::new();
        builder.absorb_u64(self.command.len() as u64);
        for argument in &self.command {
            builder.absorb_str(argument);
        }
        builder.absorb_digest(&self.inputs.digest());
        builder.absorb_u64(self.outputs.len() as u64);
        for output in &self.outputs {
            builder.absorb_str(output.as_str());
        }
        match &self.workdir {
            Some(workdir) => {
                builder.absorb_u64(1);
                builder.absorb_str(workdir.as_str());
            }
            None => builder.absorb_u64(0),
        }
        builder.absorb_digest(&self.env.digest());
        builder.finish()
    }
}

/// Collects the parts of a [`SandboxSpec`] before it is checked.
#[derive(Clone, Debug)]
pub struct SandboxSpecBuilder {
    command: Vec<String>,
    inputs: Layout,
    outputs: BTreeSet<PathKey>,
    workdir: Option<PathKey>,
    env: EnvPolicy,
}

impl SandboxSpecBuilder {
    /// Stage the tree the command will see.
    #[must_use]
    pub fn inputs(mut self, inputs: Layout) -> Self {
        self.inputs = inputs;
        self
    }

    /// Declare a path the command is expected to write.
    pub fn output(mut self, path: &str) -> Result<Self> {
        self.outputs.insert(PathKey::new(path)?);
        Ok(self)
    }

    /// Run the command in `path` rather than at the sandbox root.
    pub fn workdir(mut self, path: &str) -> Result<Self> {
        self.workdir = Some(PathKey::new(path)?);
        Ok(self)
    }

    /// Set the environment rules.
    #[must_use]
    pub fn env(mut self, env: EnvPolicy) -> Self {
        self.env = env;
        self
    }

    /// Check the description and finish it.
    ///
    /// Reports `InvalidInput` for an empty command or no declared output, and
    /// `Conflict` when a declared output is also a staged input — an action
    /// that overwrites its own input is not reproducible, because the second
    /// run does not start where the first one did.
    pub fn build(self) -> Result<SandboxSpec> {
        if self.command.is_empty() {
            return Err(Error::invalid_input("a sandbox needs a command to run"));
        }
        if self.outputs.is_empty() {
            return Err(Error::invalid_input("a sandbox needs a declared output"));
        }
        for output in &self.outputs {
            if self.inputs.contains(output) {
                return Err(Error::conflict(format!(
                    "{output} is declared as an output and staged as an input"
                )));
            }
        }
        if let Some(workdir) = &self.workdir {
            if self.inputs.contains(workdir) {
                return Err(Error::conflict(format!(
                    "the working directory {workdir} is staged as a file"
                )));
            }
        }
        Ok(SandboxSpec {
            command: self.command,
            inputs: self.inputs,
            outputs: self.outputs,
            workdir: self.workdir,
            env: self.env,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::LayoutEntry;

    fn staged(paths: &[(&str, &[u8])]) -> Layout {
        let mut layout = Layout::new();
        for (path, content) in paths {
            layout
                .stage(
                    PathKey::new(path).unwrap(),
                    LayoutEntry::new(Digest::of(content)),
                )
                .unwrap();
        }
        layout
    }

    fn spec() -> SandboxSpecBuilder {
        SandboxSpec::builder(["cc", "-o", "out/app", "src/main.c"])
            .inputs(staged(&[("src/main.c", b"int main")]))
    }

    #[test]
    fn a_built_spec_keeps_what_was_described() {
        let built = spec().output("out/app").unwrap().build().unwrap();
        assert_eq!(built.command()[0], "cc");
        assert_eq!(built.inputs().len(), 1);
        assert_eq!(built.output_count(), 1);
        assert!(built.declares_output(&PathKey::new("out/app").unwrap()));
        assert_eq!(built.workdir(), None);
    }

    #[test]
    fn a_spec_with_no_command_is_rejected() {
        let error = SandboxSpec::builder(Vec::<String>::new())
            .output("out/app")
            .unwrap()
            .build();
        assert!(error.is_err());
    }

    #[test]
    fn a_spec_with_no_output_is_rejected() {
        assert!(spec().build().is_err());
    }

    #[test]
    fn an_output_may_not_also_be_an_input() {
        let error = spec().output("src/main.c").unwrap().build().unwrap_err();
        assert_eq!(error.kind(), forge_core::ErrorKind::Conflict);
    }

    #[test]
    fn the_working_directory_may_not_be_a_staged_file() {
        let error = spec()
            .output("out/app")
            .unwrap()
            .workdir("src/main.c")
            .unwrap()
            .build()
            .unwrap_err();
        assert_eq!(error.kind(), forge_core::ErrorKind::Conflict);
    }

    #[test]
    fn the_same_description_digests_the_same() {
        let left = spec().output("out/app").unwrap().build().unwrap();
        let right = spec().output("out/app").unwrap().build().unwrap();
        assert_eq!(left.digest(), right.digest());
        assert_eq!(left, right);
    }

    #[test]
    fn the_digest_follows_the_command() {
        let base = spec().output("out/app").unwrap().build().unwrap();
        let optimized = SandboxSpec::builder(["cc", "-O2", "-o", "out/app", "src/main.c"])
            .inputs(staged(&[("src/main.c", b"int main")]))
            .output("out/app")
            .unwrap()
            .build()
            .unwrap();
        assert_ne!(base.digest(), optimized.digest());
    }

    #[test]
    fn the_digest_follows_the_input_content() {
        let base = spec().output("out/app").unwrap().build().unwrap();
        let edited = SandboxSpec::builder(["cc", "-o", "out/app", "src/main.c"])
            .inputs(staged(&[("src/main.c", b"int main(void)")]))
            .output("out/app")
            .unwrap()
            .build()
            .unwrap();
        assert_ne!(base.digest(), edited.digest());
    }

    #[test]
    fn the_digest_follows_the_declared_outputs() {
        let one = spec().output("out/app").unwrap().build().unwrap();
        let two = spec()
            .output("out/app")
            .unwrap()
            .output("out/app.map")
            .unwrap()
            .build()
            .unwrap();
        assert_ne!(one.digest(), two.digest());
    }

    #[test]
    fn the_digest_follows_the_working_directory() {
        let rooted = spec().output("out/app").unwrap().build().unwrap();
        let nested = spec()
            .output("out/app")
            .unwrap()
            .workdir("build")
            .unwrap()
            .build()
            .unwrap();
        assert_ne!(rooted.digest(), nested.digest());
    }

    #[test]
    fn the_digest_follows_the_environment_rules() {
        let plain = spec().output("out/app").unwrap().build().unwrap();
        let mut policy = EnvPolicy::new();
        policy.fix("LC_ALL", "C").unwrap();
        let localized = spec()
            .output("out/app")
            .unwrap()
            .env(policy)
            .build()
            .unwrap();
        assert_ne!(plain.digest(), localized.digest());
    }

    #[test]
    fn declaring_an_output_twice_declares_it_once() {
        let built = spec()
            .output("out/app")
            .unwrap()
            .output("out/app")
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(built.output_count(), 1);
    }
}
