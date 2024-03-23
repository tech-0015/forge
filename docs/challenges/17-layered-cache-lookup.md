# Consult a second cache before deciding to run

## Current behaviour

There is one cache. A shared tier that other builds have already populated cannot be consulted, and a local hit cannot be promoted into one.

Each component holds up its own invariants, but nothing spans them: there is no
agreed protocol for this behaviour across crate boundaries, and a caller cannot
recover one from implementation details, iteration order, or timing.

## Desired behaviour

Define a layered lookup that consults tiers in order, records where a hit came from, and writes through on the terms each tier declares, without letting a slow or absent tier change the build's outcome.

The public surface must make progress and terminal states explicit rather than
inferable. Repeating an accepted request with the same identity must be
idempotent. Results, diagnostics and iteration order must be identical for the
same inputs and the same recorded state. Every bound must be checked before a
supplied size drives an allocation or an unbounded walk.

## Required edge cases

The design and its public tests must cover Every tier missing; a hit in the last tier only; a tier reporting a corrupt entry; a tier that accepts no writes; a tier answering with an entry the local tier already holds. A failure must report a
stable error category and leave enough recorded state to retry or recover from;
partial success that reports as success is not acceptable.

## Compatibility and constraints

A workspace that does not use the feature must behave exactly as it does today,
including its plan and graph fingerprints. Nothing may read a clock, iterate an
unordered collection, depend on thread scheduling, or require the network. Any
new configuration needs validated non-zero bounds and overflow-safe arithmetic.
New crate dependencies outside the standard library are out of scope.

Expected integration areas are the action cache, cache entries, the statistics and error categories. Keep pure planning separate from durable
effect, so a test can stop before and after every externally visible transition.

## Acceptance invariant

A layered lookup returns an entry exactly when some tier holds one for the key, and the build's outcome is identical whether or not any non-local tier is present.

Demonstrate it across a cold run, a run resumed from each recorded state, a
duplicated request, inputs supplied in a different order, and both sides of every
documented bound. Tests must assert through public APIs, emitted decisions,
recorded bytes or final state — never private helpers or symbol names.
