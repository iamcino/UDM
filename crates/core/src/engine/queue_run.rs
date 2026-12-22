//! Running queues for the app: which files wait in a queue, when the queue
//! starts by itself, and when it closes again.
//!
//! [`super::managed`] owns the queue table and the admission journal, and
//! [`super::arming`] decides from a plan and a clock. This module joins them
//! to live tasks. Everything here runs on the supervisor, so a tick and a
//! command never interleave.
//!
//! What a person sees:
//! * Adding a file to a closed queue makes it wait. A transfer that is already
//!   running is not interrupted; it only becomes part of the queue.
//! * A file that waits is not a file the person paused. Only the first kind
//!   starts with the queue.
//! * A run without an end closes the queue once nothing is left to do, so a
//!   file added the next morning waits for the next run.
//! * Quitting UDM during a run keeps the unfinished files waiting. A planned
//!   run whose window is still open continues at the next start of UDM.

use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

use parking_lot::Mutex;

use super::arming::{ScheduleArm, ScheduleSnapshot, ZoneStamp};
use super::managed;
use super::runledger::IntentKind;
use super::schedule::{
    Decision, Ledger, LocalTime, Naive, OccurrenceKey, Policy, Rule, SystemZone, Utc, WeekdaySet,
    Zone,
};
use super::{Event, LogLevel, SharedState};
use crate::error::{Error, Result};
use crate::store::managed::ScheduleRecord;
use crate::store::records::{TaskRecord, TaskState};
use crate::store::Store;

/// When a queue runs by itself, as the person sets it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueuePlan {
    /// Off keeps the times, so turning it on again brings them back.
    pub enabled: bool,
    /// Empty means once: the next time the clock reads `start`.
    pub days: WeekdaySet,
    pub start: LocalTime,
    /// At or before `start` means the next morning.
    pub stop: Option<LocalTime>,
}

/// One queue with everything a screen shows about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueView {
    pub id: u64,
    pub name: String,
    /// The first queue. It cannot be deleted.
    pub main: bool,
    pub cap: Option<u32>,
    /// Open: files in it start as soon as a slot is free.
    pub running: bool,
    /// Member ids in the order they run, finished ones included.
    pub members: Vec<u64>,
    pub plan: Option<QueuePlan>,
    /// The next planned start and end, in local wall time.
    pub next: Option<(Naive, Option<Naive>)>,
    /// The end of the planned run in progress, in local wall time.
    pub until: Option<Naive>,
}

#[derive(Debug)]
struct Entry {
    plan: QueuePlan,
    /// The date a plan without days runs on.
    once: Option<super::schedule::LocalDate>,
    arm: ScheduleArm,
}

#[derive(Debug, Default)]
pub struct QueueRuns {
    plans: Mutex<BTreeMap<u64, Entry>>,
    /// Queues started since UDM opened that close when nothing is left.
    open_runs: Mutex<HashSet<u64>>,
    /// Added to the wall clock. Only a test moves it.
    skew: AtomicI64,
}

pub(crate) fn local_now(now: Utc) -> Naive {
    Naive::at_offset(now, SystemZone.offset_at(now))
}

fn local_at(utc: Utc) -> Naive {
    local_now(utc)
}

fn policy_of(plan: &QueuePlan, once: Option<super::schedule::LocalDate>) -> Policy {
    let rule = if !plan.enabled {
        Rule::Disabled
    } else if !plan.days.is_empty() {
        Rule::Weekly {
            days: plan.days,
            at: plan.start,
        }
    } else {
        match once {
            Some(date) => Rule::Once {
                at: Naive(date, plan.start),
            },
            None => Rule::Disabled,
        }
    };
    Policy {
        stop: if rule == Rule::Disabled {
            None
        } else {
            plan.stop
        },
        rule,
        ..Policy::default()
    }
}

