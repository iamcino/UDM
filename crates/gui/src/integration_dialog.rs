//! Integration confirmation dialog: queue, destination decision, and the
//! checks that must be true before a commit or a discard.
//!
//! The window calls [`Coordinator`] methods directly. Nothing here holds
//! the coordinator lock across a user wait or a probe. A timer or a
//! cached discovery row is never enough to commit or discard: the
//! transition asks [`transition_gate`] after `Coordinator::query`.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use usagi::category::{classify, validate_categories, CategoryRule};
use usagi::integration::{
    DiscoveryEntry, IntegrationIntent, IntegrationState, IntegrationStatus, UserDecision,
};
use usagi::util::{self, display_path};

use crate::media_pick::{self, MediaPick};
use crate::state::Gui;

/// Newest-first cap for `settings.recent_download_dirs`.
pub const RECENT_DIR_CAP: usize = 8;

/// One ordered, de-duplicated view of discovery.
///
/// Order is preparation time, then caller, then transaction id. The same
/// `(caller, tx)` is kept once. A later live copy replaces an expired
/// copy of that key so a stale notice cannot hide a still-prepared
/// transaction, and a second live copy cannot open a second dialog.
pub fn queue_from_discovery(entries: &[DiscoveryEntry]) -> Vec<DiscoveryEntry> {
    let mut sorted = entries.to_vec();
    sorted.sort_by(|a, b| {
        a.created_at_ms
            .cmp(&b.created_at_ms)
            .then(a.caller.cmp(&b.caller))
            .then(a.tx.cmp(&b.tx))
    });
    let mut seen: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut out: Vec<DiscoveryEntry> = Vec::with_capacity(sorted.len());
    for entry in sorted {
        let key = (entry.caller.clone(), entry.tx.clone());
        if let Some(&position) = seen.get(&key) {
            if out[position].expired && !entry.expired {
                out[position] = entry;
            }
            continue;
        }
        seen.insert(key, out.len());
        out.push(entry);
    }
    out
}

/// The next Prepared row to present. Expired rows and keys in `skip`
/// (the row already on screen, or one this session already closed)
/// stay out of the dialog.
pub fn next_live<'a>(
    queue: &'a [DiscoveryEntry],
    skip: &BTreeSet<(String, String)>,
) -> Option<&'a DiscoveryEntry> {
    queue
        .iter()
        .find(|entry| !entry.expired && !skip.contains(&(entry.caller.clone(), entry.tx.clone())))
}

/// What a fresh discovery pass says about the row currently on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrontUpdate {
    StillLive,
    LockExpired,
    /// No longer in discovery: committed, discarded, or otherwise gone.
    /// Close the window. Do not commit or discard again.
    ClosedElsewhere,
}

pub fn reconcile_front(caller: &str, tx: &str, queue: &[DiscoveryEntry]) -> FrontUpdate {
    match queue
        .iter()
        .find(|entry| entry.caller == caller && entry.tx == tx)
    {
        Some(entry) if entry.expired => FrontUpdate::LockExpired,
        Some(_) => FrontUpdate::StillLive,
        None => FrontUpdate::ClosedElsewhere,
    }
}

/// Authoritative answer of `Coordinator::query` before a button acts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransitionGate {
    /// Still `Prepared`. The button may commit or discard.
    Proceed,
    /// Expired. Lock submit. Closing only dismisses.
    LockExpired,
    /// Already committed, discarded, or otherwise not Prepared.
    /// Close. Do not send another transition.
    AlreadyHandled,
}

pub fn transition_gate(status: IntegrationStatus) -> TransitionGate {
    match status {
        IntegrationStatus::Prepared => TransitionGate::Proceed,
        IntegrationStatus::Expired => TransitionGate::LockExpired,
        IntegrationStatus::Committed
        | IntegrationStatus::Discarded
        | IntegrationStatus::Aborted
        | IntegrationStatus::RecoveryRequired
        | IntegrationStatus::NotFound
        | IntegrationStatus::Conflict
        // Wire v2 reply-only statuses: a returned record was handed back
        // to the browser; an offer is never shown in the dialog.
        | IntegrationStatus::Returned
        | IntegrationStatus::Offered => TransitionGate::AlreadyHandled,
    }
}

/// A commit landed when the record is `Committed`, including the
/// association-pending reply. An expiry reply is not a success.
pub fn commit_accepted(status: IntegrationStatus, state_committed: bool) -> bool {
    state_committed
        && matches!(
            status,
            IntegrationStatus::Committed | IntegrationStatus::RecoveryRequired
        )
}

/// Whether Slint should hide the dialog after the close callback returns.
///
/// `HideWindow` is applied after the callback. [`abandon`] may already
/// have shown the next record inside that callback. Hiding then conceals
/// the successor while `open` stays set, and [`tick`] never presents
/// another record until the process restarts.
///
/// Hide only when the close finished and no row is current. A rejected
/// close, or a successor already shown, stays on screen.
pub fn close_request_hides_window(close_completed: bool, successor_open: bool) -> bool {
    close_completed && !successor_open
}

/// Whether this paint must run `apply-appearance`.
///
/// A new dialog window starts with language index 0, which is also the
/// English main window, and with `Lang.english` false. Static labels read
/// that flag through `I18n.tr`. A check that applies only when the indexes
/// differ therefore skips the first English show, and the labels stay
/// Vietnamese while the countdown, built with the main window's translator,
/// is English. The first paint of each window instance applies even when
/// nothing differs. Later paints apply only when an index changed.
pub fn appearance_pending(applied: bool, differs: bool) -> bool {
    !applied || differs
}

/// window declares the same numbers. One logical-to-physical conversion
/// uses the target monitor's scale; refresh never converts again.
pub const INTEGRATION_DEFAULT_LOGICAL_W: f64 = 560.0;
pub const INTEGRATION_DEFAULT_LOGICAL_H: f64 = 540.0;
pub const INTEGRATION_MIN_LOGICAL_W: f64 = 560.0;
pub const INTEGRATION_MIN_LOGICAL_H: f64 = 540.0;

/// What one poll tick does with the dialog. A row that is already open
/// is only repainted. Opening the next head is the only path that may
/// place and focus the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TickAction {
    OpenNext,
    Refresh,
}

pub fn tick_action(has_open_row: bool) -> TickAction {
    if has_open_row {
        TickAction::Refresh
    } else {
        TickAction::OpenNext
    }
}

/// Work area in physical pixels, virtual-screen coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PxRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PxSize {
    pub width: i32,
    pub height: i32,
}

/// Where the first presentation looked for a monitor. The hidden main
/// window is not one of these sources.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MonitorSource {
    Foreground,
    Cursor,
    Primary,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MonitorSnap {
    pub work: PxRect,
    pub scale: f64,
}

/// Foreground monitor, then the cursor's monitor, then the primary work
/// area. `None` means that source was not available. There is no argument
/// for the main window: a hidden main window must not become the default.
pub fn choose_monitor(
    foreground: Option<MonitorSnap>,
    cursor: Option<MonitorSnap>,
    primary: MonitorSnap,
) -> (MonitorSource, MonitorSnap) {
    if let Some(snap) = foreground {
        (MonitorSource::Foreground, snap)
    } else if let Some(snap) = cursor {
        (MonitorSource::Cursor, snap)
    } else {
        (MonitorSource::Primary, primary)
    }
}

/// One logical-to-physical conversion. A non-positive or non-finite scale
/// is 1, so a failed DPI read still yields a pixel size.
pub fn logical_to_physical(logical: f64, scale: f64) -> i32 {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let px = (logical * scale).round();
    if !px.is_finite() || px <= 0.0 {
        1
    } else if px >= i32::MAX as f64 {
        i32::MAX
    } else {
        px as i32
    }
}

/// The native client size is usable for frame measurement. Zero means the
/// window has not been realized yet, and placement waits for the single
/// continuation instead of focusing on a poll tick.
pub fn native_size_settled(inner_w: u32, inner_h: u32, outer_w: u32, outer_h: u32) -> bool {
    inner_w > 0 && inner_h > 0 && outer_w > 0 && outer_h > 0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OuterPlacement {
    pub x: i32,
    pub y: i32,
    pub outer_width: i32,
    pub outer_height: i32,
}

/// Center `outer` in the work area. Shrink it to the work area when that
/// stays at or above `min_outer`. When the work area is smaller than the
/// minimum, keep the minimum and pin the origin to the work area's
/// top-left. The scroll body, not this function, keeps the buttons
/// reachable inside the window.
pub fn place_outer(work: PxRect, outer: PxSize, min_outer: PxSize) -> OuterPlacement {
    let area_w = work.right.saturating_sub(work.left).max(0);
    let area_h = work.bottom.saturating_sub(work.top).max(0);
    let width = fit_edge(outer.width, min_outer.width, area_w);
    let height = fit_edge(outer.height, min_outer.height, area_h);
    OuterPlacement {
        x: centered_origin(work.left, area_w, width),
        y: centered_origin(work.top, area_h, height),
        outer_width: width,
        outer_height: height,
    }
}

fn fit_edge(outer: i32, min_outer: i32, area: i32) -> i32 {
    let outer = outer.max(1);
    let min_outer = min_outer.max(1);
    if area <= 0 || outer <= area {
        outer
    } else if min_outer <= area {
        area
    } else {
        min_outer
    }
}

fn centered_origin(origin: i32, area: i32, size: i32) -> i32 {
    if area <= 0 || size >= area {
        return origin;
    }
    origin.saturating_add((area - size) / 2)
}

/// Settled native size plus the frame it implies, turned into one
/// position and one client size for the target monitor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeSize {
    pub inner_width: u32,
    pub inner_height: u32,
    pub outer_width: u32,
    pub outer_height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppliedPlacement {
    pub x: i32,
    pub y: i32,
    pub inner_width: i32,
    pub inner_height: i32,
}

pub fn placement_for(target: &MonitorSnap, native: NativeSize) -> AppliedPlacement {
    let want_w = logical_to_physical(INTEGRATION_DEFAULT_LOGICAL_W, target.scale);
    let want_h = logical_to_physical(INTEGRATION_DEFAULT_LOGICAL_H, target.scale);
    let min_w = logical_to_physical(INTEGRATION_MIN_LOGICAL_W, target.scale);
    let min_h = logical_to_physical(INTEGRATION_MIN_LOGICAL_H, target.scale);
    let frame_w = (native.outer_width as i32)
        .saturating_sub(native.inner_width as i32)
        .max(0);
    let frame_h = (native.outer_height as i32)
        .saturating_sub(native.inner_height as i32)
        .max(0);
    let placed = place_outer(
        target.work,
        PxSize {
            width: want_w.saturating_add(frame_w),
            height: want_h.saturating_add(frame_h),
        },
        PxSize {
            width: min_w.saturating_add(frame_w),
            height: min_h.saturating_add(frame_h),
        },
    );
    AppliedPlacement {
        x: placed.x,
        y: placed.y,
        inner_width: (placed.outer_width - frame_w).max(min_w),
        inner_height: (placed.outer_height - frame_h).max(min_h),
    }
}

/// Whether this queue head still needs its one presentation.
///
/// `Now` places and calls `focus_window` once. `Later` arms exactly one
/// continuation for when the native window did not exist yet. `NotNow` is
/// a refresh, a repeat of the same head, or a continuation that is no
/// longer the head. Nothing here runs from the poll loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstShow {
    Now,
    Later,
    NotNow,
}

#[derive(Debug, Default)]
pub(crate) struct FirstShowGate {
    done: Option<(String, String)>,
    armed: Option<(String, String)>,
}

pub(crate) fn decide_first_show(
    gate: &mut FirstShowGate,
    caller: &str,
    tx: &str,
    native_settled: bool,
) -> FirstShow {
    let key = (caller.to_string(), tx.to_string());
    if gate.done.as_ref() == Some(&key) || gate.armed.as_ref() == Some(&key) {
        return FirstShow::NotNow;
    }
    // A new head replaces a continuation that has not run yet.
    gate.armed = None;
    if native_settled {
        gate.done = Some(key);
        FirstShow::Now
    } else {
        gate.armed = Some(key);
        FirstShow::Later
    }
}

pub(crate) fn decide_continuation(gate: &mut FirstShowGate, caller: &str, tx: &str) -> FirstShow {
    let key = (caller.to_string(), tx.to_string());
    if gate.armed.as_ref() != Some(&key) || gate.done.as_ref() == Some(&key) {
        return FirstShow::NotNow;
    }
    gate.armed = None;
    gate.done = Some(key);
    FirstShow::Now
}

pub(crate) fn disarm_continuation(gate: &mut FirstShowGate, caller: &str, tx: &str) {
    let key = (caller.to_string(), tx.to_string());
    if gate.armed.as_ref() == Some(&key) {
        gate.armed = None;
    }
}

/// Refresh, countdown, and probe paints. Never `Now` or `Later`.
pub(crate) fn decide_refresh(_gate: &FirstShowGate) -> FirstShow {
    FirstShow::NotNow
}

/// Submit buttons lock once `now` has reached the record deadline.
/// A missing deadline does not lock: discovery still has to say expired.
pub fn submit_locked(now_ms: i64, expires_at_ms: Option<i64>) -> bool {
    expires_at_ms.is_some_and(|deadline| now_ms >= deadline)
}

/// The countdown enters its low state under 60 s before the deadline
/// (delta D2 of the handoff dialog redesign). At or past the deadline
/// the dialog is expired, not low; with no deadline it is never low.
pub fn countdown_low(now_ms: i64, expires_at_ms: Option<i64>) -> bool {
    expires_at_ms.is_some_and(|deadline| {
        let remaining = deadline - now_ms;
        remaining > 0 && remaining < 60_000
    })
}

/// Whole seconds left until the deadline. Zero once the deadline has passed.
pub fn countdown_seconds(now_ms: i64, expires_at_ms: Option<i64>) -> i64 {
    let Some(deadline) = expires_at_ms else {
        return 0;
    };
    deadline.saturating_sub(now_ms).max(0) / 1000
}

pub fn format_countdown(seconds: i64) -> String {
    let seconds = seconds.max(0);
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Where the size figure came from. A probe that disagrees with the
/// browser hint is shown as the probe value, with that disagreement
/// named. Neither source is treated as proof.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeProvenance {
    FromBrowser,
    Probed,
    ProbedDiffers,
    Unknown,
    ProbeFailed,
}

/// Where the probe stands for the open row. A failed probe is a
/// recorded outcome (delta D1), not a probe that never returns: the
/// dialog shows the failure state instead of probing forever.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProbeState {
    Pending,
    Done(Option<u64>),
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SizeView {
    pub bytes: Option<u64>,
    pub provenance: SizeProvenance,
}

/// `ProbeState::Done(None)` means the probe finished and the server
/// gave no length. A failed probe falls back to the browser hint for
/// the value, with the failure named as the provenance.
pub fn size_view(browser: Option<u64>, probed: ProbeState) -> SizeView {
    if let ProbeState::Done(Some(probed_size)) = probed {
        let provenance = if browser.is_some() && browser != Some(probed_size) {
            SizeProvenance::ProbedDiffers
        } else {
            SizeProvenance::Probed
        };
        return SizeView {
            bytes: Some(probed_size),
            provenance,
        };
    }
    if probed == ProbeState::Failed {
        return SizeView {
            bytes: browser,
            provenance: SizeProvenance::ProbeFailed,
        };
    }
    if let Some(browser_size) = browser {
        SizeView {
            bytes: Some(browser_size),
            provenance: SizeProvenance::FromBrowser,
        }
    } else {
        SizeView {
            bytes: None,
            provenance: SizeProvenance::Unknown,
        }
    }
}

/// The `size-state` code the dialog UI switches on (delta D1):
/// 0 probing, 1 from-browser, 2 probed, 3 probed-differs,
/// 4 unknown, 5 probe-failed.
pub fn size_state(browser: Option<u64>, probed: ProbeState) -> i32 {
    match probed {
        ProbeState::Failed => 5,
        ProbeState::Done(_) => match size_view(browser, probed).provenance {
            SizeProvenance::Probed => 2,
            SizeProvenance::ProbedDiffers => 3,
            SizeProvenance::FromBrowser => 1,
            _ => 4,
        },
        ProbeState::Pending => {
            if browser.is_some() {
                1
            } else {
                0
            }
        }
    }
}

/// Filename field seed: the browser hint when it has text, otherwise
/// the URL's last path segment. Empty when neither yields a name.
pub fn initial_filename(intent: &IntegrationIntent) -> String {
    if let Some(hint) = intent
        .filename_hint
        .as_deref()
        .map(str::trim)
        .filter(|hint| !hint.is_empty())
    {
        return match intent.is_media() {
            true => usagi::media::suggested_name(&intent.url, Some(hint), &Default::default()),
            false => hint.to_string(),
        };
    }
    if intent.is_media() {
        return usagi::media::suggested_name(&intent.url, None, &Default::default());
    }
    url::Url::parse(&intent.url)
        .ok()
        .and_then(|parsed| util::filename_from_url(&parsed))
        .unwrap_or_default()
}

