//! Hydrated queue table, admission coordinator and run ledger.
//!
//! The store is the authority. This adapter restores those three at the
//! revisions that were saved, projects `queue_members.v1` into the runtime
//! byte budget, and journals a command before it is sent. With the feature
//! off, nothing here runs and ordinary admission is unchanged.

use std::collections::HashMap;
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use parking_lot::Mutex;

use super::admission::{Coordinator, Phase, Reservation, Snapshot, TaskFacts};
use super::budget::{Cap, FileLimit, PayloadBudgetService, SpeedPolicies};
use super::queue::{
    DeleteDisposition, QueueCap, QueueError, QueueId, QueueMeta, QueueTable, TaskId,
};
use super::runledger::{Intent, IntentKind, IntentState, Recovery, RunLedger};
use super::schedule::Revision;
use super::SharedState;
use crate::config::Settings;
use crate::error::{Error, Result};
use crate::store::managed::{
    HoldProvenance, IntentRecord, ManagedQueues, MemberRecord, QueueDirectory, QueueRecord,
    SpeedPolicyRecord, StoredCap, StoredFileLimit, StoredIntentKind, StoredIntentState,
    StoredQueueCap,
};
use crate::store::records::{TaskRecord, TaskState};
use crate::store::Store;
use crate::AddRequest;

/// One queue as the CLI prints it. `cap: None` is Inherit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueInfo {
    pub id: u64,
    pub name: String,
    pub cap: Option<u32>,
    pub admitting: bool,
    pub members: Vec<u64>,
}

/// A task the projector can see. `views` are oldest-insertion first.
#[derive(Clone, Debug)]
pub struct TaskView {
    pub id: u64,
    pub state: TaskState,
    pub running: bool,
}

/// What a queue stop asked the caller to do after the gate commit.
#[derive(Clone, Debug)]
pub struct StopOutcome {
    pub pause: Vec<TaskRecord>,
    pub spared: Vec<u64>,
    pub withdrawn: Vec<u64>,
}

/// How a task enters a queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    /// Transferring now. It goes on, and the queue's stop pauses it.
    Running,
    /// The queue is closed: wait for its next start.
    Waiting,
    /// The queue is open: take the next free slot.
    Ready,
}

#[derive(Debug)]
pub struct Managed {
    table: Mutex<QueueTable>,
    coord: Mutex<Coordinator>,
    ledger: Mutex<RunLedger>,
    holds: Mutex<HashMap<u64, HoldProvenance>>,
    speed: Mutex<Option<SpeedPolicyRecord>>,
    /// Replaces the stored app cap while the speed hours run: `Some(None)`
    /// is "no limit". Never stored.
    hours: Mutex<Option<Option<std::num::NonZeroU64>>>,
    /// Intent revision -> coordinator ownership, as journaled.
    owned_flag: Mutex<HashMap<u64, bool>>,
    queue_policy: AtomicU64,
    seq: AtomicU64,
}

impl Managed {
    pub fn hydrate(store: &Store, app_cap: u32) -> Result<Self> {
        let snap = store.load_managed()?;
        let enabled = snap.directory.as_ref().is_some_and(|d| d.enabled);
        let policy = snap
            .directory
            .as_ref()
            .map(|d| d.policy_revision)
            .unwrap_or(0);
        let mut holds = HashMap::new();
        let mut ordered: Vec<(QueueMeta, Vec<TaskId>)> = Vec::new();
        let mut held = Vec::new();
        if let Some(directory) = &snap.directory {
            let mut by_queue: HashMap<u64, Vec<(u32, TaskId)>> = HashMap::new();
            for (task, member) in &snap.members {
                match member.hold {
                    HoldProvenance::AfterDelete => held.push(TaskId(*task)),
                    HoldProvenance::QueueStop => {
                        holds.insert(*task, HoldProvenance::QueueStop);
                        if let (Some(queue), Some(ordinal)) = (member.queue, member.ordinal) {
                            by_queue
                                .entry(queue)
                                .or_default()
                                .push((ordinal, TaskId(*task)));
                        }
                    }
                    HoldProvenance::None => {
                        if let (Some(queue), Some(ordinal)) = (member.queue, member.ordinal) {
                            by_queue
                                .entry(queue)
                                .or_default()
                                .push((ordinal, TaskId(*task)));
                        }
                    }
                }
            }
            for id in &directory.queue_order {
                let Some(row) = snap.queues.get(id) else {
                    continue;
                };
                let mut members = by_queue.remove(id).unwrap_or_default();
                members.sort_by_key(|(ordinal, _)| *ordinal);
                ordered.push((
                    meta_of(row),
                    members.into_iter().map(|(_, task)| task).collect(),
                ));
            }
        }
        let table = QueueTable::restore(
            enabled,
            snap.directory.as_ref().map(|d| d.next_id).unwrap_or(0),
            snap.directory.as_ref().and_then(|d| d.main).map(QueueId),
            ordered,
            held,
        )
        .map_err(queue_err)?;

        let mut intents = Vec::new();
        let mut owned_flag = HashMap::new();
        for record in snap.intents.values() {
            owned_flag.insert(record.revision, record.owned);
            intents.push(intent_of(record));
        }
        let ledger = RunLedger::restore(snap.high_water, intents);
        let mut coord = Coordinator::new(app_cap);
        coord.restore_high_water(snap.high_water);
        for recovery in ledger.recover(Revision(policy)) {
            let intent = match recovery {
                Recovery::Reissue(intent) => intent,
                Recovery::WaitSnapshot(task) => match ledger
                    .intents()
                    .filter(|i| i.task == task && i.state == IntentState::Issued)
                    .max_by_key(|i| i.revision.0)
                    .copied()
                {
                    Some(intent) => intent,
                    None => continue,
                },
                Recovery::Discard { .. } => continue,
            };
            if matches!(intent.kind, IntentKind::Start | IntentKind::Retry) {
                coord.restore_reservation(Reservation {
                    task: intent.task,
                    queue: intent.queue,
                    intent: intent.revision,
                    seq: 0,
                });
            }
            if owned_flag.get(&intent.revision.0).copied().unwrap_or(false) {
                coord.restore_owned(intent.task);
            }
        }

        Ok(Self {
            table: Mutex::new(table),
            coord: Mutex::new(coord),
            ledger: Mutex::new(ledger),
            holds: Mutex::new(holds),
            speed: Mutex::new(snap.speed),
            hours: Mutex::new(None),
            owned_flag: Mutex::new(owned_flag),
            queue_policy: AtomicU64::new(policy),
            seq: AtomicU64::new(1),
        })
    }

