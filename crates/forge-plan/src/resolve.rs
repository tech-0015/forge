//! Turning declared targets into actions.
//!
//! Resolution is where names stop being text. Every target becomes exactly one
//! action; its `srcs` become inputs relative to the declaring package, and each
//! entry in `deps` contributes the output of the target it names. A dependency
//! on something nobody declared is where a build should fail, and it fails
//! here rather than halfway through running.

use crate::parser::Plan;
use crate::target::TargetName;
use forge_core::{ActionId, Digest, DigestBuilder, Error, PathKey, Result};
use forge_graph::{Action, ActionGraph};
use std::collections::BTreeMap;

/// The directory every produced file lands under.
pub const OUTPUT_ROOT: &str = "forge-out";

/// The actions a set of build files resolved to.
#[derive(Clone, Debug)]
pub struct Resolution {
    graph: ActionGraph,
    actions: BTreeMap<TargetName, ActionId>,
    outputs: BTreeMap<TargetName, PathKey>,
}

impl Resolution {
    /// The resolved action graph.
    #[must_use]
    pub const fn graph(&self) -> &ActionGraph {
        &self.graph
    }

    /// The action `target` resolved to.
    #[must_use]
    pub fn action_of(&self, target: &TargetName) -> Option<ActionId> {
        self.actions.get(target).copied()
    }

    /// The file `target` produces.
    #[must_use]
    pub fn output_of(&self, target: &TargetName) -> Option<&PathKey> {
        self.outputs.get(target)
    }

    /// Every resolved target, ascending.
    pub fn targets(&self) -> impl Iterator<Item = &TargetName> {
        self.actions.keys()
    }

    /// How many targets resolved.
    #[must_use]
    pub fn len(&self) -> usize {
        self.actions.len()
    }

    /// Whether nothing resolved.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.actions.is_empty()
    }

    /// Whether `target` resolved.
    #[must_use]
    pub fn contains(&self, target: &TargetName) -> bool {
        self.actions.contains_key(target)
    }

    /// A digest of the resolved graph and the target-to-action mapping.
    #[must_use]
    pub fn fingerprint(&self) -> Digest {
        let mut builder = DigestBuilder::new();
        builder.absorb_digest(&self.graph.fingerprint());
        builder.absorb_u64(self.actions.len() as u64);
        for (target, action) in &self.actions {
            builder.absorb_str(&target.to_string());
            builder.absorb_u64(u64::from(action.get()));
        }
        builder.finish()
    }
}

/// The path a target's output lands at.
///
/// This is a pure function of the name, so a caller can predict where a build
/// will put something without resolving anything.
pub fn output_path(target: &TargetName) -> Result<PathKey> {
    if target.is_root_package() {
        PathKey::new(&format!("{OUTPUT_ROOT}/{}", target.name()))
    } else {
        PathKey::new(&format!(
            "{OUTPUT_ROOT}/{}/{}",
            target.package(),
            target.name()
        ))
    }
}

