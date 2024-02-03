//! What an action is allowed to see.
//!
//! Hermeticity is the promise that an action's result depends on its declared
//! inputs and nothing else. This crate is where that promise is written down: a
//! spec names the files staged into the sandbox, the directory the command runs
//! in, and the exact environment it gets. A layout then checks that the spec
//! describes a tree that could actually exist.
//!
//! Nothing here creates a directory. The rules are decided as values so they
//! can be digested into a cache key and checked without a filesystem.

mod env;
mod layout;
mod spec;

pub use env::EnvPolicy;
pub use layout::{Layout, LayoutEntry};
pub use spec::{SandboxSpec, SandboxSpecBuilder};
