//! A fixed-width bit set.
//!
//! Reachability, visited marks and dependency closures over a build graph are
//! all dense sets of small integers. A bit set keeps them compact and makes
//! union and intersection a word-at-a-time operation.

use std::fmt;

const BITS_PER_WORD: usize = 64;

/// A set of integers below a fixed capacity.
#[derive(Clone, Default, Eq, PartialEq)]
pub struct BitSet {
    words: Vec<u64>,
    capacity: usize,
}

impl BitSet {
    /// A set that can hold members below `capacity`, all absent.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            words: vec![0; capacity.div_ceil(BITS_PER_WORD)],
            capacity,
        }
    }

    /// The exclusive upper bound on members.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    /// Add `member`, reporting whether it was absent.
    ///
    /// A member at or above the capacity is ignored and reports `false`.
    pub fn insert(&mut self, member: usize) -> bool {
        if member >= self.capacity {
            return false;
        }
        let (word, bit) = (member / BITS_PER_WORD, member % BITS_PER_WORD);
        let was = self.words[word] & (1 << bit) != 0;
        self.words[word] |= 1 << bit;
        !was
    }

    /// Remove `member`, reporting whether it was present.
    pub fn remove(&mut self, member: usize) -> bool {
        if member >= self.capacity {
            return false;
        }
        let (word, bit) = (member / BITS_PER_WORD, member % BITS_PER_WORD);
        let was = self.words[word] & (1 << bit) != 0;
        self.words[word] &= !(1 << bit);
        was
    }

    /// Whether `member` is present.
    #[must_use]
    pub fn contains(&self, member: usize) -> bool {
        if member >= self.capacity {
            return false;
        }
        self.words[member / BITS_PER_WORD] & (1 << (member % BITS_PER_WORD)) != 0
    }

    /// How many members are present.
    #[must_use]
    pub fn len(&self) -> usize {
        self.words
            .iter()
            .map(|word| word.count_ones() as usize)
            .sum()
    }

    /// Whether no member is present.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.words.iter().all(|word| *word == 0)
    }

    /// Remove every member.
    pub fn clear(&mut self) {
        for word in &mut self.words {
            *word = 0;
        }
    }

    /// Add every member of `other`.
    ///
    /// Members beyond this set's capacity are dropped.
    pub fn union_with(&mut self, other: &BitSet) {
        for (index, word) in other.words.iter().enumerate() {
            if index < self.words.len() {
                self.words[index] |= *word;
            }
        }
        self.mask_tail();
    }

    /// Keep only members also in `other`.
    pub fn intersect_with(&mut self, other: &BitSet) {
        for (index, word) in self.words.iter_mut().enumerate() {
            *word &= other.words.get(index).copied().unwrap_or(0);
        }
    }

    /// Remove every member of `other`.
    pub fn subtract(&mut self, other: &BitSet) {
        for (index, word) in self.words.iter_mut().enumerate() {
            *word &= !other.words.get(index).copied().unwrap_or(0);
        }
    }

    /// Whether this set and `other` share no member.
    #[must_use]
    pub fn is_disjoint(&self, other: &BitSet) -> bool {
        self.words
            .iter()
            .zip(other.words.iter())
            .all(|(left, right)| left & right == 0)
    }

    /// Whether every member of this set is in `other`.
    #[must_use]
    pub fn is_subset_of(&self, other: &BitSet) -> bool {
        self.words
            .iter()
            .enumerate()
            .all(|(index, word)| word & !other.words.get(index).copied().unwrap_or(0) == 0)
    }

    /// Every member, ascending.
    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.words.iter().enumerate().flat_map(|(index, word)| {
            let base = index * BITS_PER_WORD;
            (0..BITS_PER_WORD).filter_map(move |bit| (word & (1 << bit) != 0).then_some(base + bit))
        })
    }

    fn mask_tail(&mut self) {
        let used = self.capacity % BITS_PER_WORD;
        if used != 0 {
            if let Some(last) = self.words.last_mut() {
                *last &= (1 << used) - 1;
            }
        }
    }
}

impl fmt::Debug for BitSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}

impl FromIterator<usize> for BitSet {
    fn from_iter<I: IntoIterator<Item = usize>>(members: I) -> Self {
        let members: Vec<usize> = members.into_iter().collect();
        let capacity = members.iter().copied().max().map_or(0, |max| max + 1);
        let mut set = BitSet::with_capacity(capacity);
        for member in members {
            set.insert(member);
        }
        set
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insertion_reports_whether_the_member_was_new() {
        let mut set = BitSet::with_capacity(8);
        assert!(set.insert(3));
        assert!(!set.insert(3));
        assert!(set.contains(3));
    }

    #[test]
    fn removal_reports_whether_the_member_was_present() {
        let mut set = BitSet::with_capacity(8);
        set.insert(3);
        assert!(set.remove(3));
        assert!(!set.remove(3));
    }

    #[test]
    fn members_at_or_above_the_capacity_are_ignored() {
        let mut set = BitSet::with_capacity(4);
        assert!(!set.insert(4));
        assert!(!set.contains(4));
        assert!(set.is_empty());
    }

    #[test]
    fn set_algebra_handles_different_lengths() {
        let mut left: BitSet = [1usize, 5, 70].into_iter().collect();
        let right: BitSet = [5usize, 6].into_iter().collect();
        left.intersect_with(&right);
        assert_eq!(left.iter().collect::<Vec<_>>(), vec![5]);
    }

    #[test]
    fn union_keeps_members_within_capacity() {
        let mut left = BitSet::with_capacity(8);
        left.insert(1);
        let right: BitSet = [2usize, 100].into_iter().collect();
        left.union_with(&right);
        assert_eq!(left.iter().collect::<Vec<_>>(), vec![1, 2]);
    }

    #[test]
    fn subtraction_removes_shared_members() {
        let mut left: BitSet = [1usize, 2, 3].into_iter().collect();
        let right: BitSet = [2usize].into_iter().collect();
        left.subtract(&right);
        assert_eq!(left.iter().collect::<Vec<_>>(), vec![1, 3]);
    }

    #[test]
    fn disjointness_and_containment_agree_with_membership() {
        let small: BitSet = [1usize, 2].into_iter().collect();
        let large: BitSet = [1usize, 2, 3].into_iter().collect();
        let other: BitSet = [9usize].into_iter().collect();
        assert!(small.is_subset_of(&large));
        assert!(!large.is_subset_of(&small));
        assert!(small.is_disjoint(&other));
    }

    #[test]
    fn iteration_is_ascending() {
        let set: BitSet = [70usize, 1, 33].into_iter().collect();
        assert_eq!(set.iter().collect::<Vec<_>>(), vec![1, 33, 70]);
    }

    #[test]
    fn length_counts_present_members() {
        let mut set: BitSet = [1usize, 64, 65].into_iter().collect();
        assert_eq!(set.len(), 3);
        set.clear();
        assert_eq!(set.len(), 0);
    }
}
