//! B2 completion: arm start/stop from the pure evaluator, and arm a queue
//! retry only for a transient [`FailureClass`].
//!
//! Nothing here touches the engine or the store, and nothing asks the OS to
//! wake the machine. The caller persists [`ScheduleSnapshot`] and
//! [`RetryLedger`]. After sleep or a restart those values plus the current
//! clock are the whole input: an armed due-instant is not stored, so a window
//! the machine slept through is not replayed. A queue retry that was already
//! due is different: it is still owed, and it fires once from the persisted
//! ledger.
//!
//! [`super::queue_run`] is the caller for queues: it owns the stored rows and
//! hands every decision to the managed queue it belongs to.

use super::retry::{FailureClass, RetryDecision, RetryLedger, RetryScheduler};
use super::schedule::{
    local_minute, next_local_minute_boundary, Decision, FixedZone, Ledger, LocalMinute, Policy,
    ScheduleError, Scheduler, SystemZone, Utc, Window, WindowsZoneRule, Zone,
};

/// The zone captured with a policy. A Windows rule resolves DST. The fixed
/// stamp is the documented non-Windows fallback and the test double.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ZoneStamp {
    Fixed(FixedZone),
    Windows(WindowsZoneRule),
    /// Not a stamp but the computer's current zone, asked at every reading.
    System(SystemZone),
}

impl Zone for ZoneStamp {
    fn offset_at(&self, utc: Utc) -> i32 {
        match self {
            Self::Fixed(zone) => zone.offset_at(utc),
            Self::Windows(zone) => zone.offset_at(utc),
            Self::System(zone) => zone.offset_at(utc),
        }
    }

    fn resolve(&self, local: super::schedule::Naive) -> super::schedule::Resolution {
        match self {
            Self::Fixed(zone) => zone.resolve(local),
            Self::Windows(zone) => zone.resolve(local),
            Self::System(zone) => zone.resolve(local),
        }
    }
}

/// Everything a restart is allowed to reload. There is no armed instant here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScheduleSnapshot {
    pub policy: Policy,
    pub ledger: Ledger,
    pub zone: ZoneStamp,
}

/// Start/stop arming for one queue schedule.
#[derive(Clone, Debug)]
pub struct ScheduleArm {
    scheduler: Scheduler,
    ledger: Ledger,
    zone: ZoneStamp,
    /// The local minute already reconciled. Absent after [`Self::restore`],
    /// so the first tick recomputes instead of trusting a dead timer.
    last_minute: Option<LocalMinute>,
}

impl ScheduleArm {
    pub fn new(policy: Policy, zone: ZoneStamp) -> Result<Self, ScheduleError> {
        Ok(Self {
            scheduler: Scheduler::new(policy)?,
            ledger: Ledger::default(),
            zone,
            last_minute: None,
        })
    }

    pub fn snapshot(&self) -> ScheduleSnapshot {
        ScheduleSnapshot {
            policy: self.scheduler.policy().clone(),
            ledger: self.ledger,
            zone: self.zone.clone(),
        }
    }

    /// Rebuild from persisted state. The minute cursor starts empty, so the
    /// next tick reconciles even when the wall minute matches the one that
    /// died with the process.
    pub fn restore(snapshot: ScheduleSnapshot) -> Result<Self, ScheduleError> {
        Ok(Self {
            scheduler: Scheduler::new(snapshot.policy)?,
            ledger: snapshot.ledger,
            zone: snapshot.zone,
            last_minute: None,
        })
    }

    pub fn ledger(&self) -> Ledger {
        self.ledger
    }

    /// Next local minute boundary. Callers wait until then; they do not poll
    /// inside the minute, and they do not register an OS wake.
    pub fn next_wake(&self, now: Utc) -> Utc {
        next_local_minute_boundary(&self.zone, now)
    }

    /// Reconcile when the local minute changes. A repeat tick inside the same
    /// minute, including the second reading of a minute we already answered,
    /// returns [`Decision::Idle`] without consulting the ledger again.
    pub fn on_minute(&mut self, now: Utc) -> Decision {
        let minute = local_minute(&self.zone, now);
        if self.last_minute == Some(minute) {
            return Decision::Idle;
        }
        self.last_minute = Some(minute);
        self.scheduler.reconcile(&self.zone, now, self.ledger)
    }

