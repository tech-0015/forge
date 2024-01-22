//! A set of actions and the dependencies implied by their declarations.

use crate::action::{Action, ActionBuilder};
use crate::cycle::CycleReport;
use crate::order::TopoOrder;
use forge_core::{ActionId, Digest, DigestBuilder, Error, PathKey, Result};
use std::collections::{BTreeMap, BTreeSet};

/// Actions a [`ActionGraph::new`] graph will accept.
pub const DEFAULT_ACTION_LIMIT: usize = 1 << 20;

/// Actions, indexed by the files they produce.
///
/// A path has at most one producer. Registering a second action that writes a
/// path already claimed is a `Conflict`, because a build in which two commands
/// race to write one file has no reproducible answer.
#[derive(Clone, Debug)]
pub struct ActionGraph {
    actions: Vec<Action>,
    producer: BTreeMap<PathKey, ActionId>,
    limit: usize,
}

impl ActionGraph {
    /// An empty graph bounded by [`DEFAULT_ACTION_LIMIT`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            actions: Vec::new(),
            producer: BTreeMap::new(),
            limit: DEFAULT_ACTION_LIMIT,
        }
    }

    /// An empty graph accepting at most `limit` actions.
    ///
    /// Reports `InvalidInput` for a zero limit.
    pub fn with_limit(limit: usize) -> Result<Self> {
        if limit == 0 {
            return Err(Error::invalid_input(
                "a graph limit of zero accepts nothing",
            ));
        }
        Ok(Self {
            actions: Vec::new(),
            producer: BTreeMap::new(),
            limit,
        })
    }

    /// Register `builder` and return the identifier it was given.
    ///
    /// Identifiers are handed out in registration order and are never reused.
    /// Reports `Exhausted` at the limit and `Conflict` when an output is
    /// already claimed; a rejected action changes nothing.
    pub fn add(&mut self, builder: ActionBuilder) -> Result<ActionId> {
        if self.actions.len() >= self.limit {
            return Err(Error::exhausted(format!(
                "the graph holds its limit of {} actions",
                self.limit
            )));
        }
        let id = ActionId::new(self.actions.len() as u32);
        let action = builder.build(id)?;
        for output in action.outputs() {
            if let Some(existing) = self.producer.get(output) {
                return Err(Error::conflict(format!(
                    "{output} is already produced by {existing}"
                )));
            }
        }
        for output in action.outputs() {
            self.producer.insert(output.clone(), id);
        }
        self.actions.push(action);
        Ok(id)
    }

    /// The action `id` names.
    #[must_use]
    pub fn action(&self, id: ActionId) -> Option<&Action> {
        self.actions.get(id.index())
    }

    /// Every action, in identifier order.
    pub fn actions(&self) -> impl Iterator<Item = &Action> {
        self.actions.iter()
    }

    /// How many actions are registered.
    #[must_use]
    pub fn len(&self) -> usize {
        self.actions.len()
    }

    /// Whether no action is registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.actions.is_empty()
    }

    /// The action ceiling.
    #[must_use]
    pub const fn limit(&self) -> usize {
        self.limit
    }

    /// The action that writes `path`, if any action does.
    #[must_use]
    pub fn producer_of(&self, path: &PathKey) -> Option<ActionId> {
        self.producer.get(path).copied()
    }

    /// The actions `id` must run after, ascending and without repeats.
    ///
    /// An input no action produces is a source file and contributes no edge.
    #[must_use]
    pub fn dependencies_of(&self, id: ActionId) -> Vec<ActionId> {
        let Some(action) = self.action(id) else {
            return Vec::new();
        };
        let mut found = BTreeSet::new();
        for input in action.inputs() {
            if let Some(producer) = self.producer_of(input) {
                if producer != id {
                    found.insert(producer);
                }
            }
        }
        found.into_iter().collect()
    }

    /// The actions that read `path`, ascending.
    #[must_use]
    pub fn consumers_of(&self, path: &PathKey) -> Vec<ActionId> {
        self.actions
            .iter()
            .filter(|action| action.reads(path))
            .map(Action::id)
            .collect()
    }

    /// Every declared input that no action produces, ascending.
    ///
    /// These are the files the build expects to find already in the workspace.
    #[must_use]
    pub fn source_inputs(&self) -> Vec<PathKey> {
        let mut sources = BTreeSet::new();
        for action in &self.actions {
            for input in action.inputs() {
                if !self.producer.contains_key(input) {
                    sources.insert(input.clone());
                }
            }
        }
        sources.into_iter().collect()
    }

    /// Every path some action produces, ascending.
    #[must_use]
    pub fn produced_paths(&self) -> Vec<PathKey> {
        self.producer.keys().cloned().collect()
    }

    /// Actions that depend on nothing, ascending.
    #[must_use]
    pub fn roots(&self) -> Vec<ActionId> {
        self.actions
            .iter()
            .map(Action::id)
            .filter(|id| self.dependencies_of(*id).is_empty())
            .collect()
    }

    /// An order in which every action follows its dependencies.
    ///
    /// Reports `Conflict` when the graph has a cycle.
    pub fn topological_order(&self) -> Result<TopoOrder> {
        TopoOrder::of(self)
    }

    /// Whether the graph can be ordered at all.
    #[must_use]
    pub fn detect_cycle(&self) -> CycleReport {
        CycleReport::of(self)
    }

    /// A digest of every action signature, in identifier order.
    ///
    /// Two graphs with the same fingerprint describe the same build.
    #[must_use]
    pub fn fingerprint(&self) -> Digest {
        let mut builder = DigestBuilder::new();
        builder.absorb_u64(self.actions.len() as u64);
        for action in &self.actions {
            builder.absorb_digest(&action.signature());
        }
        builder.finish()
    }
}

