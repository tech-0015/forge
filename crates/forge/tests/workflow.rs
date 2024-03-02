//! End-to-end checks that the subsystems compose.
//!
//! Each subsystem has its own unit tests; these exist to catch the seams —
//! a plan resolving into a graph the runner can drive, a sandbox spec keying
//! into a cache entry that comes back out.

use forge::{
    ActionCache, BuildRunner, CacheEntry, CacheKeyBuilder, CasStore, Chunker, Digest, Manifest,
    ManifestEntry, PathKey, RootSet,
};

const LIBRARY: &str = r#"
target "util" {
    rule = "cc_library"
    srcs = ["util.c", "util.h"]
}
"#;

const APPLICATION: &str = r#"
target "bin" {
    rule = "cc_binary"
    srcs = ["main.c"]
    deps = ["//lib:util"]
    args = ["-O2"]
}
"#;

fn path(raw: &str) -> PathKey {
    PathKey::new(raw).unwrap()
}

#[test]
fn a_two_package_workspace_resolves_runs_and_reports() {
    let summary = forge::build(&[("lib", LIBRARY), ("app", APPLICATION)]).unwrap();
    assert!(summary.is_success());
    assert_eq!(summary.executed(), 2);
    assert_eq!(summary.cache_hits(), 0);
}

#[test]
fn the_resolved_graph_orders_a_dependency_before_its_dependent() {
    let resolution = forge::plan(&[("lib", LIBRARY), ("app", APPLICATION)]).unwrap();
    let library = resolution
        .action_of(&"//lib:util".parse().unwrap())
        .unwrap();
    let binary = resolution.action_of(&"//app:bin".parse().unwrap()).unwrap();

    let order = resolution.graph().topological_order().unwrap();
    assert!(order.position_of(library) < order.position_of(binary));
    assert!(resolution.graph().detect_cycle().is_acyclic());
}

#[test]
fn a_resolved_graph_drives_the_runner_to_completion() {
    let resolution = forge::plan(&[("lib", LIBRARY), ("app", APPLICATION)]).unwrap();
    let mut runner = BuildRunner::new(resolution.graph()).unwrap();
    let outcome = runner.run_all().unwrap();
    assert!(outcome.is_complete());
    assert_eq!(outcome.completed_count(), 2);
    assert!(runner.is_settled());
}

#[test]
fn the_same_workspace_replays_identically() {
    let sources = [("lib", LIBRARY), ("app", APPLICATION)];
    let first = forge::plan(&sources).unwrap();
    let second = forge::plan(&sources).unwrap();
    assert_eq!(first.fingerprint(), second.fingerprint());
    assert_eq!(
        forge::build(&sources).unwrap().fingerprint(),
        forge::build(&sources).unwrap().fingerprint()
    );
}

#[test]
fn the_order_packages_arrive_in_does_not_change_the_plan() {
    let forward = forge::plan(&[("lib", LIBRARY), ("app", APPLICATION)]).unwrap();
    let backward = forge::plan(&[("app", APPLICATION), ("lib", LIBRARY)]).unwrap();
    assert_eq!(forward.fingerprint(), backward.fingerprint());
}

#[test]
fn editing_a_source_changes_the_plan_fingerprint() {
    let before =
        forge::plan(&[("app", "target \"bin\" { rule = \"cc\" srcs = [\"a.c\"] }")]).unwrap();
    let after =
        forge::plan(&[("app", "target \"bin\" { rule = \"cc\" srcs = [\"b.c\"] }")]).unwrap();
    assert_ne!(before.fingerprint(), after.fingerprint());
}

