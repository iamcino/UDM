//! B2 queue retry policy: bounded, delayed, run-scoped, vetoable.
//!
//! This is the QUEUE's retry-after-failure budget. It is deliberately separate
//! from the transport's existing segment/task retry budget; neither reads the
//! other. Like [`super::schedule`], everything here is a pure function of
//! (policy, now, ledger) with no engine, store or OS access.
//!
//! Two invariants the spec calls out by name:
//!
//! * A refusal is always explicit. Auth, checksum and storage failures return
//!   a named [`GiveUpReason`] rather than silently declining, so they cannot
//!   loop invisibly.
//! * A user Stop or Pause vetoes the whole run, not just the armed timer.

use std::num::NonZeroU32;

use super::schedule::{Revision, Utc};

/// Identifies one run of a queue. A retry armed in an earlier run is void.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RunId(pub u64);

impl RunId {
    pub fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

/// Why a run failed. The caller classifies; this module decides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureClass {
    /// A transport-level failure the queue may retry.
    Transport,
    /// 401 / 403. Retrying cannot fix credentials.
    Auth,
    /// Content did not match its checksum.
    Checksum,
    /// Destination or disk failure.
    Storage,
    /// The user canceled the work.
    Canceled,
}

impl FailureClass {
    pub fn is_retryable(self) -> bool {
        matches!(self, Self::Transport)
    }

    /// Stable label for the UI, so a refusal is never anonymous.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Transport => "transport",
            Self::Auth => "auth",
            Self::Checksum => "checksum",
            Self::Storage => "storage",
            Self::Canceled => "canceled",
        }
    }
}

/// Extra queue attempts beyond the first. There is no unlimited state: zero
/// extra is `None`, and any other value is an explicit bounded count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExtraAttempts {
    #[default]
    None,
    Extra(NonZeroU32),
}

impl ExtraAttempts {
    pub fn count(self) -> u32 {
        match self {
            Self::None => 0,
            Self::Extra(n) => n.get(),
        }
    }
}

/// Upper bound on extra queue attempts, matching the transport budget's range.
pub const MAX_EXTRA_ATTEMPTS: u32 = 100;
/// Upper bound on the retry delay: one day.
pub const MAX_DELAY_SECS: u64 = 86_400;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetryPolicy {
    pub extra: ExtraAttempts,
    /// Constant delay before each extra attempt. Never zero: an immediate
    /// re-arm would be a spin, not a retry.
    pub delay_secs: u64,
    pub revision: Revision,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            extra: ExtraAttempts::None,
            delay_secs: 60,
            revision: Revision(0),
        }
    }
}

impl RetryPolicy {
    pub fn validate(&self) -> Result<(), RetryError> {
        if self.extra.count() > MAX_EXTRA_ATTEMPTS {
            return Err(RetryError::TooManyAttempts(self.extra.count()));
        }
        if self.delay_secs == 0 {
            return Err(RetryError::ZeroDelay);
        }
        if self.delay_secs > MAX_DELAY_SECS {
            return Err(RetryError::DelayTooLong(self.delay_secs));
        }
        Ok(())
    }

    /// Total attempts a task can see, for the UI. The transport budget is
    /// supplied by the caller; this module never reads it.
    pub fn total_possible_attempts(&self, transport_attempts_per_run: u32) -> u64 {
        transport_attempts_per_run as u64 * (1 + self.extra.count() as u64)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RetryError {
    TooManyAttempts(u32),
    ZeroDelay,
    DelayTooLong(u64),
}

impl std::fmt::Display for RetryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooManyAttempts(n) => {
                write!(
                    f,
                    "{n} extra queue attempts exceeds the bound {MAX_EXTRA_ATTEMPTS}"
                )
            }
            Self::ZeroDelay => write!(f, "a queue retry delay must not be zero"),
            Self::DelayTooLong(s) => write!(f, "queue retry delay {s}s exceeds {MAX_DELAY_SECS}s"),
        }
    }
}

impl std::error::Error for RetryError {}