/// Unaccepted destination choices for the dialog that is on screen.
///
/// DLG1: one category dropdown, no Folder/Category mode. `use_category`
/// only records whether the global auto-categorize setting may infer
/// the initial category; with it off the draft opens with no category
/// selected (default download dir) and only an explicit
/// pick routes elsewhere. `category_explicit` and `dir_override`
/// survive later filename and probe updates. Until either is set, a
/// filename change classifies again and the preview follows. Picking a
/// category clears a manual directory so the shown folder follows the
/// picked category (AC-DLG-REMEMBER: the checkbox is untouched).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogDraft {
    pub use_category: bool,
    pub category_explicit: bool,
    pub category_id: Option<String>,
    pub dir_override: bool,
    pub manual_dir: String,
    pub filename_raw: String,
    pub filename_edited: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecisionPreview {
    pub dest_dir: String,
    pub filename: String,
    pub filename_differs: bool,
    pub category_id: Option<String>,
}

impl DialogDraft {
    pub fn initial(use_category: bool, filename_raw: &str, rules: &[CategoryRule]) -> Self {
        let mut draft = DialogDraft {
            use_category,
            category_explicit: false,
            category_id: None,
            dir_override: false,
            manual_dir: String::new(),
            filename_raw: filename_raw.to_string(),
            filename_edited: false,
        };
        if use_category {
            draft.recompute_inference(rules);
        }
        // Auto-categorize off: no category selected, destination is
        // the default download dir until the user picks one.
        draft
    }

    /// Classify the current filename when the user has not picked a
    /// category and has not typed a directory. Either of those sticks.
    pub fn recompute_inference(&mut self, rules: &[CategoryRule]) {
        if !self.use_category || self.category_explicit || self.dir_override {
            return;
        }
        let filename = util::sanitize_filename(&self.filename_raw);
        self.category_id = classify(&filename, rules).map(|rule| rule.id.clone());
    }

    pub fn note_filename_edit(&mut self, raw: &str, rules: &[CategoryRule]) {
        self.filename_raw = raw.to_string();
        self.filename_edited = true;
        self.recompute_inference(rules);
    }

    /// Fill the filename from a probe only while the user has not edited it.
    /// Returns whether the field changed. A directory override is left alone.
    pub fn note_probe_filename(&mut self, hint: &str, rules: &[CategoryRule]) -> bool {
        if self.filename_edited {
            return false;
        }
        self.filename_raw = hint.to_string();
        self.recompute_inference(rules);
        true
    }

    pub fn note_category_pick(&mut self, id: Option<String>) {
        self.category_id = id.clone();
        self.category_explicit = id.is_some();
        self.use_category = true;
        // DLG1: switching category updates the shown folder to the
        // newly picked category, dropping any manual/remembered
        // override. The remember checkbox lives outside the draft and
        // is deliberately not cleared here (Q3).
        self.dir_override = false;
        self.manual_dir.clear();
    }

    /// AC-DLG-EMPTY-CAT: the selected category has no folder (or none
    /// is selected), so the destination is the default download dir
    /// and the inline hint shows. A manual directory hides the hint.
    pub fn empty_category_folder(&self, rules: &[CategoryRule]) -> bool {
        if self.dir_override {
            return false;
        }
        match self
            .category_id
            .as_deref()
            .and_then(|id| rules.iter().find(|rule| rule.id == id))
        {
            Some(rule) => rule.folder.trim().is_empty(),
            None => true,
        }
    }

    /// The shown category came from classification, not from a pick
    /// (delta D4). The caption offering an override shows only then.
    pub fn category_inferred(&self) -> bool {
        self.use_category && self.category_id.is_some() && !self.category_explicit
    }

    /// A non-empty directory is a manual override and sticks. Clearing
    /// the field drops the override so category routing can resume.
    pub fn note_dir_edit(&mut self, dir: &str) {
        let dir = dir.trim();
        if dir.is_empty() {
            self.dir_override = false;
            self.manual_dir.clear();
            return;
        }
        self.dir_override = true;
        self.manual_dir = dir.to_string();
    }

    /// Settings or rule edits may refresh an unaccepted preview. An
    /// explicit category or a manual directory is not replaced.
    pub fn refresh_rules(&mut self, rules: &[CategoryRule]) {
        self.recompute_inference(rules);
    }

    pub fn preview(&self, root: &Path, rules: &[CategoryRule]) -> DecisionPreview {
        let filename = util::sanitize_filename(&self.filename_raw);
        let filename_differs = filename != self.filename_raw;
        // Empty category folder joins to the root itself: the default
        // download dir, never a blocked Download (AC-DLG-EMPTY-CAT).
        let dest_dir = if self.dir_override {
            self.manual_dir.clone()
        } else {
            match self
                .category_id
                .as_deref()
                .and_then(|id| rules.iter().find(|rule| rule.id == id))
            {
                Some(rule) if !rule.folder.trim().is_empty() => {
                    display_path(&root.join(&rule.folder))
                }
                _ => display_path(root),
            }
        };
        DecisionPreview {
            dest_dir,
            filename,
            filename_differs,
            category_id: self.category_id.clone(),
        }
    }

    pub fn decision(&self, root: &Path, rules: &[CategoryRule]) -> UserDecision {
        let preview = self.preview(root, rules);
        UserDecision {
            dest_dir: preview.dest_dir,
            filename: preview.filename,
            // DLG1 Q1=B: no Add (paused) path from this dialog.
            start_paused: false,
            media: None,
        }
    }
}

pub fn category_index(rules: &[CategoryRule], id: Option<&str>) -> Option<usize> {
    let id = id?;
    rules.iter().position(|rule| rule.id == id)
}

/// Stable id for a quick-added folder: lower case, non-alphanumerics
/// collapsed to single hyphens. The folder text itself is the folder name.
pub fn category_id_from_folder(folder: &str) -> String {
    let mut id = String::new();
    let mut hyphen = false;
    for ch in folder.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            id.push(ch.to_ascii_lowercase());
            hyphen = false;
        } else if !hyphen && !id.is_empty() {
            id.push('-');
            hyphen = true;
        }
    }
    while id.ends_with('-') {
        id.pop();
    }
    id
}

fn parse_extensions(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| {
            if part.starts_with('.') {
                part.to_string()
            } else {
                format!(".{part}")
            }
        })
        .collect()
}

/// Validate the whole effective set after appending one rule.
///
/// The returned set is the normalized one `validate_categories` accepts.
/// On conflict nothing here is persisted; the caller keeps the previous set.
/// The new rule is inserted just before `other` when that rule exists.
pub fn quick_add_rules(
    existing: &[CategoryRule],
    folder: &str,
    extensions: &str,
) -> Result<Vec<CategoryRule>, String> {
    let folder = folder.trim();
    if folder.is_empty() {
        return Err("category folder name is empty".into());
    }
    let id = category_id_from_folder(folder);
    if id.is_empty() {
        return Err("category id derived from the folder is empty".into());
    }
    let rule = CategoryRule {
        id,
        folder: folder.to_string(),
        suffixes: parse_extensions(extensions),
    };
    let mut rules = existing.to_vec();
    if let Some(position) = rules.iter().position(|rule| rule.id == "other") {
        rules.insert(position, rule);
    } else {
        rules.push(rule);
    }
    validate_categories(&rules).map_err(|error| error.to_string())
}

/// One category-editor action, applied to a copy of the effective rules.
///
/// `New` reuses the quick-add path: a stable id is derived from the folder and
/// the rule is inserted before `other`. `Edit` keeps the id fixed while the
/// folder and suffixes change, so a rename never re-keys an existing category;
/// `other` is the fallthrough and never carries suffixes. `Remove` drops a
/// built-in or custom rule but never `other`. Every action validates the whole
/// set, so duplicate ids/suffixes, invalid folders/traversal and conflicting
/// suffix ownership fail here, before any settings write is attempted.
pub enum CategoryEdit<'a> {
    New {
        folder: &'a str,
        suffixes: &'a str,
    },
    Edit {
        id: &'a str,
        folder: &'a str,
        suffixes: &'a str,
    },
    Remove {
        id: &'a str,
    },
}

pub fn apply_category_edit(
    rules: &[CategoryRule],
    edit: CategoryEdit<'_>,
) -> Result<Vec<CategoryRule>, String> {
    match edit {
        CategoryEdit::New { folder, suffixes } => quick_add_rules(rules, folder, suffixes),
        CategoryEdit::Edit {
            id,
            folder,
            suffixes,
        } => {
            let index = category_index(rules, Some(id))
                .ok_or_else(|| format!("category `{id}` no longer exists"))?;
            let suffixes = if id == "other" {
                Vec::new()
            } else {
                parse_extensions(suffixes)
            };
            let mut next = rules.to_vec();
            next[index] = CategoryRule {
                id: id.to_string(),
                folder: folder.trim().to_string(),
                suffixes,
            };
            validate_categories(&next).map_err(|error| error.to_string())
        }
        CategoryEdit::Remove { id } => {
            if id == "other" {
                return Err("the Other category is the fallthrough and cannot be removed".into());
            }
            let index = category_index(rules, Some(id))
                .ok_or_else(|| format!("category `{id}` no longer exists"))?;
            let mut next = rules.to_vec();
            next.remove(index);
            validate_categories(&next).map_err(|error| error.to_string())
        }
    }
}

/// Most-recent-first, duplicates removed, capped at [`RECENT_DIR_CAP`].
/// An empty directory does not change the list.
pub fn push_recent_dir(existing: &[String], dir: &str) -> Vec<String> {
    let dir = dir.trim();
    if dir.is_empty() {
        return existing.to_vec();
    }
    let mut out = Vec::with_capacity(RECENT_DIR_CAP.min(existing.len() + 1));
    out.push(dir.to_string());
    for item in existing {
        if item == dir {
            continue;
        }
        if out.len() == RECENT_DIR_CAP {
            break;
        }
        out.push(item.clone());
    }
    out
}

// ---------------------------------------------------------------------
// Window session. Pure helpers above decide; this section only applies them.

struct OpenRow {
    caller: String,
    tx: String,
    url: String,
    browser_size: Option<u64>,
    expires_at_ms: Option<i64>,
    locked: bool,
    context_lost: bool,
    /// The browser handed over a stream.
    is_media: bool,
}

struct ProbeDone {
    generation: u64,
    caller: String,
    tx: String,
    landed: bool,
    filename: Option<String>,
    size: Option<u64>,
    media: Option<MediaPick>,
    error: Option<String>,
}

/// Dialog state for one GUI session. The window is created on the first
/// live integration and kept hidden afterwards. Discovery updates replace
/// `queue`; they do not focus the window.
pub struct DialogSession {
    window: Option<Rc<crate::IntegrationWindow>>,
    queue: Vec<DiscoveryEntry>,
    failed_callers: BTreeSet<String>,
    skip: BTreeSet<(String, String)>,
    open: Option<OpenRow>,
    draft: DialogDraft,
    rules: Vec<CategoryRule>,
    rules_sig: String,
    probe_generation: u64,
    probe_rx: Option<mpsc::Receiver<ProbeDone>>,
    probed: ProbeState,
    probe_error: Option<String>,
    /// What the stream offers, once read.
    media: Option<MediaPick>,
    suppress_dir: bool,
    suppress_name: bool,
    suppress_category: bool,
    /// U4: "Remember folder for this category" is checked for this integration.
    remember_dir: bool,
    suppress_remember: bool,
    closing: bool,
    close_quietly: bool,
    error: String,
    status: String,
    status_until: Option<Instant>,
    category_sig: String,
    recent_sig: String,
    /// This window instance has run `apply-appearance` at least once.
    /// Stays false until that first paint, including when the indexes
    /// already match the window defaults.
    appearance_applied: bool,
    /// One place-and-focus per queue head. Refresh does not touch it.
    first_show: FirstShowGate,
    /// Monitor this dialog was presented on. The detail window inherits it.
    presented_monitor: Option<MonitorSnap>,
}

impl Default for DialogSession {
    fn default() -> Self {
        DialogSession {
            window: None,
            queue: Vec::new(),
            failed_callers: BTreeSet::new(),
            skip: BTreeSet::new(),
            open: None,
            draft: DialogDraft::initial(false, "", &[]),
            rules: Vec::new(),
            rules_sig: String::new(),
            probe_generation: 0,
            probe_rx: None,
            probed: ProbeState::Pending,
            probe_error: None,
            media: None,
            suppress_dir: false,
            suppress_name: false,
            suppress_category: false,
            remember_dir: false,
            suppress_remember: false,
            closing: false,
            close_quietly: false,
            error: String::new(),
            status: String::new(),
            status_until: None,
            category_sig: String::new(),
            recent_sig: String::new(),
            appearance_applied: false,
            first_show: FirstShowGate::default(),
            presented_monitor: None,
        }
    }
}

/// Replace the queue from one discovery pass. A caller whose read failed
/// is not treated as "everything of theirs is gone".
pub fn note_discovery(g: &Gui, entries: &[DiscoveryEntry], failed: &BTreeSet<String>) {
    let queue = queue_from_discovery(entries);
    let mut ui = g.integration_ui.borrow_mut();
    ui.failed_callers = failed.clone();
    if let Some(open) = ui.open.as_mut() {
        if !failed.contains(&open.caller) {
            match reconcile_front(&open.caller, &open.tx, &queue) {
                FrontUpdate::LockExpired => open.locked = true,
                FrontUpdate::ClosedElsewhere => ui.close_quietly = true,
                FrontUpdate::StillLive => {}
            }
        }
    }
    ui.queue = queue;
}

/// Countdown, probe results, and the next dialog. A row that is already
/// open is only repainted: that path calls [`decide_refresh`], which
/// cannot place or focus. A new head goes through [`open_front`].
pub fn tick(g: &Rc<Gui>) {
    if g.integration.borrow().is_none() {
        return;
    }
    // `sent.html` can ask UDM to present itself once the handoff is
    // committed. The coordinator carries only the transaction key; the GUI
    // owns the actual native presentation.
    if let Some(coordinator) = g.integration.borrow().clone() {
        if !coordinator.take_show_requests().is_empty() {
            crate::state::show_main_window(g);
        }
    }
    if g.integration_ui.borrow().close_quietly {
        g.integration_ui.borrow_mut().close_quietly = false;
        abandon(g);
        return;
    }
    drain_probe(g);
    refresh_lock(g);
    // The scrutinee borrow lives until the match ends. OpenNext stores
    // the dialog window with a second borrow of this RefCell; holding
    // the first one panics at that store (U8: no dialog while running,
    // and a silent exit when setup presents Prepared rows).
    let action = tick_action(g.integration_ui.borrow().open.is_some());
    match action {
        TickAction::OpenNext => open_next(g),
        TickAction::Refresh => {
            // The result is fixed. Calling it here keeps the refresh
            // path on the function the tests assert never focuses.
            let _ = decide_refresh(&g.integration_ui.borrow().first_show);
            sync_rules(g);
            paint(g);
        }
    }
}

fn window(g: &Gui) -> Option<Rc<crate::IntegrationWindow>> {
    g.integration_ui.borrow().window.as_ref().map(Rc::clone)
}

/// Put the open integration dialog back in front without moving it.
///
/// Showing a detail window can activate that new window. When a successor
/// dialog was just presented, it has to end in front of the detail window.
/// This does not count as a new presentation and does not change position.
pub(crate) fn refocus_open_dialog(g: &Gui) {
    if g.integration_ui.borrow().open.is_none() {
        return;
    }
    let Some(window) = window(g) else { return };
    use slint::winit_030::WinitWindowAccessor;
    let _ = window.window().with_winit_window(|winit_window| {
        winit_window.focus_window();
    });
    window.invoke_grab_focus();
}

fn ensure_window(g: &Rc<Gui>) {
    if g.integration_ui.borrow().window.is_some() {
        return;
    }
    let created = match crate::IntegrationWindow::new() {
        Ok(window) => window,
        Err(error) => {
            tracing::error!(%error, "integration: cannot create the dialog window");
            return;
        }
    };
    created
        .global::<crate::I18n>()
        .on_translate(|key, language| {
            if language == 1 {
                crate::i18n::vi(key.as_str()).into()
            } else {
                key
            }
        });
    let gui = Rc::clone(g);
    created.window().on_close_requested(move || {
        let completed = request_close(&gui);
        let successor_open = gui.integration_ui.borrow().open.is_some();
        if close_request_hides_window(completed, successor_open) {
            slint::CloseRequestResponse::HideWindow
        } else {
            slint::CloseRequestResponse::KeepWindowShown
        }
    });
    let gui = Rc::clone(g);
    created.on_copy_url(move || copy_url(&gui));
    let gui = Rc::clone(g);
    created.on_remember_dir_toggled(move |checked| {
        if gui.integration_ui.borrow().suppress_remember {
            return;
        }
        gui.integration_ui.borrow_mut().remember_dir = checked;
    });
    let gui = Rc::clone(g);
    created.on_media_picked(move |index| {
        {
            let mut ui = gui.integration_ui.borrow_mut();
            let Some(media) = ui.media.as_mut() else {
                return;
            };
            media.selected = index.max(0) as usize;
            let choice = media.choice();
            // Keep the title and change its ending with the choice.
            let name = usagi::media::suggested_name("", Some(&ui.draft.filename_raw), &choice);
            let rules = ui.rules.clone();
            ui.draft.note_probe_filename(&name, &rules);
        }
        paint(&gui);
    });
    let gui = Rc::clone(g);
    created.on_category_picked(move |index| {
        if gui.integration_ui.borrow().suppress_category || index < 0 {
            return;
        }
        let mut ui = gui.integration_ui.borrow_mut();
        let id = ui.rules.get(index as usize).map(|rule| rule.id.clone());
        ui.draft.note_category_pick(id);
    });
    let gui = Rc::clone(g);
    created.on_dir_edited(move || {
        if gui.integration_ui.borrow().suppress_dir
            || gui
                .integration_ui
                .borrow()
                .open
                .as_ref()
                .is_some_and(|open| open.locked)
        {
            return;
        }
        let Some(window) = window(&gui) else { return };
        let text = window.get_dir_text().to_string();
        gui.integration_ui.borrow_mut().draft.note_dir_edit(&text);
    });
    let gui = Rc::clone(g);
    created.on_browse(move || browse_dir(&gui));
    let gui = Rc::clone(g);
    created.on_recent_picked(move |value| {
        gui.integration_ui
            .borrow_mut()
            .draft
            .note_dir_edit(value.as_str());
    });
    let gui = Rc::clone(g);
    created.on_filename_edited(move || {
        if gui.integration_ui.borrow().suppress_name
            || gui
                .integration_ui
                .borrow()
                .open
                .as_ref()
                .is_some_and(|open| open.locked)
        {
            return;
        }
        let Some(window) = window(&gui) else { return };
        let text = window.get_filename_text().to_string();
        let mut ui = gui.integration_ui.borrow_mut();
        let rules = ui.rules.clone();
        ui.draft.note_filename_edit(&text, &rules);
    });
    let gui = Rc::clone(g);
    created.on_download(move || submit(&gui));
    let gui = Rc::clone(g);
    created.on_new_category(move || open_new_category(&gui));
    let gui = Rc::clone(g);
    created.on_dismiss(move || {
        let _ = request_close(&gui);
    });
    let gui = Rc::clone(g);
    created.on_browser_return(move || {
        return_to_browser(&gui);
    });
    crate::wire_fixed_dialog_chrome_ops!(created, g);
    g.integration_ui.borrow_mut().window = Some(Rc::new(created));
}

