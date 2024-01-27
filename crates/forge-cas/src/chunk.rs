//! Content-defined chunking.
//!
//! Splitting at fixed offsets means inserting one byte at the front rewrites
//! every chunk. Splitting where the content says to means an edit only disturbs
//! the chunks around it, so re-storing a large output after a small change
//! costs about as much as the change.
//!
//! Boundaries come from a rolling hash over a small window: wherever the low
//! bits of that hash are zero, the chunk ends. The mask is derived from the
//! target average size, and hard minimum and maximum sizes keep pathological
//! content from producing one-byte or unbounded chunks.

use forge_core::{stable_hash, Digest, Error, Result};

const WINDOW: usize = 16;

/// One piece of a chunked byte string.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Chunk {
    offset: u64,
    length: u64,
    digest: Digest,
}

impl Chunk {
    /// Where the chunk starts.
    #[must_use]
    pub const fn offset(&self) -> u64 {
        self.offset
    }

    /// How long the chunk is.
    #[must_use]
    pub const fn length(&self) -> u64 {
        self.length
    }

    /// One past the last byte.
    #[must_use]
    pub const fn end(&self) -> u64 {
        self.offset + self.length
    }

    /// The chunk's content address.
    #[must_use]
    pub const fn digest(&self) -> Digest {
        self.digest
    }
}

/// The chunks one byte string was split into.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ChunkPlan {
    chunks: Vec<Chunk>,
    total: u64,
}

impl ChunkPlan {
    /// The chunks, in offset order.
    #[must_use]
    pub fn chunks(&self) -> &[Chunk] {
        &self.chunks
    }

    /// How many chunks there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.chunks.len()
    }

    /// Whether the input was empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }

    /// How many bytes were chunked.
    #[must_use]
    pub const fn total_bytes(&self) -> u64 {
        self.total
    }

    /// The distinct chunk addresses, ascending.
    #[must_use]
    pub fn distinct_digests(&self) -> Vec<Digest> {
        let mut seen: Vec<Digest> = self.chunks.iter().map(Chunk::digest).collect();
        seen.sort_unstable();
        seen.dedup();
        seen
    }

    /// How many bytes the distinct chunks occupy.
    ///
    /// Repeated content is counted once, which is what the store would hold.
    #[must_use]
    pub fn distinct_bytes(&self) -> u64 {
        let mut seen: Vec<(Digest, u64)> = self
            .chunks
            .iter()
            .map(|chunk| (chunk.digest(), chunk.length()))
            .collect();
        seen.sort_unstable();
        seen.dedup();
        seen.iter().map(|(_, length)| *length).sum()
    }
}

/// Splits byte strings at content-defined boundaries.
#[derive(Clone, Copy, Debug)]
pub struct Chunker {
    min: usize,
    average: usize,
    max: usize,
    mask: u64,
}

impl Chunker {
    /// A chunker targeting an average chunk of `average` bytes.
    ///
    /// Reports `InvalidInput` unless `0 < min <= average <= max`.
    pub fn new(min: usize, average: usize, max: usize) -> Result<Self> {
        if min == 0 {
            return Err(Error::invalid_input(
                "a minimum chunk of zero is not usable",
            ));
        }
        if min > average || average > max {
            return Err(Error::invalid_input(format!(
                "chunk sizes must satisfy min <= average <= max, got {min} {average} {max}"
            )));
        }
        let bits = usize::BITS - average.leading_zeros() - 1;
        Ok(Self {
            min,
            average,
            max,
            mask: (1u64 << bits) - 1,
        })
    }

    /// The smallest chunk this chunker will emit, except possibly the last.
    #[must_use]
    pub const fn min(&self) -> usize {
        self.min
    }

    /// The target average chunk size.
    #[must_use]
    pub const fn average(&self) -> usize {
        self.average
    }

    /// The largest chunk this chunker will emit.
    #[must_use]
    pub const fn max(&self) -> usize {
        self.max
    }

    /// Split `content`.
    ///
    /// An empty input yields no chunks. Every chunk but the last is at least
    /// `min` and at most `max` bytes; the last is whatever is left.
    #[must_use]
    pub fn split(&self, content: &[u8]) -> ChunkPlan {
        let mut chunks = Vec::new();
        let mut start = 0usize;
        while start < content.len() {
            let end = self.boundary_after(content, start);
            let slice = &content[start..end];
            chunks.push(Chunk {
                offset: start as u64,
                length: slice.len() as u64,
                digest: Digest::of(slice),
            });
            start = end;
        }
        ChunkPlan {
            chunks,
            total: content.len() as u64,
        }
    }

