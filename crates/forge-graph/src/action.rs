//! One unit of work.
//!
//! An action names the files it reads, the files it writes, and the command
//! that turns one into the other. Those three things are the whole contract: if
//! two actions agree on them they are interchangeable, which is what lets the
//! cache answer for one by having seen the other.

use forge_core::{ActionId, Digest, DigestBuilder, Error, PathKey, Result};
use std::collections::BTreeSet;

/// A command with declared inputs and outputs.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Action {
    id: ActionId,
    rule: String,
    command: Vec<String>,
    inputs: BTreeSet<PathKey>,
    outputs: BTreeSet<PathKey>,
}

impl Action {
    /// Start describing an action produced by `rule`.
    #[must_use]
    pub fn builder(rule: &str) -> ActionBuilder {
        ActionBuilder {
            rule: rule.to_owned(),
            command: Vec::new(),
            inputs: BTreeSet::new(),
            outputs: BTreeSet::new(),
        }
    }

    /// The identifier the graph assigned.
    #[must_use]
    pub const fn id(&self) -> ActionId {
        self.id
    }

    /// The rule that produced this action.
    #[must_use]
    pub fn rule(&self) -> &str {
        &self.rule
    }

    /// The argument vector, program first.
    #[must_use]
    pub fn command(&self) -> &[String] {
        &self.command
    }

    /// The declared inputs, ascending.
    pub fn inputs(&self) -> impl Iterator<Item = &PathKey> {
        self.inputs.iter()
    }

    /// The declared outputs, ascending.
    pub fn outputs(&self) -> impl Iterator<Item = &PathKey> {
        self.outputs.iter()
    }

    /// How many inputs are declared.
    #[must_use]
    pub fn input_count(&self) -> usize {
        self.inputs.len()
    }

    /// How many outputs are declared.
    #[must_use]
    pub fn output_count(&self) -> usize {
        self.outputs.len()
    }

    /// Whether `path` is a declared input.
    #[must_use]
    pub fn reads(&self, path: &PathKey) -> bool {
        self.inputs.contains(path)
    }

    /// Whether `path` is a declared output.
    #[must_use]
    pub fn writes(&self, path: &PathKey) -> bool {
        self.outputs.contains(path)
    }

    /// A digest of everything that decides what this action does.
    ///
    /// The identifier is deliberately excluded: two actions that differ only in
    /// where they landed in the graph do the same work, and the cache should
    /// treat them as one.
    #[must_use]
    pub fn signature(&self) -> Digest {
        let mut builder = DigestBuilder::new();
        builder.absorb_str(&self.rule);
        builder.absorb_u64(self.command.len() as u64);
        for argument in &self.command {
            builder.absorb_str(argument);
        }
        builder.absorb_u64(self.inputs.len() as u64);
        for input in &self.inputs {
            builder.absorb_str(input.as_str());
        }
        builder.absorb_u64(self.outputs.len() as u64);
        for output in &self.outputs {
            builder.absorb_str(output.as_str());
        }
        builder.finish()
    }
}

/// Collects the parts of an [`Action`] before the graph accepts it.
#[derive(Clone, Debug)]
pub struct ActionBuilder {
    rule: String,
    command: Vec<String>,
    inputs: BTreeSet<PathKey>,
    outputs: BTreeSet<PathKey>,
}

impl ActionBuilder {
    /// Set the argument vector, program first.
    #[must_use]
    pub fn command<I, S>(mut self, arguments: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.command = arguments.into_iter().map(Into::into).collect();
        self
    }

    /// Declare an input. Declaring the same path twice is not an error.
    pub fn input(mut self, path: &str) -> Result<Self> {
        self.inputs.insert(PathKey::new(path)?);
        Ok(self)
    }

    /// Declare an output.
    pub fn output(mut self, path: &str) -> Result<Self> {
        self.outputs.insert(PathKey::new(path)?);
        Ok(self)
    }

