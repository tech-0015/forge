#!/usr/bin/env python3
"""Generate the docs/challenges/ backlog for the forge repository."""
import os

ROOT = "/home/dev/GoldProject/New Work/forge/docs/challenges"

CHALLENGES = [
    ("01", "incremental-rebuild-frontier",
     "Rebuild only what a change actually affects",
     "A change to one source file re-runs every action, because nothing records which inputs an action was last built against.",
     "Maintain a persisted build state that maps each action to the input digests it last succeeded on, and derive the frontier of actions a set of changed paths invalidates.",
     "An input added, removed and re-added; a change to a file no action declares; a change to a generated file mid-graph; an action whose command changed but whose inputs did not; a first build with no prior state",
     "action graph, cache keys, content store and persisted build state",
     "The set of actions rebuilt is exactly the set whose cache key differs from the recorded one, and rebuilding that set produces the same outputs as a build from scratch."),

    ("02", "cycle-witness-diagnostics",
     "Report the dependency cycle itself, not the actions stuck behind it",
     "`CycleReport` reports the actions that could not be ordered, which includes everything merely downstream of a loop, so a person reading it cannot see the loop.",
     "Report each elementary cycle as an ordered path of actions with the declared path that closes each edge, and separate the actions forming a cycle from the actions blocked behind one.",
     "A self-referential action; two disjoint cycles; nested cycles sharing an action; a long chain feeding one cycle; a graph with no cycle at all",
     "action graph, cycle detection, target resolution and diagnostics",
     "Every reported cycle is a genuine closed walk in the derived dependency relation, and every action that cannot be ordered is either on a reported cycle or reachable from one."),

    ("03", "content-store-collection",
     "Reclaim content nothing points at any more",
     "`CasStore` grows without bound. Blobs stay after the manifests naming them are gone, and `RootSet` records what is pinned but nothing consults it.",
     "Walk reachability from the pinned roots through manifests to blobs, and reclaim what no root reaches, under an explicit budget and without ever unlinking content a live root still needs.",
     "A root repinned mid-walk; two roots sharing a manifest; a manifest naming a blob that is already gone; an empty root set; a budget exhausted partway",
     "content store, manifests, root pinning and the byte accounting",
     "No blob reachable from any pinned root is reclaimed, and every unreachable blob becomes reclaimable within a bounded number of collection passes."),

    ("04", "remote-execution-offload",
     "Run actions on a worker that does not share the local store",
     "Execution assumes the worker can see the same content the scheduler can. There is no way to describe an action to a machine that holds none of its inputs.",
     "Define a transport-independent request and result shape carrying the sandbox spec, the input digests a worker is missing, and the produced manifest, with an explicit protocol for a worker that already holds some inputs.",
     "A worker missing every input; a worker missing none; a result naming an output the spec did not declare; a truncated result; the same request delivered twice",
     "sandbox specs, content store, manifests and the worker pool",
     "A remotely executed action produces the same manifest as the same action executed locally, and no result is accepted whose outputs do not match the spec's declarations."),

    ("05", "lease-renewal-and-retry",
     "Let a slow worker keep its action, and retry one that lost it",
     "A lease expires and the action is simply released. There is no way to extend a claim a worker is still making progress on, and nothing records that an action has already been tried.",
     "Add lease renewal with a bounded total lifetime, and an attempt counter per action with a configurable ceiling after which the action is failed rather than reissued.",
     "Renewal after expiry; renewal past the total lifetime; an action reaching its attempt ceiling; a worker returning after its lease was reaped; a renewal from a worker that does not hold the lease",
     "lease table, worker pool, the runner's state machine and error categories",
     "An action is never held by two workers at once, and either completes or is failed after at most the configured number of attempts."),

    ("06", "parallel-wave-scheduling",
     "Expose what could run at the same time",
     "`TopoOrder` is a single sequence. A caller with eight workers has no way to learn that six actions are ready at once.",
     "Derive the dependency levels of the graph and expose them as ordered waves, together with the width of each wave and the number of workers beyond which the build cannot go faster.",
     "A graph with no edges; a single chain; a diamond; an action depending on two actions at different depths; an empty graph",
     "action graph, ordering, the runner and the worker pool",
     "Every action appears in exactly one wave, no action shares a wave with anything it depends on, and running the waves in order produces the same result as the sequential order."),

    ("07", "cache-key-epochs",
     "Make cache keys account for the toolchain that produced the result",
     "A cache key covers the command, the inputs and the environment rules, but not the version of the tool that ran. Upgrading a compiler silently serves results the old one produced.",
     "Add a declared toolchain to the key, with an explicit epoch that invalidates every key in one step, and a compatibility rule deciding when a recorded result may answer for a differently-versioned request.",
     "A toolchain upgraded within its compatible range; a major version change; an epoch bump; a key recorded before toolchains existed; two toolchains differing only by build tag",
     "cache keys, tool versions, the action cache and the sandbox spec",
     "A cached result is only served to a request whose toolchain is compatible with the one recorded, and an epoch change makes every prior entry a miss rather than a wrong answer."),

    ("08", "build-file-composition",
     "Let build files share declarations without losing hermeticity",
     "Every build file stands alone. A workspace with fifty packages that share one rule definition repeats it fifty times, and there is no way to factor it out.",
     "Add a composition mechanism to the language whose expansion is a pure function of the files involved, with a declared and acyclic inclusion graph resolved before any target is resolved.",
     "A cycle in the inclusion graph; an included file that includes nothing; a name defined in two included files; an inclusion of a file that does not exist; a diamond inclusion",
     "the lexer, the parser, target resolution and the plan digest",
     "The resolved targets of a workspace using composition are identical to those of the equivalent workspace with every declaration written out, and the plan digest agrees."),

    ("09", "output-tree-diffing",
     "Say what changed between two output trees",
     "Two manifests can be compared for equality and nothing else. A caller that wants to know which of ten thousand outputs moved has to walk both trees itself.",
     "Compute a minimal change set between two manifests — added, removed, and content- or mode-changed paths — in path order, together with the byte volume each category accounts for.",
     "Identical manifests; an empty manifest on either side; a path whose content is unchanged but whose mode is not; a path replaced by a directory of files; disjoint manifests",
     "manifests, the content store, path ordering and the sandbox layout",
     "Applying the reported change set to the first manifest yields the second, and no smaller change set does."),

    ("10", "declared-input-pruning",
     "Notice inputs an action never actually reads",
     "An action's key covers every declared input. A target that over-declares its sources misses the cache whenever any of them changes, including ones the command never opened.",
     "Record the inputs a run actually consumed, and let a subsequent key cover only those, with an explicit rule for when a pruned key may be trusted and how an under-declaration is detected.",
     "An action reading nothing; an action reading an input it did not declare; a recorded set from a differently-configured run; the first run, with no record; a record naming a path no longer declared",
     "cache keys, sandbox specs, the action cache and the recorded entry shape",
     "A pruned key never serves a result the unpruned key would have missed, and an action that reads an undeclared input is reported rather than cached."),

    ("11", "critical-path-analysis",
     "Report what is making the build slow",
     "A build reports what ran and what was served from cache. It says nothing about which chain of actions determined how long the whole thing took.",
     "Attribute a caller-supplied cost to each action and derive the longest-cost path through the graph, the slack on every action not on it, and how much the build could shorten if each path member were free.",
     "A graph with one action; equal-cost parallel paths; a zero-cost action; an action on two longest paths; a graph where the cache served everything",
     "the action graph, ordering, the runner and the build summary",
     "The reported path's total cost equals the minimum achievable build duration with unlimited workers, and every action's slack is the amount its cost could grow before the path changes."),

    ("12", "target-visibility-rules",
     "Let a package say who may depend on it",
     "Any target may depend on any other. A package cannot mark part of itself internal, so nothing stops a distant package reaching into an implementation detail.",
     "Add a declared visibility to each target — private to its package, restricted to a listed set of packages, or public — enforced during resolution with a diagnostic naming both ends of a rejected edge.",
     "A default visibility with no declaration; a target visible to a package prefix; a dependency within one package; a visibility list naming a package that does not exist; a public target depending on a private one",
     "the parser, target names, resolution and diagnostics",
     "A resolution succeeds exactly when every dependency edge is permitted by the declared visibility of its target, and the resolved graph is otherwise unchanged."),

    ("13", "action-timeouts",
     "Bound how long an action may run",
     "An action that never finishes holds its lease until the lease expires, and the executor has no way to distinguish a slow action from a stuck one.",
     "Add a declared timeout per action with a deadline derived at dispatch, a distinct terminal state for an action that passed it, and a rule for whether a timed-out action counts against its retry budget.",
     "A timeout shorter than the lease; a timeout longer than it; an action finishing exactly at its deadline; a timeout of zero; a timed-out action retried and then succeeding",
     "the lease table, the runner's terminal states, error categories and build events",
     "An action is reported as timed out exactly when its deadline passed before it reported, and a timed-out action never has its result recorded in the cache."),

    ("14", "store-index-recovery",
     "Rebuild the store's index from the content it holds",
     "The content store's index and its blobs are one structure. Nothing can reconstruct which digest names which bytes if that mapping is lost.",
     "Add a recovery pass that rebuilds the index by re-addressing the content, reporting content whose bytes do not match the digest they were filed under, with a bounded and resumable walk.",
     "Content filed under the wrong digest; a partially written blob; an empty store; recovery interrupted and resumed; a store where every blob is intact",
     "the content store, digests, manifests and the error categories",
     "After recovery every retained blob hashes to the digest it is filed under, and no blob that hashed correctly before recovery is lost."),

    ("15", "target-pattern-queries",
     "Ask the graph questions without resolving it by hand",
     "A caller wanting every target under a package, or everything that depends on one, has to walk the resolution itself.",
     "Add a pattern language over target names and a small set of relational queries — dependencies, dependents, transitive closures in both directions, and set operations over the results.",
     "A pattern matching nothing; a recursive package pattern; a query rooted at a target that does not exist; a closure over a cyclic graph; an empty workspace",
     "target names, resolution, the action graph and the parser's string handling",
     "Every query result is the exact set of targets satisfying its definition over the resolved graph, in ascending target order, whatever order the build files were supplied in."),

    ("16", "toolchain-resolution",
     "Pick a toolchain by constraint instead of by name",
     "A rule names its program directly in the command. A workspace that needs one compiler on one platform and another elsewhere cannot express it.",
     "Add declared toolchains with version constraints and a resolution step selecting one per action, deterministic given the registered set, with the selection covered by the cache key.",
     "No toolchain satisfying a constraint; several satisfying one; an exact-version constraint; a constraint met only by a tagged build; a registration order that differs between runs",
     "tool versions, the parser, resolution and cache keys",
     "The toolchain selected for an action is a pure function of the constraint and the registered set, and two actions differing only in selected toolchain never share a cache key."),

    ("17", "layered-cache-lookup",
     "Consult a second cache before deciding to run",
     "There is one cache. A shared tier that other builds have already populated cannot be consulted, and a local hit cannot be promoted into one.",
     "Define a layered lookup that consults tiers in order, records where a hit came from, and writes through on the terms each tier declares, without letting a slow or absent tier change the build's outcome.",
     "Every tier missing; a hit in the last tier only; a tier reporting a corrupt entry; a tier that accepts no writes; a tier answering with an entry the local tier already holds",
     "the action cache, cache entries, the statistics and error categories",
     "A layered lookup returns an entry exactly when some tier holds one for the key, and the build's outcome is identical whether or not any non-local tier is present."),

    ("18", "resumable-event-streams",
     "Let a consumer reconnect without missing or repeating events",
     "`BuildSummary` accumulates every event in memory and is readable only once the build is over. A consumer watching a long build has nothing to read.",
     "Give every event a monotonic position and expose a bounded, replayable window a consumer can resume from, with an explicit answer for a consumer whose position has already been discarded.",
     "A consumer resuming from the very first position; from one already discarded; from a position not yet reached; two consumers at different positions; a build emitting nothing",
     "build events, the summary, the runner and the bounded-buffer accounting",
     "A consumer that resumes from its last acknowledged position observes every event after it, exactly once, in emission order, or is told the position is unavailable."),

    ("19", "reproducible-archives",
     "Serialise an output tree so two builds produce identical bytes",
     "An output tree can be described by a manifest but not carried anywhere. There is no byte format for one, so nothing can be shipped or compared outside the process.",
     "Define a canonical archive encoding for a manifest and its content, with a versioned header, a fixed entry order, and a decode that rejects anything not in canonical form.",
     "An empty tree; a path differing only by executable bit; duplicate content at two paths; an archive truncated mid-entry; entries presented out of canonical order",
     "manifests, the content store, digests and the error categories",
     "Encoding a tree twice produces identical bytes, and decoding any archive the encoder produced yields a manifest equal to the original."),

    ("20", "dynamic-input-discovery",
     "Support actions that learn their inputs while running",
     "Every input must be declared before an action runs. A compiler discovering a header through an include path has no way to report the dependency it found.",
     "Let an action report additional inputs it consumed, validate them against a declared permitted scope, and fold them into the key recorded for the run so a change to one is a miss next time.",
     "A discovered input outside the permitted scope; a discovered input that is also declared; no discovered inputs; a discovered input produced by another action; the same input discovered twice",
     "sandbox specs, cache keys, cache entries and the action graph",
     "A run that discovered inputs is only served from cache when every discovered input holds the same content it did, and a discovery outside the permitted scope is refused rather than recorded."),

    ("21", "test-target-sharding",
     "Split one long target across several actions",
     "A target is one action. A test target that takes an hour occupies one worker for an hour whatever the fleet size.",
     "Let a target declare a shard count, resolve it into that many actions with a declared shard index each, and define how their results combine into one target-level outcome.",
     "A shard count of one; of zero; a shard producing no output; one shard failing; a sharded target another target depends on",
     "target resolution, the action graph, output paths and the build summary",
     "A sharded target's combined outcome equals the unsharded target's outcome, and each shard's cache key differs from every other shard's."),

    ("22", "workspace-overlays",
     "Let one workspace layer over another",
     "A workspace is a flat set of build files. There is no way to take an existing workspace and replace part of it without editing it in place.",
     "Define an ordered overlay of workspaces where a later layer may add or replace a target, with the effective set derived deterministically and every replacement reportable.",
     "A layer replacing nothing; replacing everything; two layers replacing one target; a replacement changing a target's dependencies; an empty layer",
     "the parser, target resolution, the plan digest and diagnostics",
     "The effective target set is a pure function of the ordered layers, and resolving it produces the same graph as resolving the equivalent flattened workspace."),

    ("23", "sandbox-materialization-planning",
     "Work out the fewest filesystem operations that turn one tree into another",
     "A sandbox is described but never diffed against what is already on disk. Re-staging a tree that is nearly right does all the work again.",
     "Derive an ordered plan of create, link, replace and remove operations turning a present layout into a wanted one, ordered so no step depends on one that has not run.",
     "An identical present and wanted layout; a file becoming a directory; a directory becoming a file; a present layout that is empty; a path whose mode alone changes",
     "the sandbox layout, manifests, path ordering and the error categories",
     "Applying the plan to the present layout yields the wanted layout, no operation is applied before the operations it depends on, and no shorter plan achieves the same."),

    ("24", "reproducibility-auditing",
     "Detect actions that do not produce the same output twice",
     "Nothing checks the central promise. An action producing a timestamp in its output is cached happily and the build looks reproducible until two machines disagree.",
     "Add an audit mode that runs a selected set of actions more than once under identical specs and reports every action whose outputs differ, down to the differing paths.",
     "An action that is genuinely reproducible; one differing in one byte of one output; one differing in output set; an audit of an empty selection; an action that fails on one of its runs",
     "the runner, manifests, the content store and the build summary",
     "An action is reported as non-reproducible exactly when two runs under identical specs produced different manifests, and an audit never records a non-reproducible action's result in the cache."),
]

