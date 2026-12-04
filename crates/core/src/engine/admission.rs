//! B1 admission coordinator and reservation ledger.
//!
//! A pure decision module: it is handed an authoritative snapshot and the
//! queue table, and it returns the reservations the caller should issue. It
//! starts nothing, pauses nothing and touches no store.
//!
//! Two rules govern everything here.
//!
//! 1. With no managed queues the plan reduces to the behaviour pinned by
//!    `b1_admission_characterization`: oldest INSERTION first, and an explicit
//!    resume claims a free slot at the instant it is made. The expedite hint
//!    is not remembered - if no slot is free when the resume happens, the task
//!    takes its place in FIFO order like any other.
//! 2. A reservation occupies capacity from the moment it is issued until an
//!    authoritative snapshot acknowledges the task left `Queued`. That is what
//!    stops a second planning pass from admitting the same task twice while
//!    the first resume is still in flight.
//!
//! Lane rotation is round-robin, with the unmanaged lane first so ordinary
//! work cannot be starved by managed queues. The spec requires fairness but
//! does not fix the rotation order; this is a stated choice, not a spec quote.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::queue::{QueueError, QueueId, QueueTable, TaskId};
use super::schedule::Revision;

pub const MIN_APP_CAP: u32 = 1;
pub const MAX_APP_CAP: u32 = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Queued,
    Active,
    /// Paused by the user. Never auto-admitted again.
    UserPaused,
    /// Held by a queue stop or a held delete. Eligible again on release.
    Held,
    Canceled,
    Completed,
    Failed,
}

impl Phase {
    pub fn occupies_slot(self) -> bool {
        matches!(self, Self::Active)
    }

    pub fn auto_eligible(self) -> bool {
        matches!(self, Self::Queued)
    }

    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Canceled | Self::Completed | Self::Failed)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaskFacts {
    pub id: TaskId,
    pub phase: Phase,
    /// Stable add sequence. FIFO for ordinary tasks; managed queues use their
    /// own ordinal instead.
    pub insertion: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub seq: u64,
    pub tasks: Vec<TaskFacts>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reservation {
    pub task: TaskId,
    pub queue: Option<QueueId>,
    pub intent: Revision,
    /// Snapshot the decision was made against.
    pub seq: u64,
}

/// What a queue stop must do, in order. The gate is already closed by the
/// time this is returned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StopPlan {
    /// Coordinator-owned active members. Pause these as Held.
    pub pause: Vec<TaskId>,
    /// Active members the user started. Left running.
    pub spared: Vec<TaskId>,
    /// In-flight reservations withdrawn so nothing slips into a slot.
    pub withdrawn: Vec<TaskId>,
}

#[derive(Clone, Debug)]
pub struct Coordinator {
    app_cap: u32,
    pending: BTreeMap<TaskId, Reservation>,
    last_seq: u64,
    next_intent: u64,
    /// Tasks the coordinator itself started. A user-initiated start is not
    /// owned, so a queue stop must not pause it.
    owned: BTreeSet<TaskId>,
}

impl Coordinator {
    pub fn new(app_cap: u32) -> Self {
        Self {
            app_cap: app_cap.clamp(MIN_APP_CAP, MAX_APP_CAP),
            pending: BTreeMap::new(),
            last_seq: 0,
            next_intent: 0,
            owned: BTreeSet::new(),
        }
    }

    pub fn is_owned(&self, task: TaskId) -> bool {
        self.owned.contains(&task)
    }

    /// The last intent revision this coordinator has allocated. Hydration sets
    /// it to the ledger high-water so the next plan continues that sequence.
    pub fn next_intent(&self) -> u64 {
        self.next_intent
    }

    pub fn restore_high_water(&mut self, high_water: u64) {
        self.next_intent = high_water;
    }

    /// Occupy capacity with a reservation that was already journaled. Does not
    /// allocate a revision.
    pub fn restore_reservation(&mut self, reservation: Reservation) {
        self.pending.insert(reservation.task, reservation);
    }

    pub fn restore_owned(&mut self, task: TaskId) {
        self.owned.insert(task);
    }

    pub fn release_owned(&mut self, task: TaskId) {
        self.owned.remove(&task);
    }

    pub fn allocate_intent(&mut self) -> Revision {
        self.next_intent += 1;
        Revision(self.next_intent)
    }

