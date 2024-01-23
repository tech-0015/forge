//! Answering whether a graph can be ordered at all.
//!
//! This peels ready actions the same way [`crate::TopoOrder`] does and reports
//! what is left over. Note the shape of that answer: an action survives the
//! peel if it is on a cycle *or* if it merely sits behind one. The report
//! therefore says which actions are blocked, not which actions form the loop,
//! and a caller that wants to show a person the loop itself has more work to do.

use crate::graph::ActionGraph;
use forge_core::ActionId;
use std::collections::BinaryHeap;

/// What is standing in the way of ordering a graph.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CycleReport {
    blocked: Vec<ActionId>,
    total: usize,
}

impl CycleReport {
    /// Examine `graph`.
    #[must_use]
    pub fn of(graph: &ActionGraph) -> Self {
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
        let mut settled = vec![false; total];
        while let Some(std::cmp::Reverse(raw)) = ready.pop() {
            let id = ActionId::new(raw);
            settled[id.index()] = true;
            for dependent in &dependents[id.index()] {
                let count = &mut remaining[dependent.index()];
                *count -= 1;
                if *count == 0 {
                    ready.push(std::cmp::Reverse(dependent.get()));
                }
            }
        }
        let blocked = (0..total)
            .filter(|index| !settled[*index])
            .map(|index| ActionId::new(index as u32))
            .collect();
        Self { blocked, total }
    }

    /// Whether every action can be ordered.
    #[must_use]
    pub fn is_acyclic(&self) -> bool {
        self.blocked.is_empty()
    }

    /// The actions that could not be ordered, ascending.
    ///
    /// This includes actions merely downstream of a cycle, not only the ones
    /// forming it.
    #[must_use]
    pub fn blocked(&self) -> &[ActionId] {
        &self.blocked
    }

    /// How many actions could not be ordered.
    #[must_use]
    pub fn blocked_count(&self) -> usize {
        self.blocked.len()
    }

    /// How many actions were examined.
    #[must_use]
    pub const fn examined(&self) -> usize {
        self.total
    }

    /// Whether `id` could not be ordered.
    #[must_use]
    pub fn blocks(&self, id: ActionId) -> bool {
        self.blocked.binary_search(&id).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::Action;

    fn linked(graph: &mut ActionGraph, input: &str, output: &str) -> ActionId {
        graph
            .add(
                Action::builder("step")
                    .command(["run", output])
                    .input(input)
                    .unwrap()
                    .output(output)
                    .unwrap(),
            )
            .unwrap()
    }

    #[test]
    fn an_empty_graph_is_acyclic() {
        let report = ActionGraph::new().detect_cycle();
        assert!(report.is_acyclic());
        assert_eq!(report.examined(), 0);
        assert_eq!(report.blocked_count(), 0);
    }

    #[test]
    fn a_chain_is_acyclic() {
        let mut graph = ActionGraph::new();
        linked(&mut graph, "src", "a");
        linked(&mut graph, "a", "b");
        linked(&mut graph, "b", "c");
        let report = graph.detect_cycle();
        assert!(report.is_acyclic());
        assert_eq!(report.examined(), 3);
    }

    #[test]
    fn a_two_action_loop_blocks_both() {
        let mut graph = ActionGraph::new();
        linked(&mut graph, "b.out", "a.out");
        linked(&mut graph, "a.out", "b.out");
        let report = graph.detect_cycle();
        assert!(!report.is_acyclic());
        assert_eq!(report.blocked(), &[ActionId::new(0), ActionId::new(1)]);
    }

    #[test]
    fn an_action_behind_a_cycle_is_reported_as_blocked_too() {
        let mut graph = ActionGraph::new();
        linked(&mut graph, "b.out", "a.out");
        linked(&mut graph, "a.out", "b.out");
        let downstream = linked(&mut graph, "a.out", "c.out");
        let report = graph.detect_cycle();
        assert_eq!(report.blocked_count(), 3);
        assert!(report.blocks(downstream));
    }

    #[test]
    fn an_action_beside_a_cycle_is_not_blocked() {
        let mut graph = ActionGraph::new();
        linked(&mut graph, "b.out", "a.out");
        linked(&mut graph, "a.out", "b.out");
        let independent = linked(&mut graph, "src", "d.out");
        let report = graph.detect_cycle();
        assert!(!report.blocks(independent));
        assert_eq!(report.blocked_count(), 2);
    }

    #[test]
    fn the_report_agrees_with_whether_ordering_succeeds() {
        let mut graph = ActionGraph::new();
        linked(&mut graph, "src", "a");
        assert_eq!(
            graph.detect_cycle().is_acyclic(),
            graph.topological_order().is_ok()
        );
        linked(&mut graph, "z.out", "y.out");
        linked(&mut graph, "y.out", "z.out");
        assert_eq!(
            graph.detect_cycle().is_acyclic(),
            graph.topological_order().is_ok()
        );
    }
}
