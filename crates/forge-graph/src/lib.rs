//! The action graph.
//!
//! An action is a command with declared inputs and declared outputs. The graph
//! is not stored as edges: it is derived from those declarations, because a
//! file has exactly one producer and everything that reads it depends on that
//! producer. Deriving rather than storing means the edges cannot drift out of
//! step with the actions.
//!
//! Nothing here runs anything. The graph answers what would run and in what
//! order; scheduling is `forge-exec`'s job.

mod action;
mod cycle;
mod graph;
mod order;

pub use action::{Action, ActionBuilder};
pub use cycle::CycleReport;
pub use graph::ActionGraph;
pub use order::TopoOrder;
