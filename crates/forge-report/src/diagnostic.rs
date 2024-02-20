//! Something a person needs to read.

use forge_core::{Error, Result};
use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;

/// How much a diagnostic matters.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Severity {
    /// Context, not a problem.
    Note,
    /// Something suspicious that did not stop the build.
    Warning,
    /// Something that did.
    Error,
}

impl Severity {
    /// Every severity, least serious first.
    pub const ALL: [Severity; 3] = [Severity::Note, Severity::Warning, Severity::Error];

    /// The stable lower-case name.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Note => "note",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }

    /// Whether a diagnostic at this severity should stop the build.
    #[must_use]
    pub const fn is_fatal(self) -> bool {
        matches!(self, Self::Error)
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl FromStr for Severity {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        Severity::ALL
            .into_iter()
            .find(|severity| severity.code() == text)
            .ok_or_else(|| Error::invalid_input(format!("unknown severity {text:?}")))
    }
}

/// One message about one place.
///
/// Diagnostics sort by severity descending, then by target, then by line, then
/// by message — a total order that does not depend on the order they were
/// produced in, so two runs report them identically.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Diagnostic {
    severity: Severity,
    target: String,
    message: String,
    line: Option<u32>,
}

impl Diagnostic {
    /// A diagnostic about `target`.
    #[must_use]
    pub fn new(severity: Severity, target: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            severity,
            target: target.into(),
            message: message.into(),
            line: None,
        }
    }

    /// A note.
    #[must_use]
    pub fn note(target: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(Severity::Note, target, message)
    }

    /// A warning.
    #[must_use]
    pub fn warning(target: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(Severity::Warning, target, message)
    }

    /// An error.
    #[must_use]
    pub fn error(target: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(Severity::Error, target, message)
    }

    /// This diagnostic pinned to a line.
    #[must_use]
    pub const fn at_line(mut self, line: u32) -> Self {
        self.line = Some(line);
        self
    }

    /// How much this matters.
    #[must_use]
    pub const fn severity(&self) -> Severity {
        self.severity
    }

    /// What it is about.
    #[must_use]
    pub fn target(&self) -> &str {
        &self.target
    }

    /// What it says.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The line it is pinned to, if any.
    #[must_use]
    pub const fn line(&self) -> Option<u32> {
        self.line
    }

    /// Whether this diagnostic stops the build.
    #[must_use]
    pub const fn is_fatal(&self) -> bool {
        self.severity.is_fatal()
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(
                f,
                "{}: {}:{}: {}",
                self.severity, self.target, line, self.message
            ),
            None => write!(f, "{}: {}: {}", self.severity, self.target, self.message),
        }
    }
}

impl Ord for Diagnostic {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .severity
            .cmp(&self.severity)
            .then_with(|| self.target.cmp(&other.target))
            .then_with(|| self.line.cmp(&other.line))
            .then_with(|| self.message.cmp(&other.message))
    }
}

impl PartialOrd for Diagnostic {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn severities_round_trip_through_their_code() {
        for severity in Severity::ALL {
            assert_eq!(severity.code().parse::<Severity>().unwrap(), severity);
        }
    }

    #[test]
    fn an_unknown_severity_is_rejected() {
        assert!("fatal".parse::<Severity>().is_err());
        assert!("Error".parse::<Severity>().is_err());
    }

    #[test]
    fn only_errors_are_fatal() {
        assert!(Severity::Error.is_fatal());
        assert!(!Severity::Warning.is_fatal());
        assert!(!Severity::Note.is_fatal());
    }

    #[test]
    fn severities_order_from_least_to_most_serious() {
        assert!(Severity::Note < Severity::Warning);
        assert!(Severity::Warning < Severity::Error);
    }

    #[test]
    fn a_diagnostic_keeps_what_it_was_given() {
        let diagnostic = Diagnostic::error("//app:bin", "undefined symbol").at_line(42);
        assert_eq!(diagnostic.severity(), Severity::Error);
        assert_eq!(diagnostic.target(), "//app:bin");
        assert_eq!(diagnostic.message(), "undefined symbol");
        assert_eq!(diagnostic.line(), Some(42));
        assert!(diagnostic.is_fatal());
    }

    #[test]
    fn a_diagnostic_without_a_line_renders_without_one() {
        assert_eq!(
            Diagnostic::warning("//app:bin", "unused input").to_string(),
            "warning: //app:bin: unused input"
        );
    }

    #[test]
    fn a_diagnostic_with_a_line_renders_with_one() {
        assert_eq!(
            Diagnostic::error("//app:bin", "syntax error")
                .at_line(7)
                .to_string(),
            "error: //app:bin:7: syntax error"
        );
    }

    #[test]
    fn the_most_serious_diagnostics_sort_first() {
        let mut diagnostics = [
            Diagnostic::note("//a", "n"),
            Diagnostic::error("//a", "e"),
            Diagnostic::warning("//a", "w"),
        ];
        diagnostics.sort();
        let severities: Vec<Severity> = diagnostics.iter().map(Diagnostic::severity).collect();
        assert_eq!(
            severities,
            vec![Severity::Error, Severity::Warning, Severity::Note]
        );
    }

    #[test]
    fn diagnostics_at_one_severity_sort_by_target_then_line() {
        let mut diagnostics = [
            Diagnostic::error("//b", "x"),
            Diagnostic::error("//a", "y").at_line(9),
            Diagnostic::error("//a", "z").at_line(2),
        ];
        diagnostics.sort();
        let targets: Vec<(&str, Option<u32>)> =
            diagnostics.iter().map(|d| (d.target(), d.line())).collect();
        assert_eq!(
            targets,
            vec![("//a", Some(2)), ("//a", Some(9)), ("//b", None)]
        );
    }

    #[test]
    fn an_unpinned_diagnostic_sorts_before_a_pinned_one() {
        let mut diagnostics = [
            Diagnostic::error("//a", "m").at_line(1),
            Diagnostic::error("//a", "m"),
        ];
        diagnostics.sort();
        assert_eq!(diagnostics[0].line(), None);
    }

    #[test]
    fn sorting_does_not_depend_on_the_order_produced() {
        let forward = {
            let mut d = vec![Diagnostic::note("//a", "n"), Diagnostic::error("//b", "e")];
            d.sort();
            d
        };
        let backward = {
            let mut d = vec![Diagnostic::error("//b", "e"), Diagnostic::note("//a", "n")];
            d.sort();
            d
        };
        assert_eq!(forward, backward);
    }
}
