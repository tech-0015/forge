//! Forge: a hermetic build orchestrator.
//!
//! This crate is the seam every consumer should use. It re-exports the pieces
//! each subsystem crate owns and adds the one function that puts them in a
//! line: parse the build files, resolve the targets into actions, run them, and
//! report what happened.
//!
//! ```
//! let summary = forge::build(&[("app", "target \"bin\" { rule = \"cc\" srcs = [\"main.c\"] }")])
//!     .unwrap();
//! assert!(summary.is_success());
//! assert_eq!(summary.executed(), 1);
//! ```

pub use forge_cache::{ActionCache, CacheEntry, CacheKey, CacheKeyBuilder, CacheStats};
pub use forge_cas::{CasStore, Chunk, ChunkPlan, Chunker, Manifest, ManifestEntry, RootSet};
pub use forge_core::{
    ActionId, Arena, BitSet, Digest, DigestBuilder, Error, ErrorKind, Handle, Interner, PathKey,
    Result, StableHasher, Symbol, TargetId, ToolVersion, WorkerId,
};
pub use forge_exec::{BuildRunner, Lease, LeaseTable, RunOutcome, WorkerPool, WorkerState};
pub use forge_graph::{Action, ActionBuilder, ActionGraph, CycleReport, TopoOrder};
pub use forge_plan::{parse, resolve, Attribute, Plan, Resolution, TargetBlock, TargetName, Value};
pub use forge_report::{BuildEvent, BuildSummary, Diagnostic, Severity};

/// Parse, resolve and run every build file in `sources`.
///
/// Each entry is a package name and the text of that package's build file.
/// Every action is treated as succeeding, which is what makes this useful as a
/// dry run: it answers what would be built and in what order without needing an
/// executor. Reports whatever parsing or resolution reports.
pub fn build(sources: &[(&str, &str)]) -> Result<BuildSummary> {
    let resolution = plan(sources)?;
    let mut runner = BuildRunner::new(resolution.graph())?;
    let outcome = runner.run_all()?;

    let mut summary = BuildSummary::new();
    for action in outcome.completed() {
        summary.record(BuildEvent::Started { action: *action });
        summary.record(BuildEvent::Finished { action: *action });
    }
    for action in outcome.skipped() {
        summary.record(BuildEvent::Skipped { action: *action });
    }
    Ok(summary)
}

/// Parse and resolve every build file in `sources` without running anything.
pub fn plan(sources: &[(&str, &str)]) -> Result<Resolution> {
    let plans = sources
        .iter()
        .map(|(package, text)| parse(package, text))
        .collect::<Result<Vec<Plan>>>()?;
    resolve(&plans)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_target_builds() {
        let summary = build(&[(
            "app",
            "target \"bin\" { rule = \"cc\" srcs = [\"main.c\"] }",
        )])
        .unwrap();
        assert!(summary.is_success());
        assert_eq!(summary.executed(), 1);
    }

    #[test]
    fn an_empty_workspace_builds_nothing() {
        let summary = build(&[]).unwrap();
        assert!(summary.is_success());
        assert_eq!(summary.executed(), 0);
    }

    #[test]
    fn a_dependency_builds_before_its_dependent() {
        let resolution = plan(&[
            (
                "lib",
                "target \"util\" { rule = \"cc_library\" srcs = [\"util.c\"] }",
            ),
            (
                "app",
                "target \"bin\" { rule = \"cc_binary\" deps = [\"//lib:util\"] }",
            ),
        ])
        .unwrap();
        let library = resolution
            .action_of(&"//lib:util".parse().unwrap())
            .unwrap();
        let binary = resolution.action_of(&"//app:bin".parse().unwrap()).unwrap();
        let order = resolution.graph().topological_order().unwrap();
        assert!(order.position_of(library) < order.position_of(binary));
    }

    #[test]
    fn a_parse_error_stops_the_build() {
        assert!(build(&[("app", "target bin { }")]).is_err());
    }

    #[test]
    fn a_missing_dependency_stops_the_build() {
        let error = build(&[(
            "app",
            "target \"bin\" { rule = \"cc\" deps = [\"//lib:gone\"] }",
        )])
        .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::NotFound);
    }

    #[test]
    fn building_twice_reports_the_same_thing() {
        let sources = [(
            "app",
            "target \"bin\" { rule = \"cc\" srcs = [\"main.c\"] }",
        )];
        assert_eq!(
            build(&sources).unwrap().fingerprint(),
            build(&sources).unwrap().fingerprint()
        );
    }
}
