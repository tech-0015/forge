# The action graph

An action is a command with declared inputs and declared outputs. Those three
things are the whole contract: two actions that agree on them are
interchangeable, which is what lets the cache answer for one by having seen the
other.

## Edges are derived, not stored

The graph does not hold an edge list. A path has at most one producer, so the
dependency relation falls out of the declarations:

> Action A depends on action B when A declares an input that B declares as an
> output.

Registering a second action that writes a path already claimed is a `conflict`.
A build in which two commands race to write one file has no reproducible answer,
so there is no point representing one.

Deriving rather than storing means the edges cannot drift out of step with the
actions. There is no separate structure to keep consistent, and no way to add an
action without its edges appearing.

An input nobody produces is a source file. It contributes no edge, and
`source_inputs` lists exactly those — the files a build expects to find already
in the workspace.

## Ordering

`topological_order` is Kahn's algorithm. Any order respecting the dependencies is
correct, but a build that reports its plan should report the same plan twice, so
the tie-break is fixed rather than left to whatever the collection yields: among
actions ready at once, the lowest identifier goes first.

Identifiers are handed out in registration order and never reused, so this is a
stable property of how the graph was built rather than of how it is stored.

## Cycles

`detect_cycle` peels ready actions the same way ordering does and reports what is
left over. Note the shape of that answer carefully:

> An action survives the peel if it is *on* a cycle **or** if it merely sits
> *behind* one.

So `CycleReport::blocked` says which actions could not be ordered, not which
actions form the loop. The two coincide only when nothing depends on the cycle.
A caller wanting to show a person the loop itself has more work to do than
reading this report — the report is honest about that rather than pretending the
blocked set is the cycle.

`blocked_count` and `examined` together give the shape of the damage: how much of
the build is stuck versus how big it is.

## Signatures and fingerprints

`Action::signature` digests everything that decides what an action does: the
rule, the argument vector, the declared inputs and the declared outputs. The
identifier is deliberately excluded, because two actions differing only in where
they landed in the graph do the same work.

`ActionGraph::fingerprint` digests every action signature in identifier order.
Two graphs with the same fingerprint describe the same build, which is the cheap
assertion a determinism test wants.

## Running

`forge-exec`'s `BuildRunner` owns one piece of state per action — pending,
running, done, failed, or skipped — and answers what may start now.

A failure is not the end of the build. Actions that do not depend on the failed
one keep going, and only what sits transitively behind it is given up on. That
is what lets one broken target still report every other error in the tree rather
than hiding them behind the first failure.

`fail` returns how many actions were skipped as a result, so a caller can report
the blast radius without walking the graph itself.