SPEC = """# {title}

## Current behaviour

{current}

Each component holds up its own invariants, but nothing spans them: there is no
agreed protocol for this behaviour across crate boundaries, and a caller cannot
recover one from implementation details, iteration order, or timing.

## Desired behaviour

{desired}

The public surface must make progress and terminal states explicit rather than
inferable. Repeating an accepted request with the same identity must be
idempotent. Results, diagnostics and iteration order must be identical for the
same inputs and the same recorded state. Every bound must be checked before a
supplied size drives an allocation or an unbounded walk.

## Required edge cases

The design and its public tests must cover {edges}. A failure must report a
stable error category and leave enough recorded state to retry or recover from;
partial success that reports as success is not acceptable.

## Compatibility and constraints

A workspace that does not use the feature must behave exactly as it does today,
including its plan and graph fingerprints. Nothing may read a clock, iterate an
unordered collection, depend on thread scheduling, or require the network. Any
new configuration needs validated non-zero bounds and overflow-safe arithmetic.
New crate dependencies outside the standard library are out of scope.

Expected integration areas are {areas}. Keep pure planning separate from durable
effect, so a test can stop before and after every externally visible transition.

## Acceptance invariant

{invariant}

Demonstrate it across a cold run, a run resumed from each recorded state, a
duplicated request, inputs supplied in a different order, and both sides of every
documented bound. Tests must assert through public APIs, emitted decisions,
recorded bytes or final state — never private helpers or symbol names.
"""

README = """# Engineering challenge backlog

These 24 specifications describe substantial behavioural changes against
existing Forge boundaries. Each one crosses at least four modules, has a
concurrency, recovery or determinism edge, and admits verification through the
public API alone.

They are specifications, not implementation checklists. Each states an
observable contract and the invariant that decides whether it holds; the shape
of a correct design is deliberately left open, and more than one is expected to
satisfy any of them.

| # | Challenge | Acceptance invariant |
| ---: | --- | --- |
{rows}
"""


def main():
    os.makedirs(ROOT, exist_ok=True)
    rows = []
    for number, slug, title, current, desired, edges, areas, invariant in CHALLENGES:
        body = SPEC.format(
            title=title,
            current=current,
            desired=desired,
            edges=edges,
            areas=areas,
            invariant=invariant,
        )
        with open(os.path.join(ROOT, f"{number}-{slug}.md"), "w") as handle:
            handle.write(body)
        rows.append(f"| {number} | [{title}](./{number}-{slug}.md) | {invariant} |")

    with open(os.path.join(ROOT, "README.md"), "w") as handle:
        handle.write(README.format(rows="\n".join(rows)))
    print(f"wrote {len(CHALLENGES)} specs + README")


if __name__ == "__main__":
    main()