fn open_next(g: &Rc<Gui>) {
    let entry = {
        let ui = g.integration_ui.borrow();
        next_live(&ui.queue, &ui.skip).cloned()
    };
    if let Some(entry) = entry {
        if g.engine.settings().capture.ask || !auto_commit(g, &entry) {
            open_front(g, entry);
        }
    }
}

/// The folder a dialog starts with instead of the category's: the one set
/// for the site, else the last one confirmed for the category.
fn preset_dir(
    settings: &usagi::config::Settings,
    url: &str,
    category: Option<&str>,
) -> Option<String> {
    crate::net_page::site_dir(settings, url).or_else(|| {
        category
            .and_then(|id| settings.remember_dir_by_category.get(id))
            .cloned()
    })
}

/// The decision the dialog would start with for one entry: settings
/// categories adopted, the initial draft, and the remembered folder for
/// the inferred category. Mirrors `open_front`'s draft init plus
/// `submit`'s untouched-draft decision, so an ask-off capture uses
/// exactly the dialog default.
fn dialog_default_decision(
    settings: &usagi::config::Settings,
    entry: &DiscoveryEntry,
) -> UserDecision {
    let rules = settings.category_rules();
    let filename = entry
        .intent
        .as_ref()
        .map(initial_filename)
        .unwrap_or_default();
    let mut draft = DialogDraft::initial(settings.auto_categorize, &filename, &rules);
    let url = entry.intent.as_ref().map_or("", |intent| &intent.url);
    if let Some(dir) = preset_dir(settings, url, draft.category_id.as_deref()) {
        draft.note_dir_edit(&dir);
    }
    draft.decision(&settings.download_dir(), &rules)
}

/// Ask-off capture: commit the head with the dialog-default decision.
/// `false` means the record did not land (rejection, expiry, a failed
/// transition): the caller falls back to the dialog, so a silent path
/// can never lose a row.
fn auto_commit(g: &Rc<Gui>, entry: &DiscoveryEntry) -> bool {
    let Some(coordinator) = g.integration.borrow().clone() else {
        return false;
    };
    let decision = dialog_default_decision(&g.engine.settings(), entry);
    let landed = match coordinator.commit(&entry.caller, &entry.tx, true, Some(decision)) {
        Ok(reply) => {
            let committed = reply.state == Some(IntegrationState::Committed);
            if commit_accepted(reply.status, committed) {
                if reply.status == IntegrationStatus::RecoveryRequired {
                    tracing::warn!(
                        caller = %entry.caller,
                        tx = %entry.tx,
                        detail = ?reply.detail,
                        "integration: ask-off commit landed with recovery"
                    );
                }
                true
            } else {
                tracing::debug!(
                    caller = %entry.caller,
                    tx = %entry.tx,
                    status = ?reply.status,
                    "integration: ask-off commit did not land, falling back to the dialog"
                );
                false
            }
        }
        Err(error) => {
            tracing::debug!(
                caller = %entry.caller,
                tx = %entry.tx,
                %error,
                "integration: ask-off commit failed, falling back to the dialog"
            );
            false
        }
    };
    if landed {
        g.integration_ui
            .borrow_mut()
            .skip
            .insert((entry.caller.clone(), entry.tx.clone()));
    }
    landed
}

fn open_front(g: &Rc<Gui>, entry: DiscoveryEntry) {
    ensure_window(g);
    if g.integration_ui.borrow().window.is_none() || g.integration_ui.borrow().open.is_some() {
        return;
    }
    let settings = g.engine.settings();
    let filename = entry
        .intent
        .as_ref()
        .map(initial_filename)
        .unwrap_or_default();
    let url = entry
        .intent
        .as_ref()
        .map(|intent| intent.url.clone())
        .unwrap_or_default();
    let browser_size = entry.intent.as_ref().and_then(|intent| intent.size_hint);
    let is_media = entry
        .intent
        .as_ref()
        .is_some_and(IntegrationIntent::is_media);
    let context_lost = entry.context_expected
        && g.integration
            .borrow()
            .as_ref()
            .is_some_and(|coordinator| !coordinator.context_held(&entry.caller, &entry.tx));
    {
        let mut ui = g.integration_ui.borrow_mut();
        adopt_rules(&settings, &mut ui);
        let rules = ui.rules.clone();
        ui.draft = DialogDraft::initial(settings.auto_categorize, &filename, &rules);
        // U4: the checkbox starts off for every integration; a remembered folder
        // (if any) is preselected as a sticky manual override so the next
        // integration of the same category lands in the last confirmed directory.
        ui.remember_dir = false;
        if let Some(dir) = preset_dir(&settings, &url, ui.draft.category_id.as_deref()) {
            ui.draft.note_dir_edit(&dir);
        }
        ui.probed = ProbeState::Pending;
        ui.probe_error = None;
        ui.media = None;
        ui.error.clear();
        ui.status.clear();
        ui.status_until = None;
        ui.category_sig.clear();
        ui.recent_sig.clear();
        ui.open = Some(OpenRow {
            caller: entry.caller.clone(),
            tx: entry.tx.clone(),
            url: url.clone(),
            browser_size,
            expires_at_ms: entry.expires_at_ms,
            locked: false,
            context_lost,
            is_media,
        });
    }
    paint(g);
    let Some(window) = window(g) else { return };
    // Monitor choice is taken before show(), so the dialog itself is not
    // the foreground window we measure, and the hidden main window is not
    // consulted at all. The detail window inherits this same monitor.
    let (source, target) = current_presentation_target();
    g.integration_ui.borrow_mut().presented_monitor = Some(target);
    let _ = window.show();
    if let Some(main) = g.ui.upgrade() {
        crate::kit_frame::backdrop_like_main(&main, window.window());
    }
    let caller = entry.caller.clone();
    let tx = entry.tx.clone();
    let settled = integration_native_settled(&window);
    let decision = {
        let mut ui = g.integration_ui.borrow_mut();
        decide_first_show(&mut ui.first_show, &caller, &tx, settled)
    };
    match decision {
        FirstShow::Now => {
            if !raise_integration_window(&window, source, &target) {
                tracing::error!(
                    caller,
                    tx,
                    "integration: the native window looked settled but focus_window was not called"
                );
            }
        }
        FirstShow::Later => {
            tracing::info!(
                caller,
                tx,
                monitor = ?source,
                "integration: native window not ready; one presentation continuation armed"
            );
            if !defer_first_show(g, caller.clone(), tx.clone(), source, target) {
                // Startup refresh runs before the event loop can queue
                // the continuation. Leave the head unopened so the first
                // timer tick presents it once, instead of arming a
                // continuation that will never run.
                tracing::info!(
                    caller,
                    tx,
                    "integration: presentation deferred until the event loop can schedule it"
                );
                retract_unpresented(g, &caller, &tx);
            }
        }
        FirstShow::NotNow => {}
    }
    if !dialog_may_probe(entry.intent.as_ref()) {
        // A21: a POST download's body is replayed once, by the engine.
        // Probing it with a GET would hit a POST-only endpoint (404) and
        // re-run a non-idempotent request; the browser hints stand.
        g.integration_ui.borrow_mut().probed = ProbeState::Done(None);
        return;
    }
    let referrer = entry
        .intent
        .as_ref()
        .and_then(|intent| intent.referrer.as_deref());
    start_probe(g, &url, referrer, &entry.caller, &entry.tx);
}

/// The handoff dialog probes with a GET, so only a GET intent is probed.
pub fn dialog_may_probe(intent: Option<&IntegrationIntent>) -> bool {
    intent.is_none_or(|intent| intent.method.eq_ignore_ascii_case("GET"))
}

fn integration_native_settled(window: &crate::IntegrationWindow) -> bool {
    use slint::winit_030::WinitWindowAccessor;
    window
        .window()
        .with_winit_window(|winit_window| {
            let inner = winit_window.inner_size();
            let outer = winit_window.outer_size();
            native_size_settled(inner.width, inner.height, outer.width, outer.height)
        })
        .unwrap_or(false)
}

/// Place, then `focus_window`, then the existing internal grab-focus.
/// Returns false when the native window is still missing or zero-sized.
fn raise_integration_window(
    window: &crate::IntegrationWindow,
    source: MonitorSource,
    target: &MonitorSnap,
) -> bool {
    use slint::winit_030::WinitWindowAccessor;
    let raised = window.window().with_winit_window(|winit_window| {
        let inner = winit_window.inner_size();
        let outer = winit_window.outer_size();
        if !native_size_settled(inner.width, inner.height, outer.width, outer.height) {
            return false;
        }
        let placed = placement_for(
            target,
            NativeSize {
                inner_width: inner.width,
                inner_height: inner.height,
                outer_width: outer.width,
                outer_height: outer.height,
            },
        );
        apply_placement(winit_window, placed);
        winit_window.focus_window();
        tracing::info!(
            monitor = ?source,
            x = placed.x,
            y = placed.y,
            inner_w = placed.inner_width,
            inner_h = placed.inner_height,
            scale = target.scale,
            "integration: first presentation focused the dialog"
        );
        true
    });
    if raised == Some(true) {
        window.invoke_grab_focus();
        true
    } else {
        false
    }
}

pub(crate) fn apply_placement(
    winit_window: &slint::winit_030::winit::window::Window,
    placed: AppliedPlacement,
) {
    use slint::winit_030::winit::dpi::{PhysicalPosition, PhysicalSize};
    let inner = winit_window.inner_size();
    let want_w = placed.inner_width.max(1) as u32;
    let want_h = placed.inner_height.max(1) as u32;
    if inner.width != want_w || inner.height != want_h {
        // Physical pixels, already converted once from the logical default
        // by the target monitor's scale. Windows applies this with
        // SWP_ASYNCWINDOWPOS; the position below uses the same outer size.
        let _ = winit_window.request_inner_size(PhysicalSize::new(want_w, want_h));
    }
    winit_window.set_outer_position(PhysicalPosition::new(placed.x, placed.y));
}

/// The one deferred presentation. It is not the 150 ms poll: it waits
/// until this window's winit handle exists, then focuses at most once,
/// and only if that queue head is still the open row.
fn retract_unpresented(g: &Gui, caller: &str, tx: &str) {
    let window = {
        let mut ui = g.integration_ui.borrow_mut();
        let current = ui
            .open
            .as_ref()
            .is_some_and(|open| open.caller == caller && open.tx == tx);
        if !current {
            return;
        }
        ui.open = None;
        disarm_continuation(&mut ui.first_show, caller, tx);
        ui.window.as_ref().map(Rc::clone)
    };
    if let Some(window) = window {
        let _ = window.hide();
    }
}

/// Returns false when the continuation could not be queued. The caller
/// puts the head back; a later tick presents it.
fn defer_first_show(
    g: &Rc<Gui>,
    caller: String,
    tx: String,
    source: MonitorSource,
    target: MonitorSnap,
) -> bool {
    let Some(window) = window(g) else {
        return false;
    };
    let weak = window.as_weak();
    let gui = Rc::downgrade(g);
    let caller_log = caller.clone();
    let tx_log = tx.clone();
    let scheduled = slint::spawn_local(async move {
        let Some(window) = weak.upgrade() else {
            return;
        };
        let ready = {
            use slint::winit_030::WinitWindowAccessor;
            window.window().winit_window().await.is_ok()
        };
        if !ready {
            tracing::error!(
                caller,
                tx,
                "integration: presentation continuation lost the native window"
            );
            return;
        }
        let Some(g) = gui.upgrade() else {
            return;
        };
        let decision = {
            let mut ui = g.integration_ui.borrow_mut();
            let current = ui
                .open
                .as_ref()
                .is_some_and(|open| open.caller == caller && open.tx == tx);
            if !current {
                disarm_continuation(&mut ui.first_show, &caller, &tx);
                FirstShow::NotNow
            } else {
                decide_continuation(&mut ui.first_show, &caller, &tx)
            }
        };
        if decision != FirstShow::Now {
            return;
        }
        if !raise_integration_window(&window, source, &target) {
            // The handle exists but the size is still zero. Focus once
            // anyway, using the logical default and an empty frame, and
            // do not arm another wait.
            raise_integration_window_unsettled(&window, source, &target);
        }
    });
    match scheduled {
        Ok(_) => true,
        Err(error) => {
            tracing::error!(
                %error,
                caller = caller_log,
                tx = tx_log,
                "integration: the one presentation continuation was not scheduled"
            );
            false
        }
    }
}

fn raise_integration_window_unsettled(
    window: &crate::IntegrationWindow,
    source: MonitorSource,
    target: &MonitorSnap,
) {
    use slint::winit_030::WinitWindowAccessor;
    let raised = window.window().with_winit_window(|winit_window| {
        let placed = placement_for(
            target,
            NativeSize {
                inner_width: 0,
                inner_height: 0,
                outer_width: 0,
                outer_height: 0,
            },
        );
        apply_placement(winit_window, placed);
        winit_window.focus_window();
        tracing::info!(
            monitor = ?source,
            x = placed.x,
            y = placed.y,
            "integration: first presentation focused before the native size settled"
        );
        true
    });
    if raised == Some(true) {
        window.invoke_grab_focus();
    }
}

/// Monitor for a first presentation. Order is the foreground window's
/// monitor, then the cursor, then the primary work area. The main window
/// is not an input: a tray-hidden main window must not decide the screen.
pub(crate) fn presentation_target() -> (MonitorSource, MonitorSnap) {
    current_presentation_target()
}

fn current_presentation_target() -> (MonitorSource, MonitorSnap) {
    #[cfg(windows)]
    {
        let foreground = foreground_monitor();
        let cursor = cursor_monitor();
        let primary = primary_monitor().unwrap_or_else(fallback_primary);
        return choose_monitor(foreground, cursor, primary);
    }
    #[cfg(not(windows))]
    {
        choose_monitor(None, None, fallback_primary())
    }
}

fn fallback_primary() -> MonitorSnap {
    MonitorSnap {
        work: PxRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        },
        scale: 1.0,
    }
}

#[cfg(windows)]
fn foreground_monitor() -> Option<MonitorSnap> {
    use windows_sys::Win32::Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTONULL};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, IsWindowVisible};
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd == 0 || IsWindowVisible(hwnd) == 0 {
            return None;
        }
        monitor_snap(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL))
    }
}

#[cfg(windows)]
fn cursor_monitor() -> Option<MonitorSnap> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONULL};
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
    unsafe {
        let mut pt = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut pt) == 0 {
            return None;
        }
        monitor_snap(MonitorFromPoint(pt, MONITOR_DEFAULTTONULL))
    }
}

#[cfg(windows)]
fn primary_monitor() -> Option<MonitorSnap> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTOPRIMARY};
    use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETWORKAREA};
    // A null hwnd with DEFAULTTOPRIMARY is the primary monitor, not
    // whichever monitor happens to contain the origin.
    let snap = unsafe { monitor_snap(MonitorFromWindow(0, MONITOR_DEFAULTTOPRIMARY)) };
    if snap.is_some() {
        return snap;
    }
    unsafe {
        let mut area = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            &mut area as *mut RECT as *mut core::ffi::c_void,
            0,
        ) == 0
        {
            return None;
        }
        let work = PxRect {
            left: area.left,
            top: area.top,
            right: area.right,
            bottom: area.bottom,
        };
        if work.right <= work.left || work.bottom <= work.top {
            return None;
        }
        Some(MonitorSnap { work, scale: 1.0 })
    }
}

