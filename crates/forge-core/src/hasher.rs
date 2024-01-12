//! A hash that does not change between processes, platforms or releases.
//!
//! The standard library's default hasher is randomly seeded, which is the right
//! choice for a `HashMap` and the wrong one for a cache key: two runs of the
//! same build must agree on it. This is FNV-1a with a final avalanche step,
//! chosen because it is short enough to read and fixed forever.

use std::hash::Hasher;

const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const PRIME: u64 = 0x0000_0100_0000_01b3;

/// A deterministic, seedable 64-bit hasher.
///
/// ```
/// use forge_core::StableHasher;
/// use std::hash::Hasher;
///
/// let mut left = StableHasher::new();
/// left.write(b"cc -O2 main.c");
/// let mut right = StableHasher::new();
/// right.write(b"cc -O2 main.c");
/// assert_eq!(left.finish(), right.finish());
/// ```
#[derive(Clone, Copy, Debug)]
pub struct StableHasher {
    state: u64,
}

impl StableHasher {
    /// A hasher at the standard starting state.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: OFFSET_BASIS,
        }
    }

    /// A hasher whose starting state is mixed with `seed`.
    ///
    /// Two lanes with different seeds absorb the same bytes independently,
    /// which is how [`crate::Digest`] widens this to 256 bits.
    #[must_use]
    pub const fn with_seed(seed: u64) -> Self {
        Self {
            state: OFFSET_BASIS ^ seed,
        }
    }

    /// Absorb `bytes`.
    pub fn absorb(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.state ^= *byte as u64;
            self.state = self.state.wrapping_mul(PRIME);
        }
    }

    /// Absorb a length prefix and then `bytes`.
    ///
    /// Framing keeps `["ab", "c"]` from colliding with `["a", "bc"]`, which
    /// matters wherever a key is built out of several fields.
    pub fn absorb_framed(&mut self, bytes: &[u8]) {
        self.absorb(&(bytes.len() as u64).to_le_bytes());
        self.absorb(bytes);
    }

    /// The current state, avalanched so neighbouring inputs land far apart.
    #[must_use]
    pub const fn digest(&self) -> u64 {
        let mut value = self.state;
        value ^= value >> 33;
        value = value.wrapping_mul(0xff51_afd7_ed55_8ccd);
        value ^= value >> 33;
        value = value.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
        value ^= value >> 33;
        value
    }
}

impl Default for StableHasher {
    fn default() -> Self {
        Self::new()
    }
}

impl Hasher for StableHasher {
    fn write(&mut self, bytes: &[u8]) {
        self.absorb(bytes);
    }

    fn finish(&self) -> u64 {
        self.digest()
    }
}

/// Hash `bytes` with a fresh hasher.
#[must_use]
pub fn stable_hash(bytes: &[u8]) -> u64 {
    let mut hasher = StableHasher::new();
    hasher.absorb(bytes);
    hasher.digest()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_bytes_always_hash_the_same() {
        assert_eq!(stable_hash(b"forge"), stable_hash(b"forge"));
    }

    #[test]
    fn different_bytes_hash_differently() {
        assert_ne!(stable_hash(b"forge"), stable_hash(b"forgf"));
        assert_ne!(stable_hash(b""), stable_hash(b"\0"));
    }

    #[test]
    fn seeding_moves_the_whole_stream() {
        let mut plain = StableHasher::new();
        let mut seeded = StableHasher::with_seed(1);
        plain.absorb(b"same input");
        seeded.absorb(b"same input");
        assert_ne!(plain.digest(), seeded.digest());
    }

    #[test]
    fn framing_separates_a_split_that_concatenation_would_not() {
        let mut left = StableHasher::new();
        left.absorb_framed(b"ab");
        left.absorb_framed(b"c");
        let mut right = StableHasher::new();
        right.absorb_framed(b"a");
        right.absorb_framed(b"bc");
        assert_ne!(left.digest(), right.digest());
    }

    #[test]
    fn unframed_absorption_cannot_tell_that_split_apart() {
        let mut left = StableHasher::new();
        left.absorb(b"ab");
        left.absorb(b"c");
        let mut right = StableHasher::new();
        right.absorb(b"abc");
        assert_eq!(left.digest(), right.digest());
    }

    #[test]
    fn the_hasher_trait_agrees_with_the_inherent_method() {
        let mut hasher = StableHasher::new();
        hasher.write(b"payload");
        assert_eq!(hasher.finish(), stable_hash(b"payload"));
    }
}
