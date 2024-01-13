//! Content addresses.
//!
//! A digest names bytes. Everything durable in Forge — a blob in the store, an
//! input manifest, an action, a cache key — is named by one, so the type has to
//! be cheap to copy, ordered, and printable in a form a person can paste back.
//!
//! The construction is four independently seeded [`StableHasher`] lanes. That
//! is deliberately not a cryptographic hash: it defends against accidental
//! collisions between build inputs, not against an attacker choosing them.

use crate::error::{Error, Result};
use crate::hasher::StableHasher;
use std::fmt;
use std::str::FromStr;

/// Width of a [`Digest`] in bytes.
pub const DIGEST_BYTES: usize = 32;

const LANE_SEEDS: [u64; 4] = [
    0x243f_6a88_85a3_08d3,
    0x1319_8a2e_0370_7344,
    0xa409_3822_299f_31d0,
    0x082e_fa98_ec4e_6c89,
];

/// A 256-bit content address.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Digest([u8; DIGEST_BYTES]);

impl Digest {
    /// The digest of the empty input.
    #[must_use]
    pub fn zero() -> Self {
        Self([0; DIGEST_BYTES])
    }

    /// Wrap raw bytes that are already a digest.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; DIGEST_BYTES]) -> Self {
        Self(bytes)
    }

    /// Digest `content` in one call.
    #[must_use]
    pub fn of(content: &[u8]) -> Self {
        let mut builder = DigestBuilder::new();
        builder.absorb(content);
        builder.finish()
    }

    /// The raw bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; DIGEST_BYTES] {
        &self.0
    }

    /// Lower-case hexadecimal, 64 characters.
    #[must_use]
    pub fn to_hex(&self) -> String {
        let mut text = String::with_capacity(DIGEST_BYTES * 2);
        for byte in self.0 {
            text.push(nibble(byte >> 4));
            text.push(nibble(byte & 0x0f));
        }
        text
    }

    /// The leading `width` hex characters, for a human-facing log line.
    ///
    /// A short form names nothing durably; never key a map on it.
    #[must_use]
    pub fn to_short_hex(&self, width: usize) -> String {
        let mut text = self.to_hex();
        text.truncate(width.min(DIGEST_BYTES * 2));
        text
    }

    /// Whether this is the all-zero digest.
    #[must_use]
    pub fn is_zero(&self) -> bool {
        self.0.iter().all(|byte| *byte == 0)
    }
}

const fn nibble(value: u8) -> char {
    match value {
        0..=9 => (b'0' + value) as char,
        _ => (b'a' + value - 10) as char,
    }
}

const fn unnibble(value: u8) -> Option<u8> {
    match value {
        b'0'..=b'9' => Some(value - b'0'),
        b'a'..=b'f' => Some(value - b'a' + 10),
        _ => None,
    }
}

impl fmt::Display for Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl FromStr for Digest {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        if text.len() != DIGEST_BYTES * 2 {
            return Err(Error::invalid_input(format!(
                "a digest is {} hex characters, got {}",
                DIGEST_BYTES * 2,
                text.len()
            )));
        }
        let mut bytes = [0u8; DIGEST_BYTES];
        let raw = text.as_bytes();
        for (index, slot) in bytes.iter_mut().enumerate() {
            let high = unnibble(raw[index * 2])
                .ok_or_else(|| Error::invalid_input("digest is not lower-case hexadecimal"))?;
            let low = unnibble(raw[index * 2 + 1])
                .ok_or_else(|| Error::invalid_input("digest is not lower-case hexadecimal"))?;
            *slot = (high << 4) | low;
        }
        Ok(Self(bytes))
    }
}

/// Accumulates content and produces a [`Digest`].
///
/// Fields absorbed through [`DigestBuilder::absorb_field`] are length-prefixed,
/// so a digest built from several fields cannot collide with one built from the
/// same bytes split differently.
#[derive(Clone, Debug)]
pub struct DigestBuilder {
    lanes: [StableHasher; 4],
    absorbed: u64,
}

impl DigestBuilder {
    /// A builder that has absorbed nothing.
    #[must_use]
    pub fn new() -> Self {
        Self {
            lanes: LANE_SEEDS.map(StableHasher::with_seed),
            absorbed: 0,
        }
    }