/// Resolve every target declared across `plans`.
///
/// Reports `Conflict` when two files declare the same fully-qualified target,
/// `InvalidInput` for a block with no `rule`, and `NotFound` for a dependency
/// nobody declares. Nothing is resolved unless everything resolves.
pub fn resolve(plans: &[Plan]) -> Result<Resolution> {
    let mut declared: BTreeMap<TargetName, &crate::ast::TargetBlock> = BTreeMap::new();
    for plan in plans {
        for block in plan.blocks() {
            let target = TargetName::new(plan.package(), block.name())?;
            if declared.contains_key(&target) {
                return Err(Error::conflict(format!(
                    "{target} is declared in more than one build file"
                )));
            }
            declared.insert(target, block);
        }
    }

    let mut outputs = BTreeMap::new();
    for target in declared.keys() {
        outputs.insert(target.clone(), output_path(target)?);
    }

    let mut graph = ActionGraph::new();
    let mut actions = BTreeMap::new();
    for (target, block) in &declared {
        let rule = block
            .attribute("rule")
            .and_then(|value| value.as_str())
            .ok_or_else(|| {
                Error::invalid_input(format!(
                    "line {}: {target} sets no 'rule' attribute",
                    block.line()
                ))
            })?;
        if rule.is_empty() {
            return Err(Error::invalid_input(format!(
                "line {}: {target} has an empty 'rule'",
                block.line()
            )));
        }

        let output = &outputs[target];
        let mut builder = Action::builder(rule);
        let mut command = vec![
            rule.to_owned(),
            "--out".to_owned(),
            output.as_str().to_owned(),
        ];

        for source in block.list("srcs") {
            let path = if target.is_root_package() {
                PathKey::new(&source)?
            } else {
                PathKey::new(&format!("{}/{source}", target.package()))?
            };
            command.push(path.as_str().to_owned());
            builder = builder.input(path.as_str())?;
        }

        for dependency in block.list("deps") {
            let name: TargetName = dependency.parse()?;
            let produced = outputs.get(&name).ok_or_else(|| {
                Error::not_found(format!("{target} depends on {name}, which is not declared"))
            })?;
            command.push(produced.as_str().to_owned());
            builder = builder.input(produced.as_str())?;
        }

        for argument in block.list("args") {
            command.push(argument);
        }

        let id = graph.add(builder.command(command).output(output.as_str())?)?;
        actions.insert(target.clone(), id);
    }

    Ok(Resolution {
        graph,
        actions,
        outputs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse;

    fn plan(package: &str, source: &str) -> Plan {
        parse(package, source).unwrap()
    }

    fn name(text: &str) -> TargetName {
        text.parse().unwrap()
    }

    #[test]
    fn a_single_target_resolves_to_one_action() {
        let plans = vec![plan(
            "app",
            "target \"bin\" { rule = \"cc_binary\" srcs = [\"main.c\"] }",
        )];
        let resolved = resolve(&plans).unwrap();
        assert_eq!(resolved.len(), 1);
        assert!(resolved.contains(&name("//app:bin")));
        assert_eq!(resolved.graph().len(), 1);
    }

    #[test]
    fn an_empty_plan_resolves_to_nothing() {
        let resolved = resolve(&[]).unwrap();
        assert!(resolved.is_empty());
        assert!(resolved.graph().is_empty());
    }

    #[test]
    fn sources_are_relative_to_the_declaring_package() {
        let plans = vec![plan(
            "lib/util",
            "target \"s\" { rule = \"r\" srcs = [\"a.c\"] }",
        )];
        let resolved = resolve(&plans).unwrap();
        let action = resolved
            .graph()
            .action(resolved.action_of(&name("//lib/util:s")).unwrap())
            .unwrap();
        let inputs: Vec<&str> = action.inputs().map(PathKey::as_str).collect();
        assert_eq!(inputs, vec!["lib/util/a.c"]);
    }

    #[test]
    fn a_root_package_target_takes_its_sources_verbatim() {
        let plans = vec![plan("", "target \"s\" { rule = \"r\" srcs = [\"a.c\"] }")];
        let resolved = resolve(&plans).unwrap();
        let action = resolved
            .graph()
            .action(resolved.action_of(&name("//:s")).unwrap())
            .unwrap();
        let inputs: Vec<&str> = action.inputs().map(PathKey::as_str).collect();
        assert_eq!(inputs, vec!["a.c"]);
    }

    #[test]
    fn the_output_path_is_predictable_from_the_name() {
        assert_eq!(
            output_path(&name("//app:bin")).unwrap().as_str(),
            "forge-out/app/bin"
        );
        assert_eq!(
            output_path(&name("//:root")).unwrap().as_str(),
            "forge-out/root"
        );
    }

    #[test]
    fn a_dependency_becomes_an_input_and_an_edge() {
        let plans = vec![
            plan("lib", "target \"util\" { rule = \"cc_library\" srcs = [\"util.c\"] }"),
            plan(
                "app",
                "target \"bin\" { rule = \"cc_binary\" srcs = [\"main.c\"] deps = [\"//lib:util\"] }",
            ),
        ];
        let resolved = resolve(&plans).unwrap();
        let library = resolved.action_of(&name("//lib:util")).unwrap();
        let binary = resolved.action_of(&name("//app:bin")).unwrap();
        assert_eq!(resolved.graph().dependencies_of(binary), vec![library]);
        assert!(resolved.graph().topological_order().is_ok());
    }

    #[test]
    fn a_dependency_on_an_undeclared_target_is_not_found() {
        let plans = vec![plan(
            "app",
            "target \"bin\" { rule = \"r\" deps = [\"//lib:missing\"] }",
        )];
        let error = resolve(&plans).unwrap_err();
        assert_eq!(error.kind(), forge_core::ErrorKind::NotFound);
    }

    #[test]
    fn a_block_without_a_rule_is_rejected() {
        let plans = vec![plan("app", "target \"bin\" { srcs = [\"main.c\"] }")];
        let error = resolve(&plans).unwrap_err();
        assert_eq!(error.kind(), forge_core::ErrorKind::InvalidInput);
    }

    #[test]
    fn an_empty_rule_is_rejected() {
        let plans = vec![plan("app", "target \"bin\" { rule = \"\" }")];
        assert!(resolve(&plans).is_err());
    }

    #[test]
    fn the_same_target_in_two_files_is_a_conflict() {
        let plans = vec![
            plan("app", "target \"bin\" { rule = \"r\" }"),
            plan("app", "target \"bin\" { rule = \"r\" }"),
        ];
        let error = resolve(&plans).unwrap_err();
        assert_eq!(error.kind(), forge_core::ErrorKind::Conflict);
    }

    #[test]
    fn the_same_name_in_two_packages_is_fine() {
        let plans = vec![
            plan("app", "target \"bin\" { rule = \"r\" }"),
            plan("tool", "target \"bin\" { rule = \"r\" }"),
        ];
        assert_eq!(resolve(&plans).unwrap().len(), 2);
    }

    #[test]
    fn extra_arguments_land_at_the_end_of_the_command() {
        let plans = vec![plan(
            "app",
            "target \"bin\" { rule = \"cc\" srcs = [\"main.c\"] args = [\"-O2\"] }",
        )];
        let resolved = resolve(&plans).unwrap();
        let action = resolved
            .graph()
            .action(resolved.action_of(&name("//app:bin")).unwrap())
            .unwrap();
        assert_eq!(action.command().last().map(String::as_str), Some("-O2"));
    }

    #[test]
    fn targets_are_listed_ascending_whatever_order_they_were_written() {
        let plans = vec![plan(
            "app",
            "target \"z\" { rule = \"r\" }\ntarget \"a\" { rule = \"r\" }",
        )];
        let resolved = resolve(&plans).unwrap();
        let listed: Vec<String> = resolved.targets().map(TargetName::to_string).collect();
        assert_eq!(listed, vec!["//app:a", "//app:z"]);
    }

    #[test]
    fn resolving_the_same_plans_twice_gives_the_same_fingerprint() {
        let source = "target \"bin\" { rule = \"r\" srcs = [\"main.c\"] }";
        let left = resolve(&[plan("app", source)]).unwrap();
        let right = resolve(&[plan("app", source)]).unwrap();
        assert_eq!(left.fingerprint(), right.fingerprint());
    }

    #[test]
    fn the_order_the_files_arrive_in_does_not_change_the_fingerprint() {
        let library = "target \"util\" { rule = \"cc_library\" srcs = [\"util.c\"] }";
        let binary = "target \"bin\" { rule = \"cc_binary\" deps = [\"//lib:util\"] }";
        let forward = resolve(&[plan("lib", library), plan("app", binary)]).unwrap();
        let backward = resolve(&[plan("app", binary), plan("lib", library)]).unwrap();
        assert_eq!(forward.fingerprint(), backward.fingerprint());
    }

    #[test]
    fn two_targets_writing_one_path_cannot_happen_by_construction() {
        let plans = vec![plan(
            "app",
            "target \"a\" { rule = \"r\" }\ntarget \"b\" { rule = \"r\" }",
        )];
        let resolved = resolve(&plans).unwrap();
        assert_eq!(resolved.graph().produced_paths().len(), 2);
    }

    #[test]
    fn a_dependency_cycle_between_targets_is_visible_in_the_graph() {
        let plans = vec![
            plan("a", "target \"t\" { rule = \"r\" deps = [\"//b:t\"] }"),
            plan("b", "target \"t\" { rule = \"r\" deps = [\"//a:t\"] }"),
        ];
        let resolved = resolve(&plans).unwrap();
        assert!(!resolved.graph().detect_cycle().is_acyclic());
        assert!(resolved.graph().topological_order().is_err());
    }
}
