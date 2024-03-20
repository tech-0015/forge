# Bound how long an action may run

## Current behaviour

An action that never finishes holds its lease until the lease expires, and the executor has no way to distinguish a slow action from a stuck one.

Each component holds up its own invariants, but nothing spans them: there is no
agreed protocol for this behaviour across crate boundaries, and a caller cannot
recover one from implementation details, iteration order, or timing.

## Desired behaviour

Add a declared timeout per action with a deadline derived at dispatch, a distinct terminal state for an action that passed it, and a rule for whether a timed-out action counts against its retry budget.

The public surface must make progress and terminal states explicit rather than
inferable. Repeating an accepted request with the same identity must be
idempotent. Results, diagnostics and iteration order must be identical for the
same inputs and the same recorded state. Every bound must be checked before a
supplied size drives an allocation or an unbounded walk.

## Required edge cases

The design and its public tests must cover A timeout shorter than the lease; a timeout longer than it; an action finishing exactly at its deadline; a timeout of zero; a timed-out action retried and then succeeding. A failure must report a
stable error category and leave enough recorded state to retry or recover from;
partial success that reports as success is not acceptable.

## Compatibility and constraints

A workspace that does not use the feature must behave exactly as it does today,
including its plan and graph fingerprints. Nothing may read a clock, iterate an
unordered collection, depend on thread scheduling, or require the network. Any
new configuration needs validated non-zero bounds and overflow-safe arithmetic.
New crate dependencies outside the standard library are out of scope.

Expected integration areas are the lease table, the runner's terminal states, error categories and build events. Keep pure planning separate from durable
effect, so a test can stop before and after every externally visible transition.

## Acceptance invariant

An action is reported as timed out exactly when its deadline passed before it reported, and a timed-out action never has its result recorded in the cache.

Demonstrate it across a cold run, a run resumed from each recorded state, a
duplicated request, inputs supplied in a different order, and both sides of every
documented bound. Tests must assert through public APIs, emitted decisions,
recorded bytes or final state — never private helpers or symbol names.
