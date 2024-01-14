//! A generational arena.
//!
//! Build graphs are edited while they are being read: a target is dropped, a
//! new one takes its slot, and a stale handle held across that edit must be
//! rejected rather than silently naming the newcomer. Every slot therefore
//! carries a generation that advances on removal.

use std::fmt;
use std::marker::PhantomData;

/// A slot index paired with the generation it was issued at.
pub struct Handle<T> {
    slot: u32,
    generation: u32,
    marker: PhantomData<fn() -> T>,
}

impl<T> Handle<T> {
    const fn new(slot: u32, generation: u32) -> Self {
        Self {
            slot,
            generation,
            marker: PhantomData,
        }
    }

    /// The slot this handle names.
    #[must_use]
    pub const fn slot(self) -> u32 {
        self.slot
    }

    /// The generation this handle was issued at.
    #[must_use]
    pub const fn generation(self) -> u32 {
        self.generation
    }
}

impl<T> Clone for Handle<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Handle<T> {}

impl<T> fmt::Debug for Handle<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Handle({}v{})", self.slot, self.generation)
    }
}

impl<T> PartialEq for Handle<T> {
    fn eq(&self, other: &Self) -> bool {
        self.slot == other.slot && self.generation == other.generation
    }
}

impl<T> Eq for Handle<T> {}

impl<T> std::hash::Hash for Handle<T> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.slot.hash(state);
        self.generation.hash(state);
    }
}

#[derive(Clone, Debug)]
struct Slot<T> {
    generation: u32,
    value: Option<T>,
}

/// Stores values behind handles that survive unrelated edits.
#[derive(Clone, Debug)]
pub struct Arena<T> {
    slots: Vec<Slot<T>>,
    free: Vec<u32>,
    live: usize,
}

impl<T> Arena<T> {
    /// An arena holding nothing.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
            live: 0,
        }
    }

    /// Store `value` and return its handle.
    pub fn insert(&mut self, value: T) -> Handle<T> {
        self.live += 1;
        if let Some(slot) = self.free.pop() {
            let entry = &mut self.slots[slot as usize];
            entry.value = Some(value);
            return Handle::new(slot, entry.generation);
        }
        let slot = self.slots.len() as u32;
        self.slots.push(Slot {
            generation: 0,
            value: Some(value),
        });
        Handle::new(slot, 0)
    }

    /// Borrow the value `handle` names, if it is still the one stored there.
    #[must_use]
    pub fn get(&self, handle: Handle<T>) -> Option<&T> {
        let slot = self.slots.get(handle.slot as usize)?;
        if slot.generation != handle.generation {
            return None;
        }
        slot.value.as_ref()
    }

    /// Borrow the value mutably.
    pub fn get_mut(&mut self, handle: Handle<T>) -> Option<&mut T> {
        let slot = self.slots.get_mut(handle.slot as usize)?;
        if slot.generation != handle.generation {
            return None;
        }
        slot.value.as_mut()
    }

    /// Remove and return the value, retiring every handle that named it.
    pub fn remove(&mut self, handle: Handle<T>) -> Option<T> {
        let slot = self.slots.get_mut(handle.slot as usize)?;
        if slot.generation != handle.generation {
            return None;
        }
        let value = slot.value.take()?;
        slot.generation = slot.generation.wrapping_add(1);
        self.free.push(handle.slot);
        self.live -= 1;
        Some(value)
    }

    /// Whether `handle` still names a stored value.
    #[must_use]
    pub fn contains(&self, handle: Handle<T>) -> bool {
        self.get(handle).is_some()
    }

    /// How many values are stored.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.live
    }

    /// Whether nothing is stored.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.live == 0
    }

    /// Every stored value with its handle, in ascending slot order.
    pub fn iter(&self) -> impl Iterator<Item = (Handle<T>, &T)> {
        self.slots.iter().enumerate().filter_map(|(slot, entry)| {
            entry
                .value
                .as_ref()
                .map(|value| (Handle::new(slot as u32, entry.generation), value))
        })
    }

    /// Drop every value, keeping slots for reuse.
    pub fn clear(&mut self) {
        for (slot, entry) in self.slots.iter_mut().enumerate() {
            if entry.value.take().is_some() {
                entry.generation = entry.generation.wrapping_add(1);
                self.free.push(slot as u32);
            }
        }
        self.live = 0;
    }
}

impl<T> Default for Arena<T> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stored_value_reads_back() {
        let mut arena = Arena::new();
        let handle = arena.insert("target");
        assert_eq!(arena.get(handle), Some(&"target"));
        assert_eq!(arena.len(), 1);
    }

    #[test]
    fn removed_handles_never_alias_reused_slots() {
        let mut arena = Arena::new();
        let first = arena.insert(1);
        assert_eq!(arena.remove(first), Some(1));
        let second = arena.insert(2);
        assert_eq!(first.slot(), second.slot());
        assert_eq!(arena.get(first), None);
        assert_eq!(arena.get(second), Some(&2));
    }

    #[test]
    fn removing_twice_reports_nothing_the_second_time() {
        let mut arena = Arena::new();
        let handle = arena.insert(9);
        assert_eq!(arena.remove(handle), Some(9));
        assert_eq!(arena.remove(handle), None);
    }

    #[test]
    fn mutation_is_visible_through_the_same_handle() {
        let mut arena = Arena::new();
        let handle = arena.insert(1);
        *arena.get_mut(handle).unwrap() = 5;
        assert_eq!(arena.get(handle), Some(&5));
    }

    #[test]
    fn iteration_follows_ascending_slots() {
        let mut arena = Arena::new();
        for value in 0..4 {
            arena.insert(value);
        }
        let seen: Vec<i32> = arena.iter().map(|(_, value)| *value).collect();
        assert_eq!(seen, vec![0, 1, 2, 3]);
    }

    #[test]
    fn clearing_retires_every_handle() {
        let mut arena = Arena::new();
        let handle = arena.insert("gone");
        arena.clear();
        assert!(arena.is_empty());
        assert!(!arena.contains(handle));
    }

    #[test]
    fn a_handle_from_another_arena_is_not_trusted() {
        let mut left = Arena::new();
        let mut right = Arena::new();
        let handle = left.insert(1);
        right.insert(2);
        right.remove(Handle::new(handle.slot(), handle.generation()));
        assert_eq!(right.len(), 0);
    }
}
