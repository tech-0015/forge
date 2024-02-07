//! Turning tokens into target blocks.
//!
//! The grammar is one screen long:
//!
//! ```text
//! file      := block*
//! block     := 'target' STRING '{' attribute* '}'
//! attribute := IDENT '=' value
//! value     := STRING | '[' (STRING (',' STRING)* ','?)? ']'
//! ```
//!
//! A trailing comma in a list is allowed, because a list that is edited a line
//! at a time is easier to read that way.

use crate::ast::{Attribute, TargetBlock, Value};
use crate::lexer::{tokenize, Token, TokenKind};
use forge_core::{Digest, DigestBuilder, Error, Result};
use std::collections::BTreeSet;

/// Every target declared in one build file.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Plan {
    package: String,
    blocks: Vec<TargetBlock>,
}

impl Plan {
    /// The package this file declares targets in.
    #[must_use]
    pub fn package(&self) -> &str {
        &self.package
    }

    /// Every block, in written order.
    #[must_use]
    pub fn blocks(&self) -> &[TargetBlock] {
        &self.blocks
    }

    /// The block declaring `name`.
    #[must_use]
    pub fn block(&self, name: &str) -> Option<&TargetBlock> {
        self.blocks.iter().find(|block| block.name() == name)
    }

    /// Every declared name, in written order.
    #[must_use]
    pub fn names(&self) -> Vec<&str> {
        self.blocks.iter().map(TargetBlock::name).collect()
    }

    /// How many targets are declared.
    #[must_use]
    pub fn len(&self) -> usize {
        self.blocks.len()
    }

    /// Whether the file declares nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    /// A digest of the package and every block.
    #[must_use]
    pub fn digest(&self) -> Digest {
        let mut builder = DigestBuilder::new();
        builder.absorb_str(&self.package);
        builder.absorb_u64(self.blocks.len() as u64);
        for block in &self.blocks {
            builder.absorb_digest(&block.digest());
        }
        builder.finish()
    }
}

/// Parse `source` as the build file for `package`.
///
/// Reports `InvalidInput` for anything the grammar does not accept, and
/// `Conflict` when one file declares the same target twice.
pub fn parse(package: &str, source: &str) -> Result<Plan> {
    let tokens = tokenize(source)?;
    let mut cursor = Cursor {
        tokens: &tokens,
        index: 0,
    };
    let mut blocks = Vec::new();
    let mut declared = BTreeSet::new();

    while !cursor.finished() {
        let keyword = cursor.expect(TokenKind::Ident)?;
        if keyword.text() != "target" {
            return Err(Error::invalid_input(format!(
                "line {}, column {}: expected 'target', found {:?}",
                keyword.line(),
                keyword.column(),
                keyword.text()
            )));
        }
        let line = keyword.line();
        let name = cursor.expect(TokenKind::Str)?.text().to_owned();
        if name.is_empty() {
            return Err(Error::invalid_input(format!(
                "line {line}: a target name may not be empty"
            )));
        }
        if !declared.insert(name.clone()) {
            return Err(Error::conflict(format!(
                "line {line}: the target {name:?} is declared more than once"
            )));
        }
        cursor.expect(TokenKind::OpenBrace)?;
        let attributes = parse_attributes(&mut cursor)?;
        cursor.expect(TokenKind::CloseBrace)?;
        blocks.push(TargetBlock::new(name, attributes, line));
    }

    Ok(Plan {
        package: package.to_owned(),
        blocks,
    })
}

fn parse_attributes(cursor: &mut Cursor<'_>) -> Result<Vec<Attribute>> {
    let mut attributes = Vec::new();
    let mut seen = BTreeSet::new();
    while cursor.peek_kind() == Some(TokenKind::Ident) {
        let name = cursor.expect(TokenKind::Ident)?;
        let line = name.line();
        let name = name.text().to_owned();
        if !seen.insert(name.clone()) {
            return Err(Error::conflict(format!(
                "line {line}: the attribute {name:?} is set more than once"
            )));
        }
        cursor.expect(TokenKind::Equals)?;
        let value = parse_value(cursor)?;
        attributes.push(Attribute::new(name, value, line));
    }
    Ok(attributes)
}

fn parse_value(cursor: &mut Cursor<'_>) -> Result<Value> {
    match cursor.peek_kind() {
        Some(TokenKind::Str) => Ok(Value::Str(cursor.expect(TokenKind::Str)?.text().to_owned())),
        Some(TokenKind::OpenBracket) => {
            cursor.expect(TokenKind::OpenBracket)?;
            let mut items = Vec::new();
            loop {
                match cursor.peek_kind() {
                    Some(TokenKind::CloseBracket) => break,
                    Some(TokenKind::Str) => {
                        items.push(cursor.expect(TokenKind::Str)?.text().to_owned());
                        if cursor.peek_kind() == Some(TokenKind::Comma) {
                            cursor.expect(TokenKind::Comma)?;
                        } else {
                            break;
                        }
                    }
                    _ => return Err(cursor.unexpected("a string or ']'")),
                }
            }
            cursor.expect(TokenKind::CloseBracket)?;
            Ok(Value::List(items))
        }
        _ => Err(cursor.unexpected("a string or '['")),
    }
}

struct Cursor<'a> {
    tokens: &'a [Token],
    index: usize,
}

impl<'a> Cursor<'a> {
    fn finished(&self) -> bool {
        self.index >= self.tokens.len()
    }