    /// Finish the action under `id`.
    ///
    /// Reports `InvalidInput` for an empty rule name, an empty command, no
    /// declared output, or a path declared as both an input and an output —
    /// which would make the action depend on itself.
    pub fn build(self, id: ActionId) -> Result<Action> {
        if self.rule.is_empty() {
            return Err(Error::invalid_input("an action needs a rule name"));
        }
        if self.command.is_empty() {
            return Err(Error::invalid_input(format!(
                "action for rule {:?} has an empty command",
                self.rule
            )));
        }
        if self.outputs.is_empty() {
            return Err(Error::invalid_input(format!(
                "action for rule {:?} declares no output",
                self.rule
            )));
        }
        if let Some(both) = self.inputs.intersection(&self.outputs).next() {
            return Err(Error::invalid_input(format!(
                "{both} is declared as both an input and an output"
            )));
        }
        Ok(Action {
            id,
            rule: self.rule,
            command: self.command,
            inputs: self.inputs,
            outputs: self.outputs,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compile() -> ActionBuilder {
        Action::builder("cc_binary").command(["cc", "-o", "out/app", "src/main.c"])
    }

    #[test]
    fn a_built_action_keeps_what_was_declared() {
        let action = compile()
            .input("src/main.c")
            .unwrap()
            .output("out/app")
            .unwrap()
            .build(ActionId::new(1))
            .unwrap();
        assert_eq!(action.id(), ActionId::new(1));
        assert_eq!(action.rule(), "cc_binary");
        assert_eq!(action.input_count(), 1);
        assert_eq!(action.output_count(), 1);
        assert!(action.reads(&PathKey::new("src/main.c").unwrap()));
        assert!(action.writes(&PathKey::new("out/app").unwrap()));
    }

    #[test]
    fn declared_paths_are_reported_in_ascending_order() {
        let action = Action::builder("bundle")
            .command(["bundle"])
            .input("src/c.txt")
            .unwrap()
            .input("src/a.txt")
            .unwrap()
            .input("src/b.txt")
            .unwrap()
            .output("out/bundle")
            .unwrap()
            .build(ActionId::new(1))
            .unwrap();
        let inputs: Vec<&str> = action.inputs().map(PathKey::as_str).collect();
        assert_eq!(inputs, vec!["src/a.txt", "src/b.txt", "src/c.txt"]);
    }

    #[test]
    fn declaring_the_same_input_twice_is_accepted_once() {
        let action = compile()
            .input("src/main.c")
            .unwrap()
            .input("src/main.c")
            .unwrap()
            .output("out/app")
            .unwrap()
            .build(ActionId::new(1))
            .unwrap();
        assert_eq!(action.input_count(), 1);
    }

    #[test]
    fn an_action_with_no_output_is_rejected() {
        let error = compile()
            .input("src/main.c")
            .unwrap()
            .build(ActionId::new(1));
        assert!(error.is_err());
    }

    #[test]
    fn an_action_with_an_empty_command_is_rejected() {
        let error = Action::builder("noop")
            .output("out/app")
            .unwrap()
            .build(ActionId::new(1));
        assert!(error.is_err());
    }

    #[test]
    fn a_path_may_not_be_both_read_and_written() {
        let error = Action::builder("inplace")
            .command(["touch", "out/app"])
            .input("out/app")
            .unwrap()
            .output("out/app")
            .unwrap()
            .build(ActionId::new(1));
        assert!(error.is_err());
    }

    #[test]
    fn the_signature_ignores_the_identifier() {
        let left = compile()
            .input("src/main.c")
            .unwrap()
            .output("out/app")
            .unwrap()
            .build(ActionId::new(1))
            .unwrap();
        let right = compile()
            .input("src/main.c")
            .unwrap()
            .output("out/app")
            .unwrap()
            .build(ActionId::new(9))
            .unwrap();
        assert_eq!(left.signature(), right.signature());
    }

    #[test]
    fn the_signature_follows_the_command() {
        let base = compile()
            .input("src/main.c")
            .unwrap()
            .output("out/app")
            .unwrap()
            .build(ActionId::new(1))
            .unwrap();
        let optimized = Action::builder("cc_binary")
            .command(["cc", "-O2", "-o", "out/app", "src/main.c"])
            .input("src/main.c")
            .unwrap()
            .output("out/app")
            .unwrap()
            .build(ActionId::new(1))
            .unwrap();
        assert_ne!(base.signature(), optimized.signature());
    }

    #[test]
    fn the_signature_follows_the_declared_inputs() {
        let one = compile()
            .input("src/main.c")
            .unwrap()
            .output("out/app")
            .unwrap()
            .build(ActionId::new(1))
            .unwrap();
        let two = compile()
            .input("src/main.c")
            .unwrap()
            .input("src/extra.c")
            .unwrap()
            .output("out/app")
            .unwrap()
            .build(ActionId::new(1))
            .unwrap();
        assert_ne!(one.signature(), two.signature());
    }
}