impl QueueRuns {
    /// Read the stored plans. A row this build cannot read is skipped: a plan
    /// must never keep UDM from opening.
    pub fn hydrate(store: &Store) -> Result<Self> {
        let mut plans = BTreeMap::new();
        for (queue, record) in store.load_schedules()? {
            match entry_of(&record) {
                Some(entry) => {
                    plans.insert(queue, entry);
                }
                None => tracing::warn!("the plan of queue {queue} is not readable; ignored"),
            }
        }
        Ok(Self {
            plans: Mutex::new(plans),
            ..Self::default()
        })
    }

    pub fn now(&self) -> Utc {
        crate::util::now_millis().div_euclid(1000) + self.skew.load(Ordering::Relaxed)
    }

    pub fn set_skew(&self, seconds: i64) {
        self.skew.store(seconds, Ordering::Relaxed);
    }

    fn persist(&self, store: &Store, queue: u64) -> Result<()> {
        let plans = self.plans.lock();
        store.save_schedule(queue, plans.get(&queue).map(record_of).as_ref())
    }
}

fn entry_of(record: &ScheduleRecord) -> Option<Entry> {
    let plan = QueuePlan {
        enabled: record.enabled,
        days: WeekdaySet::from_days(record.days.iter().copied()).ok()?,
        start: record.start.parse().ok()?,
        stop: match &record.stop {
            Some(text) => Some(text.parse().ok()?),
            None => None,
        },
    };
    let once = match &record.date {
        Some(text) => Some(text.parse().ok()?),
        None => None,
    };
    let key = |text: &Option<String>| -> Option<Option<OccurrenceKey>> {
        Some(match text {
            Some(text) => Some(OccurrenceKey(text.parse().ok()?)),
            None => None,
        })
    };
    let ledger = Ledger {
        running: key(&record.running)?,
        last_fired: key(&record.last_started)?,
    };
    let arm = ScheduleArm::restore(ScheduleSnapshot {
        policy: policy_of(&plan, once),
        ledger,
        zone: ZoneStamp::System(SystemZone),
    })
    .ok()?;
    Some(Entry { plan, once, arm })
}

fn record_of(entry: &Entry) -> ScheduleRecord {
    let ledger = entry.arm.ledger();
    ScheduleRecord {
        enabled: entry.plan.enabled,
        days: entry.plan.days.days().collect(),
        date: entry.once.map(|date| date.to_string()),
        start: entry.plan.start.to_string(),
        stop: entry.plan.stop.map(|time| time.to_string()),
        running: ledger.running.map(|key| key.0.to_string()),
        last_started: ledger.last_fired.map(|key| key.0.to_string()),
    }
}

pub(crate) fn views(state: &SharedState) -> Vec<QueueView> {
    let main = state.managed.main();
    let plans = state.queue_runs.plans.lock();
    let now = state.queue_runs.now();
    state
        .managed
        .list()
        .into_iter()
        .map(|info| {
            let entry = plans.get(&info.id);
            QueueView {
                main: main == Some(info.id),
                running: info.admitting,
                plan: entry.map(|entry| entry.plan.clone()),
                next: entry
                    .and_then(|entry| entry.arm.next_window(now))
                    .map(|window| (window.key.0, window.end.map(local_at))),
                until: entry
                    .filter(|_| info.admitting)
                    .and_then(|entry| entry.arm.running_until(now))
                    .map(local_at),
                id: info.id,
                name: info.name,
                cap: info.cap,
                members: info.members,
            }
        })
        .collect()
}

/// Files that sit in a closed queue and start with it.
pub(crate) fn waiting(state: &SharedState) -> HashSet<u64> {
    let held = state.managed.held_members();
    let closed: Vec<u64> = state
        .managed
        .list()
        .into_iter()
        .filter(|queue| !queue.admitting)
        .flat_map(|queue| queue.members)
        .collect();
    closed
        .into_iter()
        .filter(|id| {
            state.cell(*id).is_some_and(|cell| match cell.state() {
                TaskState::Queued => true,
                TaskState::Paused => held.contains(id),
                _ => false,
            })
        })
        .collect()
}

