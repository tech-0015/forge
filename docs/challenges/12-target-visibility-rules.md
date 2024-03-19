# Let a package say who may depend on it

## Current behaviour

Any target may depend on any other. A package cannot mark part of itself internal, so nothing stops a distant package reaching into an implementation detail.

Each component holds up its own invariants, but nothing spans them: there is no
agreed protocol for this behaviour across crate boundaries, and a caller cannot
recover one from implementation details, iteration order, or timing.

## Desired behaviour

Add a declared visibility to each target — private to its package, restricted to a listed set of packages, or public — enforced during resolution with a diagnostic naming both ends of a rejected edge.

The public surface must make progress and terminal states explicit rather than
inferable. Repeating an accepted request with the same identity must be
idempotent. Results, diagnostics and iteration order must be identical for the
same inputs and the same recorded state. Every bound must be checked before a
supplied size drives an allocation or an unbounded walk.

## Required edge cases

The design and its public tests must cover A default visibility with no declaration; a target visible to a package prefix; a dependency within one package; a visibility list naming a package that does not exist; a public target depending on a private one. A failure must report a
stable error category and leave enough recorded state to retry or recover from;
partial success that reports as success is not acceptable.

## Compatibility and constraints

A workspace that does not use the feature must behave exactly as it does today,
including its plan and graph fingerprints. Nothing may read a clock, iterate an
unordered collection, depend on thread scheduling, or require the network. Any
new configuration needs validated non-zero bounds and overflow-safe arithmetic.
New crate dependencies outside the standard library are out of scope.

Expected integration areas are the parser, target names, resolution and diagnostics. Keep pure planning separate from durable
effect, so a test can stop before and after every externally visible transition.

## Acceptance invariant

A resolution succeeds exactly when every dependency edge is permitted by the declared visibility of its target, and the resolved graph is otherwise unchanged.

Demonstrate it across a cold run, a run resumed from each recorded state, a
duplicated request, inputs supplied in a different order, and both sides of every
documented bound. Tests must assert through public APIs, emitted decisions,
recorded bytes or final state — never private helpers or symbol names.
