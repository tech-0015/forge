//! Driving a graph from nothing built to everything built.
//!
//! The runner owns one piece of state per action and answers a single question
//! well: given what has finished, what may start now. It does not run commands,
//! so a caller can drive it from a real executor, from a cache, or from a test
//! that simply declares things finished.
//!
//! A failure is not the end of the build. Actions that do not depend on the
//! failed one keep going, and only what sits behind it is given up on — which
//! is what lets one broken target still report every other error in the tree.

use forge_core::{ActionId, Error, Result};
use forge_graph::ActionGraph;

/// Where one action has got to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Progress {
    Pending,
    Running,
    Done,
    Failed,
    Skipped,
}

/// What a whole run came to.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RunOutcome {
    completed: Vec<ActionId>,
    failed: Vec<ActionId>,
    skipped: Vec<ActionId>,
}

impl RunOutcome {
    /// The actions that finished, in the order they finished.
    #[must_use]
    pub fn completed(&self) -> &[ActionId] {
        &self.completed
    }

    /// The actions that failed, ascending.
    #[must_use]
    pub fn failed(&self) -> &[ActionId] {
        &self.failed
    }

    /// The actions never attempted because something they needed failed.
    #[must_use]
    pub fn skipped(&self) -> &[ActionId] {
        &self.skipped
    }

    /// Whether every action finished.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.failed.is_empty() && self.skipped.is_empty()
    }

    /// How many actions were attempted and finished.
    #[must_use]
    pub fn completed_count(&self) -> usize {
        self.completed.len()
    }
}

/// Tracks how far a build has got.
#[derive(Clone, Debug)]
pub struct BuildRunner {
    dependencies: Vec<Vec<ActionId>>,
    dependents: Vec<Vec<ActionId>>,
    progress: Vec<Progress>,
    order: Vec<ActionId>,
}

impl BuildRunner {
    /// Prepare to run `graph`.
    ///
    /// Reports `Conflict` when the graph cannot be ordered, because a build
    /// that cannot be ordered cannot be started either.
    pub fn new(graph: &ActionGraph) -> Result<Self> {
        let order = graph.topological_order()?.as_slice().to_vec();
        let total = graph.len();
        let dependencies: Vec<Vec<ActionId>> = (0..total)
            .map(|index| graph.dependencies_of(ActionId::new(index as u32)))
            .collect();
        let mut dependents: Vec<Vec<ActionId>> = vec![Vec::new(); total];
        for (index, needed) in dependencies.iter().enumerate() {
            for dependency in needed {
                dependents[dependency.index()].push(ActionId::new(index as u32));
            }
        }
        Ok(Self {
            dependencies,
            dependents,
            progress: vec![Progress::Pending; total],
            order,
        })
    }

    /// How many actions the build has.
    #[must_use]
    pub fn len(&self) -> usize {
        self.progress.len()
    }

