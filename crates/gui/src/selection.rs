//! Pure selection, range-selection, pruning, and keyboard-navigation state
//! for the Downloads table (U7a).
//!
//! Kept free of Slint/engine handles so every keyboard action, display-order
//! range, and filter/category/delete prune invariant can be tested directly.

use std::collections::BTreeSet;

/// Session-only selection, cursor, anchor, and detail focus state.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SelectionState {
    pub selected: BTreeSet<u64>,
    pub anchor: Option<u64>,
    pub cursor: Option<u64>,
    pub focused: Option<u64>,
    pub last_checked: Option<u64>,
}

/// Keyboard actions supported by the Downloads list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAction {
    MoveUp { extend: bool },
    MoveDown { extend: bool },
    PageUp { extend: bool },
    PageDown { extend: bool },
    Home { extend: bool },
    End { extend: bool },
    ToggleSpace,
    SelectAll,
    ClearSelection,
    ActivateEnter,
    DeleteSelected,
}

/// Side effect requested by a keyboard action for the host `Gui` to perform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyEffect {
    None,
    Activate(u64),
    Delete(Vec<u64>),
}

impl KeyAction {
    /// Map a Slint key-action tag + shift modifier to a [`KeyAction`].
    pub fn from_tag(tag: &str, extend: bool) -> Option<Self> {
        match tag {
            "up" => Some(Self::MoveUp { extend }),
            "down" => Some(Self::MoveDown { extend }),
            "page-up" => Some(Self::PageUp { extend }),
            "page-down" => Some(Self::PageDown { extend }),
            "home" => Some(Self::Home { extend }),
            "end" => Some(Self::End { extend }),
            "space" => Some(Self::ToggleSpace),
            "select-all" => Some(Self::SelectAll),
            "clear" => Some(Self::ClearSelection),
            "enter" => Some(Self::ActivateEnter),
            "delete" => Some(Self::DeleteSelected),
            _ => None,
        }
    }
}

impl SelectionState {
    /// Toggle a single task via checkbox or `Space`.
    ///
    /// A5: checking an item updates `last_checked` and keeps the detail panel
    /// on the last-checked task; unchecking falls back to the remaining
    /// `last_checked` if any.
    pub fn toggle(&mut self, id: u64) {
        if self.selected.remove(&id) {
            if self.last_checked == Some(id) {
                self.last_checked = self.selected.iter().next_back().copied();
            }
            if self.focused == Some(id) {
                self.focused = self.last_checked;
            }
        } else {
            self.selected.insert(id);
            self.last_checked = Some(id);
            self.focused = Some(id);
        }
        self.anchor = Some(id);
        self.cursor = Some(id);
    }

    /// Handle a row click with optional `ctrl` and `shift` modifiers over
    /// the current `order` (display order).
    pub fn click(&mut self, id: u64, ctrl: bool, shift: bool, order: &[u64]) {
        if shift {
            self.select_range(order, id);
        } else if ctrl {
            self.toggle(id);
        } else {
            self.selected.clear();
            self.selected.insert(id);
            self.anchor = Some(id);
            self.cursor = Some(id);
            self.last_checked = Some(id);
            self.focused = Some(id);
        }
    }

    /// Select the inclusive range `[anchor..=target]` in `order` (display order).
    /// Falls back to single-selecting `target` when no valid anchor exists.
    pub fn select_range(&mut self, order: &[u64], target: u64) {
        if let Some(anchor_id) = self.anchor {
            if let (Some(a), Some(b)) = (
                order.iter().position(|x| *x == anchor_id),
                order.iter().position(|x| *x == target),
            ) {
                let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                for &x in &order[lo..=hi] {
                    self.selected.insert(x);
                }
                self.cursor = Some(target);
                self.last_checked = Some(target);
                self.focused = Some(target);
                return;
            }
        }
        self.selected.clear();
        self.selected.insert(target);
        self.anchor = Some(target);
        self.cursor = Some(target);
        self.last_checked = Some(target);
        self.focused = Some(target);
    }

    /// Select every task in `order`.
    pub fn select_all(&mut self, order: &[u64]) {
        self.selected.extend(order.iter().copied());
        if self.cursor.is_none() {
            self.cursor = order.first().copied();
        }
        if self.anchor.is_none() {
            self.anchor = self.cursor;
        }
        if self.focused.is_none() {
            self.focused = self.last_checked.or_else(|| order.last().copied());
        }
    }

    /// Clear multi-selection, cursor, and range anchor.
    pub fn clear(&mut self) {
        self.selected.clear();
        self.anchor = None;
        self.cursor = None;
        self.last_checked = None;
        self.focused = None;
    }

