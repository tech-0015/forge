# Notice inputs an action never actually reads

## Current behaviour

An action's key covers every declared input. A target that over-declares its sources misses the cache whenever any of them changes, including ones the command never opened.

Each component holds up its own invariants, but nothing spans them: there is no
agreed protocol for this behaviour across crate boundaries, and a caller cannot
recover one from implementation details, iteration order, or timing.

## Desired behaviour

Record the inputs a run actually consumed, and let a subsequent key cover only those, with an explicit rule for when a pruned key may be trusted and how an under-declaration is detected.

The public surface must make progress and terminal states explicit rather than
inferable. Repeating an accepted request with the same identity must be
idempotent. Results, diagnostics and iteration order must be identical for the
same inputs and the same recorded state. Every bound must be checked before a
supplied size drives an allocation or an unbounded walk.

## Required edge cases

The design and its public tests must cover An action reading nothing; an action reading an input it did not declare; a recorded set from a differently-configured run; the first run, with no record; a record naming a path no longer declared. A failure must report a
stable error category and leave enough recorded state to retry or recover from;
partial success that reports as success is not acceptable.

## Compatibility and constraints

A workspace that does not use the feature must behave exactly as it does today,
including its plan and graph fingerprints. Nothing may read a clock, iterate an
unordered collection, depend on thread scheduling, or require the network. Any
new configuration needs validated non-zero bounds and overflow-safe arithmetic.
New crate dependencies outside the standard library are out of scope.

Expected integration areas are cache keys, sandbox specs, the action cache and the recorded entry shape. Keep pure planning separate from durable
effect, so a test can stop before and after every externally visible transition.

## Acceptance invariant

A pruned key never serves a result the unpruned key would have missed, and an action that reads an undeclared input is reported rather than cached.

Demonstrate it across a cold run, a run resumed from each recorded state, a
duplicated request, inputs supplied in a different order, and both sides of every
documented bound. Tests must assert through public APIs, emitted decisions,
recorded bytes or final state — never private helpers or symbol names.
