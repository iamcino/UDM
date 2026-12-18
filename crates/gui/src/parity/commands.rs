//! A1 command map: one Rust action model behind the menu bar and the Ctrl-F
//! keyboard alias.
//!
//! Enablement is *derived*, never re-declared. The all-task commands read
//! [`crate::task_actions::caps_for_state`] - the same per-state eligibility the
//! bulk and tray pause/resume path uses - and Show details reads the same
//! "exactly one real selected task" rule as the toolbar strip
//! ([`crate::state::strip_enablement`]). A command that is not enabled is
//! refused by [`CommandState::enabled`] before any dispatch, so a menu item or
//! a keyboard alias cannot reach an action its toolbar/tray alias shows as
//! unavailable.
//!
//! "Later" entries (Batch, Import, Scheduler) are permanent placeholders in
//! this unit: always disabled, no dispatch. Speed limit opens the total limit
//! on Settings > Downloads. Nothing here
//! touches engine order, admission or routing.

use std::collections::BTreeSet;

use usagi::engine::TaskSnapshot;

use crate::task_actions::caps_for_state;

/// Stable command ids. The Slint menu bar sends these strings; they are never
/// localised and never round-trip through a floating-point number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    AddUrl,
    Batch,
    Import,
    PauseAll,
    ResumeAll,
    Scheduler,
    SpeedLimit,
    Columns,
    Categories,
    ShowDetails,
    Find,
    About,
}

impl Command {
    pub fn id(self) -> &'static str {
        match self {
            Command::AddUrl => "add-url",
            Command::Batch => "batch",
            Command::Import => "import",
            Command::PauseAll => "pause-all",
            Command::ResumeAll => "resume-all",
            Command::Scheduler => "scheduler",
            Command::SpeedLimit => "speed-limit",
            Command::Columns => "columns",
            Command::Categories => "categories",
            Command::ShowDetails => "show-details",
            Command::Find => "find",
            Command::About => "about",
        }
    }

    pub fn from_id(id: &str) -> Option<Command> {
        Some(match id {
            "add-url" => Command::AddUrl,
            "batch" => Command::Batch,
            "import" => Command::Import,
            "pause-all" => Command::PauseAll,
            "resume-all" => Command::ResumeAll,
            "scheduler" => Command::Scheduler,
            "speed-limit" => Command::SpeedLimit,
            "columns" => Command::Columns,
            "categories" => Command::Categories,
            "show-details" => Command::ShowDetails,
            "find" => Command::Find,
            "about" => Command::About,
            _ => return None,
        })
    }
}

/// The enabled state of every command for one snapshot + selection. This is
/// the single projection both the menu bar and the invocation guard read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommandState {
    pub add_url: bool,
    pub batch: bool,
    pub import: bool,
    pub pause_all: bool,
    pub resume_all: bool,
    pub scheduler: bool,
    pub speed_limit: bool,
    pub columns: bool,
    pub categories: bool,
    pub show_details: bool,
    pub find: bool,
    pub about: bool,
}

impl CommandState {
    /// The guard. A disabled command is refused here, before dispatch, so no
    /// alias (menu, keyboard, programmatic) can invoke it.
    pub fn enabled(self, command: Command) -> bool {
        match command {
            Command::AddUrl => self.add_url,
            Command::Batch => self.batch,
            Command::Import => self.import,
            Command::PauseAll => self.pause_all,
            Command::ResumeAll => self.resume_all,
            Command::Scheduler => self.scheduler,
            Command::SpeedLimit => self.speed_limit,
            Command::Columns => self.columns,
            Command::Categories => self.categories,
            Command::ShowDetails => self.show_details,
            Command::Find => self.find,
            Command::About => self.about,
        }
    }
}