    /// Prune selection, anchor, cursor, and `last_checked` to `visible_order`
    /// (after filter, category, sort, or delete), and clear `focused` when the
    /// task no longer exists in `all_snapshot_ids`.
    pub fn prune(&mut self, visible_order: &[u64], all_snapshot_ids: &BTreeSet<u64>) {
        let visible_set: BTreeSet<u64> = visible_order.iter().copied().collect();
        self.selected.retain(|id| visible_set.contains(id));
        if let Some(a) = self.anchor {
            if !visible_set.contains(&a) {
                self.anchor = None;
            }
        }
        if let Some(c) = self.cursor {
            if !visible_set.contains(&c) {
                self.cursor = None;
            }
        }
        if let Some(lc) = self.last_checked {
            if !self.selected.contains(&lc) {
                self.last_checked = self.selected.iter().next_back().copied();
            }
        }
        if let Some(fid) = self.focused {
            if !all_snapshot_ids.contains(&fid) {
                self.focused = self.last_checked.filter(|id| all_snapshot_ids.contains(id));
            }
        }
    }

    /// Apply a keyboard action over `order` (display order).
    ///
    /// Maintains the A4 keyboard-only invariant at every step:
    /// - `selected` is always a subset of `order`
    /// - `anchor` and `cursor` (when `Some`) are always elements of `order`
    pub fn apply_key(&mut self, action: KeyAction, order: &[u64], page_size: usize) -> KeyEffect {
        match action {
            KeyAction::ClearSelection => {
                self.clear();
                // RULING-1028 port (UI567 escape): the keyboard clear
                // also drops the detail focus, not just the selection.
                self.focused = None;
                KeyEffect::None
            }
            KeyAction::SelectAll => {
                self.select_all(order);
                KeyEffect::None
            }
            KeyAction::ToggleSpace => {
                if let Some(&id) = self
                    .cursor
                    .as_ref()
                    .and_then(|c| order.iter().find(|x| *x == c))
                    .or_else(|| order.first())
                {
                    self.toggle(id);
                }
                KeyEffect::None
            }
            KeyAction::ActivateEnter => {
                let target = self
                    .cursor
                    .filter(|c| order.contains(c))
                    .or_else(|| {
                        self.selected
                            .iter()
                            .next()
                            .copied()
                            .filter(|s| order.contains(s))
                    })
                    .or_else(|| order.first().copied());
                if let Some(id) = target {
                    self.cursor = Some(id);
                    self.focused = Some(id);
                    KeyEffect::Activate(id)
                } else {
                    KeyEffect::None
                }
            }
            KeyAction::DeleteSelected => {
                let ids: Vec<u64> = if !self.selected.is_empty() {
                    order
                        .iter()
                        .copied()
                        .filter(|id| self.selected.contains(id))
                        .collect()
                } else if let Some(c) = self.cursor.filter(|c| order.contains(c)) {
                    vec![c]
                } else {
                    Vec::new()
                };
                if ids.is_empty() {
                    KeyEffect::None
                } else {
                    KeyEffect::Delete(ids)
                }
            }
            KeyAction::MoveUp { extend } => {
                self.move_step(order, -1, extend);
                KeyEffect::None
            }
            KeyAction::MoveDown { extend } => {
                self.move_step(order, 1, extend);
                KeyEffect::None
            }
            KeyAction::PageUp { extend } => {
                let step = -(page_size.max(1) as isize);
                self.move_step(order, step, extend);
                KeyEffect::None
            }
            KeyAction::PageDown { extend } => {
                let step = page_size.max(1) as isize;
                self.move_step(order, step, extend);
                KeyEffect::None
            }
            KeyAction::Home { extend } => {
                if let Some(&first) = order.first() {
                    self.move_to(order, first, extend);
                }
                KeyEffect::None
            }
            KeyAction::End { extend } => {
                if let Some(&last) = order.last() {
                    self.move_to(order, last, extend);
                }
                KeyEffect::None
            }
        }
    }

    fn move_step(&mut self, order: &[u64], delta: isize, extend: bool) {
        if order.is_empty() {
            return;
        }
        let cur_idx = self.cursor.and_then(|c| order.iter().position(|x| *x == c));
        let next_idx = match cur_idx {
            Some(i) => {
                let raw = i as isize + delta;
                raw.clamp(0, (order.len() - 1) as isize) as usize
            }
            None => {
                if delta >= 0 {
                    0
                } else {
                    order.len() - 1
                }
            }
        };
        if extend && self.anchor.is_none() {
            let anchor_idx = cur_idx.unwrap_or(next_idx);
            self.anchor = Some(order[anchor_idx]);
        }
        self.move_to(order, order[next_idx], extend);
    }