    pub fn app_cap(&self) -> u32 {
        self.app_cap
    }

    /// Raising the cap lets the next plan admit more. Lowering it never
    /// preempts: the plan simply comes back empty until slots free.
    pub fn set_app_cap(&mut self, app_cap: u32) {
        self.app_cap = app_cap.clamp(MIN_APP_CAP, MAX_APP_CAP);
    }

    pub fn is_pending(&self, task: TaskId) -> bool {
        self.pending.contains_key(&task)
    }

    pub fn pending(&self) -> impl Iterator<Item = &Reservation> {
        self.pending.values()
    }

    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    /// Retires reservations the snapshot has answered. A task that became
    /// active, terminal, paused, or vanished was resolved; only a task still
    /// `Queued` keeps its reservation in flight.
    ///
    /// Returns false for a stale snapshot, which changes nothing.
    pub fn acknowledge(&mut self, snap: &Snapshot) -> bool {
        if snap.seq < self.last_seq {
            return false;
        }
        self.last_seq = snap.seq;
        let unresolved: BTreeSet<TaskId> = snap
            .tasks
            .iter()
            .filter(|f| f.phase.auto_eligible())
            .map(|f| f.id)
            .collect();
        self.pending.retain(|t, _| unresolved.contains(t));
        let live: BTreeSet<TaskId> = snap
            .tasks
            .iter()
            .filter(|f| !f.phase.is_terminal() && f.phase != Phase::UserPaused)
            .map(|f| f.id)
            .collect();
        self.owned.retain(|t| live.contains(t));
        true
    }

    /// Closes admission FIRST, then reports which active members to pause.
    /// Only coordinator-owned work is paused; a user-started transfer keeps
    /// running and a user-paused item is not made eligible again.
    pub fn stop_queue(
        &mut self,
        table: &mut QueueTable,
        id: QueueId,
        snap: &Snapshot,
    ) -> Result<StopPlan, QueueError> {
        let members = table.close_admission(id)?;
        let member_set: BTreeSet<TaskId> = members.iter().copied().collect();
        let mut pause = Vec::new();
        let mut spared = Vec::new();
        for f in &snap.tasks {
            if !member_set.contains(&f.id) || !f.phase.occupies_slot() {
                continue;
            }
            if self.is_owned(f.id) {
                pause.push(f.id);
            } else {
                spared.push(f.id);
            }
        }
        let withdrawn: Vec<TaskId> = self
            .pending
            .keys()
            .copied()
            .filter(|t| member_set.contains(t))
            .collect();
        for t in &withdrawn {
            self.pending.remove(t);
        }
        Ok(StopPlan {
            pause,
            spared,
            withdrawn,
        })
    }

    /// Opens admission and returns the held members to requeue. The caller
    /// sets them Queued and then plans, so caps still bind. User-paused and
    /// canceled members are never returned.
    pub fn start_queue(
        &mut self,
        table: &mut QueueTable,
        id: QueueId,
        snap: &Snapshot,
    ) -> Result<Vec<TaskId>, QueueError> {
        table.open_admission(id)?;
        let members: BTreeSet<TaskId> = table.members(id).iter().copied().collect();
        Ok(snap
            .tasks
            .iter()
            .filter(|f| members.contains(&f.id) && f.phase == Phase::Held)
            .map(|f| f.id)
            .collect())
    }

    /// A user pause or cancel arriving before the snapshot lands. Drops the
    /// in-flight reservation so the slot is not held by work that will never
    /// start, and so no duplicate resume is issued for it.
    pub fn veto(&mut self, task: TaskId) -> bool {
        self.pending.remove(&task).is_some()
    }

