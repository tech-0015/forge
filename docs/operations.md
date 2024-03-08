# Operations

Notes for running Forge as a shared build service rather than a local binary.

## What the process holds

Forge keeps everything in memory. There is no daemon state on disk, no
background thread, and no socket. A process holds:

- a `CasStore`, bounded by bytes (default 4 GiB);
- an `ActionCache`, bounded by entries (default 16384);
- a `RootSet`, bounded by pinned names (default 65536);
- a `WorkerPool` and a `LeaseTable` for whatever is in flight.

Every one of those bounds is settable, and every one reports `exhausted` rather
than growing without limit. A zero bound is rejected at construction.

## Sizing the caches

The action cache holds results, not outputs. Its entries are small — a manifest
digest, a handful of paths, an exit status — so the entry count is the useful
bound and the byte cost tracks the content store instead.

Watch `CacheStats::hit_rate`. A rate that falls without a corresponding change to
the build usually means keys are moving for a reason nobody intended: a
toolchain path that got into an argument vector, a generated file being restaged
with different content, an environment rule that should have been fixed and was
passed through instead.

`CacheStats::evictions` climbing while the hit rate falls means the cache is
simply too small for the working set.

## Worker lifecycle

A worker is idle, busy, or draining.

Draining is not removal. A worker being taken out of service should finish what
it holds rather than have it snatched away, so `drain` stops new work reaching it
and nothing else. A draining worker stays draining when it finishes — completing
its work is not a reason to put it back in service.

To retire a worker cleanly: `drain`, wait for `held_by` to empty, then
`deregister`.

To handle a worker that has gone away: `LeaseTable::release_worker` gives up
everything it held so the actions can be tried elsewhere.

## Leases and stuck work

Every claim on an action is a lease with an explicit expiry. The scheduler
supplies the current time; nothing reads a clock on its own.

`next_expiry` reports when the earliest claim lapses, which is what a driver
loop should sleep until. `reap` drops everything that has lapsed and returns how
many went — a number worth alerting on, because a healthy fleet reaps nothing.

A lease is live up to *and including* the instant it expires, so a worker
reporting in exactly on time is not treated as having lost its action.

## Failure handling

A failed action does not stop the build. Everything transitively behind it is
skipped and everything beside it keeps going, so one broken target still reports
every other error in the tree.

`RunOutcome` separates the three outcomes deliberately:

- `completed` — ran and succeeded, in the order they finished;
- `failed` — ran and did not;
- `skipped` — never attempted, because something they needed failed.

A build with a non-empty `skipped` list is not a build that partially succeeded;
it is a build whose report is incomplete, and re-running after a fix will surface
more.

## Diagnosing a non-reproducible build

If two runs of the same inputs disagree, compare fingerprints from the outside
in — each one narrows where the divergence entered:

1. `Resolution::fingerprint` — the plans resolved differently. Look at build file
   content and package names.
2. `ActionGraph::fingerprint` — the actions differ. Look at argument vectors,
   which is where an absolute path or a version string usually leaks in.
3. `CacheKey` for the diverging action — an input's content digest moved.
4. `BuildSummary::fingerprint` — everything above matched and the run itself
   diverged, which means an executor is not honouring the sandbox spec.

Divergence at step 2 with identical build files is almost always something
reading the environment that should have gone through `EnvPolicy`.

## Upgrades

Cache keys are not versioned across releases. A release that changes what a key
covers — or changes `StableHasher`, which is fixed and should not change — makes
every existing entry a miss rather than a wrong answer. That is the safe
direction, but it means the first build after such an upgrade is a cold one, and
the content store should be sized for the resulting write burst.
