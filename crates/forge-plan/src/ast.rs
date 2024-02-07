//! Exactly what a build file said.
//!
//! The AST holds attributes in the order they were written and does not
//! interpret any of them — `srcs` is a list of strings here, not a list of
//! paths. Interpretation is [`crate::resolve`]'s job, which keeps a parse error
//! ("this is not a list") separate from a resolution error ("no such target").

use forge_core::{Digest, DigestBuilder};
use std::fmt;

/// An attribute value.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Value {
    /// A single string.
    Str(String),
    /// A list of strings.
    List(Vec<String>),
}

impl Value {
    /// The string, if this is one.
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(text) => Some(text),
            Self::List(_) => None,
        }
    }

    /// The list, if this is one.
    #[must_use]
    pub fn as_list(&self) -> Option<&[String]> {
        match self {
            Self::List(items) => Some(items),
            Self::Str(_) => None,
        }
    }

    /// This value as a list: a lone string counts as a list of one.
    #[must_use]
    pub fn to_list(&self) -> Vec<String> {
        match self {
            Self::Str(text) => vec![text.clone()],
            Self::List(items) => items.clone(),
        }
    }

    /// Whether this is a list.
    #[must_use]
    pub const fn is_list(&self) -> bool {
        matches!(self, Self::List(_))
    }

    /// How many strings the value holds.
    #[must_use]
    pub fn len(&self) -> usize {
        match self {
            Self::Str(_) => 1,
            Self::List(items) => items.len(),
        }
    }

    /// Whether the value holds no string at all.
    ///
    /// A lone string is never empty in this sense, even if it is `""`.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        match self {
            Self::Str(_) => false,
            Self::List(items) => items.is_empty(),
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Str(text) => write!(f, "{text:?}"),
            Self::List(items) => {
                f.write_str("[")?;
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{item:?}")?;
                }
                f.write_str("]")
            }
        }
    }
}

/// One `name = value` line inside a target block.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Attribute {
    name: String,
    value: Value,
    line: u32,
}

impl Attribute {
    /// Build an attribute recorded at `line`.
    #[must_use]
    pub fn new(name: impl Into<String>, value: Value, line: u32) -> Self {
        Self {
            name: name.into(),
            value,
            line,
        }
    }

    /// The attribute name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The attribute value.
    #[must_use]
    pub const fn value(&self) -> &Value {
        &self.value
    }

    /// The line the attribute was written on.
    #[must_use]
    pub const fn line(&self) -> u32 {
        self.line
    }
}

/// One `target "name" { ... }` block.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TargetBlock {
    name: String,
    attributes: Vec<Attribute>,
    line: u32,
}

impl TargetBlock {
    /// Build a block declared at `line`.
    #[must_use]
    pub fn new(name: impl Into<String>, attributes: Vec<Attribute>, line: u32) -> Self {
        Self {
            name: name.into(),
            attributes,
            line,
        }
    }

    /// The declared target name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The line the block was declared on.
    #[must_use]
    pub const fn line(&self) -> u32 {
        self.line
    }

    /// Every attribute, in written order.
    #[must_use]
    pub fn attributes(&self) -> &[Attribute] {
        &self.attributes
    }

    /// The value of `name`, if the block sets it.
    #[must_use]
    pub fn attribute(&self, name: &str) -> Option<&Value> {
        self.attributes
            .iter()
            .find(|attribute| attribute.name() == name)
            .map(Attribute::value)
    }

    /// Whether the block sets `name`.
    #[must_use]
    pub fn has(&self, name: &str) -> bool {
        self.attribute(name).is_some()
    }

    /// The value of `name` as a list, empty if the block does not set it.
    #[must_use]
    pub fn list(&self, name: &str) -> Vec<String> {
        self.attribute(name).map(Value::to_list).unwrap_or_default()
    }