    pub fn enabled(&self) -> bool {
        self.table.lock().is_enabled()
    }

    pub fn list(&self) -> Vec<QueueInfo> {
        let table = self.table.lock();
        table
            .queues()
            .map(|meta| QueueInfo {
                id: meta.id.0,
                name: meta.name.clone(),
                cap: match meta.cap {
                    QueueCap::Inherit => None,
                    QueueCap::Capped(n) => Some(n.get()),
                },
                admitting: meta.admitting,
                members: table.members(meta.id).iter().map(|t| t.0).collect(),
            })
            .collect()
    }

    pub fn resolve(&self, name_or_id: &str) -> Result<u64> {
        let table = self.table.lock();
        if let Ok(id) = name_or_id.parse::<u64>() {
            if table.meta(QueueId(id)).is_some() {
                return Ok(id);
            }
        }
        let found: Vec<u64> = table
            .queues()
            .filter(|q| q.name == name_or_id)
            .map(|q| q.id.0)
            .collect();
        match found.as_slice() {
            [id] => Ok(*id),
            _ => Err(Error::Other(format!("unknown queue {name_or_id}"))),
        }
    }

    pub fn publish(&self, budget: &PayloadBudgetService) {
        budget.restore_policies(self.runtime_policies());
    }

    pub fn create(&self, store: &Store, name: &str, cap: Option<u32>) -> Result<u64> {
        let cap = parse_cap(cap)?;
        let mut table = self.table.lock().clone();
        let mut policy = self.queue_policy.load(Ordering::Relaxed);
        // The first create turns the feature on by minting Main, then adds the
        // requested queue. Asking for Main on that first call is the mint
        // itself: a second create would collide, the error would return
        // before persist, and managed queues would stay off.
        let id = if !table.is_enabled() {
            let main = table.enable();
            policy = policy.max(1);
            if name.trim() == "Main" {
                table.set_cap(main, cap).map_err(queue_err)?;
                main
            } else {
                table.create(name, cap).map_err(queue_err)?
            }
        } else {
            table.create(name, cap).map_err(queue_err)?
        };
        self.persist_table(store, &table, policy)?;
        *self.table.lock() = table;
        self.queue_policy.store(policy, Ordering::Relaxed);
        Ok(id.0)
    }

    pub fn set_cap(&self, store: &Store, queue: u64, cap: Option<u32>) -> Result<()> {
        let cap = parse_cap(cap)?;
        let mut table = self.table.lock().clone();
        table.set_cap(QueueId(queue), cap).map_err(queue_err)?;
        let policy = self.queue_policy.load(Ordering::Relaxed).saturating_add(1);
        self.persist_table(store, &table, policy)?;
        *self.table.lock() = table;
        self.queue_policy.store(policy, Ordering::Relaxed);
        Ok(())
    }

    pub fn main(&self) -> Option<u64> {
        self.table.lock().main().map(|id| id.0)
    }

    pub fn is_open(&self, queue: u64) -> Result<bool> {
        self.table
            .lock()
            .meta(QueueId(queue))
            .map(|meta| meta.admitting)
            .ok_or_else(|| Error::Other(format!("unknown queue {queue}")))
    }

    pub fn members(&self, queue: u64) -> Result<Vec<u64>> {
        self.is_open(queue)?;
        let table = self.table.lock();
        Ok(table.members(QueueId(queue)).iter().map(|t| t.0).collect())
    }

    pub fn queue_of(&self, task: u64) -> Option<u64> {
        self.table.lock().queue_of(TaskId(task)).map(|q| q.0)
    }

    /// Members the queue itself holds, as opposed to ones the user paused.
    pub fn held_members(&self) -> std::collections::HashSet<u64> {
        self.holds.lock().keys().copied().collect()
    }

    /// Members the coordinator started.
    pub fn owned_members(&self) -> Vec<u64> {
        let coord = self.coord.lock();
        self.list()
            .into_iter()
            .flat_map(|queue| queue.members)
            .filter(|id| coord.is_owned(TaskId(*id)))
            .collect()
    }

    /// Open or close admission without touching any member.
    pub fn set_open(&self, store: &Store, queue: u64, open: bool) -> Result<()> {
        let mut table = self.table.lock().clone();
        if open {
            table.open_admission(QueueId(queue)).map_err(queue_err)?;
        } else {
            table.close_admission(QueueId(queue)).map_err(queue_err)?;
        }
        self.persist_table(store, &table, self.queue_policy.load(Ordering::Relaxed))?;
        *self.table.lock() = table;
        Ok(())
    }

    pub fn rename(&self, store: &Store, queue: u64, name: &str) -> Result<()> {
        let mut table = self.table.lock().clone();
        if table.main() == Some(QueueId(queue)) {
            return Err(Error::Other("the Main queue keeps its name".into()));
        }
        table.rename(QueueId(queue), name).map_err(queue_err)?;
        self.persist_table(store, &table, self.queue_policy.load(Ordering::Relaxed))?;
        *self.table.lock() = table;
        Ok(())
    }