    pub fn plan(
        &mut self,
        table: &QueueTable,
        snap: &Snapshot,
        expedite: Option<TaskId>,
    ) -> Vec<Reservation> {
        if !self.acknowledge(snap) {
            return Vec::new();
        }
        let by_id: HashMap<TaskId, &TaskFacts> = snap.tasks.iter().map(|f| (f.id, f)).collect();
        let active = snap
            .tasks
            .iter()
            .filter(|f| f.phase.occupies_slot())
            .count() as u32;
        let mut free_global = self
            .app_cap
            .saturating_sub(active + self.pending.len() as u32);
        if free_global == 0 {
            return Vec::new();
        }

        let mut lanes = Vec::new();
        let mut ordinary: Vec<&TaskFacts> = snap
            .tasks
            .iter()
            .filter(|f| f.phase.auto_eligible() && table.queue_of(f.id).is_none())
            .filter(|f| !self.is_pending(f.id))
            .collect();
        ordinary.sort_by_key(|f| f.insertion);
        lanes.push(Lane {
            queue: None,
            free: free_global,
            candidates: ordinary.iter().map(|f| f.id).collect(),
            next: 0,
        });

        for q in table.queues() {
            if !q.admitting {
                continue;
            }
            let members = table.members(q.id);
            let used = members
                .iter()
                .filter(|t| by_id.get(t).is_some_and(|f| f.phase.occupies_slot()))
                .count() as u32
                + self
                    .pending
                    .values()
                    .filter(|r| r.queue == Some(q.id))
                    .count() as u32;
            let candidates: Vec<TaskId> = members
                .iter()
                .copied()
                .filter(|t| by_id.get(t).is_some_and(|f| f.phase.auto_eligible()))
                .filter(|t| !self.is_pending(*t))
                .collect();
            lanes.push(Lane {
                queue: Some(q.id),
                free: q.cap.effective(self.app_cap).saturating_sub(used),
                candidates,
                next: 0,
            });
        }

        let mut out = Vec::new();
        if let Some(t) = expedite {
            if let Some(lane) = lanes
                .iter_mut()
                .find(|l| l.free > 0 && l.candidates.contains(&t))
            {
                lane.candidates.retain(|x| *x != t);
                lane.free -= 1;
                free_global -= 1;
                out.push(self.issue(t, lane.queue, snap.seq, true));
            }
        }

        while free_global > 0 {
            let mut progressed = false;
            for lane in &mut lanes {
                if free_global == 0 {
                    break;
                }
                if lane.free == 0 || lane.next >= lane.candidates.len() {
                    continue;
                }
                let t = lane.candidates[lane.next];
                lane.next += 1;
                lane.free -= 1;
                free_global -= 1;
                progressed = true;
                out.push(self.issue(t, lane.queue, snap.seq, false));
            }
            if !progressed {
                break;
            }
        }
        out
    }

    fn issue(
        &mut self,
        task: TaskId,
        queue: Option<QueueId>,
        seq: u64,
        user_initiated: bool,
    ) -> Reservation {
        self.next_intent += 1;
        if !user_initiated {
            self.owned.insert(task);
        }
        let r = Reservation {
            task,
            queue,
            intent: Revision(self.next_intent),
            seq,
        };
        self.pending.insert(task, r);
        r
    }
}

struct Lane {
    queue: Option<QueueId>,
    free: u32,
    candidates: Vec<TaskId>,
    next: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::queue::QueueCap;
    use std::num::NonZeroU32;

    fn capped(n: u32) -> QueueCap {
        QueueCap::Capped(NonZeroU32::new(n).unwrap())
    }

    fn f(id: u64, phase: Phase, insertion: u64) -> TaskFacts {
        TaskFacts {
            id: TaskId(id),
            phase,
            insertion,
        }
    }

    fn queued(ids: &[u64]) -> Snapshot {
        Snapshot {
            seq: 1,
            tasks: ids.iter().map(|i| f(*i, Phase::Queued, *i)).collect(),
        }
    }

    fn planned(r: &[Reservation]) -> Vec<u64> {
        r.iter().map(|x| x.task.0).collect()
    }

    /// Admit, mark active, complete, and re-plan - the one-at-a-time drain the
    /// characterization tests use.
    fn drain(c: &mut Coordinator, table: &QueueTable, ids: &[u64]) -> Vec<u64> {
        let mut order = Vec::new();
        let mut phases: BTreeMap<u64, Phase> = ids.iter().map(|i| (*i, Phase::Queued)).collect();
        let mut seq = 1;
        for _ in 0..ids.len() {
            let snap = Snapshot {
                seq,
                tasks: phases.iter().map(|(i, p)| f(*i, *p, *i)).collect(),
            };
            let got = c.plan(table, &snap, None);
            assert_eq!(got.len(), 1, "cap 1 must admit exactly one, got {got:?}");
            let id = got[0].task.0;
            order.push(id);
            phases.insert(id, Phase::Active);
            seq += 1;
            // Acknowledge the active state, then completion frees the slot.
            let ack = Snapshot {
                seq,
                tasks: phases.iter().map(|(i, p)| f(*i, *p, *i)).collect(),
            };
            assert!(c.acknowledge(&ack));
            phases.insert(id, Phase::Completed);
            seq += 1;
        }
        order
    }

