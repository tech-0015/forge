//! Facts about what a build did.

use forge_core::ActionId;
use std::fmt;

/// One thing that happened during a build.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BuildEvent {
    /// An action began running.
    Started { action: ActionId },
    /// An action ran and succeeded.
    Finished { action: ActionId },
    /// An action's result came from the cache instead of running.
    Served { action: ActionId },
    /// An action ran and failed.
    Failed { action: ActionId, exit_code: i32 },
    /// An action was never attempted because something it needed failed.
    Skipped { action: ActionId },
}

impl BuildEvent {
    /// The action this event is about.
    #[must_use]
    pub const fn action(&self) -> ActionId {
        match self {
            Self::Started { action }
            | Self::Finished { action }
            | Self::Served { action }
            | Self::Failed { action, .. }
            | Self::Skipped { action } => *action,
        }
    }

    /// A stable category name, depending only on the variant.
    #[must_use]
    pub const fn label(&self) -> &'static str {
        match self {
            Self::Started { .. } => "started",
            Self::Finished { .. } => "finished",
            Self::Served { .. } => "served",
            Self::Failed { .. } => "failed",
            Self::Skipped { .. } => "skipped",
        }
    }

    /// Whether the action did no work because the cache answered for it.
    #[must_use]
    pub const fn is_cache_hit(&self) -> bool {
        matches!(self, Self::Served { .. })
    }

    /// Whether this event settles the action, so nothing more will follow.
    #[must_use]
    pub const fn is_terminal(&self) -> bool {
        !matches!(self, Self::Started { .. })
    }

    /// Whether the action came to a bad end.
    #[must_use]
    pub const fn is_failure(&self) -> bool {
        matches!(self, Self::Failed { .. } | Self::Skipped { .. })
    }
}

impl fmt::Display for BuildEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Failed { action, exit_code } => {
                write!(f, "failed {action} (exit {exit_code})")
            }
            other => write!(f, "{} {}", other.label(), other.action()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACTION: ActionId = ActionId::new(3);

    #[test]
    fn every_event_reports_its_action() {
        let events = [
            BuildEvent::Started { action: ACTION },
            BuildEvent::Finished { action: ACTION },
            BuildEvent::Served { action: ACTION },
            BuildEvent::Failed {
                action: ACTION,
                exit_code: 1,
            },
            BuildEvent::Skipped { action: ACTION },
        ];
        assert!(events.iter().all(|event| event.action() == ACTION));
    }

    #[test]
    fn every_variant_has_a_distinct_label() {
        let labels = [
            BuildEvent::Started { action: ACTION }.label(),
            BuildEvent::Finished { action: ACTION }.label(),
            BuildEvent::Served { action: ACTION }.label(),
            BuildEvent::Failed {
                action: ACTION,
                exit_code: 1,
            }
            .label(),
            BuildEvent::Skipped { action: ACTION }.label(),
        ];
        let mut sorted = labels.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), labels.len());
    }

    #[test]
    fn a_label_does_not_depend_on_the_payload() {
        assert_eq!(
            BuildEvent::Failed {
                action: ACTION,
                exit_code: 1
            }
            .label(),
            BuildEvent::Failed {
                action: ActionId::new(9),
                exit_code: 137
            }
            .label()
        );
    }

    #[test]
    fn only_being_served_is_a_cache_hit() {
        assert!(BuildEvent::Served { action: ACTION }.is_cache_hit());
        assert!(!BuildEvent::Finished { action: ACTION }.is_cache_hit());
    }

    #[test]
    fn starting_is_the_only_non_terminal_event() {
        assert!(!BuildEvent::Started { action: ACTION }.is_terminal());
        assert!(BuildEvent::Finished { action: ACTION }.is_terminal());
        assert!(BuildEvent::Served { action: ACTION }.is_terminal());
        assert!(BuildEvent::Skipped { action: ACTION }.is_terminal());
    }

    #[test]
    fn failing_and_being_skipped_are_the_bad_ends() {
        assert!(BuildEvent::Failed {
            action: ACTION,
            exit_code: 2
        }
        .is_failure());
        assert!(BuildEvent::Skipped { action: ACTION }.is_failure());
        assert!(!BuildEvent::Finished { action: ACTION }.is_failure());
        assert!(!BuildEvent::Served { action: ACTION }.is_failure());
    }

    #[test]
    fn a_failure_renders_its_exit_code() {
        assert_eq!(
            BuildEvent::Failed {
                action: ACTION,
                exit_code: 137
            }
            .to_string(),
            "failed action:3 (exit 137)"
        );
    }

    #[test]
    fn other_events_render_as_label_and_action() {
        assert_eq!(
            BuildEvent::Served { action: ACTION }.to_string(),
            "served action:3"
        );
    }
}