    /// Put existing tasks at the end of a queue, in the given order. A task
    /// in another queue moves. `records` are the rows this changes.
    pub fn join(
        &self,
        store: &Store,
        queue: u64,
        moves: &[(u64, Join)],
        records: &[TaskRecord],
    ) -> Result<()> {
        let mut table = self.table.lock().clone();
        let mut holds = self.holds.lock().clone();
        for (id, join) in moves {
            let task = TaskId(*id);
            if table.queue_of(task).is_some() {
                table.remove(task).map_err(queue_err)?;
            }
            table.release_held(task);
            table.add(QueueId(queue), task).map_err(queue_err)?;
            match join {
                Join::Waiting => {
                    holds.insert(*id, HoldProvenance::QueueStop);
                }
                Join::Running | Join::Ready => {
                    holds.remove(id);
                }
            }
        }
        self.commit_members(store, table, holds, records)?;
        let mut coord = self.coord.lock();
        for (id, join) in moves {
            match join {
                Join::Running => coord.restore_owned(TaskId(*id)),
                Join::Waiting | Join::Ready => coord.release_owned(TaskId(*id)),
            }
        }
        Ok(())
    }

    /// Take tasks out of whatever queue they are in.
    pub fn leave(&self, store: &Store, ids: &[u64], records: &[TaskRecord]) -> Result<()> {
        let mut table = self.table.lock().clone();
        let mut holds = self.holds.lock().clone();
        for id in ids {
            let task = TaskId(*id);
            if table.queue_of(task).is_some() {
                table.remove(task).map_err(queue_err)?;
            }
            table.release_held(task);
            holds.remove(id);
        }
        self.commit_members(store, table, holds, records)
    }

    /// Mark members as held by their queue, so its next start takes them.
    /// Tasks outside a queue are ignored.
    pub fn hold(&self, store: &Store, ids: &[u64], records: &[TaskRecord]) -> Result<()> {
        let table = self.table.lock().clone();
        let mut holds = self.holds.lock().clone();
        let mut changed = !records.is_empty();
        for id in ids {
            if table.queue_of(TaskId(*id)).is_some() {
                changed |= holds.insert(*id, HoldProvenance::QueueStop).is_none();
            }
        }
        if !changed {
            return Ok(());
        }
        self.commit_members(store, table, holds, records)
    }

    fn commit_members(
        &self,
        store: &Store,
        table: QueueTable,
        holds: HashMap<u64, HoldProvenance>,
        records: &[TaskRecord],
    ) -> Result<()> {
        let speed = self.speed.lock().clone();
        let policy = self.queue_policy.load(Ordering::Relaxed);
        store.commit_managed(&snapshot_of(&table, &holds, &speed, policy), records, &[])?;
        *self.table.lock() = table;
        *self.holds.lock() = holds;
        Ok(())
    }

    pub fn add_paused(
        &self,
        store: &Store,
        queue: u64,
        request: &AddRequest,
        settings: &Settings,
    ) -> Result<TaskRecord> {
        let url = crate::net::stack::validate(&request.url)?.to_string();
        let site = crate::sites::rule_for(&settings.site_rules, &url);
        let wanted = request.dest_dir.clone().or_else(|| {
            site.filter(|rule| !rule.folder.is_empty())
                .map(|rule| std::path::PathBuf::from(&rule.folder))
        });
        let auto_route = wanted.is_none() && settings.auto_categorize;
        let dest_dir = wanted.unwrap_or_else(|| settings.download_dir());
        if !auto_route {
            std::fs::create_dir_all(&dest_dir)
                .map_err(|e| Error::io(dunce::simplified(&dest_dir).to_path_buf(), e))?;
        }
        let id = store.next_task_id()?;
        let filename = request
            .filename
            .as_deref()
            .map(crate::util::sanitize_filename)
            .filter(|f| !f.is_empty());
        let mut record = TaskRecord::new(id, &url, &dest_dir, filename);
        if auto_route {
            let rules = crate::category::validate_categories(&settings.category_rules())?;
            record.route = crate::store::RouteState::Pending {
                root: crate::util::display_path(&dest_dir),
                rules,
            };
        }
        record.expected_hash = request.expected_hash.clone();
        record.transport_pref = request.transport_pref.unwrap_or(settings.transport_pref);
        record.note = request.note.clone();
        record.segments_planned = request
            .segments
            .or_else(|| site.map(|rule| rule.connections).filter(|n| *n > 0))
            .unwrap_or(settings.segments_per_task);
        record.state = TaskState::Paused;

        let ordinal = {
            let table = self.table.lock();
            if !table.is_enabled() {
                return Err(Error::Other("managed queues are not enabled".into()));
            }
            table.members(QueueId(queue)).len() as u32
        };
        let member = MemberRecord {
            queue: Some(queue),
            ordinal: Some(ordinal),
            hold: HoldProvenance::None,
        };
        store.add_managed(&record, &[], &member)?;
        cut("after_add");
        self.table
            .lock()
            .add(QueueId(queue), TaskId(id))
            .map_err(queue_err)?;
        Ok(record)
    }

    pub fn reorder(&self, store: &Store, queue: u64, ids: &[u64]) -> Result<()> {
        let mut table = self.table.lock().clone();
        let tasks: Vec<TaskId> = ids.iter().copied().map(TaskId).collect();
        table.reorder(QueueId(queue), &tasks).map_err(queue_err)?;
        let policy = self.queue_policy.load(Ordering::Relaxed);
        self.persist_table(store, &table, policy)?;
        *self.table.lock() = table;
        Ok(())
    }

    /// Open admission and mark coordinator-held members Queued. Does not start
    /// a transfer.
    pub fn start(&self, store: &Store, queue: u64, views: &[TaskView]) -> Result<Vec<TaskRecord>> {
        let snap = self.project(views);
        let mut table = self.table.lock().clone();
        let mut coord = self.coord.lock().clone();
        let mut holds = self.holds.lock().clone();
        let requeue = coord
            .start_queue(&mut table, QueueId(queue), &snap)
            .map_err(queue_err)?;
        let mut records = Vec::new();
        for task in requeue {
            holds.remove(&task.0);
            let Some(mut record) = store.get_task(task.0)? else {
                continue;
            };
            if record.state.is_terminal() {
                continue;
            }
            record.state = TaskState::Queued;
            record.error = None;
            records.push(record);
        }
        let policy = self.queue_policy.load(Ordering::Relaxed);
        let speed = self.speed.lock().clone();
        let queues = snapshot_of(&table, &holds, &speed, policy);
        store.commit_managed(&queues, &records, &[])?;
        *self.table.lock() = table;
        *self.coord.lock() = coord;
        *self.holds.lock() = holds;
        Ok(records)
    }

