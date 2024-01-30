//! The content-addressed store.
//!
//! Everything a build produces is stored by the digest of its bytes, so two
//! actions that produce identical output store it once and a cache hit is a
//! lookup rather than a copy.
//!
//! The store is held in memory. That is not a placeholder for a real backend so
//! much as a deliberate split: the addressing, chunking and manifest rules are
//! decided here, where they can be tested without a filesystem, and a durable
//! backend is expected to implement the same contract.

mod chunk;
mod manifest;
mod root;
mod store;

pub use chunk::{Chunk, ChunkPlan, Chunker};
pub use manifest::{Manifest, ManifestEntry};
pub use root::{RootSet, DEFAULT_ROOT_LIMIT};
pub use store::{CasStore, DEFAULT_BYTE_LIMIT};
