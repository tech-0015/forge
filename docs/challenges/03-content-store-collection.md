# Reclaim content nothing points at any more

## Current behaviour

`CasStore` grows without bound. Blobs stay after the manifests naming them are gone, and `RootSet` records what is pinned but nothing consults it.

Each component holds up its own invariants, but nothing spans them: there is no
agreed protocol for this behaviour across crate boundaries, and a caller cannot
recover one from implementation details, iteration order, or timing.

## Desired behaviour

Walk reachability from the pinned roots through manifests to blobs, and reclaim what no root reaches, under an explicit budget and without ever unlinking content a live root still needs.

The public surface must make progress and terminal states explicit rather than
inferable. Repeating an accepted request with the same identity must be
idempotent. Results, diagnostics and iteration order must be identical for the
same inputs and the same recorded state. Every bound must be checked before a
supplied size drives an allocation or an unbounded walk.

## Required edge cases

The design and its public tests must cover A root repinned mid-walk; two roots sharing a manifest; a manifest naming a blob that is already gone; an empty root set; a budget exhausted partway. A failure must report a
stable error category and leave enough recorded state to retry or recover from;
partial success that reports as success is not acceptable.

## Compatibility and constraints

A workspace that does not use the feature must behave exactly as it does today,
including its plan and graph fingerprints. Nothing may read a clock, iterate an
unordered collection, depend on thread scheduling, or require the network. Any
new configuration needs validated non-zero bounds and overflow-safe arithmetic.
New crate dependencies outside the standard library are out of scope.

Expected integration areas are content store, manifests, root pinning and the byte accounting. Keep pure planning separate from durable
effect, so a test can stop before and after every externally visible transition.

## Acceptance invariant

No blob reachable from any pinned root is reclaimed, and every unreachable blob becomes reclaimable within a bounded number of collection passes.

Demonstrate it across a cold run, a run resumed from each recorded state, a
duplicated request, inputs supplied in a different order, and both sides of every
documented bound. Tests must assert through public APIs, emitted decisions,
recorded bytes or final state — never private helpers or symbol names.
