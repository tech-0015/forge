//! Reading a build description and turning it into actions.
//!
//! The language is deliberately small: a file is a list of target blocks, and a
//! block is a name, a rule, and some string or list attributes. There are no
//! variables, no includes and no expressions, because every one of those is a
//! way for two evaluations of the same file to disagree.
//!
//! Parsing and resolution are separate. Parsing yields an AST that is exactly
//! what the file said; resolution turns that into an action graph and is where
//! a name that does not exist becomes an error.

mod ast;
mod lexer;
mod parser;
mod resolve;
mod target;

pub use ast::{Attribute, TargetBlock, Value};
pub use lexer::{Token, TokenKind};
pub use parser::{parse, Plan};
pub use resolve::{resolve, Resolution};
pub use target::TargetName;
