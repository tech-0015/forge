//! Deciding what runs next.
//!
//! Nothing here spawns a process. The crate models the decisions an executor
//! makes — which actions are ready, which worker takes one, when a worker has
//! held one too long — as pure state machines driven by a caller-supplied
//! virtual time. That is what makes a build schedule testable: the same events
//! in the same order always produce the same schedule, and a test can advance
//! time by an hour without waiting for one.

mod lease;
mod runner;
mod worker;

pub use lease::{Lease, LeaseTable, DEFAULT_LEASE_MICROS};
pub use runner::{BuildRunner, RunOutcome};
pub use worker::{WorkerPool, WorkerState};
