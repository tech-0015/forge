# Let build files share declarations without losing hermeticity

## Current behaviour

Every build file stands alone. A workspace with fifty packages that share one rule definition repeats it fifty times, and there is no way to factor it out.

Each component holds up its own invariants, but nothing spans them: there is no
agreed protocol for this behaviour across crate boundaries, and a caller cannot
recover one from implementation details, iteration order, or timing.

## Desired behaviour

Add a composition mechanism to the language whose expansion is a pure function of the files involved, with a declared and acyclic inclusion graph resolved before any target is resolved.

The public surface must make progress and terminal states explicit rather than
inferable. Repeating an accepted request with the same identity must be
idempotent. Results, diagnostics and iteration order must be identical for the
same inputs and the same recorded state. Every bound must be checked before a
supplied size drives an allocation or an unbounded walk.

## Required edge cases

The design and its public tests must cover A cycle in the inclusion graph; an included file that includes nothing; a name defined in two included files; an inclusion of a file that does not exist; a diamond inclusion. A failure must report a
stable error category and leave enough recorded state to retry or recover from;
partial success that reports as success is not acceptable.

## Compatibility and constraints

A workspace that does not use the feature must behave exactly as it does today,
including its plan and graph fingerprints. Nothing may read a clock, iterate an
unordered collection, depend on thread scheduling, or require the network. Any
new configuration needs validated non-zero bounds and overflow-safe arithmetic.
New crate dependencies outside the standard library are out of scope.

Expected integration areas are the lexer, the parser, target resolution and the plan digest. Keep pure planning separate from durable
effect, so a test can stop before and after every externally visible transition.

## Acceptance invariant

The resolved targets of a workspace using composition are identical to those of the equivalent workspace with every declaration written out, and the plan digest agrees.

Demonstrate it across a cold run, a run resumed from each recorded state, a
duplicated request, inputs supplied in a different order, and both sides of every
documented bound. Tests must assert through public APIs, emitted decisions,
recorded bytes or final state — never private helpers or symbol names.
