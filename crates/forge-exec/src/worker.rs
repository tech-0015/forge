//! The pool of workers an executor may hand actions to.
//!
//! A worker is idle, busy, or drained. Draining is deliberately not the same as
//! removal: a worker that is being taken out of service should finish what it
//! holds rather than have it snatched away, so draining stops new work reaching
//! it and nothing else.

use forge_core::{Error, Result, WorkerId};
use std::collections::BTreeMap;

/// What a worker is doing.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WorkerState {
    /// Available for work.
    Idle,
    /// Holding an action.
    Busy,
    /// Still holding whatever it had, but taking nothing new.
    Draining,
}

impl WorkerState {
    /// Whether a worker in this state may be handed an action.
    #[must_use]
    pub const fn accepts_work(self) -> bool {
        matches!(self, Self::Idle)
    }
}

/// Every registered worker and what it is doing.
#[derive(Clone, Debug, Default)]
pub struct WorkerPool {
    workers: BTreeMap<WorkerId, WorkerState>,
}

impl WorkerPool {
    /// A pool with no workers.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A pool with workers numbered `0..count`, all idle.
    ///
    /// Reports `InvalidInput` for a zero count, which could run nothing.
    pub fn with_workers(count: u32) -> Result<Self> {
        if count == 0 {
            return Err(Error::invalid_input("a pool of zero workers runs nothing"));
        }
        let mut pool = Self::new();
        for index in 0..count {
            pool.register(WorkerId::new(index))?;
        }
        Ok(pool)
    }

    /// Add `worker` as idle.
    ///
    /// Reports `Conflict` when the worker is already registered.
    pub fn register(&mut self, worker: WorkerId) -> Result<()> {
        if self.workers.contains_key(&worker) {
            return Err(Error::conflict(format!("{worker} is already registered")));
        }
        self.workers.insert(worker, WorkerState::Idle);
        Ok(())
    }

    /// Remove `worker` entirely, reporting the state it was in.
    pub fn deregister(&mut self, worker: WorkerId) -> Option<WorkerState> {
        self.workers.remove(&worker)
    }

    /// What `worker` is doing.
    #[must_use]
    pub fn state_of(&self, worker: WorkerId) -> Option<WorkerState> {
        self.workers.get(&worker).copied()
    }

    /// Whether `worker` is registered.
    #[must_use]
    pub fn contains(&self, worker: WorkerId) -> bool {
        self.workers.contains_key(&worker)
    }

    /// The lowest-numbered worker that would accept an action.
    ///
    /// The tie-break is fixed so a schedule replays the same way.
    #[must_use]
    pub fn next_available(&self) -> Option<WorkerId> {
        self.workers
            .iter()
            .find(|(_, state)| state.accepts_work())
            .map(|(worker, _)| *worker)
    }

    /// Mark `worker` busy and report which it was.
    ///
    /// Reports `NotFound` for an unregistered worker and `Conflict` for one
    /// that is already busy or is draining.
    pub fn claim(&mut self, worker: WorkerId) -> Result<WorkerId> {
        match self.workers.get_mut(&worker) {
            None => Err(Error::not_found(format!("{worker} is not registered"))),
            Some(state) if !state.accepts_work() => Err(Error::conflict(format!(
                "{worker} is {} and cannot take work",
                match state {
                    WorkerState::Busy => "busy",
                    WorkerState::Draining => "draining",
                    WorkerState::Idle => unreachable!("idle accepts work"),
                }
            ))),
            Some(state) => {
                *state = WorkerState::Busy;
                Ok(worker)
            }
        }
    }

    /// Take the lowest-numbered available worker and mark it busy.
    #[must_use]
    pub fn claim_any(&mut self) -> Option<WorkerId> {
        let worker = self.next_available()?;
        self.claim(worker).ok()
    }

    /// Return `worker` to idle.
    ///
    /// A draining worker stays draining: finishing its work is not a reason to
    /// put it back in service. Reports `NotFound` for an unregistered worker.
    pub fn release(&mut self, worker: WorkerId) -> Result<WorkerState> {
        match self.workers.get_mut(&worker) {
            None => Err(Error::not_found(format!("{worker} is not registered"))),
            Some(state) => {
                if *state == WorkerState::Busy {
                    *state = WorkerState::Idle;
                }
                Ok(*state)
            }
        }
    }

    /// Stop `worker` taking anything new.
    ///
    /// Reports `NotFound` for an unregistered worker. Draining an already
    /// draining worker changes nothing.
    pub fn drain(&mut self, worker: WorkerId) -> Result<()> {
        match self.workers.get_mut(&worker) {
            None => Err(Error::not_found(format!("{worker} is not registered"))),
            Some(state) => {
                *state = WorkerState::Draining;
                Ok(())
            }
        }
    }

    /// How many workers are registered.
    #[must_use]
    pub fn len(&self) -> usize {
        self.workers.len()
    }

