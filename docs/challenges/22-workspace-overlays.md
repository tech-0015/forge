# Let one workspace layer over another

## Current behaviour

A workspace is a flat set of build files. There is no way to take an existing workspace and replace part of it without editing it in place.

Each component holds up its own invariants, but nothing spans them: there is no
agreed protocol for this behaviour across crate boundaries, and a caller cannot
recover one from implementation details, iteration order, or timing.

## Desired behaviour

Define an ordered overlay of workspaces where a later layer may add or replace a target, with the effective set derived deterministically and every replacement reportable.

The public surface must make progress and terminal states explicit rather than
inferable. Repeating an accepted request with the same identity must be
idempotent. Results, diagnostics and iteration order must be identical for the
same inputs and the same recorded state. Every bound must be checked before a
supplied size drives an allocation or an unbounded walk.

## Required edge cases

The design and its public tests must cover A layer replacing nothing; replacing everything; two layers replacing one target; a replacement changing a target's dependencies; an empty layer. A failure must report a
stable error category and leave enough recorded state to retry or recover from;
partial success that reports as success is not acceptable.

## Compatibility and constraints

A workspace that does not use the feature must behave exactly as it does today,
including its plan and graph fingerprints. Nothing may read a clock, iterate an
unordered collection, depend on thread scheduling, or require the network. Any
new configuration needs validated non-zero bounds and overflow-safe arithmetic.
New crate dependencies outside the standard library are out of scope.

Expected integration areas are the parser, target resolution, the plan digest and diagnostics. Keep pure planning separate from durable
effect, so a test can stop before and after every externally visible transition.

## Acceptance invariant

The effective target set is a pure function of the ordered layers, and resolving it produces the same graph as resolving the equivalent flattened workspace.

Demonstrate it across a cold run, a run resumed from each recorded state, a
duplicated request, inputs supplied in a different order, and both sides of every
documented bound. Tests must assert through public APIs, emitted decisions,
recorded bytes or final state — never private helpers or symbol names.
