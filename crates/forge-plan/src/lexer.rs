//! Turning build description text into tokens.
//!
//! Every token carries the line and column it started at, because a build file
//! is written by hand and a parse error that cannot say where it happened is
//! not worth reporting.

use forge_core::{Error, Result};
use std::fmt;

/// What a token is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TokenKind {
    /// A bare word: `target`, `rule`, `srcs`.
    Ident,
    /// A quoted string.
    Str,
    /// `{`
    OpenBrace,
    /// `}`
    CloseBrace,
    /// `[`
    OpenBracket,
    /// `]`
    CloseBracket,
    /// `=`
    Equals,
    /// `,`
    Comma,
}

impl fmt::Display for TokenKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Ident => "an identifier",
            Self::Str => "a string",
            Self::OpenBrace => "'{'",
            Self::CloseBrace => "'}'",
            Self::OpenBracket => "'['",
            Self::CloseBracket => "']'",
            Self::Equals => "'='",
            Self::Comma => "','",
        };
        f.write_str(text)
    }
}

/// One token, with where it came from.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Token {
    kind: TokenKind,
    text: String,
    line: u32,
    column: u32,
}

impl Token {
    /// What kind of token this is.
    #[must_use]
    pub const fn kind(&self) -> TokenKind {
        self.kind
    }

    /// The token's text. For a string, the value after unescaping.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The one-based line the token started on.
    #[must_use]
    pub const fn line(&self) -> u32 {
        self.line
    }

    /// The one-based column the token started at.
    #[must_use]
    pub const fn column(&self) -> u32 {
        self.column
    }
}

/// Split `source` into tokens.
///
/// Comments run from `#` to the end of the line and produce no token. Reports
/// `InvalidInput` for an unterminated string, an unknown escape, or a character
/// that cannot begin a token.
pub fn tokenize(source: &str) -> Result<Vec<Token>> {
    let mut tokens = Vec::new();
    let characters: Vec<char> = source.chars().collect();
    let mut index = 0usize;
    let mut line = 1u32;
    let mut column = 1u32;

    while index < characters.len() {
        let character = characters[index];
        match character {
            '\n' => {
                index += 1;
                line += 1;
                column = 1;
            }
            ' ' | '\t' | '\r' => {
                index += 1;
                column += 1;
            }
            '#' => {
                while index < characters.len() && characters[index] != '\n' {
                    index += 1;
                }
            }
            '"' => {
                let (value, consumed) = read_string(&characters, index, line, column)?;
                tokens.push(Token {
                    kind: TokenKind::Str,
                    text: value,
                    line,
                    column,
                });
                index += consumed;
                column += consumed as u32;
            }
            _ if character.is_ascii_alphabetic() || character == '_' => {
                let start = index;
                while index < characters.len()
                    && (characters[index].is_ascii_alphanumeric() || characters[index] == '_')
                {
                    index += 1;
                }
                let text: String = characters[start..index].iter().collect();
                let width = (index - start) as u32;
                tokens.push(Token {
                    kind: TokenKind::Ident,
                    text,
                    line,
                    column,
                });
                column += width;
            }
            _ => {
                let kind = match character {
                    '{' => TokenKind::OpenBrace,
                    '}' => TokenKind::CloseBrace,
                    '[' => TokenKind::OpenBracket,
                    ']' => TokenKind::CloseBracket,
                    '=' => TokenKind::Equals,
                    ',' => TokenKind::Comma,
                    other => {
                        return Err(Error::invalid_input(format!(
                            "line {line}, column {column}: {other:?} cannot start a token"
                        )))
                    }
                };
                tokens.push(Token {
                    kind,
                    text: character.to_string(),
                    line,
                    column,
                });
                index += 1;
                column += 1;
            }
        }
    }
    Ok(tokens)
}