/// An armed retry timer. Carries the run and revision it was armed at, so a
/// stale timer can be recognised without consulting the engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PendingRetry {
    pub due: Utc,
    pub attempt: u32,
    pub run: RunId,
    pub revision: Revision,
}

/// Per-queue retry bookkeeping. Plain data; the caller persists it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RetryLedger {
    pub run: RunId,
    pub extra_used: u32,
    pub pending: Option<PendingRetry>,
    /// Set by user Stop or Pause. Blocks re-arming for the rest of the run.
    pub vetoed: bool,
}

impl RetryLedger {
    /// A new run clears the budget, the timer and the veto.
    pub fn begin_run(&mut self, run: RunId) {
        self.run = run;
        self.extra_used = 0;
        self.pending = None;
        self.vetoed = false;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GiveUpReason {
    NotRetryable(FailureClass),
    BudgetExhausted { used: u32, allowed: u32 },
    UserVeto,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetryDecision {
    Idle,
    /// Arm a timer. The caller owns the actual timer.
    Schedule(PendingRetry),
    /// The armed timer is due and still current: spend one extra attempt.
    Fire {
        attempt: u32,
    },
    /// An armed timer exists but is obsolete. Drop it without retrying.
    Void,
    /// Terminal for this run, with a reason the UI must surface.
    GiveUp(GiveUpReason),
}

#[derive(Clone, Debug)]
pub struct RetryScheduler {
    policy: RetryPolicy,
}

impl RetryScheduler {
    pub fn new(policy: RetryPolicy) -> Result<Self, RetryError> {
        policy.validate()?;
        Ok(Self { policy })
    }

    pub fn policy(&self) -> &RetryPolicy {
        &self.policy
    }

    pub fn revision(&self) -> Revision {
        self.policy.revision
    }

    /// Replace the policy and bump the revision, voiding every armed timer.
    pub fn edit(&mut self, mut policy: RetryPolicy) -> Result<(), RetryError> {
        policy.validate()?;
        policy.revision = self.policy.revision.next();
        self.policy = policy;
        Ok(())
    }

    pub fn timer_is_current(&self, armed: Revision) -> bool {
        armed == self.policy.revision
    }

    /// Next retry instant for the UI, or `None` when nothing is armed.
    pub fn next_retry(&self, ledger: &RetryLedger) -> Option<Utc> {
        ledger
            .pending
            .filter(|p| self.timer_is_current(p.revision) && p.run == ledger.run && !ledger.vetoed)
            .map(|p| p.due)
    }

    /// A run failed. Decide whether to arm an extra attempt.
    pub fn on_failure(
        &self,
        now: Utc,
        class: FailureClass,
        ledger: &mut RetryLedger,
    ) -> RetryDecision {
        ledger.pending = None;
        if !class.is_retryable() {
            return RetryDecision::GiveUp(GiveUpReason::NotRetryable(class));
        }
        if ledger.vetoed {
            return RetryDecision::GiveUp(GiveUpReason::UserVeto);
        }
        let allowed = self.policy.extra.count();
        if ledger.extra_used >= allowed {
            return RetryDecision::GiveUp(GiveUpReason::BudgetExhausted {
                used: ledger.extra_used,
                allowed,
            });
        }
        let pending = PendingRetry {
            due: now.saturating_add(self.policy.delay_secs as i64),
            attempt: ledger.extra_used + 1,
            run: ledger.run,
            revision: self.policy.revision,
        };
        ledger.pending = Some(pending);
        RetryDecision::Schedule(pending)
    }

    /// A timer fired. Spend the attempt only if it is still current.
    pub fn on_timer(&self, now: Utc, ledger: &mut RetryLedger) -> RetryDecision {
        let Some(p) = ledger.pending else {
            return RetryDecision::Idle;
        };
        if !self.timer_is_current(p.revision) || p.run != ledger.run || ledger.vetoed {
            ledger.pending = None;
            return RetryDecision::Void;
        }
        if now < p.due {
            return RetryDecision::Idle;
        }
        ledger.pending = None;
        ledger.extra_used = p.attempt;
        RetryDecision::Fire { attempt: p.attempt }
    }

    /// User Stop or Pause: cancel the timer AND veto the rest of the run.
    pub fn on_user_interrupt(&self, ledger: &mut RetryLedger) {
        ledger.pending = None;
        ledger.vetoed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn extra(n: u32) -> ExtraAttempts {
        ExtraAttempts::Extra(NonZeroU32::new(n).unwrap())
    }

    fn policy(n: u32, delay: u64) -> RetryPolicy {
        RetryPolicy {
            extra: extra(n),
            delay_secs: delay,
            revision: Revision(0),
        }
    }

    fn ledger() -> RetryLedger {
        RetryLedger {
            run: RunId(7),
            ..RetryLedger::default()
        }
    }

    #[test]
    fn the_default_policy_grants_zero_extra_attempts() {
        let s = RetryScheduler::new(RetryPolicy::default()).unwrap();
        let mut l = ledger();
        assert_eq!(s.policy().extra, ExtraAttempts::None);
        assert_eq!(
            s.on_failure(1000, FailureClass::Transport, &mut l),
            RetryDecision::GiveUp(GiveUpReason::BudgetExhausted {
                used: 0,
                allowed: 0
            })
        );
        assert_eq!(l.pending, None);
        assert_eq!(s.next_retry(&l), None);
    }

    #[test]
    fn a_bounded_budget_arms_exactly_that_many_extra_attempts() {
        let s = RetryScheduler::new(policy(3, 60)).unwrap();
        let mut l = ledger();
        let mut now = 1000;
        for attempt in 1..=3u32 {
            let d = s.on_failure(now, FailureClass::Transport, &mut l);
            let RetryDecision::Schedule(p) = d else {
                panic!("attempt {attempt} should be scheduled, got {d:?}");
            };
            assert_eq!(p.attempt, attempt);
            assert_eq!(p.due, now + 60);
            assert_eq!(p.run, RunId(7));
            assert_eq!(s.next_retry(&l), Some(now + 60));
            now = p.due;
            assert_eq!(s.on_timer(now, &mut l), RetryDecision::Fire { attempt });
            assert_eq!(l.extra_used, attempt);
        }
        assert_eq!(
            s.on_failure(now, FailureClass::Transport, &mut l),
            RetryDecision::GiveUp(GiveUpReason::BudgetExhausted {
                used: 3,
                allowed: 3
            })
        );
    }

    #[test]
    fn a_timer_does_not_fire_before_it_is_due() {
        let s = RetryScheduler::new(policy(2, 60)).unwrap();
        let mut l = ledger();
        s.on_failure(1000, FailureClass::Transport, &mut l);
        for now in [1000, 1030, 1059] {
            assert_eq!(s.on_timer(now, &mut l), RetryDecision::Idle);
            assert_eq!(l.extra_used, 0);
        }
        assert_eq!(s.on_timer(1060, &mut l), RetryDecision::Fire { attempt: 1 });
    }

    #[test]
    fn auth_checksum_storage_and_cancel_refuse_with_a_named_reason() {
        let s = RetryScheduler::new(policy(5, 60)).unwrap();
        for class in [
            FailureClass::Auth,
            FailureClass::Checksum,
            FailureClass::Storage,
            FailureClass::Canceled,
        ] {
            let mut l = ledger();
            assert_eq!(
                s.on_failure(1000, class, &mut l),
                RetryDecision::GiveUp(GiveUpReason::NotRetryable(class)),
                "{} must not be retried",
                class.as_str()
            );
            assert_eq!(l.pending, None, "{} armed a timer", class.as_str());
            assert_eq!(l.extra_used, 0);
            assert!(!class.as_str().is_empty(), "a refusal must be nameable");
        }
    }

    #[test]
    fn a_refusal_does_not_consume_the_budget() {
        let s = RetryScheduler::new(policy(1, 60)).unwrap();
        let mut l = ledger();
        for _ in 0..10 {
            s.on_failure(1000, FailureClass::Auth, &mut l);
        }
        // The transport budget is still intact after ten auth refusals.
        let RetryDecision::Schedule(p) = s.on_failure(1000, FailureClass::Transport, &mut l) else {
            panic!("auth refusals ate the queue budget");
        };
        assert_eq!(p.attempt, 1);
    }

    #[test]
    fn a_user_stop_cancels_the_timer_and_vetoes_the_rest_of_the_run() {
        let s = RetryScheduler::new(policy(5, 60)).unwrap();
        let mut l = ledger();
        s.on_failure(1000, FailureClass::Transport, &mut l);
        assert!(l.pending.is_some());
        s.on_user_interrupt(&mut l);
        assert_eq!(l.pending, None);
        assert!(l.vetoed);
        assert_eq!(s.next_retry(&l), None);
        assert_eq!(s.on_timer(1060, &mut l), RetryDecision::Idle);
        // A later failure in the same run must not re-arm.
        for now in [1100, 2000, 5000] {
            assert_eq!(
                s.on_failure(now, FailureClass::Transport, &mut l),
                RetryDecision::GiveUp(GiveUpReason::UserVeto)
            );
            assert_eq!(l.pending, None);
        }
    }

    #[test]
    fn a_new_run_clears_the_veto_the_budget_and_the_timer() {
        let s = RetryScheduler::new(policy(1, 60)).unwrap();
        let mut l = ledger();
        s.on_failure(1000, FailureClass::Transport, &mut l);
        s.on_timer(1060, &mut l);
        s.on_user_interrupt(&mut l);
        assert!(l.vetoed);
        l.begin_run(RunId(8));
        assert!(!l.vetoed);
        assert_eq!(l.extra_used, 0);
        assert_eq!(l.pending, None);
        let RetryDecision::Schedule(p) = s.on_failure(2000, FailureClass::Transport, &mut l) else {
            panic!("a fresh run must get a fresh budget");
        };
        assert_eq!(p.run, RunId(8));
        assert_eq!(p.attempt, 1);
    }

    #[test]
    fn a_timer_from_an_earlier_run_is_void() {
        let s = RetryScheduler::new(policy(3, 60)).unwrap();
        let mut l = ledger();
        s.on_failure(1000, FailureClass::Transport, &mut l);
        let stale = l.pending.unwrap();
        // The queue moved on without clearing the timer.
        l.run = RunId(8);
        l.pending = Some(stale);
        assert_eq!(s.on_timer(1060, &mut l), RetryDecision::Void);
        assert_eq!(l.pending, None);
        assert_eq!(l.extra_used, 0, "a void timer must not spend an attempt");
        assert_eq!(s.next_retry(&l), None);
    }

    #[test]
    fn a_policy_edit_voids_every_timer_armed_at_the_old_revision() {
        let mut s = RetryScheduler::new(policy(3, 60)).unwrap();
        let mut l = ledger();
        s.on_failure(1000, FailureClass::Transport, &mut l);
        let armed = s.revision();
        assert!(s.timer_is_current(armed));
        assert_eq!(s.next_retry(&l), Some(1060));
        s.edit(policy(3, 120)).unwrap();
        assert!(!s.timer_is_current(armed));
        assert_eq!(
            s.next_retry(&l),
            None,
            "a stale timer must not be shown as next retry"
        );
        assert_eq!(s.on_timer(1060, &mut l), RetryDecision::Void);
        assert_eq!(l.extra_used, 0);
    }

    #[test]
    fn rapid_revision_churn_never_leaves_a_current_stale_timer() {
        let mut s = RetryScheduler::new(policy(3, 60)).unwrap();
        let mut l = ledger();
        for i in 0..50u64 {
            s.on_failure(1000 + i as i64, FailureClass::Transport, &mut l);
            let armed = s.revision();
            s.edit(policy(3, 60 + i)).unwrap();
            assert!(!s.timer_is_current(armed));
            assert_eq!(s.on_timer(5000, &mut l), RetryDecision::Void);
            assert_eq!(l.extra_used, 0);
        }
    }

    #[test]
    fn a_rejected_edit_leaves_the_policy_and_revision_untouched() {
        let mut s = RetryScheduler::new(policy(3, 60)).unwrap();
        let before = s.policy().clone();
        assert_eq!(s.edit(policy(3, 0)), Err(RetryError::ZeroDelay));
        assert_eq!(s.policy(), &before);
        assert_eq!(
            s.edit(policy(MAX_EXTRA_ATTEMPTS + 1, 60)),
            Err(RetryError::TooManyAttempts(MAX_EXTRA_ATTEMPTS + 1))
        );
        assert_eq!(s.policy(), &before);
    }

    #[test]
    fn invalid_policies_are_refused_rather_than_coerced() {
        assert_eq!(policy(3, 0).validate(), Err(RetryError::ZeroDelay));
        assert_eq!(
            policy(3, MAX_DELAY_SECS + 1).validate(),
            Err(RetryError::DelayTooLong(MAX_DELAY_SECS + 1))
        );
        assert_eq!(
            policy(MAX_EXTRA_ATTEMPTS + 1, 60).validate(),
            Err(RetryError::TooManyAttempts(MAX_EXTRA_ATTEMPTS + 1))
        );
        assert!(policy(MAX_EXTRA_ATTEMPTS, MAX_DELAY_SECS)
            .validate()
            .is_ok());
        assert!(RetryPolicy::default().validate().is_ok());
    }

    #[test]
    fn zero_extra_is_a_tagged_state_and_not_an_unlimited_budget() {
        assert_eq!(ExtraAttempts::None.count(), 0);
        assert_eq!(extra(1).count(), 1);
        assert_eq!(extra(MAX_EXTRA_ATTEMPTS).count(), MAX_EXTRA_ATTEMPTS);
        // There is no unlimited variant; the enum has exactly two arms.
        let s = RetryScheduler::new(RetryPolicy::default()).unwrap();
        let mut l = ledger();
        for _ in 0..20 {
            assert!(matches!(
                s.on_failure(1000, FailureClass::Transport, &mut l),
                RetryDecision::GiveUp(GiveUpReason::BudgetExhausted { allowed: 0, .. })
            ));
        }
    }

    #[test]
    fn total_attempts_reports_both_budgets_without_reading_the_transport() {
        let s = RetryScheduler::new(policy(2, 60)).unwrap();
        // 3 transport attempts per run x (1 + 2 extra queue runs) = 9.
        assert_eq!(s.policy().total_possible_attempts(3), 9);
        assert_eq!(s.policy().total_possible_attempts(1), 3);
        assert_eq!(s.policy().total_possible_attempts(0), 0);
        let d = RetryScheduler::new(RetryPolicy::default()).unwrap();
        assert_eq!(d.policy().total_possible_attempts(4), 4);
    }

    #[test]
    fn a_second_failure_before_the_timer_fires_replaces_it_without_spending() {
        let s = RetryScheduler::new(policy(2, 60)).unwrap();
        let mut l = ledger();
        let RetryDecision::Schedule(first) = s.on_failure(1000, FailureClass::Transport, &mut l)
        else {
            panic!("first failure should arm");
        };
        let RetryDecision::Schedule(second) = s.on_failure(1010, FailureClass::Transport, &mut l)
        else {
            panic!("second failure should re-arm");
        };
        assert_eq!(first.attempt, second.attempt, "no attempt was spent yet");
        assert_eq!(second.due, 1070);
        assert_eq!(l.extra_used, 0);
        assert_eq!(s.on_timer(1070, &mut l), RetryDecision::Fire { attempt: 1 });
        assert_eq!(l.extra_used, 1);
    }

    #[test]
    fn an_idle_timer_tick_is_a_no_op() {
        let s = RetryScheduler::new(policy(2, 60)).unwrap();
        let mut l = ledger();
        assert_eq!(s.on_timer(1000, &mut l), RetryDecision::Idle);
        assert_eq!(l, ledger());
    }
}
