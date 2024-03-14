# Make cache keys account for the toolchain that produced the result

## Current behaviour

A cache key covers the command, the inputs and the environment rules, but not the version of the tool that ran. Upgrading a compiler silently serves results the old one produced.

Each component holds up its own invariants, but nothing spans them: there is no
agreed protocol for this behaviour across crate boundaries, and a caller cannot
recover one from implementation details, iteration order, or timing.

## Desired behaviour

Add a declared toolchain to the key, with an explicit epoch that invalidates every key in one step, and a compatibility rule deciding when a recorded result may answer for a differently-versioned request.

The public surface must make progress and terminal states explicit rather than
inferable. Repeating an accepted request with the same identity must be
idempotent. Results, diagnostics and iteration order must be identical for the
same inputs and the same recorded state. Every bound must be checked before a
supplied size drives an allocation or an unbounded walk.

## Required edge cases

The design and its public tests must cover A toolchain upgraded within its compatible range; a major version change; an epoch bump; a key recorded before toolchains existed; two toolchains differing only by build tag. A failure must report a
stable error category and leave enough recorded state to retry or recover from;
partial success that reports as success is not acceptable.

## Compatibility and constraints

A workspace that does not use the feature must behave exactly as it does today,
including its plan and graph fingerprints. Nothing may read a clock, iterate an
unordered collection, depend on thread scheduling, or require the network. Any
new configuration needs validated non-zero bounds and overflow-safe arithmetic.
New crate dependencies outside the standard library are out of scope.

Expected integration areas are cache keys, tool versions, the action cache and the sandbox spec. Keep pure planning separate from durable
effect, so a test can stop before and after every externally visible transition.

## Acceptance invariant

A cached result is only served to a request whose toolchain is compatible with the one recorded, and an epoch change makes every prior entry a miss rather than a wrong answer.

Demonstrate it across a cold run, a run resumed from each recorded state, a
duplicated request, inputs supplied in a different order, and both sides of every
documented bound. Tests must assert through public APIs, emitted decisions,
recorded bytes or final state — never private helpers or symbol names.