impl Default for ActionGraph {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(raw: &str) -> PathKey {
        PathKey::new(raw).unwrap()
    }

    fn compile(graph: &mut ActionGraph, source: &str, object: &str) -> ActionId {
        graph
            .add(
                Action::builder("cc_object")
                    .command(["cc", "-c", source])
                    .input(source)
                    .unwrap()
                    .output(object)
                    .unwrap(),
            )
            .unwrap()
    }

    #[test]
    fn identifiers_are_handed_out_in_registration_order() {
        let mut graph = ActionGraph::new();
        assert_eq!(compile(&mut graph, "a.c", "a.o"), ActionId::new(0));
        assert_eq!(compile(&mut graph, "b.c", "b.o"), ActionId::new(1));
        assert_eq!(graph.len(), 2);
    }

    #[test]
    fn two_actions_may_not_produce_the_same_path() {
        let mut graph = ActionGraph::new();
        compile(&mut graph, "a.c", "out.o");
        let error = graph
            .add(
                Action::builder("cc_object")
                    .command(["cc", "-c", "b.c"])
                    .input("b.c")
                    .unwrap()
                    .output("out.o")
                    .unwrap(),
            )
            .unwrap_err();
        assert_eq!(error.kind(), forge_core::ErrorKind::Conflict);
        assert_eq!(graph.len(), 1);
    }

    #[test]
    fn a_rejected_action_leaves_the_graph_untouched() {
        let mut graph = ActionGraph::new();
        compile(&mut graph, "a.c", "a.o");
        let before = graph.fingerprint();
        let _ = graph.add(Action::builder("broken").command(["x"]));
        assert_eq!(graph.fingerprint(), before);
        assert_eq!(graph.len(), 1);
    }

