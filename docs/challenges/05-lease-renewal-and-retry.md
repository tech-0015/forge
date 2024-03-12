# Let a slow worker keep its action, and retry one that lost it

## Current behaviour

A lease expires and the action is simply released. There is no way to extend a claim a worker is still making progress on, and nothing records that an action has already been tried.

Each component holds up its own invariants, but nothing spans them: there is no
agreed protocol for this behaviour across crate boundaries, and a caller cannot
recover one from implementation details, iteration order, or timing.

## Desired behaviour

Add lease renewal with a bounded total lifetime, and an attempt counter per action with a configurable ceiling after which the action is failed rather than reissued.

The public surface must make progress and terminal states explicit rather than
inferable. Repeating an accepted request with the same identity must be
idempotent. Results, diagnostics and iteration order must be identical for the
same inputs and the same recorded state. Every bound must be checked before a
supplied size drives an allocation or an unbounded walk.

## Required edge cases

The design and its public tests must cover Renewal after expiry; renewal past the total lifetime; an action reaching its attempt ceiling; a worker returning after its lease was reaped; a renewal from a worker that does not hold the lease. A failure must report a
stable error category and leave enough recorded state to retry or recover from;
partial success that reports as success is not acceptable.

## Compatibility and constraints

A workspace that does not use the feature must behave exactly as it does today,
including its plan and graph fingerprints. Nothing may read a clock, iterate an
unordered collection, depend on thread scheduling, or require the network. Any
new configuration needs validated non-zero bounds and overflow-safe arithmetic.
New crate dependencies outside the standard library are out of scope.

Expected integration areas are lease table, worker pool, the runner's state machine and error categories. Keep pure planning separate from durable
effect, so a test can stop before and after every externally visible transition.

## Acceptance invariant

An action is never held by two workers at once, and either completes or is failed after at most the configured number of attempts.

Demonstrate it across a cold run, a run resumed from each recorded state, a
duplicated request, inputs supplied in a different order, and both sides of every
documented bound. Tests must assert through public APIs, emitted decisions,
recorded bytes or final state — never private helpers or symbol names.