    /// Absorb raw bytes.
    pub fn absorb(&mut self, bytes: &[u8]) {
        for lane in &mut self.lanes {
            lane.absorb(bytes);
        }
        self.absorbed += bytes.len() as u64;
    }

    /// Absorb a length-prefixed field.
    pub fn absorb_field(&mut self, bytes: &[u8]) {
        for lane in &mut self.lanes {
            lane.absorb_framed(bytes);
        }
        self.absorbed += bytes.len() as u64;
    }

    /// Absorb a length-prefixed string field.
    pub fn absorb_str(&mut self, text: &str) {
        self.absorb_field(text.as_bytes());
    }

    /// Absorb an integer field.
    pub fn absorb_u64(&mut self, value: u64) {
        self.absorb_field(&value.to_le_bytes());
    }

    /// Absorb another digest as a field.
    pub fn absorb_digest(&mut self, digest: &Digest) {
        self.absorb_field(digest.as_bytes());
    }

    /// How many content bytes have been absorbed.
    #[must_use]
    pub const fn absorbed(&self) -> u64 {
        self.absorbed
    }

    /// Produce the digest. The builder is left usable and unchanged.
    #[must_use]
    pub fn finish(&self) -> Digest {
        let mut bytes = [0u8; DIGEST_BYTES];
        for (index, lane) in self.lanes.iter().enumerate() {
            let word = lane.digest().to_le_bytes();
            bytes[index * 8..(index + 1) * 8].copy_from_slice(&word);
        }
        Digest(bytes)
    }
}

impl Default for DigestBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digesting_is_reproducible() {
        assert_eq!(Digest::of(b"main.c"), Digest::of(b"main.c"));
    }

    #[test]
    fn different_content_gets_a_different_address() {
        assert_ne!(Digest::of(b"main.c"), Digest::of(b"main.h"));
    }

    #[test]
    fn hex_is_sixty_four_lower_case_characters() {
        let hex = Digest::of(b"anything").to_hex();
        assert_eq!(hex.len(), 64);
        assert!(hex.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(hex, hex.to_lowercase());
    }

    #[test]
    fn hex_round_trips() {
        let digest = Digest::of(b"round trip");
        assert_eq!(digest.to_hex().parse::<Digest>().unwrap(), digest);
    }

    #[test]
    fn parsing_rejects_the_wrong_length() {
        assert!("abcd".parse::<Digest>().is_err());
    }

    #[test]
    fn parsing_rejects_upper_case() {
        let hex = Digest::of(b"case").to_hex().to_uppercase();
        assert!(hex.parse::<Digest>().is_err());
    }

    #[test]
    fn framed_fields_do_not_collide_with_a_different_split() {
        let mut left = DigestBuilder::new();
        left.absorb_str("cc");
        left.absorb_str("-O2");
        let mut right = DigestBuilder::new();
        right.absorb_str("cc-");
        right.absorb_str("O2");
        assert_ne!(left.finish(), right.finish());
    }

    #[test]
    fn finishing_twice_gives_the_same_answer() {
        let mut builder = DigestBuilder::new();
        builder.absorb_str("stable");
        assert_eq!(builder.finish(), builder.finish());
    }

    #[test]
    fn absorbed_counts_content_bytes() {
        let mut builder = DigestBuilder::new();
        builder.absorb_str("abc");
        builder.absorb_u64(7);
        assert_eq!(builder.absorbed(), 3 + 8);
    }

    #[test]
    fn the_zero_digest_reports_itself() {
        assert!(Digest::zero().is_zero());
        assert!(!Digest::of(b"content").is_zero());
    }

    #[test]
    fn a_short_form_is_a_prefix_of_the_full_form() {
        let digest = Digest::of(b"prefix");
        assert!(digest.to_hex().starts_with(&digest.to_short_hex(12)));
        assert_eq!(digest.to_short_hex(12).len(), 12);
    }

    #[test]
    fn digests_order_by_their_bytes() {
        let low = Digest::from_bytes([0; DIGEST_BYTES]);
        let high = Digest::from_bytes([1; DIGEST_BYTES]);
        assert!(low < high);
    }
}