/// Read a quoted string starting at `start`, returning its value and width.
fn read_string(
    characters: &[char],
    start: usize,
    line: u32,
    column: u32,
) -> Result<(String, usize)> {
    let mut value = String::new();
    let mut index = start + 1;
    while index < characters.len() {
        match characters[index] {
            '"' => return Ok((value, index - start + 1)),
            '\n' => break,
            '\\' => {
                index += 1;
                let escape = characters.get(index).copied().ok_or_else(|| {
                    Error::invalid_input(format!(
                        "line {line}, column {column}: the string ends inside an escape"
                    ))
                })?;
                value.push(match escape {
                    'n' => '\n',
                    't' => '\t',
                    '\\' => '\\',
                    '"' => '"',
                    other => {
                        return Err(Error::invalid_input(format!(
                            "line {line}, column {column}: {other:?} is not an escape"
                        )))
                    }
                });
                index += 1;
            }
            other => {
                value.push(other);
                index += 1;
            }
        }
    }
    Err(Error::invalid_input(format!(
        "line {line}, column {column}: the string is never closed"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(source: &str) -> Vec<TokenKind> {
        tokenize(source).unwrap().iter().map(Token::kind).collect()
    }

    #[test]
    fn an_empty_source_produces_no_tokens() {
        assert!(tokenize("").unwrap().is_empty());
        assert!(tokenize("   \n\t\n").unwrap().is_empty());
    }

    #[test]
    fn a_target_block_lexes_to_its_parts() {
        assert_eq!(
            kinds("target \"app\" { rule = \"cc\" }"),
            vec![
                TokenKind::Ident,
                TokenKind::Str,
                TokenKind::OpenBrace,
                TokenKind::Ident,
                TokenKind::Equals,
                TokenKind::Str,
                TokenKind::CloseBrace,
            ]
        );
    }

    #[test]
    fn a_list_lexes_to_bracketed_strings() {
        assert_eq!(
            kinds("[\"a\", \"b\"]"),
            vec![
                TokenKind::OpenBracket,
                TokenKind::Str,
                TokenKind::Comma,
                TokenKind::Str,
                TokenKind::CloseBracket,
            ]
        );
    }

    #[test]
    fn comments_run_to_the_end_of_the_line() {
        let tokens = tokenize("# a whole line\ntarget # trailing\n\"app\"").unwrap();
        assert_eq!(kinds("# a whole line\ntarget # trailing\n\"app\"").len(), 2);
        assert_eq!(tokens[0].text(), "target");
        assert_eq!(tokens[1].text(), "app");
    }

    #[test]
    fn a_comment_inside_a_string_is_not_a_comment() {
        let tokens = tokenize("\"not # a comment\"").unwrap();
        assert_eq!(tokens[0].text(), "not # a comment");
    }

    #[test]
    fn escapes_are_unescaped_into_the_value() {
        let tokens = tokenize(r#""a\nb\tc\\d\"e""#).unwrap();
        assert_eq!(tokens[0].text(), "a\nb\tc\\d\"e");
    }

    #[test]
    fn an_unknown_escape_is_rejected() {
        assert!(tokenize(r#""a\qb""#).is_err());
    }

    #[test]
    fn an_unterminated_string_is_rejected() {
        assert!(tokenize("\"never closed").is_err());
        assert!(tokenize("\"across\nlines\"").is_err());
    }

    #[test]
    fn an_unknown_character_is_rejected() {
        assert!(tokenize("target @ app").is_err());
    }

    #[test]
    fn positions_count_lines_from_one() {
        let tokens = tokenize("target\n  \"app\"").unwrap();
        assert_eq!((tokens[0].line(), tokens[0].column()), (1, 1));
        assert_eq!((tokens[1].line(), tokens[1].column()), (2, 3));
    }

    #[test]
    fn an_identifier_may_hold_digits_and_underscores() {
        let tokens = tokenize("cc_binary_2").unwrap();
        assert_eq!(tokens.len(), 1);
        assert_eq!(tokens[0].text(), "cc_binary_2");
    }

    #[test]
    fn an_identifier_may_not_begin_with_a_digit() {
        assert!(tokenize("2fast").is_err());
    }

    #[test]
    fn an_empty_string_is_a_token() {
        let tokens = tokenize(r#""""#).unwrap();
        assert_eq!(tokens.len(), 1);
        assert_eq!(tokens[0].text(), "");
    }
}