    /// Close admission and journal Stop before any pause record is written.
    pub fn stop(&self, store: &Store, queue: u64, views: &[TaskView]) -> Result<StopOutcome> {
        let snap = self.project(views);
        let mut table = self.table.lock().clone();
        let mut coord = self.coord.lock().clone();
        let plan = coord
            .stop_queue(&mut table, QueueId(queue), &snap)
            .map_err(queue_err)?;
        let policy = self.queue_policy.load(Ordering::Relaxed);
        let mut ledger = self.ledger.lock().clone();
        let mut owned_flag = self.owned_flag.lock().clone();
        let holds = self.holds.lock().clone();
        let speed = self.speed.lock().clone();

        let mut aborted = Vec::new();
        for task in &plan.withdrawn {
            for intent in ledger
                .intents()
                .filter(|i| {
                    i.task == *task && matches!(i.state, IntentState::Pending | IntentState::Issued)
                })
                .copied()
                .collect::<Vec<_>>()
            {
                let owned = owned_flag.get(&intent.revision.0).copied().unwrap_or(false);
                let mut record = record_of(&intent, owned);
                record.state = StoredIntentState::Aborted;
                aborted.push(record);
            }
        }
        for task in &plan.withdrawn {
            ledger.veto_task(*task);
            coord.veto(*task);
            coord.release_owned(*task);
        }

        let mut stops = Vec::new();
        for task in &plan.pause {
            let revision = coord.allocate_intent();
            let intent = Intent {
                revision,
                policy: Revision(policy),
                task: *task,
                queue: Some(QueueId(queue)),
                kind: IntentKind::Stop,
                state: IntentState::Pending,
            };
            owned_flag.insert(revision.0, true);
            ledger.insert_exact(intent);
            stops.push(record_of(&intent, true));
        }
        let queues = snapshot_of(&table, &holds, &speed, policy);
        let mut intents = aborted;
        intents.extend(stops);
        store.commit_managed(&queues, &[], &intents)?;
        *self.table.lock() = table.clone();
        *self.coord.lock() = coord.clone();
        *self.ledger.lock() = ledger.clone();
        *self.owned_flag.lock() = owned_flag.clone();
        cut("stop_after_journal_before_pause");

        let mut paused = Vec::new();
        let mut holds = holds;
        for task in &plan.pause {
            let Some(intent) = ledger
                .intents()
                .find(|i| {
                    i.task == *task && i.kind == IntentKind::Stop && i.state == IntentState::Pending
                })
                .copied()
            else {
                continue;
            };
            let mut issued = record_of(&intent, true);
            issued.state = StoredIntentState::Issued;
            store.journal_intent(&issued)?;
            ledger.mark_issued(intent.revision);
            cut("stop_after_issued_before_pause");
            let Some(mut record) = store.get_task(task.0)? else {
                continue;
            };
            if !record.state.is_terminal() {
                record.state = TaskState::Paused;
                record.error = None;
            }
            holds.insert(task.0, HoldProvenance::QueueStop);
            let queues = snapshot_of(&table, &holds, &speed, policy);
            store.commit_managed(&queues, &[record.clone()], &[])?;
            *self.holds.lock() = holds.clone();
            *self.ledger.lock() = ledger.clone();
            paused.push(record);
        }
        Ok(StopOutcome {
            pause: paused,
            spared: plan.spared.iter().map(|t| t.0).collect(),
            withdrawn: plan.withdrawn.iter().map(|t| t.0).collect(),
        })
    }

    pub fn delete_queue(&self, store: &Store, queue: u64, hold: bool) -> Result<Vec<TaskRecord>> {
        let mut table = self.table.lock().clone();
        let disposition = if hold {
            DeleteDisposition::Hold
        } else {
            DeleteDisposition::Release
        };
        let outcome = table
            .delete(QueueId(queue), disposition)
            .map_err(queue_err)?;
        let mut holds = self.holds.lock().clone();
        let mut speed = self.speed.lock().clone();
        if let Some(policy) = speed.as_mut() {
            policy.queue.remove(&queue);
        }
        let mut records = Vec::new();
        for task in &outcome.tasks {
            if hold {
                holds.insert(task.0, HoldProvenance::AfterDelete);
            } else {
                holds.remove(&task.0);
            }
            if let Some(mut record) = store.get_task(task.0)? {
                if !record.state.is_terminal() {
                    record.state = TaskState::Paused;
                    record.error = None;
                    records.push(record);
                }
            }
        }
        let policy = self.queue_policy.load(Ordering::Relaxed);
        let queues = snapshot_of(&table, &holds, &speed, policy);
        store.commit_managed(&queues, &records, &[])?;
        *self.table.lock() = table;
        *self.holds.lock() = holds;
        *self.speed.lock() = speed;
        Ok(records)
    }

    pub fn replace_speed(&self, store: &Store, policy: SpeedPolicyRecord) -> Result<()> {
        let mut speed = Some(policy);
        let table = self.table.lock().clone();
        let holds = self.holds.lock().clone();
        let revision = self.queue_policy.load(Ordering::Relaxed);
        let queues = snapshot_of(&table, &holds, &speed, revision);
        store.save_managed(&queues)?;
        *self.speed.lock() = speed.take();
        Ok(())
    }

    /// Replace only the app-wide speed cap, keeping every other stored cap,
    /// at the next revision. `None` turns the cap off.
    pub fn set_app_speed(&self, store: &Store, bytes_per_sec: Option<u64>) -> Result<()> {
        let app = match bytes_per_sec {
            None => StoredCap::Disabled,
            Some(rate) => StoredCap::Capped(std::num::NonZeroU64::new(rate).ok_or_else(|| {
                Error::Other("a speed limit of 0 is invalid; turn the limit off instead".into())
            })?),
        };
        let current = self.speed.lock().clone();
        let next = match current {
            Some(mut record) => {
                if record.app == app {
                    return Ok(());
                }
                record.app = app;
                record.revision = record.revision.saturating_add(1);
                record
            }
            None if app == StoredCap::Disabled => return Ok(()),
            None => SpeedPolicyRecord {
                revision: 1,
                default_file: StoredCap::Disabled,
                app,
                queue: Default::default(),
                file: Default::default(),
            },
        };
        self.replace_speed(store, next)
    }

