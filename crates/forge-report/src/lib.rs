//! What a build did.
//!
//! A build reports two different things and they should not be confused. An
//! event is a fact about what happened — this action started, that one was
//! served from cache. A diagnostic is something a person needs to read.
//!
//! Neither carries a timestamp. Two runs of the same build produce byte-equal
//! reports, which is what makes a report worth diffing.

mod diagnostic;
mod event;
mod summary;

pub use diagnostic::{Diagnostic, Severity};
pub use event::BuildEvent;
pub use summary::BuildSummary;