    fn move_to(&mut self, order: &[u64], target: u64, extend: bool) {
        if extend {
            if self.anchor.map(|a| !order.contains(&a)).unwrap_or(true) {
                self.anchor = self.cursor.filter(|c| order.contains(c)).or(Some(target));
            }
            self.selected.clear();
            self.select_range(order, target);
        } else {
            self.selected.clear();
            self.selected.insert(target);
            self.anchor = Some(target);
            self.cursor = Some(target);
            self.last_checked = Some(target);
            self.focused = Some(target);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_ids(ids: &[u64]) -> BTreeSet<u64> {
        ids.iter().copied().collect()
    }

    fn assert_invariant(state: &SelectionState, order: &[u64]) {
        let visible: BTreeSet<u64> = order.iter().copied().collect();
        for id in &state.selected {
            assert!(
                visible.contains(id),
                "selected id {id} must be in display order {order:?}"
            );
        }
        if let Some(a) = state.anchor {
            assert!(visible.contains(&a), "anchor {a} must be in display order");
        }
        if let Some(c) = state.cursor {
            assert!(visible.contains(&c), "cursor {c} must be in display order");
        }
    }

    #[test]
    fn keyboard_navigation_down_up_home_end_and_page() {
        let order = [10, 20, 30, 40, 50];
        let mut s = SelectionState::default();

        assert_eq!(
            s.apply_key(KeyAction::MoveDown { extend: false }, &order, 2),
            KeyEffect::None
        );
        assert_eq!(s.selected, all_ids(&[10]));
        assert_eq!(s.cursor, Some(10));
        assert_eq!(s.focused, Some(10));
        assert_invariant(&s, &order);

        s.apply_key(KeyAction::MoveDown { extend: false }, &order, 2);
        assert_eq!(s.selected, all_ids(&[20]));
        assert_eq!(s.cursor, Some(20));
        assert_eq!(s.focused, Some(20));
        assert_invariant(&s, &order);

        s.apply_key(KeyAction::PageDown { extend: false }, &order, 2);
        assert_eq!(s.selected, all_ids(&[40]));
        assert_eq!(s.cursor, Some(40));
        assert_invariant(&s, &order);

        s.apply_key(KeyAction::End { extend: false }, &order, 2);
        assert_eq!(s.selected, all_ids(&[50]));
        assert_eq!(s.cursor, Some(50));
        assert_invariant(&s, &order);

        s.apply_key(KeyAction::PageUp { extend: false }, &order, 2);
        assert_eq!(s.selected, all_ids(&[30]));
        assert_eq!(s.cursor, Some(30));
        assert_invariant(&s, &order);

        s.apply_key(KeyAction::MoveUp { extend: false }, &order, 2);
        assert_eq!(s.selected, all_ids(&[20]));
        assert_eq!(s.cursor, Some(20));
        assert_invariant(&s, &order);

        s.apply_key(KeyAction::Home { extend: false }, &order, 2);
        assert_eq!(s.selected, all_ids(&[10]));
        assert_eq!(s.cursor, Some(10));
        assert_invariant(&s, &order);
    }

    #[test]
    fn shift_range_selection_follows_display_order_not_id_order() {
        // Sorted display order is non-monotonic in task IDs.
        let order = [50, 10, 40, 20, 30];
        let mut s = SelectionState::default();

        // Start at 10 (index 1), Shift+Down twice -> [10, 40, 20].
        s.click(10, false, false, &order);
        s.apply_key(KeyAction::MoveDown { extend: true }, &order, 2);
        assert_eq!(s.selected, all_ids(&[10, 40]));
        assert_eq!(s.anchor, Some(10));
        assert_eq!(s.cursor, Some(40));
        assert_invariant(&s, &order);

        s.apply_key(KeyAction::MoveDown { extend: true }, &order, 2);
        assert_eq!(s.selected, all_ids(&[10, 40, 20]));
        assert_eq!(s.cursor, Some(20));
        assert_invariant(&s, &order);

        // Shift+Up shrinks back to [10, 40] because anchor stayed at 10.
        s.apply_key(KeyAction::MoveUp { extend: true }, &order, 2);
        assert_eq!(s.selected, all_ids(&[10, 40]));
        assert_eq!(s.cursor, Some(40));
        assert_invariant(&s, &order);

        // Shift+Home selects [50, 10].
        s.apply_key(KeyAction::Home { extend: true }, &order, 2);
        assert_eq!(s.selected, all_ids(&[50, 10]));
        assert_eq!(s.cursor, Some(50));
        assert_invariant(&s, &order);

        // Shift+End from anchor 10 selects [10, 40, 20, 30].
        s.apply_key(KeyAction::End { extend: true }, &order, 2);
        assert_eq!(s.selected, all_ids(&[10, 40, 20, 30]));
        assert_eq!(s.cursor, Some(30));
        assert_invariant(&s, &order);
    }

    #[test]
    fn space_toggle_and_bulk_keeps_detail_on_last_checked() {
        let order = [1, 2, 3];
        let mut s = SelectionState::default();

        // Space on first row checks 1 and focuses detail on 1.
        s.apply_key(KeyAction::ToggleSpace, &order, 2);
        assert_eq!(s.selected, all_ids(&[1]));
        assert_eq!(s.focused, Some(1));
        assert_eq!(s.last_checked, Some(1));

        // Checkbox toggle on 3 checks 3 and moves detail to 3 (last-checked).
        s.toggle(3);
        assert_eq!(s.selected, all_ids(&[1, 3]));
        assert_eq!(s.focused, Some(3));
        assert_eq!(s.last_checked, Some(3));

        // Unchecking 3 falls back detail to remaining checked item 1.
        s.toggle(3);
        assert_eq!(s.selected, all_ids(&[1]));
        assert_eq!(s.focused, Some(1));
        assert_eq!(s.last_checked, Some(1));
    }

    #[test]
    fn deselecting_last_row_and_direct_clear_drop_detail_focus() {
        let order = [1, 2];
        let mut s = SelectionState::default();

        s.toggle(1);
        assert_eq!(s.focused, Some(1));
        s.toggle(1);
        assert!(s.selected.is_empty());
        assert_eq!(s.last_checked, None);
        assert_eq!(s.focused, None);

        s.click(2, false, false, &order);
        assert_eq!(s.focused, Some(2));
        s.clear();
        assert!(s.selected.is_empty());
        assert_eq!(s.focused, None);
    }

    #[test]
    fn select_all_clear_enter_and_delete_actions() {
        let order = [11, 22, 33];
        let mut s = SelectionState::default();

        s.apply_key(KeyAction::SelectAll, &order, 2);
        assert_eq!(s.selected, all_ids(&[11, 22, 33]));
        assert_invariant(&s, &order);

        assert_eq!(
            s.apply_key(KeyAction::DeleteSelected, &order, 2),
            KeyEffect::Delete(vec![11, 22, 33])
        );

        s.apply_key(KeyAction::ClearSelection, &order, 2);
        assert!(s.selected.is_empty());
        assert_eq!(s.anchor, None);

        s.apply_key(KeyAction::MoveDown { extend: false }, &order, 2);
        assert_eq!(
            s.apply_key(KeyAction::ActivateEnter, &order, 2),
            KeyEffect::Activate(11)
        );
        assert_eq!(s.focused, Some(11));
    }

    #[test]
    fn clear_selection_via_keyboard_also_drops_focus_and_page_uses_page_size() {
        let order = [11, 22, 33, 44, 55];
        let mut s = SelectionState::default();
        s.click(22, false, false, &order);
        assert_eq!(s.focused, Some(22));
        s.apply_key(KeyAction::ClearSelection, &order, 2);
        assert!(s.selected.is_empty());
        assert_eq!(s.cursor, None);
        assert_eq!(s.focused, None);

        // Page step honors the caller-supplied page size (visible_rows).
        let mut s = SelectionState::default();
        s.apply_key(KeyAction::MoveDown { extend: false }, &order, 2);
        assert_eq!(s.cursor, Some(11));
        s.apply_key(KeyAction::PageDown { extend: false }, &order, 2);
        assert_eq!(s.cursor, Some(33));
    }

    #[test]
    fn prune_on_filter_category_and_delete() {
        let mut s = SelectionState::default();
        s.click(1, false, false, &[1, 2, 3]);
        s.toggle(2);
        s.toggle(3);
        assert_eq!(s.selected, all_ids(&[1, 2, 3]));
        assert_eq!(s.focused, Some(3));

        // Filter hides task 3 (still in snapshots).
        s.prune(&[1, 2], &all_ids(&[1, 2, 3]));
        assert_eq!(s.selected, all_ids(&[1, 2]));
        assert_eq!(s.anchor, None);
        assert_eq!(s.cursor, None);
        // Detail panel stays open when task 3 still exists in snapshots.
        assert_eq!(s.focused, Some(3));
        assert_invariant(&s, &[1, 2]);

        // Category change hides task 2 as well.
        s.prune(&[1], &all_ids(&[1, 2, 3]));
        assert_eq!(s.selected, all_ids(&[1]));
        assert_invariant(&s, &[1]);

        // Delete removes task 3 from snapshots completely: focused falls back to 1.
        s.prune(&[1], &all_ids(&[1, 2]));
        assert_eq!(s.focused, Some(1));
        assert_invariant(&s, &[1]);
    }
}