#[cfg(windows)]
fn monitor_snap(monitor: isize) -> Option<MonitorSnap> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITORINFO};
    use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    if monitor == 0 {
        return None;
    }
    unsafe {
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            rcMonitor: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            rcWork: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            dwFlags: 0,
        };
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
        let work = PxRect {
            left: info.rcWork.left,
            top: info.rcWork.top,
            right: info.rcWork.right,
            bottom: info.rcWork.bottom,
        };
        if work.right <= work.left || work.bottom <= work.top {
            return None;
        }
        let mut dpi_x = 0u32;
        let mut dpi_y = 0u32;
        let scale = if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) == 0
            && dpi_y > 0
        {
            dpi_y as f64 / 96.0
        } else {
            1.0
        };
        Some(MonitorSnap { work, scale })
    }
}

fn refresh_lock(g: &Gui) {
    let now = util::now_millis();
    let mut ui = g.integration_ui.borrow_mut();
    if let Some(open) = ui.open.as_mut() {
        if submit_locked(now, open.expires_at_ms) {
            open.locked = true;
        }
    }
}

fn sync_rules(g: &Gui) {
    let settings = g.engine.settings();
    let mut ui = g.integration_ui.borrow_mut();
    let previous = ui.rules_sig.clone();
    adopt_rules(&settings, &mut ui);
    if ui.rules_sig != previous {
        let rules = ui.rules.clone();
        ui.draft.refresh_rules(&rules);
        ui.category_sig.clear();
    }
}

fn adopt_rules(settings: &usagi::config::Settings, ui: &mut DialogSession) {
    ui.rules = settings.category_rules();
    ui.rules_sig = ui
        .rules
        .iter()
        .map(|rule| format!("{}:{}:{}", rule.id, rule.folder, rule.suffixes.join(",")))
        .collect::<Vec<_>>()
        .join("|");
}

fn paint(g: &Gui) {
    let Some(window) = window(g) else { return };
    let settings = g.engine.settings();
    let root = settings.download_dir();
    let now = util::now_millis();
    let snap = {
        let mut ui = g.integration_ui.borrow_mut();
        let Some((url, browser_size, expires_at_ms, locked_row, context_lost)) =
            ui.open.as_ref().map(|open| {
                (
                    open.url.clone(),
                    open.browser_size,
                    open.expires_at_ms,
                    open.locked,
                    open.context_lost,
                )
            })
        else {
            return;
        };
        if ui.status_until.is_some_and(|until| Instant::now() >= until) {
            ui.status.clear();
            ui.status_until = None;
        }
        let locked = locked_row || submit_locked(now, expires_at_ms);
        let preview = ui.draft.preview(&root, &ui.rules);
        let dir = if ui.draft.dir_override {
            ui.draft.manual_dir.clone()
        } else {
            preview.dest_dir.clone()
        };
        let labels: Vec<String> = {
            let vietnamese =
                g.ui.upgrade()
                    .is_some_and(|main| main.get_language_index() == 1);
            ui.rules
                .iter()
                .map(|rule| crate::state::category_item_label(&rule.id, vietnamese))
                .collect()
        };
        let label_sig = labels.join("\u{1e}");
        let category_model = if label_sig != ui.category_sig {
            ui.category_sig = label_sig;
            Some(labels)
        } else {
            None
        };
        let recent = settings.recent_download_dirs.clone();
        let recent_sig = recent.join("\u{1e}");
        let recent_model = if recent_sig != ui.recent_sig {
            ui.recent_sig = recent_sig;
            Some(recent)
        } else {
            None
        };
        let category_index = category_index(&ui.rules, ui.draft.category_id.as_deref())
            .map(|index| index as i32)
            .unwrap_or(-1);
        let size = size_line_with_error(
            g,
            size_view(browser_size, ui.probed),
            ui.probe_error.as_deref(),
        );
        let size = match ui.media.as_ref().map(MediaPick::summary) {
            Some(summary) if !summary.is_empty() => summary,
            _ => size,
        };
        let size_state_now = match ui.media {
            Some(_) => 2,
            None => size_state(browser_size, ui.probed),
        };
        let sanitized = if preview.filename_differs {
            format!("{} {}", tr(g, "Will save as"), preview.filename)
        } else {
            String::new()
        };
        let preview_text = display_path(&Path::new(&preview.dest_dir).join(&preview.filename));
        Paint {
            url,
            countdown: format!(
                "{} {}",
                tr(g, "Time left"),
                format_countdown(countdown_seconds(now, expires_at_ms))
            ),
            size,
            sanitized,
            preview_text,
            error: ui.error.clone(),
            status: ui.status.clone(),
            expired: locked,
            context_lost,
            size_state: size_state_now,
            countdown_low: countdown_low(now, expires_at_ms),
            category_inferred: ui.draft.category_inferred(),
            empty_category_folder: ui.draft.empty_category_folder(&ui.rules),
            remember: ui.remember_dir,
            category_model,
            category_ids: ui.rules.iter().map(|rule| rule.id.clone()).collect(),
            category_index,
            dir,
            recent_model,
            filename: ui.draft.filename_raw.clone(),
            lang: g
                .ui
                .upgrade()
                .map(|main| main.get_language_index())
                .unwrap_or(0),
            theme: g
                .ui
                .upgrade()
                .map(|main| main.get_theme_index())
                .unwrap_or(0),
            accent: g
                .ui
                .upgrade()
                .map(|main| main.get_accent_index())
                .unwrap_or(0),
            theme_family: g
                .ui
                .upgrade()
                .map(|main| main.get_theme_family())
                .unwrap_or(0),
            theme_frosted: g
                .ui
                .upgrade()
                .map(|main| main.get_theme_frosted())
                .unwrap_or(false),
        }
    };
    let differs = window.get_language_index() != snap.lang
        || window.get_theme_index() != snap.theme
        || window.get_accent_index() != snap.accent
        || window.get_theme_family() != snap.theme_family
        || window.get_theme_frosted() != snap.theme_frosted;
    if appearance_pending(g.integration_ui.borrow().appearance_applied, differs) {
        window.set_language_index(snap.lang);
        window.set_theme_index(snap.theme);
        window.set_accent_index(snap.accent);
        window.set_theme_family(snap.theme_family);
        window.set_theme_frosted(snap.theme_frosted);
        window.invoke_apply_appearance();
        g.integration_ui.borrow_mut().appearance_applied = true;
    }
    if let Some(main) = g.ui.upgrade() {
        crate::kit_frame::follow_main_theme(&main, &window.global::<crate::Theme>());
        crate::glyphs::dress(&window.global(), &window.global(), &window.global(), &window.global());
    }
    window.set_url_text(SharedString::from(snap.url.as_str()));
    window.set_host_text(SharedString::from(url_host(&snap.url).as_str()));
    window.set_countdown_text(SharedString::from(snap.countdown.as_str()));
    window.set_size_text(SharedString::from(snap.size.as_str()));
    window.set_size_state(snap.size_state);
    {
        let ui = g.integration_ui.borrow();
        let media = ui.media.as_ref();
        window.set_media_labels(media_pick::model(media, |key| tr(g, key)));
        window.set_media_index(media.map_or(0, |media| media.selected as i32));
    }
    window.set_countdown_low(snap.countdown_low);
    window.set_category_inferred(snap.category_inferred);
    window.set_sanitized_text(SharedString::from(snap.sanitized.as_str()));
    window.set_preview_text(SharedString::from(snap.preview_text.as_str()));
    window.set_error_text(SharedString::from(snap.error.as_str()));
    window.set_status_text(SharedString::from(snap.status.as_str()));
    window.set_expired(snap.expired);
    window.set_context_lost(snap.context_lost);
    window.set_empty_category_folder(snap.empty_category_folder);
    {
        let mut ui = g.integration_ui.borrow_mut();
        ui.suppress_category = true;
        ui.suppress_dir = true;
        ui.suppress_name = true;
        ui.suppress_remember = true;
    }
    if let Some(labels) = snap.category_model {
        window.set_category_labels(string_model(&labels));
        window.set_category_ids(string_model(&snap.category_ids));
    }
    if let Some(labels) = snap.recent_model {
        let names: Vec<String> = labels.iter().map(|dir| folder_chip_label(dir)).collect();
        window.set_recent_labels(string_model(&labels));
        window.set_recent_names(string_model(&names));
    }
    window.set_remember_dir(snap.remember);
    if window.get_category_index() != snap.category_index {
        window.set_category_index(snap.category_index);
    }
    if window.get_dir_text().as_str() != snap.dir {
        window.set_dir_text(SharedString::from(snap.dir.as_str()));
    }
    if window.get_filename_text().as_str() != snap.filename {
        window.set_filename_text(SharedString::from(snap.filename.as_str()));
    }
    {
        let mut ui = g.integration_ui.borrow_mut();
        ui.suppress_category = false;
        ui.suppress_dir = false;
        ui.suppress_name = false;
        ui.suppress_remember = false;
    }
}

struct Paint {
    url: String,
    countdown: String,
    size: String,
    sanitized: String,
    preview_text: String,
    error: String,
    status: String,
    expired: bool,
    context_lost: bool,
    size_state: i32,
    countdown_low: bool,
    category_inferred: bool,
    empty_category_folder: bool,
    remember: bool,
    category_model: Option<Vec<String>>,
    category_ids: Vec<String>,
    category_index: i32,
    dir: String,
    recent_model: Option<Vec<String>>,
    filename: String,
    lang: i32,
    theme: i32,
    accent: i32,
    theme_family: i32,
    theme_frosted: bool,
}

/// Host of a download URL for the file card's meta line ("" when the
/// URL does not parse or has no host).
pub fn url_host(raw: &str) -> String {
    url::Url::parse(raw)
        .ok()
        .and_then(|u| {
            u.host_str()
                .map(|h| h.trim_start_matches("www.").to_string())
        })
        .unwrap_or_default()
}

/// Chip label for a recent folder: its last path segment, or the whole
/// path for a drive root such as `D:\`.
pub fn folder_chip_label(dir: &str) -> String {
    let trimmed = dir.trim_end_matches(['\\', '/']);
    if trimmed.is_empty() || trimmed.ends_with(':') {
        return dir.to_string();
    }
    match trimmed.rsplit(['\\', '/']).next() {
        Some(last) if !last.is_empty() => last.to_string(),
        _ => dir.to_string(),
    }
}

fn string_model(items: &[String]) -> ModelRc<SharedString> {
    let rows: Vec<SharedString> = items.iter().map(SharedString::from).collect();
    ModelRc::from(Rc::new(VecModel::from(rows)))
}

fn tr(g: &Gui, key: &str) -> String {
    g.ui.upgrade()
        .map(|ui| ui.invoke_translate(key.into()).to_string())
        .unwrap_or_else(|| key.to_string())
}

fn size_line(g: &Gui, view: SizeView) -> String {
    let provenance = match view.provenance {
        SizeProvenance::FromBrowser => tr(g, "From the browser"),
        SizeProvenance::Probed => tr(g, "Probed"),
        SizeProvenance::ProbedDiffers => tr(g, "Probed, differs from the browser"),
        SizeProvenance::Unknown => tr(g, "Size unknown"),
        SizeProvenance::ProbeFailed => tr(g, "Probe failed"),
    };
    match view.bytes {
        Some(bytes) => format!("{} - {provenance}", crate::num::human_bytes(bytes as f64)),
        None => provenance,
    }
}

fn append_probe_error(line: String, view: SizeView, error: Option<&str>) -> String {
    if view.provenance == SizeProvenance::ProbeFailed {
        if let Some(error) = error.filter(|error| !error.trim().is_empty()) {
            return format!("{line}: {error}");
        }
    }
    line
}

fn size_line_with_error(g: &Gui, view: SizeView, error: Option<&str>) -> String {
    append_probe_error(size_line(g, view), view, error)
}

fn copy_url(g: &Gui) {
    let url = g
        .integration_ui
        .borrow()
        .open
        .as_ref()
        .map(|open| open.url.clone())
        .unwrap_or_default();
    if url.is_empty() {
        return;
    }
    g.clipboard.borrow_mut().note_self_copy(&url);
    crate::state::copy_to_clipboard(&url);
    let mut ui = g.integration_ui.borrow_mut();
    ui.status = tr(g, "URL copied");
    ui.status_until = Some(Instant::now() + Duration::from_secs(2));
    if let Some(window) = ui.window.as_ref().map(Rc::clone) {
        let status = ui.status.clone();
        drop(ui);
        window.set_status_text(SharedString::from(status));
    }
}

fn browse_dir(g: &Rc<Gui>) {
    let title = tr(g, "Choose a download folder");
    let Some(dir) = rfd::FileDialog::new().set_title(title).pick_folder() else {
        return;
    };
    g.integration_ui
        .borrow_mut()
        .draft
        .note_dir_edit(&dir.to_string_lossy());
    paint(g);
}

/// DLG1 "+": open the existing settings category-add editor on the
/// main window. The dialog stays open; sync_rules picks the new rule
/// up on the next tick once it is saved.
fn open_new_category(g: &Rc<Gui>) {
    if let Some(ui) = g.ui.upgrade() {
        ui.set_view(2);
        ui.invoke_set_category_new();
    }
    crate::state::show_main_window(g);
}

fn submit(g: &Rc<Gui>) {
    let (caller, tx, locked, expires) = {
        let ui = g.integration_ui.borrow();
        let Some(open) = ui.open.as_ref() else { return };
        (
            open.caller.clone(),
            open.tx.clone(),
            open.locked,
            open.expires_at_ms,
        )
    };
    if locked || submit_locked(util::now_millis(), expires) {
        if let Some(open) = g.integration_ui.borrow_mut().open.as_mut() {
            open.locked = true;
        }
        paint(g);
        return;
    }
    let Some(coordinator) = g.integration.borrow().clone() else {
        set_error(g, "integration is not running");
        return;
    };
    let reply = match coordinator.query(&caller, &tx) {
        Ok(reply) => reply,
        Err(error) => {
            set_error(g, &error.to_string());
            return;
        }
    };
    match transition_gate(reply.status) {
        TransitionGate::Proceed => {}
        TransitionGate::LockExpired => {
            if let Some(open) = g.integration_ui.borrow_mut().open.as_mut() {
                open.locked = true;
            }
            paint(g);
            return;
        }
        TransitionGate::AlreadyHandled => {
            abandon(g);
            return;
        }
    }
    let (decision, remember_category) = {
        let ui = g.integration_ui.borrow();
        let root = g.engine.settings().download_dir();
        let mut decision = ui.draft.decision(&root, &ui.rules);
        decision.media = ui.media.as_ref().map(MediaPick::choice);
        // U4: capture the category before abandon() clears the draft, so a
        // checked commit can remember the confirmed folder for it.
        let remember_category = if ui.remember_dir {
            ui.draft.category_id.clone()
        } else {
            None
        };
        (decision, remember_category)
    };
    let reply = match coordinator.commit(&caller, &tx, true, Some(decision.clone())) {
        Ok(reply) => reply,
        Err(error) => {
            set_error(g, &error.to_string());
            return;
        }
    };
    if commit_accepted(
        reply.status,
        reply.state == Some(IntegrationState::Committed),
    ) {
        let open_detail = crate::detail_assoc::opens_detail_window(
            crate::detail_assoc::DetailSource::IntegrationDownload,
        );
        let (filename, url, monitor, successor, materialize_error) = if open_detail {
            let ui = g.integration_ui.borrow();
            let url = ui
                .open
                .as_ref()
                .map(|open| open.url.clone())
                .unwrap_or_default();
            let mut skip = ui.skip.clone();
            skip.insert((caller.clone(), tx.clone()));
            let successor = next_live(&ui.queue, &skip).is_some();
            let materialize_error = if reply.status == IntegrationStatus::RecoveryRequired {
                reply.detail.clone().unwrap_or_default()
            } else {
                String::new()
            };
            (
                decision.filename.clone(),
                url,
                ui.presented_monitor,
                successor,
                materialize_error,
            )
        } else {
            (String::new(), String::new(), None, false, String::new())
        };
        remember_dir(g, &decision.dest_dir, remember_category.as_deref());
        // The next integration, when there is one, is shown and focused here,
        // before the detail window. The detail window then stays off the
        // center focus so that dialog keeps the foreground.
        abandon(g);
        if open_detail {
            let assoc = crate::detail_assoc::AssocKey {
                caller: caller.clone(),
                tx: tx.clone(),
            };
            crate::detail_window::open_from_integration_download(
                g,
                assoc.clone(),
                filename,
                url,
                materialize_error,
                monitor,
                !successor,
            );
            // Read-only query for this pair. Not a second commit, and not
            // a search of the task list.
            if let Some(coordinator) = g.integration.borrow().clone() {
                match coordinator.query(&caller, &tx) {
                    Ok(fresh) => crate::detail_window::apply_authoritative(g, &assoc, &fresh),
                    Err(error) => {
                        tracing::debug!(
                            %error,
                            caller,
                            tx,
                            "detail window: association query failed; staying in waiting"
                        );
                    }
                }
            }
        }
        return;
    }
    if reply.status == IntegrationStatus::Expired || reply.state == Some(IntegrationState::Expired)
    {
        if let Some(open) = g.integration_ui.borrow_mut().open.as_mut() {
            open.locked = true;
        }
        paint(g);
        return;
    }
    set_error(
        g,
        reply
            .detail
            .as_deref()
            .unwrap_or("the integration was not saved"),
    );
}

