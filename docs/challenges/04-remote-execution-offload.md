# Run actions on a worker that does not share the local store

## Current behaviour

Execution assumes the worker can see the same content the scheduler can. There is no way to describe an action to a machine that holds none of its inputs.

Each component holds up its own invariants, but nothing spans them: there is no
agreed protocol for this behaviour across crate boundaries, and a caller cannot
recover one from implementation details, iteration order, or timing.

## Desired behaviour

Define a transport-independent request and result shape carrying the sandbox spec, the input digests a worker is missing, and the produced manifest, with an explicit protocol for a worker that already holds some inputs.

The public surface must make progress and terminal states explicit rather than
inferable. Repeating an accepted request with the same identity must be
idempotent. Results, diagnostics and iteration order must be identical for the
same inputs and the same recorded state. Every bound must be checked before a
supplied size drives an allocation or an unbounded walk.

## Required edge cases

The design and its public tests must cover A worker missing every input; a worker missing none; a result naming an output the spec did not declare; a truncated result; the same request delivered twice. A failure must report a
stable error category and leave enough recorded state to retry or recover from;
partial success that reports as success is not acceptable.

## Compatibility and constraints

A workspace that does not use the feature must behave exactly as it does today,
including its plan and graph fingerprints. Nothing may read a clock, iterate an
unordered collection, depend on thread scheduling, or require the network. Any
new configuration needs validated non-zero bounds and overflow-safe arithmetic.
New crate dependencies outside the standard library are out of scope.

Expected integration areas are sandbox specs, content store, manifests and the worker pool. Keep pure planning separate from durable
effect, so a test can stop before and after every externally visible transition.

## Acceptance invariant

A remotely executed action produces the same manifest as the same action executed locally, and no result is accepted whose outputs do not match the spec's declarations.

Demonstrate it across a cold run, a run resumed from each recorded state, a
duplicated request, inputs supplied in a different order, and both sides of every
documented bound. Tests must assert through public APIs, emitted decisions,
recorded bytes or final state — never private helpers or symbol names.
