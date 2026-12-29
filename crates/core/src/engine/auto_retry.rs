//! Automatic retry after a network failure (Settings > Downloads, "Try again
//! after an error").
//!
//! A task that fails with a [`FailureClass::Transport`] error is put back in
//! the queue after [`AUTO_RETRY_DELAY`], [`MAX_AUTO_RETRIES`] times. After
//! that it waits for the network instead of giving up, for as long as
//! [`WAIT_LIMIT`], when there is something to wait for: part of the file is
//! already here, or Windows says the internet is out. It is tried at growing
//! intervals, and at once when the internet comes back. A link that never
//! gave a byte while the internet works stays `Failed` after the quick ones.
//!
//! A task that filled the disk waits for room: it is tried once the rest of
//! the file fits.
//!
//! Every other failure class (auth, checksum, storage, permanent) is left
//! `Failed`: retrying cannot fix those.
//!
//! This is separate from the transport's own segment retry budget
//! (`Settings::max_retries`), which runs inside one run and is exhausted
//! before a task is published `Failed` at all. It is also separate from the
//! managed-queue retry policy in [`super::retry`].
//!
//! New bytes since the last failure start the count again. A user action on
//! the task (Pause, Resume, Retry, Cancel, Remove) drops any pending
//! automatic retry and resets the count, so the user is always the last word.
//! Completion forgets the task.
//!
//! Pure state over a caller-supplied clock, so the tick and the tests share
//! one implementation.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::retry::FailureClass;

/// Quick retries before a task starts to wait for the network.
pub const MAX_AUTO_RETRIES: u32 = 3;

/// Wait before each quick retry.
pub const AUTO_RETRY_DELAY: Duration = Duration::from_secs(30);

/// How long a task waits for the network, from its first failure without a
/// new byte.
pub const WAIT_LIMIT: Duration = Duration::from_secs(12 * 60 * 60);

/// Time for addresses and DNS to settle once the internet is back.
const SETTLE: Duration = Duration::from_secs(3);

/// The pause before retry number `used + 1`.
fn pause(used: u32) -> Duration {
    match used.checked_sub(MAX_AUTO_RETRIES) {
        None => AUTO_RETRY_DELAY,
        Some(0) => Duration::from_secs(60),
        Some(1) => Duration::from_secs(120),
        Some(_) => Duration::from_secs(300),
    }
}

#[derive(Debug)]
struct Track {
    /// Automatic retries already started.
    used: u32,
    /// The first failure since the last new byte.
    since: Instant,
    /// Bytes the task had at its last failure.
    received: u64,
    /// When the next automatic retry is due.
    due: Option<Instant>,
    /// It waits for room on the disk.
    full: bool,
}

/// How often a full disk is asked for its room.
const ROOM: Duration = Duration::from_secs(5);

#[derive(Debug, Default)]
pub struct AutoRetry {
    tasks: HashMap<u64, Track>,
    /// The last clear answer to "is the internet there".
    online: Option<bool>,
    room_asked: Option<Instant>,
}

impl AutoRetry {
    /// A task that has `received` bytes was just published `Failed`. Returns
    /// the number of the automatic retry that was armed (1-based), or `None`
    /// when the failure stays as it is.
    pub fn on_failure(
        &mut self,
        id: u64,
        class: FailureClass,
        enabled: bool,
        received: u64,
        now: Instant,
    ) -> Option<u32> {
        if !enabled || class != FailureClass::Transport {
            self.tasks.remove(&id);
            return None;
        }
        let offline = self.online == Some(false);
        let track = self.tasks.entry(id).or_insert(Track {
            used: 0,
            since: now,
            received,
            due: None,
            full: false,
        });
        track.full = false;
        if received > track.received {
            track.used = 0;
            track.since = now;
        }
        track.received = received;
        let waits =
            (received > 0 || offline) && now.saturating_duration_since(track.since) < WAIT_LIMIT;
        if track.used >= MAX_AUTO_RETRIES && !waits {
            track.due = None;
            return None;
        }
        track.due = Some(now + pause(track.used));
        Some(track.used + 1)
    }

    /// The disk has no room for the rest of a task with `received` bytes.
    pub fn wait_for_room(&mut self, id: u64, received: u64) {
        let track = Track {
            used: 0,
            since: crate::util::now_mono(),
            received,
            due: None,
            full: true,
        };
        self.tasks.insert(id, track);
    }