    /// A digest of the block's name and attributes.
    #[must_use]
    pub fn digest(&self) -> Digest {
        let mut builder = DigestBuilder::new();
        builder.absorb_str(&self.name);
        builder.absorb_u64(self.attributes.len() as u64);
        for attribute in &self.attributes {
            builder.absorb_str(attribute.name());
            match attribute.value() {
                Value::Str(text) => {
                    builder.absorb_u64(0);
                    builder.absorb_str(text);
                }
                Value::List(items) => {
                    builder.absorb_u64(1);
                    builder.absorb_u64(items.len() as u64);
                    for item in items {
                        builder.absorb_str(item);
                    }
                }
            }
        }
        builder.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block() -> TargetBlock {
        TargetBlock::new(
            "app",
            vec![
                Attribute::new("rule", Value::Str("cc_binary".to_owned()), 2),
                Attribute::new(
                    "srcs",
                    Value::List(vec!["src/main.c".to_owned(), "src/util.c".to_owned()]),
                    3,
                ),
            ],
            1,
        )
    }

    #[test]
    fn attributes_read_back_by_name() {
        let block = block();
        assert_eq!(block.attribute("rule").unwrap().as_str(), Some("cc_binary"));
        assert!(block.has("srcs"));
        assert!(!block.has("deps"));
        assert_eq!(block.attribute("deps"), None);
    }

    #[test]
    fn attributes_keep_their_written_order() {
        let block = block();
        let names: Vec<&str> = block.attributes().iter().map(Attribute::name).collect();
        assert_eq!(names, vec!["rule", "srcs"]);
    }

    #[test]
    fn a_lone_string_reads_as_a_list_of_one() {
        let value = Value::Str("only".to_owned());
        assert_eq!(value.to_list(), vec!["only".to_owned()]);
        assert_eq!(value.len(), 1);
        assert!(!value.is_list());
        assert!(!value.is_empty());
    }

    #[test]
    fn an_empty_list_holds_nothing() {
        let value = Value::List(Vec::new());
        assert!(value.is_empty());
        assert_eq!(value.len(), 0);
        assert!(value.is_list());
    }

    #[test]
    fn a_list_is_not_a_string_and_the_reverse() {
        assert_eq!(Value::List(Vec::new()).as_str(), None);
        assert_eq!(Value::Str(String::new()).as_list(), None);
    }

    #[test]
    fn an_unset_list_attribute_reads_as_empty() {
        assert!(block().list("deps").is_empty());
        assert_eq!(block().list("srcs").len(), 2);
    }

    #[test]
    fn positions_are_kept_for_diagnostics() {
        let block = block();
        assert_eq!(block.line(), 1);
        assert_eq!(block.attributes()[1].line(), 3);
    }

    #[test]
    fn the_digest_follows_the_attribute_values() {
        let left = block();
        let right = TargetBlock::new(
            "app",
            vec![
                Attribute::new("rule", Value::Str("cc_library".to_owned()), 2),
                Attribute::new(
                    "srcs",
                    Value::List(vec!["src/main.c".to_owned(), "src/util.c".to_owned()]),
                    3,
                ),
            ],
            1,
        );
        assert_ne!(left.digest(), right.digest());
    }

    #[test]
    fn the_digest_ignores_where_the_block_was_written() {
        let moved = TargetBlock::new("app", block().attributes().to_vec(), 99);
        assert_eq!(moved.digest(), block().digest());
    }

    #[test]
    fn a_string_and_a_single_item_list_digest_differently() {
        let plain = TargetBlock::new(
            "t",
            vec![Attribute::new("a", Value::Str("x".to_owned()), 1)],
            1,
        );
        let listed = TargetBlock::new(
            "t",
            vec![Attribute::new("a", Value::List(vec!["x".to_owned()]), 1)],
            1,
        );
        assert_ne!(plain.digest(), listed.digest());
    }

    #[test]
    fn values_render_for_a_diagnostic() {
        assert_eq!(Value::Str("a".to_owned()).to_string(), "\"a\"");
        assert_eq!(
            Value::List(vec!["a".to_owned(), "b".to_owned()]).to_string(),
            "[\"a\", \"b\"]"
        );
    }
}