    #[test]
    fn a_dependency_is_derived_from_a_matching_declaration() {
        let mut graph = ActionGraph::new();
        let object = compile(&mut graph, "a.c", "a.o");
        let link = graph
            .add(
                Action::builder("cc_binary")
                    .command(["cc", "-o", "app", "a.o"])
                    .input("a.o")
                    .unwrap()
                    .output("app")
                    .unwrap(),
            )
            .unwrap();
        assert_eq!(graph.dependencies_of(link), vec![object]);
        assert!(graph.dependencies_of(object).is_empty());
    }

    #[test]
    fn a_source_input_contributes_no_dependency() {
        let mut graph = ActionGraph::new();
        let object = compile(&mut graph, "a.c", "a.o");
        assert!(graph.dependencies_of(object).is_empty());
        assert_eq!(graph.source_inputs(), vec![path("a.c")]);
    }

    #[test]
    fn dependencies_are_ascending_and_free_of_repeats() {
        let mut graph = ActionGraph::new();
        let first = compile(&mut graph, "a.c", "a.o");
        let second = compile(&mut graph, "b.c", "b.o");
        let link = graph
            .add(
                Action::builder("cc_binary")
                    .command(["cc", "-o", "app", "b.o", "a.o"])
                    .input("b.o")
                    .unwrap()
                    .input("a.o")
                    .unwrap()
                    .output("app")
                    .unwrap(),
            )
            .unwrap();
        assert_eq!(graph.dependencies_of(link), vec![first, second]);
    }

    #[test]
    fn consumers_are_found_by_declared_input() {
        let mut graph = ActionGraph::new();
        compile(&mut graph, "shared.h", "a.o");
        let second = graph
            .add(
                Action::builder("cc_object")
                    .command(["cc", "-c", "b.c"])
                    .input("shared.h")
                    .unwrap()
                    .output("b.o")
                    .unwrap(),
            )
            .unwrap();
        assert_eq!(
            graph.consumers_of(&path("shared.h")),
            vec![ActionId::new(0), second]
        );
    }

    #[test]
    fn produced_paths_are_ascending() {
        let mut graph = ActionGraph::new();
        compile(&mut graph, "b.c", "b.o");
        compile(&mut graph, "a.c", "a.o");
        assert_eq!(graph.produced_paths(), vec![path("a.o"), path("b.o")]);
    }

    #[test]
    fn roots_depend_on_nothing() {
        let mut graph = ActionGraph::new();
        let first = compile(&mut graph, "a.c", "a.o");
        graph
            .add(
                Action::builder("cc_binary")
                    .command(["cc", "-o", "app", "a.o"])
                    .input("a.o")
                    .unwrap()
                    .output("app")
                    .unwrap(),
            )
            .unwrap();
        assert_eq!(graph.roots(), vec![first]);
    }

    #[test]
    fn a_zero_limit_is_rejected() {
        assert!(ActionGraph::with_limit(0).is_err());
    }

    #[test]
    fn registering_past_the_limit_is_exhausted() {
        let mut graph = ActionGraph::with_limit(1).unwrap();
        compile(&mut graph, "a.c", "a.o");
        let error = graph
            .add(
                Action::builder("cc_object")
                    .command(["cc", "-c", "b.c"])
                    .input("b.c")
                    .unwrap()
                    .output("b.o")
                    .unwrap(),
            )
            .unwrap_err();
        assert_eq!(error.kind(), forge_core::ErrorKind::Exhausted);
    }

    #[test]
    fn the_fingerprint_follows_the_actions() {
        let mut left = ActionGraph::new();
        compile(&mut left, "a.c", "a.o");
        let mut right = ActionGraph::new();
        compile(&mut right, "a.c", "a.o");
        assert_eq!(left.fingerprint(), right.fingerprint());
        compile(&mut right, "b.c", "b.o");
        assert_ne!(left.fingerprint(), right.fingerprint());
    }

    #[test]
    fn an_empty_graph_has_a_stable_fingerprint() {
        assert_eq!(
            ActionGraph::new().fingerprint(),
            ActionGraph::new().fingerprint()
        );
        assert!(ActionGraph::new().is_empty());
    }
}