    fn boundary_after(&self, content: &[u8], start: usize) -> usize {
        let hard_end = (start + self.max).min(content.len());
        let earliest = (start + self.min).min(hard_end);
        let mut cursor = earliest;
        while cursor < hard_end {
            let window_start = cursor.saturating_sub(WINDOW);
            if stable_hash(&content[window_start..cursor]) & self.mask == 0 {
                return cursor;
            }
            cursor += 1;
        }
        hard_end
    }
}

impl Default for Chunker {
    fn default() -> Self {
        Self::new(1 << 10, 1 << 12, 1 << 14).expect("the default chunk sizes are ordered")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn content(length: usize) -> Vec<u8> {
        (0..length).map(|index| (index * 31 % 251) as u8).collect()
    }

    #[test]
    fn splitting_is_reproducible() {
        let chunker = Chunker::new(8, 32, 128).unwrap();
        let bytes = content(4096);
        assert_eq!(chunker.split(&bytes), chunker.split(&bytes));
    }

    #[test]
    fn chunks_cover_the_input_exactly_once() {
        let chunker = Chunker::new(8, 32, 128).unwrap();
        let bytes = content(4096);
        let plan = chunker.split(&bytes);
        let mut cursor = 0;
        for chunk in plan.chunks() {
            assert_eq!(chunk.offset(), cursor);
            cursor = chunk.end();
        }
        assert_eq!(cursor, bytes.len() as u64);
        assert_eq!(plan.total_bytes(), bytes.len() as u64);
    }

    #[test]
    fn an_empty_input_yields_no_chunks() {
        let chunker = Chunker::new(8, 32, 128).unwrap();
        let plan = chunker.split(b"");
        assert!(plan.is_empty());
        assert_eq!(plan.total_bytes(), 0);
    }

    #[test]
    fn an_input_below_the_minimum_is_one_chunk() {
        let chunker = Chunker::new(64, 128, 256).unwrap();
        let plan = chunker.split(b"short");
        assert_eq!(plan.len(), 1);
        assert_eq!(plan.chunks()[0].length(), 5);
    }

    #[test]
    fn no_chunk_exceeds_the_maximum() {
        let chunker = Chunker::new(8, 32, 64).unwrap();
        let plan = chunker.split(&content(4096));
        assert!(plan.chunks().iter().all(|chunk| chunk.length() <= 64));
    }

    #[test]
    fn every_chunk_but_the_last_reaches_the_minimum() {
        let chunker = Chunker::new(16, 64, 256).unwrap();
        let plan = chunker.split(&content(4096));
        let chunks = plan.chunks();
        assert!(chunks[..chunks.len() - 1]
            .iter()
            .all(|chunk| chunk.length() >= 16));
    }

    #[test]
    fn a_chunks_digest_is_the_digest_of_its_slice() {
        let chunker = Chunker::new(8, 32, 128).unwrap();
        let bytes = content(1024);
        for chunk in chunker.split(&bytes).chunks() {
            let slice = &bytes[chunk.offset() as usize..chunk.end() as usize];
            assert_eq!(chunk.digest(), Digest::of(slice));
        }
    }

    #[test]
    fn an_edit_near_the_end_leaves_early_chunks_alone() {
        let chunker = Chunker::new(16, 64, 256).unwrap();
        let original = content(8192);
        let mut edited = original.clone();
        let last = edited.len() - 1;
        edited[last] = edited[last].wrapping_add(1);

        let before = chunker.split(&original);
        let after = chunker.split(&edited);
        let shared = before
            .chunks()
            .iter()
            .zip(after.chunks())
            .take_while(|(left, right)| left == right)
            .count();
        assert!(shared > before.len() / 2, "only {shared} chunks survived");
    }

    #[test]
    fn repeated_content_dedupes_by_digest() {
        let chunker = Chunker::new(8, 32, 128).unwrap();
        let block = content(512);
        let doubled: Vec<u8> = block.iter().chain(block.iter()).copied().collect();
        let plan = chunker.split(&doubled);
        assert!(plan.distinct_bytes() < plan.total_bytes());
        assert!(plan.distinct_digests().len() <= plan.len());
    }

    #[test]
    fn misordered_sizes_are_rejected() {
        assert!(Chunker::new(0, 32, 128).is_err());
        assert!(Chunker::new(64, 32, 128).is_err());
        assert!(Chunker::new(8, 128, 32).is_err());
    }

    #[test]
    fn the_default_chunker_is_ordered() {
        let chunker = Chunker::default();
        assert!(chunker.min() <= chunker.average());
        assert!(chunker.average() <= chunker.max());
    }
}
