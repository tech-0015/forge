//! What an action produced last time it ran.

use forge_cas::Manifest;
use forge_core::{Digest, DigestBuilder, Error, Result};

/// The recorded result of one action.
///
/// An entry records the outputs and the exit status, and nothing about when it
/// was made: a cache entry that carried a timestamp would make two otherwise
/// identical builds differ.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CacheEntry {
    outputs: Manifest,
    exit_code: i32,
}

impl CacheEntry {
    /// An entry recording a successful run producing `outputs`.
    #[must_use]
    pub fn success(outputs: Manifest) -> Self {
        Self {
            outputs,
            exit_code: 0,
        }
    }

    /// An entry recording a run that exited with `exit_code`.
    ///
    /// Reports `InvalidInput` when a non-zero code is paired with outputs: a
    /// failed action has nothing to replay, and storing outputs against one
    /// would let a later hit hand back a half-written tree.
    pub fn failure(exit_code: i32, outputs: Manifest) -> Result<Self> {
        if exit_code == 0 {
            return Err(Error::invalid_input(
                "a failure entry needs a non-zero exit code",
            ));
        }
        if !outputs.is_empty() {
            return Err(Error::invalid_input(
                "a failed action may not record outputs",
            ));
        }
        Ok(Self { outputs, exit_code })
    }

    /// The files the action produced.
    #[must_use]
    pub const fn outputs(&self) -> &Manifest {
        &self.outputs
    }

    /// The status the action exited with.
    #[must_use]
    pub const fn exit_code(&self) -> i32 {
        self.exit_code
    }

    /// Whether the recorded run succeeded.
    #[must_use]
    pub const fn is_success(&self) -> bool {
        self.exit_code == 0
    }

    /// How many files the action produced.
    #[must_use]
    pub fn output_count(&self) -> usize {
        self.outputs.len()
    }

    /// The total size of the produced files.
    #[must_use]
    pub fn output_bytes(&self) -> u64 {
        self.outputs.total_size()
    }

    /// A digest of the recorded result.
    #[must_use]
    pub fn digest(&self) -> Digest {
        let mut builder = DigestBuilder::new();
        builder.absorb_digest(&self.outputs.digest());
        builder.absorb_u64(self.exit_code as u32 as u64);
        builder.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_cas::ManifestEntry;
    use forge_core::PathKey;

    fn manifest(paths: &[(&str, &[u8])]) -> Manifest {
        let mut manifest = Manifest::new();
        for (path, content) in paths {
            manifest
                .insert(
                    PathKey::new(path).unwrap(),
                    ManifestEntry::new(Digest::of(content), content.len() as u64),
                )
                .unwrap();
        }
        manifest
    }

    #[test]
    fn a_success_entry_records_its_outputs() {
        let entry = CacheEntry::success(manifest(&[("out/app", b"binary")]));
        assert!(entry.is_success());
        assert_eq!(entry.exit_code(), 0);
        assert_eq!(entry.output_count(), 1);
        assert_eq!(entry.output_bytes(), 6);
    }

    #[test]
    fn a_success_entry_may_produce_nothing() {
        let entry = CacheEntry::success(Manifest::new());
        assert!(entry.is_success());
        assert_eq!(entry.output_count(), 0);
    }

    #[test]
    fn a_failure_entry_records_its_status() {
        let entry = CacheEntry::failure(1, Manifest::new()).unwrap();
        assert!(!entry.is_success());
        assert_eq!(entry.exit_code(), 1);
        assert_eq!(entry.output_count(), 0);
    }

    #[test]
    fn a_failure_entry_needs_a_non_zero_code() {
        assert!(CacheEntry::failure(0, Manifest::new()).is_err());
    }

    #[test]
    fn a_failure_entry_may_not_carry_outputs() {
        assert!(CacheEntry::failure(1, manifest(&[("out/app", b"partial")])).is_err());
    }

    #[test]
    fn the_digest_follows_the_outputs() {
        let left = CacheEntry::success(manifest(&[("out/app", b"one")]));
        let right = CacheEntry::success(manifest(&[("out/app", b"two")]));
        assert_ne!(left.digest(), right.digest());
    }

    #[test]
    fn the_digest_follows_the_exit_code() {
        let ok = CacheEntry::success(Manifest::new());
        let bad = CacheEntry::failure(2, Manifest::new()).unwrap();
        assert_ne!(ok.digest(), bad.digest());
    }

    #[test]
    fn two_entries_recording_the_same_result_are_equal() {
        let left = CacheEntry::success(manifest(&[("out/app", b"same")]));
        let right = CacheEntry::success(manifest(&[("out/app", b"same")]));
        assert_eq!(left, right);
        assert_eq!(left.digest(), right.digest());
    }

    #[test]
    fn a_negative_exit_code_is_recorded_as_given() {
        let entry = CacheEntry::failure(-9, Manifest::new()).unwrap();
        assert_eq!(entry.exit_code(), -9);
        assert!(!entry.is_success());
    }
}
