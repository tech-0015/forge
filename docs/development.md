# Development

## Getting set up

```
cargo build --workspace
cargo test --workspace
```

There are no external dependencies, so `--offline` works from a clean checkout.
If a change would add one, it needs a conversation first: the dependency-free
constraint is what keeps the build reproducible from a bare toolchain and what
keeps `Cargo.lock` reviewable.

## Before sending a change

```
cargo fmt
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

All three must be clean. `cargo fmt` is configured in `rustfmt.toml`: 100
columns, Unix newlines, field-init shorthand, try shorthand.

## Conventions

**One error type.** Every fallible API returns `forge_core::Result`. Pick the
category that describes what happened, not the one that is convenient:

| Category | When |
| --- | --- |
| `invalid_input` | The caller handed over something the API does not accept |
| `not_found` | A name was resolved and nothing was registered under it |
| `conflict` | The request lost a race, or contradicts something already recorded |
| `corrupted` | Durable bytes did not match what was written |
| `exhausted` | A configured budget was reached |
| `unsupported` | Well-formed, but this build does not implement it |
| `internal` | The code believed this state impossible |

Add context with `Error::context` at layer boundaries rather than reformatting
the message: the innermost detail should survive.

**Rejected operations change nothing.** If a method reports an error, the
receiver must be exactly as it was. This is asserted directly in several places
(`a_rejected_action_leaves_the_graph_untouched`) and it is worth asserting in
new code too.

**Bounded things report their bound.** Anything with a capacity exposes it, and
a zero capacity is `invalid_input` rather than a silently useless object.

**Ordered iteration everywhere.** Use `BTreeMap` and `BTreeSet`. A `HashMap` is
acceptable only where iteration order can never reach an output, and in practice
that is nowhere in this workspace yet.

**No clocks.** If a type needs to know the time, it takes it as a `u64` of
microseconds from the caller. `LeaseTable` is the model: a test can advance an
hour without waiting for one, and the same call sequence always produces the
same decisions.

**Explicit tie-breaks.** Where several answers are equally correct, pick one and
document why. Lowest action identifier first, lowest worker number first,
ascending path order.

## Tests

Unit tests live in a `#[cfg(test)] mod tests` at the bottom of the module they
cover. Cross-crate tests live in `crates/forge/tests/`.

Name tests as sentences describing the behaviour, not the function:

```rust
#[test]
fn reading_an_entry_protects_it_from_eviction() { ... }

#[test]
fn a_file_cannot_also_be_a_directory() { ... }
```

Assert through the public API. A test that reaches into a private field is
testing the implementation, and the whole point of the fingerprint methods is
that a behavioural assertion is available instead.

Every module carries a `//!` header explaining *why* it is shaped the way it is,
not what it contains. The type signatures already say what it contains.

## Adding a crate

1. Create `crates/forge-<name>` with a `Cargo.toml` inheriting the workspace
   package fields.
2. Add it to `members` and `workspace.dependencies` in the root manifest.
3. Depend only on crates below yours in the order in
   [architecture.md](architecture.md). If you need something from above, the
   design is wrong.
4. Re-export the public surface from `crates/forge/src/lib.rs`.

## The corpus crate

`forge-corpus` holds generated rule partitions. It is machine-written, reviewed
in bulk, and deliberately kept out of the hand-written crates so that a change
to it never touches reviewable code. Do not edit it by hand.
