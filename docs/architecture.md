# Architecture

Forge is a workspace of small crates with a strict dependency order. Nothing
below depends on anything above it, and no crate depends on anything outside the
standard library.

```
forge-cli
   └── forge
        ├── forge-cache ──┬── forge-sandbox ── forge-cas ──┐
        ├── forge-exec ───┤                                │
        ├── forge-plan ───┴── forge-graph ─────────────────┤
        ├── forge-report ──────────────────────────────────┤
        └───────────────────────────────────────────── forge-core
```

## The shape of a build

A build is four steps, and each one is owned by exactly one crate.

**Describe.** `forge-plan` reads build files. Parsing produces an AST that is
exactly what the file said, and nothing more: `srcs` is a list of strings at
this stage, not a list of paths. Keeping interpretation out of the parser means
a syntax error and a missing dependency are different failures reported by
different code.

**Resolve.** Still `forge-plan`. Every target becomes exactly one action. A
target's `srcs` become inputs relative to its package, and each entry in `deps`
contributes the output of the target it names. A dependency on something nobody
declared fails here, before anything runs.

**Order.** `forge-graph` derives the dependency edges rather than storing them.
A file has exactly one producer, so if action A declares an input that action B
declares as an output, A depends on B. Deriving means the edges cannot drift out
of step with the actions. Ordering is Kahn's algorithm with one deliberate
choice: among actions that are ready at once, the lowest identifier goes first,
so a build that reports its plan reports the same plan twice.

**Run.** `forge-exec` owns the state machine and nothing else — it never spawns
a process. It answers one question well: given what has finished, what may start
now. A caller drives it from a real executor, from the cache, or from a test
that simply declares things finished.

## Content addressing

`forge-core` defines a 256-bit `Digest` built from four independently seeded
`StableHasher` lanes. It is not a cryptographic hash and does not claim to be:
it defends against accidental collisions between build inputs, not against an
attacker choosing them.

Everything durable is named by one. `forge-cas` stores blobs under the digest of
their bytes, so two actions producing identical output store it once. Large
outputs are split by `Chunker` at content-defined boundaries, which means editing
one byte in the middle of a file re-stores the chunks around the edit rather
than the whole file.

Fields absorbed into a digest are length-prefixed. Without that framing,
`["ab", "c"]` and `["a", "bc"]` would collide, which matters everywhere a key is
built out of several parts.

## Hermeticity

`forge-sandbox` is where the promise is written down. An action's result must
depend on its declared inputs and nothing else, so:

- Nothing is inherited from the caller's environment. `EnvPolicy` either fixes a
  variable to a value or names it as deliberately passed through; anything else
  is dropped.
- A `Layout` rejects a tree that cannot exist. If `lib/util` holds bytes then
  `lib/util/extra` cannot, and a spec asking for both is refused rather than
  half-built.
- A declared output may not also be a staged input. An action that overwrites its
  own input is not reproducible, because the second run does not start where the
  first one did.

## Caching

`forge-cache` keys an action on everything it can observe: the argument vector,
the content digest of every declared input, the declared output paths, and the
environment *rules* — not the resolved environment, so a key does not move when
an unrelated ambient variable changes.

Anything the key does not cover is an assertion that it does not matter. Getting
that assertion wrong is how a build cache serves a stale answer, which is why
the covered set is written out explicitly rather than derived from whatever
happens to be in scope.

The store itself is an ordinary bounded map with least-recently-used eviction,
where reading an entry counts as using it. Recency is a counter, not a clock, so
the eviction order is a function of the call sequence alone.

## Determinism

The constraint that shapes everything:

- No crate reads a clock. Where time matters — lease expiry — the caller
  supplies it in microseconds, so a test can advance an hour without waiting.
- Every map and set that is iterated is a `BTreeMap` or `BTreeSet`. There is no
  `HashMap` in a position where iteration order could reach an output.
- Ties are broken explicitly and documented: lowest action identifier first,
  lowest worker number first, ascending path order.
- `StableHasher` is fixed forever. The standard library's default hasher is
  randomly seeded, which is right for a hash map and wrong for a cache key.

`Resolution::fingerprint`, `ActionGraph::fingerprint` and
`BuildSummary::fingerprint` exist so a test can assert this cheaply: same inputs,
same fingerprint, whatever order the inputs arrived in.

## Error handling

One error type, `forge_core::Error`, carries a category and a message. Categories
have stable lower snake-case codes (`invalid_input`, `not_found`, `conflict`,
`corrupted`, `exhausted`, `unsupported`, `internal`) because a build failure ends
up in a report, a log line and a metric label, and matching on message text
couples a caller to wording that is free to change.

`Error::context` prepends what the caller was doing, so a message reads outermost
first and the innermost detail survives however many layers add their own.