    /// Start, change or end the limit of the speed hours. True when it changed.
    pub fn set_hours(&self, limit: Option<u64>) -> bool {
        let next = limit.map(std::num::NonZeroU64::new);
        let mut hours = self.hours.lock();
        let changed = *hours != next;
        *hours = next;
        changed
    }

    /// The limit of the speed hours while they run.
    pub fn hours(&self) -> Option<Option<u64>> {
        self.hours.lock().map(|limit| limit.map(|rate| rate.get()))
    }

    /// The app-wide speed cap in bytes per second, if one is set.
    pub fn app_speed(&self) -> Option<u64> {
        match self.speed.lock().as_ref().map(|s| s.app) {
            Some(StoredCap::Capped(rate)) => Some(rate.get()),
            _ => None,
        }
    }

    /// Drop in-memory membership for a task the store has already purged.
    /// Does not write, so a file override the store removed cannot be saved back.
    pub fn forget(&self, id: u64) {
        let task = TaskId(id);
        {
            let mut table = self.table.lock();
            if table.queue_of(task).is_some() {
                let _ = table.remove(task);
            }
            table.release_held(task);
        }
        self.holds.lock().remove(&id);
        if let Some(speed) = self.speed.lock().as_mut() {
            speed.file.remove(&id);
        }
        {
            let mut coord = self.coord.lock();
            coord.veto(task);
            coord.release_owned(task);
        }
        let mut ledger = self.ledger.lock();
        let keep: Vec<Intent> = ledger
            .intents()
            .filter(|i| i.task != task)
            .copied()
            .collect();
        *ledger = RunLedger::restore(ledger.high_water(), keep);
    }

    pub fn project(&self, views: &[TaskView]) -> Snapshot {
        let table = self.table.lock();
        let holds = self.holds.lock();
        let mut tasks = Vec::with_capacity(views.len());
        for (insertion, view) in views.iter().enumerate() {
            let id = TaskId(view.id);
            let hold = holds.get(&view.id).copied().unwrap_or(HoldProvenance::None);
            let phase = phase_of(view.state, view.running, hold, table.is_held(id));
            tasks.push(TaskFacts {
                id,
                phase,
                insertion: insertion as u64,
            });
        }
        Snapshot {
            seq: self.seq.fetch_add(1, Ordering::Relaxed),
            tasks,
        }
    }

    /// User pause or cancel. Drops the reservation and aborts the durable
    /// intent before another plan can send it. Clears a queue-stop hold so a
    /// later Start does not treat the user's pause as its own.
    pub fn veto_user(&self, store: &Store, id: u64) -> Result<()> {
        let task = TaskId(id);
        {
            let mut coord = self.coord.lock();
            coord.veto(task);
            coord.release_owned(task);
        }
        let pending: Vec<Intent> = {
            let ledger = self.ledger.lock();
            ledger
                .intents()
                .filter(|i| {
                    i.task == task && matches!(i.state, IntentState::Pending | IntentState::Issued)
                })
                .copied()
                .collect()
        };
        if !pending.is_empty() {
            self.ledger.lock().veto_task(task);
            for intent in &pending {
                let owned = self
                    .owned_flag
                    .lock()
                    .get(&intent.revision.0)
                    .copied()
                    .unwrap_or(false);
                let mut record = record_of(intent, owned);
                record.state = StoredIntentState::Aborted;
                store.journal_intent(&record)?;
            }
        }
        let had_hold = self.holds.lock().remove(&id).is_some();
        if had_hold {
            let table = self.table.lock().clone();
            let policy = self.queue_policy.load(Ordering::Relaxed);
            self.persist_table(store, &table, policy)?;
        }
        Ok(())
    }

    fn persist_table(&self, store: &Store, table: &QueueTable, policy: u64) -> Result<()> {
        let holds = self.holds.lock().clone();
        let speed = self.speed.lock().clone();
        store.save_managed(&snapshot_of(table, &holds, &speed, policy))
    }

    fn runtime_policies(&self) -> SpeedPolicies {
        let speed = self.speed.lock().clone();
        let table = self.table.lock();
        let mut policies = SpeedPolicies {
            revision: speed.as_ref().map(|s| s.revision).unwrap_or(0),
            default_file: speed
                .as_ref()
                .map(|s| cap_of(s.default_file))
                .unwrap_or_default(),
            app: match *self.hours.lock() {
                Some(None) => cap_of(StoredCap::Disabled),
                Some(Some(rate)) => cap_of(StoredCap::Capped(rate)),
                None => speed.as_ref().map(|s| cap_of(s.app)).unwrap_or_default(),
            },
            queue: HashMap::new(),
            file: HashMap::new(),
            membership: HashMap::new(),
        };
        if let Some(speed) = speed {
            for (queue, cap) in speed.queue {
                policies.queue.insert(queue, cap_of(cap));
            }
            for (task, limit) in speed.file {
                policies.file.insert(task, file_of(limit));
            }
        }
        for meta in table.queues() {
            for task in table.members(meta.id) {
                policies.membership.insert(task.0, meta.id.0);
            }
        }
        policies
    }
}

pub fn offline_list(store: &Store) -> Result<Vec<QueueInfo>> {
    Ok(load(store)?.list())
}

pub fn offline_create(store: &Store, name: &str, cap: Option<u32>) -> Result<u64> {
    let managed = load(store)?;
    let id = managed.create(store, name, cap)?;
    Ok(id)
}

pub fn offline_add(store: &Store, queue: &str, request: &AddRequest) -> Result<u64> {
    let managed = load(store)?;
    let id = managed.resolve(queue)?;
    let settings = store.load_settings()?.unwrap_or_default();
    let record = managed.add_paused(store, id, request, &settings)?;
    Ok(record.id)
}

