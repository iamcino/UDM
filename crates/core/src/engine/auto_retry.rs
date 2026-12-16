//! Automatic retry after a network failure (Settings > Downloads, "Try again
//! by itself").
//!
//! A task that fails with a [`FailureClass::Transport`] error is put back in
//! the queue after [`AUTO_RETRY_DELAY`], at most [`MAX_AUTO_RETRIES`] times.
//! Every other failure class (auth, checksum, storage, permanent) is left
//! `Failed`, exactly as before: retrying cannot fix those.
//!
//! This is separate from the transport's own segment retry budget
//! (`Settings::max_retries`), which runs inside one run and is exhausted
//! before a task is published `Failed` at all. It is also separate from the
//! managed-queue retry policy in [`super::retry`].
//!
//! A user action on the task (Pause, Resume, Retry, Cancel, Remove) drops any
//! pending automatic retry and resets the count, so the user is always the
//! last word. Completion forgets the task. Nothing here is persisted: a
//! restart leaves a failed task failed, which is what the user sees.
//!
//! Pure state over a caller-supplied clock, so the tick and the tests share
//! one implementation.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::retry::FailureClass;

/// Automatic retries per task before it stays failed.
pub const MAX_AUTO_RETRIES: u32 = 3;

/// Wait before each automatic retry.
pub const AUTO_RETRY_DELAY: Duration = Duration::from_secs(30);

#[derive(Debug, Default)]
pub struct AutoRetry {
    /// Automatic retries already started, per task.
    used: HashMap<u64, u32>,
    /// When the next automatic retry of a task is due.
    due: HashMap<u64, Instant>,
}

impl AutoRetry {
    /// A task was just published `Failed`. Returns the number of the
    /// automatic retry that was armed (1-based), or `None` when the failure
    /// stays as it is.
    pub fn on_failure(
        &mut self,
        id: u64,
        class: FailureClass,
        enabled: bool,
        now: Instant,
    ) -> Option<u32> {
        if !enabled || class != FailureClass::Transport {
            self.due.remove(&id);
            return None;
        }
        let used = self.used.get(&id).copied().unwrap_or(0);
        if used >= MAX_AUTO_RETRIES {
            self.due.remove(&id);
            return None;
        }
        self.due.insert(id, now + AUTO_RETRY_DELAY);
        Some(used + 1)
    }

    /// Retries due at `now`, oldest first. Each one counts against its task.
    pub fn take_due(&mut self, now: Instant) -> Vec<(u64, u32)> {
        let mut ready: Vec<(u64, Instant)> = self
            .due
            .iter()
            .filter(|(_, at)| **at <= now)
            .map(|(id, at)| (*id, *at))
            .collect();
        ready.sort_by_key(|(id, at)| (*at, *id));
        ready
            .into_iter()
            .map(|(id, _)| {
                self.due.remove(&id);
                let used = self.used.entry(id).or_insert(0);
                *used += 1;
                (id, *used)
            })
            .collect()
    }

    /// The setting was turned off: nothing pending starts.
    pub fn disarm_all(&mut self) {
        self.due.clear();
    }

    /// The user acted on the task, it completed, or it was removed.
    pub fn forget(&mut self, id: u64) {
        self.due.remove(&id);
        self.used.remove(&id);
    }

    pub fn is_pending(&self, id: u64) -> bool {
        self.due.contains_key(&id)
    }

    /// When a pending retry of `id` starts.
    pub fn due_at(&self, id: u64) -> Option<Instant> {
        self.due.get(&id).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_network_failure_arms_three_retries_thirty_seconds_apart() {
        let mut r = AutoRetry::default();
        let mut now = Instant::now();
        for n in 1..=MAX_AUTO_RETRIES {
            assert_eq!(r.on_failure(7, FailureClass::Transport, true, now), Some(n));
            assert!(r.take_due(now + AUTO_RETRY_DELAY - Duration::from_millis(1)).is_empty());
            now += AUTO_RETRY_DELAY;
            assert_eq!(r.take_due(now), vec![(7, n)]);
            assert!(!r.is_pending(7));
        }
        assert_eq!(r.on_failure(7, FailureClass::Transport, true, now), None);
        assert!(r.take_due(now + AUTO_RETRY_DELAY * 2).is_empty());
    }

    #[test]
    fn other_failures_and_the_setting_off_never_retry() {
        let mut r = AutoRetry::default();
        let now = Instant::now();
        for class in [
            FailureClass::Auth,
            FailureClass::Checksum,
            FailureClass::Storage,
            FailureClass::Canceled,
            FailureClass::Permanent,
        ] {
            assert_eq!(r.on_failure(1, class, true, now), None, "{class:?}");
        }
        assert_eq!(r.on_failure(1, FailureClass::Transport, false, now), None);
        assert!(r.take_due(now + AUTO_RETRY_DELAY).is_empty());
    }

    #[test]
    fn a_user_action_drops_the_pending_retry_and_resets_the_count() {
        let mut r = AutoRetry::default();
        let mut now = Instant::now();
        r.on_failure(3, FailureClass::Transport, true, now);
        now += AUTO_RETRY_DELAY;
        assert_eq!(r.take_due(now), vec![(3, 1)]);
        r.on_failure(3, FailureClass::Transport, true, now);
        r.forget(3);
        assert!(r.take_due(now + AUTO_RETRY_DELAY).is_empty());
        assert_eq!(r.on_failure(3, FailureClass::Transport, true, now), Some(1));
    }

    #[test]
    fn turning_the_setting_off_disarms_pending_retries() {
        let mut r = AutoRetry::default();
        let now = Instant::now();
        r.on_failure(1, FailureClass::Transport, true, now);
        r.on_failure(2, FailureClass::Transport, true, now);
        r.disarm_all();
        assert!(r.take_due(now + AUTO_RETRY_DELAY).is_empty());
    }

    #[test]
    fn due_retries_come_out_in_order() {
        let mut r = AutoRetry::default();
        let now = Instant::now();
        r.on_failure(9, FailureClass::Transport, true, now + Duration::from_secs(2));
        r.on_failure(4, FailureClass::Transport, true, now);
        let ids: Vec<u64> = r
            .take_due(now + AUTO_RETRY_DELAY * 2)
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(ids, vec![4, 9]);
    }
}
