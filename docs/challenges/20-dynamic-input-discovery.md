# Support actions that learn their inputs while running

## Current behaviour

Every input must be declared before an action runs. A compiler discovering a header through an include path has no way to report the dependency it found.

Each component holds up its own invariants, but nothing spans them: there is no
agreed protocol for this behaviour across crate boundaries, and a caller cannot
recover one from implementation details, iteration order, or timing.

## Desired behaviour

Let an action report additional inputs it consumed, validate them against a declared permitted scope, and fold them into the key recorded for the run so a change to one is a miss next time.

The public surface must make progress and terminal states explicit rather than
inferable. Repeating an accepted request with the same identity must be
idempotent. Results, diagnostics and iteration order must be identical for the
same inputs and the same recorded state. Every bound must be checked before a
supplied size drives an allocation or an unbounded walk.

## Required edge cases

The design and its public tests must cover A discovered input outside the permitted scope; a discovered input that is also declared; no discovered inputs; a discovered input produced by another action; the same input discovered twice. A failure must report a
stable error category and leave enough recorded state to retry or recover from;
partial success that reports as success is not acceptable.

## Compatibility and constraints

A workspace that does not use the feature must behave exactly as it does today,
including its plan and graph fingerprints. Nothing may read a clock, iterate an
unordered collection, depend on thread scheduling, or require the network. Any
new configuration needs validated non-zero bounds and overflow-safe arithmetic.
New crate dependencies outside the standard library are out of scope.

Expected integration areas are sandbox specs, cache keys, cache entries and the action graph. Keep pure planning separate from durable
effect, so a test can stop before and after every externally visible transition.

## Acceptance invariant

A run that discovered inputs is only served from cache when every discovered input holds the same content it did, and a discovery outside the permitted scope is refused rather than recorded.

Demonstrate it across a cold run, a run resumed from each recorded state, a
duplicated request, inputs supplied in a different order, and both sides of every
documented bound. Tests must assert through public APIs, emitted decisions,
recorded bytes or final state — never private helpers or symbol names.