    #[test]
    fn with_no_queues_the_plan_is_oldest_insertion_first() {
        let table = QueueTable::default();
        let mut c = Coordinator::new(1);
        // Insertion order deliberately differs from id order.
        let snap = Snapshot {
            seq: 1,
            tasks: vec![
                f(30, Phase::Queued, 0),
                f(10, Phase::Queued, 1),
                f(20, Phase::Queued, 2),
            ],
        };
        assert_eq!(planned(&c.plan(&table, &snap, None)), vec![30]);
        let mut c2 = Coordinator::new(3);
        assert_eq!(planned(&c2.plan(&table, &snap, None)), vec![30, 10, 20]);
    }

    #[test]
    fn an_explicit_resume_claims_a_free_slot_ahead_of_older_waiters() {
        let table = QueueTable::default();
        let mut c = Coordinator::new(1);
        let snap = queued(&[0, 1, 2, 3]);
        // The characterization's [3, 0, 1, 2]: resume 3 first with a free slot.
        let first = c.plan(&table, &snap, Some(TaskId(3)));
        assert_eq!(planned(&first), vec![3]);
        let mut phases: BTreeMap<u64, Phase> = (0..4u64).map(|i| (i, Phase::Queued)).collect();
        phases.insert(3, Phase::Active);
        let ack = Snapshot {
            seq: 2,
            tasks: phases.iter().map(|(i, p)| f(*i, *p, *i)).collect(),
        };
        assert!(c.acknowledge(&ack));
        phases.insert(3, Phase::Completed);
        let snap3 = Snapshot {
            seq: 3,
            tasks: phases.iter().map(|(i, p)| f(*i, *p, *i)).collect(),
        };
        // The remaining waiters are plain FIFO, not resume order.
        assert_eq!(planned(&c.plan(&table, &snap3, None)), vec![0]);
    }

    #[test]
    fn an_expedite_hint_with_no_free_slot_is_dropped_not_remembered() {
        let table = QueueTable::default();
        let mut c = Coordinator::new(1);
        let holder = Snapshot {
            seq: 1,
            tasks: vec![
                f(0, Phase::Active, 0),
                f(1, Phase::Queued, 1),
                f(2, Phase::Queued, 2),
                f(3, Phase::Queued, 3),
            ],
        };
        // Resuming newest-first while the slot is busy leaves no trace.
        for id in [3u64, 2, 1] {
            assert!(c.plan(&table, &holder, Some(TaskId(id))).is_empty());
        }
        assert_eq!(c.pending_len(), 0);
        let freed = Snapshot {
            seq: 2,
            tasks: vec![
                f(0, Phase::Completed, 0),
                f(1, Phase::Queued, 1),
                f(2, Phase::Queued, 2),
                f(3, Phase::Queued, 3),
            ],
        };
        assert_eq!(
            planned(&c.plan(&table, &freed, None)),
            vec![1],
            "the freed slot goes to the oldest insertion, not the oldest resume"
        );
    }

    #[test]
    fn a_second_plan_on_the_same_snapshot_never_double_admits() {
        let table = QueueTable::default();
        let mut c = Coordinator::new(2);
        let snap = queued(&[0, 1, 2, 3]);
        let first = c.plan(&table, &snap, None);
        assert_eq!(planned(&first), vec![0, 1]);
        assert_eq!(c.pending_len(), 2);
        // Same snapshot again: the resumes have not landed yet.
        for _ in 0..5 {
            assert!(
                c.plan(&table, &snap, None).is_empty(),
                "a repeat plan issued more work against an unchanged snapshot"
            );
        }
        assert_eq!(c.pending_len(), 2, "reservations were duplicated");
        assert!(c.is_pending(TaskId(0)));
        assert!(!c.is_pending(TaskId(2)));
    }

