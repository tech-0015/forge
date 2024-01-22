//! Putting the actions in an order that respects their dependencies.
//!
//! Kahn's algorithm, with one deliberate choice: when several actions are ready
//! at once the lowest identifier goes first. Any order that respects the
//! dependencies is correct, but a build that reports its plan should report the
//! same plan twice, so the tie-break is fixed rather than left to whatever the
//! collection happens to yield.

use crate::graph::ActionGraph;
use forge_core::{ActionId, Error, Result};
use std::collections::BinaryHeap;

/// An order in which every action follows the actions it depends on.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TopoOrder {
    sequence: Vec<ActionId>,
}

impl TopoOrder {
    /// Order `graph`.
    ///
    /// Reports `Conflict` when a cycle makes an order impossible.
    pub fn of(graph: &ActionGraph) -> Result<Self> {
        let total = graph.len();
        let mut remaining: Vec<usize> = (0..total)
            .map(|index| graph.dependencies_of(ActionId::new(index as u32)).len())
            .collect();

        let mut dependents: Vec<Vec<ActionId>> = vec![Vec::new(); total];
        for index in 0..total {
            let id = ActionId::new(index as u32);
            for dependency in graph.dependencies_of(id) {
                dependents[dependency.index()].push(id);
            }
        }

        let mut ready: BinaryHeap<std::cmp::Reverse<u32>> = remaining
            .iter()
            .enumerate()
            .filter(|(_, count)| **count == 0)
            .map(|(index, _)| std::cmp::Reverse(index as u32))
            .collect();

        let mut sequence = Vec::with_capacity(total);
        while let Some(std::cmp::Reverse(raw)) = ready.pop() {
            let id = ActionId::new(raw);
            sequence.push(id);
            for dependent in &dependents[id.index()] {
                let count = &mut remaining[dependent.index()];
                *count -= 1;
                if *count == 0 {
                    ready.push(std::cmp::Reverse(dependent.get()));
                }
            }
        }

        if sequence.len() != total {
            return Err(Error::conflict(format!(
                "{} of {total} actions are on or behind a dependency cycle",
                total - sequence.len()
            )));
        }
        Ok(Self { sequence })
    }

    /// The actions, in order.
    #[must_use]
    pub fn as_slice(&self) -> &[ActionId] {
        &self.sequence
    }

    /// How many actions are ordered.
    #[must_use]
    pub fn len(&self) -> usize {
        self.sequence.len()
    }

    /// Whether nothing is ordered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sequence.is_empty()
    }

    /// Where `id` sits in the order.
    #[must_use]
    pub fn position_of(&self, id: ActionId) -> Option<usize> {
        self.sequence.iter().position(|other| *other == id)
    }

    /// The actions in order.
    pub fn iter(&self) -> impl Iterator<Item = ActionId> + '_ {
        self.sequence.iter().copied()
    }
}

impl IntoIterator for TopoOrder {
    type Item = ActionId;
    type IntoIter = std::vec::IntoIter<ActionId>;

    fn into_iter(self) -> Self::IntoIter {
        self.sequence.into_iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::Action;

    fn object(graph: &mut ActionGraph, source: &str, out: &str) -> ActionId {
        graph
            .add(
                Action::builder("cc_object")
                    .command(["cc", "-c", source])
                    .input(source)
                    .unwrap()
                    .output(out)
                    .unwrap(),
            )
            .unwrap()
    }

    fn link(graph: &mut ActionGraph, inputs: &[&str], out: &str) -> ActionId {
        let mut builder = Action::builder("cc_binary").command(["cc", "-o", out]);
        for input in inputs {
            builder = builder.input(input).unwrap();
        }
        graph.add(builder.output(out).unwrap()).unwrap()
    }

    #[test]
    fn an_empty_graph_orders_to_nothing() {
        let order = ActionGraph::new().topological_order().unwrap();
        assert!(order.is_empty());
        assert_eq!(order.len(), 0);
    }

    #[test]
    fn a_dependency_precedes_its_dependent() {
        let mut graph = ActionGraph::new();
        let compile = object(&mut graph, "a.c", "a.o");
        let binary = link(&mut graph, &["a.o"], "app");
        let order = graph.topological_order().unwrap();
        assert!(order.position_of(compile) < order.position_of(binary));
    }

    #[test]
    fn every_action_appears_exactly_once() {
        let mut graph = ActionGraph::new();
        object(&mut graph, "a.c", "a.o");
        object(&mut graph, "b.c", "b.o");
        link(&mut graph, &["a.o", "b.o"], "app");
        let order = graph.topological_order().unwrap();
        let mut seen: Vec<u32> = order.iter().map(ActionId::get).collect();
        seen.sort_unstable();
        assert_eq!(seen, vec![0, 1, 2]);
    }

    #[test]
    fn ready_actions_go_in_ascending_identifier_order() {
        let mut graph = ActionGraph::new();
        object(&mut graph, "c.c", "c.o");
        object(&mut graph, "a.c", "a.o");
        object(&mut graph, "b.c", "b.o");
        let order = graph.topological_order().unwrap();
        assert_eq!(
            order.as_slice(),
            &[ActionId::new(0), ActionId::new(1), ActionId::new(2)]
        );
    }

    #[test]
    fn ordering_the_same_graph_twice_gives_the_same_order() {
        let mut graph = ActionGraph::new();
        object(&mut graph, "a.c", "a.o");
        object(&mut graph, "b.c", "b.o");
        link(&mut graph, &["a.o", "b.o"], "app");
        assert_eq!(
            graph.topological_order().unwrap(),
            graph.topological_order().unwrap()
        );
    }

    #[test]
    fn a_deep_chain_orders_end_to_end() {
        let mut graph = ActionGraph::new();
        object(&mut graph, "src.c", "step0");
        for step in 0..5 {
            link(
                &mut graph,
                &[&format!("step{step}")],
                &format!("step{}", step + 1),
            );
        }
        let order = graph.topological_order().unwrap();
        assert_eq!(order.len(), 6);
        let positions: Vec<usize> = (0..6)
            .map(|index| order.position_of(ActionId::new(index)).unwrap())
            .collect();
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn a_cycle_makes_ordering_impossible() {
        let mut graph = ActionGraph::new();
        graph
            .add(
                Action::builder("loop")
                    .command(["a"])
                    .input("b.out")
                    .unwrap()
                    .output("a.out")
                    .unwrap(),
            )
            .unwrap();
        graph
            .add(
                Action::builder("loop")
                    .command(["b"])
                    .input("a.out")
                    .unwrap()
                    .output("b.out")
                    .unwrap(),
            )
            .unwrap();
        let error = graph.topological_order().unwrap_err();
        assert_eq!(error.kind(), forge_core::ErrorKind::Conflict);
    }

    #[test]
    fn an_unrelated_action_still_orders_around_a_cycle_free_graph() {
        let mut graph = ActionGraph::new();
        object(&mut graph, "a.c", "a.o");
        object(&mut graph, "lonely.c", "lonely.o");
        link(&mut graph, &["a.o"], "app");
        let order = graph.topological_order().unwrap();
        assert_eq!(order.len(), 3);
    }
}
