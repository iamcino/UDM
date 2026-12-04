//! B1 queue identity, membership and ordinal side tables.
//!
//! Pure in-memory model. It owns no files, no store and no engine handle:
//! deleting a queue returns the affected task ids and the chosen disposition
//! so the caller can apply it, and nothing here can delete a file.
//!
//! The invariant this module exists to protect: with the feature disabled, or
//! with no managed queues, nothing about ordinary tasks changes. They are not
//! migrated, not paused, and not reordered.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::num::NonZeroU32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueueId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TaskId(pub u64);

/// A queue's own concurrency cap. `Inherit` means the queue adds no cap of its
/// own; there is no zero and no unlimited state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QueueCap {
    #[default]
    Inherit,
    Capped(NonZeroU32),
}

impl QueueCap {
    /// The ceiling actually in force. A queue cap of 4 under an app cap of 3
    /// yields 3. This never rewrites the app's own setting.
    pub fn effective(self, app_cap: u32) -> u32 {
        match self {
            Self::Inherit => app_cap,
            Self::Capped(n) => app_cap.min(n.get()),
        }
    }
}

/// What happens to a deleted queue's tasks. Never a file operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeleteDisposition {
    /// Keep them held: not eligible, and distinct from a user pause.
    Hold,
    /// Release them as ordinary paused tasks.
    Release,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueMeta {
    pub id: QueueId,
    pub name: String,
    pub cap: QueueCap,
    /// Admission gate. Stop closes this BEFORE pausing active tasks, so no
    /// task can slip into a slot during the stop.
    pub admitting: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueueError {
    FeatureDisabled,
    EmptyName,
    DuplicateName(String),
    UnknownQueue(QueueId),
    UnknownTask(TaskId),
    AlreadyMember {
        task: TaskId,
        queue: QueueId,
    },
    NotAMember {
        task: TaskId,
        queue: QueueId,
    },
    /// Reorder must be a permutation of the current members, no more, no less.
    NotAPermutation,
    CannotDeleteMain,
}

impl std::fmt::Display for QueueError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::FeatureDisabled => write!(f, "managed queues are not enabled"),
            Self::EmptyName => write!(f, "a queue name must not be empty"),
            Self::DuplicateName(n) => write!(f, "a queue named '{n}' already exists"),
            Self::UnknownQueue(q) => write!(f, "unknown queue {}", q.0),
            Self::UnknownTask(t) => write!(f, "unknown task {}", t.0),
            Self::AlreadyMember { task, queue } => {
                write!(f, "task {} already belongs to queue {}", task.0, queue.0)
            }
            Self::NotAMember { task, queue } => {
                write!(f, "task {} is not in queue {}", task.0, queue.0)
            }
            Self::NotAPermutation => {
                write!(f, "reorder must list every current member exactly once")
            }
            Self::CannotDeleteMain => write!(f, "the Main managed queue cannot be deleted"),
        }
    }
}

impl std::error::Error for QueueError {}

/// The outcome of a delete, for the caller to apply to real tasks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeleteOutcome {
    pub disposition: DeleteDisposition,
    pub tasks: Vec<TaskId>,
}

#[derive(Clone, Debug, Default)]
pub struct QueueTable {
    enabled: bool,
    next_id: u64,
    main: Option<QueueId>,
    queues: BTreeMap<QueueId, QueueMeta>,
    /// Queue display/creation order. Independent of member order.
    queue_order: Vec<QueueId>,
    membership: HashMap<TaskId, QueueId>,
    order: HashMap<QueueId, Vec<TaskId>>,
    /// Tasks held by a deleted queue. Kept distinct from a user pause so a
    /// later release can tell them apart.
    held: BTreeSet<TaskId>,
}