/// Project one snapshot + selection into command enablement.
///
/// `selected` is the GUI selection already pruned to the visible list, exactly
/// as `publish_strip` receives it, and `snapshots` is the full engine snapshot
/// for the same reason: a list filter must not change what an action can do.
pub fn command_state(snapshots: &[TaskSnapshot], selected: &BTreeSet<u64>) -> CommandState {
    let selected_present = snapshots
        .iter()
        .filter(|task| selected.contains(&task.id))
        .count();
    CommandState {
        // Navigation and the filter are always reachable; they mutate no
        // transfer. "Later" placeholders stay off until their unit ships.
        add_url: true,
        batch: false,
        import: false,
        scheduler: false,
        speed_limit: true,
        columns: true,
        categories: true,
        find: true,
        about: true,
        // One real selected task only: a detail window shows a single task.
        // A stale id that left the snapshot does not count.
        show_details: selected_present == 1,
        // Same per-state eligibility as the bulk/tray pause-resume path.
        // Retry is deliberately not Resume here: Failed tasks are skipped.
        pause_all: snapshots
            .iter()
            .any(|task| caps_for_state(task.state).can_pause),
        resume_all: snapshots
            .iter()
            .any(|task| caps_for_state(task.state).can_resume),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::strip_enablement;
    use crate::task_actions::StripCaps;
    use usagi::store::records::TransportSummary;
    use usagi::TaskState;

    fn snapshot(id: u64, state: TaskState) -> TaskSnapshot {
        TaskSnapshot {
            id,
            url: "https://example.test/a.bin".into(),
            filename: "a.bin".into(),
            dest_dir: "D:/Downloads".into(),
            state,
            state_label: state.label().into(),
            total_size: None,
            received: 0,
            fraction: None,
            speed_bps: 0.0,
            avg_speed_bps: 0.0,
            eta_secs: f64::INFINITY,
            segments_done: 0,
            segments_total: 1,
            active_requests: 0,
            error: None,
            transport: None,
            transport_summary: TransportSummary::Unknown,
            paths: Vec::new(),
            created_at: 0,
            started_at: None,
            finished_at: None,
            final_path: String::new(),
            expected_hash: None,
            computed_hash: None,
            attempts: 1,
            segment_retry: None,
            verify_bps: 0.0,
            accept_ranges: false,
            ranges_observed: false,
        }
    }

    fn selected(ids: &[u64]) -> BTreeSet<u64> {
        ids.iter().copied().collect()
    }

    const ALL_STATES: &[TaskState] = &[
        TaskState::Queued,
        TaskState::Probing,
        TaskState::Downloading,
        TaskState::Verifying,
        TaskState::Paused,
        TaskState::Canceled,
        TaskState::Failed,
        TaskState::Completed,
    ];

    const ALL_COMMANDS: &[Command] = &[
        Command::AddUrl,
        Command::Batch,
        Command::Import,
        Command::PauseAll,
        Command::ResumeAll,
        Command::Scheduler,
        Command::SpeedLimit,
        Command::Columns,
        Command::Categories,
        Command::ShowDetails,
        Command::Find,
        Command::About,
    ];

    #[test]
    fn ids_round_trip_and_unknown_ids_are_refused() {
        for command in ALL_COMMANDS {
            assert_eq!(Command::from_id(command.id()), Some(*command));
        }
        assert_eq!(Command::from_id(""), None);
        assert_eq!(Command::from_id("delete-file"), None);
        assert_eq!(Command::from_id("pause"), None);
        assert_eq!(Command::from_id("PAUSE-ALL"), None);
    }

    #[test]
    fn later_placeholders_are_never_enabled() {
        let snapshots: Vec<TaskSnapshot> = ALL_STATES
            .iter()
            .enumerate()
            .map(|(index, state)| snapshot(index as u64 + 1, *state))
            .collect();
        let every = selected(&snapshots.iter().map(|task| task.id).collect::<Vec<u64>>());
        for selection in [BTreeSet::new(), selected(&[1]), every] {
            let state = command_state(&snapshots, &selection);
            for command in [
                Command::Batch,
                Command::Import,
                Command::Scheduler,
            ] {
                assert!(!state.enabled(command), "{command:?} must stay disabled");
            }
        }
    }

    #[test]
    fn navigation_and_find_never_depend_on_selection_or_state() {
        for state in ALL_STATES {
            let snapshots = vec![snapshot(7, *state)];
            for selection in [BTreeSet::new(), selected(&[7]), selected(&[99])] {
                let menu = command_state(&snapshots, &selection);
                for command in [
                    Command::AddUrl,
                    Command::Columns,
                    Command::Categories,
                    Command::Find,
                    Command::About,
                ] {
                    assert!(menu.enabled(command), "{command:?} at {state:?}");
                }
            }
        }
        let empty = command_state(&[], &BTreeSet::new());
        assert!(empty.enabled(Command::AddUrl));
        assert!(empty.enabled(Command::Find));
        assert!(!empty.enabled(Command::ShowDetails));
        assert!(!empty.enabled(Command::PauseAll));
        assert!(!empty.enabled(Command::ResumeAll));
    }

    /// The toolbar strip's own projection: capabilities of the selected tasks
    /// that are still in the snapshot, reduced by the shared reducer.
    fn strip_caps(snapshots: &[TaskSnapshot], sel: &BTreeSet<u64>) -> Vec<StripCaps> {
        snapshots
            .iter()
            .filter(|task| sel.contains(&task.id))
            .map(|task| caps_for_state(task.state))
            .collect()
    }

    #[test]
    fn show_details_follows_the_toolbar_sole_selection_rule() {
        let many = vec![
            snapshot(1, TaskState::Downloading),
            snapshot(2, TaskState::Paused),
            snapshot(3, TaskState::Completed),
        ];
        for task_state in ALL_STATES {
            let snapshots = vec![snapshot(7, *task_state)];
            for sel in [
                BTreeSet::new(),
                selected(&[7]),
                selected(&[99]),
                selected(&[7, 99]),
            ] {
                let caps = strip_caps(&snapshots, &sel);
                // Remove is the strip's always-true member, so it reports
                // "the strip has a live selection" without any state gate.
                assert_eq!(strip_enablement(&caps).remove, !caps.is_empty());
                assert_eq!(
                    command_state(&snapshots, &sel).show_details,
                    caps.len() == 1,
                    "{task_state:?} {sel:?}"
                );
            }
        }
        for sel in [
            BTreeSet::new(),
            selected(&[1]),
            selected(&[1, 2]),
            selected(&[1, 2, 3]),
            selected(&[2, 99]),
            selected(&[99]),
        ] {
            let caps = strip_caps(&many, &sel);
            assert_eq!(
                command_state(&many, &sel).show_details,
                caps.len() == 1,
                "{sel:?}"
            );
        }
        // A stale id alongside a real one is still exactly one real task.
        assert!(command_state(&many, &selected(&[2, 99])).show_details);
        assert!(!command_state(&many, &selected(&[1, 2])).show_details);
    }

    #[test]
    fn all_task_commands_follow_per_state_eligibility_not_selection() {
        // Completed and Failed tasks are neither pausable nor resumable.
        let idle = vec![
            snapshot(1, TaskState::Completed),
            snapshot(2, TaskState::Failed),
        ];
        let state = command_state(&idle, &BTreeSet::new());
        assert!(!state.enabled(Command::PauseAll));
        assert!(!state.enabled(Command::ResumeAll));

        for task_state in ALL_STATES {
            let snapshots = vec![snapshot(3, *task_state)];
            let caps = caps_for_state(*task_state);
            // Selection is irrelevant: these act on every task.
            for selection in [BTreeSet::new(), selected(&[3]), selected(&[99])] {
                let menu = command_state(&snapshots, &selection);
                assert_eq!(menu.pause_all, caps.can_pause, "{task_state:?}");
                assert_eq!(menu.resume_all, caps.can_resume, "{task_state:?}");
            }
        }

        // A Failed task is Retry, never Resume-all.
        let failed = vec![snapshot(6, TaskState::Failed)];
        assert!(!command_state(&failed, &selected(&[6])).resume_all);
        // One pausable task anywhere enables Pause all, even with no selection.
        let mixed = vec![
            snapshot(1, TaskState::Completed),
            snapshot(2, TaskState::Downloading),
            snapshot(3, TaskState::Paused),
        ];
        let menu = command_state(&mixed, &BTreeSet::new());
        assert!(menu.pause_all);
        assert!(menu.resume_all);
    }

    #[test]
    fn guard_refuses_exactly_the_disabled_commands() {
        let snapshots = vec![snapshot(1, TaskState::Completed)];
        let state = command_state(&snapshots, &selected(&[1]));
        assert!(state.enabled(Command::ShowDetails));
        assert!(!state.enabled(Command::PauseAll));
        assert!(!state.enabled(Command::ResumeAll));
        for command in ALL_COMMANDS {
            assert_eq!(state.enabled(*command), {
                match command {
                    Command::AddUrl
                    | Command::Columns
                    | Command::Categories
                    | Command::ShowDetails
                    | Command::Find
                    | Command::SpeedLimit
                    | Command::About => true,
                    _ => false,
                }
            });
        }
    }
}