    #[test]
    fn a_reservation_is_retired_only_by_an_authoritative_snapshot() {
        let table = QueueTable::default();
        let mut c = Coordinator::new(1);
        let snap = queued(&[0, 1]);
        c.plan(&table, &snap, None);
        assert!(c.is_pending(TaskId(0)));
        // Task 0 is now Active: the reservation is answered and the slot is
        // accounted by the snapshot instead, so task 1 may go.
        let ack = Snapshot {
            seq: 2,
            tasks: vec![f(0, Phase::Active, 0), f(1, Phase::Queued, 1)],
        };
        assert!(c.acknowledge(&ack));
        assert!(!c.is_pending(TaskId(0)));
        assert_eq!(c.pending_len(), 0);
        assert!(
            c.plan(&table, &ack, None).is_empty(),
            "the active task holds the only slot"
        );
        let done = Snapshot {
            seq: 3,
            tasks: vec![f(0, Phase::Completed, 0), f(1, Phase::Queued, 1)],
        };
        assert_eq!(planned(&c.plan(&table, &done, None)), vec![1]);
    }

    #[test]
    fn a_stale_snapshot_is_ignored() {
        let table = QueueTable::default();
        let mut c = Coordinator::new(1);
        let newer = Snapshot {
            seq: 9,
            tasks: vec![f(0, Phase::Completed, 0), f(1, Phase::Queued, 1)],
        };
        assert_eq!(planned(&c.plan(&table, &newer, None)), vec![1]);
        let stale = Snapshot {
            seq: 4,
            tasks: vec![f(0, Phase::Queued, 0), f(1, Phase::Queued, 1)],
        };
        assert!(!c.acknowledge(&stale));
        assert!(
            c.plan(&table, &stale, None).is_empty(),
            "a stale snapshot re-admitted finished work"
        );
        assert!(
            c.is_pending(TaskId(1)),
            "a stale snapshot cleared a live reservation"
        );
        assert_eq!(c.pending_len(), 1);
    }

    #[test]
    fn unrelated_active_work_consumes_global_capacity() {
        let mut table = QueueTable::default();
        table.enable();
        let q = table.create("Batch", capped(4)).unwrap();
        for i in 10..13u64 {
            table.add(q, TaskId(i)).unwrap();
        }
        let mut c = Coordinator::new(3);
        let snap = Snapshot {
            seq: 1,
            tasks: vec![
                f(1, Phase::Active, 1),
                f(2, Phase::Active, 2),
                f(10, Phase::Queued, 10),
                f(11, Phase::Queued, 11),
                f(12, Phase::Queued, 12),
            ],
        };
        assert_eq!(
            planned(&c.plan(&table, &snap, None)),
            vec![10],
            "two unrelated active tasks leave one global slot, not three"
        );
    }

    #[test]
    fn the_queue_cap_and_app_cap_compose_to_the_lower_ceiling() {
        let mut table = QueueTable::default();
        table.enable();
        let q = table.create("Batch", capped(4)).unwrap();
        let ids: Vec<u64> = (0..6).collect();
        for i in &ids {
            table.add(q, TaskId(*i)).unwrap();
        }
        let snap = queued(&ids);
        let mut c = Coordinator::new(3);
        assert_eq!(
            c.plan(&table, &snap, None).len(),
            3,
            "queue 4 under app 3 yields 3"
        );
        assert_eq!(c.app_cap(), 3, "the app cap was rewritten");

        table.set_cap(q, capped(2)).unwrap();
        let mut c2 = Coordinator::new(3);
        assert_eq!(
            c2.plan(&table, &snap, None).len(),
            2,
            "queue 2 under app 3 yields 2"
        );
        assert_eq!(c2.app_cap(), 3);
    }

    #[test]
    fn lowering_the_cap_below_the_active_count_never_preempts() {
        let table = QueueTable::default();
        let mut c = Coordinator::new(4);
        let snap = Snapshot {
            seq: 1,
            tasks: vec![
                f(0, Phase::Active, 0),
                f(1, Phase::Active, 1),
                f(2, Phase::Active, 2),
                f(3, Phase::Queued, 3),
            ],
        };
        assert_eq!(planned(&c.plan(&table, &snap, None)), vec![3]);
        let ack = Snapshot {
            seq: 2,
            tasks: vec![
                f(0, Phase::Active, 0),
                f(1, Phase::Active, 1),
                f(2, Phase::Active, 2),
                f(3, Phase::Active, 3),
            ],
        };
        c.acknowledge(&ack);
        c.set_app_cap(1);
        assert!(
            c.plan(&table, &ack, None).is_empty(),
            "lowering the cap must not issue preemption work"
        );
        assert_eq!(c.pending_len(), 0);
        assert_eq!(c.app_cap(), 1);
    }

