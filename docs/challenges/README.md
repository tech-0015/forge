# Engineering challenge backlog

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
| 01 | [Rebuild only what a change actually affects](./01-incremental-rebuild-frontier.md) | The set of actions rebuilt is exactly the set whose cache key differs from the recorded one, and rebuilding that set produces the same outputs as a build from scratch. |
| 02 | [Report the dependency cycle itself, not the actions stuck behind it](./02-cycle-witness-diagnostics.md) | Every reported cycle is a genuine closed walk in the derived dependency relation, and every action that cannot be ordered is either on a reported cycle or reachable from one. |
| 03 | [Reclaim content nothing points at any more](./03-content-store-collection.md) | No blob reachable from any pinned root is reclaimed, and every unreachable blob becomes reclaimable within a bounded number of collection passes. |
| 04 | [Run actions on a worker that does not share the local store](./04-remote-execution-offload.md) | A remotely executed action produces the same manifest as the same action executed locally, and no result is accepted whose outputs do not match the spec's declarations. |
| 05 | [Let a slow worker keep its action, and retry one that lost it](./05-lease-renewal-and-retry.md) | An action is never held by two workers at once, and either completes or is failed after at most the configured number of attempts. |
| 06 | [Expose what could run at the same time](./06-parallel-wave-scheduling.md) | Every action appears in exactly one wave, no action shares a wave with anything it depends on, and running the waves in order produces the same result as the sequential order. |
| 07 | [Make cache keys account for the toolchain that produced the result](./07-cache-key-epochs.md) | A cached result is only served to a request whose toolchain is compatible with the one recorded, and an epoch change makes every prior entry a miss rather than a wrong answer. |
| 08 | [Let build files share declarations without losing hermeticity](./08-build-file-composition.md) | The resolved targets of a workspace using composition are identical to those of the equivalent workspace with every declaration written out, and the plan digest agrees. |
| 09 | [Say what changed between two output trees](./09-output-tree-diffing.md) | Applying the reported change set to the first manifest yields the second, and no smaller change set does. |
| 10 | [Notice inputs an action never actually reads](./10-declared-input-pruning.md) | A pruned key never serves a result the unpruned key would have missed, and an action that reads an undeclared input is reported rather than cached. |
| 11 | [Report what is making the build slow](./11-critical-path-analysis.md) | The reported path's total cost equals the minimum achievable build duration with unlimited workers, and every action's slack is the amount its cost could grow before the path changes. |
| 12 | [Let a package say who may depend on it](./12-target-visibility-rules.md) | A resolution succeeds exactly when every dependency edge is permitted by the declared visibility of its target, and the resolved graph is otherwise unchanged. |
| 13 | [Bound how long an action may run](./13-action-timeouts.md) | An action is reported as timed out exactly when its deadline passed before it reported, and a timed-out action never has its result recorded in the cache. |
| 14 | [Rebuild the store's index from the content it holds](./14-store-index-recovery.md) | After recovery every retained blob hashes to the digest it is filed under, and no blob that hashed correctly before recovery is lost. |
| 15 | [Ask the graph questions without resolving it by hand](./15-target-pattern-queries.md) | Every query result is the exact set of targets satisfying its definition over the resolved graph, in ascending target order, whatever order the build files were supplied in. |
| 16 | [Pick a toolchain by constraint instead of by name](./16-toolchain-resolution.md) | The toolchain selected for an action is a pure function of the constraint and the registered set, and two actions differing only in selected toolchain never share a cache key. |
| 17 | [Consult a second cache before deciding to run](./17-layered-cache-lookup.md) | A layered lookup returns an entry exactly when some tier holds one for the key, and the build's outcome is identical whether or not any non-local tier is present. |
| 18 | [Let a consumer reconnect without missing or repeating events](./18-resumable-event-streams.md) | A consumer that resumes from its last acknowledged position observes every event after it, exactly once, in emission order, or is told the position is unavailable. |
| 19 | [Serialise an output tree so two builds produce identical bytes](./19-reproducible-archives.md) | Encoding a tree twice produces identical bytes, and decoding any archive the encoder produced yields a manifest equal to the original. |
| 20 | [Support actions that learn their inputs while running](./20-dynamic-input-discovery.md) | A run that discovered inputs is only served from cache when every discovered input holds the same content it did, and a discovery outside the permitted scope is refused rather than recorded. |
| 21 | [Split one long target across several actions](./21-test-target-sharding.md) | A sharded target's combined outcome equals the unsharded target's outcome, and each shard's cache key differs from every other shard's. |
| 22 | [Let one workspace layer over another](./22-workspace-overlays.md) | The effective target set is a pure function of the ordered layers, and resolving it produces the same graph as resolving the equivalent flattened workspace. |
| 23 | [Work out the fewest filesystem operations that turn one tree into another](./23-sandbox-materialization-planning.md) | Applying the plan to the present layout yields the wanted layout, no operation is applied before the operations it depends on, and no shorter plan achieves the same. |
| 24 | [Detect actions that do not produce the same output twice](./24-reproducibility-auditing.md) | An action is reported as non-reproducible exactly when two runs under identical specs produced different manifests, and an audit never records a non-reproducible action's result in the cache. |
