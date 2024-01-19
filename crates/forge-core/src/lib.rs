//! Primitives shared by every Forge crate.
//!
//! Nothing in this crate touches the filesystem, the network or a clock. A
//! build is only reproducible if the values it is built out of are, so the
//! types here are deliberately plain: they compare and hash by value, they
//! iterate in a defined order, and they carry no interior mutability.

mod arena;
mod bitset;
mod digest;
mod error;
mod hasher;
mod ids;
mod interner;
mod pathkey;
mod version;

pub use arena::{Arena, Handle};
pub use bitset::BitSet;
pub use digest::{Digest, DigestBuilder, DIGEST_BYTES};
pub use error::{Error, ErrorKind, Result};
pub use hasher::{stable_hash, StableHasher};
pub use ids::{ActionId, TargetId, WorkerId};
pub use interner::{Interner, Symbol, DEFAULT_SYMBOL_LIMIT};
pub use pathkey::PathKey;
pub use version::ToolVersion;
