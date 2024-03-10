# Report the dependency cycle itself, not the actions stuck behind it

## Current behaviour

`CycleReport` reports the actions that could not be ordered, which includes everything merely downstream of a loop, so a person reading it cannot see the loop.

Each component holds up its own invariants, but nothing spans them: there is no
agreed protocol for this behaviour across crate boundaries, and a caller cannot
recover one from implementation details, iteration order, or timing.

## Desired behaviour

Report each elementary cycle as an ordered path of actions with the declared path that closes each edge, and separate the actions forming a cycle from the actions blocked behind one.

The public surface must make progress and terminal states explicit rather than
inferable. Repeating an accepted request with the same identity must be
idempotent. Results, diagnostics and iteration order must be identical for the
same inputs and the same recorded state. Every bound must be checked before a
supplied size drives an allocation or an unbounded walk.

## Required edge cases

The design and its public tests must cover A self-referential action; two disjoint cycles; nested cycles sharing an action; a long chain feeding one cycle; a graph with no cycle at all. A failure must report a
stable error category and leave enough recorded state to retry or recover from;
partial success that reports as success is not acceptable.

## Compatibility and constraints

A workspace that does not use the feature must behave exactly as it does today,
including its plan and graph fingerprints. Nothing may read a clock, iterate an
unordered collection, depend on thread scheduling, or require the network. Any
new configuration needs validated non-zero bounds and overflow-safe arithmetic.
New crate dependencies outside the standard library are out of scope.

Expected integration areas are action graph, cycle detection, target resolution and diagnostics. Keep pure planning separate from durable
effect, so a test can stop before and after every externally visible transition.

## Acceptance invariant

Every reported cycle is a genuine closed walk in the derived dependency relation, and every action that cannot be ordered is either on a reported cycle or reachable from one.

Demonstrate it across a cold run, a run resumed from each recorded state, a
duplicated request, inputs supplied in a different order, and both sides of every
documented bound. Tests must assert through public APIs, emitted decisions,
recorded bytes or final state — never private helpers or symbol names.