/// Bring a stopped member back to where its queue can start it.
fn wait_again(mut record: TaskRecord, open: bool) -> TaskRecord {
    if matches!(record.state, TaskState::Failed | TaskState::Canceled) {
        record.attempts = 0;
        record.representation_restarts = 0;
    }
    record.error = None;
    record.state = if open {
        TaskState::Queued
    } else {
        TaskState::Paused
    };
    record
}

/// Put existing tasks at the end of `queue`, moving them out of another one.
/// Finished files are skipped. Returns how many now belong to the queue.
pub(crate) fn assign(state: &Arc<SharedState>, queue: u64, ids: &[u64]) -> Result<usize> {
    let open = state.managed.is_open(queue)?;
    let _persistence = state.persistence.lock();
    let mut moves = Vec::new();
    let mut records = Vec::new();
    for &id in ids {
        if state.pending_removals.lock().contains_key(&id) {
            continue;
        }
        let Some(cell) = state.cell(id) else { continue };
        let running = cell.running.load(Ordering::Acquire);
        let record = cell.record.read().clone();
        if record.state == TaskState::Completed {
            continue;
        }
        if running || record.state.is_active() {
            moves.push((id, managed::Join::Running));
        } else {
            state.auto_retry.lock().forget(id);
            managed::user_veto(state, id);
            records.push(wait_again(record, open));
            moves.push((
                id,
                if open {
                    managed::Join::Ready
                } else {
                    managed::Join::Waiting
                },
            ));
        }
    }
    if moves.is_empty() {
        return Ok(0);
    }
    state.managed.join(&state.store, queue, &moves, &records)?;
    install(state, &records);
    state.managed.publish(&state.budget);
    Ok(moves.len())
}

/// Take tasks out of their queues. One that was waiting stays stopped, so
/// leaving a queue never starts a download.
pub(crate) fn unassign(state: &Arc<SharedState>, ids: &[u64]) -> Result<()> {
    let _persistence = state.persistence.lock();
    let mut records = Vec::new();
    for &id in ids {
        let Some(cell) = state.cell(id) else { continue };
        let record = cell.record.read().clone();
        if record.state == TaskState::Queued && !cell.running.load(Ordering::Acquire) {
            managed::user_veto(state, id);
            records.push(wait_again(record, false));
        }
    }
    state.managed.leave(&state.store, ids, &records)?;
    install(state, &records);
    state.managed.publish(&state.budget);
    Ok(())
}

fn install(state: &SharedState, records: &[TaskRecord]) {
    managed::install_records(state, records);
    for record in records {
        if let Some(cell) = state.cell(record.id) {
            cell.bump_persist_epoch();
            cell.bump_artifact_revision();
        }
    }
}

/// The person resumed one file of a closed queue. That means "now", not "with
/// the queue", so the file leaves the queue first.
pub(crate) fn leave_if_closed(state: &Arc<SharedState>, id: u64) {
    let Some(queue) = state.managed.queue_of(id) else {
        return;
    };
    if state.managed.is_open(queue).unwrap_or(true) {
        return;
    }
    if let Err(error) = state.managed.leave(&state.store, &[id], &[]) {
        state.log(
            LogLevel::Error,
            format!("#{id} did not leave its queue: {error}"),
        );
        return;
    }
    state.managed.publish(&state.budget);
    state.emit(Event::QueueChanged);
}

