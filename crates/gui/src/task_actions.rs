//! Per-state capability predicates shared by the toolbar, the row, and the
//! detail window. One match, so a state cannot enable one surface and not
//! the other.

use usagi::store::records::TaskState;

/// What one real task can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StripCaps {
    pub can_pause: bool,
    pub can_resume: bool,
    pub can_cancel: bool,
    pub can_retry: bool,
    pub can_open_file: bool,
    pub can_open_folder: bool,
    pub can_remove: bool,
    pub can_copy: bool,
}

pub(crate) fn caps_for_state(state: TaskState) -> StripCaps {
    StripCaps {
        can_pause: matches!(
            state,
            TaskState::Queued | TaskState::Probing | TaskState::Downloading | TaskState::Verifying
        ),
        can_resume: matches!(state, TaskState::Paused | TaskState::Canceled),
        can_cancel: matches!(
            state,
            TaskState::Queued | TaskState::Probing | TaskState::Downloading | TaskState::Verifying
        ),
        can_retry: state == TaskState::Failed,
        can_open_file: state == TaskState::Completed,
        can_open_folder: matches!(state, TaskState::Completed | TaskState::Paused),
        can_remove: true,
        can_copy: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_state_shows_one_label_per_action_slot() {
        let states = [
            TaskState::Queued,
            TaskState::Probing,
            TaskState::Downloading,
            TaskState::Verifying,
            TaskState::Paused,
            TaskState::Completed,
            TaskState::Failed,
            TaskState::Canceled,
        ];
        for state in states {
            let caps = caps_for_state(state);
            let slot_a = [
                caps.can_open_file,
                caps.can_pause,
                caps.can_resume,
                caps.can_retry,
            ]
            .into_iter()
            .filter(|on| *on)
            .count();
            let slot_b = [caps.can_open_folder, caps.can_cancel]
                .into_iter()
                .filter(|on| *on)
                .count();
            assert!(slot_a <= 1, "{state:?} slot A has {slot_a}");
            assert!(slot_b <= 1, "{state:?} slot B has {slot_b}");
        }
    }
}