    /// The caller applied the decision. Until this, a later minute recomputes
    /// the same start from the still-empty ledger.
    pub fn accept(&mut self, decision: Decision) {
        match decision {
            Decision::Start { key, .. } => {
                self.ledger.running = Some(key);
                self.ledger.last_fired = Some(key);
            }
            Decision::Stop { key } => {
                if self.ledger.running == Some(key) {
                    self.ledger.running = None;
                }
            }
            Decision::Idle => {}
        }
    }

    /// A user Stop. The occurrence stays in `last_fired`, so a later tick
    /// cannot start it again. This does not touch the retry ledger; the
    /// caller also vetoes that run.
    pub fn user_stop(&mut self) {
        if let Some(key) = self.ledger.running {
            self.ledger.running = None;
            self.ledger.last_fired = Some(key);
        }
    }
}

impl ScheduleArm {
    pub fn policy(&self) -> &Policy {
        self.scheduler.policy()
    }

    pub fn next_window(&self, now: Utc) -> Option<Window> {
        self.scheduler.next_window(&self.zone, now)
    }

    /// The window that is running, when it has an end.
    pub fn running_until(&self, now: Utc) -> Option<Utc> {
        self.ledger.running?;
        self.scheduler.active_window(&self.zone, now)?.end
    }

    /// The person edited the plan at `now`. What already ran stays known, so
    /// an edit never starts the same occurrence twice.
    ///
    /// A plan with no end has a window that never closes, so its last start,
    /// perhaps yesterday's, would look current. The person asked for the next
    /// one: that old start counts as done. Turning the plan off leaves a run
    /// in progress alone.
    pub fn edit(&mut self, policy: Policy, now: Utc) -> Result<(), ScheduleError> {
        self.scheduler.edit(policy)?;
        self.last_minute = None;
        if self.scheduler.policy().rule == super::schedule::Rule::Disabled {
            self.ledger.running = None;
        } else if let Some(window) = self.scheduler.active_window(&self.zone, now) {
            if window.end.is_none() {
                self.ledger.last_fired = Some(window.key);
            }
        }
        Ok(())
    }

    /// The person started the queue by hand. Inside a window that ends, the
    /// run still stops at that end.
    pub fn user_start(&mut self, now: Utc) {
        if let Some(window) = self.scheduler.active_window(&self.zone, now) {
            if window.end.is_some() {
                self.ledger.running = Some(window.key);
                self.ledger.last_fired = Some(window.key);
            }
        }
    }

    /// UDM was closed while this run was going. Returns whether the run is
    /// still due at `now`; if not, it is over and the queue must close.
    pub fn resume_after_restart(&mut self, now: Utc) -> bool {
        let Some(key) = self.ledger.running else {
            return true;
        };
        let due = self
            .scheduler
            .active_window(&self.zone, now)
            .is_some_and(|window| window.key == key);
        if due {
            self.ledger = Ledger::default();
        } else {
            self.ledger.running = None;
        }
        due
    }
}