impl QueueTable {
    /// Turning the feature on creates Main. It does not touch ordinary tasks.
    pub fn enable(&mut self) -> QueueId {
        self.enabled = true;
        if let Some(id) = self.main {
            return id;
        }
        let id = self.mint("Main");
        self.main = Some(id);
        id
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn main(&self) -> Option<QueueId> {
        self.main
    }

    pub fn create(&mut self, name: &str, cap: QueueCap) -> Result<QueueId, QueueError> {
        if !self.enabled {
            return Err(QueueError::FeatureDisabled);
        }
        let name = name.trim();
        if name.is_empty() {
            return Err(QueueError::EmptyName);
        }
        if self.queues.values().any(|q| q.name == name) {
            return Err(QueueError::DuplicateName(name.to_string()));
        }
        Ok(self.mint_with(name, cap))
    }

    pub fn rename(&mut self, id: QueueId, name: &str) -> Result<(), QueueError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(QueueError::EmptyName);
        }
        if self.queues.values().any(|q| q.id != id && q.name == name) {
            return Err(QueueError::DuplicateName(name.to_string()));
        }
        self.meta_mut(id)?.name = name.to_string();
        Ok(())
    }

    pub fn set_cap(&mut self, id: QueueId, cap: QueueCap) -> Result<(), QueueError> {
        self.meta_mut(id)?.cap = cap;
        Ok(())
    }

    /// Closes admission durably. Returns the members the caller may then
    /// pause; it does not decide ownership, and it never touches unrelated
    /// tasks or re-eligibles a user-paused one.
    pub fn close_admission(&mut self, id: QueueId) -> Result<Vec<TaskId>, QueueError> {
        self.meta_mut(id)?.admitting = false;
        Ok(self.members(id).to_vec())
    }

    pub fn open_admission(&mut self, id: QueueId) -> Result<(), QueueError> {
        self.meta_mut(id)?.admitting = true;
        Ok(())
    }

    /// Removes metadata and membership only. The caller applies the
    /// disposition to real tasks; no file is touched here.
    pub fn delete(
        &mut self,
        id: QueueId,
        disposition: DeleteDisposition,
    ) -> Result<DeleteOutcome, QueueError> {
        if self.main == Some(id) {
            return Err(QueueError::CannotDeleteMain);
        }
        if !self.queues.contains_key(&id) {
            return Err(QueueError::UnknownQueue(id));
        }
        let tasks = self.order.remove(&id).unwrap_or_default();
        for t in &tasks {
            self.membership.remove(t);
            if disposition == DeleteDisposition::Hold {
                self.held.insert(*t);
            }
        }
        self.queues.remove(&id);
        self.queue_order.retain(|q| *q != id);
        Ok(DeleteOutcome { disposition, tasks })
    }

    pub fn add(&mut self, queue: QueueId, task: TaskId) -> Result<(), QueueError> {
        if !self.queues.contains_key(&queue) {
            return Err(QueueError::UnknownQueue(queue));
        }
        if let Some(existing) = self.membership.get(&task) {
            return Err(QueueError::AlreadyMember {
                task,
                queue: *existing,
            });
        }
        self.membership.insert(task, queue);
        self.order.entry(queue).or_default().push(task);
        self.held.remove(&task);
        Ok(())
    }

    pub fn remove(&mut self, task: TaskId) -> Result<QueueId, QueueError> {
        let queue = self
            .membership
            .remove(&task)
            .ok_or(QueueError::UnknownTask(task))?;
        if let Some(list) = self.order.get_mut(&queue) {
            list.retain(|t| *t != task);
        }
        Ok(queue)
    }

    /// Reorder by stable ids. Must be a permutation of the current members,
    /// so a reorder can never silently add or drop membership.
    pub fn reorder(&mut self, queue: QueueId, ids: &[TaskId]) -> Result<(), QueueError> {
        if !self.queues.contains_key(&queue) {
            return Err(QueueError::UnknownQueue(queue));
        }
        let current = self.order.get(&queue).cloned().unwrap_or_default();
        let proposed: BTreeSet<TaskId> = ids.iter().copied().collect();
        if ids.len() != current.len() || proposed.len() != ids.len() {
            return Err(QueueError::NotAPermutation);
        }
        if current.iter().any(|t| !proposed.contains(t)) {
            return Err(QueueError::NotAPermutation);
        }
        self.order.insert(queue, ids.to_vec());
        Ok(())
    }

    pub fn queue_of(&self, task: TaskId) -> Option<QueueId> {
        self.membership.get(&task).copied()
    }

    pub fn members(&self, queue: QueueId) -> &[TaskId] {
        self.order.get(&queue).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn ordinal(&self, queue: QueueId, task: TaskId) -> Option<usize> {
        self.members(queue).iter().position(|t| *t == task)
    }

    pub fn meta(&self, id: QueueId) -> Option<&QueueMeta> {
        self.queues.get(&id)
    }

    pub fn queues(&self) -> impl Iterator<Item = &QueueMeta> {
        self.queue_order.iter().filter_map(|id| self.queues.get(id))
    }

    pub fn next_id(&self) -> u64 {
        self.next_id
    }

    /// Rebuild a table from a store snapshot that has already been validated.
    /// `next_id` is the last minted id. A disabled feature restores as empty,
    /// so ordinary tasks are not enrolled by the act of loading.
    pub fn restore(
        enabled: bool,
        next_id: u64,
        main: Option<QueueId>,
        ordered: Vec<(QueueMeta, Vec<TaskId>)>,
        held: impl IntoIterator<Item = TaskId>,
    ) -> Result<Self, QueueError> {
        if !enabled {
            return Ok(Self::default());
        }
        let main = main.ok_or(QueueError::FeatureDisabled)?;
        let mut table = Self {
            enabled: true,
            next_id,
            main: Some(main),
            ..Self::default()
        };
        let mut saw_main = false;
        for (meta, members) in ordered {
            if meta.id == main {
                saw_main = true;
            }
            if table.queues.contains_key(&meta.id) {
                return Err(QueueError::UnknownQueue(meta.id));
            }
            table.queue_order.push(meta.id);
            for task in &members {
                if let Some(existing) = table.membership.insert(*task, meta.id) {
                    let _ = existing;
                    return Err(QueueError::AlreadyMember {
                        task: *task,
                        queue: meta.id,
                    });
                }
            }
            table.order.insert(meta.id, members);
            table.queues.insert(meta.id, meta);
        }
        if !saw_main {
            return Err(QueueError::UnknownQueue(main));
        }
        for task in held {
            if let Some(queue) = table.membership.get(&task).copied() {
                return Err(QueueError::AlreadyMember { task, queue });
            }
            table.held.insert(task);
        }
        Ok(table)
    }

    pub fn is_held(&self, task: TaskId) -> bool {
        self.held.contains(&task)
    }

    pub fn held(&self) -> impl Iterator<Item = TaskId> + '_ {
        self.held.iter().copied()
    }

    /// Release a held task as an ordinary task. Still never a file operation.
    pub fn release_held(&mut self, task: TaskId) -> bool {
        self.held.remove(&task)
    }

    fn mint(&mut self, name: &str) -> QueueId {
        self.mint_with(name, QueueCap::Inherit)
    }

    fn mint_with(&mut self, name: &str, cap: QueueCap) -> QueueId {
        self.next_id += 1;
        let id = QueueId(self.next_id);
        self.queues.insert(
            id,
            QueueMeta {
                id,
                name: name.to_string(),
                cap,
                admitting: true,
            },
        );
        self.queue_order.push(id);
        self.order.insert(id, Vec::new());
        id
    }

    fn meta_mut(&mut self, id: QueueId) -> Result<&mut QueueMeta, QueueError> {
        self.queues.get_mut(&id).ok_or(QueueError::UnknownQueue(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn capped(n: u32) -> QueueCap {
        QueueCap::Capped(NonZeroU32::new(n).unwrap())
    }

    fn table() -> (QueueTable, QueueId) {
        let mut t = QueueTable::default();
        let main = t.enable();
        (t, main)
    }

    #[test]
    fn main_exists_only_when_the_feature_is_enabled() {
        let mut t = QueueTable::default();
        assert!(!t.is_enabled());
        assert_eq!(t.main(), None);
        assert_eq!(t.queues().count(), 0);
        assert_eq!(
            t.create("x", QueueCap::Inherit),
            Err(QueueError::FeatureDisabled)
        );
        let main = t.enable();
        assert!(t.is_enabled());
        assert_eq!(t.main(), Some(main));
        assert_eq!(t.meta(main).unwrap().name, "Main");
        // Enabling twice does not mint a second Main.
        assert_eq!(t.enable(), main);
        assert_eq!(t.queues().count(), 1);
    }

    #[test]
    fn ordinary_tasks_are_not_migrated_or_paused_by_enabling_or_creating() {
        let mut t = QueueTable::default();
        let ordinary = [TaskId(1), TaskId(2), TaskId(3)];
        t.enable();
        t.create("Batch", capped(2)).unwrap();
        for id in ordinary {
            assert_eq!(t.queue_of(id), None, "task {} was migrated", id.0);
            assert!(!t.is_held(id), "task {} was paused", id.0);
        }
        assert_eq!(t.held().count(), 0);
    }

    #[test]
    fn a_task_belongs_to_at_most_one_queue() {
        let (mut t, main) = table();
        let other = t.create("Batch", QueueCap::Inherit).unwrap();
        t.add(main, TaskId(1)).unwrap();
        assert_eq!(
            t.add(other, TaskId(1)),
            Err(QueueError::AlreadyMember {
                task: TaskId(1),
                queue: main
            })
        );
        assert_eq!(t.members(other), &[]);
        assert_eq!(t.queue_of(TaskId(1)), Some(main));
        // Moving is an explicit remove then add, never a silent steal.
        t.remove(TaskId(1)).unwrap();
        t.add(other, TaskId(1)).unwrap();
        assert_eq!(t.members(main), &[]);
        assert_eq!(t.queue_of(TaskId(1)), Some(other));
    }

    #[test]
    fn the_effective_ceiling_is_the_lower_of_queue_and_app_cap() {
        assert_eq!(capped(4).effective(3), 3, "queue 4 under app 3 displays 3");
        assert_eq!(capped(2).effective(3), 2);
        assert_eq!(capped(3).effective(3), 3);
        assert_eq!(QueueCap::Inherit.effective(3), 3);
        assert_eq!(QueueCap::Inherit.effective(1), 1);
        // The app setting is a plain input; nothing here rewrites it.
        let app_cap = 3;
        let _ = capped(4).effective(app_cap);
        assert_eq!(app_cap, 3);
    }

    #[test]
    fn names_are_unique_and_non_empty_and_rename_keeps_identity() {
        let (mut t, main) = table();
        assert_eq!(
            t.create("  ", QueueCap::Inherit),
            Err(QueueError::EmptyName)
        );
        let q = t.create("Batch", QueueCap::Inherit).unwrap();
        assert_eq!(
            t.create("Batch", QueueCap::Inherit),
            Err(QueueError::DuplicateName("Batch".into()))
        );
        assert_eq!(
            t.create("Main", QueueCap::Inherit),
            Err(QueueError::DuplicateName("Main".into()))
        );
        t.add(q, TaskId(9)).unwrap();
        t.rename(q, "Nightly").unwrap();
        assert_eq!(t.meta(q).unwrap().name, "Nightly");
        assert_eq!(t.queue_of(TaskId(9)), Some(q), "rename changed identity");
        assert_eq!(t.members(q), &[TaskId(9)]);
        assert_eq!(
            t.rename(q, "Main"),
            Err(QueueError::DuplicateName("Main".into()))
        );
        assert_eq!(t.rename(q, ""), Err(QueueError::EmptyName));
        assert_eq!(
            t.rename(main, "Main"),
            Ok(()),
            "renaming to its own name is fine"
        );
    }

    #[test]
    fn adding_appends_without_disturbing_existing_ordinals() {
        let (mut t, main) = table();
        for i in 1..=4u64 {
            t.add(main, TaskId(i)).unwrap();
        }
        assert_eq!(
            t.members(main),
            &[TaskId(1), TaskId(2), TaskId(3), TaskId(4)]
        );
        for (i, id) in (1..=4u64).enumerate() {
            assert_eq!(t.ordinal(main, TaskId(id)), Some(i));
        }
        t.add(main, TaskId(5)).unwrap();
        assert_eq!(t.ordinal(main, TaskId(1)), Some(0));
        assert_eq!(t.ordinal(main, TaskId(4)), Some(3));
        assert_eq!(t.ordinal(main, TaskId(5)), Some(4));
    }

    #[test]
    fn reorder_acts_on_stable_ids_and_must_be_a_permutation() {
        let (mut t, main) = table();
        for i in 1..=3u64 {
            t.add(main, TaskId(i)).unwrap();
        }
        t.reorder(main, &[TaskId(3), TaskId(1), TaskId(2)]).unwrap();
        assert_eq!(t.members(main), &[TaskId(3), TaskId(1), TaskId(2)]);
        assert_eq!(t.ordinal(main, TaskId(3)), Some(0));
        // Dropping a member, duplicating one, or introducing a stranger is refused.
        assert_eq!(
            t.reorder(main, &[TaskId(3), TaskId(1)]),
            Err(QueueError::NotAPermutation)
        );
        assert_eq!(
            t.reorder(main, &[TaskId(3), TaskId(1), TaskId(1)]),
            Err(QueueError::NotAPermutation)
        );
        assert_eq!(
            t.reorder(main, &[TaskId(3), TaskId(1), TaskId(99)]),
            Err(QueueError::NotAPermutation)
        );
        // A refused reorder leaves the order untouched.
        assert_eq!(t.members(main), &[TaskId(3), TaskId(1), TaskId(2)]);
    }

    #[test]
    fn a_ui_sort_does_not_reorder_membership() {
        let (mut t, main) = table();
        for i in [3u64, 1, 2] {
            t.add(main, TaskId(i)).unwrap();
        }
        let before = t.members(main).to_vec();
        // What a UI column sort does: sort a COPY for display.
        let mut displayed = before.clone();
        displayed.sort();
        assert_eq!(displayed, &[TaskId(1), TaskId(2), TaskId(3)]);
        assert_eq!(
            t.members(main),
            before.as_slice(),
            "display sort leaked into membership"
        );
        assert_eq!(t.ordinal(main, TaskId(3)), Some(0));
    }

    #[test]
    fn deleting_a_queue_holds_its_tasks_and_never_touches_files() {
        let (mut t, _main) = table();
        let q = t.create("Batch", QueueCap::Inherit).unwrap();
        for i in 1..=3u64 {
            t.add(q, TaskId(i)).unwrap();
        }
        let out = t.delete(q, DeleteDisposition::Hold).unwrap();
        assert_eq!(out.disposition, DeleteDisposition::Hold);
        assert_eq!(out.tasks, vec![TaskId(1), TaskId(2), TaskId(3)]);
        assert_eq!(t.meta(q), None);
        for i in 1..=3u64 {
            assert_eq!(
                t.queue_of(TaskId(i)),
                None,
                "membership survived the delete"
            );
            assert!(t.is_held(TaskId(i)), "task {} was not held", i);
        }
        // Held is distinguishable from an ordinary task and can be released.
        assert!(t.release_held(TaskId(2)));
        assert!(!t.is_held(TaskId(2)));
        assert!(
            !t.release_held(TaskId(2)),
            "release is not idempotent-by-accident"
        );
        assert_eq!(t.held().collect::<Vec<_>>(), vec![TaskId(1), TaskId(3)]);
    }

    #[test]
    fn deleting_a_queue_can_instead_release_tasks_as_ordinary() {
        let (mut t, _main) = table();
        let q = t.create("Batch", QueueCap::Inherit).unwrap();
        t.add(q, TaskId(7)).unwrap();
        let out = t.delete(q, DeleteDisposition::Release).unwrap();
        assert_eq!(out.disposition, DeleteDisposition::Release);
        assert_eq!(out.tasks, vec![TaskId(7)]);
        assert!(!t.is_held(TaskId(7)), "released tasks must not be held");
        assert_eq!(t.queue_of(TaskId(7)), None);
        assert_eq!(t.held().count(), 0);
    }

    #[test]
    fn main_cannot_be_deleted_and_unknown_queues_are_refused() {
        let (mut t, main) = table();
        assert_eq!(
            t.delete(main, DeleteDisposition::Release),
            Err(QueueError::CannotDeleteMain)
        );
        assert_eq!(
            t.delete(QueueId(999), DeleteDisposition::Hold),
            Err(QueueError::UnknownQueue(QueueId(999)))
        );
        assert!(t.meta(main).is_some());
    }

    #[test]
    fn removing_a_task_closes_the_gap_without_renumbering_others() {
        let (mut t, main) = table();
        for i in 1..=4u64 {
            t.add(main, TaskId(i)).unwrap();
        }
        assert_eq!(t.remove(TaskId(2)), Ok(main));
        assert_eq!(t.members(main), &[TaskId(1), TaskId(3), TaskId(4)]);
        assert_eq!(t.ordinal(main, TaskId(3)), Some(1));
        assert_eq!(t.remove(TaskId(2)), Err(QueueError::UnknownTask(TaskId(2))));
        // Re-adding is allowed once it is no longer a member.
        t.add(main, TaskId(2)).unwrap();
        assert_eq!(
            t.members(main),
            &[TaskId(1), TaskId(3), TaskId(4), TaskId(2)]
        );
    }

    #[test]
    fn unknown_queues_and_tasks_are_refused_rather_than_ignored() {
        let (mut t, main) = table();
        let ghost = QueueId(4242);
        assert_eq!(
            t.add(ghost, TaskId(1)),
            Err(QueueError::UnknownQueue(ghost))
        );
        assert_eq!(t.reorder(ghost, &[]), Err(QueueError::UnknownQueue(ghost)));
        assert_eq!(
            t.set_cap(ghost, capped(2)),
            Err(QueueError::UnknownQueue(ghost))
        );
        assert_eq!(t.rename(ghost, "x"), Err(QueueError::UnknownQueue(ghost)));
        assert_eq!(t.members(ghost), &[]);
        assert_eq!(t.ordinal(main, TaskId(1)), None);
        assert_eq!(
            t.close_admission(ghost),
            Err(QueueError::UnknownQueue(ghost))
        );
        assert_eq!(
            t.open_admission(ghost),
            Err(QueueError::UnknownQueue(ghost))
        );
        assert!(t.meta(main).unwrap().admitting, "a new queue starts open");
    }

    #[test]
    fn rapid_create_add_reorder_remove_delete_stays_consistent() {
        let (mut t, main) = table();
        let mut live = Vec::new();
        for round in 0..20u64 {
            let q = t.create(&format!("q{round}"), capped(2)).unwrap();
            live.push(q);
            for i in 0..4u64 {
                t.add(q, TaskId(round * 10 + i)).unwrap();
            }
            let mut ids = t.members(q).to_vec();
            ids.reverse();
            t.reorder(q, &ids).unwrap();
            assert_eq!(t.members(q), ids.as_slice());
            t.remove(TaskId(round * 10)).unwrap();
            assert_eq!(t.members(q).len(), 3);
            if round % 2 == 0 {
                let out = t.delete(q, DeleteDisposition::Hold).unwrap();
                assert_eq!(out.tasks.len(), 3);
                live.retain(|x| *x != q);
            }
        }
        // Every surviving member still resolves to a live queue, and no task
        // is a member of two queues.
        let mut seen = BTreeSet::new();
        for q in t.queues() {
            for task in t.members(q.id) {
                assert!(seen.insert(*task), "task {} in two queues", task.0);
                assert_eq!(t.queue_of(*task), Some(q.id));
            }
        }
        assert!(t.meta(main).is_some());
        for q in &live {
            assert!(t.meta(*q).is_some());
        }
    }

    #[test]
    fn queue_display_order_is_independent_of_member_order() {
        let (mut t, main) = table();
        let a = t.create("A", QueueCap::Inherit).unwrap();
        let b = t.create("B", QueueCap::Inherit).unwrap();
        t.add(a, TaskId(1)).unwrap();
        t.add(b, TaskId(2)).unwrap();
        t.reorder(a, &[TaskId(1)]).unwrap();
        let names: Vec<&str> = t.queues().map(|q| q.name.as_str()).collect();
        assert_eq!(names, vec!["Main", "A", "B"]);
        assert_eq!(t.members(main), &[]);
    }
}
