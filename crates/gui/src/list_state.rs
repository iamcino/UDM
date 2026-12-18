//! Pure-Rust viewport math and selection state for the DownloadsView list.

use std::collections::BTreeSet;

pub const HEADER_HEIGHT_PX: f32 = 36.0;
pub const ROW_HEIGHT_PX: f32 = 72.0;
#[allow(dead_code)]
pub const ROW_HEIGHT_COMPACT_PX: f32 = 56.0;

/// Height of the list body after excluding the fixed table header.
pub fn body_height(container_height: f32, header_height: f32) -> f32 {
    (container_height - header_height).max(0.0)
}

/// Whole-row visible capacity, excluding the header, with a floor of 1 row.
pub fn visible_rows(container_height: f32, header_height: f32, row_height: f32) -> usize {
    if row_height <= 0.0 {
        return 1;
    }
    ((body_height(container_height, header_height) / row_height).floor() as usize).max(1)
}

/// Maximum valid vertical scroll offset for `row_count` rows.
pub fn max_scroll_y(
    row_count: usize,
    container_height: f32,
    header_height: f32,
    row_height: f32,
) -> f32 {
    let content = (row_count as f32) * row_height.max(0.0);
    (content - body_height(container_height, header_height)).max(0.0)
}

/// Clamp-only vertical scroll offset (no quantization to row boundaries, no debounce).
pub fn clamp_scroll_y(
    scroll_y: f32,
    row_count: usize,
    container_height: f32,
    header_height: f32,
    row_height: f32,
) -> f32 {
    let max_y = max_scroll_y(row_count, container_height, header_height, row_height);
    scroll_y.clamp(0.0, max_y)
}

/// PageDown moves by `visible_rows * row_height`, clamped to `[0, max_scroll_y]`.
pub fn page_down_scroll_y(
    scroll_y: f32,
    row_count: usize,
    container_height: f32,
    header_height: f32,
    row_height: f32,
) -> f32 {
    let step = (visible_rows(container_height, header_height, row_height) as f32) * row_height;
    clamp_scroll_y(
        scroll_y + step,
        row_count,
        container_height,
        header_height,
        row_height,
    )
}