/// A26: hand the prepared transaction back to the browser. This path uses
/// the wire's reply-only `returned` outcome and never calls `discard`; a
/// user Discard must never re-issue a browser download (A27).
fn return_to_browser(g: &Rc<Gui>) {
    if g.integration_ui.borrow().closing {
        return;
    }
    let Some((caller, tx, locked, expires)) = ({
        let ui = g.integration_ui.borrow();
        ui.open.as_ref().map(|open| {
            (
                open.caller.clone(),
                open.tx.clone(),
                open.locked,
                open.expires_at_ms,
            )
        })
    }) else {
        return;
    };
    if locked || submit_locked(util::now_millis(), expires) {
        abandon(g);
        return;
    }
    let Some(coordinator) = g.integration.borrow().clone() else {
        set_error(g, "integration is not running");
        return;
    };
    let reply = match coordinator.query(&caller, &tx) {
        Ok(reply) => reply,
        Err(error) => {
            set_error(g, &error.to_string());
            return;
        }
    };
    match transition_gate(reply.status) {
        TransitionGate::Proceed => {}
        TransitionGate::LockExpired | TransitionGate::AlreadyHandled => {
            abandon(g);
            return;
        }
    }
    match coordinator.return_to_browser(&caller, &tx) {
        Ok(reply)
            if reply.status == IntegrationStatus::Returned
                || reply.status == IntegrationStatus::Expired =>
        {
            abandon(g);
        }
        Ok(reply)
            if transition_gate(reply.status) == TransitionGate::AlreadyHandled
                || transition_gate(reply.status) == TransitionGate::LockExpired =>
        {
            abandon(g);
        }
        Ok(reply) => set_error(
            g,
            reply
                .detail
                .as_deref()
                .unwrap_or("the integration was not returned to the browser"),
        ),
        Err(error) => set_error(g, &error.to_string()),
    }
}

fn request_close(g: &Rc<Gui>) -> bool {
    if g.integration_ui.borrow().closing {
        return true;
    }
    let Some((caller, tx, locked, expires)) = ({
        let ui = g.integration_ui.borrow();
        ui.open.as_ref().map(|open| {
            (
                open.caller.clone(),
                open.tx.clone(),
                open.locked,
                open.expires_at_ms,
            )
        })
    }) else {
        return true;
    };
    if locked || submit_locked(util::now_millis(), expires) {
        abandon(g);
        return true;
    }
    let Some(coordinator) = g.integration.borrow().clone() else {
        set_error(g, "integration is not running");
        return false;
    };
    let reply = match coordinator.query(&caller, &tx) {
        Ok(reply) => reply,
        Err(error) => {
            set_error(g, &error.to_string());
            return false;
        }
    };
    match transition_gate(reply.status) {
        TransitionGate::Proceed => {}
        TransitionGate::LockExpired | TransitionGate::AlreadyHandled => {
            abandon(g);
            return true;
        }
    }
    match coordinator.discard(&caller, &tx) {
        Ok(reply)
            if reply.status == IntegrationStatus::Discarded
                || reply.status == IntegrationStatus::Expired =>
        {
            abandon(g);
            true
        }
        Ok(reply)
            if transition_gate(reply.status) == TransitionGate::AlreadyHandled
                || transition_gate(reply.status) == TransitionGate::LockExpired =>
        {
            abandon(g);
            true
        }
        Ok(reply) => {
            set_error(
                g,
                reply
                    .detail
                    .as_deref()
                    .unwrap_or("the integration was not discarded"),
            );
            false
        }
        Err(error) => {
            set_error(g, &error.to_string());
            false
        }
    }
}

fn abandon(g: &Rc<Gui>) {
    if g.integration_ui.borrow().closing {
        return;
    }
    {
        let mut ui = g.integration_ui.borrow_mut();
        ui.closing = true;
        if let Some(open) = ui.open.take() {
            ui.skip.insert((open.caller, open.tx));
        }
        ui.probe_generation = ui.probe_generation.wrapping_add(1);
        ui.probe_rx = None;
        ui.error.clear();
        ui.probed = ProbeState::Pending;
        ui.probe_error = None;
    }
    if let Some(window) = window(g) {
        let _ = window.hide();
    }
    reload_discovery(g);
    g.integration_ui.borrow_mut().closing = false;
    open_next(g);
}

fn reload_discovery(g: &Gui) {
    let Some(coordinator) = g.integration.borrow().clone() else {
        note_discovery(g, &[], &BTreeSet::new());
        return;
    };
    // REGHEAL-DISCOVERY: admitted set (durable + derived), one source.
    let callers = coordinator.admitted_callers();
    let mut all = Vec::new();
    let mut failed = BTreeSet::new();
    for caller in callers {
        match coordinator.discovery(&caller) {
            Ok(entries) => all.extend(entries),
            Err(error) => {
                tracing::debug!(%caller, %error, "integration discovery skipped");
                failed.insert(caller);
            }
        }
    }
    note_discovery(g, &all, &failed);
}

/// Record the confirmed save directory: push it onto the recent list and,
/// when the remember box was checked, store it for the category. Both ride
/// one settings snapshot so the async queue cannot apply one write over a
/// stale read of the other.
fn remember_dir(g: &Gui, dir: &str, category: Option<&str>) {
    let mut settings = g.engine.settings();
    let next = push_recent_dir(&settings.recent_download_dirs, dir);
    let recent_changed = next != settings.recent_download_dirs;
    settings.recent_download_dirs = next;
    let remember_changed = match category {
        Some(id)
            if settings
                .remember_dir_by_category
                .get(id)
                .map(String::as_str)
                != Some(dir) =>
        {
            settings
                .remember_dir_by_category
                .insert(id.to_string(), dir.to_string());
            true
        }
        _ => false,
    };
    if !recent_changed && !remember_changed {
        return;
    }
    if let Err(error) = g.engine.update_settings(settings) {
        tracing::warn!(%error, "integration: confirmed directory was not saved");
    }
}

fn set_error(g: &Gui, message: &str) {
    g.integration_ui.borrow_mut().error = message.to_string();
    if let Some(window) = window(g) {
        window.set_error_text(SharedString::from(message));
    }
}

fn start_probe(g: &Gui, url: &str, referrer: Option<&str>, caller: &str, tx: &str) {
    let (generation, is_media) = {
        let mut ui = g.integration_ui.borrow_mut();
        let is_media = ui.open.as_ref().is_some_and(|open| open.is_media);
        ui.probe_generation = ui.probe_generation.wrapping_add(1);
        ui.probed = ProbeState::Pending;
        (ui.probe_generation, is_media)
    };
    let net = g.engine.net();
    let pref = g.engine.settings().transport_pref;
    let timeout = Duration::from_secs(g.engine.settings().connect_timeout_secs.max(1));
    let (sender, receiver) = mpsc::channel();
    g.integration_ui.borrow_mut().probe_rx = Some(receiver);
    let url = url.to_string();
    let referrer = referrer.map(str::to_string);
    let caller = caller.to_string();
    let tx = tx.to_string();
    if std::thread::Builder::new()
        .name("udm-integration-probe".into())
        .spawn(move || {
            let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
                probe_blocking(net, &url, referrer.as_deref(), pref, timeout, is_media)
            }));
            let (landed, (filename, size, media), error) = match result {
                Ok(Ok(read)) => (true, read, None),
                Ok(Err(error)) => (false, Default::default(), Some(error)),
                Err(_) => {
                    tracing::warn!("integration: probe thread panicked");
                    let error = Some("probe thread panicked".to_string());
                    (false, Default::default(), error)
                }
            };
            let _ = sender.send(ProbeDone {
                generation,
                caller,
                tx,
                landed,
                filename,
                size,
                media,
                error,
            });
        })
        .is_err()
    {
        tracing::warn!("integration: could not start the probe thread");
    }
}

fn probe_blocking(
    net: usagi::net::NetStack,
    url: &str,
    referrer: Option<&str>,
    pref: usagi::config::TransportPref,
    timeout: Duration,
    is_media: bool,
) -> std::result::Result<(Option<String>, Option<u64>, Option<MediaPick>), String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("probe runtime failed: {error}"))?;
    runtime.block_on(async {
        let headers = referrer
            .map(|referrer| vec![("Referer".to_string(), referrer.to_string())])
            .unwrap_or_default();
        let late = || format!("probe timed out after {}s", timeout.as_secs());
        if is_media {
            let read = media_pick::read(&net, url, pref, &headers);
            let media = tokio::time::timeout(timeout, read)
                .await
                .map_err(|_| late())??;
            if media.is_some() {
                return Ok((None, None, media));
            }
        }
        match tokio::time::timeout(timeout, net.probe_with_headers(url, pref, &headers)).await {
            Ok(Ok(info)) => {
                let suggestion = util::probe_filename_suggestion(
                    &info.url,
                    &info.final_url,
                    info.filename_hint.as_deref(),
                );
                Ok((suggestion, info.size, None))
            }
            Ok(Err(error)) => Err(error.to_string()),
            Err(_) => Err(late()),
        }
    })
}