    /// Tasks whose disk is to be asked at `now`.
    pub fn rooms_to_ask(&mut self, now: Instant) -> Vec<u64> {
        let early = |at: Instant| now.saturating_duration_since(at) < ROOM;
        if self.room_asked.is_some_and(early) {
            return Vec::new();
        }
        let full: Vec<u64> = self
            .tasks
            .iter()
            .filter_map(|(id, track)| track.full.then_some(*id))
            .collect();
        self.room_asked = (!full.is_empty()).then_some(now);
        full
    }

    /// The rest of the task fits now.
    pub fn has_room(&mut self, id: u64, now: Instant) {
        if let Some(track) = self.tasks.get_mut(&id) {
            track.full = false;
            track.due = Some(now);
        }
    }

    /// What the system says about the internet. When it comes back, every
    /// waiting task is due and has its quick retries again.
    pub fn network(&mut self, online: Option<bool>, now: Instant) {
        let Some(online) = online else { return };
        if online && self.online == Some(false) {
            for track in self.tasks.values_mut().filter(|t| t.due.is_some()) {
                track.used = 0;
                track.due = track.due.map(|at| at.min(now + SETTLE));
            }
        }
        self.online = Some(online);
    }

    /// Retries due at `now`, oldest first. Each one counts against its task.
    pub fn take_due(&mut self, now: Instant) -> Vec<(u64, u32)> {
        let mut ready: Vec<(Instant, u64)> = self
            .tasks
            .iter()
            .filter_map(|(id, track)| Some((track.due.filter(|at| *at <= now)?, *id)))
            .collect();
        ready.sort_unstable();
        ready
            .into_iter()
            .filter_map(|(_, id)| {
                let track = self.tasks.get_mut(&id)?;
                track.due = None;
                track.used += 1;
                Some((id, track.used))
            })
            .collect()
    }

    /// The setting was turned off: nothing pending starts.
    pub fn disarm_all(&mut self) {
        for track in self.tasks.values_mut() {
            track.due = None;
            track.full = false;
        }
    }

    /// The user acted on the task, it completed, or it was removed.
    pub fn forget(&mut self, id: u64) {
        self.tasks.remove(&id);
    }

    pub fn is_pending(&self, id: u64) -> bool {
        self.due_at(id).is_some()
    }

    /// Tasks with a retry pending.
    pub fn pending(&self) -> Vec<u64> {
        let waiting = self.tasks.iter().filter(|(_, track)| track.due.is_some());
        waiting.map(|(id, _)| *id).collect()
    }

    /// Whether any task has failed and is not done yet.
    pub fn is_tracking(&self) -> bool {
        !self.tasks.is_empty()
    }