    #[test]
    fn terminal_and_user_paused_tasks_occupy_no_slot_and_never_auto_admit() {
        let table = QueueTable::default();
        let mut c = Coordinator::new(2);
        let snap = Snapshot {
            seq: 1,
            tasks: vec![
                f(0, Phase::Completed, 0),
                f(1, Phase::Failed, 1),
                f(2, Phase::Canceled, 2),
                f(3, Phase::UserPaused, 3),
                f(4, Phase::Held, 4),
                f(5, Phase::Queued, 5),
                f(6, Phase::Queued, 6),
            ],
        };
        assert_eq!(
            planned(&c.plan(&table, &snap, None)),
            vec![5, 6],
            "only Queued is eligible; nothing else holds a slot"
        );
        assert!(Phase::Completed.is_terminal());
        assert!(Phase::Failed.is_terminal());
        assert!(Phase::Canceled.is_terminal());
        assert!(!Phase::UserPaused.is_terminal());
        assert!(!Phase::Held.auto_eligible());
        assert!(!Phase::UserPaused.auto_eligible());
    }

    #[test]
    fn a_user_veto_drops_a_pending_reservation_and_frees_the_slot() {
        let table = QueueTable::default();
        let mut c = Coordinator::new(1);
        let snap = queued(&[0, 1]);
        c.plan(&table, &snap, None);
        assert!(c.is_pending(TaskId(0)));
        assert!(c.veto(TaskId(0)));
        assert!(!c.veto(TaskId(0)), "a second veto is not a fresh event");
        assert_eq!(c.pending_len(), 0);
        // The vetoed task is user-paused in the next snapshot and never returns.
        let next = Snapshot {
            seq: 2,
            tasks: vec![f(0, Phase::UserPaused, 0), f(1, Phase::Queued, 1)],
        };
        assert_eq!(planned(&c.plan(&table, &next, None)), vec![1]);
    }

    #[test]
    fn closed_admission_blocks_new_work_but_active_members_still_hold_slots() {
        let mut table = QueueTable::default();
        table.enable();
        let a = table.create("A", QueueCap::Inherit).unwrap();
        let b = table.create("B", QueueCap::Inherit).unwrap();
        table.add(a, TaskId(1)).unwrap();
        table.add(a, TaskId(2)).unwrap();
        table.add(b, TaskId(3)).unwrap();
        let members = table.close_admission(a).unwrap();
        assert_eq!(members, vec![TaskId(1), TaskId(2)]);
        assert!(!table.meta(a).unwrap().admitting);

        let mut c = Coordinator::new(3);
        let snap = Snapshot {
            seq: 1,
            tasks: vec![
                f(1, Phase::Active, 1),
                f(2, Phase::Queued, 2),
                f(3, Phase::Queued, 3),
            ],
        };
        assert_eq!(
            planned(&c.plan(&table, &snap, None)),
            vec![3],
            "a closed queue admitted new work, or an unrelated queue was stopped"
        );
        table.open_admission(a).unwrap();
        let mut c2 = Coordinator::new(3);
        assert_eq!(planned(&c2.plan(&table, &snap, None)), vec![2, 3]);
    }

    #[test]
    fn two_queues_share_capacity_fairly_instead_of_one_draining_first() {
        let mut table = QueueTable::default();
        table.enable();
        let a = table.create("A", QueueCap::Inherit).unwrap();
        let b = table.create("B", QueueCap::Inherit).unwrap();
        for i in 1..=3u64 {
            table.add(a, TaskId(i)).unwrap();
        }
        for i in 4..=6u64 {
            table.add(b, TaskId(i)).unwrap();
        }
        let mut c = Coordinator::new(2);
        let snap = queued(&[1, 2, 3, 4, 5, 6]);
        assert_eq!(
            planned(&c.plan(&table, &snap, None)),
            vec![1, 4],
            "queue A drained both slots before B got one"
        );
        let mut c4 = Coordinator::new(4);
        assert_eq!(planned(&c4.plan(&table, &snap, None)), vec![1, 4, 2, 5]);
    }