pub fn offline_start(store: &Store, queue: &str) -> Result<Vec<u64>> {
    let managed = load(store)?;
    let id = managed.resolve(queue)?;
    let records = managed.start(store, id, &store_views(store)?)?;
    Ok(records.iter().map(|r| r.id).collect())
}

pub fn offline_stop(store: &Store, queue: &str) -> Result<StopOutcome> {
    let managed = load(store)?;
    let id = managed.resolve(queue)?;
    managed.stop(store, id, &store_views(store)?)
}

pub fn offline_reorder(store: &Store, queue: &str, ids: &[u64]) -> Result<()> {
    let managed = load(store)?;
    let id = managed.resolve(queue)?;
    managed.reorder(store, id, ids)
}

pub(crate) fn views_of(state: &SharedState) -> Vec<TaskView> {
    let order = state.order.read();
    let cells = state.cells.read();
    order
        .iter()
        .rev()
        .filter_map(|id| {
            let cell = cells.get(id)?;
            Some(TaskView {
                id: *id,
                state: cell.record.read().state,
                running: cell.running.load(Ordering::Acquire),
            })
        })
        .collect()
}

pub(crate) fn pump(state: &Arc<SharedState>, expedite: Option<u64>, kind: IntentKind) {
    if !state.managed.enabled() {
        return;
    }
    if let Err(error) = pump_inner(state, expedite, kind) {
        state.log(
            super::LogLevel::Error,
            format!("managed admission: {error}"),
        );
    }
}

pub(crate) fn user_veto(state: &SharedState, id: u64) {
    if !state.managed.enabled() {
        return;
    }
    if let Err(error) = state.managed.veto_user(&state.store, id) {
        state.log(
            super::LogLevel::Error,
            format!("#{id} queue veto was not journaled: {error}"),
        );
    }
}

pub(crate) fn install_records(state: &SharedState, records: &[TaskRecord]) {
    for record in records {
        let Some(cell) = state.cell(record.id) else {
            continue;
        };
        let now = record.state;
        *cell.record.write() = record.clone();
        cell.dirty.store(false, Ordering::Relaxed);
        state.emit(super::Event::TaskStateChanged {
            id: record.id,
            state: now,
        });
    }
}

pub(crate) fn stop_live(state: &Arc<SharedState>, queue: u64) -> Result<StopOutcome> {
    // Lost-update fence: the pause commits run under the persistence
    // mutex, serialized against save_locked, and each install bumps
    // the run generation so a worker save that snapshotted the
    // pre-pause record is stale at write time and saves nothing.
    let _persistence = state.persistence.lock();
    let outcome = state.managed.stop(&state.store, queue, &views_of(state))?;
    for record in &outcome.pause {
        let Some(cell) = state.cell(record.id) else {
            continue;
        };
        cell.stop_reason
            .store(super::stop_reason::PAUSE, Ordering::SeqCst);
        cell.token().cancel();
        cell.generation.fetch_add(1, Ordering::SeqCst);
        *cell.record.write() = record.clone();
        cell.dirty.store(false, Ordering::Relaxed);
        state.emit(super::Event::TaskStateChanged {
            id: record.id,
            state: record.state,
        });
    }
    state.budget.wake();
    cut("stop_after_pause");
    Ok(outcome)
}

fn pump_inner(state: &Arc<SharedState>, expedite: Option<u64>, kind: IntentKind) -> Result<()> {
    replay(state)?;
    let snap = state.managed.project(&views_of(state));
    let table = state.managed.table.lock().clone();
    let mut planned = state.managed.coord.lock().clone();
    planned.set_app_cap(state.settings().max_concurrent_tasks);
    let reservations = planned.plan(&table, &snap, expedite.map(TaskId));
    if !reservations.is_empty() {
        cut("after_plan_before_pending");
    }
    let policy = state.managed.queue_policy.load(Ordering::Relaxed);
    for reservation in reservations {
        let owned = planned.is_owned(reservation.task);
        let intent_kind = if expedite == Some(reservation.task.0) {
            kind
        } else {
            IntentKind::Start
        };
        let pending = Intent {
            revision: reservation.intent,
            policy: Revision(policy),
            task: reservation.task,
            queue: reservation.queue,
            kind: intent_kind,
            state: IntentState::Pending,
        };
        state.store.journal_intent(&record_of(&pending, owned))?;
        state.managed.ledger.lock().insert_exact(pending);
        state
            .managed
            .owned_flag
            .lock()
            .insert(reservation.intent.0, owned);
        {
            let mut coord = state.managed.coord.lock();
            coord.restore_high_water(reservation.intent.0);
            coord.restore_reservation(reservation);
            if owned {
                coord.restore_owned(reservation.task);
            }
        }
        cut("after_pending_before_issued");
        let mut issued = pending;
        issued.state = IntentState::Issued;
        state.store.journal_intent(&record_of(&issued, owned))?;
        state.managed.ledger.lock().mark_issued(issued.revision);
        cut("after_issued_before_command");
        super::spawn_task(state, reservation.task.0);
        cut("after_command_before_ack");
    }
    let snap = state.managed.project(&views_of(state));
    let before: HashMap<u64, IntentState> = state
        .managed
        .ledger
        .lock()
        .intents()
        .map(|i| (i.revision.0, i.state))
        .collect();
    state.managed.coord.lock().acknowledge(&snap);
    state.managed.ledger.lock().acknowledge(&snap);
    let changed: Vec<Intent> = state
        .managed
        .ledger
        .lock()
        .intents()
        .filter(|i| before.get(&i.revision.0) != Some(&i.state))
        .copied()
        .collect();
    for intent in changed {
        let owned = state
            .managed
            .owned_flag
            .lock()
            .get(&intent.revision.0)
            .copied()
            .unwrap_or(false);
        state.store.journal_intent(&record_of(&intent, owned))?;
    }
    cut("after_ack_before_prune");
    state.store.prune_acknowledged_intents()?;
    Ok(())
}