    /// When a pending retry of `id` starts.
    pub fn due_at(&self, id: u64) -> Option<Instant> {
        self.tasks.get(&id)?.due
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
            assert_eq!(
                r.on_failure(7, FailureClass::Transport, true, 0, now),
                Some(n)
            );
            assert!(r
                .take_due(now + AUTO_RETRY_DELAY - Duration::from_millis(1))
                .is_empty());
            now += AUTO_RETRY_DELAY;
            assert_eq!(r.take_due(now), vec![(7, n)]);
            assert!(!r.is_pending(7));
        }
        assert_eq!(r.on_failure(7, FailureClass::Transport, true, 0, now), None);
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
            assert_eq!(r.on_failure(1, class, true, 0, now), None, "{class:?}");
        }
        assert_eq!(
            r.on_failure(1, FailureClass::Transport, false, 0, now),
            None
        );
        assert!(r.take_due(now + AUTO_RETRY_DELAY).is_empty());
    }

    #[test]
    fn a_full_disk_is_asked_now_and_then_until_it_has_room() {
        let mut r = AutoRetry::default();
        let now = Instant::now();
        r.wait_for_room(5, 100);
        assert!(!r.is_pending(5));
        assert_eq!(r.rooms_to_ask(now), vec![5]);
        assert!(r.rooms_to_ask(now + ROOM / 2).is_empty());
        assert_eq!(r.rooms_to_ask(now + ROOM), vec![5]);
        r.has_room(5, now + ROOM);
        assert_eq!(r.take_due(now + ROOM), vec![(5, 1)]);
        assert!(r.rooms_to_ask(now + ROOM * 3).is_empty());
        r.wait_for_room(5, 100);
        r.forget(5);
        assert!(r.rooms_to_ask(now + ROOM * 5).is_empty());
    }

    #[test]
    fn a_user_action_drops_the_pending_retry_and_resets_the_count() {
        let mut r = AutoRetry::default();
        let mut now = Instant::now();
        r.on_failure(3, FailureClass::Transport, true, 0, now);
        now += AUTO_RETRY_DELAY;
        assert_eq!(r.take_due(now), vec![(3, 1)]);
        r.on_failure(3, FailureClass::Transport, true, 0, now);
        r.forget(3);
        assert!(r.take_due(now + AUTO_RETRY_DELAY).is_empty());
        assert_eq!(
            r.on_failure(3, FailureClass::Transport, true, 0, now),
            Some(1)
        );
    }

    #[test]
    fn turning_the_setting_off_disarms_pending_retries() {
        let mut r = AutoRetry::default();
        let now = Instant::now();
        r.on_failure(1, FailureClass::Transport, true, 0, now);
        r.on_failure(2, FailureClass::Transport, true, 0, now);
        r.disarm_all();
        assert!(r.take_due(now + AUTO_RETRY_DELAY).is_empty());
    }

    #[test]
    fn due_retries_come_out_in_order() {
        let mut r = AutoRetry::default();
        let now = Instant::now();
        r.on_failure(
            9,
            FailureClass::Transport,
            true,
            0,
            now + Duration::from_secs(2),
        );
        r.on_failure(4, FailureClass::Transport, true, 0, now);
        let ids: Vec<u64> = r
            .take_due(now + AUTO_RETRY_DELAY * 2)
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(ids, vec![4, 9]);
    }

    /// Fail `id` and let its retry come due, `n` times. Returns the clock.
    fn burn(r: &mut AutoRetry, id: u64, received: u64, n: u32, mut now: Instant) -> Instant {
        for _ in 0..n {
            assert!(r
                .on_failure(id, FailureClass::Transport, true, received, now)
                .is_some());
            now = r.due_at(id).unwrap();
            assert_eq!(r.take_due(now).len(), 1);
        }
        now
    }

    #[test]
    fn a_file_that_has_begun_waits_for_hours_and_then_stops() {
        let mut r = AutoRetry::default();
        let start = Instant::now();
        let mut now = burn(&mut r, 1, 500, 3, start);
        let mut waits = Vec::new();
        while r
            .on_failure(1, FailureClass::Transport, true, 500, now)
            .is_some()
        {
            let at = r.due_at(1).unwrap();
            waits.push(at.duration_since(now).as_secs());
            now = at;
            r.take_due(now);
        }
        assert_eq!(&waits[..5], &[60, 120, 300, 300, 300]);
        let waited = now.duration_since(start);
        assert!(waited >= WAIT_LIMIT && waited < WAIT_LIMIT + Duration::from_secs(301));
    }

    #[test]
    fn a_link_that_never_answered_waits_only_while_the_internet_is_out() {
        let mut r = AutoRetry::default();
        let mut now = Instant::now();
        r.network(Some(false), now);
        now = burn(&mut r, 1, 0, 6, now);
        r.on_failure(1, FailureClass::Transport, true, 0, now);
        r.network(Some(true), now);
        assert_eq!(
            r.due_at(1),
            Some(now + SETTLE),
            "due as soon as the internet is back"
        );
        now += SETTLE;
        assert_eq!(r.take_due(now), vec![(1, 1)]);
        now = burn(&mut r, 1, 0, 2, now);
        assert_eq!(r.on_failure(1, FailureClass::Transport, true, 0, now), None);
    }

    #[test]
    fn new_bytes_start_the_count_again() {
        let mut r = AutoRetry::default();
        let now = burn(&mut r, 1, 10, 5, Instant::now());
        assert_eq!(
            r.on_failure(1, FailureClass::Transport, true, 11, now),
            Some(1)
        );
        assert_eq!(r.due_at(1), Some(now + AUTO_RETRY_DELAY));
    }

    #[test]
    fn an_unclear_answer_about_the_internet_changes_nothing() {
        let mut r = AutoRetry::default();
        let now = Instant::now();
        r.network(Some(false), now);
        r.on_failure(1, FailureClass::Transport, true, 0, now);
        r.network(None, now);
        assert_eq!(r.due_at(1), Some(now + AUTO_RETRY_DELAY));
        assert_eq!(r.pending(), vec![1]);
    }
}
