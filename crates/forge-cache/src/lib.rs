//! The action cache.
//!
//! An action that has run before with the same inputs does not need to run
//! again. "The same inputs" is the whole difficulty: a key that leaves
//! something out returns a stale answer, and one that includes something
//! irrelevant never hits. [`CacheKey`] is where that judgement is written down.
//!
//! The cache itself is an ordinary bounded map with least-recently-used
//! eviction, where reading an entry counts as using it.

mod cache;
mod entry;
mod key;

pub use cache::{ActionCache, CacheStats};
pub use entry::CacheEntry;
pub use key::{CacheKey, CacheKeyBuilder};