fn replay(state: &Arc<SharedState>) -> Result<()> {
    let policy = Revision(state.managed.queue_policy.load(Ordering::Relaxed));
    let recoveries: Vec<Recovery> = state.managed.ledger.lock().recover(policy);
    for recovery in recoveries {
        let Recovery::Reissue(intent) = recovery else {
            continue;
        };
        match intent.kind {
            IntentKind::Start | IntentKind::Retry => {
                let Some(cell) = state.cell(intent.task.0) else {
                    continue;
                };
                let runnable = cell.record.read().state == TaskState::Queued
                    && !cell.running.load(Ordering::Acquire);
                if !runnable {
                    continue;
                }
                let owned = state
                    .managed
                    .owned_flag
                    .lock()
                    .get(&intent.revision.0)
                    .copied()
                    .unwrap_or(false);
                let mut issued = intent;
                issued.state = IntentState::Issued;
                state.store.journal_intent(&record_of(&issued, owned))?;
                state.managed.ledger.lock().mark_issued(intent.revision);
                super::spawn_task(state, intent.task.0);
            }
            IntentKind::Stop => {
                let owned = true;
                let mut issued = intent;
                issued.state = IntentState::Issued;
                state.store.journal_intent(&record_of(&issued, owned))?;
                state.managed.ledger.lock().mark_issued(intent.revision);
                if let Some(mut record) = state.store.get_task(intent.task.0)? {
                    if !record.state.is_terminal() {
                        // Lost-update fence, as in stop_live: the
                        // pause commit runs under the persistence
                        // mutex and the install bumps the run
                        // generation, fencing in-flight worker saves.
                        let _persistence = state.persistence.lock();
                        record.state = TaskState::Paused;
                        record.error = None;
                        state
                            .managed
                            .holds
                            .lock()
                            .insert(intent.task.0, HoldProvenance::QueueStop);
                        let table = state.managed.table.lock().clone();
                        let holds = state.managed.holds.lock().clone();
                        let speed = state.managed.speed.lock().clone();
                        let queues = snapshot_of(
                            &table,
                            &holds,
                            &speed,
                            state.managed.queue_policy.load(Ordering::Relaxed),
                        );
                        state
                            .store
                            .commit_managed(&queues, &[record.clone()], &[])?;
                        install_records(state, &[record.clone()]);
                        if let Some(cell) = state.cell(intent.task.0) {
                            cell.stop_reason
                                .store(super::stop_reason::PAUSE, Ordering::SeqCst);
                            cell.token().cancel();
                            cell.generation.fetch_add(1, Ordering::SeqCst);
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

fn load(store: &Store) -> Result<Managed> {
    let mut cap = store
        .load_settings()?
        .unwrap_or_default()
        .max_concurrent_tasks;
    cap = cap.clamp(1, 32);
    Managed::hydrate(store, cap)
}

fn store_views(store: &Store) -> Result<Vec<TaskView>> {
    Ok(store
        .list_tasks()?
        .into_iter()
        .map(|task| TaskView {
            id: task.record.id,
            state: task.record.state,
            running: false,
        })
        .collect())
}

fn snapshot_of(
    table: &QueueTable,
    holds: &HashMap<u64, HoldProvenance>,
    speed: &Option<SpeedPolicyRecord>,
    policy: u64,
) -> ManagedQueues {
    if !table.is_enabled() {
        return ManagedQueues {
            directory: None,
            queues: Default::default(),
            members: Default::default(),
            speed: speed.clone(),
        };
    }
    let mut queues = std::collections::BTreeMap::new();
    let mut members = std::collections::BTreeMap::new();
    let mut order = Vec::new();
    for meta in table.queues() {
        order.push(meta.id.0);
        queues.insert(
            meta.id.0,
            QueueRecord {
                id: meta.id.0,
                name: meta.name.clone(),
                cap: match meta.cap {
                    QueueCap::Inherit => StoredQueueCap::Inherit,
                    QueueCap::Capped(n) => StoredQueueCap::Capped(n),
                },
                admitting: meta.admitting,
            },
        );
        for (ordinal, task) in table.members(meta.id).iter().enumerate() {
            let hold = match holds.get(&task.0) {
                Some(HoldProvenance::QueueStop) => HoldProvenance::QueueStop,
                _ => HoldProvenance::None,
            };
            members.insert(
                task.0,
                MemberRecord {
                    queue: Some(meta.id.0),
                    ordinal: Some(ordinal as u32),
                    hold,
                },
            );
        }
    }
    for task in table.held() {
        members.insert(
            task.0,
            MemberRecord {
                queue: None,
                ordinal: None,
                hold: HoldProvenance::AfterDelete,
            },
        );
    }
    ManagedQueues {
        directory: Some(QueueDirectory {
            enabled: true,
            main: table.main().map(|id| id.0),
            next_id: table.next_id(),
            queue_order: order,
            policy_revision: policy,
        }),
        queues,
        members,
        speed: speed.clone(),
    }
}

fn phase_of(state: TaskState, running: bool, hold: HoldProvenance, held_after: bool) -> Phase {
    if running {
        return Phase::Active;
    }
    match state {
        TaskState::Queued => Phase::Queued,
        TaskState::Paused
            if hold == HoldProvenance::QueueStop
                || hold == HoldProvenance::AfterDelete
                || held_after =>
        {
            Phase::Held
        }
        TaskState::Paused => Phase::UserPaused,
        TaskState::Canceled => Phase::Canceled,
        TaskState::Completed => Phase::Completed,
        TaskState::Failed => Phase::Failed,
        TaskState::Probing | TaskState::Downloading | TaskState::Verifying => Phase::Active,
    }
}

fn parse_cap(cap: Option<u32>) -> Result<QueueCap> {
    match cap {
        None => Ok(QueueCap::Inherit),
        Some(0) => Err(Error::Other(
            "a queue cap of 0 is invalid; omit --cap to inherit the app cap".into(),
        )),
        Some(n) => Ok(QueueCap::Capped(
            NonZeroU32::new(n).expect("non-zero checked above"),
        )),
    }
}

fn meta_of(row: &QueueRecord) -> QueueMeta {
    QueueMeta {
        id: QueueId(row.id),
        name: row.name.clone(),
        cap: match row.cap {
            StoredQueueCap::Inherit => QueueCap::Inherit,
            StoredQueueCap::Capped(n) => QueueCap::Capped(n),
        },
        admitting: row.admitting,
    }
}

fn intent_of(record: &IntentRecord) -> Intent {
    Intent {
        revision: Revision(record.revision),
        policy: Revision(record.policy),
        task: TaskId(record.task),
        queue: record.queue.map(QueueId),
        kind: match record.kind {
            StoredIntentKind::Start => IntentKind::Start,
            StoredIntentKind::Stop => IntentKind::Stop,
            StoredIntentKind::Retry => IntentKind::Retry,
        },
        state: match record.state {
            StoredIntentState::Pending => IntentState::Pending,
            StoredIntentState::Issued => IntentState::Issued,
            StoredIntentState::Acknowledged => IntentState::Acknowledged,
            StoredIntentState::Aborted => IntentState::Aborted,
        },
    }
}

fn record_of(intent: &Intent, owned: bool) -> IntentRecord {
    IntentRecord {
        revision: intent.revision.0,
        policy: intent.policy.0,
        task: intent.task.0,
        queue: intent.queue.map(|q| q.0),
        kind: match intent.kind {
            IntentKind::Start => StoredIntentKind::Start,
            IntentKind::Stop => StoredIntentKind::Stop,
            IntentKind::Retry => StoredIntentKind::Retry,
        },
        state: match intent.state {
            IntentState::Pending => StoredIntentState::Pending,
            IntentState::Issued => StoredIntentState::Issued,
            IntentState::Acknowledged => StoredIntentState::Acknowledged,
            IntentState::Aborted => StoredIntentState::Aborted,
        },
        owned,
    }
}

fn cap_of(cap: StoredCap) -> Cap {
    match cap {
        StoredCap::Disabled => Cap::Disabled,
        StoredCap::Capped(n) => Cap::Capped(n),
    }
}

fn file_of(limit: StoredFileLimit) -> FileLimit {
    match limit {
        StoredFileLimit::Inherit => FileLimit::Inherit,
        StoredFileLimit::Unlimited => FileLimit::Unlimited,
        StoredFileLimit::Capped(n) => FileLimit::Capped(n),
    }
}

fn queue_err(error: QueueError) -> Error {
    Error::Other(error.to_string())
}

/// Test processes set `UDM_B1_CUT` to exit at one journal boundary. Unset, this
/// is a no-op. The exit skips destructors so the database lock is released by
/// the OS, which is the crash the recovery test reopens.
fn cut(step: &str) {
    if std::env::var("UDM_B1_CUT").ok().as_deref() == Some(step) {
        std::process::exit(77);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("udm.redb")).unwrap();
        (dir, store)
    }

    #[test]
    fn the_first_create_enables_main_and_leaves_ordinary_tasks_alone() {
        let (_dir, store) = store();
        let ordinary = TaskRecord::new(
            store.next_task_id().unwrap(),
            "http://example.test/a",
            std::path::Path::new("d"),
            Some("a.bin".into()),
        );
        store.put_task(&ordinary).unwrap();
        let managed = load(&store).unwrap();
        assert!(!managed.enabled());
        let night = managed.create(&store, "Night", Some(2)).unwrap();
        let again = load(&store).unwrap();
        let listed = again.list();
        assert_eq!(listed[0].name, "Main");
        assert_eq!(listed[1].id, night);
        assert_eq!(listed[1].cap, Some(2));
        assert!(listed[1].admitting);
        assert!(listed[1].members.is_empty());
        let reloaded = store.get_task(ordinary.id).unwrap().unwrap();
        assert_eq!(reloaded.state, TaskState::Queued);
        assert!(again.resolve("missing").is_err());
        assert!(managed.create(&store, "Night", None).is_err());
    }

    #[test]
    fn creating_main_first_enables_it_and_work_still_yields_both() {
        {
            let (_dir, store) = store();
            let managed = load(&store).unwrap();
            assert!(!managed.enabled());
            let main = managed.create(&store, "Main", None).unwrap();
            let again = load(&store).unwrap();
            assert!(again.enabled(), "managed queues stay off");
            let listed = again.list();
            assert_eq!(listed.len(), 1, "{listed:?}");
            assert_eq!(listed[0].id, main);
            assert_eq!(listed[0].name, "Main");
            let err = again.create(&store, "Main", None).unwrap_err().to_string();
            assert!(err.contains("already exists"), "{err}");
        }

        let (_dir, store) = store();
        let managed = load(&store).unwrap();
        let work = managed.create(&store, "Work", None).unwrap();
        let listed = load(&store).unwrap().list();
        assert_eq!(
            listed.iter().map(|q| q.name.as_str()).collect::<Vec<_>>(),
            vec!["Main", "Work"]
        );
        assert_eq!(listed[1].id, work);
    }

    #[test]
    fn reorder_rejects_a_non_permutation_without_writing_it() {
        let (_dir, store) = store();
        let managed = load(&store).unwrap();
        let queue = managed.create(&store, "A", None).unwrap();
        let settings = Settings::default();
        let request = AddRequest::new("http://127.0.0.1/1").filename("1.bin");
        let first = managed
            .add_paused(&store, queue, &request, &settings)
            .unwrap();
        let second = managed
            .add_paused(
                &store,
                queue,
                &AddRequest::new("http://127.0.0.1/2").filename("2.bin"),
                &settings,
            )
            .unwrap();
        let before = store.load_managed().unwrap();
        let err = managed
            .reorder(&store, queue, &[second.id])
            .unwrap_err()
            .to_string();
        assert!(err.contains("every current member"), "{err}");
        assert_eq!(store.load_managed().unwrap().members, before.members);
        managed
            .reorder(&store, queue, &[second.id, first.id])
            .unwrap();
        let members = load(&store).unwrap().list();
        let queue = members.iter().find(|q| q.id == queue).unwrap();
        assert_eq!(queue.members, vec![second.id, first.id]);
    }
}