    fn peek_kind(&self) -> Option<TokenKind> {
        self.tokens.get(self.index).map(Token::kind)
    }

    fn expect(&mut self, kind: TokenKind) -> Result<&'a Token> {
        let token = self.tokens.get(self.index).ok_or_else(|| {
            Error::invalid_input(format!("the file ends where {kind} was expected"))
        })?;
        if token.kind() != kind {
            return Err(Error::invalid_input(format!(
                "line {}, column {}: expected {kind}, found {:?}",
                token.line(),
                token.column(),
                token.text()
            )));
        }
        self.index += 1;
        Ok(token)
    }

    fn unexpected(&self, wanted: &str) -> Error {
        match self.tokens.get(self.index) {
            Some(token) => Error::invalid_input(format!(
                "line {}, column {}: expected {wanted}, found {:?}",
                token.line(),
                token.column(),
                token.text()
            )),
            None => Error::invalid_input(format!("the file ends where {wanted} was expected")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = r#"
# the application
target "app" {
    rule = "cc_binary"
    srcs = ["src/main.c", "src/util.c"]
    deps = ["//lib:util"]
}
"#;

    #[test]
    fn an_empty_file_declares_nothing() {
        let plan = parse("app", "").unwrap();
        assert!(plan.is_empty());
        assert_eq!(plan.package(), "app");
    }

    #[test]
    fn a_file_of_comments_declares_nothing() {
        assert!(parse("app", "# nothing here\n# nor here\n")
            .unwrap()
            .is_empty());
    }

    #[test]
    fn a_block_parses_to_its_attributes() {
        let plan = parse("app", APP).unwrap();
        assert_eq!(plan.len(), 1);
        let block = plan.block("app").unwrap();
        assert_eq!(block.attribute("rule").unwrap().as_str(), Some("cc_binary"));
        assert_eq!(block.list("srcs"), vec!["src/main.c", "src/util.c"]);
        assert_eq!(block.list("deps"), vec!["//lib:util"]);
    }

    #[test]
    fn the_declaration_line_is_recorded() {
        let plan = parse("app", APP).unwrap();
        assert_eq!(plan.block("app").unwrap().line(), 3);
    }

    #[test]
    fn several_blocks_keep_their_written_order() {
        let source = r#"
target "b" { rule = "r" }
target "a" { rule = "r" }
"#;
        assert_eq!(parse("pkg", source).unwrap().names(), vec!["b", "a"]);
    }

    #[test]
    fn a_block_with_no_attributes_is_accepted() {
        let plan = parse("pkg", "target \"bare\" { }").unwrap();
        assert!(plan.block("bare").unwrap().attributes().is_empty());
    }

    #[test]
    fn an_empty_list_is_accepted() {
        let plan = parse("pkg", "target \"t\" { deps = [] }").unwrap();
        assert!(plan.block("t").unwrap().list("deps").is_empty());
    }

    #[test]
    fn a_trailing_comma_is_accepted() {
        let plan = parse("pkg", "target \"t\" { srcs = [\"a\", \"b\",] }").unwrap();
        assert_eq!(plan.block("t").unwrap().list("srcs"), vec!["a", "b"]);
    }

    #[test]
    fn a_duplicate_target_is_a_conflict() {
        let source = "target \"t\" { }\ntarget \"t\" { }";
        let error = parse("pkg", source).unwrap_err();
        assert_eq!(error.kind(), forge_core::ErrorKind::Conflict);
    }

    #[test]
    fn a_repeated_attribute_is_a_conflict() {
        let source = "target \"t\" { rule = \"a\" rule = \"b\" }";
        let error = parse("pkg", source).unwrap_err();
        assert_eq!(error.kind(), forge_core::ErrorKind::Conflict);
    }

    #[test]
    fn an_unknown_leading_keyword_is_rejected() {
        assert!(parse("pkg", "rule \"t\" { }").is_err());
    }

    #[test]
    fn an_unclosed_block_is_rejected() {
        assert!(parse("pkg", "target \"t\" { rule = \"r\"").is_err());
    }

    #[test]
    fn a_missing_equals_is_rejected() {
        assert!(parse("pkg", "target \"t\" { rule \"r\" }").is_err());
    }

    #[test]
    fn an_unquoted_target_name_is_rejected() {
        assert!(parse("pkg", "target app { }").is_err());
    }

    #[test]
    fn an_empty_target_name_is_rejected() {
        assert!(parse("pkg", "target \"\" { }").is_err());
    }

    #[test]
    fn a_nested_list_is_rejected() {
        assert!(parse("pkg", "target \"t\" { srcs = [[\"a\"]] }").is_err());
    }

    #[test]
    fn parsing_the_same_source_twice_gives_the_same_digest() {
        assert_eq!(
            parse("app", APP).unwrap().digest(),
            parse("app", APP).unwrap().digest()
        );
    }

    #[test]
    fn the_digest_follows_the_package() {
        assert_ne!(
            parse("app", APP).unwrap().digest(),
            parse("other", APP).unwrap().digest()
        );
    }

    #[test]
    fn comments_and_spacing_do_not_change_the_digest() {
        let terse = "target \"app\" { rule = \"cc_binary\" srcs = [\"src/main.c\", \"src/util.c\"] deps = [\"//lib:util\"] }";
        assert_eq!(
            parse("app", APP).unwrap().digest(),
            parse("app", terse).unwrap().digest()
        );
    }
}
