//! Leases: a worker's claim on one action, for a bounded stretch of time.
//!
//! A worker that takes an action and then disappears would otherwise hold it
//! forever. A lease bounds that: it is granted at an instant and expires at a
//! later one, and an expired lease can be taken away so the action can be tried
//! again somewhere else.
//!
//! Time is supplied by the caller, in microseconds, and never read from a
//! clock. Two runs that hand over the same instants make the same decisions.

use forge_core::{ActionId, Error, Result, WorkerId};
use std::collections::BTreeMap;

/// How long a lease lasts when no duration is given: five minutes.
pub const DEFAULT_LEASE_MICROS: u64 = 5 * 60 * 1_000_000;

/// One worker's claim on one action.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Lease {
    action: ActionId,
    worker: WorkerId,
    granted_at: u64,
    expires_at: u64,
}

impl Lease {
    /// The action claimed.
    #[must_use]
    pub const fn action(&self) -> ActionId {
        self.action
    }

    /// The worker holding the claim.
    #[must_use]
    pub const fn worker(&self) -> WorkerId {
        self.worker
    }

    /// When the claim was granted.
    #[must_use]
    pub const fn granted_at(&self) -> u64 {
        self.granted_at
    }

    /// When the claim lapses.
    #[must_use]
    pub const fn expires_at(&self) -> u64 {
        self.expires_at
    }

    /// How long the claim was granted for.
    #[must_use]
    pub const fn duration(&self) -> u64 {
        self.expires_at - self.granted_at
    }

    /// Whether the claim has lapsed at `now`.
    ///
    /// A lease is live up to and including the instant it expires, so a worker
    /// reporting in exactly on time is not treated as having lost the action.
    #[must_use]
    pub const fn is_expired_at(&self, now: u64) -> bool {
        now > self.expires_at
    }
}

/// Every live claim, keyed by the action claimed.
#[derive(Clone, Debug, Default)]
pub struct LeaseTable {
    leases: BTreeMap<ActionId, Lease>,
}

impl LeaseTable {
    /// A table holding no claims.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Grant `worker` a claim on `action` from `now` for `duration`.
    ///
    /// Reports `InvalidInput` for a zero duration and `Conflict` when the
    /// action is already claimed — even by the same worker, because a second
    /// grant would silently extend the first.
    pub fn grant(
        &mut self,
        action: ActionId,
        worker: WorkerId,
        now: u64,
        duration: u64,
    ) -> Result<Lease> {
        if duration == 0 {
            return Err(Error::invalid_input(
                "a lease of zero length expires at once",
            ));
        }
        if let Some(existing) = self.leases.get(&action) {
            return Err(Error::conflict(format!(
                "{action} is already leased to {}",
                existing.worker()
            )));
        }
        let expires_at = now.checked_add(duration).ok_or_else(|| {
            Error::invalid_input("the lease would expire past the end of the clock")
        })?;
        let lease = Lease {
            action,
            worker,
            granted_at: now,
            expires_at,
        };
        self.leases.insert(action, lease);
        Ok(lease)
    }

    /// The claim on `action`.
    #[must_use]
    pub fn get(&self, action: ActionId) -> Option<Lease> {
        self.leases.get(&action).copied()
    }

    /// Whether `action` is claimed.
    #[must_use]
    pub fn is_leased(&self, action: ActionId) -> bool {
        self.leases.contains_key(&action)
    }

    /// Give up the claim on `action`, reporting what it was.
    pub fn release(&mut self, action: ActionId) -> Option<Lease> {
        self.leases.remove(&action)
    }

    /// Give up every claim `worker` holds, reporting how many went.
    pub fn release_worker(&mut self, worker: WorkerId) -> usize {
        let held: Vec<ActionId> = self
            .leases
            .iter()
            .filter(|(_, lease)| lease.worker() == worker)
            .map(|(action, _)| *action)
            .collect();
        for action in &held {
            self.leases.remove(action);
        }
        held.len()
    }

    /// The claims that have lapsed at `now`, ascending by action.
    #[must_use]
    pub fn expired_at(&self, now: u64) -> Vec<Lease> {
        self.leases
            .values()
            .filter(|lease| lease.is_expired_at(now))
            .copied()
            .collect()
    }

    /// Drop every lapsed claim and report how many went.
    pub fn reap(&mut self, now: u64) -> usize {
        let expired: Vec<ActionId> = self
            .expired_at(now)
            .into_iter()
            .map(|lease| lease.action())
            .collect();
        for action in &expired {
            self.leases.remove(action);
        }
        expired.len()
    }

    /// The actions `worker` holds, ascending.
    #[must_use]
    pub fn held_by(&self, worker: WorkerId) -> Vec<ActionId> {
        self.leases
            .iter()
            .filter(|(_, lease)| lease.worker() == worker)
            .map(|(action, _)| *action)
            .collect()
    }

    /// How many claims are live.
    #[must_use]
    pub fn len(&self) -> usize {
        self.leases.len()
    }