#[test]
fn an_action_keys_into_the_cache_and_comes_back_out() {
    let resolution = forge::plan(&[(
        "app",
        "target \"bin\" { rule = \"cc\" srcs = [\"main.c\"] }",
    )])
    .unwrap();
    let id = resolution.action_of(&"//app:bin".parse().unwrap()).unwrap();
    let action = resolution.graph().action(id).unwrap();

    let mut contents = std::collections::BTreeMap::new();
    contents.insert(
        path("app/main.c"),
        Digest::of(b"int main(void) { return 0; }"),
    );
    let key = CacheKeyBuilder::for_action(action, &contents)
        .unwrap()
        .build()
        .unwrap();

    let mut outputs = Manifest::new();
    outputs
        .insert(
            path("forge-out/app/bin"),
            ManifestEntry::new(Digest::of(b"elf"), 3).executable(),
        )
        .unwrap();

    let mut cache = ActionCache::new();
    assert!(cache.get(&key).is_none());
    cache.insert(key, CacheEntry::success(outputs.clone()));
    let hit = cache.get(&key).unwrap();
    assert!(hit.is_success());
    assert_eq!(hit.outputs(), &outputs);
    assert_eq!(cache.stats().hits(), 1);
    assert_eq!(cache.stats().misses(), 1);
}

#[test]
fn editing_an_input_misses_a_cache_keyed_on_the_old_content() {
    let resolution = forge::plan(&[(
        "app",
        "target \"bin\" { rule = \"cc\" srcs = [\"main.c\"] }",
    )])
    .unwrap();
    let id = resolution.action_of(&"//app:bin".parse().unwrap()).unwrap();
    let action = resolution.graph().action(id).unwrap();

    let mut contents = std::collections::BTreeMap::new();
    contents.insert(path("app/main.c"), Digest::of(b"original"));
    let before = CacheKeyBuilder::for_action(action, &contents)
        .unwrap()
        .build()
        .unwrap();

    contents.insert(path("app/main.c"), Digest::of(b"edited"));
    let after = CacheKeyBuilder::for_action(action, &contents)
        .unwrap()
        .build()
        .unwrap();

    let mut cache = ActionCache::new();
    cache.insert(before, CacheEntry::success(Manifest::new()));
    assert!(cache.get(&after).is_none());
}

#[test]
fn outputs_round_trip_through_the_content_store() {
    let mut store = CasStore::new();
    let content = b"the linked binary";
    let digest = store.put(content).unwrap();

    let mut manifest = Manifest::new();
    manifest
        .insert(
            path("forge-out/app/bin"),
            ManifestEntry::new(digest, content.len() as u64),
        )
        .unwrap();

    let recorded = manifest.get(&path("forge-out/app/bin")).unwrap();
    assert_eq!(store.get(&recorded.digest()), Some(&content[..]));
    assert!(store.verify().is_ok());
}

#[test]
fn a_pinned_root_names_the_manifest_a_build_produced() {
    let mut manifest = Manifest::new();
    manifest
        .insert(
            path("forge-out/app/bin"),
            ManifestEntry::new(Digest::of(b"elf"), 3),
        )
        .unwrap();

    let mut roots = RootSet::new();
    roots.pin("//app:bin", manifest.digest()).unwrap();
    assert_eq!(roots.get("//app:bin"), Some(manifest.digest()));
    assert_eq!(roots.pinned_manifests(), vec![manifest.digest()]);
}

#[test]
fn chunking_a_large_output_dedupes_repeated_content() {
    let chunker = Chunker::new(16, 64, 256).unwrap();
    let block: Vec<u8> = (0..2048).map(|index| (index * 17 % 251) as u8).collect();
    let doubled: Vec<u8> = block.iter().chain(block.iter()).copied().collect();

    let plan = chunker.split(&doubled);
    assert_eq!(plan.total_bytes(), doubled.len() as u64);
    assert!(plan.distinct_bytes() < plan.total_bytes());

    let mut store = CasStore::new();
    for chunk in plan.chunks() {
        let slice = &doubled[chunk.offset() as usize..chunk.end() as usize];
        assert_eq!(store.put(slice).unwrap(), chunk.digest());
    }
    assert_eq!(store.len(), plan.distinct_digests().len());
}

#[test]
fn a_dependency_cycle_between_packages_is_refused_before_anything_runs() {
    let resolution = forge::plan(&[
        ("a", "target \"t\" { rule = \"r\" deps = [\"//b:t\"] }"),
        ("b", "target \"t\" { rule = \"r\" deps = [\"//a:t\"] }"),
    ])
    .unwrap();
    assert!(!resolution.graph().detect_cycle().is_acyclic());
    assert!(BuildRunner::new(resolution.graph()).is_err());
}
