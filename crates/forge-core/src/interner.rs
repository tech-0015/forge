//! String interning.
//!
//! A plan repeats the same few hundred strings — target names, rule names,
//! output paths — across every action that mentions them. Interning turns those
//! into a copyable [`Symbol`], and symbols are issued in first-seen order so a
//! plan built twice from the same input numbers them the same way.

use crate::error::{Error, Result};
use std::collections::BTreeMap;
use std::fmt;

/// A string that has been interned.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Symbol(u32);

impl Symbol {
    /// The number this symbol wraps.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }

    /// Use as a slice index.
    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

impl fmt::Display for Symbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "sym:{}", self.0)
    }
}

/// Maps strings to [`Symbol`]s and back.
#[derive(Clone, Debug, Default)]
pub struct Interner {
    values: Vec<String>,
    lookup: BTreeMap<String, Symbol>,
    limit: usize,
}

/// Symbols an [`Interner::new`] interner will issue.
pub const DEFAULT_SYMBOL_LIMIT: usize = 1 << 20;

impl Interner {
    /// An interner holding nothing, bounded by [`DEFAULT_SYMBOL_LIMIT`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            values: Vec::new(),
            lookup: BTreeMap::new(),
            limit: DEFAULT_SYMBOL_LIMIT,
        }
    }

    /// An interner issuing at most `limit` symbols.
    ///
    /// Reports `InvalidInput` for a zero limit, which could intern nothing.
    pub fn with_limit(limit: usize) -> Result<Self> {
        if limit == 0 {
            return Err(Error::invalid_input(
                "a symbol limit of zero interns nothing",
            ));
        }
        Ok(Self {
            values: Vec::new(),
            lookup: BTreeMap::new(),
            limit,
        })
    }

    /// The symbol for `text`, issuing a new one if this is the first sighting.
    ///
    /// Reports `Exhausted` once the limit is reached and `text` is new.
    pub fn intern(&mut self, text: &str) -> Result<Symbol> {
        if let Some(symbol) = self.lookup.get(text) {
            return Ok(*symbol);
        }
        if self.values.len() >= self.limit {
            return Err(Error::exhausted(format!(
                "the interner holds its limit of {} symbols",
                self.limit
            )));
        }
        let symbol = Symbol(self.values.len() as u32);
        self.values.push(text.to_owned());
        self.lookup.insert(text.to_owned(), symbol);
        Ok(symbol)
    }

    /// The symbol already issued for `text`, without issuing one.
    #[must_use]
    pub fn lookup(&self, text: &str) -> Option<Symbol> {
        self.lookup.get(text).copied()
    }

    /// The string `symbol` names.
    #[must_use]
    pub fn resolve(&self, symbol: Symbol) -> Option<&str> {
        self.values.get(symbol.index()).map(String::as_str)
    }

    /// How many symbols have been issued.
    #[must_use]
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Whether nothing has been interned.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// The symbol ceiling.
    #[must_use]
    pub const fn limit(&self) -> usize {
        self.limit
    }

    /// Every interned string in symbol order.
    pub fn iter(&self) -> impl Iterator<Item = (Symbol, &str)> {
        self.values
            .iter()
            .enumerate()
            .map(|(index, text)| (Symbol(index as u32), text.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_string_interns_to_the_same_symbol() {
        let mut interner = Interner::new();
        let first = interner.intern("//app:bin").unwrap();
        let second = interner.intern("//app:bin").unwrap();
        assert_eq!(first, second);
        assert_eq!(interner.len(), 1);
    }

    #[test]
    fn symbols_are_issued_in_first_seen_order() {
        let mut interner = Interner::new();
        assert_eq!(interner.intern("b").unwrap().get(), 0);
        assert_eq!(interner.intern("a").unwrap().get(), 1);
        assert_eq!(interner.intern("b").unwrap().get(), 0);
    }

    #[test]
    fn a_symbol_resolves_back_to_its_string() {
        let mut interner = Interner::new();
        let symbol = interner.intern("cc").unwrap();
        assert_eq!(interner.resolve(symbol), Some("cc"));
    }

    #[test]
    fn an_unissued_symbol_resolves_to_nothing() {
        let interner = Interner::new();
        assert_eq!(interner.resolve(Symbol(4)), None);
    }

    #[test]
    fn lookup_does_not_issue() {
        let mut interner = Interner::new();
        assert_eq!(interner.lookup("absent"), None);
        assert!(interner.is_empty());
        interner.intern("present").unwrap();
        assert!(interner.lookup("present").is_some());
    }

    #[test]
    fn a_zero_limit_is_rejected() {
        assert!(Interner::with_limit(0).is_err());
    }

    #[test]
    fn interning_past_the_limit_is_exhausted() {
        let mut interner = Interner::with_limit(1).unwrap();
        interner.intern("first").unwrap();
        assert_eq!(interner.intern("first").unwrap().get(), 0);
        let error = interner.intern("second").unwrap_err();
        assert_eq!(error.kind(), crate::ErrorKind::Exhausted);
    }

    #[test]
    fn iteration_follows_symbol_order() {
        let mut interner = Interner::new();
        for text in ["c", "a", "b"] {
            interner.intern(text).unwrap();
        }
        let seen: Vec<&str> = interner.iter().map(|(_, text)| text).collect();
        assert_eq!(seen, vec!["c", "a", "b"]);
    }
}