    /// Whether no worker is registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.workers.is_empty()
    }

    /// How many workers would accept an action.
    #[must_use]
    pub fn available(&self) -> usize {
        self.workers
            .values()
            .filter(|state| state.accepts_work())
            .count()
    }

    /// How many workers are holding an action.
    #[must_use]
    pub fn busy(&self) -> usize {
        self.workers
            .values()
            .filter(|state| **state == WorkerState::Busy)
            .count()
    }

    /// Every worker and its state, ascending.
    pub fn iter(&self) -> impl Iterator<Item = (WorkerId, WorkerState)> + '_ {
        self.workers.iter().map(|(worker, state)| (*worker, *state))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIRST: WorkerId = WorkerId::new(0);
    const SECOND: WorkerId = WorkerId::new(1);

    #[test]
    fn a_new_pool_has_nothing_in_it() {
        let pool = WorkerPool::new();
        assert!(pool.is_empty());
        assert_eq!(pool.next_available(), None);
    }

    #[test]
    fn a_sized_pool_registers_workers_from_zero() {
        let pool = WorkerPool::with_workers(3).unwrap();
        assert_eq!(pool.len(), 3);
        assert_eq!(pool.available(), 3);
        assert!(pool.contains(WorkerId::new(2)));
        assert!(!pool.contains(WorkerId::new(3)));
    }

    #[test]
    fn a_pool_of_zero_workers_is_rejected() {
        assert!(WorkerPool::with_workers(0).is_err());
    }

    #[test]
    fn registering_a_worker_twice_is_a_conflict() {
        let mut pool = WorkerPool::new();
        pool.register(FIRST).unwrap();
        assert_eq!(
            pool.register(FIRST).unwrap_err().kind(),
            forge_core::ErrorKind::Conflict
        );
    }

    #[test]
    fn the_lowest_numbered_idle_worker_is_offered_first() {
        let mut pool = WorkerPool::with_workers(3).unwrap();
        assert_eq!(pool.claim_any(), Some(WorkerId::new(0)));
        assert_eq!(pool.claim_any(), Some(WorkerId::new(1)));
        assert_eq!(pool.claim_any(), Some(WorkerId::new(2)));
        assert_eq!(pool.claim_any(), None);
    }

    #[test]
    fn claiming_marks_a_worker_busy() {
        let mut pool = WorkerPool::with_workers(2).unwrap();
        pool.claim(FIRST).unwrap();
        assert_eq!(pool.state_of(FIRST), Some(WorkerState::Busy));
        assert_eq!(pool.busy(), 1);
        assert_eq!(pool.available(), 1);
    }

    #[test]
    fn claiming_a_busy_worker_is_a_conflict() {
        let mut pool = WorkerPool::with_workers(1).unwrap();
        pool.claim(FIRST).unwrap();
        assert_eq!(
            pool.claim(FIRST).unwrap_err().kind(),
            forge_core::ErrorKind::Conflict
        );
    }

    #[test]
    fn claiming_an_unregistered_worker_is_not_found() {
        let mut pool = WorkerPool::new();
        assert_eq!(
            pool.claim(FIRST).unwrap_err().kind(),
            forge_core::ErrorKind::NotFound
        );
    }

    #[test]
    fn releasing_returns_a_busy_worker_to_idle() {
        let mut pool = WorkerPool::with_workers(1).unwrap();
        pool.claim(FIRST).unwrap();
        assert_eq!(pool.release(FIRST).unwrap(), WorkerState::Idle);
        assert_eq!(pool.available(), 1);
    }

    #[test]
    fn releasing_an_idle_worker_changes_nothing() {
        let mut pool = WorkerPool::with_workers(1).unwrap();
        assert_eq!(pool.release(FIRST).unwrap(), WorkerState::Idle);
    }

    #[test]
    fn a_draining_worker_takes_nothing_new() {
        let mut pool = WorkerPool::with_workers(2).unwrap();
        pool.drain(FIRST).unwrap();
        assert_eq!(pool.claim_any(), Some(SECOND));
        assert_eq!(pool.available(), 0);
    }

    #[test]
    fn a_draining_worker_stays_draining_when_released() {
        let mut pool = WorkerPool::with_workers(1).unwrap();
        pool.claim(FIRST).unwrap();
        pool.drain(FIRST).unwrap();
        assert_eq!(pool.release(FIRST).unwrap(), WorkerState::Draining);
        assert_eq!(pool.next_available(), None);
    }

    #[test]
    fn draining_twice_changes_nothing() {
        let mut pool = WorkerPool::with_workers(1).unwrap();
        pool.drain(FIRST).unwrap();
        pool.drain(FIRST).unwrap();
        assert_eq!(pool.state_of(FIRST), Some(WorkerState::Draining));
    }

    #[test]
    fn deregistering_takes_the_worker_out() {
        let mut pool = WorkerPool::with_workers(1).unwrap();
        assert_eq!(pool.deregister(FIRST), Some(WorkerState::Idle));
        assert!(pool.is_empty());
        assert_eq!(pool.deregister(FIRST), None);
    }

    #[test]
    fn workers_are_listed_ascending() {
        let mut pool = WorkerPool::new();
        pool.register(WorkerId::new(5)).unwrap();
        pool.register(WorkerId::new(1)).unwrap();
        let listed: Vec<u32> = pool.iter().map(|(worker, _)| worker.get()).collect();
        assert_eq!(listed, vec![1, 5]);
    }

    #[test]
    fn only_idle_workers_accept_work() {
        assert!(WorkerState::Idle.accepts_work());
        assert!(!WorkerState::Busy.accepts_work());
        assert!(!WorkerState::Draining.accepts_work());
    }
}
