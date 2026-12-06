//! A1 manual detail-slot book, keyed by task id.
//!
//! This is deliberately *not* the browser association book
//! ([`crate::detail_assoc::Book`]): it never holds a `(caller, tx)` pair, never
//! forges one, and never queries the integration coordinator. Opening a manual
//! detail window is an explicit user command on a selected task; closing it
//! removes the slot, so it can only come back from another explicit command.
//! There are no tombstones and no waiting phase - a task id that leaves the
//! snapshot keeps its slot and renders "Task no longer in list" through the
//! shared model builders.
//!
//! Pure Rust: no Slint, no engine calls. The window session that owns the
//! native handles lives in `crate::detail_manual`.

use std::collections::BTreeMap;

/// What one manual detail window remembers about its task. `filename` and
/// `url` are captured at open time and are only the fallback title and the
/// gone-state URL: live values always come from the snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManualSlot {
    pub task_id: u64,
    pub filename: String,
    pub url: String,
    /// Catalog key of a refused click, shown until the next successful one.
    pub action_error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ManualBook {
    slots: BTreeMap<u64, ManualSlot>,
}

impl ManualBook {
    pub fn new() -> Self {
        Self::default()
    }

    /// Open a slot for `task_id`. Returns false when it is already open, so
    /// the caller focuses the existing window instead of creating a second
    /// one. An already-open slot keeps its identity and its action error.
    pub fn open(&mut self, task_id: u64, filename: &str, url: &str) -> bool {
        if self.slots.contains_key(&task_id) {
            return false;
        }
        self.slots.insert(
            task_id,
            ManualSlot {
                task_id,
                filename: filename.to_string(),
                url: url.to_string(),
                action_error: String::new(),
            },
        );
        true
    }

    /// Close a slot. No tombstone is left: a reopen needs a new command.
    pub fn close(&mut self, task_id: u64) -> bool {
        self.slots.remove(&task_id).is_some()
    }

    pub fn is_open(&self, task_id: u64) -> bool {
        self.slots.contains_key(&task_id)
    }

    pub fn slot(&self, task_id: u64) -> Option<&ManualSlot> {
        self.slots.get(&task_id)
    }

    // Inspection for the acceptance tests, like Book::open_slots. Production
    // code asks about one id at a time and never enumerates the book.
    #[cfg(test)]
    pub fn ids(&self) -> Vec<u64> {
        self.slots.keys().copied().collect()
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// Record a refused click. Returns false for an unknown id, so a late
    /// reply from a closed window cannot resurrect it.
    pub fn set_action_error(&mut self, task_id: u64, key: &str) -> bool {
        match self.slots.get_mut(&task_id) {
            Some(slot) => {
                slot.action_error = key.to_string();
                true
            }
            None => false,
        }
    }

    pub fn clear_action_error(&mut self, task_id: u64) -> bool {
        match self.slots.get_mut(&task_id) {
            Some(slot) if !slot.action_error.is_empty() => {
                slot.action_error.clear();
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_is_idempotent_and_keeps_identity() {
        let mut book = ManualBook::new();
        assert!(book.open(7, "a.bin", "https://example.test/a.bin"));
        assert!(!book.open(7, "renamed.bin", "https://example.test/other"));
        assert_eq!(book.len(), 1);
        let slot = book.slot(7).expect("slot");
        assert_eq!(slot.task_id, 7);
        assert_eq!(slot.filename, "a.bin");
        assert_eq!(slot.url, "https://example.test/a.bin");
        assert!(slot.action_error.is_empty());
    }

    #[test]
    fn close_leaves_no_tombstone_and_reopen_needs_a_new_command() {
        let mut book = ManualBook::new();
        book.open(7, "a.bin", "https://example.test/a.bin");
        book.set_action_error(7, "Action unavailable");
        assert!(book.close(7));
        assert!(!book.close(7));
        assert!(!book.is_open(7));
        assert!(book.is_empty());
        assert_eq!(book.ids(), Vec::<u64>::new());
        // Nothing reopens it by itself; an explicit open starts clean.
        assert!(book.open(7, "a.bin", "https://example.test/a.bin"));
        assert!(book.slot(7).expect("slot").action_error.is_empty());
    }

    #[test]
    fn ids_are_stable_and_ordered() {
        let mut book = ManualBook::new();
        book.open(9, "c.bin", "https://example.test/c");
        book.open(2, "a.bin", "https://example.test/a");
        book.open(5, "b.bin", "https://example.test/b");
        assert_eq!(book.ids(), vec![2, 5, 9]);
        book.close(5);
        assert_eq!(book.ids(), vec![2, 9]);
    }

    #[test]
    fn a_vanished_id_keeps_its_slot() {
        let mut book = ManualBook::new();
        book.open(7, "a.bin", "https://example.test/a.bin");
        // The book is not pruned by the snapshot: rendering decides "gone".
        assert!(book.is_open(7));
        assert_eq!(book.slot(7).expect("slot").filename, "a.bin");
    }

    #[test]
    fn action_errors_only_touch_open_slots() {
        let mut book = ManualBook::new();
        assert!(!book.set_action_error(7, "Action unavailable"));
        assert!(!book.clear_action_error(7));
        book.open(7, "a.bin", "https://example.test/a.bin");
        assert!(!book.clear_action_error(7));
        assert!(book.set_action_error(7, "Action unavailable"));
        assert_eq!(
            book.slot(7).expect("slot").action_error,
            "Action unavailable"
        );
        assert!(book.clear_action_error(7));
        assert!(!book.clear_action_error(7));
        assert!(!book.set_action_error(8, "Action unavailable"));
    }

    #[test]
    fn separate_task_ids_never_share_a_slot() {
        let mut book = ManualBook::new();
        book.open(1, "one.bin", "https://example.test/1");
        book.open(2, "two.bin", "https://example.test/2");
        book.set_action_error(1, "Action unavailable");
        assert_eq!(book.slot(2).expect("slot").action_error, "");
        book.close(1);
        assert!(book.is_open(2));
        assert_eq!(book.len(), 1);
    }
}