    #[test]
    fn a_managed_queue_uses_its_own_ordinal_not_insertion_order() {
        let mut table = QueueTable::default();
        table.enable();
        let q = table.create("A", QueueCap::Inherit).unwrap();
        for i in 1..=3u64 {
            table.add(q, TaskId(i)).unwrap();
        }
        table
            .reorder(q, &[TaskId(3), TaskId(1), TaskId(2)])
            .unwrap();
        let mut c = Coordinator::new(1);
        let snap = queued(&[1, 2, 3]);
        assert_eq!(planned(&c.plan(&table, &snap, None)), vec![3]);
        let mut c3 = Coordinator::new(3);
        assert_eq!(planned(&c3.plan(&table, &snap, None)), vec![3, 1, 2]);
    }

    #[test]
    fn a_reaped_task_loses_its_reservation() {
        let table = QueueTable::default();
        let mut c = Coordinator::new(1);
        c.plan(&table, &queued(&[0, 1]), None);
        assert!(c.is_pending(TaskId(0)));
        // Task 0 was deleted; it is simply absent from the next snapshot.
        let gone = Snapshot {
            seq: 2,
            tasks: vec![f(1, Phase::Queued, 1)],
        };
        assert!(c.acknowledge(&gone));
        assert!(
            !c.is_pending(TaskId(0)),
            "an orphan reservation survived a reap"
        );
        assert_eq!(planned(&c.plan(&table, &gone, None)), vec![1]);
    }

    #[test]
    fn the_app_cap_is_clamped_to_one_through_thirty_two() {
        assert_eq!(Coordinator::new(0).app_cap(), 1);
        assert_eq!(Coordinator::new(1).app_cap(), 1);
        assert_eq!(Coordinator::new(32).app_cap(), 32);
        assert_eq!(Coordinator::new(99).app_cap(), 32);
        let mut c = Coordinator::new(4);
        c.set_app_cap(0);
        assert_eq!(c.app_cap(), 1);
        c.set_app_cap(u32::MAX);
        assert_eq!(c.app_cap(), 32);
    }

    #[test]
    fn reservations_carry_distinct_intent_revisions() {
        let table = QueueTable::default();
        let mut c = Coordinator::new(2);
        let first = c.plan(&table, &queued(&[0, 1, 2, 3]), None);
        assert_eq!(first[0].intent, Revision(1));
        assert_eq!(first[1].intent, Revision(2));
        let ack = Snapshot {
            seq: 2,
            tasks: vec![
                f(0, Phase::Completed, 0),
                f(1, Phase::Completed, 1),
                f(2, Phase::Queued, 2),
                f(3, Phase::Queued, 3),
            ],
        };
        let second = c.plan(&table, &ack, None);
        assert_eq!(second[0].intent, Revision(3));
        assert_eq!(second[1].intent, Revision(4));
        assert_eq!(second[0].seq, 2, "reservation must record its snapshot");
        let all: Vec<u64> = first
            .iter()
            .chain(second.iter())
            .map(|r| r.intent.0)
            .collect();
        assert_eq!(all, vec![1, 2, 3, 4], "intent revisions must never repeat");
    }

    #[test]
    fn a_full_drain_with_no_queues_matches_the_characterized_fifo_order() {
        let table = QueueTable::default();
        let mut c = Coordinator::new(1);
        assert_eq!(drain(&mut c, &table, &[0, 1, 2, 3]), vec![0, 1, 2, 3]);
        assert_eq!(
            c.pending_len(),
            0,
            "a completed drain left reservations behind"
        );
    }

    fn one_queue(name: &str) -> (QueueTable, QueueId) {
        let mut t = QueueTable::default();
        t.enable();
        let q = t.create(name, QueueCap::Inherit).unwrap();
        (t, q)
    }

    #[test]
    fn a_queue_stop_pauses_only_coordinator_owned_active_work() {
        let (mut table, q) = one_queue("A");
        table.add(q, TaskId(1)).unwrap();
        table.add(q, TaskId(2)).unwrap();
        let mut c = Coordinator::new(2);
        c.plan(&table, &queued(&[1, 2]), None);
        assert!(c.is_owned(TaskId(1)));
        let active = Snapshot {
            seq: 2,
            tasks: vec![f(1, Phase::Active, 1), f(2, Phase::Active, 2)],
        };
        c.acknowledge(&active);
        let plan = c.stop_queue(&mut table, q, &active).unwrap();
        assert_eq!(plan.pause, vec![TaskId(1), TaskId(2)]);
        assert!(plan.spared.is_empty());
        assert!(!table.meta(q).unwrap().admitting);
    }

