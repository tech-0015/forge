//! The one error type every Forge crate reports.
//!
//! A build failure has to survive leaving the process: it ends up in a report,
//! a log line and a metric label. So a category carries a stable lower
//! snake-case code rather than relying on the Rust variant name, and the
//! rendered form is the code, `": "`, and the message.

use std::fmt;
use std::str::FromStr;

/// What went wrong, coarsely enough to decide what to do about it.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum ErrorKind {
    /// The caller handed over something the API does not accept.
    InvalidInput,
    /// A name was resolved and nothing was registered under it.
    NotFound,
    /// The request lost a race and may win the next one.
    Conflict,
    /// Durable bytes did not match what was written.
    Corrupted,
    /// A configured budget was reached.
    Exhausted,
    /// The request is well-formed but this build does not implement it.
    Unsupported,
    /// The code believed this state impossible.
    Internal,
}

impl ErrorKind {
    /// Every category, in declaration order.
    pub const ALL: [ErrorKind; 7] = [
        ErrorKind::InvalidInput,
        ErrorKind::NotFound,
        ErrorKind::Conflict,
        ErrorKind::Corrupted,
        ErrorKind::Exhausted,
        ErrorKind::Unsupported,
        ErrorKind::Internal,
    ];

    /// The category's stable name, in lower snake case.
    pub const fn code(self) -> &'static str {
        match self {
            Self::InvalidInput => "invalid_input",
            Self::NotFound => "not_found",
            Self::Conflict => "conflict",
            Self::Corrupted => "corrupted",
            Self::Exhausted => "exhausted",
            Self::Unsupported => "unsupported",
            Self::Internal => "internal",
        }
    }

    /// Whether repeating the same request could succeed.
    pub const fn is_retryable(self) -> bool {
        matches!(self, Self::Conflict)
    }

    /// Whether the failure points at a defect here rather than at the request.
    pub const fn is_defect(self) -> bool {
        matches!(self, Self::Internal | Self::Corrupted)
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl FromStr for ErrorKind {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        ErrorKind::ALL
            .into_iter()
            .find(|kind| kind.code() == text)
            .ok_or_else(|| Error::invalid_input(format!("unknown error code {text:?}")))
    }
}

/// A category and a human-readable message.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Error {
    kind: ErrorKind,
    message: String,
}

impl Error {
    /// Build an error in `kind` with `message`.
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    /// The caller handed over something the API does not accept.
    pub fn invalid_input(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::InvalidInput, message)
    }

    /// A name was resolved and nothing was registered under it.
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::NotFound, message)
    }

    /// The request lost a race and may win the next one.
    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Conflict, message)
    }

    /// Durable bytes did not match what was written.
    pub fn corrupted(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Corrupted, message)
    }

    /// A configured budget was reached.
    pub fn exhausted(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Exhausted, message)
    }

    /// The request is well-formed but this build does not implement it.
    pub fn unsupported(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Unsupported, message)
    }

    /// The code believed this state impossible.
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Internal, message)
    }

    /// The category this error was raised in.
    pub const fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// The category's stable code.
    pub const fn code(&self) -> &'static str {
        self.kind.code()
    }

    /// The message, without the category prefix.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Whether repeating the same request could succeed.
    pub const fn is_retryable(&self) -> bool {
        self.kind.is_retryable()
    }

    /// Whether the failure points at a defect here.
    pub const fn is_defect(&self) -> bool {
        self.kind.is_defect()
    }

    /// Prepend what the caller was doing, joined with `": "`.
    ///
    /// The message reads outermost first, so the innermost detail survives
    /// however many layers add their own context.
    #[must_use]
    pub fn context(mut self, doing: impl fmt::Display) -> Self {
        self.message = format!("{doing}: {}", self.message);
        self
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.kind.code(), self.message)
    }
}

impl std::error::Error for Error {}

/// The result type every fallible Forge API returns.
pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_category_has_a_distinct_code() {
        let mut codes: Vec<&str> = ErrorKind::ALL.iter().map(|kind| kind.code()).collect();
        codes.sort_unstable();
        let total = codes.len();
        codes.dedup();
        assert_eq!(codes.len(), total);
    }

    #[test]
    fn codes_round_trip_through_parsing() {
        for kind in ErrorKind::ALL {
            assert_eq!(kind.code().parse::<ErrorKind>().unwrap(), kind);
        }
    }

    #[test]
    fn parsing_rejects_a_different_spelling() {
        assert!("InvalidInput".parse::<ErrorKind>().is_err());
        assert!("invalid-input".parse::<ErrorKind>().is_err());
        assert!(" invalid_input".parse::<ErrorKind>().is_err());
    }

    #[test]
    fn no_category_is_both_retryable_and_a_defect() {
        for kind in ErrorKind::ALL {
            assert!(!(kind.is_retryable() && kind.is_defect()), "{kind}");
        }
    }

    #[test]
    fn context_reads_outermost_first() {
        let error = Error::not_found("target //app:bin")
            .context("resolving dependency")
            .context("planning build");
        assert_eq!(
            error.message(),
            "planning build: resolving dependency: target //app:bin"
        );
        assert_eq!(error.kind(), ErrorKind::NotFound);
    }

    #[test]
    fn rendering_starts_with_the_parseable_code() {
        let error = Error::exhausted("worker budget");
        assert_eq!(error.to_string(), "exhausted: worker budget");
        let rendered = error.to_string();
        let (code, _) = rendered.split_once(": ").unwrap();
        assert_eq!(code.parse::<ErrorKind>().unwrap(), ErrorKind::Exhausted);
    }

    #[test]
    fn errors_compare_by_category_and_message() {
        assert_eq!(Error::conflict("lease"), Error::conflict("lease"));
        assert_ne!(Error::conflict("lease"), Error::internal("lease"));
        assert_ne!(Error::conflict("lease"), Error::conflict("other"));
    }
}