fn drain_probe(g: &Gui) {
    let pending = {
        let ui = g.integration_ui.borrow();
        let Some(rx) = ui.probe_rx.as_ref() else {
            return;
        };
        let mut pending = Vec::new();
        while let Ok(item) = rx.try_recv() {
            pending.push(item);
        }
        pending
    };
    let mut dirty = false;
    for item in pending {
        let mut ui = g.integration_ui.borrow_mut();
        let current = ui
            .open
            .as_ref()
            .map(|open| (open.caller.clone(), open.tx.clone()));
        if item.generation != ui.probe_generation
            || current.as_ref().map(|(c, t)| (c.as_str(), t.as_str()))
                != Some((item.caller.as_str(), item.tx.as_str()))
        {
            continue;
        }
        if !item.landed {
            ui.probed = ProbeState::Failed;
            // A stream that cannot be taken says why where errors stand.
            if ui.open.as_ref().is_some_and(|open| open.is_media) {
                let error = item.error.unwrap_or_default();
                ui.error = crate::i18n::reason(&error, |key| tr(g, key));
            } else {
                ui.probe_error = item.error;
            }
            dirty = true;
            continue;
        }
        ui.probe_error = None;
        ui.probed = ProbeState::Done(item.size);
        ui.media = item.media;
        if let Some(hint) = item.filename.filter(|hint| !hint.trim().is_empty()) {
            let rules = ui.rules.clone();
            if ui.draft.note_probe_filename(&hint, &rules) {
                dirty = true;
            }
        } else {
            dirty = true;
        }
    }
    if dirty {
        paint(g);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use usagi::category::default_categories;
    use usagi::integration::IntegrationStatus;

    fn intent(url: &str, filename: Option<&str>, size: Option<u64>) -> IntegrationIntent {
        IntegrationIntent {
            url: url.into(),
            method: "GET".into(),
            filename_hint: filename.map(str::to_string),
            size_hint: size,
            browser_download_id: "dl-1".into(),
            dest_dir: None,
            referrer: None,
            body_sha256: None,
            media: false,
        }
    }

    fn entry(caller: &str, tx: &str, at: i64, expired: bool) -> DiscoveryEntry {
        DiscoveryEntry {
            caller: caller.into(),
            tx: tx.into(),
            intent: Some(intent("https://example.com/file.bin", None, None)),
            created_at_ms: at,
            expires_at_ms: Some(at + 600_000),
            expired,
            context_expected: false,
        }
    }

    /// Session-shaped stand-in for `abandon` plus the platform close.
    /// No commit and no discard: the closed key is only skipped.
    struct Presentation {
        open: Option<(String, String)>,
        skip: BTreeSet<(String, String)>,
        visible: bool,
    }

    impl Presentation {
        fn present(&mut self, entry: &DiscoveryEntry) {
            self.open = Some((entry.caller.clone(), entry.tx.clone()));
            self.visible = true;
        }

        fn close_window_without_decision(&mut self, queue: &[DiscoveryEntry]) {
            if let Some(current) = self.open.take() {
                self.skip.insert(current);
            }
            self.visible = false;
            if let Some(next) = next_live(queue, &self.skip) {
                self.open = Some((next.caller.clone(), next.tx.clone()));
                self.visible = true;
            }
            if close_request_hides_window(true, self.open.is_some()) {
                self.visible = false;
            }
        }
    }

    #[test]
    fn post_intent_is_never_probed_with_get() {
        let get = intent("https://example.com/file.bin", None, None);
        assert!(dialog_may_probe(Some(&get)));
        assert!(dialog_may_probe(None));
        let mut post = intent("https://example.com/post", Some("post.bin"), Some(2058));
        post.method = "POST".into();
        assert!(!dialog_may_probe(Some(&post)));
        // The skipped probe settles as Done(None): the browser size stands.
        assert_eq!(size_state(Some(2058), ProbeState::Done(None)), 1);
    }

    #[test]
    fn closing_the_window_without_a_decision_presents_the_next_record() {
        let queue = vec![
            entry("chrome", "a", 1, false),
            entry("chrome", "b", 2, false),
        ];
        let mut shown = Presentation {
            open: None,
            skip: BTreeSet::new(),
            visible: false,
        };
        let first = next_live(&queue, &shown.skip).unwrap();
        shown.present(first);
        assert_eq!(shown.open.as_ref().map(|(_, tx)| tx.as_str()), Some("a"));
        assert!(shown.visible);

        shown.close_window_without_decision(&queue);

        assert_eq!(shown.open.as_ref().map(|(_, tx)| tx.as_str()), Some("b"));
        assert!(
            shown.visible,
            "window close hid the successor while open stayed set"
        );
        assert!(shown.skip.contains(&("chrome".into(), "a".into())));
        assert!(!shown.skip.contains(&("chrome".into(), "b".into())));
    }

    /// A new window: indexes already equal English, `Lang.english` still false.
    struct FreshDialog {
        applied: bool,
        english: bool,
    }

    impl FreshDialog {
        fn show_matching_english(&mut self) {
            let differs = false;
            if appearance_pending(self.applied, differs) {
                self.applied = true;
                self.english = true;
            }
        }
    }

    #[test]
    fn first_show_applies_english_labels_when_indexes_match_the_window_defaults() {
        let mut dialog = FreshDialog {
            applied: false,
            english: false,
        };
        dialog.show_matching_english();
        assert!(
            dialog.english,
            "first English show left static labels in Vietnamese"
        );
        assert!(dialog.applied);
        assert!(!appearance_pending(dialog.applied, false));
        assert!(appearance_pending(dialog.applied, true));
    }

    #[test]
    fn queue_orders_and_dedupes_by_caller_and_tx() {
        let rows = queue_from_discovery(&[
            entry("firefox", "b", 30, false),
            entry("chrome", "b", 10, false),
            entry("chrome", "a", 20, false),
            entry("chrome", "b", 10, true),
            entry("chrome", "a", 5, false),
        ]);
        let keys: Vec<_> = rows
            .iter()
            .map(|row| {
                (
                    row.caller.as_str(),
                    row.tx.as_str(),
                    row.created_at_ms,
                    row.expired,
                )
            })
            .collect();
        assert_eq!(
            keys,
            vec![
                ("chrome", "a", 5, false),
                ("chrome", "b", 10, false),
                ("firefox", "b", 30, false),
            ]
        );
        let skip = BTreeSet::from([("chrome".into(), "a".into())]);
        let next = next_live(&rows, &skip).unwrap();
        assert_eq!((next.caller.as_str(), next.tx.as_str()), ("chrome", "b"));
        let expired = vec![
            entry("chrome", "old", 1, true),
            entry("chrome", "new", 2, false),
        ];
        let queued = queue_from_discovery(&expired);
        assert!(next_live(&queued, &BTreeSet::new()).unwrap().tx.eq("new"));
    }

    #[test]
    fn reconcile_locks_expired_and_closes_when_the_row_is_gone() {
        let queue = vec![
            entry("chrome", "live", 1, false),
            entry("chrome", "old", 2, true),
        ];
        assert_eq!(
            reconcile_front("chrome", "live", &queue),
            FrontUpdate::StillLive
        );
        assert_eq!(
            reconcile_front("chrome", "old", &queue),
            FrontUpdate::LockExpired
        );
        assert_eq!(
            reconcile_front("chrome", "gone", &queue),
            FrontUpdate::ClosedElsewhere
        );
    }

    #[test]
    fn query_must_still_be_prepared_before_a_transition() {
        assert_eq!(
            transition_gate(IntegrationStatus::Prepared),
            TransitionGate::Proceed
        );
        assert_eq!(
            transition_gate(IntegrationStatus::Expired),
            TransitionGate::LockExpired
        );
        for status in [
            IntegrationStatus::Committed,
            IntegrationStatus::Discarded,
            IntegrationStatus::RecoveryRequired,
            IntegrationStatus::Conflict,
        ] {
            assert_eq!(transition_gate(status), TransitionGate::AlreadyHandled);
        }
        assert!(commit_accepted(IntegrationStatus::Committed, true));
        assert!(commit_accepted(IntegrationStatus::RecoveryRequired, true));
        assert!(!commit_accepted(IntegrationStatus::RecoveryRequired, false));
        assert!(!commit_accepted(IntegrationStatus::Expired, false));
    }

    #[test]
    fn expiry_locks_submit_at_the_deadline() {
        assert!(!submit_locked(1_000, Some(2_000)));
        assert!(submit_locked(2_000, Some(2_000)));
        assert!(submit_locked(2_001, Some(2_000)));
        assert!(!submit_locked(9_000, None));
        assert_eq!(countdown_seconds(1_000, Some(65_000)), 64);
        assert_eq!(countdown_seconds(65_000, Some(65_000)), 0);
        assert_eq!(format_countdown(64), "1:04");
    }

    #[test]
    fn decision_covers_category_and_manual_override() {
        let rules = default_categories();
        let root = Path::new(r"C:\Downloads");
        let mut on = DialogDraft::initial(true, "song.mp3", &rules);
        let download = on.decision(root, &rules);
        assert_eq!(download.dest_dir, display_path(&root.join("Music")));
        assert_eq!(download.filename, "song.mp3");
        assert!(!download.start_paused);

        on.note_dir_edit(r"D:\Manual");
        let overridden = on.decision(root, &rules);
        assert_eq!(overridden.dest_dir, r"D:\Manual");

        // Auto-categorize off: opens on the fallthrough category, so
        // the destination is the default download dir (DLG1).
        let mut off = DialogDraft::initial(false, "song.mp3", &rules);
        assert_eq!(off.category_id, None);
        let root_only = off.decision(root, &rules);
        assert_eq!(root_only.dest_dir, display_path(root));
        assert!(!root_only.start_paused);
        assert_ne!(root_only.dest_dir, display_path(&root.join("Music")));

        off.note_dir_edit(r"D:\Manual");
        let off_override = off.decision(root, &rules);
        assert_eq!(off_override.dest_dir, r"D:\Manual");
    }

    /// AC-DLG-EMPTY-CAT: an empty category folder falls back to the
    /// default download dir with the hint on; a manual dir hides it.
    #[test]
    fn dlg1_empty_category_folder_uses_default_dir() {
        let rules = vec![
            CategoryRule {
                id: "docs".into(),
                folder: "Documents".into(),
                suffixes: vec![".pdf".into()],
            },
            CategoryRule {
                id: "other".into(),
                folder: String::new(),
                suffixes: Vec::new(),
            },
        ];
        let root = Path::new(r"C:\Downloads");
        let mut draft = DialogDraft::initial(true, "notes.xyz", &rules);
        assert_eq!(draft.category_id.as_deref(), Some("other"));
        assert!(draft.empty_category_folder(&rules));
        assert_eq!(draft.preview(root, &rules).dest_dir, display_path(root));
        assert!(!draft.decision(root, &rules).start_paused);

        draft.note_category_pick(Some("docs".into()));
        assert!(!draft.empty_category_folder(&rules));
        assert_eq!(
            draft.preview(root, &rules).dest_dir,
            display_path(&root.join("Documents"))
        );

        draft.note_category_pick(Some("other".into()));
        assert!(draft.empty_category_folder(&rules));
        draft.note_dir_edit(r"D:\Manual");
        assert!(!draft.empty_category_folder(&rules));
        assert_eq!(draft.preview(root, &rules).dest_dir, r"D:\Manual");
    }

    /// AC-DLG-REMEMBER (draft leg): switching category updates the
    /// shown folder even over a manual/remembered override, so the
    /// commit-time category and folder always agree. The checkbox
    /// itself is session state the pick never touches; the checked /
    /// unchecked persistence legs are the U4 rigs below.
    #[test]
    fn dlg1_category_switch_updates_dir_over_override() {
        let rules = default_categories();
        let root = Path::new(r"C:\Downloads");
        let mut draft = DialogDraft::initial(true, "song.mp3", &rules);
        draft.note_dir_edit(r"D:\Remembered");
        assert_eq!(draft.preview(root, &rules).dest_dir, r"D:\Remembered");
        draft.note_category_pick(Some("videos".into()));
        assert!(!draft.dir_override);
        assert_eq!(
            draft.preview(root, &rules).dest_dir,
            display_path(&root.join("Videos"))
        );
    }

    #[test]
    fn filename_edits_recompute_until_a_pick_or_override_sticks() {
        let rules = default_categories();
        let root = Path::new(r"C:\Downloads");
        let mut draft = DialogDraft::initial(true, "song.mp3", &rules);
        assert_eq!(draft.category_id.as_deref(), Some("music"));

        draft.note_filename_edit("photo.png", &rules);
        assert_eq!(draft.category_id.as_deref(), Some("images"));
        assert_eq!(
            draft.preview(root, &rules).dest_dir,
            display_path(&root.join("Images"))
        );

        draft.note_category_pick(Some("videos".into()));
        draft.note_filename_edit("notes.pdf", &rules);
        assert_eq!(draft.category_id.as_deref(), Some("videos"));
        assert_eq!(
            draft.preview(root, &rules).dest_dir,
            display_path(&root.join("Videos"))
        );

        draft.note_dir_edit(r"D:\keep");
        draft.note_filename_edit("clip.mkv", &rules);
        assert_eq!(draft.category_id.as_deref(), Some("videos"));
        assert_eq!(draft.preview(root, &rules).dest_dir, r"D:\keep");

        let mut inferred = DialogDraft::initial(true, "song.mp3", &rules);
        inferred.note_dir_edit(r"D:\keep");
        inferred.note_filename_edit("photo.png", &rules);
        assert_eq!(inferred.category_id.as_deref(), Some("music"));
        assert_eq!(inferred.manual_dir, r"D:\keep");

        assert!(!inferred.note_probe_filename("from-server.bin", &rules));
        assert!(inferred.filename_edited);
        inferred.filename_edited = false;
        assert!(inferred.note_probe_filename("from-server.bin", &rules));
        assert_eq!(inferred.filename_raw, "from-server.bin");
        assert_eq!(inferred.manual_dir, r"D:\keep");
        assert_eq!(inferred.category_id.as_deref(), Some("music"));

        let mut fresh = DialogDraft::initial(true, "song.mp3", &rules);
        assert!(fresh.note_probe_filename("clip.mkv", &rules));
        assert_eq!(fresh.category_id.as_deref(), Some("videos"));

        let mut sticky = DialogDraft::initial(true, "song.mp3", &rules);
        sticky.note_category_pick(Some("archives".into()));
        sticky.refresh_rules(&rules);
        assert_eq!(sticky.category_id.as_deref(), Some("archives"));

        let mut open = DialogDraft::initial(true, "song.mp3", &rules);
        let only_images = vec![CategoryRule {
            id: "images".into(),
            folder: "Images".into(),
            suffixes: vec![".mp3".into(), ".png".into()],
        }];
        open.refresh_rules(&only_images);
        assert_eq!(open.category_id.as_deref(), Some("images"));

        let dirty = DialogDraft::initial(true, "a<b>.mp3", &rules);
        let preview = dirty.preview(root, &rules);
        assert_eq!(preview.filename, "a_b_.mp3");
        assert!(preview.filename_differs);
    }

    #[test]
    fn quick_add_reports_a_suffix_conflict_and_keeps_the_normalized_set() {
        let rules = default_categories();
        let conflict = quick_add_rules(&rules, "Extra", "pdf").unwrap_err();
        assert!(conflict.contains(".pdf"), "{conflict}");
        assert!(quick_add_rules(&rules, "Documents", "epub")
            .unwrap_err()
            .contains("duplicated"));
        let added = quick_add_rules(&rules, "Ebooks", "cbz, .azw3").unwrap();
        assert_eq!(rules.len(), default_categories().len());
        let ebooks = added.iter().find(|rule| rule.id == "ebooks").unwrap();
        assert_eq!(ebooks.folder, "Ebooks");
        assert_eq!(
            ebooks.suffixes,
            vec![".cbz".to_string(), ".azw3".to_string()]
        );
        assert_eq!(
            added.iter().position(|rule| rule.id == "ebooks"),
            Some(added.len() - 2)
        );
        assert_eq!(added.last().unwrap().id, "other");
    }

    #[test]
    fn recent_dirs_are_newest_first_deduped_and_capped() {
        let mut dirs = Vec::new();
        dirs = push_recent_dir(&dirs, r"C:\a");
        dirs = push_recent_dir(&dirs, r"C:\b");
        assert_eq!(dirs, vec![r"C:\b".to_string(), r"C:\a".to_string()]);
        dirs = push_recent_dir(&dirs, r"C:\a");
        assert_eq!(dirs, vec![r"C:\a".to_string(), r"C:\b".to_string()]);
        dirs = push_recent_dir(&dirs, "  ");
        assert_eq!(dirs.len(), 2);
        for index in 0..10 {
            dirs = push_recent_dir(&dirs, &format!(r"C:\d{index}"));
        }
        assert_eq!(dirs.len(), RECENT_DIR_CAP);
        assert_eq!(dirs[0], r"C:\d9");
        assert!(!dirs.iter().any(|dir| dir == r"C:\a"));
    }

    #[test]
    fn size_line_names_browser_probe_or_unknown() {
        assert_eq!(
            size_view(Some(10), ProbeState::Pending).provenance,
            SizeProvenance::FromBrowser
        );
        assert_eq!(
            size_view(Some(10), ProbeState::Done(Some(10))).provenance,
            SizeProvenance::Probed
        );
        let differs = size_view(Some(10), ProbeState::Done(Some(12)));
        assert_eq!(differs.provenance, SizeProvenance::ProbedDiffers);
        assert_eq!(differs.bytes, Some(12));
        assert_eq!(
            size_view(None, ProbeState::Pending).provenance,
            SizeProvenance::Unknown
        );
        assert_eq!(
            size_view(Some(10), ProbeState::Done(None)).provenance,
            SizeProvenance::FromBrowser
        );
    }

    #[test]
    fn probe_failure_reason_reaches_the_dialog_size_line() {
        let view = size_view(Some(10), ProbeState::Failed);
        assert_eq!(
            append_probe_error(
                "Probe failed".to_string(),
                view,
                Some("server returned HTTP 403")
            ),
            "Probe failed: server returned HTTP 403"
        );
        assert_eq!(
            append_probe_error("Probe failed".to_string(), view, None),
            "Probe failed"
        );
    }

    #[test]
    fn probe_failed_falls_back_to_the_browser_hint() {
        let with_hint = size_view(Some(10), ProbeState::Failed);
        assert_eq!(with_hint.provenance, SizeProvenance::ProbeFailed);
        assert_eq!(with_hint.bytes, Some(10));
        let bare = size_view(None, ProbeState::Failed);
        assert_eq!(bare.provenance, SizeProvenance::ProbeFailed);
        assert_eq!(bare.bytes, None);
    }

    #[test]
    fn size_state_codes_cover_all_six_states() {
        assert_eq!(size_state(None, ProbeState::Pending), 0);
        assert_eq!(size_state(Some(10), ProbeState::Pending), 1);
        assert_eq!(size_state(Some(10), ProbeState::Done(None)), 1);
        assert_eq!(size_state(Some(10), ProbeState::Done(Some(10))), 2);
        assert_eq!(size_state(Some(10), ProbeState::Done(Some(12))), 3);
        assert_eq!(size_state(None, ProbeState::Done(None)), 4);
        assert_eq!(size_state(Some(10), ProbeState::Failed), 5);
        assert_eq!(size_state(None, ProbeState::Failed), 5);
    }

    #[test]
    fn countdown_low_only_inside_the_last_minute() {
        let deadline = Some(1_000_000);
        assert!(!countdown_low(0, deadline));
        assert!(!countdown_low(940_000, deadline));
        assert!(countdown_low(940_001, deadline));
        assert!(countdown_low(999_999, deadline));
        assert!(!countdown_low(1_000_000, deadline));
        assert!(!countdown_low(1_000_001, deadline));
        assert!(!countdown_low(0, None));
    }

    #[test]
    fn category_inferred_until_the_user_picks() {
        let rules = default_categories();
        let mut draft = DialogDraft::initial(true, "clip.mp4", &rules);
        assert!(draft.category_id.is_some());
        assert!(draft.category_inferred());
        draft.note_category_pick(draft.category_id.clone());
        assert!(!draft.category_inferred());
        let off = DialogDraft::initial(false, "clip.mp4", &rules);
        assert!(!off.category_inferred());
    }

    fn snap(left: i32, top: i32, right: i32, bottom: i32, scale: f64) -> MonitorSnap {
        MonitorSnap {
            work: PxRect {
                left,
                top,
                right,
                bottom,
            },
            scale,
        }
    }

    #[test]
    fn integration_window_declares_the_fixed_dialog_geometry() {
        let source = include_str!("../ui/integration.slint");
        for line in [
            "preferred-width: 560px;",
            "preferred-height: 540px;",
            "min-width: 560px;",
            "min-height: 540px;",
            "max-width: 560px;",
            "max-height: 540px;",
        ] {
            assert!(source.contains(line), "missing {line}");
        }
        // min = max is the non-resizable flag winit's
        // window_is_resizable reads (owner report 2026-12-15).
        assert!(
            source.contains("Fixed size"),
            "window definition must record the fixed-size contract"
        );
        let scroll = source.find("ScrollView").expect("scrolling body");
        let download = source.find("root.download()").expect("download button");
        assert!(
            scroll < download,
            "the action row must sit outside the scrolling body"
        );
        assert!(
            !source.contains("HorizontalLayout { vertical-stretch: 1; }"),
            "the empty stretch that pinned the buttons to the bottom is back"
        );
        assert_eq!(INTEGRATION_DEFAULT_LOGICAL_W, 560.0);
        assert_eq!(INTEGRATION_DEFAULT_LOGICAL_H, 540.0);
        assert_eq!(INTEGRATION_MIN_LOGICAL_W, 560.0);
        assert_eq!(INTEGRATION_MIN_LOGICAL_H, 540.0);
    }

    #[test]
    fn presentation_monitor_skips_a_hidden_main_window() {
        let foreground = snap(0, 0, 1920, 1040, 1.0);
        let cursor = snap(-1920, 0, 0, 1080, 1.25);
        let primary = snap(0, 0, 1280, 720, 1.0);
        assert_eq!(
            choose_monitor(Some(foreground), Some(cursor), primary).0,
            MonitorSource::Foreground
        );
        let (source, chosen) = choose_monitor(None, Some(cursor), primary);
        assert_eq!(source, MonitorSource::Cursor);
        assert_eq!(chosen.work.left, -1920);
        let (source, chosen) = choose_monitor(None, None, primary);
        assert_eq!(source, MonitorSource::Primary);
        assert_eq!(chosen.work.right, 1280);
    }

    #[test]
    fn place_outer_centers_and_clamps_to_the_work_area() {
        let work = PxRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        let placed = place_outer(
            work,
            PxSize {
                width: 560,
                height: 460,
            },
            PxSize {
                width: 460,
                height: 360,
            },
        );
        assert_eq!((placed.x, placed.y), (680, 290));
        assert_eq!((placed.outer_width, placed.outer_height), (560, 460));

        let left = place_outer(
            PxRect {
                left: -1920,
                top: 0,
                right: 0,
                bottom: 1080,
            },
            PxSize {
                width: 800,
                height: 600,
            },
            PxSize {
                width: 400,
                height: 300,
            },
        );
        assert_eq!((left.x, left.y), (-1360, 240));

        let fitted = place_outer(
            PxRect {
                left: 10,
                top: 20,
                right: 710,
                bottom: 520,
            },
            PxSize {
                width: 800,
                height: 600,
            },
            PxSize {
                width: 400,
                height: 300,
            },
        );
        assert_eq!((fitted.x, fitted.y), (10, 20));
        assert_eq!((fitted.outer_width, fitted.outer_height), (700, 500));

        let too_small = place_outer(
            PxRect {
                left: 5,
                top: 6,
                right: 200,
                bottom: 180,
            },
            PxSize {
                width: 800,
                height: 600,
            },
            PxSize {
                width: 500,
                height: 400,
            },
        );
        assert_eq!((too_small.x, too_small.y), (5, 6));
        assert_eq!((too_small.outer_width, too_small.outer_height), (500, 400));
    }

    #[test]
    fn logical_size_converts_once_per_target_scale() {
        assert_eq!(logical_to_physical(560.0, 1.0), 560);
        assert_eq!(logical_to_physical(560.0, 1.5), 840);
        assert_eq!(logical_to_physical(460.0, 1.25), 575);
        assert_eq!(logical_to_physical(560.0, 0.0), 560);
        assert_eq!(logical_to_physical(560.0, f64::NAN), 560);
        assert!(!native_size_settled(0, 460, 16, 499));
        assert!(native_size_settled(560, 460, 576, 499));

        let target = snap(0, 0, 1920, 1080, 1.0);
        let placed = placement_for(
            &target,
            NativeSize {
                inner_width: 560,
                inner_height: 460,
                outer_width: 576,
                outer_height: 499,
            },
        );
        assert_eq!(placed.inner_width, 560);
        assert_eq!(placed.inner_height, 540);
        assert_eq!(placed.x, (1920 - 576) / 2);
        assert_eq!(placed.y, (1080 - 579) / 2);

        let hidpi = snap(0, 0, 2560, 1440, 2.0);
        let placed = placement_for(
            &hidpi,
            NativeSize {
                inner_width: 800,
                inner_height: 600,
                outer_width: 816,
                outer_height: 639,
            },
        );
        assert_eq!(placed.inner_width, 1120);
        assert_eq!(placed.inner_height, 1080);
        let outer_w = 1120 + 16;
        let outer_h = 1080 + 39;
        assert_eq!(placed.x, (2560 - outer_w) / 2);
        assert_eq!(placed.y, (1440 - outer_h) / 2);
    }

    #[test]
    fn first_presentation_focuses_once_and_refresh_does_not() {
        let mut gate = FirstShowGate::default();
        let mut focused = 0;
        assert_eq!(tick_action(false), TickAction::OpenNext);
        if decide_first_show(&mut gate, "chrome", "tx-1", true) == FirstShow::Now {
            focused += 1;
        }
        assert_eq!(focused, 1);
        for _ in 0..4 {
            assert_eq!(tick_action(true), TickAction::Refresh);
            assert_eq!(decide_refresh(&gate), FirstShow::NotNow);
            assert_eq!(
                decide_first_show(&mut gate, "chrome", "tx-1", true),
                FirstShow::NotNow
            );
        }
        assert_eq!(focused, 1);

        assert_eq!(
            decide_first_show(&mut gate, "firefox", "tx-2", false),
            FirstShow::Later
        );
        assert_eq!(
            decide_first_show(&mut gate, "firefox", "tx-2", false),
            FirstShow::NotNow,
            "a second poll must not arm another focus"
        );
        if decide_continuation(&mut gate, "firefox", "tx-2") == FirstShow::Now {
            focused += 1;
        }
        assert_eq!(
            decide_continuation(&mut gate, "firefox", "tx-2"),
            FirstShow::NotNow
        );
        assert_eq!(decide_refresh(&gate), FirstShow::NotNow);
        assert_eq!(focused, 2);

        assert_eq!(
            decide_first_show(&mut gate, "chrome", "tx-3", true),
            FirstShow::Now,
            "a successor head gets its own presentation"
        );
    }

    #[test]
    fn a_superseded_continuation_does_not_focus() {
        let mut gate = FirstShowGate::default();
        assert_eq!(
            decide_first_show(&mut gate, "chrome", "old", false),
            FirstShow::Later
        );
        assert_eq!(
            decide_first_show(&mut gate, "chrome", "new", true),
            FirstShow::Now
        );
        assert_eq!(
            decide_continuation(&mut gate, "chrome", "old"),
            FirstShow::NotNow
        );
        disarm_continuation(&mut gate, "chrome", "old");
        assert_eq!(
            decide_continuation(&mut gate, "chrome", "new"),
            FirstShow::NotNow
        );
    }

    const CALLER: &str = "chrome:test-ext";

    fn integration_engine(name: &str) -> (std::path::PathBuf, std::sync::Arc<usagi::Engine>) {
        let root = std::env::temp_dir().join(format!(
            "udm-s6-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("downloads")).unwrap();
        std::fs::create_dir_all(root.join("integration")).unwrap();
        std::fs::create_dir_all(root.join("tmp")).unwrap();
        std::fs::write(
            root.join("integration").join("callers.json"),
            format!(r#"{{"callers":["{CALLER}"]}}"#),
        )
        .unwrap();
        let paths = usagi::Paths {
            root: root.clone(),
            db_file: root.join("test.redb"),
            log_file: root.join("logs").join("test.log"),
            temp_dir: root.join("tmp"),
            default_download_dir: root.join("downloads"),
            portable: true,
            exe_dir: Some(root.clone()),
        };
        let engine = usagi::EngineBuilder::new()
            .paths(paths)
            .idle(true)
            .build()
            .unwrap();
        let mut settings = engine.settings();
        settings.connect_timeout_secs = 3;
        engine.update_settings(settings).unwrap();
        (root, std::sync::Arc::new(engine))
    }

    fn stored_record(
        tx: &str,
        state: IntegrationState,
        at: i64,
        expires: i64,
        url: &str,
        size: u64,
    ) -> usagi::integration::IntegrationRecord {
        let mut intent = intent(url, None, Some(size));
        intent.validate_and_normalize().unwrap();
        usagi::integration::IntegrationRecord {
            tx: tx.to_string(),
            caller: CALLER.to_string(),
            fingerprint: Some(intent.fingerprint()),
            intent: Some(intent),
            state,
            created_at_ms: at,
            expires_at_ms: Some(expires),
            transition_at_ms: at,
            disposition: usagi::integration::BrowserDisposition::CancelledForIntegration,
            engine_task_id: None,
            association_pending: false,
            outcome: if state == IntegrationState::Expired {
                Some("lease expired before commit".to_string())
            } else {
                None
            },
            decision: None,
            materialize_error: None,
            context_expected: false,
        }
    }

    fn open_journal(
        engine: &std::sync::Arc<usagi::Engine>,
        records: Vec<usagi::integration::IntegrationRecord>,
    ) -> std::sync::Arc<usagi::integration::Coordinator> {
        std::sync::Arc::new(
            usagi::integration::Coordinator::open(
                Box::new(usagi::integration::MemoryStore::with_records(records)),
                std::sync::Arc::new(usagi::integration::EngineAdapter::new(engine.clone())),
                std::sync::Arc::new(usagi::integration::SystemClock),
                usagi::integration::CoordinatorConfig {
                    lease: std::time::Duration::from_secs(600),
                    allowed_callers: vec![CALLER.to_string()],
                    require_decision: true,
                },
            )
            .unwrap(),
        )
    }

    fn discover_and_tick(g: &Rc<Gui>) {
        reload_discovery(g);
        tick(g);
    }

    fn open_tx(g: &Gui) -> Option<String> {
        g.integration_ui
            .borrow()
            .open
            .as_ref()
            .map(|row| row.tx.clone())
    }

    /// The dialog callbacks own an `Rc<Gui>`, and `Gui` owns the window.
    /// Drop the window before the test `Rc` so the cycle does not keep a
    /// component alive into the next test.
    struct ReleaseDialog<'a>(&'a Gui);

    impl Drop for ReleaseDialog<'_> {
        fn drop(&mut self) {
            self.0.integration_ui.borrow_mut().window = None;
            crate::state::test_platform::set_event_loop_proxy(true);
        }
    }

    /// Prepared rows already in the journal, including two song.mp3 rows
    /// that share a fingerprint and one prepared row that is already past
    /// its deadline. Opening the coordinator expires the deadline. The
    /// first presentable head is the still-live song, not the old row.
    #[test]
    fn boot_with_prepared_rows_presents_the_queue_head() {
        crate::state::test_platform::install();
        let (root, engine) = integration_engine("boot");
        let now = usagi::util::now_millis();
        let records = vec![
            stored_record(
                "song-old",
                IntegrationState::Expired,
                now - 100_000,
                now - 90_000,
                "http://127.0.0.1:1/song.mp3",
                3_000_011,
            ),
            stored_record(
                "song-due",
                IntegrationState::Prepared,
                now - 50_000,
                now - 1_000,
                "http://127.0.0.1:1/song-due.mp3",
                3_000_011,
            ),
            stored_record(
                "song-live",
                IntegrationState::Prepared,
                now - 20_000,
                now + 600_000,
                "http://127.0.0.1:1/song.mp3",
                3_000_011,
            ),
            stored_record(
                "movie-live",
                IntegrationState::Prepared,
                now - 10_000,
                now + 600_000,
                "http://127.0.0.1:1/movie.mp4",
                4_000_011,
            ),
            stored_record(
                "movie-discard",
                IntegrationState::Prepared,
                now - 9_000,
                now + 600_000,
                "http://127.0.0.1:1/movie-2.mp4",
                4_000_012,
            ),
        ];
        assert_eq!(
            records[0].fingerprint, records[2].fingerprint,
            "the expired and prepared song rows share a fingerprint"
        );
        assert_ne!(records[2].fingerprint, records[3].fingerprint);
        let coordinator = open_journal(&engine, records);
        assert_eq!(
            coordinator.query(CALLER, "song-due").unwrap().status,
            IntegrationStatus::Expired,
            "a prepared row past its deadline expires when the coordinator opens"
        );
        let discovered = coordinator.discovery(CALLER).unwrap();
        assert!(
            discovered.iter().all(|entry| entry.tx != "song-old"),
            "a row that was already expired in the journal is not rediscovered"
        );
        let g = crate::state::gui_for_test(engine, Some(coordinator.clone()));
        let _release = ReleaseDialog(&g);
        crate::state::test_platform::set_event_loop_proxy(false);
        discover_and_tick(&g);
        assert!(
            open_tx(&g).is_none(),
            "when the presentation cannot be scheduled the head stays unopened"
        );
        crate::state::test_platform::set_event_loop_proxy(true);
        discover_and_tick(&g);
        assert_eq!(open_tx(&g).as_deref(), Some("song-live"));
        assert!(g.integration_ui.borrow().window.is_some());
        let gate = {
            let ui = g.integration_ui.borrow();
            (ui.first_show.done.clone(), ui.first_show.armed.clone())
        };
        tick(&g);
        let gate_after = {
            let ui = g.integration_ui.borrow();
            (ui.first_show.done.clone(), ui.first_show.armed.clone())
        };
        assert_eq!(
            gate, gate_after,
            "a refresh does not present the head again"
        );
        assert_eq!(open_tx(&g).as_deref(), Some("song-live"));
        submit(&g);
        assert_eq!(
            coordinator.query(CALLER, "song-live").unwrap().status,
            IntegrationStatus::Committed
        );
        assert_eq!(open_tx(&g).as_deref(), Some("movie-live"));
        return_to_browser(&g);
        assert_eq!(
            coordinator.query(CALLER, "movie-live").unwrap().status,
            IntegrationStatus::Returned,
            "the browser-return action uses the reply-only returned outcome"
        );
        assert_eq!(
            open_tx(&g).as_deref(),
            Some("movie-discard"),
            "return closes only its own row and presents the next decision"
        );
        assert!(request_close(&g));
        assert_eq!(
            coordinator.query(CALLER, "movie-discard").unwrap().status,
            IntegrationStatus::Discarded,
            "Cancel/Discard remains distinct and never becomes returned"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// The app is already up and the queue is empty. A prepare that
    /// lands in the store is presented on the next discovery pass.
    #[test]
    fn live_prepare_presents_the_dialog() {
        crate::state::test_platform::install();
        crate::state::test_platform::set_event_loop_proxy(true);
        let (root, engine) = integration_engine("live");
        let coordinator = open_journal(&engine, Vec::new());
        let g = crate::state::gui_for_test(engine, Some(coordinator.clone()));
        let _release = ReleaseDialog(&g);
        discover_and_tick(&g);
        assert!(open_tx(&g).is_none());
        assert!(g.integration_ui.borrow().window.is_none());
        let mut intent = intent("http://127.0.0.1:1/report.pdf", None, Some(2_000_013));
        intent.validate_and_normalize().unwrap();
        let reply = coordinator
            .prepare(CALLER, "tx-live", intent, true)
            .unwrap();
        assert_eq!(reply.status, IntegrationStatus::Prepared);
        discover_and_tick(&g);
        assert_eq!(open_tx(&g).as_deref(), Some("tx-live"));
        assert!(g.integration_ui.borrow().window.is_some());
        tick(&g);
        assert_eq!(open_tx(&g).as_deref(), Some("tx-live"));
        let _ = std::fs::remove_dir_all(root);
    }

    /// Ask-before-capture (0.7.0 gap, RULING A): with `ask` off the head
    /// is auto-committed with the dialog-default decision - no window, no
    /// presentation scheduling needed - and the queue keeps advancing.
    /// With `ask` on, the dialog opens as before and nothing commits.
    #[test]
    fn ask_off_commits_the_head_without_a_dialog() {
        crate::state::test_platform::install();
        let (root, engine) = integration_engine("ask-off");
        let coordinator = open_journal(&engine, Vec::new());
        let mut settings = engine.settings();
        settings.capture.ask = false;
        engine.save_settings(settings).unwrap();
        let g = crate::state::gui_for_test(engine.clone(), Some(coordinator.clone()));
        let _release = ReleaseDialog(&g);
        let mut first = intent(
            "http://127.0.0.1:1/archive.zip",
            Some("Archive.zip"),
            Some(9_000_001),
        );
        first.validate_and_normalize().unwrap();
        coordinator
            .prepare(CALLER, "tx-ask-off", first, true)
            .unwrap();
        let mut second = intent(
            "http://127.0.0.1:1/notes.pdf",
            Some("notes.pdf"),
            Some(9_000_002),
        );
        second.validate_and_normalize().unwrap();
        coordinator.prepare(CALLER, "tx-two", second, true).unwrap();
        // Auto-commit does not wait on presentation scheduling.
        crate::state::test_platform::set_event_loop_proxy(false);
        discover_and_tick(&g);
        let head = coordinator.query(CALLER, "tx-ask-off").unwrap();
        assert_eq!(
            head.status,
            IntegrationStatus::Committed,
            "a live head commits silently when ask is off"
        );
        assert!(head.task_ref.is_some(), "the commit materializes a task");
        assert!(open_tx(&g).is_none(), "auto-commit never opens a row");
        assert!(g.integration_ui.borrow().window.is_none());
        discover_and_tick(&g);
        assert_eq!(
            coordinator.query(CALLER, "tx-two").unwrap().status,
            IntegrationStatus::Committed,
            "the next head auto-commits on the next tick"
        );
        assert!(g.integration_ui.borrow().window.is_none());
        // Flip ask back on: the dialog path, unchanged.
        let mut settings = engine.settings();
        settings.capture.ask = true;
        engine.save_settings(settings).unwrap();
        let mut third = intent(
            "http://127.0.0.1:1/setup.exe",
            Some("setup.exe"),
            Some(9_000_003),
        );
        third.validate_and_normalize().unwrap();
        coordinator
            .prepare(CALLER, "tx-three", third, true)
            .unwrap();
        crate::state::test_platform::set_event_loop_proxy(true);
        discover_and_tick(&g);
        assert_eq!(open_tx(&g).as_deref(), Some("tx-three"));
        assert!(g.integration_ui.borrow().window.is_some());
        assert_eq!(
            coordinator.query(CALLER, "tx-three").unwrap().status,
            IntegrationStatus::Prepared,
            "ask on never commits without the user"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// The auto-commit decision is the dialog-default decision: category
    /// routing from settings, the remembered folder for the inferred
    /// category, and a sanitized filename.
    #[test]
    fn dialog_default_decision_matches_the_dialog_start() {
        let (root, engine) = integration_engine("ask-decision");
        let mut settings = engine.settings();
        // The decision builder follows the setting the dialog follows.
        settings.auto_categorize = true;
        settings.categories = Some(vec![CategoryRule {
            id: "work".into(),
            folder: "Work".into(),
            suffixes: vec![".zip".into()],
        }]);
        settings.remember_dir_by_category.insert(
            "work".into(),
            root.join("memo").to_string_lossy().into_owned(),
        );
        engine.save_settings(settings).unwrap();
        let build = |tx: &str, url: &str, hint: &str| DiscoveryEntry {
            caller: CALLER.into(),
            tx: tx.into(),
            intent: Some(intent(url, Some(hint), None)),
            created_at_ms: usagi::util::now_millis(),
            expires_at_ms: Some(usagi::util::now_millis() + 600_000),
            expired: false,
            context_expected: false,
        };
        let decision = dialog_default_decision(
            &engine.settings(),
            &build("d1", "http://127.0.0.1:1/pkg.zip", "pkg.zip"),
        );
        assert_eq!(decision.dest_dir, root.join("memo").to_string_lossy());
        assert_eq!(decision.filename, "pkg.zip");
        assert!(!decision.start_paused);
        // No remembered folder: the category's own folder routes it.
        let mut settings = engine.settings();
        settings.remember_dir_by_category.clear();
        engine.save_settings(settings).unwrap();
        let decision = dialog_default_decision(
            &engine.settings(),
            &build("d2", "http://127.0.0.1:1/pkg.zip", "pkg.zip"),
        );
        assert_eq!(
            decision.dest_dir,
            display_path(&engine.settings().download_dir().join("Work"))
        );
        // A name that matches no rule lands in the download root.
        let decision = dialog_default_decision(
            &engine.settings(),
            &build("d3", "http://127.0.0.1:1/page", "page "),
        );
        assert_eq!(
            decision.dest_dir,
            display_path(&engine.settings().download_dir())
        );
        assert_eq!(decision.filename, "page");
        let _ = std::fs::remove_dir_all(root);
    }

    /// DLG1 AC-DLG-LAYOUT: no segmented control, no inline quick-open,
    /// no Add button; category row under Save to, Cancel | Download
    /// footer. Renders the live dialog offscreen in English and
    /// Vietnamese; UDM_U3_RENDER_DIR saves both frames as PNG evidence.
    #[test]
    fn dlg1_layout_renders_in_english_and_vietnamese() {
        let slint_source = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("ui")
                .join("integration.slint"),
        )
        .unwrap();
        for gone in [
            "use-category",
            "quick-open",
            "add-paused",
            r#"label: I18n.tr("Add");"#,
            "Starts paused in UDM",
        ] {
            assert!(!slint_source.contains(gone), "DLG1 removes {gone}");
        }
        for present in [
            "preferred-height: 540px;",
            "min-width: 240px;",
            "Glyphs.link",
            "empty-category-folder",
            "filename-field.focus-input()",
            r#"label: I18n.tr("Download");"#,
            r#"label: I18n.tr("Cancel");"#,
        ] {
            assert!(slint_source.contains(present), "DLG1 needs {present}");
        }
        // File name first, then Save to, then the category row.
        let filename = slint_source.find("filename-field :=").unwrap();
        let save_to = slint_source.find("DialogPathPicker {").unwrap();
        let category = slint_source
            .find("selected: i == root.category-index;")
            .unwrap();
        assert!(filename < save_to && save_to < category);

        crate::state::test_platform::install();
        crate::state::test_platform::set_event_loop_proxy(true);
        let (root, engine) = integration_engine("u3hint");
        let coordinator = open_journal(&engine, Vec::new());
        let g = crate::state::gui_for_test(engine, Some(coordinator.clone()));
        let _release = ReleaseDialog(&g);
        let mut intent = intent("http://127.0.0.1:1/report.pdf", None, Some(2_000_013));
        intent.validate_and_normalize().unwrap();
        coordinator.prepare(CALLER, "tx-u3", intent, true).unwrap();
        discover_and_tick(&g);
        assert_eq!(open_tx(&g).as_deref(), Some("tx-u3"));
        let ui = g.integration_ui.borrow().window.clone().unwrap();
        let window = crate::state::test_platform::latest_window();
        let (width, height) = (560u32, 540u32);
        window.set_size(slint::PhysicalSize::new(width, height));
        let mut frames = Vec::new();
        for language in [0, 1] {
            ui.set_language_index(language);
            ui.invoke_apply_appearance();
            window.request_redraw();
            let mut pixels = vec![slint::Rgb8Pixel::default(); (width * height) as usize];
            assert!(window.draw_if_needed(|renderer| {
                renderer.render(&mut pixels, width as usize);
            }));
            if let Some(dir) = std::env::var_os("UDM_U3_RENDER_DIR") {
                let dir = std::path::PathBuf::from(dir);
                std::fs::create_dir_all(&dir).unwrap();
                let bytes: Vec<_> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
                image::save_buffer(
                    dir.join(if language == 0 {
                        "u3-integration-en.png"
                    } else {
                        "u3-integration-vi.png"
                    }),
                    &bytes,
                    width,
                    height,
                    image::ColorType::Rgb8,
                )
                .unwrap();
            }
            frames.push(pixels);
        }
        assert_ne!(frames[0], frames[1], "English and Vietnamese frames differ");
        drop(ui);
        let _ = std::fs::remove_dir_all(root);
    }

    /// U4 characterization: with no remembered folders, a zip integration
    /// routes to the category folder and a commit only updates the
    /// recent-directory list.
    ///
    /// Pre-existing quirk pinned here: Slint runs `changed` handlers at
    /// `show()` (ensure_tree_instantiated), after `paint` has cleared
    /// `suppress_dir`. So the `changed dir-text` handler fires unsuppressed
    /// on first show and writes the painted preview dir back through
    /// `note_dir_edit`, leaving `dir_override == true` with `manual_dir`
    /// equal to the routed preview. The destination is unchanged; U4 must
    /// not disturb this.
    #[test]
    fn zip_open_routes_by_category_without_remembered_folder() {
        crate::state::test_platform::install();
        crate::state::test_platform::set_event_loop_proxy(true);
        let (root, engine) = integration_engine("u4char");
        let mut settings = engine.settings();
        settings.auto_categorize = true;
        settings.categories = Some(vec![CategoryRule {
            id: "compressed".to_string(),
            folder: "Compressed".to_string(),
            suffixes: vec![".zip".to_string()],
        }]);
        engine.save_settings(settings).unwrap();
        let coordinator = open_journal(&engine, Vec::new());
        let g = crate::state::gui_for_test(engine.clone(), Some(coordinator.clone()));
        let _release = ReleaseDialog(&g);
        let mut intent = intent("http://127.0.0.1:1/pack.zip", None, Some(2_000_013));
        intent.validate_and_normalize().unwrap();
        coordinator
            .prepare(CALLER, "tx-char", intent, true)
            .unwrap();
        discover_and_tick(&g);
        assert_eq!(open_tx(&g).as_deref(), Some("tx-char"));
        let download_root = engine.settings().download_dir();
        let expected = display_path(&download_root.join("Compressed"));
        {
            let ui = g.integration_ui.borrow();
            assert_eq!(ui.draft.category_id.as_deref(), Some("compressed"));
            assert_eq!(
                ui.draft.preview(&download_root, &ui.rules).dest_dir,
                expected
            );
            // Show-time write-back (see test doc): the routed preview is
            // re-noted as a manual override of the same value.
            assert!(ui.draft.dir_override);
            assert_eq!(ui.draft.manual_dir, expected);
        }
        submit(&g);
        assert_eq!(
            coordinator.query(CALLER, "tx-char").unwrap().status,
            IntegrationStatus::Committed
        );
        // remember_dir uses the async update_settings queue; wait for the
        // supervisor to apply it before reading the recent list back.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let recent = loop {
            let recent = engine.settings().recent_download_dirs;
            if !recent.is_empty() || std::time::Instant::now() >= deadline {
                break recent;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        assert_eq!(recent.first().map(String::as_str), Some(expected.as_str()));
        let _ = std::fs::remove_dir_all(root);
    }

    /// U4 rig: a checked commit stores the confirmed folder for the category,
    /// and the next integration of that category preselects it with the checkbox
    /// reset to off.
    #[test]
    fn checked_commit_remembers_folder_and_next_zip_preselects_it() {
        crate::state::test_platform::install();
        crate::state::test_platform::set_event_loop_proxy(true);
        let (root, engine) = integration_engine("u4rem");
        let mut settings = engine.settings();
        settings.auto_categorize = true;
        settings.categories = Some(vec![CategoryRule {
            id: "compressed".to_string(),
            folder: "Compressed".to_string(),
            suffixes: vec![".zip".to_string()],
        }]);
        engine.save_settings(settings).unwrap();
        let coordinator = open_journal(&engine, Vec::new());
        let g = crate::state::gui_for_test(engine.clone(), Some(coordinator.clone()));
        let _release = ReleaseDialog(&g);
        let mut intent1 = intent("http://127.0.0.1:1/pack.zip", None, Some(2_000_013));
        intent1.validate_and_normalize().unwrap();
        coordinator
            .prepare(CALLER, "tx-rem1", intent1, true)
            .unwrap();
        discover_and_tick(&g);
        assert_eq!(open_tx(&g).as_deref(), Some("tx-rem1"));
        let download_root = engine.settings().download_dir();
        let expected = display_path(&download_root.join("Compressed"));
        // The checkbox starts off for every integration.
        assert!(!g.integration_ui.borrow().remember_dir);
        // Check it through the real callback handler.
        window(&g).unwrap().invoke_remember_dir_toggled(true);
        assert!(g.integration_ui.borrow().remember_dir);
        submit(&g);
        assert_eq!(
            coordinator.query(CALLER, "tx-rem1").unwrap().status,
            IntegrationStatus::Committed
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let stored = loop {
            let map = engine.settings().remember_dir_by_category;
            if map.get("compressed").is_some() || std::time::Instant::now() >= deadline {
                break map;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        assert_eq!(
            stored.get("compressed").map(String::as_str),
            Some(expected.as_str())
        );
        // A second zip preselects the remembered folder; the checkbox is off.
        let mut intent2 = intent("http://127.0.0.1:1/other.zip", None, Some(3_000_017));
        intent2.validate_and_normalize().unwrap();
        coordinator
            .prepare(CALLER, "tx-rem2", intent2, true)
            .unwrap();
        discover_and_tick(&g);
        assert_eq!(open_tx(&g).as_deref(), Some("tx-rem2"));
        {
            let ui = g.integration_ui.borrow();
            assert!(!ui.remember_dir);
            assert_eq!(ui.draft.category_id.as_deref(), Some("compressed"));
            assert!(ui.draft.dir_override);
            assert_eq!(ui.draft.manual_dir, expected);
            assert_eq!(
                ui.draft.preview(&download_root, &ui.rules).dest_dir,
                expected
            );
        }
        assert_eq!(window(&g).unwrap().get_dir_text().to_string(), expected);
        let _ = std::fs::remove_dir_all(root);
    }

    /// U4 rig: an unchecked commit (the default) writes no remembered folder,
    /// while the recent-directory list still updates as before.
    #[test]
    fn unchecked_commit_writes_no_remembered_folder() {
        crate::state::test_platform::install();
        crate::state::test_platform::set_event_loop_proxy(true);
        let (root, engine) = integration_engine("u4off");
        let mut settings = engine.settings();
        settings.auto_categorize = true;
        settings.categories = Some(vec![CategoryRule {
            id: "compressed".to_string(),
            folder: "Compressed".to_string(),
            suffixes: vec![".zip".to_string()],
        }]);
        engine.save_settings(settings).unwrap();
        let coordinator = open_journal(&engine, Vec::new());
        let g = crate::state::gui_for_test(engine.clone(), Some(coordinator.clone()));
        let _release = ReleaseDialog(&g);
        let mut intent = intent("http://127.0.0.1:1/pack.zip", None, Some(2_000_013));
        intent.validate_and_normalize().unwrap();
        coordinator.prepare(CALLER, "tx-off", intent, true).unwrap();
        discover_and_tick(&g);
        let download_root = engine.settings().download_dir();
        let expected = display_path(&download_root.join("Compressed"));
        assert!(!g.integration_ui.borrow().remember_dir);
        submit(&g);
        assert_eq!(
            coordinator.query(CALLER, "tx-off").unwrap().status,
            IntegrationStatus::Committed
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let recent = loop {
            let recent = engine.settings().recent_download_dirs;
            if !recent.is_empty() || std::time::Instant::now() >= deadline {
                break recent;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        assert_eq!(recent.first().map(String::as_str), Some(expected.as_str()));
        assert!(engine.settings().remember_dir_by_category.is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    /// U4 rig: an unchecked commit to a different folder leaves an existing
    /// remembered entry untouched (no overwrite when the box is off).
    #[test]
    fn unchecked_commit_keeps_existing_remembered_folder() {
        crate::state::test_platform::install();
        crate::state::test_platform::set_event_loop_proxy(true);
        let (root, engine) = integration_engine("u4keep");
        let download_root = engine.settings().download_dir();
        let existing = display_path(&download_root.join("Existing"));
        let other = display_path(&download_root.join("Other"));
        let mut settings = engine.settings();
        settings.auto_categorize = true;
        settings.categories = Some(vec![CategoryRule {
            id: "compressed".to_string(),
            folder: "Compressed".to_string(),
            suffixes: vec![".zip".to_string()],
        }]);
        settings
            .remember_dir_by_category
            .insert("compressed".to_string(), existing.clone());
        engine.save_settings(settings).unwrap();
        let coordinator = open_journal(&engine, Vec::new());
        let g = crate::state::gui_for_test(engine.clone(), Some(coordinator.clone()));
        let _release = ReleaseDialog(&g);
        let mut intent = intent("http://127.0.0.1:1/pack.zip", None, Some(2_000_013));
        intent.validate_and_normalize().unwrap();
        coordinator
            .prepare(CALLER, "tx-keep", intent, true)
            .unwrap();
        discover_and_tick(&g);
        // The existing entry is preselected on open.
        assert_eq!(g.integration_ui.borrow().draft.manual_dir, existing);
        // The user picks a different folder and leaves the box unchecked.
        g.integration_ui.borrow_mut().draft.note_dir_edit(&other);
        assert!(!g.integration_ui.borrow().remember_dir);
        submit(&g);
        assert_eq!(
            coordinator.query(CALLER, "tx-keep").unwrap().status,
            IntegrationStatus::Committed
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let recent = loop {
            let recent = engine.settings().recent_download_dirs;
            if recent.first().map(String::as_str) == Some(other.as_str())
                || std::time::Instant::now() >= deadline
            {
                break recent;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        assert_eq!(recent.first().map(String::as_str), Some(other.as_str()));
        assert_eq!(
            engine
                .settings()
                .remember_dir_by_category
                .get("compressed")
                .map(String::as_str),
            Some(existing.as_str())
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// U4 rig: a checked commit remembers the folder the user actually
    /// confirmed, including a manual override that differs from the category
    /// folder.
    #[test]
    fn checked_commit_remembers_manual_override_dir() {
        crate::state::test_platform::install();
        crate::state::test_platform::set_event_loop_proxy(true);
        let (root, engine) = integration_engine("u4manual");
        let mut settings = engine.settings();
        settings.auto_categorize = true;
        settings.categories = Some(vec![CategoryRule {
            id: "compressed".to_string(),
            folder: "Compressed".to_string(),
            suffixes: vec![".zip".to_string()],
        }]);
        engine.save_settings(settings).unwrap();
        let coordinator = open_journal(&engine, Vec::new());
        let g = crate::state::gui_for_test(engine.clone(), Some(coordinator.clone()));
        let _release = ReleaseDialog(&g);
        let mut intent = intent("http://127.0.0.1:1/pack.zip", None, Some(2_000_013));
        intent.validate_and_normalize().unwrap();
        coordinator
            .prepare(CALLER, "tx-manual", intent, true)
            .unwrap();
        discover_and_tick(&g);
        let download_root = engine.settings().download_dir();
        let custom = display_path(&download_root.join("MyBundles"));
        g.integration_ui.borrow_mut().draft.note_dir_edit(&custom);
        window(&g).unwrap().invoke_remember_dir_toggled(true);
        submit(&g);
        assert_eq!(
            coordinator.query(CALLER, "tx-manual").unwrap().status,
            IntegrationStatus::Committed
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let stored = loop {
            let map = engine.settings().remember_dir_by_category;
            if map.get("compressed").is_some() || std::time::Instant::now() >= deadline {
                break map;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        assert_eq!(
            stored.get("compressed").map(String::as_str),
            Some(custom.as_str())
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// U4: the "Remember folder for this category" checkbox renders offscreen
    /// unchecked and checked in English, and checked in Vietnamese.
    /// UDM_U4_RENDER_DIR saves the three frames as PNG evidence.
    #[test]
    fn remember_checkbox_renders_unchecked_checked_and_vietnamese() {
        let slint_source = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("ui")
                .join("integration.slint"),
        )
        .unwrap();
        assert!(slint_source.contains(r#"text: I18n.tr("Remember folder for this category");"#));
        assert!(slint_source.contains("checked <=> root.remember-dir;"));
        assert_ne!(
            crate::i18n::vi("Remember folder for this category"),
            "Remember folder for this category",
            "the checkbox needs a Vietnamese entry"
        );

        crate::state::test_platform::install();
        crate::state::test_platform::set_event_loop_proxy(true);
        let (root, engine) = integration_engine("u4render");
        let mut settings = engine.settings();
        settings.auto_categorize = true;
        settings.categories = Some(vec![CategoryRule {
            id: "compressed".to_string(),
            folder: "Compressed".to_string(),
            suffixes: vec![".zip".to_string()],
        }]);
        engine.save_settings(settings).unwrap();
        let coordinator = open_journal(&engine, Vec::new());
        let g = crate::state::gui_for_test(engine.clone(), Some(coordinator.clone()));
        let _release = ReleaseDialog(&g);
        let mut intent = intent("http://127.0.0.1:1/pack.zip", None, Some(2_000_013));
        intent.validate_and_normalize().unwrap();
        coordinator.prepare(CALLER, "tx-u4", intent, true).unwrap();
        discover_and_tick(&g);
        assert_eq!(open_tx(&g).as_deref(), Some("tx-u4"));
        let ui = g.integration_ui.borrow().window.clone().unwrap();
        let window = crate::state::test_platform::latest_window();
        let (width, height) = (560u32, 500u32);
        window.set_size(slint::PhysicalSize::new(width, height));
        let render = |name: &str, frames: &mut Vec<Vec<slint::Rgb8Pixel>>| {
            // The remember Switch animates its knob and track; let the
            // animation settle so each frame shows the final state.
            std::thread::sleep(std::time::Duration::from_millis(400));
            slint::platform::update_timers_and_animations();
            window.request_redraw();
            let mut pixels = vec![slint::Rgb8Pixel::default(); (width * height) as usize];
            assert!(window.draw_if_needed(|renderer| {
                renderer.render(&mut pixels, width as usize);
            }));
            if let Some(dir) = std::env::var_os("UDM_U4_RENDER_DIR") {
                let dir = std::path::PathBuf::from(dir);
                std::fs::create_dir_all(&dir).unwrap();
                let bytes: Vec<_> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
                image::save_buffer(
                    dir.join(name),
                    &bytes,
                    width,
                    height,
                    image::ColorType::Rgb8,
                )
                .unwrap();
            }
            frames.push(pixels);
        };
        let mut frames = Vec::new();
        // English, unchecked (the default).
        ui.set_language_index(0);
        ui.invoke_apply_appearance();
        assert!(!ui.get_remember_dir());
        render("u4-integration-en-unchecked.png", &mut frames);
        // English, checked through the real handler + a repaint.
        ui.invoke_remember_dir_toggled(true);
        paint(&g);
        assert!(ui.get_remember_dir());
        render("u4-integration-en-checked.png", &mut frames);
        // Vietnamese, checked.
        ui.set_language_index(1);
        ui.invoke_apply_appearance();
        render("u4-integration-vi.png", &mut frames);
        assert_ne!(frames[0], frames[1], "unchecked and checked frames differ");
        assert_ne!(frames[1], frames[2], "English and Vietnamese frames differ");
        drop(ui);
        let _ = std::fs::remove_dir_all(root);
    }
}