    #[test]
    fn a_user_initiated_start_is_spared_by_a_queue_stop() {
        let (mut table, q) = one_queue("A");
        table.add(q, TaskId(1)).unwrap();
        table.add(q, TaskId(2)).unwrap();
        let mut c = Coordinator::new(2);
        // The user explicitly started 1; the coordinator chose 2.
        c.plan(&table, &queued(&[1, 2]), Some(TaskId(1)));
        assert!(!c.is_owned(TaskId(1)), "a user start was claimed as owned");
        assert!(c.is_owned(TaskId(2)));
        let active = Snapshot {
            seq: 2,
            tasks: vec![f(1, Phase::Active, 1), f(2, Phase::Active, 2)],
        };
        c.acknowledge(&active);
        let plan = c.stop_queue(&mut table, q, &active).unwrap();
        assert_eq!(plan.pause, vec![TaskId(2)]);
        assert_eq!(
            plan.spared,
            vec![TaskId(1)],
            "a user-started transfer was stopped"
        );
    }

    #[test]
    fn a_queue_stop_spares_unrelated_work_entirely() {
        let (mut table, q) = one_queue("A");
        table.add(q, TaskId(1)).unwrap();
        let mut c = Coordinator::new(3);
        c.plan(&table, &queued(&[1]), None);
        let active = Snapshot {
            seq: 2,
            tasks: vec![f(1, Phase::Active, 1), f(99, Phase::Active, 99)],
        };
        c.acknowledge(&active);
        let plan = c.stop_queue(&mut table, q, &active).unwrap();
        assert_eq!(plan.pause, vec![TaskId(1)]);
        assert!(
            plan.spared.is_empty(),
            "an unrelated task was listed as queue work"
        );
        assert_eq!(table.queue_of(TaskId(99)), None);
    }

    #[test]
    fn a_queue_stop_withdraws_in_flight_reservations() {
        let (mut table, q) = one_queue("A");
        table.add(q, TaskId(1)).unwrap();
        table.add(q, TaskId(2)).unwrap();
        let mut c = Coordinator::new(1);
        let snap = queued(&[1, 2]);
        c.plan(&table, &snap, None);
        assert!(c.is_pending(TaskId(1)));
        let plan = c.stop_queue(&mut table, q, &snap).unwrap();
        assert_eq!(plan.withdrawn, vec![TaskId(1)]);
        assert!(
            plan.pause.is_empty(),
            "a task that never started cannot be paused"
        );
        assert_eq!(c.pending_len(), 0);
        assert!(
            c.plan(&table, &snap, None).is_empty(),
            "the closed gate still admitted"
        );
    }

    #[test]
    fn starting_a_queue_requeues_held_members_and_nothing_else() {
        let (mut table, q) = one_queue("A");
        for i in 1..=4u64 {
            table.add(q, TaskId(i)).unwrap();
        }
        table.close_admission(q).unwrap();
        let mut c = Coordinator::new(4);
        let snap = Snapshot {
            seq: 1,
            tasks: vec![
                f(1, Phase::Held, 1),
                f(2, Phase::UserPaused, 2),
                f(3, Phase::Canceled, 3),
                f(4, Phase::Completed, 4),
            ],
        };
        let requeue = c.start_queue(&mut table, q, &snap).unwrap();
        assert_eq!(requeue, vec![TaskId(1)], "only held members come back");
        assert!(table.meta(q).unwrap().admitting);
        assert_eq!(
            table.close_admission(QueueId(999)),
            Err(QueueError::UnknownQueue(QueueId(999)))
        );
    }

    #[test]
    fn ownership_ends_when_the_task_finishes_or_the_user_takes_it() {
        let (mut table, q) = one_queue("A");
        table.add(q, TaskId(1)).unwrap();
        table.add(q, TaskId(2)).unwrap();
        let mut c = Coordinator::new(2);
        c.plan(&table, &queued(&[1, 2]), None);
        let next = Snapshot {
            seq: 2,
            tasks: vec![f(1, Phase::Completed, 1), f(2, Phase::UserPaused, 2)],
        };
        c.acknowledge(&next);
        assert!(!c.is_owned(TaskId(1)));
        assert!(!c.is_owned(TaskId(2)));
        let plan = c.stop_queue(&mut table, q, &next).unwrap();
        assert!(plan.pause.is_empty());
        assert!(plan.spared.is_empty());
    }
}