    /// Whether no claim is live.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.leases.is_empty()
    }

    /// Every claim, ascending by action.
    pub fn iter(&self) -> impl Iterator<Item = Lease> + '_ {
        self.leases.values().copied()
    }

    /// The earliest instant any live claim lapses.
    #[must_use]
    pub fn next_expiry(&self) -> Option<u64> {
        self.leases.values().map(Lease::expires_at).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACTION: ActionId = ActionId::new(1);
    const OTHER: ActionId = ActionId::new(2);
    const WORKER: WorkerId = WorkerId::new(10);
    const SECOND_WORKER: WorkerId = WorkerId::new(11);

    #[test]
    fn a_granted_lease_reads_back() {
        let mut table = LeaseTable::new();
        let lease = table.grant(ACTION, WORKER, 1_000, 500).unwrap();
        assert_eq!(lease.action(), ACTION);
        assert_eq!(lease.worker(), WORKER);
        assert_eq!(lease.granted_at(), 1_000);
        assert_eq!(lease.expires_at(), 1_500);
        assert_eq!(lease.duration(), 500);
        assert!(table.is_leased(ACTION));
    }

    #[test]
    fn a_zero_length_lease_is_rejected() {
        let mut table = LeaseTable::new();
        assert!(table.grant(ACTION, WORKER, 0, 0).is_err());
        assert!(table.is_empty());
    }

    #[test]
    fn a_lease_past_the_end_of_the_clock_is_rejected() {
        let mut table = LeaseTable::new();
        assert!(table.grant(ACTION, WORKER, u64::MAX, 1).is_err());
    }

    #[test]
    fn an_action_may_not_be_leased_twice() {
        let mut table = LeaseTable::new();
        table.grant(ACTION, WORKER, 0, 100).unwrap();
        let error = table.grant(ACTION, SECOND_WORKER, 0, 100).unwrap_err();
        assert_eq!(error.kind(), forge_core::ErrorKind::Conflict);
    }

    #[test]
    fn re_leasing_to_the_same_worker_is_still_a_conflict() {
        let mut table = LeaseTable::new();
        table.grant(ACTION, WORKER, 0, 100).unwrap();
        assert!(table.grant(ACTION, WORKER, 50, 100).is_err());
        assert_eq!(table.get(ACTION).unwrap().expires_at(), 100);
    }

    #[test]
    fn releasing_frees_the_action_for_another_worker() {
        let mut table = LeaseTable::new();
        table.grant(ACTION, WORKER, 0, 100).unwrap();
        assert!(table.release(ACTION).is_some());
        assert!(table.grant(ACTION, SECOND_WORKER, 10, 100).is_ok());
        assert_eq!(table.get(ACTION).unwrap().worker(), SECOND_WORKER);
    }

    #[test]
    fn releasing_an_unleased_action_reports_nothing() {
        let mut table = LeaseTable::new();
        assert!(table.release(ACTION).is_none());
    }

    #[test]
    fn a_lease_is_live_up_to_and_including_its_expiry() {
        let mut table = LeaseTable::new();
        let lease = table.grant(ACTION, WORKER, 0, 100).unwrap();
        assert!(!lease.is_expired_at(99));
        assert!(!lease.is_expired_at(100));
        assert!(lease.is_expired_at(101));
    }

    #[test]
    fn reaping_drops_only_the_lapsed_claims() {
        let mut table = LeaseTable::new();
        table.grant(ACTION, WORKER, 0, 100).unwrap();
        table.grant(OTHER, SECOND_WORKER, 0, 400).unwrap();
        assert_eq!(table.reap(200), 1);
        assert!(!table.is_leased(ACTION));
        assert!(table.is_leased(OTHER));
    }

    #[test]
    fn reaping_before_anything_lapses_drops_nothing() {
        let mut table = LeaseTable::new();
        table.grant(ACTION, WORKER, 0, 100).unwrap();
        assert_eq!(table.reap(50), 0);
        assert_eq!(table.len(), 1);
    }

    #[test]
    fn a_lost_worker_gives_up_everything_it_held() {
        let mut table = LeaseTable::new();
        table.grant(ACTION, WORKER, 0, 100).unwrap();
        table.grant(OTHER, WORKER, 0, 100).unwrap();
        assert_eq!(table.held_by(WORKER), vec![ACTION, OTHER]);
        assert_eq!(table.release_worker(WORKER), 2);
        assert!(table.is_empty());
    }

    #[test]
    fn releasing_one_worker_leaves_another_alone() {
        let mut table = LeaseTable::new();
        table.grant(ACTION, WORKER, 0, 100).unwrap();
        table.grant(OTHER, SECOND_WORKER, 0, 100).unwrap();
        assert_eq!(table.release_worker(WORKER), 1);
        assert_eq!(table.held_by(SECOND_WORKER), vec![OTHER]);
    }

    #[test]
    fn the_next_expiry_is_the_earliest_one() {
        let mut table = LeaseTable::new();
        assert_eq!(table.next_expiry(), None);
        table.grant(ACTION, WORKER, 0, 400).unwrap();
        table.grant(OTHER, SECOND_WORKER, 0, 100).unwrap();
        assert_eq!(table.next_expiry(), Some(100));
    }

    #[test]
    fn claims_are_listed_ascending_by_action() {
        let mut table = LeaseTable::new();
        table.grant(OTHER, WORKER, 0, 100).unwrap();
        table.grant(ACTION, WORKER, 0, 100).unwrap();
        let listed: Vec<ActionId> = table.iter().map(|lease| lease.action()).collect();
        assert_eq!(listed, vec![ACTION, OTHER]);
    }
}