/// PageUp moves up by `visible_rows * row_height`, clamped to `[0, max_scroll_y]`.
pub fn page_up_scroll_y(
    scroll_y: f32,
    row_count: usize,
    container_height: f32,
    header_height: f32,
    row_height: f32,
) -> f32 {
    let step = (visible_rows(container_height, header_height, row_height) as f32) * row_height;
    clamp_scroll_y(
        scroll_y - step,
        row_count,
        container_height,
        header_height,
        row_height,
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum KeyAction {
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Space,
    Escape,
    SelectAll,
    Delete,
}

impl KeyAction {
    #[allow(dead_code)]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "up" => Some(Self::Up),
            "down" => Some(Self::Down),
            "home" => Some(Self::Home),
            "end" => Some(Self::End),
            "page-up" => Some(Self::PageUp),
            "page-down" => Some(Self::PageDown),
            "space" => Some(Self::Space),
            "escape" => Some(Self::Escape),
            "select-all" => Some(Self::SelectAll),
            "delete" => Some(Self::Delete),
            _ => None,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct KeyOutcome {
    pub changed: bool,
    pub delete_requested: bool,
    pub reveal_index: Option<usize>,
}

/// Session-only list selection, anchor, and keyboard cursor keyed by task id.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SelectionState {
    pub selected: BTreeSet<u64>,
    pub anchor: Option<u64>,
    pub cursor: Option<u64>,
}

impl SelectionState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Handle a row click. Range selection (`shift`) follows `display_order`.
    /// Returns `Some(id)` on a plain click so the caller can move detail focus.
    pub fn click(
        &mut self,
        id: u64,
        ctrl: bool,
        shift: bool,
        display_order: &[u64],
    ) -> Option<u64> {
        if shift {
            if let Some(anchor_id) = self.anchor {
                if let (Some(a), Some(b)) = (
                    display_order.iter().position(|x| *x == anchor_id),
                    display_order.iter().position(|x| *x == id),
                ) {
                    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                    for x in &display_order[lo..=hi] {
                        self.selected.insert(*x);
                    }
                    self.cursor = Some(id);
                    return None;
                }
            }
            self.selected.clear();
            self.selected.insert(id);
            self.anchor = Some(id);
            self.cursor = Some(id);
            None
        } else if ctrl {
            if !self.selected.remove(&id) {
                self.selected.insert(id);
            }
            self.anchor = Some(id);
            self.cursor = Some(id);
            None
        } else {
            self.selected.clear();
            self.selected.insert(id);
            self.anchor = Some(id);
            self.cursor = Some(id);
            Some(id)
        }
    }

    pub fn toggle(&mut self, id: u64) {
        if !self.selected.remove(&id) {
            self.selected.insert(id);
        }
        self.anchor = Some(id);
        self.cursor = Some(id);
    }

    pub fn select_all(&mut self, display_order: &[u64]) {
        self.selected.extend(display_order.iter().copied());
    }

    pub fn clear(&mut self) {
        self.selected.clear();
        self.anchor = None;
    }

    /// Prune selection, anchor, and cursor to `visible_order` (called on
    /// filter, category, refresh, and delete).
    pub fn prune(&mut self, visible_order: &[u64]) {
        let visible: BTreeSet<u64> = visible_order.iter().copied().collect();
        self.selected.retain(|id| visible.contains(id));
        if let Some(a) = self.anchor {
            if !visible.contains(&a) {
                self.anchor = None;
            }
        }
        if let Some(c) = self.cursor {
            if !visible.contains(&c) {
                self.cursor = None;
            }
        }
    }

    pub fn handle_key(
        &mut self,
        action: KeyAction,
        shift: bool,
        ctrl: bool,
        visible_rows: usize,
        display_order: &[u64],
    ) -> KeyOutcome {
        let mut out = KeyOutcome::default();
        match action {
            KeyAction::Escape => {
                if !self.selected.is_empty() || self.anchor.is_some() {
                    self.clear();
                    out.changed = true;
                }
                return out;
            }
            KeyAction::SelectAll => {
                if !display_order.is_empty() {
                    self.select_all(display_order);
                    out.changed = true;
                }
                return out;
            }
            KeyAction::Delete => {
                if !self.selected.is_empty() || self.cursor.is_some() {
                    out.delete_requested = true;
                }
                return out;
            }
            KeyAction::Space => {
                if let Some(id) = self.cursor {
                    if display_order.contains(&id) {
                        self.toggle(id);
                        out.changed = true;
                    }
                }
                return out;
            }
            KeyAction::Up
            | KeyAction::Down
            | KeyAction::Home
            | KeyAction::End
            | KeyAction::PageUp
            | KeyAction::PageDown => {}
        }

        if display_order.is_empty() {
            return out;
        }
        let _ = ctrl;
        let last = display_order.len() - 1;
        let cur_idx = self
            .cursor
            .and_then(|id| display_order.iter().position(|x| *x == id));
        let step = visible_rows.max(1);
        let next_idx = match action {
            KeyAction::Up => cur_idx.map(|i| i.saturating_sub(1)).unwrap_or(last),
            KeyAction::Down => cur_idx.map(|i| (i + 1).min(last)).unwrap_or(0),
            KeyAction::Home => 0,
            KeyAction::End => last,
            KeyAction::PageUp => cur_idx.map(|i| i.saturating_sub(step)).unwrap_or(0),
            KeyAction::PageDown => cur_idx
                .map(|i| (i + step).min(last))
                .unwrap_or_else(|| step.min(last)),
            _ => unreachable!(),
        };

        let target_id = display_order[next_idx];
        if shift {
            let anchor_idx = self
                .anchor
                .and_then(|id| display_order.iter().position(|x| *x == id))
                .or(cur_idx)
                .unwrap_or(next_idx);
            let anchor_id = display_order[anchor_idx];
            let (lo, hi) = if anchor_idx <= next_idx {
                (anchor_idx, next_idx)
            } else {
                (next_idx, anchor_idx)
            };
            self.selected.clear();
            for x in &display_order[lo..=hi] {
                self.selected.insert(*x);
            }
            self.anchor = Some(anchor_id);
            self.cursor = Some(target_id);
        } else {
            self.selected.clear();
            self.selected.insert(target_id);
            self.anchor = Some(target_id);
            self.cursor = Some(target_id);
        }
        out.changed = true;
        out.reveal_index = Some(next_idx);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewport_excludes_header_from_row_math() {
        assert_eq!(body_height(251.0, HEADER_HEIGHT_PX), 215.0);
        assert_eq!(visible_rows(251.0, HEADER_HEIGHT_PX, ROW_HEIGHT_PX), 2);
        assert_eq!(visible_rows(252.0, HEADER_HEIGHT_PX, ROW_HEIGHT_PX), 3);
    }

    #[test]
    fn viewport_clamp_only_no_quantization_no_debounce() {
        assert_eq!(
            clamp_scroll_y(37.5, 10, 252.0, HEADER_HEIGHT_PX, ROW_HEIGHT_PX),
            37.5
        );
        assert_eq!(
            clamp_scroll_y(-15.0, 10, 252.0, HEADER_HEIGHT_PX, ROW_HEIGHT_PX),
            0.0
        );
        assert_eq!(
            clamp_scroll_y(999.0, 10, 252.0, HEADER_HEIGHT_PX, ROW_HEIGHT_PX),
            504.0
        );
    }

    #[test]
    fn viewport_min_one_row_even_when_body_smaller_than_row() {
        assert_eq!(visible_rows(50.0, HEADER_HEIGHT_PX, ROW_HEIGHT_PX), 1);
        assert_eq!(visible_rows(0.0, HEADER_HEIGHT_PX, ROW_HEIGHT_PX), 1);
    }

    #[test]
    fn viewport_pagedown_moves_by_visible_rows_and_clamps() {
        let y1 = page_down_scroll_y(0.0, 10, 252.0, HEADER_HEIGHT_PX, ROW_HEIGHT_PX);
        assert_eq!(y1, 216.0);
        let y2 = page_down_scroll_y(y1, 10, 252.0, HEADER_HEIGHT_PX, ROW_HEIGHT_PX);
        assert_eq!(y2, 432.0);
        let y3 = page_down_scroll_y(y2, 10, 252.0, HEADER_HEIGHT_PX, ROW_HEIGHT_PX);
        assert_eq!(y3, 504.0);
        let y4 = page_up_scroll_y(y3, 10, 252.0, HEADER_HEIGHT_PX, ROW_HEIGHT_PX);
        assert_eq!(y4, 288.0);
    }

    #[test]
    fn selection_range_follows_display_order_after_sort() {
        let display_order = [4, 2, 1, 3];
        let mut sel = SelectionState::new();
        sel.click(4, false, false, &display_order);
        sel.click(1, false, true, &display_order);
        let expected: BTreeSet<u64> = [4, 2, 1].into_iter().collect();
        assert_eq!(sel.selected, expected);
    }

    #[test]
    fn selection_prunes_on_filter_category_refresh_and_delete() {
        let initial = [10, 20, 30, 40];
        let mut sel = SelectionState::new();
        sel.click(20, false, false, &initial);
        sel.click(30, true, false, &initial);
        sel.prune(&[10, 20]);
        let expected: BTreeSet<u64> = [20].into_iter().collect();
        assert_eq!(sel.selected, expected);
        assert_eq!(sel.anchor, None);
        assert_eq!(sel.cursor, None);
    }

    #[test]
    fn selection_keyboard_table_arrows_shift_home_end_pagedown_space_ctrl_a_escape_delete() {
        let order = [101, 102, 103, 104, 105];
        let mut sel = SelectionState::new();

        let o = sel.handle_key(KeyAction::Down, false, false, 2, &order);
        assert!(o.changed);
        assert_eq!(o.reveal_index, Some(0));
        assert_eq!(sel.selected, [101].into_iter().collect());

        let o = sel.handle_key(KeyAction::PageDown, true, false, 2, &order);
        assert!(o.changed);
        assert_eq!(o.reveal_index, Some(2));
        assert_eq!(sel.selected, [101, 102, 103].into_iter().collect());

        let o = sel.handle_key(KeyAction::End, false, false, 2, &order);
        assert_eq!(o.reveal_index, Some(4));
        assert_eq!(sel.selected, [105].into_iter().collect());

        let o = sel.handle_key(KeyAction::Home, true, false, 2, &order);
        assert_eq!(o.reveal_index, Some(0));
        assert_eq!(
            sel.selected,
            [101, 102, 103, 104, 105].into_iter().collect()
        );

        let o = sel.handle_key(KeyAction::Space, false, false, 2, &order);
        assert!(o.changed);
        assert!(!sel.selected.contains(&101));

        let o = sel.handle_key(KeyAction::SelectAll, false, true, 2, &order);
        assert!(o.changed);
        assert_eq!(sel.selected.len(), 5);

        let o = sel.handle_key(KeyAction::Delete, false, false, 2, &order);
        assert!(o.delete_requested);

        let o = sel.handle_key(KeyAction::Escape, false, false, 2, &order);
        assert!(o.changed);
        assert!(sel.selected.is_empty());
    }
}