/// Open the queue. Members that failed get another try, finished ones leave.
fn run(state: &Arc<SharedState>, queue: u64) -> Result<()> {
    let members = state.managed.members(queue)?;
    let mut finished = Vec::new();
    let mut again = Vec::new();
    for id in members {
        match state.cell(id).map(|cell| cell.state()) {
            Some(TaskState::Completed | TaskState::Canceled) => finished.push(id),
            Some(TaskState::Failed) => again.push(id),
            _ => {}
        }
    }
    {
        let _persistence = state.persistence.lock();
        if !finished.is_empty() {
            state.managed.leave(&state.store, &finished, &[])?;
        }
        let mut records = Vec::new();
        for &id in &again {
            state.auto_retry.lock().forget(id);
            if let Some(cell) = state.cell(id) {
                records.push(wait_again(cell.record.read().clone(), false));
            }
        }
        state.managed.hold(&state.store, &again, &records)?;
        install(state, &records);
        let records = state
            .managed
            .start(&state.store, queue, &managed::views_of(state))?;
        install(state, &records);
    }
    state.queue_runs.open_runs.lock().insert(queue);
    state.managed.publish(&state.budget);
    state.emit(Event::QueueChanged);
    managed::pump(state, None, IntentKind::Start);
    Ok(())
}

fn close(state: &Arc<SharedState>, queue: u64) -> Result<()> {
    state.queue_runs.open_runs.lock().remove(&queue);
    let outcome = managed::stop_live(state, queue).map(|_| ());
    state.emit(Event::QueueChanged);
    outcome
}

pub(crate) fn user_start(state: &Arc<SharedState>, queue: u64) -> Result<()> {
    run(state, queue)?;
    let now = state.queue_runs.now();
    if let Some(entry) = state.queue_runs.plans.lock().get_mut(&queue) {
        entry.arm.user_start(now);
    }
    state.queue_runs.persist(&state.store, queue)
}

pub(crate) fn user_stop(state: &Arc<SharedState>, queue: u64) -> Result<()> {
    if let Some(entry) = state.queue_runs.plans.lock().get_mut(&queue) {
        entry.arm.user_stop();
    }
    state.queue_runs.persist(&state.store, queue)?;
    close(state, queue)
}

/// Make a queue whose files wait. The first call also makes Main.
pub(crate) fn create(state: &Arc<SharedState>, name: Option<&str>) -> Result<u64> {
    let main = match state.managed.main() {
        Some(main) => main,
        None => {
            let main = state.managed.create(&state.store, "Main", None)?;
            state.managed.set_open(&state.store, main, false)?;
            main
        }
    };
    let id = match name {
        None => main,
        Some(name) => {
            let id = state.managed.create(&state.store, name, None)?;
            state.managed.set_open(&state.store, id, false)?;
            id
        }
    };
    state.managed.publish(&state.budget);
    state.emit(Event::QueueChanged);
    Ok(id)
}

pub(crate) fn set_plan(state: &Arc<SharedState>, queue: u64, plan: QueuePlan) -> Result<()> {
    state.managed.is_open(queue)?;
    let now = state.queue_runs.now();
    let once = plan
        .days
        .is_empty()
        .then(|| local_now(now).next_at(plan.start).0);
    let policy = policy_of(&plan, once);
    let refuse = |error: super::schedule::ScheduleError| Error::Other(error.to_string());
    {
        let mut plans = state.queue_runs.plans.lock();
        match plans.get_mut(&queue) {
            Some(entry) => {
                entry.arm.edit(policy, now).map_err(refuse)?;
                entry.plan = plan;
                entry.once = once;
            }
            None => {
                let zone = ZoneStamp::System(SystemZone);
                let mut arm = ScheduleArm::new(Policy::default(), zone).map_err(refuse)?;
                arm.edit(policy, now).map_err(refuse)?;
                plans.insert(queue, Entry { plan, once, arm });
            }
        }
    }
    state.queue_runs.persist(&state.store, queue)?;
    state.emit(Event::QueueChanged);
    Ok(())
}

pub(crate) fn forget_queue(state: &SharedState, queue: u64) {
    state.queue_runs.plans.lock().remove(&queue);
    state.queue_runs.open_runs.lock().remove(&queue);
    if let Err(error) = state.queue_runs.persist(&state.store, queue) {
        state.log(
            LogLevel::Warn,
            format!("the plan of a deleted queue was left behind: {error}"),
        );
    }
}