    /// Whether the build has no actions.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.progress.is_empty()
    }

    /// The actions that may start now, ascending.
    ///
    /// An action is ready when it is still pending and every action it depends
    /// on has finished.
    #[must_use]
    pub fn ready(&self) -> Vec<ActionId> {
        (0..self.progress.len())
            .map(|index| ActionId::new(index as u32))
            .filter(|id| self.is_ready(*id))
            .collect()
    }

    fn is_ready(&self, id: ActionId) -> bool {
        if self.progress[id.index()] != Progress::Pending {
            return false;
        }
        self.dependencies[id.index()]
            .iter()
            .all(|needed| self.progress[needed.index()] == Progress::Done)
    }

    /// Mark `action` as started.
    ///
    /// Reports `NotFound` for an unknown action and `Conflict` for one that is
    /// not ready — already started, already finished, or still waiting.
    pub fn start(&mut self, action: ActionId) -> Result<()> {
        self.check_known(action)?;
        if !self.is_ready(action) {
            return Err(Error::conflict(format!("{action} is not ready to start")));
        }
        self.progress[action.index()] = Progress::Running;
        Ok(())
    }

    /// Mark `action` as finished.
    ///
    /// Reports `Conflict` for an action that was not running.
    pub fn finish(&mut self, action: ActionId) -> Result<()> {
        self.check_known(action)?;
        if self.progress[action.index()] != Progress::Running {
            return Err(Error::conflict(format!("{action} is not running")));
        }
        self.progress[action.index()] = Progress::Done;
        Ok(())
    }

    /// Mark `action` as failed and give up on everything behind it.
    ///
    /// Reports `Conflict` for an action that was not running, and otherwise
    /// returns how many actions were skipped as a result.
    pub fn fail(&mut self, action: ActionId) -> Result<usize> {
        self.check_known(action)?;
        if self.progress[action.index()] != Progress::Running {
            return Err(Error::conflict(format!("{action} is not running")));
        }
        self.progress[action.index()] = Progress::Failed;
        Ok(self.skip_behind(action))
    }

    /// Mark everything that transitively depends on `action` as skipped.
    fn skip_behind(&mut self, action: ActionId) -> usize {
        let mut frontier = vec![action];
        let mut skipped = 0;
        while let Some(current) = frontier.pop() {
            for dependent in self.dependents[current.index()].clone() {
                if self.progress[dependent.index()] == Progress::Pending {
                    self.progress[dependent.index()] = Progress::Skipped;
                    skipped += 1;
                    frontier.push(dependent);
                }
            }
        }
        skipped
    }

    fn check_known(&self, action: ActionId) -> Result<()> {
        if action.index() >= self.progress.len() {
            return Err(Error::not_found(format!("{action} is not in this build")));
        }
        Ok(())
    }

    /// Whether `action` has finished.
    #[must_use]
    pub fn is_done(&self, action: ActionId) -> bool {
        self.progress
            .get(action.index())
            .is_some_and(|state| *state == Progress::Done)
    }

    /// Whether `action` is running.
    #[must_use]
    pub fn is_running(&self, action: ActionId) -> bool {
        self.progress
            .get(action.index())
            .is_some_and(|state| *state == Progress::Running)
    }

    /// Whether `action` was given up on because something it needed failed.
    #[must_use]
    pub fn is_skipped(&self, action: ActionId) -> bool {
        self.progress
            .get(action.index())
            .is_some_and(|state| *state == Progress::Skipped)
    }

    /// Whether `action` failed.
    #[must_use]
    pub fn is_failed(&self, action: ActionId) -> bool {
        self.progress
            .get(action.index())
            .is_some_and(|state| *state == Progress::Failed)
    }

    /// How many actions have neither finished nor been given up on.
    #[must_use]
    pub fn remaining(&self) -> usize {
        self.progress
            .iter()
            .filter(|state| matches!(state, Progress::Pending | Progress::Running))
            .count()
    }

    /// Whether nothing is left to do.
    #[must_use]
    pub fn is_settled(&self) -> bool {
        self.remaining() == 0
    }

    /// The order the actions would run in if nothing failed.
    #[must_use]
    pub fn planned_order(&self) -> &[ActionId] {
        &self.order
    }

    /// Run everything that can run, treating every action as succeeding.
    ///
    /// Actions are taken in ascending identifier order among those ready, so a
    /// build replays the same way. This is the shape a real executor drives:
    /// ask what is ready, start it, report back.
    pub fn run_all(&mut self) -> Result<RunOutcome> {
        let mut completed = Vec::new();
        loop {
            let ready = self.ready();
            if ready.is_empty() {
                break;
            }
            for action in ready {
                self.start(action)?;
                self.finish(action)?;
                completed.push(action);
            }
        }
        Ok(self.outcome(completed))
    }

    fn outcome(&self, completed: Vec<ActionId>) -> RunOutcome {
        let collect = |wanted: Progress| -> Vec<ActionId> {
            self.progress
                .iter()
                .enumerate()
                .filter(|(_, state)| **state == wanted)
                .map(|(index, _)| ActionId::new(index as u32))
                .collect()
        };
        RunOutcome {
            completed,
            failed: collect(Progress::Failed),
            skipped: collect(Progress::Skipped),
        }
    }

    /// The outcome as things currently stand.
    #[must_use]
    pub fn snapshot(&self) -> RunOutcome {
        let completed = self
            .progress
            .iter()
            .enumerate()
            .filter(|(_, state)| **state == Progress::Done)
            .map(|(index, _)| ActionId::new(index as u32))
            .collect();
        self.outcome(completed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_graph::Action;

    fn chain(length: u32) -> ActionGraph {
        let mut graph = ActionGraph::new();
        graph
            .add(
                Action::builder("step")
                    .command(["run"])
                    .input("src")
                    .unwrap()
                    .output("step0")
                    .unwrap(),
            )
            .unwrap();
        for step in 0..length.saturating_sub(1) {
            graph
                .add(
                    Action::builder("step")
                        .command(["run"])
                        .input(&format!("step{step}"))
                        .unwrap()
                        .output(&format!("step{}", step + 1))
                        .unwrap(),
                )
                .unwrap();
        }
        graph
    }

    fn fan_out() -> ActionGraph {
        let mut graph = ActionGraph::new();
        graph
            .add(
                Action::builder("root")
                    .command(["run"])
                    .input("src")
                    .unwrap()
                    .output("root.o")
                    .unwrap(),
            )
            .unwrap();
        for leaf in 0..3 {
            graph
                .add(
                    Action::builder("leaf")
                        .command(["run"])
                        .input("root.o")
                        .unwrap()
                        .output(&format!("leaf{leaf}.o"))
                        .unwrap(),
                )
                .unwrap();
        }
        graph
    }

    #[test]
    fn an_empty_build_is_settled_immediately() {
        let mut runner = BuildRunner::new(&ActionGraph::new()).unwrap();
        assert!(runner.is_empty());
        assert!(runner.is_settled());
        assert!(runner.run_all().unwrap().is_complete());
    }

    #[test]
    fn a_cyclic_graph_cannot_be_run() {
        let mut graph = ActionGraph::new();
        graph
            .add(
                Action::builder("a")
                    .command(["a"])
                    .input("b.out")
                    .unwrap()
                    .output("a.out")
                    .unwrap(),
            )
            .unwrap();
        graph
            .add(
                Action::builder("b")
                    .command(["b"])
                    .input("a.out")
                    .unwrap()
                    .output("b.out")
                    .unwrap(),
            )
            .unwrap();
        assert_eq!(
            BuildRunner::new(&graph).unwrap_err().kind(),
            forge_core::ErrorKind::Conflict
        );
    }

    #[test]
    fn only_the_root_is_ready_at_the_start_of_a_chain() {
        let runner = BuildRunner::new(&chain(3)).unwrap();
        assert_eq!(runner.ready(), vec![ActionId::new(0)]);
    }

    #[test]
    fn finishing_a_dependency_makes_its_dependent_ready() {
        let mut runner = BuildRunner::new(&chain(2)).unwrap();
        runner.start(ActionId::new(0)).unwrap();
        assert!(runner.ready().is_empty());
        runner.finish(ActionId::new(0)).unwrap();
        assert_eq!(runner.ready(), vec![ActionId::new(1)]);
    }

    #[test]
    fn a_running_action_is_not_ready_again() {
        let mut runner = BuildRunner::new(&chain(1)).unwrap();
        runner.start(ActionId::new(0)).unwrap();
        assert!(runner.is_running(ActionId::new(0)));
        assert!(runner.ready().is_empty());
    }

    #[test]
    fn starting_an_action_twice_is_a_conflict() {
        let mut runner = BuildRunner::new(&chain(1)).unwrap();
        runner.start(ActionId::new(0)).unwrap();
        assert_eq!(
            runner.start(ActionId::new(0)).unwrap_err().kind(),
            forge_core::ErrorKind::Conflict
        );
    }

    #[test]
    fn starting_an_action_whose_dependency_is_unfinished_is_a_conflict() {
        let mut runner = BuildRunner::new(&chain(2)).unwrap();
        assert!(runner.start(ActionId::new(1)).is_err());
    }

    #[test]
    fn finishing_an_action_that_never_started_is_a_conflict() {
        let mut runner = BuildRunner::new(&chain(1)).unwrap();
        assert!(runner.finish(ActionId::new(0)).is_err());
    }

    #[test]
    fn an_unknown_action_is_not_found() {
        let mut runner = BuildRunner::new(&chain(1)).unwrap();
        assert_eq!(
            runner.start(ActionId::new(9)).unwrap_err().kind(),
            forge_core::ErrorKind::NotFound
        );
    }

    #[test]
    fn a_whole_chain_runs_end_to_end() {
        let mut runner = BuildRunner::new(&chain(4)).unwrap();
        let outcome = runner.run_all().unwrap();
        assert!(outcome.is_complete());
        assert_eq!(outcome.completed_count(), 4);
        assert!(runner.is_settled());
    }

    #[test]
    fn ready_actions_are_taken_in_ascending_order() {
        let mut runner = BuildRunner::new(&fan_out()).unwrap();
        let outcome = runner.run_all().unwrap();
        assert_eq!(
            outcome.completed(),
            &[
                ActionId::new(0),
                ActionId::new(1),
                ActionId::new(2),
                ActionId::new(3)
            ]
        );
    }

    #[test]
    fn running_the_same_build_twice_completes_in_the_same_order() {
        let graph = fan_out();
        let first = BuildRunner::new(&graph).unwrap().run_all().unwrap();
        let second = BuildRunner::new(&graph).unwrap().run_all().unwrap();
        assert_eq!(first, second);
    }

    #[test]
    fn a_failure_skips_everything_behind_it() {
        let mut runner = BuildRunner::new(&fan_out()).unwrap();
        runner.start(ActionId::new(0)).unwrap();
        assert_eq!(runner.fail(ActionId::new(0)).unwrap(), 3);
        assert!(runner.is_failed(ActionId::new(0)));
        assert!(runner.is_skipped(ActionId::new(3)));
        assert!(runner.is_settled());
    }

    #[test]
    fn a_failure_leaves_independent_work_alone() {
        let mut graph = chain(2);
        graph
            .add(
                Action::builder("aside")
                    .command(["run"])
                    .input("other.c")
                    .unwrap()
                    .output("aside.o")
                    .unwrap(),
            )
            .unwrap();
        let mut runner = BuildRunner::new(&graph).unwrap();
        runner.start(ActionId::new(0)).unwrap();
        runner.fail(ActionId::new(0)).unwrap();
        assert_eq!(runner.ready(), vec![ActionId::new(2)]);
        let outcome = runner.run_all().unwrap();
        assert!(!outcome.is_complete());
        assert_eq!(outcome.completed(), &[ActionId::new(2)]);
        assert_eq!(outcome.failed(), &[ActionId::new(0)]);
        assert_eq!(outcome.skipped(), &[ActionId::new(1)]);
    }

    #[test]
    fn a_failure_deep_in_a_chain_skips_only_what_follows() {
        let mut runner = BuildRunner::new(&chain(4)).unwrap();
        runner.start(ActionId::new(0)).unwrap();
        runner.finish(ActionId::new(0)).unwrap();
        runner.start(ActionId::new(1)).unwrap();
        assert_eq!(runner.fail(ActionId::new(1)).unwrap(), 2);
        assert!(runner.is_done(ActionId::new(0)));
        assert!(runner.is_skipped(ActionId::new(2)));
    }

    #[test]
    fn failing_an_action_that_is_not_running_is_a_conflict() {
        let mut runner = BuildRunner::new(&chain(1)).unwrap();
        assert!(runner.fail(ActionId::new(0)).is_err());
    }

    #[test]
    fn the_planned_order_matches_the_graphs_order() {
        let graph = fan_out();
        let runner = BuildRunner::new(&graph).unwrap();
        assert_eq!(
            runner.planned_order(),
            graph.topological_order().unwrap().as_slice()
        );
    }

    #[test]
    fn a_snapshot_reports_progress_partway_through() {
        let mut runner = BuildRunner::new(&chain(3)).unwrap();
        runner.start(ActionId::new(0)).unwrap();
        runner.finish(ActionId::new(0)).unwrap();
        let snapshot = runner.snapshot();
        assert_eq!(snapshot.completed(), &[ActionId::new(0)]);
        assert_eq!(runner.remaining(), 2);
    }
}
