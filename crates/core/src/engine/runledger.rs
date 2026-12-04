//! B1 run ledger: durable intent journal and crash recovery.
//!
//! The rule this module exists to enforce: an intent whose command was issued
//! but whose outcome is unknown is NEVER re-issued. Recovery waits for an
//! authoritative snapshot instead. Only an intent that was written but never
//! issued is safe to replay, and only for its exact task id.
//!
//! Pure model. The caller owns the actual journal writes; this decides what a
//! recovered journal means.

use std::collections::{BTreeMap, BTreeSet};

use super::admission::{Phase, Snapshot};
use super::queue::{QueueId, TaskId};
use super::schedule::Revision;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntentKind {
    Start,
    Stop,
    Retry,
}

impl IntentKind {
    /// Whether a snapshot phase answers this intent, whatever the outcome.
    fn resolved_by(self, phase: Phase) -> bool {
        match self {
            Self::Start | Self::Retry => phase.occupies_slot() || phase.is_terminal(),
            Self::Stop => phase == Phase::Held || phase == Phase::UserPaused || phase.is_terminal(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntentState {
    /// Journaled, command not yet sent. Safe to replay.
    Pending,
    /// Command sent, outcome unknown. Wait for a snapshot.
    Issued,
    Acknowledged,
    Aborted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Intent {
    /// Monotonic intent revision. The newest intent for a task supersedes the
    /// rest.
    pub revision: Revision,
    /// Queue policy revision the intent was recorded under.
    pub policy: Revision,
    pub task: TaskId,
    pub queue: Option<QueueId>,
    pub kind: IntentKind,
    pub state: IntentState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiscardReason {
    Superseded,
    PolicyChanged,
    AlreadyAcknowledged,
    Aborted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recovery {
    /// Written but never issued: replay for this exact task.
    Reissue(Intent),
    /// Issued, outcome unknown: do not duplicate the command.
    WaitSnapshot(TaskId),
    Discard {
        task: TaskId,
        revision: Revision,
        reason: DiscardReason,
    },
}

#[derive(Clone, Debug, Default)]
pub struct RunLedger {
    next: u64,
    intents: BTreeMap<Revision, Intent>,
}

impl RunLedger {
    pub fn new() -> Self {
        Self::default()
    }

    /// Rebuild from a journal. `high_water` is the last revision ever used,
    /// including ones that have since been pruned.
    pub fn restore(high_water: u64, intents: impl IntoIterator<Item = Intent>) -> Self {
        let mut map = BTreeMap::new();
        for intent in intents {
            map.insert(intent.revision, intent);
        }
        Self {
            next: high_water,
            intents: map,
        }
    }

    pub fn high_water(&self) -> u64 {
        self.next
    }

    /// Record an intent at the revision it already has. A later `record` call
    /// continues after the high-water, so hydration cannot mint a second
    /// revision for the same command.
    pub fn insert_exact(&mut self, intent: Intent) -> bool {
        if self.intents.contains_key(&intent.revision) {
            return false;
        }
        if intent.revision.0 > self.next {
            self.next = intent.revision.0;
        }
        self.intents.insert(intent.revision, intent);
        true
    }

    /// Journal the intent BEFORE sending the command.
    pub fn record(
        &mut self,
        kind: IntentKind,
        task: TaskId,
        queue: Option<QueueId>,
        policy: Revision,
    ) -> Revision {
        self.next += 1;
        let revision = Revision(self.next);
        self.intents.insert(
            revision,
            Intent {
                revision,
                policy,
                task,
                queue,
                kind,
                state: IntentState::Pending,
            },
        );
        revision
    }

    /// Mark the command sent. Only a Pending intent can become Issued, so a
    /// late call cannot resurrect an acknowledged or aborted one.
    pub fn mark_issued(&mut self, revision: Revision) -> bool {
        match self.intents.get_mut(&revision) {
            Some(i) if i.state == IntentState::Pending => {
                i.state = IntentState::Issued;
                true
            }
            _ => false,
        }
    }

    pub fn get(&self, revision: Revision) -> Option<&Intent> {
        self.intents.get(&revision)
    }

    pub fn intents(&self) -> impl Iterator<Item = &Intent> {
        self.intents.values()
    }

    pub fn len(&self) -> usize {
        self.intents.len()
    }

    pub fn is_empty(&self) -> bool {
        self.intents.is_empty()
    }

    /// Resolve intents by EXACT task id against an authoritative snapshot. A
    /// task absent from the snapshot is gone, so its intent is aborted rather
    /// than credited with an outcome it never had.
    pub fn acknowledge(&mut self, snap: &Snapshot) {
        let phases: BTreeMap<TaskId, Phase> = snap.tasks.iter().map(|f| (f.id, f.phase)).collect();
        for i in self.intents.values_mut() {
            if matches!(i.state, IntentState::Acknowledged | IntentState::Aborted) {
                continue;
            }
            match phases.get(&i.task) {
                None => i.state = IntentState::Aborted,
                Some(p) if i.kind.resolved_by(*p) => i.state = IntentState::Acknowledged,
                Some(_) => {}
            }
        }
    }

    /// A user Stop/Pause voids the outstanding intent for this task.
    pub fn veto_task(&mut self, task: TaskId) -> usize {
        let mut n = 0;
        for i in self.intents.values_mut() {
            if i.task == task
                && !matches!(i.state, IntentState::Acknowledged | IntentState::Aborted)
            {
                i.state = IntentState::Aborted;
                n += 1;
            }
        }
        n
    }

    /// What a recovered journal means. Only the newest intent per task can
    /// produce work; everything older is superseded.
    pub fn recover(&self, current_policy: Revision) -> Vec<Recovery> {
        let mut newest: BTreeMap<TaskId, Revision> = BTreeMap::new();
        for i in self.intents.values() {
            newest
                .entry(i.task)
                .and_modify(|r| {
                    if i.revision > *r {
                        *r = i.revision;
                    }
                })
                .or_insert(i.revision);
        }
        let live: BTreeSet<Revision> = newest.values().copied().collect();
        self.intents
            .values()
            .map(|i| {
                let reason = if !live.contains(&i.revision) {
                    Some(DiscardReason::Superseded)
                } else if i.policy != current_policy {
                    Some(DiscardReason::PolicyChanged)
                } else {
                    match i.state {
                        IntentState::Acknowledged => Some(DiscardReason::AlreadyAcknowledged),
                        IntentState::Aborted => Some(DiscardReason::Aborted),
                        _ => None,
                    }
                };
                match reason {
                    Some(reason) => Recovery::Discard {
                        task: i.task,
                        revision: i.revision,
                        reason,
                    },
                    None => match i.state {
                        IntentState::Pending => Recovery::Reissue(*i),
                        IntentState::Issued => Recovery::WaitSnapshot(i.task),
                        _ => unreachable!("resolved states are discarded above"),
                    },
                }
            })
            .collect()
    }

    /// Drop resolved intents once recovery has acted on them.
    pub fn prune(&mut self) {
        self.intents
            .retain(|_, i| matches!(i.state, IntentState::Pending | IntentState::Issued));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::admission::TaskFacts;

    fn snap(seq: u64, tasks: &[(u64, Phase)]) -> Snapshot {
        Snapshot {
            seq,
            tasks: tasks
                .iter()
                .map(|(i, p)| TaskFacts {
                    id: TaskId(*i),
                    phase: *p,
                    insertion: *i,
                })
                .collect(),
        }
    }

    fn reissued(r: &[Recovery]) -> Vec<u64> {
        r.iter()
            .filter_map(|x| match x {
                Recovery::Reissue(i) => Some(i.task.0),
                _ => None,
            })
            .collect()
    }

    fn waiting(r: &[Recovery]) -> Vec<u64> {
        r.iter()
            .filter_map(|x| match x {
                Recovery::WaitSnapshot(t) => Some(t.0),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_crash_after_the_journal_write_but_before_the_command_replays() {
        let mut l = RunLedger::new();
        let r = l.record(IntentKind::Start, TaskId(5), Some(QueueId(1)), Revision(0));
        // Crash here: Pending.
        let got = l.recover(Revision(0));
        assert_eq!(reissued(&got), vec![5]);
        assert!(waiting(&got).is_empty());
        assert_eq!(l.get(r).unwrap().state, IntentState::Pending);
    }

    #[test]
    fn a_crash_after_the_command_was_issued_waits_and_never_duplicates() {
        let mut l = RunLedger::new();
        for (kind, id) in [
            (IntentKind::Start, 1u64),
            (IntentKind::Retry, 2),
            (IntentKind::Stop, 3),
        ] {
            let r = l.record(kind, TaskId(id), None, Revision(0));
            assert!(l.mark_issued(r));
        }
        let got = l.recover(Revision(0));
        assert!(
            reissued(&got).is_empty(),
            "an unknown outcome was replayed: {got:?}"
        );
        assert_eq!(waiting(&got), vec![1, 2, 3]);
        // Repeated recovery does not turn a wait into a reissue.
        for _ in 0..3 {
            assert!(reissued(&l.recover(Revision(0))).is_empty());
        }
    }

    #[test]
    fn a_crash_after_acknowledgement_replays_nothing() {
        let mut l = RunLedger::new();
        let r = l.record(IntentKind::Start, TaskId(5), None, Revision(0));
        l.mark_issued(r);
        l.acknowledge(&snap(1, &[(5, Phase::Active)]));
        assert_eq!(l.get(r).unwrap().state, IntentState::Acknowledged);
        let got = l.recover(Revision(0));
        assert_eq!(
            got,
            vec![Recovery::Discard {
                task: TaskId(5),
                revision: r,
                reason: DiscardReason::AlreadyAcknowledged
            }]
        );
        l.prune();
        assert!(l.is_empty());
    }

    #[test]
    fn every_step_of_a_start_is_recoverable_exactly_once() {
        for crash_after in 0..3u8 {
            let mut l = RunLedger::new();
            let r = l.record(IntentKind::Start, TaskId(9), Some(QueueId(2)), Revision(0));
            if crash_after >= 1 {
                l.mark_issued(r);
            }
            if crash_after >= 2 {
                l.acknowledge(&snap(1, &[(9, Phase::Active)]));
            }
            let got = l.recover(Revision(0));
            assert_eq!(got.len(), 1, "one intent must yield one decision");
            match crash_after {
                0 => assert_eq!(reissued(&got), vec![9]),
                1 => assert_eq!(waiting(&got), vec![9]),
                _ => assert!(reissued(&got).is_empty() && waiting(&got).is_empty()),
            }
        }
    }

    #[test]
    fn a_stop_intent_is_answered_by_held_not_by_active() {
        let mut l = RunLedger::new();
        let r = l.record(IntentKind::Stop, TaskId(4), Some(QueueId(1)), Revision(0));
        l.mark_issued(r);
        // Still Active: the stop has not landed, keep waiting.
        l.acknowledge(&snap(1, &[(4, Phase::Active)]));
        assert_eq!(l.get(r).unwrap().state, IntentState::Issued);
        assert_eq!(waiting(&l.recover(Revision(0))), vec![4]);
        l.acknowledge(&snap(2, &[(4, Phase::Held)]));
        assert_eq!(l.get(r).unwrap().state, IntentState::Acknowledged);
        assert!(waiting(&l.recover(Revision(0))).is_empty());
    }

    #[test]
    fn a_start_intent_is_not_answered_by_a_queued_task() {
        let mut l = RunLedger::new();
        let r = l.record(IntentKind::Start, TaskId(4), None, Revision(0));
        l.mark_issued(r);
        l.acknowledge(&snap(1, &[(4, Phase::Queued)]));
        assert_eq!(
            l.get(r).unwrap().state,
            IntentState::Issued,
            "a still-queued task does not answer a start"
        );
        assert_eq!(waiting(&l.recover(Revision(0))), vec![4]);
        // A terminal outcome does answer it: the task ran and finished.
        l.acknowledge(&snap(2, &[(4, Phase::Completed)]));
        assert_eq!(l.get(r).unwrap().state, IntentState::Acknowledged);
    }

    #[test]
    fn the_newest_intent_for_a_task_supersedes_the_rest() {
        let mut l = RunLedger::new();
        let old = l.record(IntentKind::Start, TaskId(7), None, Revision(0));
        l.mark_issued(old);
        let new = l.record(IntentKind::Stop, TaskId(7), None, Revision(0));
        let got = l.recover(Revision(0));
        assert_eq!(reissued(&got), vec![7]);
        assert!(waiting(&got).is_empty(), "the superseded start still waits");
        assert_eq!(
            got[0],
            Recovery::Discard {
                task: TaskId(7),
                revision: old,
                reason: DiscardReason::Superseded
            }
        );
        assert_eq!(l.get(new).unwrap().kind, IntentKind::Stop);
    }

    #[test]
    fn a_policy_revision_change_voids_every_older_intent() {
        let mut l = RunLedger::new();
        let a = l.record(IntentKind::Start, TaskId(1), Some(QueueId(1)), Revision(3));
        l.mark_issued(a);
        l.record(IntentKind::Start, TaskId(2), Some(QueueId(1)), Revision(3));
        let got = l.recover(Revision(4));
        assert!(reissued(&got).is_empty());
        assert!(waiting(&got).is_empty());
        assert!(got.iter().all(|r| matches!(
            r,
            Recovery::Discard {
                reason: DiscardReason::PolicyChanged,
                ..
            }
        )));
        // Intents recorded under the new revision are live again.
        l.record(IntentKind::Start, TaskId(3), Some(QueueId(1)), Revision(4));
        assert_eq!(reissued(&l.recover(Revision(4))), vec![3]);
    }

    #[test]
    fn a_task_absent_from_the_snapshot_is_aborted_not_credited() {
        let mut l = RunLedger::new();
        let r = l.record(IntentKind::Start, TaskId(8), None, Revision(0));
        l.mark_issued(r);
        l.acknowledge(&snap(1, &[(9, Phase::Active)]));
        assert_eq!(l.get(r).unwrap().state, IntentState::Aborted);
        assert_eq!(
            l.recover(Revision(0)),
            vec![Recovery::Discard {
                task: TaskId(8),
                revision: r,
                reason: DiscardReason::Aborted
            }]
        );
    }

    #[test]
    fn a_user_veto_aborts_the_outstanding_intent() {
        let mut l = RunLedger::new();
        let r = l.record(IntentKind::Retry, TaskId(6), None, Revision(0));
        l.mark_issued(r);
        assert_eq!(l.veto_task(TaskId(6)), 1);
        assert_eq!(
            l.veto_task(TaskId(6)),
            0,
            "a second veto is not a new event"
        );
        assert!(waiting(&l.recover(Revision(0))).is_empty());
        assert_eq!(l.get(r).unwrap().state, IntentState::Aborted);
    }

    #[test]
    fn mark_issued_cannot_resurrect_a_resolved_intent() {
        let mut l = RunLedger::new();
        let r = l.record(IntentKind::Start, TaskId(1), None, Revision(0));
        l.mark_issued(r);
        l.acknowledge(&snap(1, &[(1, Phase::Completed)]));
        assert!(!l.mark_issued(r));
        assert_eq!(l.get(r).unwrap().state, IntentState::Acknowledged);
        assert!(
            !l.mark_issued(Revision(999)),
            "an unknown revision is refused"
        );
    }

    #[test]
    fn a_crash_mid_stop_replays_the_pauses_and_keeps_the_gate_closed() {
        use crate::engine::admission::{Coordinator, Phase as P};
        use crate::engine::queue::QueueTable;

        let mut table = QueueTable::default();
        table.enable();
        let q = table
            .create("A", crate::engine::queue::QueueCap::Inherit)
            .unwrap();
        table.add(q, TaskId(1)).unwrap();
        table.add(q, TaskId(2)).unwrap();
        let mut c = Coordinator::new(2);
        let before = snap(1, &[(1, P::Queued), (2, P::Queued)]);
        c.plan(&table, &before, None);
        let active = snap(2, &[(1, P::Active), (2, P::Active)]);
        c.acknowledge(&active);

        let plan = c.stop_queue(&mut table, q, &active).unwrap();
        assert_eq!(plan.pause, vec![TaskId(1), TaskId(2)]);
        assert!(
            !table.meta(q).unwrap().admitting,
            "the gate must close first"
        );

        // Journal the pauses, then crash before sending them.
        let mut l = RunLedger::new();
        for t in &plan.pause {
            l.record(IntentKind::Stop, *t, Some(q), Revision(0));
        }
        let got = l.recover(Revision(0));
        assert_eq!(reissued(&got), vec![1, 2]);
        assert!(
            !table.meta(q).unwrap().admitting,
            "recovery reopened admission"
        );
        // Replaying the pauses cannot admit anything while the gate is shut.
        assert!(c.plan(&table, &active, None).is_empty());
    }

    #[test]
    fn recovery_over_a_mixed_journal_decides_each_intent_once() {
        let mut l = RunLedger::new();
        let done = l.record(IntentKind::Start, TaskId(1), None, Revision(0));
        l.mark_issued(done);
        l.acknowledge(&snap(1, &[(1, Phase::Completed), (2, Phase::Queued)]));
        let inflight = l.record(IntentKind::Start, TaskId(2), None, Revision(0));
        l.mark_issued(inflight);
        l.record(IntentKind::Start, TaskId(3), None, Revision(0));
        let vetoed = l.record(IntentKind::Retry, TaskId(4), None, Revision(0));
        l.veto_task(TaskId(4));
        assert_eq!(l.get(vetoed).unwrap().state, IntentState::Aborted);

        let got = l.recover(Revision(0));
        assert_eq!(got.len(), 4);
        assert_eq!(reissued(&got), vec![3]);
        assert_eq!(waiting(&got), vec![2]);
        let discards: Vec<u64> = got
            .iter()
            .filter_map(|r| match r {
                Recovery::Discard { task, .. } => Some(task.0),
                _ => None,
            })
            .collect();
        assert_eq!(discards, vec![1, 4]);
        l.prune();
        assert_eq!(l.len(), 2, "only the live intents survive pruning");
    }
}