/// UDM is closing: files the queues started go back to waiting.
pub(crate) fn before_shutdown(state: &SharedState) {
    let ids = state.managed.owned_members();
    if let Err(error) = state.managed.hold(&state.store, &ids, &[]) {
        state.log(
            LogLevel::Error,
            format!("files of a running queue will stay paused: {error}"),
        );
    }
}

/// UDM just opened. A queue left open by the last session only stays open for
/// a planned run whose window has not ended; nothing else starts by itself.
pub(crate) fn after_start(state: &Arc<SharedState>) {
    let now = state.queue_runs.now();
    let held = state.managed.held_members();
    for queue in state.managed.list() {
        let planned = {
            let mut plans = state.queue_runs.plans.lock();
            plans.get_mut(&queue.id).and_then(|entry| {
                let was_running = entry.arm.ledger().running.is_some();
                was_running.then(|| entry.arm.resume_after_restart(now))
            })
        };
        let left_open = queue.admitting && queue.members.iter().any(|id| held.contains(id));
        let close_it = match planned {
            Some(due) => !due,
            None => left_open,
        };
        let result = if close_it && queue.admitting {
            state.managed.set_open(&state.store, queue.id, false)
        } else {
            Ok(())
        };
        if let Err(error) = result.and_then(|()| state.queue_runs.persist(&state.store, queue.id)) {
            state.log(LogLevel::Error, format!("queue {}: {error}", queue.name));
        }
    }
}

/// Start and stop what the plans say, then close runs that are done.
pub(crate) fn tick(state: &Arc<SharedState>) {
    if !state.managed.enabled() {
        return;
    }
    let now = state.queue_runs.now();
    let decisions: Vec<(u64, Decision)> = state
        .queue_runs
        .plans
        .lock()
        .iter_mut()
        .map(|(queue, entry)| (*queue, entry.arm.on_minute(now)))
        .filter(|(_, decision)| *decision != Decision::Idle)
        .collect();
    for (queue, decision) in decisions {
        let result = match decision {
            Decision::Start { .. } => run(state, queue),
            Decision::Stop { .. } => close(state, queue),
            Decision::Idle => continue,
        };
        let result = result.and_then(|()| {
            if let Some(entry) = state.queue_runs.plans.lock().get_mut(&queue) {
                entry.arm.accept(decision);
            }
            state.queue_runs.persist(&state.store, queue)
        });
        let what = match decision {
            Decision::Start { .. } => "started",
            _ => "stopped",
        };
        match result {
            Ok(()) => state.log(
                LogLevel::Info,
                format!("queue {queue} {what} by its schedule"),
            ),
            Err(error) => state.log(
                LogLevel::Error,
                format!("queue {queue} was not {what} by its schedule: {error}"),
            ),
        }
    }
    close_finished(state, now);
}

fn close_finished(state: &Arc<SharedState>, now: Utc) {
    let open: Vec<u64> = state.queue_runs.open_runs.lock().iter().copied().collect();
    for queue in open {
        let has_end = state
            .queue_runs
            .plans
            .lock()
            .get(&queue)
            .is_some_and(|entry| entry.arm.running_until(now).is_some());
        if has_end {
            continue;
        }
        let Ok(members) = state.managed.members(queue) else {
            state.queue_runs.open_runs.lock().remove(&queue);
            continue;
        };
        let busy = members.iter().any(|id| {
            state.auto_retry.lock().is_pending(*id)
                || state.cell(*id).is_some_and(|cell| {
                    cell.running.load(Ordering::Acquire)
                        || cell.state() == TaskState::Queued
                        || cell.state().is_active()
                })
        });
        if busy {
            continue;
        }
        if let Err(error) = user_stop(state, queue) {
            state.log(
                LogLevel::Error,
                format!("queue {queue} did not close after its last file: {error}"),
            );
        }
    }
}