/// Arm a queue retry from a real engine error.
///
/// The class comes from [`FailureClass::of`]. Only [`FailureClass::Transport`]
/// is transient, so auth, checksum, storage, cancel and permanent failures
/// return a named refusal and do not spend the budget.
pub fn arm_queue_retry(
    scheduler: &RetryScheduler,
    now: Utc,
    err: &crate::error::Error,
    ledger: &mut RetryLedger,
) -> RetryDecision {
    scheduler.on_failure(now, FailureClass::of(err), ledger)
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU32;

    use super::*;
    use crate::engine::retry::{
        ExtraAttempts, GiveUpReason, RetryDecision, RetryLedger, RetryPolicy, RunId,
    };
    use crate::engine::schedule::{
        LocalDate, LocalTime, Naive, OccurrenceKey, Resolution, Revision, Rule, WeekdaySet,
        ZoneTransition,
    };
    use crate::error::Error;

    fn naive(y: i32, m: u32, d: u32, h: u32, min: u32) -> Naive {
        Naive(
            LocalDate::new(y, m, d).unwrap(),
            LocalTime::new(h, min).unwrap(),
        )
    }

    fn utc(y: i32, m: u32, d: u32, h: u32, min: u32) -> Utc {
        match (FixedZone { offset: 0 }).resolve(naive(y, m, d, h, min)) {
            Resolution::Unique(t) => t,
            other => panic!("fixed zone must be unique, got {other:?}"),
        }
    }

    fn window(days: &[u32], start_h: u32, start_m: u32, stop_h: u32, stop_m: u32) -> Policy {
        Policy {
            rule: Rule::Weekly {
                days: WeekdaySet::from_days(days.iter().copied()).unwrap(),
                at: LocalTime::new(start_h, start_m).unwrap(),
            },
            stop: Some(LocalTime::new(stop_h, stop_m).unwrap()),
            ..Policy::default()
        }
    }

    fn utc_zone() -> ZoneStamp {
        ZoneStamp::Fixed(FixedZone { offset: 0 })
    }

    fn arm(policy: Policy) -> ScheduleArm {
        ScheduleArm::new(policy, utc_zone()).unwrap()
    }

    fn transition(month: u16, occurrence: u16, hour: u16) -> ZoneTransition {
        ZoneTransition {
            month,
            day_of_week: 0,
            occurrence,
            hour,
            minute: 0,
        }
    }

    fn eastern() -> ZoneStamp {
        ZoneStamp::Windows(WindowsZoneRule {
            key_name: "Eastern Standard Time".into(),
            bias_minutes: 300,
            standard_bias_minutes: 0,
            daylight_bias_minutes: -60,
            standard: transition(11, 1, 2),
            daylight: transition(3, 2, 2),
            daylight_disabled: false,
        })
    }

    fn retry_scheduler() -> RetryScheduler {
        RetryScheduler::new(RetryPolicy {
            extra: ExtraAttempts::Extra(NonZeroU32::new(2).unwrap()),
            delay_secs: 60,
            revision: Revision(0),
        })
        .unwrap()
    }

    fn retry_ledger() -> RetryLedger {
        RetryLedger {
            run: RunId(3),
            ..RetryLedger::default()
        }
    }

    #[test]
    fn a_start_minute_arms_once_and_the_same_minute_does_not_arm_again() {
        let mut armed = arm(window(&[4], 9, 0, 10, 0));
        let start = utc(2026, 12, 3, 9, 0);
        let key = OccurrenceKey(naive(2026, 12, 3, 9, 0));
        let decision = armed.on_minute(start);
        assert_eq!(
            decision,
            Decision::Start {
                key,
                end: Some(utc(2026, 12, 3, 10, 0))
            }
        );
        assert_eq!(armed.on_minute(start + 45), Decision::Idle);
        // Not accepted yet: the next minute recomputes the same start.
        assert_eq!(armed.on_minute(start + 60), decision);
        armed.accept(decision);
        assert_eq!(armed.on_minute(start + 120), Decision::Idle);
    }

    #[test]
    fn a_stop_minute_arms_stop_and_accepting_it_closes_the_run() {
        let mut armed = arm(window(&[4], 9, 0, 10, 0));
        let start = armed.on_minute(utc(2026, 12, 3, 9, 0));
        armed.accept(start);
        let stop = armed.on_minute(utc(2026, 12, 3, 10, 0));
        assert_eq!(
            stop,
            Decision::Stop {
                key: OccurrenceKey(naive(2026, 12, 3, 9, 0))
            }
        );
        armed.accept(stop);
        assert!(armed.ledger().running.is_none());
        assert_eq!(armed.on_minute(utc(2026, 12, 3, 10, 1)), Decision::Idle);
    }

    #[test]
    fn sleeping_through_a_window_recomputes_idle_from_the_persisted_snapshot() {
        let mut armed = arm(window(&[4], 9, 0, 10, 0));
        assert_eq!(armed.on_minute(utc(2026, 12, 3, 8, 0)), Decision::Idle);
        let persisted = armed.snapshot();
        let mut restored = ScheduleArm::restore(persisted).unwrap();
        assert_eq!(restored.on_minute(utc(2026, 12, 3, 15, 0)), Decision::Idle);
        assert_eq!(
            restored.on_minute(utc(2026, 12, 10, 9, 0)),
            Decision::Start {
                key: OccurrenceKey(naive(2026, 12, 10, 9, 0)),
                end: Some(utc(2026, 12, 10, 10, 0))
            }
        );
    }

    #[test]
    fn waking_inside_a_window_recomputes_one_start_from_the_persisted_snapshot() {
        let persisted = arm(window(&[4], 9, 0, 17, 0)).snapshot();
        let mut restored = ScheduleArm::restore(persisted).unwrap();
        let wake = utc(2026, 12, 3, 12, 0);
        let decision = restored.on_minute(wake);
        assert_eq!(
            decision,
            Decision::Start {
                key: OccurrenceKey(naive(2026, 12, 3, 9, 0)),
                end: Some(utc(2026, 12, 3, 17, 0))
            }
        );
        restored.accept(decision);
        let again = restored.snapshot();
        let mut second = ScheduleArm::restore(again).unwrap();
        assert_eq!(second.on_minute(wake + 60), Decision::Idle);
    }

    #[test]
    fn a_restart_with_last_fired_persisted_does_not_start_again() {
        let mut armed = arm(window(&[4], 9, 0, 17, 0));
        let decision = armed.on_minute(utc(2026, 12, 3, 9, 0));
        armed.accept(decision);
        let persisted = armed.snapshot();
        let mut restored = ScheduleArm::restore(persisted).unwrap();
        assert_eq!(restored.on_minute(utc(2026, 12, 3, 9, 30)), Decision::Idle);
    }

    #[test]
    fn an_overnight_restart_stops_at_the_persisted_window_end() {
        let mut armed = arm(window(&[4], 23, 0, 6, 0));
        let decision = armed.on_minute(utc(2026, 12, 3, 23, 0));
        armed.accept(decision);
        let persisted = armed.snapshot();
        let mut inside = ScheduleArm::restore(persisted.clone()).unwrap();
        assert_eq!(inside.on_minute(utc(2026, 12, 4, 2, 0)), Decision::Idle);
        let mut ended = ScheduleArm::restore(persisted).unwrap();
        assert_eq!(
            ended.on_minute(utc(2026, 12, 4, 6, 0)),
            Decision::Stop {
                key: OccurrenceKey(naive(2026, 12, 3, 23, 0))
            }
        );
    }

    #[test]
    fn a_user_stop_survives_restart_and_is_not_started_again() {
        let mut policy = window(&[4], 9, 0, 17, 0);
        policy.stop = None;
        let mut armed = arm(policy);
        let decision = armed.on_minute(utc(2026, 12, 3, 9, 0));
        armed.accept(decision);
        armed.user_stop();
        let mut restored = ScheduleArm::restore(armed.snapshot()).unwrap();
        assert_eq!(restored.on_minute(utc(2026, 12, 3, 15, 0)), Decision::Idle);
    }

    #[test]
    fn the_next_wake_is_the_next_local_minute_and_not_a_sub_minute_spin() {
        let armed = arm(window(&[4], 9, 0, 10, 0));
        let now = utc(2026, 12, 3, 8, 0) + 30;
        assert_eq!(armed.next_wake(now), utc(2026, 12, 3, 8, 1));
        assert_eq!(
            next_local_minute_boundary(&FixedZone { offset: 0 }, utc(2026, 12, 3, 9, 0)),
            utc(2026, 12, 3, 9, 1)
        );
        let seoul = FixedZone { offset: 25_200 };
        assert_eq!(
            next_local_minute_boundary(&seoul, utc(2026, 12, 3, 2, 0) + 30),
            utc(2026, 12, 3, 2, 1)
        );
    }

    #[test]
    fn a_spring_gap_minute_boundary_lands_on_the_resume_instant() {
        let zone = eastern();
        let now = utc(2026, 3, 8, 6, 59) + 30;
        assert_eq!(
            next_local_minute_boundary(&zone, now),
            utc(2026, 3, 8, 7, 0)
        );
        let mut armed = ScheduleArm::new(window(&[0], 2, 30, 3, 30), zone).unwrap();
        assert_eq!(armed.on_minute(utc(2026, 3, 8, 7, 0)), Decision::Idle);
    }

    #[test]
    fn a_repeated_hour_second_pass_is_its_own_minute_and_does_not_restart() {
        let mut armed = ScheduleArm::new(
            Policy {
                rule: Rule::Weekly {
                    days: WeekdaySet::from_days([0]).unwrap(),
                    at: LocalTime::new(1, 30).unwrap(),
                },
                ..Policy::default()
            },
            eastern(),
        )
        .unwrap();
        let earlier = utc(2026, 11, 1, 5, 30);
        let later = utc(2026, 11, 1, 6, 30);
        let first = armed.on_minute(earlier);
        let key = OccurrenceKey(naive(2026, 11, 1, 1, 30));
        assert_eq!(first, Decision::Start { key, end: None });
        // Distinct offset, so this is not the same minute gate. The ledger
        // is still empty, and the open window still contains the second pass.
        assert_eq!(armed.on_minute(later), Decision::Start { key, end: None });
        armed.accept(first);
        assert_eq!(armed.on_minute(later + 60), Decision::Idle);
    }

    #[test]
    fn recomputation_uses_the_persisted_zone_rule() {
        let mut policy = window(&[4], 9, 0, 17, 0);
        policy.zone_id = "Tokyo Standard Time".into();
        let zone = ZoneStamp::Fixed(FixedZone { offset: 32_400 });
        let persisted = ScheduleArm::new(policy, zone).unwrap().snapshot();
        assert_eq!(persisted.policy.zone_id, "Tokyo Standard Time");
        let mut restored = ScheduleArm::restore(persisted).unwrap();
        // 00:30 UTC is 09:30 in UTC+9. Offset 0 would still be idle.
        assert_eq!(
            restored.on_minute(utc(2026, 12, 3, 0, 30)),
            Decision::Start {
                key: OccurrenceKey(naive(2026, 12, 3, 9, 0)),
                end: Some(utc(2026, 12, 3, 8, 0))
            }
        );
    }

    #[test]
    fn only_a_transient_failure_arms_a_queue_retry() {
        let scheduler = retry_scheduler();
        let transient = [
            Error::Timeout { secs: 5 },
            Error::Connect("reset".into()),
            Error::HttpStatus {
                status: 503,
                url: "https://example.test/a".into(),
                retry_after: None,
            },
        ];
        for err in transient {
            let mut ledger = retry_ledger();
            let decision = arm_queue_retry(&scheduler, 1_000, &err, &mut ledger);
            match decision {
                RetryDecision::Schedule(pending) => {
                    assert_eq!(pending.due, 1_060);
                    assert_eq!(pending.attempt, 1);
                    assert_eq!(ledger.extra_used, 0);
                }
                other => panic!("{err:?} should arm a retry, got {other:?}"),
            }
        }

        let refused = [
            (
                Error::HttpStatus {
                    status: 401,
                    url: "https://example.test/a".into(),
                    retry_after: None,
                },
                FailureClass::Auth,
            ),
            (
                Error::HttpStatus {
                    status: 403,
                    url: "https://example.test/a".into(),
                    retry_after: None,
                },
                FailureClass::Auth,
            ),
            (
                Error::ChecksumMismatch {
                    algo: "sha256".into(),
                    expected: "aa".into(),
                    actual: "bb".into(),
                },
                FailureClass::Checksum,
            ),
            (
                Error::Io(std::io::Error::other("disk full")),
                FailureClass::Storage,
            ),
            (Error::Storage("full".into()), FailureClass::Storage),
            (Error::Cancelled, FailureClass::Canceled),
            (Error::Tls("handshake".into()), FailureClass::Permanent),
            (
                Error::InvalidUrl("not a url".into()),
                FailureClass::Permanent,
            ),
        ];
        for (err, class) in refused {
            let mut ledger = retry_ledger();
            assert_eq!(
                arm_queue_retry(&scheduler, 1_000, &err, &mut ledger),
                RetryDecision::GiveUp(GiveUpReason::NotRetryable(class)),
                "{err:?}"
            );
            assert_eq!(ledger.pending, None);
            assert_eq!(ledger.extra_used, 0);
        }
    }

    #[test]
    fn a_due_retry_fires_once_from_the_persisted_ledger_after_sleep() {
        let scheduler = retry_scheduler();
        let mut live = retry_ledger();
        let RetryDecision::Schedule(pending) =
            arm_queue_retry(&scheduler, 1_000, &Error::Timeout { secs: 1 }, &mut live)
        else {
            panic!("transport failure should arm");
        };
        let persisted = live;
        let mut restored = persisted;
        assert_eq!(
            scheduler.on_timer(pending.due - 1, &mut restored),
            RetryDecision::Idle
        );
        assert_eq!(
            scheduler.on_timer(2_000, &mut restored),
            RetryDecision::Fire { attempt: 1 }
        );
        assert_eq!(
            scheduler.on_timer(2_060, &mut restored),
            RetryDecision::Idle
        );
    }

    #[test]
    fn a_user_stop_veto_survives_restart_and_blocks_the_retry() {
        let scheduler = retry_scheduler();
        let mut live = retry_ledger();
        scheduler.on_user_interrupt(&mut live);
        let mut restored = live;
        assert_eq!(
            arm_queue_retry(
                &scheduler,
                1_000,
                &Error::Timeout { secs: 1 },
                &mut restored
            ),
            RetryDecision::GiveUp(GiveUpReason::UserVeto)
        );
        assert_eq!(restored.pending, None);
    }
}
