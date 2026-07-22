# Forge

A hermetic build orchestrator. Forge takes a description of what to build,
works out the actions that implies, and runs them — reusing anything it has
already produced for the same inputs.

The point of the whole thing is reproducibility. Two runs of the same build on
the same inputs must produce the same outputs, in the same order, with the same
report. That constraint is what most of the design is about: no clocks, no
ambient environment, no iteration over unordered collections, and no
dependencies outside the standard library.

## Layout

| Crate | What it owns |
| --- | --- |
| `forge-core` | Identifiers, content digests, interning, paths, the error type |
| `forge-graph` | Actions, the dependencies implied by their declarations, ordering |
| `forge-cas` | Content-addressed blobs, content-defined chunking, output manifests |
| `forge-sandbox` | What an action may see: staged inputs, layout rules, the environment |
| `forge-plan` | The build description language, target names, resolution into actions |
| `forge-exec` | Worker leases, the ready set, driving a graph to completion |
| `forge-cache` | Action cache keys and the bounded store of past results |
| `forge-report` | Build events, diagnostics, the summary a caller reads |
| `forge` | The facade: everything re-exported plus the end-to-end entry point |
| `forge-cli` | The `forge` command |
| `forge-corpus` | Generated rule partitions, kept out of the hand-written crates |

## Using it

```rust
let summary = forge::build(&[
    ("lib", r#"target "util" { rule = "cc_library" srcs = ["util.c"] }"#),
    ("app", r#"target "bin" { rule = "cc_binary" deps = ["//lib:util"] }"#),
])?;
assert!(summary.is_success());
```

From the command line:

```
forge plan  --package app --source 'target "bin" { rule = "cc" }'
forge order --package app --source 'target "bin" { rule = "cc" }'
forge build --package app --source 'target "bin" { rule = "cc" }'
```

## The build language

A build file is a list of target blocks. There are no variables, no includes and
no expressions, because each of those is a way for two evaluations of one file
to disagree.

```
# lib/BUILD
target "util" {
    rule = "cc_library"
    srcs = ["util.c", "util.h"]
}

target "strings" {
    rule = "cc_library"
    srcs = ["strings.c"]
    deps = ["//lib:util"]
    args = ["-O2"]
}
```

`srcs` are relative to the declaring package. `deps` name other targets as
`//package:name`. Every target produces one file, at a path derived from its
name, so where a build puts something is predictable without resolving anything.

## Building

```
cargo build --workspace
cargo test --workspace
cargo fmt --check
cargo clippy --workspace -- -D warnings
```

There are no external dependencies. `cargo build --offline` works from a clean
checkout.

## Documentation

- [Architecture](docs/architecture.md) — how the crates fit together
- [Build language](docs/build-language.md) — the grammar and what each attribute means
- [Action graph](docs/action-graph.md) — how dependencies are derived and ordered
- [Caching](docs/caching.md) — what a cache key covers and why
- [Sandboxing](docs/sandboxing.md) — the hermeticity rules
- [Development](docs/development.md) — conventions for working on Forge
- [Operations](docs/operations.md) — running Forge as a service
- [Challenge backlog](docs/challenges/README.md) — substantial changes we have specified but not built

## Licence

Apache-2.0.
