//! What a whole build came to.

use crate::diagnostic::{Diagnostic, Severity};
use crate::event::BuildEvent;
use forge_core::{ActionId, Digest, DigestBuilder};
use std::collections::BTreeMap;

/// Everything a build reported, folded into one value.
///
/// Events are kept in the order they arrived, because that order is part of
/// what happened. Diagnostics are sorted, because the order they were noticed
/// in is not.
#[derive(Clone, Debug, Default)]
pub struct BuildSummary {
    events: Vec<BuildEvent>,
    diagnostics: Vec<Diagnostic>,
}

impl BuildSummary {
    /// A summary of a build that has reported nothing.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Record `event`.
    pub fn record(&mut self, event: BuildEvent) {
        self.events.push(event);
    }

    /// Record `diagnostic`.
    pub fn note(&mut self, diagnostic: Diagnostic) {
        self.diagnostics.push(diagnostic);
    }

    /// Every event, in the order it arrived.
    #[must_use]
    pub fn events(&self) -> &[BuildEvent] {
        &self.events
    }

    /// Every diagnostic, most serious first.
    #[must_use]
    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        let mut sorted = self.diagnostics.clone();
        sorted.sort();
        sorted
    }

    /// How many diagnostics were reported at `severity`.
    #[must_use]
    pub fn count_at(&self, severity: Severity) -> usize {
        self.diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity() == severity)
            .count()
    }

    /// How many events carry each label, omitting labels with none.
    #[must_use]
    pub fn count_by_label(&self) -> BTreeMap<&'static str, usize> {
        let mut counts = BTreeMap::new();
        for event in &self.events {
            *counts.entry(event.label()).or_insert(0) += 1;
        }
        counts
    }

    /// The actions that failed, ascending and without repeats.
    #[must_use]
    pub fn failed_actions(&self) -> Vec<ActionId> {
        let mut failed: Vec<ActionId> = self
            .events
            .iter()
            .filter(|event| matches!(event, BuildEvent::Failed { .. }))
            .map(BuildEvent::action)
            .collect();
        failed.sort_unstable();
        failed.dedup();
        failed
    }

    /// How many actions were served from the cache.
    #[must_use]
    pub fn cache_hits(&self) -> usize {
        self.events
            .iter()
            .filter(|event| event.is_cache_hit())
            .count()
    }

    /// How many actions actually ran.
    #[must_use]
    pub fn executed(&self) -> usize {
        self.events
            .iter()
            .filter(|event| matches!(event, BuildEvent::Finished { .. }))
            .count()
    }

    /// Whether the build succeeded: nothing failed and nothing was fatal.
    #[must_use]
    pub fn is_success(&self) -> bool {
        !self.events.iter().any(BuildEvent::is_failure)
            && !self.diagnostics.iter().any(Diagnostic::is_fatal)
    }

    /// How many events were recorded.
    #[must_use]
    pub fn len(&self) -> usize {
        self.events.len()
    }

    /// Whether nothing was recorded at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.events.is_empty() && self.diagnostics.is_empty()
    }

    /// A digest of the events in order and the diagnostics in sorted order.
    ///
    /// Two builds with the same fingerprint reported the same thing.
    #[must_use]
    pub fn fingerprint(&self) -> Digest {
        let mut builder = DigestBuilder::new();
        builder.absorb_u64(self.events.len() as u64);
        for event in &self.events {
            builder.absorb_str(event.label());
            builder.absorb_u64(u64::from(event.action().get()));
            if let BuildEvent::Failed { exit_code, .. } = event {
                builder.absorb_u64(*exit_code as u32 as u64);
            }
        }
        let sorted = self.diagnostics();
        builder.absorb_u64(sorted.len() as u64);
        for diagnostic in &sorted {
            builder.absorb_str(diagnostic.severity().code());
            builder.absorb_str(diagnostic.target());
            builder.absorb_str(diagnostic.message());
            builder.absorb_u64(u64::from(diagnostic.line().unwrap_or(0)));
        }
        builder.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action(raw: u32) -> ActionId {
        ActionId::new(raw)
    }

    #[test]
    fn a_new_summary_is_empty_and_successful() {
        let summary = BuildSummary::new();
        assert!(summary.is_empty());
        assert!(summary.is_success());
        assert_eq!(summary.len(), 0);
    }

    #[test]
    fn events_are_kept_in_arrival_order() {
        let mut summary = BuildSummary::new();
        summary.record(BuildEvent::Started { action: action(1) });
        summary.record(BuildEvent::Finished { action: action(1) });
        let labels: Vec<&str> = summary.events().iter().map(BuildEvent::label).collect();
        assert_eq!(labels, vec!["started", "finished"]);
    }

    #[test]
    fn diagnostics_come_back_sorted_however_they_arrived() {
        let mut summary = BuildSummary::new();
        summary.note(Diagnostic::note("//a", "n"));
        summary.note(Diagnostic::error("//a", "e"));
        let severities: Vec<Severity> = summary
            .diagnostics()
            .iter()
            .map(Diagnostic::severity)
            .collect();
        assert_eq!(severities, vec![Severity::Error, Severity::Note]);
    }

    #[test]
    fn labels_are_counted_and_absent_ones_omitted() {
        let mut summary = BuildSummary::new();
        summary.record(BuildEvent::Finished { action: action(1) });
        summary.record(BuildEvent::Finished { action: action(2) });
        summary.record(BuildEvent::Served { action: action(3) });
        let counts = summary.count_by_label();
        assert_eq!(counts.get("finished"), Some(&2));
        assert_eq!(counts.get("served"), Some(&1));
        assert!(!counts.contains_key("failed"));
    }

    #[test]
    fn the_label_counts_sum_to_the_event_count() {
        let mut summary = BuildSummary::new();
        summary.record(BuildEvent::Started { action: action(1) });
        summary.record(BuildEvent::Finished { action: action(1) });
        summary.record(BuildEvent::Skipped { action: action(2) });
        let total: usize = summary.count_by_label().values().sum();
        assert_eq!(total, summary.len());
    }

    #[test]
    fn severities_are_counted_separately() {
        let mut summary = BuildSummary::new();
        summary.note(Diagnostic::warning("//a", "w"));
        summary.note(Diagnostic::warning("//b", "w"));
        summary.note(Diagnostic::error("//a", "e"));
        assert_eq!(summary.count_at(Severity::Warning), 2);
        assert_eq!(summary.count_at(Severity::Error), 1);
        assert_eq!(summary.count_at(Severity::Note), 0);
    }

    #[test]
    fn cache_hits_and_executions_are_counted_apart() {
        let mut summary = BuildSummary::new();
        summary.record(BuildEvent::Served { action: action(1) });
        summary.record(BuildEvent::Served { action: action(2) });
        summary.record(BuildEvent::Finished { action: action(3) });
        assert_eq!(summary.cache_hits(), 2);
        assert_eq!(summary.executed(), 1);
    }

    #[test]
    fn failed_actions_are_ascending_and_deduplicated() {
        let mut summary = BuildSummary::new();
        summary.record(BuildEvent::Failed {
            action: action(5),
            exit_code: 1,
        });
        summary.record(BuildEvent::Failed {
            action: action(2),
            exit_code: 1,
        });
        summary.record(BuildEvent::Failed {
            action: action(5),
            exit_code: 2,
        });
        assert_eq!(summary.failed_actions(), vec![action(2), action(5)]);
    }

    #[test]
    fn a_failed_action_makes_the_build_unsuccessful() {
        let mut summary = BuildSummary::new();
        summary.record(BuildEvent::Failed {
            action: action(1),
            exit_code: 1,
        });
        assert!(!summary.is_success());
    }

    #[test]
    fn a_skipped_action_makes_the_build_unsuccessful() {
        let mut summary = BuildSummary::new();
        summary.record(BuildEvent::Skipped { action: action(1) });
        assert!(!summary.is_success());
    }

    #[test]
    fn an_error_diagnostic_makes_the_build_unsuccessful() {
        let mut summary = BuildSummary::new();
        summary.record(BuildEvent::Finished { action: action(1) });
        summary.note(Diagnostic::error("//a", "bad"));
        assert!(!summary.is_success());
    }

    #[test]
    fn a_warning_leaves_the_build_successful() {
        let mut summary = BuildSummary::new();
        summary.record(BuildEvent::Finished { action: action(1) });
        summary.note(Diagnostic::warning("//a", "odd"));
        assert!(summary.is_success());
    }

    #[test]
    fn the_same_report_fingerprints_the_same() {
        let build = || {
            let mut summary = BuildSummary::new();
            summary.record(BuildEvent::Finished { action: action(1) });
            summary.note(Diagnostic::warning("//a", "odd"));
            summary
        };
        assert_eq!(build().fingerprint(), build().fingerprint());
    }

    #[test]
    fn the_order_diagnostics_arrived_in_does_not_change_the_fingerprint() {
        let mut forward = BuildSummary::new();
        forward.note(Diagnostic::note("//a", "n"));
        forward.note(Diagnostic::error("//b", "e"));
        let mut backward = BuildSummary::new();
        backward.note(Diagnostic::error("//b", "e"));
        backward.note(Diagnostic::note("//a", "n"));
        assert_eq!(forward.fingerprint(), backward.fingerprint());
    }

    #[test]
    fn the_order_events_arrived_in_does_change_the_fingerprint() {
        let mut forward = BuildSummary::new();
        forward.record(BuildEvent::Finished { action: action(1) });
        forward.record(BuildEvent::Finished { action: action(2) });
        let mut backward = BuildSummary::new();
        backward.record(BuildEvent::Finished { action: action(2) });
        backward.record(BuildEvent::Finished { action: action(1) });
        assert_ne!(forward.fingerprint(), backward.fingerprint());
    }

    #[test]
    fn the_fingerprint_follows_an_exit_code() {
        let build = |code| {
            let mut summary = BuildSummary::new();
            summary.record(BuildEvent::Failed {
                action: action(1),
                exit_code: code,
            });
            summary
        };
        assert_ne!(build(1).fingerprint(), build(2).fingerprint());
    }
}
