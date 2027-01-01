//! Wires the engine to the Slint UI.
//!
//! The UI thread never blocks: it polls the engine on a 150 ms timer (the
//! engine's own snapshot API is lock-free and cheap) and only shows native
//! dialogs (folder pickers) modally, which is what users expect on Windows.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel, Weak};

use usagi::category::{classify, CategoryRule};
use usagi::config::{ConflictPolicy, Settings, TransportPref};
use usagi::engine::{AddRequest, Engine, Event, TaskSnapshot};
use usagi::hash::ExpectedHash;
use usagi::integration::{Coordinator, DiscoveryEntry, RecoveryEntry};
use usagi::store::records::TaskState;
use usagi::store::UiPreferences;
use usagi::updater::{CheckKind, InstallLayout};
use usagi::util;

use crate::parity::commands::{command_state, Command};
use crate::task_actions::{caps_for_state, StripCaps};
use crate::{
    AppWindow, CategoryNav, CategoryRuleRow, EndpointRow, MenuState, StatusInfo,
    TaskRow,
};

const REFRESH_MS: u64 = 150;
const SLOW_REFRESH_MS: u64 = 2000;
pub const CHROME_WEB_STORE_URL: &str =
    "https://chromewebstore.google.com/detail/alcngbbggbcbjkbhlmampinlcioihcmm";
pub const EDGE_ADDONS_URL: &str =
    "https://microsoftedge.microsoft.com/addons/detail/icddgiofbkoggmmpbjobhhlgkklhdneh";
#[allow(dead_code)]
pub const FIREFOX_ADDONS_URL: &str =
    "https://addons.mozilla.org/en-US/firefox/addon/udm-integration/";
/// Expired-integration discovery is read on this cadence, not on every 150 ms tick.
const NOTICE_POLL: Duration = Duration::from_secs(1);

/// Sidebar status axis. Finished is the existing completed value.
const LIBRARY_ALL: i32 = 0;
/// The Downloading page: unfinished files, then those finished today.
const LIBRARY_NOW: i32 = 5;
const LIBRARY_ACTIVE: i32 = 1;
const LIBRARY_FINISHED: i32 = 2;
const LIBRARY_FAILED: i32 = 3;
/// `state != Completed`, including Failed. Not the Active predicate.
const LIBRARY_UNFINISHED: i32 = 4;

/// Virtual bucket for an empty filename or a `classify` result of `None`.
const OTHER_CATEGORY: &str = "other";

const EXPIRED_INTEGRATION_TEXT: &str =
    "A browser integration expired before it was confirmed. The file was not downloaded.";

/// Row-key separator. Transaction ids cannot contain control characters.
const NOTICE_SEP: char = '\u{1e}';

/// One snapshot reduced to the fields the list filter reads.
struct ViewTask<'a> {
    filename: &'a str,
    url: &'a str,
    state: TaskState,
    /// Finished since midnight.
    today: bool,
}

/// Global badge totals from one snapshot walk. Search does not narrow them.
struct CategoryCounts {
    by_id: BTreeMap<String, i32>,
    /// Only the finished files, for the row over the Completed page.
    finished_by_id: BTreeMap<String, i32>,
    total: i32,
    finished: i32,
    unfinished: i32,
}

/// Classify cache: filename plus a fingerprint of the effective rules.
struct CategoryCache {
    fingerprint: u64,
    by_filename: HashMap<String, String>,
    /// Classifications performed on a cache miss. Tests assert the one-pass bound.
    #[allow(dead_code)]
    misses: u64,
}

impl CategoryCache {
    fn new() -> Self {
        CategoryCache {
            // Not a real fingerprint, so the first ruleset always installs itself.
            fingerprint: u64::MAX,
            by_filename: HashMap::new(),
            misses: 0,
        }
    }
}

/// One expired integration the All view may show. Not an engine task.
#[derive(Clone)]
struct ExpiredNotice {
    caller: String,
    tx: String,
    url: String,
    filename: String,
    size_hint: Option<u64>,
    at_ms: i64,
}

/// Everything the event loop needs.
pub struct Gui {
    pub engine: Arc<Engine>,
    pub tasks: Rc<VecModel<TaskRow>>,
    /// GUI session only. Never persisted to engine/redb.
    pub selection: RefCell<crate::selection::SelectionState>,
    /// System tray handle (Phase 2). `None` when tray creation failed or
    /// on platforms without a tray implementation yet.
    pub tray: RefCell<Option<crate::tray::Tray>>,
    /// Download-finished toasts (Action Center); the tray balloon is the
    /// fallback when a toast cannot be shown.
    pub toaster: RefCell<Box<dyn crate::toast::Toaster>>,
    pub endpoints: Rc<VecModel<EndpointRow>>,
    pub ui: Weak<AppWindow>,
    slow: RefCell<Instant>,
    toast_until: RefCell<Instant>,
    /// G2: the Add form's destination *intent*, tracked separately from the
    /// displayed string (contract section 2). `true` only when the user
    /// actually typed or browsed a folder; an untouched field or one the
    /// form pre-filled stays `false` and submits as `dest_dir: None`.
    pub add_dir_explicit: RefCell<bool>,
    /// The `Referer` of links that came from a page, by address, while they
    /// stand on the Add page.
    add_referrers: RefCell<HashMap<String, String>>,
    /// G3 tray summary throttle: when the summary was last pushed to the
    /// tray, and the content key that was pushed (identical content is
    /// not re-sent).
    pub tray_summary_at: RefCell<Instant>,
    pub tray_summary_key: RefCell<String>,
    /// G3 minimise-to-tray watcher: true once the current minimised
    /// episode has been converted into a tray hide, so the poll does not
    /// repeat it until the window is restored and minimised again.
    pub minimized_seen: RefCell<bool>,
    /// L4: last trustworthy normal rect, snapshotted before any
    /// tray hide and refreshed on poll ticks while on-screen. Tray
    /// Show restores to this via SetWindowPos before Slint show;
    /// placement state alone is clobbered by showing first.
    pub last_normal_rect: RefCell<Option<crate::win32_theme::WindowRect>>,
    /// Restore-repaint guard: the previous poll tick's minimised state,
    /// and how many full-repaint pulses are still owed after the window
    /// becomes visible again (see repaint_guard).
    pub was_minimized: RefCell<bool>,
    pub repaint_pulses: RefCell<u8>,
    /// G3 popup: the lazily created downloads popup window and whether it
    /// is currently open. Refreshed only while open, from tray_poll.
    pub popup: RefCell<Option<crate::PopupWindow>>,
    pub popup_open: RefCell<bool>,
    /// Work area (physical px) of the monitor the popup was opened
    /// from, captured at open time; placement clamps inside it so the
    /// popup can never straddle two monitors.
    pub popup_area: RefCell<Option<(i32, i32, i32, i32)>>,
    pub auto_open_seen: RefCell<BTreeSet<u64>>,
    pub popup_anchor: RefCell<Option<crate::tray::ClickAnchor>>,
    /// Unit 2: the tray click that opened the popover, shared with the
    /// native focus-loss closure (an Arc so the closure stays Send; the
    /// anchor itself lives on the UI thread).
    pub popup_icon: std::sync::Arc<std::sync::Mutex<Option<crate::tray::ClickAnchor>>>,
    /// G5-closing: the live integration coordinator, when one is serving.
    /// Recovery rows stay read-only. The integration dialog commits and
    /// discards through this same instance, and it does not hold the
    /// coordinator lock while the user or a probe is waiting.
    pub integration: RefCell<Option<Arc<Coordinator>>>,
    /// Dialog queue and the independent confirmation window.
    pub integration_ui: RefCell<crate::integration_dialog::DialogSession>,
    /// Per-download detail windows. Session only: closing one does not
    /// cancel the task, and a restart does not reopen them.
    pub detail: RefCell<crate::detail_window::DetailSession>,
    /// A1 manual detail windows, keyed by task id. Separate bookkeeping from
    /// the browser association book above: an explicit Show details command
    /// opens one, and closing it needs a new command to come back.
    pub manual_detail: RefCell<crate::detail_manual::ManualSession>,
    /// A5 quick-add draft dialog. One at a time; session only, never
    /// persisted. Start/Later admit through the reviewed draft path.
    pub quick_add: RefCell<crate::quick_add::QuickAddSession>,
    /// A1 Ctrl-F: set when the command had to switch to the task list first.
    /// The filter band is a conditional element, so it does not exist yet at
    /// command time; the next poll re-issues the focus token once it does.
    pub(crate) queue_page: RefCell<crate::queue_page::Shown>,
    pub(crate) after_done: RefCell<crate::after_done::AfterDone>,
    /// No download of the last session waits for an answer any more.
    pub(crate) carried_on: std::cell::Cell<bool>,
    pub(crate) unpacker: RefCell<crate::unpack::Unpacker>,
    pub(crate) taskbar: RefCell<crate::taskbar::Button>,
    pub(crate) land: RefCell<crate::land::Land>,
    pub(crate) speeds: RefCell<crate::classic::Speeds>,
    /// Clicks on notifications, from the COM thread.
    pub(crate) toast_clicks: std::sync::mpsc::Receiver<crate::toast::Click>,
    /// Browser integration (items 1-3): the data root the browser
    /// rows read (registry keys, journal, manifests); the browsers
    /// the startup repair could not repoint (their rows show the
    /// registration-broken fault); and the poll throttle for the
    /// row refresh.
    pub paths: usagi::Paths,
    pub browser_broken: RefCell<Vec<String>>,
    browser_refresh_at: RefCell<Instant>,
    /// In-flight register/unregister. The spawn waits on UDM-host; doing
    /// that on the UI thread froze the window. The timer drains the
    /// channel. One toggle at a time. `browser_toggle_target` is the
    /// browser whose switch the row refresh must not overwrite.
    browser_toggle_rx: RefCell<Option<std::sync::mpsc::Receiver<BrowserToggleDone>>>,
    browser_toggle_busy: Cell<bool>,
    browser_toggle_target: RefCell<Option<String>>,
    /// Wiring W2: the install layout the updater surface acts on (None
    /// when the executable's directory is unknown), the single-flight
    /// guard for the background check thread, and the relaunch request
    /// the Apply flow raises before quitting the event loop.
    pub update_layout: Option<InstallLayout>,
    pub update_check_running: Arc<AtomicBool>,
    pub relaunch_after_apply: Arc<AtomicBool>,
    /// Autocheck window: the single 6-hour clock and the one-shot startup
    /// flag, plus the poll bookkeeping that recognises the first ready
    /// evaluation and the OFF->ON flip (see `UpdateSchedule`).
    pub update_schedule: RefCell<UpdateSchedule>,
    /// The previous poll's single-flight guard value, so the poll can spot
    /// a check completion (running true->false) and recompute the tray
    /// badge. The completion closure cannot touch the tray itself: the GUI
    /// handle is not `Send`.
    pub was_check_running: RefCell<bool>,
    /// The version a check found newer than this build this session,
    /// shared with the check/apply worker threads (the GUI handle
    /// itself is not `Send`). `None` until a check reports one.
    pub update_offered: Arc<std::sync::Mutex<Option<String>>>,
    /// Single-flight guard for the download+install worker.
    pub update_apply_running: Arc<AtomicBool>,
    /// The setup window of an update in progress, or of one that failed.
    update_window: RefCell<Option<crate::setup::update::UpdateWindow>>,
    /// The last manual check failed. Shared with the check worker (the GUI
    /// handle is not `Send`); the popover's error state reads it. The
    /// automatic path stays silent by design and never writes it.
    pub update_check_failed: Arc<AtomicBool>,
    /// How the last check of either kind ended; it decides when the next one is due.
    update_last_failed: Arc<AtomicBool>,
    /// CATEGORIES sidebar rows: All, each effective rule, Finished, Unfinished.
    pub category_nav: Rc<VecModel<CategoryNav>>,
    /// Settings category-editor rows: one per effective rule, in rule order.
    category_rules: Rc<VecModel<CategoryRuleRow>>,
    /// Filename → category id. Cleared when the effective rules change.
    category_cache: RefCell<CategoryCache>,
    /// Session dismissals of expired-integration notices, keyed by (caller, tx).
    /// In memory only: a restart shows the notice again.
    notice_dismissed: RefCell<BTreeSet<(String, String)>>,
    notice_cache: RefCell<Vec<ExpiredNotice>>,
    notice_polled_at: RefCell<Instant>,
    /// A3: the persisted column layout + sort projection (presentation only).
    /// Loaded from the store at startup and reconciled against the shipped
    /// columns. refresh() applies `sort` to the display vector, never to
    /// engine admission order; widths/visibility are pushed to the Slint view.
    pub ui_prefs: RefCell<UiPreferences>,
    /// A4 clipboard intake: the opt-in monitor (bounded in-memory dedup keys
    /// only, never raw clipboard text), the Windows listener handle and the
    /// channel refresh drains. Session state; the durable opt-in lives in the
    /// store's additive intake key. Off by default; reads only after enable.
    pub clipboard: RefCell<crate::parity::clipboard::ClipboardMonitor>,
    clipboard_listener: RefCell<Option<crate::parity::clipboard::native::Listener>>,
    clipboard_rx: RefCell<Option<std::sync::mpsc::Receiver<String>>>,
    /// A4 floating drop target: explicit open/close, URL-text intake only.
    pub drop_target: RefCell<crate::drop_target::DropTargetSession>,
    /// A6 batch builder: explicit open from the Add view, whole-plan review.
    pub batch: RefCell<crate::batch::BatchSession>,
    /// W4 kit frame binding timers, one per bound window. Kept for the
    /// session: windows are session-lived or retired-kept, and dropping
    /// a timer would unbind its frame state feed.
    pub frame_timers: RefCell<Vec<slint::Timer>>,
}

/// The automatic-check window. There is one clock instant (`clock_base`,
/// the start of the current 6-hour window) and one `startup_pending` flag;
/// the due decision is the pure [`update_check_due`] function. `armed` and
/// `last_on` are not a second clock: they let [`UpdateSchedule::observe`]
/// recognise the two events that rewrite `clock_base` without a check
/// starting — the first ready evaluation and an OFF->ON flip.
pub struct UpdateSchedule {
    pub clock_base: Instant,
    pub startup_pending: bool,
    armed: bool,
    last_on: bool,
    /// Checks that failed one after another.
    failures: usize,
}

/// The periodic check interval: every 6 hours while the app runs.
const CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

/// After a failed check the next ones come sooner, then every 6 hours again.
const CHECK_AGAIN: [Duration; 3] = [
    Duration::from_secs(60),
    Duration::from_secs(5 * 60),
    Duration::from_secs(30 * 60),
];

/// Pure due decision. A check is due only when checks resolve ON, nothing
/// is in flight, and either the one-shot startup check is still owed or a
/// full `interval` has elapsed since `clock_base`.
pub(crate) fn update_check_due(
    now: Instant,
    clock_base: Instant,
    interval: Duration,
    startup_pending: bool,
    running: bool,
    resolved_on: bool,
) -> bool {
    resolved_on && !running && (startup_pending || now.duration_since(clock_base) >= interval)
}

impl UpdateSchedule {
    fn new(now: Instant) -> Self {
        UpdateSchedule {
            clock_base: now,
            startup_pending: false,
            armed: false,
            last_on: false,
            failures: 0,
        }
    }

    /// Poll observation. The first ready evaluation arms the clock and sets
    /// the startup flag to the resolved state at that moment. An OFF->ON
    /// flip rewrites the clock to now and leaves the startup flag alone:
    /// enabling starts the 6-hour window, it never fires a check by itself.
    fn observe(&mut self, now: Instant, resolved_on: bool) {
        if !self.armed {
            self.armed = true;
            self.clock_base = now;
            self.startup_pending = resolved_on;
        } else if !self.last_on && resolved_on {
            self.clock_base = now;
        }
        self.last_on = resolved_on;
    }

    /// Any check start (manual, startup or periodic) rewrites the clock to
    /// the start instant and consumes the one-shot startup flag.
    fn note_check_start(&mut self, now: Instant) {
        self.clock_base = now;
        self.startup_pending = false;
    }

    fn note_check_end(&mut self, failed: bool) {
        self.failures = if failed { self.failures + 1 } else { 0 };
    }

    /// From the start of the last check to the next.
    fn interval(&self) -> Duration {
        self.failures
            .checked_sub(1)
            .and_then(|nth| CHECK_AGAIN.get(nth))
            .copied()
            .unwrap_or(CHECK_INTERVAL)
    }

    fn due(&self, now: Instant, running: bool, resolved_on: bool) -> bool {
        update_check_due(
            now,
            self.clock_base,
            self.interval(),
            self.startup_pending,
            running,
            resolved_on,
        )
    }
}

pub fn setup(
    ui: &AppWindow,
    engine: Arc<Engine>,
    integration: Option<Arc<Coordinator>>,
    start_hidden: bool,
    startup_notice: Option<String>,
    update_layout: Option<InstallLayout>,
    relaunch_after_apply: Arc<AtomicBool>,
) -> Rc<Gui> {
    ui.global::<crate::I18n>().on_translate(|key, language| {
        if language == 1 {
            crate::i18n::vi(key.as_str()).into()
        } else {
            key
        }
    });
    let tasks = Rc::new(VecModel::<TaskRow>::default());
    let endpoints = Rc::new(VecModel::<EndpointRow>::default());
    let category_nav = Rc::new(VecModel::<CategoryNav>::default());
    let category_rules = Rc::new(VecModel::<CategoryRuleRow>::default());
    ui.set_tasks(ModelRc::from(tasks.clone()));
    ui.set_endpoints(ModelRc::from(endpoints.clone()));
    ui.set_category_nav(ModelRc::from(category_nav.clone()));
    ui.set_set_category_rules(ModelRc::from(category_rules.clone()));
    ui.set_version_text(SharedString::from(env!("CARGO_PKG_VERSION")));
    ui.set_http3_available(engine.net().http3_available());

    let gui = Rc::new(Gui {
        engine: engine.clone(),
        tasks: tasks.clone(),
        selection: RefCell::new(crate::selection::SelectionState::default()),
        tray: RefCell::new(crate::tray::Tray::new(crate::look::speaks_vietnamese(
            &engine.settings(),
        ))),
        toaster: RefCell::new(Box::new(crate::toast::SystemToaster::new(
            engine.paths().root.clone(),
        ))),
        endpoints: endpoints.clone(),
        ui: ui.as_weak(),
        slow: RefCell::new(Instant::now() - Duration::from_millis(SLOW_REFRESH_MS)),
        toast_until: RefCell::new(Instant::now()),
        add_dir_explicit: RefCell::new(false),
        add_referrers: RefCell::default(),
        tray_summary_at: RefCell::new(Instant::now() - Duration::from_secs(2)),
        tray_summary_key: RefCell::new(String::new()),
        minimized_seen: RefCell::new(false),
        last_normal_rect: RefCell::new(None),
        was_minimized: RefCell::new(false),
        repaint_pulses: RefCell::new(0),
        popup: RefCell::new(None),
        popup_open: RefCell::new(false),
        popup_area: RefCell::new(None),
        auto_open_seen: RefCell::new(
            engine
                .snapshot()
                .iter()
                .filter(|s| s.state == TaskState::Completed)
                .map(|s| s.id)
                .collect(),
        ),
        popup_anchor: RefCell::new(None),
        popup_icon: std::sync::Arc::new(std::sync::Mutex::new(None)),
        integration: RefCell::new(integration),
        integration_ui: RefCell::new(crate::integration_dialog::DialogSession::default()),
        detail: RefCell::new(crate::detail_window::DetailSession::default()),
        manual_detail: RefCell::new(crate::detail_manual::ManualSession::default()),
        quick_add: RefCell::new(crate::quick_add::QuickAddSession::default()),
        queue_page: RefCell::default(),
        after_done: RefCell::default(),
        carried_on: Default::default(),
        unpacker: RefCell::default(),
        taskbar: RefCell::default(),
        land: RefCell::default(),
        speeds: RefCell::default(),
        toast_clicks: crate::toast::listen(),
        paths: engine.paths().clone(),
        browser_broken: RefCell::new(Vec::new()),
        browser_refresh_at: RefCell::new(Instant::now()),
        browser_toggle_rx: RefCell::new(None),
        browser_toggle_busy: Cell::new(false),
        browser_toggle_target: RefCell::new(None),
        update_layout,
        update_check_running: Arc::new(AtomicBool::new(false)),
        relaunch_after_apply,
        update_schedule: RefCell::new(UpdateSchedule::new(Instant::now())),
        was_check_running: RefCell::new(false),
        update_offered: Arc::new(std::sync::Mutex::new(None)),
        update_apply_running: Arc::new(AtomicBool::new(false)),
        update_window: RefCell::new(None),
        update_check_failed: Arc::new(AtomicBool::new(false)),
        update_last_failed: Arc::new(AtomicBool::new(false)),
        category_nav: category_nav.clone(),
        category_rules: category_rules.clone(),
        category_cache: RefCell::new(CategoryCache::new()),
        notice_dismissed: RefCell::new(BTreeSet::new()),
        notice_cache: RefCell::new(Vec::new()),
        notice_polled_at: RefCell::new(
            Instant::now()
                .checked_sub(NOTICE_POLL)
                .unwrap_or_else(Instant::now),
        ),
        ui_prefs: RefCell::new(initial_ui_prefs(&engine)),
        clipboard: RefCell::new(crate::parity::clipboard::ClipboardMonitor::default()),
        clipboard_listener: RefCell::new(None),
        clipboard_rx: RefCell::new(None),
        drop_target: RefCell::new(crate::drop_target::DropTargetSession::default()),
        batch: RefCell::new(crate::batch::BatchSession::default()),
        frame_timers: RefCell::new(Vec::new()),
    });

    // Wiring W1: a rollback at startup reconciliation surfaces its
    // notice in the first UI (design section 2.3).
    if let Some(notice) = startup_notice {
        toast(&gui, notice, true);
    }

    push_settings_to_ui(ui, &engine.settings(), gui.update_layout.as_ref());
    publish_speed_limit(ui, &engine);
    push_columns_to_ui(ui, &gui.ui_prefs.borrow());
    refresh(&gui);
    init_clipboard(&gui);
    // r3: main-window drop hook is installed COMBINED with the theme
    // hook below (single Slint slot); see os_drop::install_main_window.

    // The update offer is session state in the Yeager model: a check
    // stores nothing and no candidate is held on disk between sessions,
    // so the offer starts empty and the startup automatic check
    // re-finds a newer build within seconds when one is published.
    ui.set_update_available(false);
    refresh_update_badge(&gui);

    // G3 lifecycle: the window close button hides to the tray when the
    // setting is on and a tray exists; Exit in the tray menu always quits
    // for real. Start-with-Windows launches pass --minimized, which (with
    // the start_minimized setting composed into the Run entry by the
    // startup module) starts the app hidden in the tray.
    {
        let g_close = gui.clone();
        ui.window().on_close_requested(move || {
            let settings = g_close.engine.settings();
            if settings.close_to_tray && g_close.tray.borrow().is_some() {
                if let Some(ui) = g_close.ui.upgrade() {
                    // L4: snapshot before hide destroys placement
                    // state, same as close_main_window.
                    snapshot_normal_rect(&g_close, &ui);
                    let _ = ui.window().hide();
                }
                if let Some(tray) = g_close.tray.borrow_mut().as_mut() {
                    tray.set_visible(false);
                }
                slint::CloseRequestResponse::HideWindow
            } else {
                // 0.2.3 U1: with close-to-tray off (or no tray), the X
                // button quits the app. The event loop no longer ends
                // when the window hides, so end it explicitly; vetoing
                // the close (the old KeepWindowShown) left the button
                // dead.
                crate::life::quit("the window was closed");
                slint::CloseRequestResponse::HideWindow
            }
        });
    }
    if start_hidden {
        let _ = ui.window().hide();
        if let Some(tray) = gui.tray.borrow_mut().as_mut() {
            tray.set_visible(false);
        }
        tracing::info!("started hidden in the tray (--minimized)");
    }

    // G3 C2: re-sync the HKCU Run entry from the stored setting on every
    // start, so a portable copy moved to a new folder repairs its entry
    // on the next launch. Failure only logs; it never blocks startup.
    {
        let s = engine.settings();
        if let Err(e) = crate::startup::sync(s.start_with_windows, s.start_minimized) {
            tracing::warn!(error = %e, "start-with-windows sync failed at startup");
        }
    }

    // Browser integration item 3: portable relocation repair, from
    // the same startup call site as the Run-entry sync above, but
    // NOT gated on the autostart setting. A moved portable folder
    // repoints its HKCU host keys on the next launch; a browser the
    // repair cannot place keeps its key and shows registration-broken
    // until re-toggled.
    {
        let broken = crate::browser::repair_on_start(&gui.paths);
        if !broken.is_empty() {
            tracing::warn!(browsers = ?broken, "browser host repair could not place the exe or manifest");
        }
        *gui.browser_broken.borrow_mut() = broken;
    }
    refresh_browser_rows(&gui);

    // G3 C1: the sidebar popup choice.
    let g = gui.clone();
    ui.on_show_popup(move || toggle_popup(&g));

    wire_appearance_changed(ui, &gui);

    // r3 fix: ONE combined winit hook for drops + theme (Slint keeps a
    // single `on_winit_window_event` slot; separate installs overwrote).
    let g = gui.clone();
    crate::os_drop::install_main_window(ui, move |os_dark| {
        let Some(ui) = g.ui.upgrade() else { return };
        if resolve_auto_theme_with(&ui, &g.engine.settings(), os_dark) {
            refresh(&g);
        }
    });

    let g = gui.clone();
    ui.on_fit_column(move |column| {
        let Some(ui) = g.ui.upgrade() else {
            return 100.0;
        };
        let (title, font_size) = match column {
            0 => ("Name", 13.0),
            1 => ("Size", 12.0),
            2 => ("Status", 11.0),
            3 => ("Added", 12.0),
            _ => return 100.0,
        };
        ui.set_measure_font_size(11.0);
        ui.set_measure_numeric(false);
        ui.set_measure_text(ui.invoke_translate(title.into()));
        let mut width = ui.get_measured_text_width();
        // Numeric cells and the auto-fit ruler must use the same fixed advances.
        // Header labels stay in the regular UI family.
        ui.set_measure_font_size(font_size);
        ui.set_measure_numeric(matches!(column, 1 | 3));
        // Fit every row in the current filtered model, including rows outside
        // the viewport. Work is performed on demand, never on progress ticks.
        for row in g.tasks.iter() {
            let texts: &[&str] = match column {
                0 => &[row.name.as_str()],
                1 => &[row.total_text.as_str(), row.received_text.as_str()],
                2 => &[row.state_label.as_str()],
                3 => &[row.created_text.as_str()],
                _ => &[],
            };
            for text in texts {
                ui.set_measure_text(if column == 2 {
                    ui.invoke_translate((*text).into())
                } else {
                    (*text).into()
                });
                width = width.max(ui.get_measured_text_width());
            }
        }
        // Status holds the settled capsule (28px of dot and padding) or the
        // percent beside the speed while bytes move, whichever is wider.
        width + if column == 2 { 60.0 } else { 24.0 }
    });

    // A3: header left-click cycles the sort projection (none/asc/desc); a
    // divider drag/auto-fit persists a fixed width; the chooser toggles a
    // column; restore-default resets the layout. Each persists to redb.
    let g = gui.clone();
    ui.on_sort_column(move |id| sort_column(&g, id.as_str()));
    let g = gui.clone();
    ui.on_resize_column(move |id, width| resize_column(&g, id.as_str(), width));
    let g = gui.clone();
    ui.on_toggle_column(move |id| toggle_column(&g, id.as_str()));
    let g = gui.clone();
    ui.on_restore_columns(move || restore_columns(&g));

    // ------------------------------------------------------------- callbacks
    let g = gui.clone();
    ui.on_pause(move |id| act_verb(&g, id as u64, TaskVerb::Pause));
    let g = gui.clone();
    ui.on_resume(move |id| act_verb(&g, id as u64, TaskVerb::Resume));
    let g = gui.clone();
    ui.on_cancel(move |id| act_verb(&g, id as u64, TaskVerb::Cancel));
    let g = gui.clone();
    ui.on_retry(move |id| act_verb(&g, id as u64, TaskVerb::Retry));
    let g = gui.clone();
    ui.on_remove(move |id| act(&g, || g.engine.remove(id as u64, false)));
    let g = gui.clone();
    ui.on_delete_file(move |id| recycle_asking(&g, id as u64));
    let g = gui.clone();
    ui.on_copy_url(move |id| copy_task_url(&g, id as u64));
    let g = gui.clone();
    ui.on_replace_link(move |id| open_replace_link(&g, id as u64));
    let g = gui.clone();
    ui.on_relink_accept(move || accept_replace_link(&g));
    let g = gui.clone();
    ui.on_open_file(move |id| open_task_file(&g, id as u64, false));
    let g = gui.clone();
    ui.on_open_folder(move |id| {
        let _ = open_task_folder(&g, id as u64);
    });

    // ------------------------------------------------------------- selection / bulk (Commit 1 + U7a)
    wire_selection_callbacks(&ui, &gui);
    let g = gui.clone();
    ui.on_strip_pause(move || {
        if let Some(id) = sole_selected(&g) {
            act_verb(&g, id, TaskVerb::Pause);
        }
    });
    let g = gui.clone();
    ui.on_strip_resume(move || {
        let Some(id) = sole_selected(&g) else { return };
        // The Resume slot is Retry only when the shared predicate says so.
        let verb = if g
            .engine
            .snapshot()
            .iter()
            .any(|task| task.id == id && caps_for_state(task.state).can_retry)
        {
            TaskVerb::Retry
        } else {
            TaskVerb::Resume
        };
        act_verb(&g, id, verb);
    });
    let g = gui.clone();
    ui.on_strip_cancel(move || {
        if let Some(id) = sole_selected(&g) {
            act_verb(&g, id, TaskVerb::Cancel);
        }
    });
    let g = gui.clone();
    ui.on_strip_remove(move || {
        if let Some(id) = sole_selected(&g) {
            act(&g, || g.engine.remove(id, false));
        }
    });
    let g = gui.clone();
    ui.on_strip_recycle(move || {
        if let Some(id) = sole_selected(&g) {
            recycle_asking(&g, id);
        }
    });
    let g = gui.clone();
    ui.on_strip_open_file(move || {
        if let Some(id) = sole_selected(&g) {
            open_task_file(&g, id, false);
        }
    });
    let g = gui.clone();
    ui.on_strip_open_folder(move || {
        if let Some(id) = sole_selected(&g) {
            let _ = open_task_folder(&g, id);
        }
    });
    let g = gui.clone();
    ui.on_strip_copy_url(move || {
        if let Some(id) = sole_selected(&g) {
            copy_task_url(&g, id);
        }
    });

    // A1 menu bar. Ids resolve through the same table that paints enablement;
    // an unknown id is dropped, never guessed at.
    let g = gui.clone();
    crate::queue_page::wire(ui, &g);
    crate::after_done::wire(ui, &g);
    crate::carry_on::wire(ui, &g);
    crate::net_page::wire(ui, &g);
    crate::land::wire(ui, &g);
    crate::classic::wire(ui);
    ui.on_menu_command(move |id| {
        if let Some(command) = Command::from_id(id.as_str()) {
            invoke_command(&g, command);
        }
    });
    let g = gui.clone();
    ui.on_find_requested(move || focus_filter(&g));
    // The shell scope must hold focus once at startup: Slint routes key events
    // by walking up from the focus item, so with nothing focused no capture
    // handler runs and Ctrl-F would be dead until the first click.
    ui.invoke_focus_root();

    let g = gui.clone();
    ui.on_add_dir_edited(move || {
        // G2: typing in the Add destination field is an explicit user
        // choice; clearing it back to empty resets to the default (None).
        let Some(ui) = g.ui.upgrade() else { return };
        *g.add_dir_explicit.borrow_mut() = !ui.get_add_dir().trim().is_empty();
        update_add_preview(&g);
    });
    let g = gui.clone();
    ui.on_add_urls_edited(move || update_add_preview(&g));
    let g = gui.clone();
    ui.on_add_from_clipboard(move || paste_into_add(&g));
    let g = gui.clone();
    ui.on_add_pick_dir(move || pick_into(&g, true));
    let g = gui.clone();
    ui.on_settings_pick_dir(move || pick_into(&g, false));

    let g = gui.clone();
    ui.on_add_submitted(move || submit_add(&g));
    let weak = Rc::downgrade(&gui);
    ui.on_quick_add_requested(move || {
        if let Some(g) = weak.upgrade() {
            crate::quick_add::open(&g);
        }
    });
    let g = gui.clone();
    ui.on_settings_saved(move || save_settings(&g));
    let g = gui.clone();
    ui.on_settings_auto_saved(move || save_settings_quiet(&g));
    let g = gui.clone();
    ui.on_settings_reset(move || {
        let defaults = Settings::default();
        if let Some(ui) = g.ui.upgrade() {
            push_settings_to_ui(&ui, &defaults, g.update_layout.as_ref());
        }
        act(&g, || g.engine.update_settings(defaults.clone()));
        // Defaults have no total speed limit.
        act(&g, || g.engine.set_speed_limit(None));
        if let Some(ui) = g.ui.upgrade() {
            publish_speed_limit(&ui, &g.engine);
        }
        toast(&g, "defaults restored".into(), false);
    });

    // A2: the category editor. New/Edit/Remove overlay only the category
    // set onto the latest live settings and persist synchronously, exactly
    // like the sidebar toggle and quick-add. Validation runs before save;
    // a failure leaves the form open with the reason and the store intact.
    let g = gui.clone();
    ui.on_set_category_new(move || open_category_editor(&g, None));
    let g = gui.clone();
    ui.on_set_category_edit(move |id| open_category_editor(&g, Some(id.as_str())));
    let g = gui.clone();
    ui.on_set_category_remove(move |id| remove_category(&g, id.as_str()));
    let g = gui.clone();
    ui.on_set_category_save(move || save_category_edit(&g));
    let g = gui.clone();
    ui.on_set_category_cancel(move || cancel_category_edit(&g));
    let g = gui.clone();
    ui.on_set_category_browse(move || browse_category_folder(&g));

    // Wiring W2 (design section 2.2): the updater surface. The checkbox
    // writes the install-base flag file directly - never through
    // Settings/engine.update_settings - and the check button is the only
    // GUI path that can open an update socket. Apply is the only GUI
    // path that swaps anything.
    let g = gui.clone();
    ui.on_set_checks_toggled(move |enabled| set_update_checks(&g, enabled));

    // A4 clipboard monitoring is an immediate opt-in like checks-toggled:
    // it arms intake and persists the choice, never waiting on Save.
    let g = gui.clone();
    ui.on_set_clipboard_monitor_toggled(move |enabled| set_clipboard_monitor(&g, enabled));

    // A4 drop target: opens only from this explicit Settings command.
    let g = gui.clone();
    ui.on_drop_target_requested(move || crate::drop_target::open(&g));

    // A6 batch builder: opens only from this explicit Add-view command.
    let g = gui.clone();
    ui.on_batch_requested(move || crate::batch::open(&g));

    // Browser integration (item 1): the toggles are immediate
    // callbacks like checks-toggled, never values waiting on Save.
    // The Install buttons only reveal the built-in guide, in .slint.
    let g = gui.clone();
    ui.on_set_browser_toggled(move |browser, enabled| {
        set_browser_toggle(&g, browser.as_str(), enabled)
    });
    let g = gui.clone();
    ui.on_set_capture_toggled(move |which, enabled| {
        set_capture_toggle(&g, which.as_str(), enabled)
    });
    let g = gui.clone();
    ui.on_set_browser_hint_dismissed(move || dismiss_browser_hint(&g));
    let g = gui.clone();
    ui.on_set_firefox_update_clicked(move || open_firefox_extension_update(&g));
    let g = gui.clone();
    ui.on_update_check_clicked(move || start_update_check(&g));
    let g = gui.clone();
    ui.on_update_apply_clicked(move || apply_update(&g));

    let g = gui.clone();
    ui.on_dismiss_notice(move |key| {
        if let Some((caller, tx)) = parse_notice_row_key(key.as_str()) {
            dismiss_expired_notice(&g, caller, tx);
        }
        refresh(&g);
    });

    let g = gui.clone();
    ui.on_clear_finished(move || {
        let done: Vec<u64> = g
            .engine
            .snapshot()
            .into_iter()
            .filter(|s| s.state == TaskState::Completed)
            .map(|s| s.id)
            .collect();
        for id in done {
            let _ = g.engine.remove(id, false);
        }
        refresh(&g);
    });

    let g = gui.clone();
    ui.on_open_data_dir(move || shell_open(&g.engine.paths().root, false));
    let g = gui.clone();
    ui.on_open_log(move || shell_open(&g.engine.paths().log_file, false));
    ui.on_open_github(move || shell_open_url("https://github.com/iamcino/udm"));
    ui.on_update_download_page(move || {
        shell_open_url("https://github.com/iamcino/udm/releases/latest")
    });
    ui.on_open_gitlab(move || shell_open_url("https://gitlab.com/cino-group/udm"));
    ui.on_open_chrome_store(move || shell_open_url(CHROME_WEB_STORE_URL));
    ui.on_open_edge_store(move || shell_open_url(EDGE_ADDONS_URL));
    let g = gui.clone();
    ui.on_open_firefox_store(move || open_firefox_addons(&g));

    // Debug-only evidence hook: auto-show the popover so a PrintWindow rig
    // can capture the real window without racing the shared tray icon. A
    // release build never reads this variable.
    #[cfg(debug_assertions)]
    if std::env::var("UDM_POPUP_RIG_SHOW").ok().as_deref() == Some("1") {
        let g = gui.clone();
        let rig_show = slint::Timer::default();
        rig_show.start(
            slint::TimerMode::SingleShot,
            Duration::from_millis(1200),
            move || {
                let anchor = crate::tray::ClickAnchor {
                    point: (320, 240),
                    icon: (0, 0, 0, 0),
                };
                *g.popup_anchor.borrow_mut() = Some(anchor);
                open_popup(&g);
            },
        );
        std::mem::forget(rig_show);
    }
    // Unit 1 caption callbacks: the painted strip (app.slint WindowChrome)
    // exists exactly when the native subclass backs it (chrome-active).
    // The strip stays client-area on non-Windows, so these paths serve
    // that fallback too.
    wire_chrome_callbacks(ui, &gui);
    // W4: bind the main window to the kit native frame. The binding
    // timer retries until the HWND exists (hidden/minimized starts
    // included) and feeds WindowFrame state to the painted strip.
    let frame_timer = crate::kit_frame::bind(
        ui,
        crate::kit_frame::FrameSpec::main_window_with_backdrop(
            ui.get_theme_family(),
        ),
        |ui, frame| {
            let prev = ui.get_frame();
            let backdrop_edge = prev.native != frame.native || prev.smooth != frame.smooth;
            let is_native = frame.native;
            ui.set_window_maximized(frame.maximized);
            ui.set_frame(frame);
            if backdrop_edge && is_native {
                follow_native_theme(ui);
            }
        },
    );
    gui.frame_timers.borrow_mut().push(frame_timer);

    // ------------------------------------------------------------- poll timer
    let timer = slint::Timer::default();
    let poll_gui = gui.clone();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(REFRESH_MS),
        move || {
            tray_poll(&poll_gui);
            // Run9 P0: the HWND exists only after show, so the
            // show-site install is a no-op on a live launch (hwnd
            // is still 0 there). The first tick with a realized
            // HWND performs the install. This also covers the
            // hidden/minimized start: its tray-show path can race
            // window realization, and the next tick repairs it.
            ensure_main_chrome(&poll_gui);
            // Unit 1: OS-driven maximize changes (Win+arrows, snap,
            // caption double-click) arrive outside our callbacks.
            sync_maximized(&poll_gui);
            repaint_guard(&poll_gui);
            poll_update_checks(&poll_gui);
            poll_browser_rows(&poll_gui);
            poll_browser_toggle(&poll_gui);
            poll_toast_clicks(&poll_gui);
            crate::unpack::poll(&poll_gui);
            crate::after_done::tick(&poll_gui);
            crate::carry_on::tick(&poll_gui);
            refresh(&poll_gui);
        },
    );
    // The timer must outlive `main`; it stops when the event loop ends.
    std::mem::forget(timer);
    gui
}

/// W4 main-window chrome: the kit native frame is bound once in
/// setup (kit_frame::bind); this per-show/per-tick hook only keeps the
/// painted strip visible and the maximized flag in step with the OS.
/// The menu bar sits below the caption strip, so its entries keep
/// their input with no caption exclusion.
/// Pure decision for the W4 show guard: re-show only when the app
/// intends the main window visible (tray flag / Slint visibility),
/// the HWND exists, it is not minimized, and WS_VISIBLE was lost.
pub(crate) fn show_guard_needed(
    intended_visible: bool,
    hwnd: isize,
    iconic: bool,
    native_visible: bool,
) -> bool {
    intended_visible && hwnd != 0 && !iconic && !native_visible
}

/// Pure decision for the L4 placement rescue: restore only when the app
/// intends the main window visible, the HWND exists, it is not minimized,
/// and it is still parked at the iconic sentinel rect.
pub(crate) fn placement_rescue_needed(
    intended_visible: bool,
    hwnd: isize,
    iconic: bool,
    at_iconic: bool,
) -> bool {
    intended_visible && hwnd != 0 && !iconic && at_iconic
}

pub(crate) fn ensure_main_chrome(g: &Rc<Gui>) {
    if let Some(ui) = g.ui.upgrade() {
        ui.set_chrome_active(true);
        crate::os_drop::enable_native_accept(ui.window());
        crate::os_drop::drain(g);
        // W4 CP1 defect (Jayce, bbb36ec): main window creation
        // unreliable - process Responding, tray present, HWND exists,
        // but no visible top-level window and tray-restore never
        // surfaces it. The kit frame installs from a 16 ms timer
        // bound before show(); its style rewrite can race winit
        // show and leave WS_VISIBLE off while Slint believes the
        // window is shown, so later Slint show() calls are no-ops.
        // This hook runs every poll tick and at every show site:
        // when intended visible but native invisible, force
        // WS_VISIBLE at the Win32 layer and clear minimized.
        let intended = g
            .tray
            .borrow()
            .as_ref()
            .map(|tray| tray.is_visible())
            .unwrap_or_else(|| ui.window().is_visible());
        let hwnd = crate::win32_theme::hwnd_of(ui.window());
        let iconic = crate::win32_theme::is_iconic(hwnd);
        if show_guard_needed(
            intended,
            hwnd,
            iconic,
            crate::win32_theme::is_window_visible(hwnd),
        ) {
            tracing::warn!(
                hwnd,
                "main window intended visible but WS_VISIBLE lost; re-showing"
            );
            crate::win32_theme::show_window_no_activate(hwnd);
            ui.window().set_minimized(false);
        }
        // L4: keep the normal-rect snapshot fresh while the window
        // is on-screen, so a later tray hide/show has a true rect.
        if intended {
            if let Some(r) = crate::win32_theme::current_normal_rect(hwnd) {
                *g.last_normal_rect.borrow_mut() = Some(r);
            }
        }
        // L4 rescue: intended visible but parked at the iconic
        // sentinel rect (tray Show after minimise-to-tray hide,
        // HWND no longer iconic so SW_RESTORE was a no-op). Restore
        // to the stored snapshot, not clobbered placement state.
        if placement_rescue_needed(
            intended,
            hwnd,
            iconic,
            crate::win32_theme::at_iconic_rect(hwnd),
        ) {
            tracing::warn!(
                hwnd,
                "main window at iconic rect while intended visible; restoring stored rect"
            );
            crate::win32_theme::restore_window_to(hwnd, *g.last_normal_rect.borrow());
            ui.window().set_minimized(false);
        }
    }
    sync_maximized(g);
}

/// Keep the Slint `window-maximized` flag in step with the OS (Win+Up,
/// snap, caption double-click). Cheap: one IsZoomed query per poll tick.
pub(crate) fn sync_maximized(g: &Rc<Gui>) {
    let Some(ui) = g.ui.upgrade() else { return };
    let hwnd = crate::win32_theme::hwnd_of(ui.window());
    if hwnd == 0 {
        return;
    }
    ui.set_window_maximized(crate::win32_theme::is_zoomed(hwnd));
    // After the kit has put its own frame in place.
    let frame = ui.get_frame();
    if frame.native {
        let parts = ui.get_caption_parts();
        crate::caption::place(
            [parts.left, parts.left_end, parts.right_end, parts.right],
            frame.caption_height,
        );
        crate::caption::install(hwnd);
    }
}

/// Shared close path for the Slint X, the caption Close button, Alt+F4
/// and the system menu (via the subclass SC_CLOSE route): hide to the
/// tray when that setting is on, otherwise quit the event loop.
fn close_main_window(g: &Rc<Gui>) {
    let settings = g.engine.settings();
    if settings.close_to_tray && g.tray.borrow().is_some() {
        if let Some(ui) = g.ui.upgrade() {
            snapshot_normal_rect(g, &ui);
            let _ = ui.window().hide();
        }
        if let Some(tray) = g.tray.borrow_mut().as_mut() {
            tray.set_visible(false);
        }
    } else {
        crate::life::quit("the window was closed");
    }
}

fn wire_chrome_callbacks(ui: &AppWindow, gui: &Rc<Gui>) {
    let g = gui.clone();
    ui.on_chrome_close(move || close_main_window(&g));
    let g = gui.clone();
    ui.on_chrome_minimize(move || {
        if let Some(ui) = g.ui.upgrade() {
            ui.window().set_minimized(true);
        }
    });
    let g = gui.clone();
    ui.on_chrome_toggle_maximize(move || toggle_maximized(&g));
    let g = gui.clone();
    ui.on_chrome_drag(move || {
        if let Some(ui) = g.ui.upgrade() {
            use slint::winit_030::WinitWindowAccessor;
            let _ = ui.window().with_winit_window(|w| {
                let _ = w.drag_window();
            });
        }
    });
    let g = gui.clone();
    ui.on_chrome_resize(move |edge| {
        if let Some(ui) = g.ui.upgrade() {
            crate::window_ops::resize(ui.window(), edge);
        }
    });
}

fn toggle_maximized(g: &Rc<Gui>) {
    let Some(ui) = g.ui.upgrade() else { return };
    let hwnd = crate::win32_theme::hwnd_of(ui.window());
    let maximized = if hwnd != 0 {
        crate::win32_theme::is_zoomed(hwnd)
    } else {
        ui.get_window_maximized()
    };
    use slint::winit_030::WinitWindowAccessor;
    let _ = ui.window().with_winit_window(|w| {
        w.set_maximized(!maximized);
    });
    ui.set_window_maximized(!maximized);
    ensure_main_chrome(g);
}

// ------------------------------------------------------------------ helpers

/// Parse a Slint task-key back to the real u64 id. Anything that is not a
/// plain decimal u64 is rejected, never coerced from a float or an index.
fn wire_selection_callbacks(ui: &AppWindow, gui: &Rc<Gui>) {
    let g = gui.clone();
    ui.on_toggle_selection(move |key| {
        if let Some(id) = parse_key(key.as_str()) {
            g.selection.borrow_mut().toggle(id);
        }
        refresh(&g);
    });
    let g = gui.clone();
    ui.on_row_clicked(move |key, ctrl, shift| {
        let Some(id) = parse_key(key.as_str()) else {
            return;
        };
        let order: Vec<u64> = g
            .tasks
            .iter()
            .filter_map(|row| parse_key(row.key.as_str()))
            .collect();
        g.selection.borrow_mut().click(id, ctrl, shift, &order);
        refresh(&g);
    });
    let g = gui.clone();
    ui.on_select_all(move || {
        let ids: Vec<u64> = g
            .tasks
            .iter()
            .filter_map(|row| parse_key(row.key.as_str()))
            .collect();
        g.selection.borrow_mut().select_all(&ids);
        refresh(&g);
    });
    let g = gui.clone();
    ui.on_clear_selection(move || {
        g.selection.borrow_mut().clear();
        refresh(&g);
    });
    wire_list_key_action(ui, &gui);
    let g = gui.clone();
    ui.on_bulk_pause(move || bulk_act(&g, true));
    let g = gui.clone();
    ui.on_bulk_resume(move || bulk_act(&g, false));
    let g = gui.clone();
    ui.on_bulk_remove(move || {
        let ids: Vec<u64> = g.selection.borrow().selected.iter().copied().collect();
        let mut handled = 0usize;
        let mut skipped = 0usize;
        for id in ids {
            match g.engine.remove(id, false) {
                Ok(()) => handled += 1,
                Err(_) => skipped += 1,
            }
        }
        g.selection.borrow_mut().clear();
        ui_set_bulk_remove_armed(&g, false);
        toast(&g, format!("removed {handled}, skipped {skipped}"), false);
        refresh(&g);
    });
    let g = gui.clone();
    ui.on_bulk_recycle(move || {
        // The confirm bar already asked, naming the count of finished files.
        // Anything else in the selection is left alone and stays selected.
        let ids: Vec<u64> = g.selection.borrow().selected.iter().copied().collect();
        let (moved, errors) = recycle_many(&g.engine, &ids);
        ui_set_bulk_remove_armed(&g, false);
        let mut text = format!("moved {moved} to the Recycle Bin");
        if let Some(first) = errors.first() {
            text.push_str(&format!(", {} failed: {first}", errors.len()));
        }
        toast(&g, text, !errors.is_empty());
        refresh(&g);
    });
}

fn parse_key(key: &str) -> Option<u64> {
    let key = key.trim();
    if key.is_empty() {
        return None;
    }
    key.parse::<u64>().ok()
}

fn sole_selected(g: &Gui) -> Option<u64> {
    let sel = g.selection.borrow();
    if sel.selected.len() == 1 {
        sel.selected.iter().next().copied()
    } else {
        None
    }
}

fn ui_set_bulk_remove_armed(g: &Rc<Gui>, armed: bool) {
    if let Some(ui) = g.ui.upgrade() {
        ui.set_bulk_remove_armed(armed);
    }
}

/// Bulk Pause (pause=true) or Resume (pause=false), eligible tasks only.
/// Retry is deliberately not treated as Resume: Failed tasks are skipped
/// here, because Retry resets the retry budget.
fn bulk_act(g: &Rc<Gui>, pause: bool) {
    let ids: Vec<u64> = g.selection.borrow().selected.iter().copied().collect();
    let (handled, skipped) = pause_resume_ids(g, &ids, pause);
    ui_set_bulk_remove_armed(g, false);
    toast(
        g,
        if pause {
            format!("paused {handled}, skipped {skipped}")
        } else {
            format!("resumed {handled}, skipped {skipped}")
        },
        false,
    );
    refresh(g);
}

/// Tray "Pause all" / "Resume all": same eligibility rules as the bulk
/// actions, applied to every task in the current snapshot.
fn all_act(g: &Rc<Gui>, pause: bool) {
    // A file that waits in a queue has its own start; resuming it here would
    // take it out of the queue and run it now.
    let waiting = if pause {
        Default::default()
    } else {
        g.engine.queue_waiting()
    };
    let ids: Vec<u64> = g
        .engine
        .snapshot()
        .iter()
        .map(|s| s.id)
        .filter(|id| !waiting.contains(id))
        .collect();
    let (handled, skipped) = pause_resume_ids(g, &ids, pause);
    if handled + skipped > 0 {
        toast(
            g,
            if pause {
                format!("paused {handled}, skipped {skipped}")
            } else {
                format!("resumed {handled}, skipped {skipped}")
            },
            false,
        );
    }
    refresh(g);
}

/// Pause (or resume) the given task ids, honouring the same per-state
/// eligibility as the selection bulk actions. Returns (handled, skipped).
fn pause_resume_ids(g: &Rc<Gui>, ids: &[u64], pause: bool) -> (usize, usize) {
    let snapshots = g.engine.snapshot();
    let mut handled = 0usize;
    let mut skipped = 0usize;
    for &id in ids {
        let Some(s) = snapshots.iter().find(|s| s.id == id) else {
            skipped += 1;
            continue;
        };
        let eligible = if pause {
            matches!(
                s.state,
                TaskState::Queued
                    | TaskState::Probing
                    | TaskState::Downloading
                    | TaskState::Verifying
            )
        } else {
            matches!(s.state, TaskState::Paused | TaskState::Canceled)
        };
        if !eligible {
            skipped += 1;
            continue;
        }
        let result = if pause {
            g.engine.pause(id)
        } else {
            g.engine.resume(id)
        };
        match result {
            Ok(()) => handled += 1,
            Err(_) => skipped += 1,
        }
    }
    (handled, skipped)
}

/// Arm enough full-repaint flips to return the live pulse bool to rest.
fn arm_repaint(g: &Rc<Gui>) {
    let pulsing =
        g.ui.upgrade()
            .map(|ui| ui.get_repaint_pulse())
            .unwrap_or(false);
    *g.repaint_pulses.borrow_mut() = crate::detail_window::RESTORE_PULSES + u8::from(pulsing);
}

/// Restore-repaint guard, run on every 150 ms poll tick. The winit
/// software renderer paints partial frames into a buffer it believes
/// still holds the previous frame; Windows discards a window's
/// presented content across minimize, so the first partial frame after
/// a restore leaves most of the window unpainted - the window behind
/// shows through and only dirty fragments (caret field, scrollbar,
/// refreshed rows) appear - until a resize forces a full repaint.
/// Detect the transitions that can invalidate the presented frame
/// (un-minimise here; the tray show paths arm the counter directly)
/// and flip the root background pulse for a counted burst: the pulse surface
/// spans the content area below the caption strip, so each flip dirties that
/// content area, the renderer repaints it, and the burst ends on the rest brush.
fn repaint_guard(g: &Rc<Gui>) {
    let Some(ui) = g.ui.upgrade() else {
        return;
    };
    let minimized = ui.window().is_minimized();
    let was = *g.was_minimized.borrow();
    if was && !minimized {
        arm_repaint(g);
    }
    *g.was_minimized.borrow_mut() = minimized;
    if minimized {
        return;
    }
    let owed = *g.repaint_pulses.borrow();
    if owed > 0 {
        *g.repaint_pulses.borrow_mut() = owed - 1;
        ui.set_repaint_pulse(!ui.get_repaint_pulse());
        ui.window().request_redraw();
    }
}

/// Window lifecycle ops for the tray hide/show cycle (0.7.0 U1).
/// Order matters on Windows: restoring (un-minimising) a window that
/// is already hidden does not clear its iconic state, and showing an
/// iconic window does not restore it. The conversion therefore hides
/// only (the iconic flag stays set while in the tray, per 0.2.3 U2)
/// and every show path restores after showing, so the second
/// tray/taskbar click always brings the window back.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum WindowOp {
    Show,
    Hide,
    Restore,
}

const MINIMIZE_TO_TRAY_OPS: [WindowOp; 1] = [WindowOp::Hide];
const SHOW_FROM_TRAY_OPS: [WindowOp; 2] = [WindowOp::Restore, WindowOp::Show];

fn apply_window_ops(
    ui: &AppWindow,
    ops: &[WindowOp],
    stored: Option<crate::win32_theme::WindowRect>,
) {
    for op in ops {
        match op {
            WindowOp::Show => {
                let _ = ui.window().show();
            }
            WindowOp::Hide => {
                let _ = ui.window().hide();
            }
            WindowOp::Restore => {
                // SetWindowPos(stored rect, SWP_SHOWWINDOW) BEFORE
                // Slint show: showing first surfaces the window at
                // (-32000,-32000) and clobbers rcNormalPosition, so
                // no later restore can move it (Sona L4 r2 FAIL).
                crate::win32_theme::restore_window_to(
                    crate::win32_theme::hwnd_of(ui.window()),
                    stored,
                );
                ui.window().set_minimized(false);
            }
        }
    }
}

/// Snapshot the normal rect into the Gui cell before a tray hide
/// destroys placement state (L4).
fn snapshot_normal_rect(g: &Rc<Gui>, ui: &AppWindow) {
    if let Some(r) =
        crate::win32_theme::snapshot_normal_rect(crate::win32_theme::hwnd_of(ui.window()))
    {
        *g.last_normal_rect.borrow_mut() = Some(r);
    }
}

/// Drain tray events (Phase 2). Runs inside the existing 150 ms poll, on
/// the event-loop thread; the tray module itself never touches the UI.
fn tray_poll(g: &Rc<Gui>) {
    use crate::tray::TrayAction;
    if let Some(tray) = g.tray.borrow_mut().as_mut() {
        if let Some(ui) = g.ui.upgrade() {
            tray.set_theme(ui.get_theme_family());
        }
        tray.refresh_icon_if_needed();
    }
    let actions = match g.tray.borrow().as_ref() {
        Some(tray) => tray.drain(),
        None => return,
    };
    // G3 minimise-to-tray: convert a minimised episode into a tray hide,
    // once per episode (the watcher re-arms when the window is restored).
    if g.engine.settings().minimize_to_tray {
        if let Some(ui) = g.ui.upgrade() {
            if ui.window().is_minimized() {
                if !*g.minimized_seen.borrow() {
                    *g.minimized_seen.borrow_mut() = true;
                    // 0.2.3 U2: hide only. Un-minimising here (the old
                    // set_minimized(false)) restored the window straight
                    // back onto the taskbar; the flag stays set while the
                    // window is in the tray and the restore paths clear
                    // it when they show the window again.
                    snapshot_normal_rect(g, &ui);
                    apply_window_ops(&ui, &MINIMIZE_TO_TRAY_OPS, None);
                    if let Some(tray) = g.tray.borrow_mut().as_mut() {
                        tray.set_visible(false);
                    }
                }
            } else {
                *g.minimized_seen.borrow_mut() = false;
            }
        }
    }
    for action in actions {
        tracing::debug!(?action, "tray action handled");
        match action {
            TrayAction::ShowPopup => toggle_popup(g),
            TrayAction::Show => {
                close_popup(g);
                show_main_window(g);
            }
            TrayAction::ClickPopup(anchor) => tray_click_popup(g, anchor),
            TrayAction::ToggleShowHide => {
                let visible = g
                    .tray
                    .borrow()
                    .as_ref()
                    .map(|tray| tray.is_visible())
                    .unwrap_or(true);
                if let Some(ui) = g.ui.upgrade() {
                    if visible {
                        snapshot_normal_rect(g, &ui);
                        let _ = ui.window().hide();
                    } else {
                        resolve_auto_theme(&ui, &g.engine.settings());
                        apply_window_ops(&ui, &SHOW_FROM_TRAY_OPS, *g.last_normal_rect.borrow());
                        focus_native_window(ui.window());
                    }
                }
                arm_repaint(g);
                if let Some(tray) = g.tray.borrow_mut().as_mut() {
                    tray.set_visible(!visible);
                }
            }
            TrayAction::PauseAll => all_act(g, true),
            TrayAction::ResumeAll => all_act(g, false),
            TrayAction::CheckForUpdates => {
                // 0.2.3 U5: a tray user got no feedback from a manual
                // check — its busy/result state renders in the main
                // window, invisible while the app sits in the tray.
                // Restore the window first (the Show sequence), then
                // run the check where its outcome can be seen.
                close_popup(g);
                show_main_window(g);
                start_update_check(g);
            }
            TrayAction::Exit => {
                crate::life::quit("Exit in the tray menu");
            }
        }
    }
    update_tray_summary(g);
    if *g.popup_open.borrow() {
        refresh_popup(g);
    }
}

// ---------------------------------------------------------------- popup

/// The task rows the popup lists: the active states (queued, probing,
/// downloading, verifying) plus paused tasks, whose Resume button is the
/// popup's most useful per-row action. The tray summary's per-file lines
/// use only the downloading subset (see update_tray_summary).
/// The popup's row set (Cino ruling 2026-12-08 17:44): the active
/// states plus the two terminal states whose bar actions must be
/// real - completed (Open File primary) and failed (Retry).
/// Canceled stays out: its enum contract is "not meant to resume",
/// and it carries neither can-open-file nor can-retry.
fn active_task_rows(g: &Rc<Gui>) -> Vec<TaskRow> {
    g.tasks
        .iter()
        .filter(|r| {
            matches!(
                r.state.as_str(),
                "queued"
                    | "probing"
                    | "downloading"
                    | "verifying"
                    | "paused"
                    | "completed"
                    | "failed"
            )
        })
        .collect()
}

pub(crate) fn show_main_window(g: &Rc<Gui>) {
    if let Some(ui) = g.ui.upgrade() {
        let next = crate::tray::after_show(crate::tray::ShownWindow {
            visible: ui.window().is_visible(),
            minimized: ui.window().is_minimized(),
        });
        // after_show never hides and never asks for a second window.
        if next.visible {
            // L4 r3: SetWindowPos(stored rect, SWP_SHOWWINDOW)
            // BEFORE Slint show. Showing a hidden-while-iconic
            // window first surfaces it at (-32000,-32000) and
            // clobbers rcNormalPosition to the sentinel; every
            // later placement restore is then a no-op (Sona L4
            // FAIL 0/3 twice, rescue fired 6 s, zero movement).
            // No-op when already visible on-screen or HWND absent
            // (first show; ensure_main_chrome rescue covers it).
            resolve_auto_theme(&ui, &g.engine.settings());
            crate::win32_theme::restore_window_to(
                crate::win32_theme::hwnd_of(ui.window()),
                *g.last_normal_rect.borrow(),
            );
            let _ = ui.window().show();
            // Unit 1: the retained-style subclass needs the HWND, which
            // exists only after show. Install (or refresh) here so the
            // caption drag zone is live on every show path.
            ensure_main_chrome(g);
            ui.window().set_minimized(next.minimized);
            focus_native_window(ui.window());
        }
    }
    arm_repaint(g);
    if let Some(tray) = g.tray.borrow_mut().as_mut() {
        tray.set_visible(true);
        tray.refresh_icon_if_needed();
    }
}

/// Native raise for a window this process already owns. winit's
/// `focus_window` is the same call the integration dialog uses (Alt +
/// SetForegroundWindow inside winit). No second activation hack.
pub(crate) fn focus_native_window(window: &slint::Window) {
    use slint::winit_030::WinitWindowAccessor;
    if window
        .with_winit_window(|winit_window| {
            winit_window.focus_window();
        })
        .is_none()
    {
        tracing::debug!("native window was not realized; focus_window was not called");
    }
}

fn toggle_popup(g: &Rc<Gui>) {
    if *g.popup_open.borrow() {
        close_popup(g);
    } else {
        open_popup(g);
    }
}

/// Unit 2 (Cino 22:23): a tray-icon RIGHT click toggles the popover -
/// the only click this handler serves. Clicking the icon while it is
/// open closes it; clicking it again reopens. The focus-loss path below
/// must not steal the closing click (see
/// `tray::click_is_tray_activation`). A LEFT click never reaches here:
/// it maps to `TrayAction::Show` and opens/focuses the main window.
fn tray_click_popup(g: &Rc<Gui>, anchor: crate::tray::ClickAnchor) {
    if *g.popup_open.borrow() {
        close_popup(g);
    } else {
        *g.popup_anchor.borrow_mut() = Some(anchor);
        open_popup(g);
    }
}

fn open_popup(g: &Rc<Gui>) {
    if let Ok(mut slot) = g.popup_icon.lock() {
        *slot = *g.popup_anchor.borrow();
    }
    if g.popup.borrow().is_none() {
        let Ok(pop) = crate::PopupWindow::new() else {
            return;
        };
        crate::land::wire_pictures(&pop.global());
        let gw = Rc::downgrade(g);
        pop.on_close_popup(move || {
            if let Some(g) = gw.upgrade() {
                close_popup(&g);
            }
        });
        let gw = Rc::downgrade(g);
        pop.on_open_main(move || {
            if let Some(g) = gw.upgrade() {
                close_popup(&g);
                // The primary button lands on the downloads view even when
                // the gear last left the window on Settings.
                if let Some(ui) = g.ui.upgrade() {
                    ui.set_view(0);
                }
                show_main_window(&g);
            }
        });
        let gw = Rc::downgrade(g);
        pop.on_open_settings(move || {
            if let Some(g) = gw.upgrade() {
                close_popup(&g);
                if let Some(ui) = g.ui.upgrade() {
                    ui.set_view(2);
                }
                show_main_window(&g);
            }
        });
        let gw = Rc::downgrade(g);
        pop.on_update_clicked(move || {
            if let Some(g) = gw.upgrade() {
                // Same routing as the Settings buttons: a held offer
                // applies, anything else runs the manual check. Both
                // calls own their single-flight guards and worker threads.
                let offered = g
                    .update_offered
                    .lock()
                    .ok()
                    .and_then(|s| s.clone())
                    .is_some();
                match popup_update_action(offered) {
                    PopupUpdateAction::Apply => apply_update(&g),
                    PopupUpdateAction::Check => start_update_check(&g),
                }
            }
        });
        let gw = Rc::downgrade(g);
        pop.on_pause_row(move |id| {
            if let Some(g) = gw.upgrade() {
                act_verb(&g, id as u64, TaskVerb::Pause);
            }
        });
        let gw = Rc::downgrade(g);
        pop.on_resume_row(move |id| {
            if let Some(g) = gw.upgrade() {
                act_verb(&g, id as u64, TaskVerb::Resume);
            }
        });
        let gw = Rc::downgrade(g);
        pop.on_retry_row(move |id| {
            if let Some(g) = gw.upgrade() {
                act_verb(&g, id as u64, TaskVerb::Retry);
            }
        });
        let gw = Rc::downgrade(g);
        pop.on_open_file_row(move |id| {
            if let Some(g) = gw.upgrade() {
                open_task_file(&g, id as u64, false);
            }
        });
        let gw = Rc::downgrade(g);
        pop.on_open_detail(move |id| {
            if let Some(g) = gw.upgrade() {
                close_popup(&g);
                crate::detail_manual::open(&g, id as u64);
            }
        });
        let gw = Rc::downgrade(g);
        pop.on_add_download(move || {
            if let Some(g) = gw.upgrade() {
                close_popup(&g);
                crate::quick_add::open(&g);
            }
        });
        let gw = Rc::downgrade(g);
        pop.on_open_drop_target(move || {
            if let Some(g) = gw.upgrade() {
                close_popup(&g);
                crate::drop_target::open(&g);
            }
        });
        let gw = Rc::downgrade(g);
        pop.on_pause_all(move || {
            if let Some(g) = gw.upgrade() {
                all_act(&g, true);
            }
        });
        let gw = Rc::downgrade(g);
        pop.on_resume_all(move || {
            if let Some(g) = gw.upgrade() {
                all_act(&g, false);
            }
        });
        pop.on_quit(|| {
            crate::life::quit("Quit in the tray panel");
        });
        // The native focus event is authoritative; FocusScope describes
        // keyboard focus within Slint and can change between child controls.
        // Queue the hide to avoid re-entering the native event dispatcher.
        use slint::winit_030::{winit, EventResult, WinitWindowAccessor};
        let weak = pop.as_weak();
        let icon_slot = g.popup_icon.clone();
        pop.window().on_winit_window_event(move |_, event| {
            if matches!(event, winit::event::WindowEvent::Focused(false)) {
                let weak = weak.clone();
                let icon_slot = icon_slot.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(pop) = weak.upgrade() {
                        // Ignore a queued loss from before a later tray activation.
                        let focused = pop
                            .window()
                            .with_winit_window(|w| w.has_focus())
                            .unwrap_or(false);
                        if !focused {
                            // Unit 2: the focus loss caused by the user clicking
                            // the tray icon must not hide the popup behind the
                            // tray handler's back; that same click is the
                            // toggle. Any other focus loss still auto-hides.
                            let anchor = icon_slot.lock().ok().and_then(|slot| *slot);
                            let on_icon = anchor.is_some_and(|a| {
                                crate::tray::click_is_tray_activation(
                                    &a,
                                    crate::tray::cursor_point(),
                                )
                            });
                            if !on_icon {
                                pop.invoke_close_popup();
                            }
                        }
                    }
                });
            }
            EventResult::Propagate
        });
        *g.popup.borrow_mut() = Some(pop);
    }
    *g.popup_area.borrow_mut() = Some(crate::tray::work_area_at(
        g.popup_anchor.borrow().map(|a| a.point),
    ));
    refresh_popup(g);
    if let Some(pop) = g.popup.borrow().as_ref() {
        // Show first: an unrealised window reports a zero size, which
        // would anchor the popup almost entirely off-screen.
        let _ = pop.show();
        // W4 popup surface: kit region/backdrop/border chrome, no
        // DWM shadow (O-1). FramelessSurface paints the opaque fill.
        crate::kit_frame::apply_surface_chrome(pop);
        place_popup(pop, g);
        focus_native_window(pop.window());
        pop.invoke_grab_focus();
    }
    *g.popup_open.borrow_mut() = true;
}

fn close_popup(g: &Rc<Gui>) {
    if let Some(pop) = g.popup.borrow().as_ref() {
        let _ = pop.hide();
    }
    *g.popup_open.borrow_mut() = false;
    *g.popup_area.borrow_mut() = None;
    *g.popup_anchor.borrow_mut() = None;
}

/// The popover update button's state, derived from the same session
/// facts the Settings updater surface reads. Busy wins over a held
/// offer (a check or apply is in flight), the offer wins over a stale
/// failure.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PopupUpdate {
    Idle,
    Checking,
    Available(String),
    Failed,
}

pub(crate) fn popup_update_state(
    check_running: bool,
    apply_running: bool,
    offered: Option<String>,
    check_failed: bool,
) -> PopupUpdate {
    if check_running || apply_running {
        PopupUpdate::Checking
    } else if let Some(version) = offered {
        PopupUpdate::Available(version)
    } else if check_failed {
        PopupUpdate::Failed
    } else {
        PopupUpdate::Idle
    }
}

/// Unit 1 AC3: what a click on the compact Update control does. A held
/// offer starts the update flow (apply); otherwise the click runs a check.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PopupUpdateAction {
    Check,
    Apply,
}

pub(crate) fn popup_update_action(offer_held: bool) -> PopupUpdateAction {
    if offer_held {
        PopupUpdateAction::Apply
    } else {
        PopupUpdateAction::Check
    }
}

/// Label and enablement for the popover update button. Clicking routes
/// to the same calls Settings uses: check when idle/failed, apply when
/// an offer is held; the checking state is disabled.
pub(crate) fn popup_update_label(vi: bool, state: &PopupUpdate) -> (String, bool) {
    match state {
        PopupUpdate::Idle => (if vi { "Cập nhật" } else { "Update" }.to_string(), true),
        PopupUpdate::Checking => (
            if vi {
                "Đang kiểm tra..."
            } else {
                "Checking..."
            }
            .to_string(),
            false,
        ),
        PopupUpdate::Available(_) => (if vi { "Cập nhật" } else { "Update" }.to_string(), true),
        PopupUpdate::Failed => (
            if vi {
                "Kiểm tra lỗi"
            } else {
                "Check failed"
            }
            .to_string(),
            true,
        ),
    }
}

/// Unit 1: the version shown in the kit badge while an offer is held. The
/// label stays the short action word, so the compact pill does not grow
/// with the version string; the badge carries it.
pub(crate) fn popup_update_version(state: &PopupUpdate) -> String {
    match state {
        PopupUpdate::Available(version) => version.clone(),
        _ => String::new(),
    }
}

/// Debug-only evidence hook (never in a release build): lets the popup rig
/// render the lit `available` state without a live signed offer. The value
/// is read once per refresh; an unset or unknown value leaves the real
/// session facts untouched.
#[cfg(debug_assertions)]
fn popup_rig_update_override() -> Option<PopupUpdate> {
    match std::env::var("UDM_POPUP_RIG_UPDATE").ok().as_deref() {
        Some("available") => Some(PopupUpdate::Available("9.9.9".into())),
        Some("checking") => Some(PopupUpdate::Checking),
        Some("failed") => Some(PopupUpdate::Failed),
        _ => None,
    }
}

/// Rebuild the popup model from the shared snapshot. Runs only while the
/// popup is open, inside the existing 150 ms poll - no separate timer,
/// no extra engine queries beyond the totals the status bar already
/// reads.
/// Popup control labels follow the house terminology standard: the
/// catalog decides the Vietnamese form (UI labels keep the canonical
/// English form unless the catalog pins a translation, e.g. Open UDM).
fn popup_label(vi: bool, key: &str) -> String {
    if vi {
        crate::i18n::vi(key).to_string()
    } else {
        key.to_string()
    }
}

fn refresh_popup(g: &Rc<Gui>) {
    let Some(ui) = g.ui.upgrade() else { return };
    let vi = ui.get_language_index() == 1;
    // Unit 1: the popup kit surface follows the resolved theme and full
    // Liquid Glass tokens (style, opacity, icon style, accent, DWM backdrop).
    let borrowed_popup = g.popup.borrow();
    if let Some(pop) = borrowed_popup.as_ref() {
        let dark = ui.get_theme_index() == 0;
        let family = ui.get_theme_family();
        pop.set_theme_dark(dark);
        pop.set_theme_family(family);
        pop.invoke_apply_theme();
        crate::kit_frame::sync_kit_theme(
            &ui.global::<crate::Theme>(),
            &pop.global::<crate::Theme>(),
        );
        crate::glyphs::dress(&pop.global(), &pop.global(), &pop.global(), &pop.global());
        crate::kit_frame::apply_popup_chrome(pop.window(), family, dark);
    }
    drop(borrowed_popup);
    let totals = g.engine.totals();
    let rows = active_task_rows(g);
    let extra = rows.len().saturating_sub(5);
    let borrowed = g.popup.borrow();
    let Some(pop) = borrowed.as_ref() else {
        return;
    };
    let (count, speed) = totals_parts(vi, &totals);
    pop.set_total_text(SharedString::from(count));
    pop.set_total_speed(SharedString::from(speed));
    let update = popup_update_state(
        g.update_check_running.load(Ordering::SeqCst),
        g.update_apply_running.load(Ordering::SeqCst),
        g.update_offered.lock().ok().and_then(|s| s.clone()),
        g.update_check_failed.load(Ordering::SeqCst),
    );
    #[cfg(debug_assertions)]
    let update = popup_rig_update_override().unwrap_or(update);
    let (label, enabled) = popup_update_label(vi, &update);
    pop.set_update_label(SharedString::from(label));
    pop.set_update_enabled(enabled);
    pop.set_update_version(SharedString::from(popup_update_version(&update)));
    pop.set_update_available(matches!(update, PopupUpdate::Available(_)));
    pop.set_update_checking(matches!(update, PopupUpdate::Checking));
    pop.set_quit_label(SharedString::from(popup_label(vi, "Quit")));
    pop.set_pause_label(SharedString::from(popup_label(vi, "Pause")));
    pop.set_resume_label(SharedString::from(popup_label(vi, "Resume")));
    pop.set_retry_label(SharedString::from(popup_label(vi, "Retry")));
    pop.set_file_label(SharedString::from(popup_label(vi, "Open File")));
    pop.set_open_label(SharedString::from(popup_label(vi, "Open UDM")));
    pop.set_settings_label(SharedString::from(popup_label(vi, "Settings")));
    pop.set_add_label(SharedString::from(popup_label(vi, "Add")));
    pop.set_drop_label(SharedString::from(popup_label(vi, "Drop Target")));
    pop.set_pause_all_label(SharedString::from(popup_label(vi, "Pause all")));
    pop.set_resume_all_label(SharedString::from(popup_label(vi, "Resume all")));
    pop.set_empty_text(SharedString::from(if vi {
        "Không có tải đang chạy"
    } else {
        "No active downloads"
    }));
    pop.set_more_text(SharedString::from(if extra > 0 {
        if vi {
            format!("v\u{e0} {extra} n\u{1eefa}a")
        } else {
            format!("and {extra} more")
        }
    } else {
        String::new()
    }));
    pop.set_can_pause_all(rows.iter().any(|r| r.can_pause));
    pop.set_can_resume_all(rows.iter().any(|r| r.can_resume));
    set_popup_rows(pop, rows.into_iter().take(5).collect());
    place_popup(pop, g);
}

/// Keep the model and repeated controls alive between speed samples. Replacing
/// the entire ModelRc every 150 ms restarts progress/hover transitions.
pub(crate) fn set_popup_rows(pop: &crate::PopupWindow, rows: Vec<TaskRow>) {
    let existing = pop.get_rows();
    if let Some(model) = existing.as_any().downcast_ref::<VecModel<TaskRow>>() {
        if model.row_count() == rows.len() {
            for (index, row) in rows.into_iter().enumerate() {
                if model.row_data(index).as_ref() != Some(&row) {
                    model.set_row_data(index, row);
                }
            }
        } else {
            model.set_vec(rows);
        }
    } else {
        pop.set_rows(ModelRc::new(VecModel::from(rows)));
    }
}

/// Anchor the downloads popup beside the captured tray click in the work area
/// captured when it was opened, clamped so the whole window stays
/// inside that one monitor. Re-run on every refresh while open: the
/// first show can report a size that has not settled yet, and the row
/// count can change the height - without the clamp either could push
/// the window across a monitor seam (field case 2026-11-16: the popup
/// opened straddling two monitors).
fn place_popup(pop: &crate::PopupWindow, g: &Rc<Gui>) {
    let Some((left, top, right, bottom)) = *g.popup_area.borrow() else {
        return;
    };
    let scale = pop.window().scale_factor();
    #[cfg(debug_assertions)]
    if std::env::var_os("UDM_POPUP_RIG_SHOW").is_some() {
        tracing::info!(
            scale,
            area = ?(left, top, right, bottom),
            window = ?pop.window().size(),
            "popup rig placement"
        );
    }
    pop.set_available_height(((bottom - top - 16).max(1) as f32) / scale);
    pop.set_available_width(((right - left - 16).max(1) as f32) / scale);
    // Re-apply the logical design size at the window's current monitor DPI.
    // A move to another monitor may settle asynchronously; the next refresh
    // repeats this with its new scale without scaling desktop coordinates.
    let height =
        crate::tray::popup_height(pop.get_rows().row_count(), !pop.get_more_text().is_empty());
    let (w, h) = crate::tray::physical_size((460.0, height), scale);
    let (w, h) = (
        w.min((right - left - 16).max(1)),
        h.min((bottom - top - 16).max(1)),
    );
    let size = slint::PhysicalSize::new(w as u32, h as u32);
    if pop.window().size() != size {
        pop.window().set_size(size);
    }
    let anchor = g.popup_anchor.borrow().unwrap_or(crate::tray::ClickAnchor {
        point: (right - 24, bottom + 1),
        icon: (right - 40, bottom, right, bottom + 32),
    });
    let (x, y) = crate::tray::popup_position(
        anchor,
        (left, top, right, bottom),
        (w, h),
        pop.window().scale_factor(),
    );
    let pos = slint::PhysicalPosition::new(x, y);
    if pop.window().position() != pos {
        pop.window().set_position(pos);
    }
}

/// G3 B1: compose the tray summary from the current totals and task rows
/// and push it to the tray, throttled to about one update per second and
/// skipped entirely when the content is unchanged.
fn update_tray_summary(g: &Rc<Gui>) {
    if g.tray.borrow().is_none() {
        return;
    }
    let Some(ui) = g.ui.upgrade() else { return };
    let vi = ui.get_language_index() == 1;
    let totals = g.engine.totals();
    // The tray icon's rim lights in the accent while downloads run (Cino
    // 2026-12-20: only then, so the glow says "downloading"). Deduped in
    // the tray, so this is cheap on every tick.
    let accent = (totals.active > 0).then(|| {
        let c = ui.global::<crate::Theme>().get_accent();
        [c.red(), c.green(), c.blue()]
    });
    if let Some(tray) = g.tray.borrow_mut().as_mut() {
        tray.set_activity(accent);
    }
    let total_line = totals_line(vi, &totals);
    let mut files: Vec<String> = Vec::new();
    for row in g.tasks.iter() {
        if files.len() >= 3 {
            break;
        }
        if row.state.as_str() == "downloading" {
            files.push(format!(
                "{} \u{b7} {}",
                elide_middle(row.name.as_str(), 36),
                row.speed_text
            ));
        }
    }
    let mut key = total_line.clone();
    for f in &files {
        key.push('\n');
        key.push_str(f);
    }
    if key == *g.tray_summary_key.borrow() {
        return;
    }
    if g.tray_summary_at.borrow().elapsed() < Duration::from_millis(900) {
        return;
    }
    *g.tray_summary_key.borrow_mut() = key;
    *g.tray_summary_at.borrow_mut() = Instant::now();
    let tooltip = if totals.active > 0 {
        Some(total_line.as_str())
    } else {
        None
    };
    if let Some(tray) = g.tray.borrow_mut().as_mut() {
        tray.set_summary(&total_line, &files, tooltip);
    }
}

/// The one-line downloads summary shared by the tray menu, the tray
/// tooltip and the popup header.
/// The popup header splits the totals line so the speed can carry the
/// lime speed tint: ("2 downloading · ", "31.4 MiB/s"), or the idle line
/// with no speed.
fn totals_parts(vi: bool, totals: &usagi::engine::Totals) -> (String, String) {
    if totals.active == 0 {
        return (totals_line(vi, totals), String::new());
    }
    let speed = util::human_speed(totals.active_speed);
    let speed = if vi { speed.replace('.', ",") } else { speed };
    let count = if vi {
        format!("{} \u{0111}ang t\u{1ea3}i \u{b7} ", totals.active)
    } else {
        format!("{} downloading \u{b7} ", totals.active)
    };
    (count, speed)
}

fn totals_line(vi: bool, totals: &usagi::engine::Totals) -> String {
    let speed = util::human_speed(totals.active_speed);
    let speed = if vi { speed.replace('.', ",") } else { speed };
    if totals.active > 0 {
        if vi {
            format!("{} \u{0111}ang t\u{1ea3}i \u{b7} {}", totals.active, speed)
        } else {
            format!("{} downloading \u{b7} {}", totals.active, speed)
        }
    } else if vi {
        "Kh\u{f4}ng c\u{f3} t\u{1ea3}i \u{0111}ang ch\u{1ea1}y".to_string()
    } else {
        "No active downloads".to_string()
    }
}

/// Truncate the middle of a long file name for the tray menu, keeping the
/// start and the extension end readable.
fn elide_middle(name: &str, max_chars: usize) -> String {
    let count = name.chars().count();
    if count <= max_chars {
        return name.to_string();
    }
    let head = max_chars / 2;
    let tail = max_chars - head - 1;
    let start: String = name.chars().take(head).collect();
    let end: String = name.chars().skip(count - tail).collect();
    format!("{start}\u{2026}{end}")
}

pub(crate) fn refresh_ui(g: &Rc<Gui>) {
    refresh(g);
}

pub(crate) fn show_toast(g: &Rc<Gui>, message: String, is_error: bool) {
    toast(g, message, is_error);
}

fn act(g: &Rc<Gui>, f: impl FnOnce() -> usagi::error::Result<()>) {
    match f() {
        Ok(()) => {}
        Err(e) => toast(g, e.to_string(), true),
    }
    refresh(g);
}

/// Pause, resume, cancel, or retry for one task. The row, the toolbar,
/// the tray popup, and the detail window all call this. Bulk pause and
/// resume keep their own skip counts and do not come through here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TaskVerb {
    Pause,
    Resume,
    Cancel,
    Retry,
}

pub(crate) fn run_task_verb(g: &Rc<Gui>, id: u64, verb: TaskVerb) -> Result<(), String> {
    let result = match verb {
        TaskVerb::Pause => g.engine.pause(id),
        TaskVerb::Resume => g.engine.resume(id),
        TaskVerb::Cancel => g.engine.cancel(id),
        TaskVerb::Retry => g.engine.retry(id),
    };
    match result {
        Ok(()) => Ok(()),
        Err(error) => {
            let message = error.to_string();
            toast(g, message.clone(), true);
            Err(message)
        }
    }
}

fn act_verb(g: &Rc<Gui>, id: u64, verb: TaskVerb) {
    let _ = run_task_verb(g, id, verb);
    refresh(g);
}

pub(crate) fn toast(g: &Rc<Gui>, message: String, is_error: bool) {
    if is_error {
        crate::sound::notice(crate::sound::Cue::Warning);
    }
    tell(g, message, is_error);
}

/// A toast without a sound.
pub(crate) fn tell(g: &Rc<Gui>, message: String, is_error: bool) {
    let Some(ui) = g.ui.upgrade() else { return };
    ui.set_toast(ui.invoke_translate(message.into()));
    ui.set_toast_error(is_error);
    *g.toast_until.borrow_mut() = Instant::now() + Duration::from_secs(6);
}

fn rules_fingerprint(rules: &[CategoryRule]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    rules.len().hash(&mut hasher);
    for rule in rules {
        rule.id.hash(&mut hasher);
        rule.folder.hash(&mut hasher);
        rule.suffixes.len().hash(&mut hasher);
        for suffix in &rule.suffixes {
            suffix.hash(&mut hasher);
        }
    }
    hasher.finish()
}

/// Empty names and a `None` classification both land in the virtual `other`
/// bucket, including when the effective set has no `other` rule.
fn category_bucket(filename: &str, rules: &[CategoryRule]) -> String {
    if filename.is_empty() {
        return OTHER_CATEGORY.to_string();
    }
    classify(filename, rules)
        .map(|rule| rule.id.clone())
        .unwrap_or_else(|| OTHER_CATEGORY.to_string())
}

fn classify_cached(cache: &mut CategoryCache, filename: &str, rules: &[CategoryRule]) -> String {
    let fingerprint = rules_fingerprint(rules);
    if cache.fingerprint != fingerprint {
        cache.by_filename.clear();
        cache.fingerprint = fingerprint;
    }
    if let Some(id) = cache.by_filename.get(filename) {
        return id.clone();
    }
    let id = category_bucket(filename, rules);
    cache.misses = cache.misses.saturating_add(1);
    cache.by_filename.insert(filename.to_string(), id.clone());
    id
}

fn status_matches(library: i32, state: TaskState, today: bool) -> bool {
    match library {
        LIBRARY_NOW => state != TaskState::Completed || today,
        LIBRARY_ACTIVE => matches!(
            state,
            TaskState::Queued
                | TaskState::Probing
                | TaskState::Downloading
                | TaskState::Verifying
                | TaskState::Paused
        ),
        LIBRARY_FINISHED => state == TaskState::Completed,
        LIBRARY_FAILED => state == TaskState::Failed,
        LIBRARY_UNFINISHED => state != TaskState::Completed,
        _ => true,
    }
}

fn category_matches(selected: &str, task_category: &str) -> bool {
    selected.is_empty() || selected == task_category
}

fn search_matches(filter_lower: &str, filename: &str, url: &str) -> bool {
    filter_lower.is_empty()
        || filename.to_lowercase().contains(filter_lower)
        || url.to_lowercase().contains(filter_lower)
}

/// One walk: classify each filename at most once and tally every badge.
/// `visible` is status AND category AND search. Counts ignore all three.
struct ListPass {
    visible: Vec<usize>,
    counts: CategoryCounts,
}

fn pass_task_list(
    tasks: &[ViewTask<'_>],
    rules: &[CategoryRule],
    cache: &mut CategoryCache,
    library: i32,
    category: &str,
    filter_lower: &str,
) -> ListPass {
    let mut by_id: BTreeMap<String, i32> = BTreeMap::new();
    for rule in rules {
        by_id.insert(rule.id.clone(), 0);
    }
    by_id.entry(OTHER_CATEGORY.to_string()).or_insert(0);
    let mut finished_by_id: BTreeMap<String, i32> = BTreeMap::new();
    let mut finished = 0i32;
    let mut unfinished = 0i32;
    let mut visible = Vec::new();
    for (index, task) in tasks.iter().enumerate() {
        let id = classify_cached(cache, task.filename, rules);
        *by_id.entry(id.clone()).or_default() += 1;
        if task.state == TaskState::Completed {
            finished += 1;
            *finished_by_id.entry(id.clone()).or_default() += 1;
        } else {
            unfinished += 1;
        }
        // A search on the Downloading page looks through everything.
        let everywhere = library == LIBRARY_NOW && !filter_lower.is_empty();
        if (everywhere || status_matches(library, task.state, task.today))
            && category_matches(category, &id)
            && search_matches(filter_lower, task.filename, task.url)
        {
            visible.push(index);
        }
    }
    ListPass {
        visible,
        counts: CategoryCounts {
            by_id,
            finished_by_id,
            total: i32::try_from(tasks.len()).unwrap_or(i32::MAX),
            finished,
            unfinished,
        },
    }
}

/// English source for a built-in category id. A custom id is not a
/// translation key: callers show the raw id instead.
fn builtin_category_label(id: &str) -> Option<&'static str> {
    match id {
        "documents" => Some("Documents"),
        "music" => Some("Music"),
        "videos" => Some("Videos"),
        "images" => Some("Images"),
        "archives" => Some("Archives"),
        "programs" => Some("Programs"),
        "disk-images" => Some("Disk images"),
        "other" => Some("Other"),
        _ => None,
    }
}

pub(crate) fn category_label_for(
    filename: &str,
    rules: &[CategoryRule],
    vietnamese: bool,
) -> String {
    category_item_label(&category_bucket(filename, rules), vietnamese)
}

pub(crate) fn category_item_label(id: &str, vietnamese: bool) -> String {
    match builtin_category_label(id) {
        Some(key) => {
            if vietnamese {
                crate::i18n::vi(key).to_string()
            } else {
                key.to_string()
            }
        }
        None => id.to_string(),
    }
}

fn badge_text(count: i32) -> String {
    if count > 0 {
        count.to_string()
    } else {
        String::new()
    }
}

fn category_glyph(id: &str) -> &'static str {
    match id {
        "documents" => "D",
        "music" => "M",
        "videos" => "V",
        "images" => "I",
        "archives" => "Z",
        "programs" => "P",
        "disk-images" => "O",
        _ => "\u{2022}",
    }
}

/// All categories, one row per effective rule, then Finished and Unfinished.
/// Built-in ids go through the translator. A custom id is shown as itself.
fn publish_category_nav(
    g: &Gui,
    ui: &AppWindow,
    rules: &[CategoryRule],
    counts: &CategoryCounts,
    classic: bool,
) {
    let vietnamese = ui.get_language_index() == 1;
    let page = ui.global::<crate::ClassicPage>();
    page.set_total(badge_text(counts.total).into());
    page.set_unfinished(badge_text(counts.unfinished).into());
    page.set_finished(badge_text(counts.finished).into());
    ui.set_category_title(category_item_label(&ui.get_category(), vietnamese).into());
    let mut rows = Vec::with_capacity(rules.len() + 3);
    rows.push(CategoryNav {
        id: SharedString::from(""),
        label: ui.invoke_translate("All categories".into()),
        badge: SharedString::from(badge_text(counts.finished)),
        glyph: SharedString::from("*"),
        kind: 0,
    });
    for rule in rules {
        // Classic lists every file of a kind, the Completed page only its own.
        let by_id = if classic {
            &counts.by_id
        } else {
            &counts.finished_by_id
        };
        let count = by_id.get(&rule.id).copied().unwrap_or(0);
        rows.push(CategoryNav {
            id: SharedString::from(rule.id.as_str()),
            label: SharedString::from(category_item_label(&rule.id, vietnamese)),
            badge: SharedString::from(badge_text(count)),
            glyph: SharedString::from(category_glyph(&rule.id)),
            kind: 0,
        });
    }
    rows.push(CategoryNav {
        id: SharedString::from(""),
        label: ui.invoke_translate("Finished".into()),
        badge: SharedString::from(badge_text(counts.finished)),
        glyph: SharedString::from("\u{2713}"),
        kind: 1,
    });
    rows.push(CategoryNav {
        id: SharedString::from(""),
        label: ui.invoke_translate("Unfinished".into()),
        badge: SharedString::from(badge_text(counts.unfinished)),
        glyph: SharedString::from("\u{2026}"),
        kind: 2,
    });
    if g.category_nav.row_count() == rows.len() {
        for (index, row) in rows.into_iter().enumerate() {
            g.category_nav.set_row_data(index, row);
        }
    } else {
        g.category_nav.set_vec(rows);
    }
}

/// Notices belong to All on both axes. A category or a status filter hides them.
fn notices_in_view(library: i32, category: &str) -> bool {
    matches!(library, LIBRARY_ALL | LIBRARY_NOW) && category.is_empty()
}

fn notice_row_key(caller: &str, tx: &str) -> String {
    format!("notice{NOTICE_SEP}{caller}{NOTICE_SEP}{tx}")
}

fn parse_notice_row_key(key: &str) -> Option<(&str, &str)> {
    let rest = key.strip_prefix("notice\u{1e}")?;
    let (caller, tx) = rest.split_once('\u{1e}')?;
    if caller.is_empty() || tx.is_empty() {
        None
    } else {
        Some((caller, tx))
    }
}

fn notice_from_discovery(entry: &DiscoveryEntry) -> ExpiredNotice {
    let url = entry
        .intent
        .as_ref()
        .map(|intent| intent.url.clone())
        .unwrap_or_default();
    let filename = entry
        .intent
        .as_ref()
        .and_then(|intent| intent.filename_hint.clone())
        .filter(|name| !name.is_empty())
        .unwrap_or_default();
    let size_hint = entry.intent.as_ref().and_then(|intent| intent.size_hint);
    ExpiredNotice {
        caller: entry.caller.clone(),
        tx: entry.tx.clone(),
        url,
        filename,
        size_hint,
        at_ms: entry.created_at_ms,
    }
}

fn collect_expired_notices(
    entries: &[DiscoveryEntry],
    dismissed: &BTreeSet<(String, String)>,
) -> Vec<ExpiredNotice> {
    entries
        .iter()
        .filter(|entry| entry.expired)
        .filter(|entry| !dismissed.contains(&(entry.caller.clone(), entry.tx.clone())))
        .map(notice_from_discovery)
        .collect()
}

/// Read discovery about once a second. The rendered rows come from the
/// cached result, so a 150 ms tick does not call the coordinator again.
fn poll_expired_notices(g: &Gui) {
    if g.notice_polled_at.borrow().elapsed() < NOTICE_POLL {
        return;
    }
    *g.notice_polled_at.borrow_mut() = Instant::now();
    let coordinator = g.integration.borrow().clone();
    let Some(coordinator) = coordinator else {
        g.notice_cache.borrow_mut().clear();
        return;
    };
    // REGHEAL-DISCOVERY: iterate the admitted set the pipe serves
    // (durable + derived store callers), not callers.json alone.
    let callers = coordinator.admitted_callers();
    let dismissed = g.notice_dismissed.borrow().clone();
    let mut found = Vec::new();
    let mut all = Vec::new();
    let mut failed = BTreeSet::new();
    for caller in &callers {
        match coordinator.discovery(caller) {
            Ok(entries) => {
                found.extend(collect_expired_notices(&entries, &dismissed));
                all.extend(entries);
            }
            Err(error) => {
                failed.insert(caller.clone());
                tracing::debug!(%caller, %error, "integration discovery skipped");
            }
        }
    }
    *g.notice_cache.borrow_mut() = found;
    crate::integration_dialog::note_discovery(g, &all, &failed);
}

fn dismiss_expired_notice(g: &Gui, caller: &str, tx: &str) {
    g.notice_dismissed
        .borrow_mut()
        .insert((caller.to_string(), tx.to_string()));
    g.notice_cache
        .borrow_mut()
        .retain(|notice| notice.caller != caller || notice.tx != tx);
}

/// A3: load the persisted layout, reconciling it against the shipped columns
/// so a record from an older or newer build still yields a complete, valid
/// layout. A missing or corrupt record falls back to the shipped default;
/// the default projection is `sort: None`, which leaves engine order intact.
fn initial_ui_prefs(engine: &Engine) -> UiPreferences {
    match engine.store().load_ui_preferences() {
        Ok(Some(saved)) => crate::parity::columns::reconcile(saved),
        Ok(None) => crate::parity::columns::default_layout(),
        Err(e) => {
            tracing::warn!(error = %e, "ui_preferences unreadable; using default layout");
            crate::parity::columns::default_layout()
        }
    }
}

/// A3: push the persisted layout into the Slint view. A dynamic column
/// (fixed=false) gets the -1px override sentinel so the view keeps its
/// shipped, language-probed width; a fixed column gets its stored width
/// verbatim. Visibility and the active sort direction follow the record.
fn push_columns_to_ui(ui: &AppWindow, prefs: &UiPreferences) {
    use crate::parity::columns::{CREATED, NAME, SIZE, STATE};
    let sort_dir = |id: &str| -> i32 {
        match prefs.sort.as_ref() {
            Some(s) if s.column == id => {
                if s.descending {
                    2
                } else {
                    1
                }
            }
            _ => 0,
        }
    };
    for col in &prefs.columns {
        let override_w = if col.fixed { col.width } else { -1.0 };
        let dir = sort_dir(&col.id);
        match col.id.as_str() {
            NAME => {
                ui.set_col_name_override(override_w);
                ui.set_col_name_visible(col.visible);
                ui.set_col_name_sort(dir);
            }
            SIZE => {
                ui.set_col_size_override(override_w);
                ui.set_col_size_visible(col.visible);
                ui.set_col_size_sort(dir);
            }
            STATE => {
                ui.set_col_status_override(override_w);
                ui.set_col_status_visible(col.visible);
                ui.set_col_status_sort(dir);
            }
            CREATED => {
                ui.set_col_added_override(override_w);
                ui.set_col_added_visible(col.visible);
                ui.set_col_added_sort(dir);
            }
            _ => {}
        }
    }
}

/// A3: durably save the presentation layout. A refused save (e.g. an invalid
/// width) leaves the previous record intact and is logged, never fatal.
fn persist_ui_prefs(g: &Rc<Gui>) {
    let prefs = g.ui_prefs.borrow().clone();
    if let Err(e) = g.engine.store().save_ui_preferences(&prefs) {
        tracing::warn!(error = %e, "cannot persist ui_preferences");
    }
}

/// A3: cycle the sort projection for a clicked header column. Only the display
/// vector reorders; engine admission order and the store's task order stay put.
fn sort_column(g: &Rc<Gui>, id: &str) {
    let Some(ui) = g.ui.upgrade() else { return };
    let next = crate::parity::columns::cycle_sort(g.ui_prefs.borrow().sort.as_ref(), id);
    g.ui_prefs.borrow_mut().sort = next;
    persist_ui_prefs(g);
    push_columns_to_ui(&ui, &g.ui_prefs.borrow());
    refresh(g);
}

/// A3: a divider drag or auto-fit settles on a width; mark it fixed and persist
/// it verbatim. Dynamic (un-resized) columns keep the -1 sentinel.
fn resize_column(g: &Rc<Gui>, id: &str, width: f32) {
    let Some(ui) = g.ui.upgrade() else { return };
    {
        let mut prefs = g.ui_prefs.borrow_mut();
        if let Some(col) = prefs.columns.iter_mut().find(|c| c.id == id) {
            col.width = width;
            col.fixed = true;
        }
    }
    persist_ui_prefs(g);
    push_columns_to_ui(&ui, &g.ui_prefs.borrow());
}

/// A3: the chooser toggles a physical column's visibility. A hidden column
/// collapses to 0px and the offset chain shifts the rest left.
fn toggle_column(g: &Rc<Gui>, id: &str) {
    let Some(ui) = g.ui.upgrade() else { return };
    {
        let mut prefs = g.ui_prefs.borrow_mut();
        if let Some(col) = prefs.columns.iter_mut().find(|c| c.id == id) {
            col.visible = !col.visible;
        }
    }
    persist_ui_prefs(g);
    push_columns_to_ui(&ui, &g.ui_prefs.borrow());
    refresh(g);
}

/// A3: restore-default returns every column to the shipped dynamic width,
/// visibility and unsorted (engine) order, and persists that reset.
fn restore_columns(g: &Rc<Gui>) {
    let Some(ui) = g.ui.upgrade() else { return };
    *g.ui_prefs.borrow_mut() = crate::parity::columns::default_layout();
    persist_ui_prefs(g);
    push_columns_to_ui(&ui, &g.ui_prefs.borrow());
    refresh(g);
}

/// Move one finished file to the Recycle Bin after asking. The row button,
/// the row menu and the toolbar all come through here.
fn recycle_asking(g: &Rc<Gui>, id: u64) {
    act(g, || {
        recycle_completed(&g.engine, id, |path| {
            #[cfg(windows)]
            {
                let Some(ui) = g.ui.upgrade() else {
                    return false;
                };
                return crate::recycle::confirm(
                    crate::win32_theme::hwnd_of(ui.window()),
                    path,
                    ui.get_language_index() == 1,
                );
            }
            #[cfg(not(windows))]
            {
                let _ = path;
                true
            }
        })
    });
}

/// Recycle every finished task among `ids`; the rest are not touched. A file
/// that cannot be moved keeps its record and its error is returned.
fn recycle_many(engine: &usagi::Engine, ids: &[u64]) -> (usize, Vec<String>) {
    let mut moved = 0;
    let mut errors = Vec::new();
    for &id in ids {
        if !engine
            .task(id)
            .is_some_and(|t| caps_for_state(t.state).can_open_file)
        {
            continue;
        }
        match recycle_completed(engine, id, |_| true) {
            Ok(()) => moved += 1,
            Err(e) => errors.push(e.to_string()),
        }
    }
    (moved, errors)
}

fn recycle_completed(
    engine: &usagi::Engine,
    id: u64,
    confirm: impl FnOnce(&str) -> bool,
) -> usagi::error::Result<()> {
    let task = engine.task(id).ok_or(usagi::Error::NotFound(id))?;
    if task.state != TaskState::Completed {
        return Err(usagi::Error::Other(
            "Only completed files can be recycled".into(),
        ));
    }
    if !confirm(&task.final_path) {
        return Ok(());
    }
    // The modal prompt pumps messages. Re-check the destination before acting.
    if !engine
        .task(id)
        .is_some_and(|now| now.state == TaskState::Completed && now.final_path == task.final_path)
    {
        return Err(usagi::Error::Other(
            "Download changed. Check the file and retry.".into(),
        ));
    }
    crate::recycle::file(std::path::Path::new(&task.final_path)).map_err(|err| {
        usagi::Error::Other(format!("Recycle Bin: {err}. Check the file and retry."))
    })?;
    engine.remove(id, false)
}

/// Only fresh completion events may launch a file. Seen ids include restored
/// completions and completions captured before opt-in; repeated events are inert.
fn completion_open_id(event: &Event, enabled: bool, seen: &mut BTreeSet<u64>) -> Option<u64> {
    if let Event::TaskCompleted { id, .. } = event {
        if seen.insert(*id) && enabled {
            return Some(*id);
        }
    }
    None
}

/// The file name a notification shows for a task.
fn task_display_name(g: &Rc<Gui>, id: u64) -> String {
    g.engine
        .task(id)
        .map(|t| t.filename.clone())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| format!("#{id}"))
}

/// A click on a notification opens what it was about. When that is not
/// possible the main window comes up, where the reason shows.
fn poll_toast_clicks(g: &Rc<Gui>) {
    while let Ok(click) = g.toast_clicks.try_recv() {
        let failed = match click {
            crate::toast::Click::Show => true,
            crate::toast::Click::File(id) => open_task_path(g, id, false).is_some(),
            crate::toast::Click::Folder(id) => open_task_path(g, id, true).is_some(),
        };
        if failed {
            show_main_window(g);
        }
    }
}

pub(crate) fn refresh(g: &Rc<Gui>) {
    let Some(ui) = g.ui.upgrade() else { return };
    crate::num::set_vietnamese(ui.get_language_index() == 1);
    // Slint 1.6 does not clamp ScrollView state when its viewport grows.
    // Reuse the existing refresh (no extra timer), writing only invalid offsets.
    if ui.get_table_needs_scroll_clamp() {
        ui.invoke_clamp_table_scroll();
    }

    // clear an expired toast
    if ui.get_toast() != "" && Instant::now() >= *g.toast_until.borrow() {
        ui.set_toast(SharedString::default());
    }

    // surface engine log events (failures) as toasts
    let mut finished: Vec<(u64, String)> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    for event in g.engine.drain_events(32) {
        let fresh = completion_open_id(&event, true, &mut g.auto_open_seen.borrow_mut());
        if let Some(id) = fresh {
            let settings = g.engine.settings();
            // An archive that is unpacked opens as its folder, once it is there.
            let unpacking = settings.extract_on_complete && crate::unpack::offer(g, id);
            if settings.open_file_on_complete && !unpacking {
                open_task_file(g, id, false);
            }
        }
        match event {
            Event::TaskCompleted { id, .. } => {
                finished.push((id, task_display_name(g, id)));
            }
            Event::TaskFailed { id, error } => {
                // A failure that will be tried again by itself is not news yet:
                // its row says when.
                if g.engine.auto_retry_in(id).is_none() {
                    tell(g, format!("task #{id}: {error}"), true);
                    failed.push(task_display_name(g, id));
                }
            }
            _ => {}
        }
    }
    let heard = match (finished.is_empty(), failed.is_empty()) {
        (true, true) => false,
        (_, false) => crate::sound::notice(crate::sound::Cue::Error),
        (false, true) => crate::sound::notice(crate::sound::Cue::Success),
    };
    if g.engine.settings().notify_on_finish && (!finished.is_empty() || !failed.is_empty()) {
        let vi = crate::look::speaks_vietnamese(&g.engine.settings());
        let mut tray = g.tray.borrow_mut();
        let mut toaster = g.toaster.borrow_mut();
        for mut note in crate::notify::notes(&finished, &failed, vi) {
            note.quiet = heard;
            crate::toast::deliver(&note, toaster.as_mut(), &mut |n| {
                tray.as_mut().is_some_and(|t| t.notify(n))
            });
        }
    }

    // --- rows: status axis AND category axis AND toolbar search.
    // One walk classifies each filename at most once and tallies every
    // category badge. Counts are global; the search text does not narrow them.
    let classic = ui.get_theme_family() == crate::classic::FAMILY;
    let library = ui.get_library();
    let category = ui.get_category().to_string();
    let filter = ui.get_filter().to_lowercase();
    let rules = g.engine.settings().category_rules();
    let snapshots = g.engine.snapshot();
    let today = local_day(util::now_millis());
    let views: Vec<ViewTask<'_>> = snapshots
        .iter()
        .map(|s| ViewTask {
            filename: &s.filename,
            url: &s.url,
            state: s.state,
            today: local_day(finish_time(s)) == today,
        })
        .collect();
    let listed = {
        let mut cache = g.category_cache.borrow_mut();
        pass_task_list(&views, &rules, &mut cache, library, &category, &filter)
    };
    // Badge totals from this same walk. Search does not narrow them.
    let counts = listed.counts;
    publish_category_nav(g, &ui, &rules, &counts, classic);
    publish_category_rules(g, &ui, &rules);
    let mut visible: Vec<&TaskSnapshot> = listed
        .visible
        .iter()
        .map(|&index| &snapshots[index])
        .collect();
    // A3: apply the persisted sort to the *display projection only*. With the
    // default `sort: None` this is a no-op, so the shipped engine order is
    // preserved byte-for-byte. Engine admission order and the store are never
    // touched; selection below is by id, so it survives the reorder.
    let mut by_day = false;
    let sorted = g.ui_prefs.borrow().sort.is_some();
    if library == LIBRARY_NOW || classic && !sorted {
        // What is done goes last, the latest first.
        visible.sort_by_key(|s| {
            let done = s.state == TaskState::Completed;
            (done, if done { -finish_time(s) } else { 0 })
        });
    } else {
        let prefs = g.ui_prefs.borrow();
        by_day = library == LIBRARY_FINISHED && prefs.sort.is_none();
        if by_day {
            visible.sort_by_key(|s| -finish_time(s));
        }
        crate::parity::columns::sort_projection(&mut visible, prefs.sort.as_ref());
    }
    // Prune selection to currently visible rows, so bulk actions never
    // silently affect a hidden row, and removed tasks drop out.
    let visible_order: Vec<u64> = visible.iter().map(|s| s.id).collect();
    let all_snapshot_ids: BTreeSet<u64> = snapshots.iter().map(|s| s.id).collect();
    g.selection
        .borrow_mut()
        .prune(&visible_order, &all_snapshot_ids);
    let selected = g.selection.borrow().selected.clone();
    ui.set_selected_count(selected.len() as i32);
    let (bytes, unknown) = selection_size(
        visible
            .iter()
            .filter(|task| selected.contains(&task.id))
            .map(|task| task.total_size),
    );
    ui.set_selected_size(crate::num::human_bytes(bytes as f64).into());
    ui.set_selected_unknown(unknown);
    publish_strip(&ui, &snapshots, &selected);
    publish_menu(&ui, &snapshots, &selected);
    let waiting = crate::queue_page::publish(g, &ui, &snapshots);
    crate::net_page::tick(g, &ui);
    g.taskbar.borrow_mut().show(
        crate::win32_theme::hwnd_of(ui.window()),
        crate::taskbar::progress(
            snapshots
                .iter()
                .map(|task| (task.state, task.received, task.total_size)),
        ),
    );
    crate::land::publish(g, &ui, &snapshots);
    let chosen = selected.iter().next().copied();
    crate::classic::publish(g, &ui, &snapshots, chosen.filter(|_| selected.len() == 1));
    let mut heading = String::new();
    let mut rows: Vec<TaskRow> = visible
        .iter()
        .map(|s| {
            let vi = ui.get_language_index() == 1;
            let mut row = row_from(s, vi, selected.contains(&s.id));
            if let Some((band, color)) = crate::land::swatch(g, s.id) {
                row.band = band;
                row.band_color = color;
            }
            let done = s.state == TaskState::Completed;
            let section = if by_day {
                day_label(finish_time(s), today, vi)
            } else if library == LIBRARY_NOW && done {
                let key = if filter.is_empty() { "Done today" } else { "Completed" };
                ui.invoke_translate(key.into()).to_string()
            } else {
                String::new()
            };
            if done && (by_day || library == LIBRARY_NOW && filter.is_empty()) {
                // The heading has the date.
                row.created_text = clock_text(finish_time(s)).into();
            } else if library == LIBRARY_NOW {
                row.created_text = short_time(s.created_at, today).into();
            }
            if classic {
                row.time_text = match s.state {
                    TaskState::Completed => short_time(finish_time(s), today),
                    TaskState::Downloading if s.speed_bps > 1.0 && s.eta_secs.is_finite() => {
                        util::human_eta(s.eta_secs)
                    }
                    _ => String::new(),
                }
                .into();
            } else if section != heading {
                row.section = section.as_str().into();
                heading = section;
            }
            // "Paused" would read as the person's own pause.
            if waiting.contains(&s.id) {
                row.state_label = "In queue".into();
            }
            row
        })
        .collect();
    // G5-closing (owner decision 2026-11-09): durable integration commitments
    // whose engine association never landed are rendered as read-only
    // recovery rows in the All view. They are coordinator records, not
    // engine tasks: no id, no actions - every row handler resolves keys
    // through parse_key, which rejects the recovery: keys, so clicks on
    // them are inert. The text filter applies to them like any row.
    if notices_in_view(library, &category) {
        if let Some(coordinator) = g.integration.borrow().as_ref() {
            let vietnamese = ui.get_language_index() == 1;
            for entry in coordinator.recovery_entries() {
                let row = recovery_row(&entry, vietnamese);
                if filter.is_empty()
                    || row.name.to_lowercase().contains(&filter)
                    || row.url.to_lowercase().contains(&filter)
                {
                    rows.push(row);
                }
            }
        }
    }
    // Expired integrations from this GUI session (or still Prepared at startup
    // and now expired). Same family as recovery rows: not engine tasks, no
    // actions, never counted. They stay in All on both axes; a category or
    // a status selection hides them. Dismissals are in-memory for the session.
    poll_expired_notices(g);
    crate::integration_dialog::tick(g);
    if notices_in_view(library, &category) {
        let vietnamese = ui.get_language_index() == 1;
        let cached = g.notice_cache.borrow().clone();
        for notice in cached {
            let row = notice_row(&notice, vietnamese);
            if filter.is_empty()
                || row.name.to_lowercase().contains(&filter)
                || row.url.to_lowercase().contains(&filter)
                || row.error_text.to_lowercase().contains(&filter)
            {
                rows.push(row);
            }
        }
    }
    if g.tasks.row_count() == rows.len() {
        for (i, row) in rows.into_iter().enumerate() {
            g.tasks.set_row_data(i, row);
        }
    } else {
        g.tasks.set_vec(rows);
    }

    // --- status (cheap)
    let totals = g.engine.totals();
    let paths = g.engine.paths();
    let prev_status = ui.get_status();
    ui.set_status(StatusInfo {
        active_count: totals.active as i32,
        queued_count: totals.queued as i32,
        paused_count: totals.paused as i32,
        completed_count: totals.completed as i32,
        failed_count: totals.failed as i32,
        speed_text: SharedString::from(crate::num::human_speed(totals.active_speed)),
        db_text: prev_status.db_text,
        mode_text: SharedString::from(match udm_host::scope::discover(paths) {
            udm_host::reg::InstallScope::Portable => "Runs without installation",
            udm_host::reg::InstallScope::Machine => "Installed for all Windows accounts",
            udm_host::reg::InstallScope::User => "Installed for this Windows account",
        }),
        data_dir_text: SharedString::from(util::display_path(&paths.root)),
        disk_text: prev_status.disk_text,
        disk_free_text: prev_status.disk_free_text,
        disk_note_text: prev_status.disk_note_text,
        disk_fraction: prev_status.disk_fraction,
    });

    // --- slow stuff: db stats + alt-svc cache
    if g.slow.borrow().elapsed() >= Duration::from_millis(SLOW_REFRESH_MS) {
        *g.slow.borrow_mut() = Instant::now();
        // G3: while the theme preference is Auto, re-resolving on the slow
        // tick makes the UI follow OS dark/light flips within seconds.
        resolve_auto_theme(&ui, &g.engine.settings());
        {
            let dl = g.engine.settings().download_dir();
            let (free, total) = disk_stats(&dl);
            if total > 0 {
                let mut status = ui.get_status();
                status.disk_text = SharedString::from(if ui.get_language_index() == 1 {
                    format!(
                        "Trống {} / {}",
                        crate::num::human_bytes(free as f64),
                        crate::num::human_bytes(total as f64)
                    )
                } else {
                    format!(
                        "{} free of {}",
                        crate::num::human_bytes(free as f64),
                        crate::num::human_bytes(total as f64)
                    )
                });
                status.disk_free_text = crate::num::human_bytes(free as f64).into();
                let total_text = crate::num::human_bytes(total as f64);
                status.disk_note_text = if ui.get_language_index() == 1 {
                    format!("trống trên {total_text}")
                } else {
                    format!("free of {total_text}")
                }
                .into();
                status.disk_fraction = ((total - free) as f64 / total as f64) as f32;
                ui.set_status(status);
            }
        }
        if let Ok(stats) = g.engine.store().stats() {
            let mut status = ui.get_status();
            status.db_text = SharedString::from(format!(
                "db {} · {} task{}",
                crate::num::human_bytes(stats.db_bytes as f64),
                stats.tasks,
                if stats.tasks == 1 { "" } else { "s" }
            ));
            ui.set_status(status);
        }
        if let Ok(entries) = g.engine.store().alt_svc_all() {
            let rows: Vec<EndpointRow> = entries
                .into_iter()
                .map(|e| EndpointRow {
                    origin: SharedString::from(e.origin),
                    learned_text: SharedString::from(util::format_timestamp(e.learned_at)),
                    failures_text: SharedString::from(format!(
                        "{} failure(s), ma={}s",
                        e.failures, e.max_age_secs
                    )),
                })
                .collect();
            g.endpoints.set_vec(rows);
        }
    }

    // Detail windows share this snapshot. A list filter does not hide them,
    // and this call does not move or focus them.
    crate::detail_window::sync(g, &snapshots);
    // A1 manual windows share the same snapshot and the same rules: a list
    // filter does not hide them, and this call does not move or focus them.
    crate::detail_manual::sync(g, &snapshots);
    // A5 quick-add: drains the probe reply and repaints. Never moves or
    // focuses the dialog.
    crate::quick_add::sync(g);
    // A4 clipboard intake: drain listener texts through the opt-in monitor.
    // Opens the reviewed draft / batch preview only; never probes or downloads.
    drain_clipboard(g);
    // A4 drop target: appearance repaint while open; closed means no work.
    crate::drop_target::refresh(g);
    // A6 batch builder: appearance repaint while open; closed means no work.
    crate::batch::refresh(g);
}

/// Row title: the resolved filename once known, else the best guess from the
/// URL (last path segment, percent-decoded) so queued/paused/failed rows that
/// have not seen response headers yet are never blank. Final fallbacks: host,
/// then the raw URL.
pub(crate) fn display_name(s: &TaskSnapshot) -> String {
    if !s.filename.is_empty() {
        return s.filename.clone();
    }
    if let Ok(url) = url::Url::parse(&s.url) {
        if let Some(name) = util::filename_from_url(&url) {
            return name;
        }
        if let Some(host) = url.host_str() {
            return host.to_string();
        }
    }
    s.url.clone()
}

/// Hex digest of a stored hash spec, with any `algo:` prefix removed. The
/// engine's snapshot string is the *display* form (`algo:first12...`), so a
/// trailing ellipsis is stripped too; real hex never contains dots.
fn digest_of(h: &str) -> &str {
    let rest = match h.rsplit_once(':') {
        Some((_, rest)) if !rest.is_empty() => rest,
        _ => h,
    };
    rest.trim_end_matches('.')
}

/// `algo:first12hex…` - compact form for the row meta line.
fn short_hash(h: &str) -> String {
    let (alg, rest) = h.split_once(':').unwrap_or(("", h));
    format!("{alg}:{:.12}", rest)
}

pub(crate) fn transport_labels(s: &TaskSnapshot, vietnamese: bool) -> (&'static str, String) {
    use usagi::store::records::{TransportKind, TransportSummary};
    if matches!(s.transport_summary, TransportSummary::Mixed(_)) {
        return ("Mixed", if vietnamese { "Hỗn hợp" } else { "Mixed" }.into());
    }
    let (short, label) = match s.transport {
        Some(TransportKind::Http3) => ("H3", "HTTP/3 (QUIC)"),
        Some(TransportKind::Http2) => ("H2", "HTTP/2"),
        Some(TransportKind::Http11) => ("H1", "HTTP/1.1"),
        _ => ("?", ""),
    };
    (short, label.into())
}

/// The row/detail state label, with the segment-retry note appended
/// while a transfer is recovering from a transport error (0.2.2): a
/// task working through a stall must read as retrying, not frozen.
/// Why the task failed, translated when the reason has words for it.
pub(crate) fn error_text(s: &TaskSnapshot, vietnamese: bool) -> String {
    let error = match s.error.as_deref() {
        // The bar of carry_on.rs says it, and no reason is wanted later.
        None | Some(usagi::store::INTERRUPTED) => return String::new(),
        Some(error) => error,
    };
    let reason = if vietnamese {
        crate::i18n::reason(error, |key| crate::i18n::vi(key).to_string())
    } else {
        crate::why::plain(error, str::to_string).unwrap_or_else(|| error.to_string())
    };
    match s.retry_in {
        Some(wait) => format!("{} \u{b7} {reason}", retry_text(wait, vietnamese)),
        None => reason,
    }
}

/// "Trying again in 4 min": whole minutes, and seconds in the last one.
fn retry_text(wait: Duration, vietnamese: bool) -> String {
    let seconds = wait.as_secs() + 1;
    match (seconds > 60, vietnamese) {
        (true, true) => format!("Tự thử lại sau {} phút", seconds.div_ceil(60)),
        (true, false) => format!("Trying again in {} min", seconds.div_ceil(60)),
        (false, true) => format!("Tự thử lại sau {seconds} giây"),
        (false, false) => format!("Trying again in {seconds} s"),
    }
}

fn state_label_with_retry(s: &TaskSnapshot, vietnamese: bool) -> String {
    if s.retry_in.is_some() {
        return if vietnamese { "Đang chờ mạng" } else { "Waiting for the network" }.into();
    }
    match (&s.segment_retry, s.state == TaskState::Downloading) {
        (Some(retry), true) => format!(
            "{} \u{b7} {}",
            s.state_label,
            if vietnamese {
                format!(
                    "đang thử lại đoạn {} ({}/{})",
                    retry.segment + 1,
                    retry.attempt,
                    retry.max
                )
            } else {
                format!(
                    "retrying segment {} ({}/{})",
                    retry.segment + 1,
                    retry.attempt,
                    retry.max
                )
            }
        ),
        _ => s.state_label.clone(),
    }
}

/// The connections a file uses: "IPv4: H3 (active), IPv6: H2 (ready)", or the
/// protocol alone.
pub(crate) fn connection_text(s: &TaskSnapshot, vietnamese: bool) -> String {
    if s.paths.is_empty() {
        return transport_labels(s, vietnamese).1;
    }
    s
        .paths
        .iter()
        .map(|path| {
            let family = match path.family {
                usagi::net::http12::Family::V4 => "IPv4",
                _ => "IPv6",
            };
            let protocols = path
                .observed_protocols
                .iter()
                .map(|p| p.short())
                .collect::<Vec<_>>()
                .join("/");
            let state = if path.active_ranges > 0 {
                if vietnamese {
                    "tải"
                } else {
                    "active"
                }
            } else if s.state.is_active() {
                if vietnamese {
                    "chờ"
                } else {
                    "ready"
                }
            } else {
                if vietnamese {
                    "dừng"
                } else {
                    "retired"
                }
            };
            format!("{family}: {protocols} ({state})")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Whether the file was checked against a checksum.
pub(crate) fn checksum_text(s: &TaskSnapshot, vietnamese: bool) -> String {
    // Checksum status. "Verified" is claimed only when the engine's own
    // finish path must already have run: in crates/core/src/engine/task.rs
    // finish(), a present expected hash with verify_checksums on goes
    // through Verifying, the full digest is compared with matches(), a
    // mismatch returns an error (the task fails and is never renamed), and
    // only a match logs "checksum verified" and proceeds to Completed.
    // So Completed + expected + computed present implies the engine
    // compared the full hashes. A GUI prefix comparison is never used as
    // proof, and both hash fields are previews, not full checksums.
    let text = match (&s.expected_hash, &s.computed_hash) {
        (Some(_), Some(_)) if s.state == TaskState::Completed => {
            if vietnamese {
                "Đã được engine xác minh"
            } else {
                "Verified by engine"
            }
        }
        (Some(_), Some(_)) => {
            if vietnamese {
                "Đã tính digest, chưa xác nhận xác minh"
            } else {
                "Digest computed, verification not confirmed"
            }
        }
        (Some(_), None) => {
            if vietnamese {
                "Có checksum kỳ vọng, chưa xác minh"
            } else {
                "Expected checksum present, not verified"
            }
        }
        (None, Some(_)) => {
            if vietnamese {
                "Đã tính digest, không có checksum kỳ vọng để đối chiếu"
            } else {
                "Digest computed, no expected checksum to verify against"
            }
        }
        (None, None) => {
            if vietnamese {
                "Không có checksum"
            } else {
                "No checksum provided"
            }
        }
    };
    text.to_string()
}

/// When a file was done; older records only know when it was added.
fn finish_time(s: &TaskSnapshot) -> i64 {
    s.finished_at.unwrap_or(s.created_at)
}

/// Days since 1970 in the computer's own time.
fn local_day(millis: i64) -> i64 {
    let utc = millis.div_euclid(1000);
    (utc + util::local_offset_secs(utc)).div_euclid(86_400)
}

/// "10:52".
fn clock_text(millis: i64) -> String {
    let text = util::format_timestamp(millis);
    text.split_once(' ').map_or(text.clone(), |(_, time)| time.into())
}

/// "2026-12-29 10:52", without the seconds that `format_timestamp` may have.
pub(crate) fn moment_text(millis: i64) -> String {
    short_moment(&util::format_timestamp(millis))
}

fn short_moment(text: &str) -> String {
    text.match_indices(':')
        .nth(1)
        .map_or(text, |(at, _)| &text[..at])
        .to_string()
}

/// Classic lists everything, the finished or the rest; the other themes have
/// the Downloading page and the Completed one. A change of theme never leaves
/// a list that the new one has no name for.
fn settle_library(ui: &AppWindow) {
    let classic = ui.get_theme_family() == crate::classic::FAMILY;
    let library = ui.get_library();
    if classic && library == LIBRARY_NOW {
        ui.set_library(LIBRARY_ALL);
    } else if !classic && matches!(library, LIBRARY_ALL | LIBRARY_UNFINISHED) {
        ui.set_library(LIBRARY_NOW);
        ui.set_category("".into());
    }
}

/// The time for something of today, the day for anything older.
fn short_time(millis: i64, today: i64) -> String {
    if local_day(millis) == today {
        return clock_text(millis);
    }
    let text = util::format_timestamp(millis);
    text.split(' ').next().unwrap_or_default().to_string()
}

/// Heading over the files of one day.
fn day_label(millis: i64, today: i64, vietnamese: bool) -> String {
    let key = match today - local_day(millis) {
        0 => "Today",
        1 => "Yesterday",
        _ => {
            let text = util::format_timestamp(millis);
            let date = text.split(' ').next().unwrap_or_default();
            let parts: Vec<&str> = date.split('-').collect();
            return match (vietnamese, parts.as_slice()) {
                (true, [y, m, d]) => format!("{d}/{m}/{y}"),
                _ => date.to_string(),
            };
        }
    };
    if vietnamese {
        crate::i18n::vi(key).to_string()
    } else {
        key.to_string()
    }
}

/// Toolbar strip after the selection rules. Empty selection disables every
/// task action. One real task uses that task's predicates, and the Resume
/// slot becomes Retry for a single Failed task. Several real tasks enable
/// Pause, Resume, or Remove only when every selected task accepts that
/// action; Cancel, Open, Folder, and Copy stay off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StripEnablement {
    pub(crate) resume: bool,
    pub(crate) retry: bool,
    pub(crate) pause: bool,
    pub(crate) cancel: bool,
    pub(crate) remove: bool,
    pub(crate) open_file: bool,
    pub(crate) open_folder: bool,
    pub(crate) copy_url: bool,
}

pub(crate) fn strip_enablement(tasks: &[StripCaps]) -> StripEnablement {
    let off = StripEnablement {
        resume: false,
        retry: false,
        pause: false,
        cancel: false,
        remove: false,
        open_file: false,
        open_folder: false,
        copy_url: false,
    };
    match tasks {
        [] => off,
        [task] => StripEnablement {
            resume: task.can_resume || task.can_retry,
            retry: task.can_retry,
            pause: task.can_pause,
            cancel: task.can_cancel,
            remove: task.can_remove,
            open_file: task.can_open_file,
            open_folder: task.can_open_folder,
            copy_url: task.can_copy,
        },
        many => StripEnablement {
            resume: many.iter().all(|task| task.can_resume),
            retry: false,
            pause: many.iter().all(|task| task.can_pause),
            cancel: false,
            remove: many.iter().all(|task| task.can_remove),
            open_file: false,
            open_folder: false,
            copy_url: false,
        },
    }
}

fn selection_size(sizes: impl Iterator<Item = Option<u64>>) -> (u128, i32) {
    sizes.fold((0, 0), |(total, unknown), size| match size {
        Some(bytes) => (total + u128::from(bytes), unknown),
        None => (total, unknown + 1),
    })
}

#[test]
fn selection_totals_preserve_unknown_and_large_sizes() {
    assert_eq!(
        selection_size([Some(20), None, Some(30)].into_iter()),
        (50, 1)
    );
    assert_eq!(
        selection_size([Some(u64::MAX), Some(1)].into_iter()),
        (1u128 << 64, 0)
    );
    assert_eq!(selection_size(std::iter::empty()), (0, 0));
}

fn publish_strip(ui: &AppWindow, snapshots: &[TaskSnapshot], selected: &BTreeSet<u64>) {
    let caps: Vec<StripCaps> = snapshots
        .iter()
        .filter(|task| selected.contains(&task.id))
        .map(|task| caps_for_state(task.state))
        .collect();
    let enable = strip_enablement(&caps);
    ui.set_can_strip_resume(enable.resume);
    ui.set_can_strip_pause(enable.pause);
    ui.set_can_strip_cancel(enable.cancel);
    ui.set_can_strip_remove(enable.remove);
    ui.set_can_strip_open(enable.open_file);
    ui.set_can_strip_folder(enable.open_folder);
    ui.set_can_strip_copy(enable.copy_url);
    ui.set_can_strip_retry(enable.retry);
    ui.set_recyclable_count(caps.iter().filter(|c| c.can_open_file).count() as i32);
}

/// A1 menu enablement. Same snapshot, same pruned selection as the strip, and
/// the same capability model, so a greyed menu item and a refused command id
/// can never disagree.
fn publish_menu(ui: &AppWindow, snapshots: &[TaskSnapshot], selected: &BTreeSet<u64>) {
    let state = command_state(snapshots, selected);
    ui.set_menu_state(MenuState {
        add_url: state.add_url,
        batch: state.batch,
        import: state.import,
        pause_all: state.pause_all,
        resume_all: state.resume_all,
        scheduler: state.scheduler,
        speed_limit: state.speed_limit,
        columns: state.columns,
        categories: state.categories,
        show_details: state.show_details,
        find: state.find,
        about: state.about,
    });
}

/// Run one menu command id. The guard is the same projection that painted the
/// item, so a disabled command cannot be invoked through its alias - not by a
/// stale popup, not by a hand-written id.
fn invoke_command(g: &Rc<Gui>, command: Command) {
    let snapshots = g.engine.snapshot();
    let selected = g.selection.borrow().selected.clone();
    if !command_state(&snapshots, &selected).enabled(command) {
        tracing::debug!(id = command.id(), "menu command refused: disabled");
        return;
    }
    let Some(ui) = g.ui.upgrade() else { return };
    match command {
        Command::AddUrl => crate::quick_add::open(g),
        Command::Columns => ui.invoke_show_columns(),
        Command::Categories => ui.set_view(2),
        Command::About => ui.set_view(3),
        Command::Scheduler => ui.set_view(4),
        Command::SpeedLimit => {
            ui.set_settings_page(1);
            ui.set_view(2);
        }
        Command::Find => focus_filter(g),
        Command::PauseAll => all_act(g, true),
        Command::ResumeAll => all_act(g, false),
        Command::ShowDetails => {
            if let Some(id) = sole_selected(g) {
                crate::detail_manual::open(g, id);
            }
        }
        // Placeholders are refused by the guard above; nothing dispatches them.
        Command::Batch | Command::Import => {}
    }
}

/// Ctrl-F and View > Find open the search field in the caption strip.
fn focus_filter(g: &Rc<Gui>) {
    let Some(ui) = g.ui.upgrade() else { return };
    ui.invoke_focus_filter();
}

pub(crate) fn row_from(s: &TaskSnapshot, vietnamese: bool, selected: bool) -> TaskRow {
    let downloading = s.state == TaskState::Downloading;
    let (transport, transport_label) = transport_labels(s, vietnamese);
    let speed = if s.verify_bps > 0.0 {
        format!(
            "{} {}",
            if vietnamese { "xác minh" } else { "verifying" },
            crate::num::human_speed(s.verify_bps)
        )
    } else if downloading && s.speed_bps > 0.0 {
        crate::num::human_speed(s.speed_bps)
    } else {
        String::new()
    };
    let eta = if downloading && s.speed_bps > 1.0 && s.eta_secs.is_finite() {
        if vietnamese {
            format!("còn {}", util::human_eta(s.eta_secs))
        } else {
            format!("{} left", util::human_eta(s.eta_secs))
        }
    } else {
        String::new()
    };
    // Row meta is narrow: show a short digest, with a tick when the computed
    // value matches, instead of the full "expected = computed" pair.
    let hash = match (&s.expected_hash, &s.computed_hash) {
        (Some(e), Some(c)) => {
            let algo = e.split_once(':').map(|(a, _)| a).unwrap_or("hash");
            // The snapshot only carries the 12-hex display digest, so a match
            // is a prefix match against the full computed hex.
            if digest_of(c)
                .to_ascii_lowercase()
                .starts_with(&digest_of(e).to_ascii_lowercase())
            {
                format!("{algo} ✓")
            } else {
                format!("{} ≠ {:.12}", short_hash(e), digest_of(c))
            }
        }
        (Some(e), None) => short_hash(e),
        _ => String::new(),
    };

    let name = display_name(s);
    let caps = caps_for_state(s.state);
    TaskRow {
        id: s.id as f32,
        key: SharedString::from(s.id.to_string()),
        selected,
        name: SharedString::from(name.clone()),
        url: SharedString::from(s.url.clone()),
        state: SharedString::from(s.state.as_str()),
        state_label: SharedString::from(state_label_with_retry(s, vietnamese)),
        received_text: SharedString::from(crate::num::human_bytes(s.received as f64)),
        total_text: SharedString::from(match s.total_size {
            Some(t) => crate::num::human_bytes(t as f64),
            None => "unknown size".to_string(),
        }),
        percent: if s.state == TaskState::Completed {
            1.0
        } else {
            s.fraction.map(|f| f as f32).unwrap_or(-1.0)
        },
        speed_text: SharedString::from(speed),
        eta_text: SharedString::from(eta),
        transport: SharedString::from(transport),
        transport_label: SharedString::from(transport_label),
        segments_text: SharedString::from(format!(
            "{} {}",
            s.active_requests,
            if vietnamese { "yêu cầu" } else { "req" }
        )),
        error_text: SharedString::from(error_text(s, vietnamese)),
        path_text: SharedString::from(s.final_path.clone()),
        created_text: SharedString::from(util::format_timestamp(s.created_at)),
        can_pause: caps.can_pause,
        can_resume: caps.can_resume,
        can_cancel: caps.can_cancel,
        can_retry: caps.can_retry,
        can_open_file: caps.can_open_file,
        can_open_folder: caps.can_open_folder,
        can_remove: caps.can_remove,
        can_dismiss: false,
        hash_text: SharedString::from(hash),
        glyph: SharedString::from(glyph_for(&name)),
        host: crate::quick_add::host_of(&s.url).into(),
        ..Default::default()
    }
}

/// A read-only recovery row for one lost-commit integration record (see
/// the refresh site). `state` uses the wire vocabulary
/// (recovery-required); the label goes through the I18n translator like
/// every state label. Size shows the browser's hint when one exists.
fn recovery_row(e: &RecoveryEntry, _vietnamese: bool) -> TaskRow {
    let url = e.url.clone().unwrap_or_default();
    let name = e
        .filename_hint
        .clone()
        .filter(|n| !n.is_empty())
        .or_else(|| {
            url::Url::parse(&url)
                .ok()
                .and_then(|u| util::filename_from_url(&u))
        })
        .unwrap_or_else(|| url.clone());
    let detail = match &e.outcome {
        Some(o) => format!("Browser integration needs recovery ({o})"),
        None => "Browser integration needs recovery".to_string(),
    };
    let host = crate::quick_add::host_of(&url);
    TaskRow {
        id: -1.0,
        key: SharedString::from(format!("recovery:{}", e.tx)),
        selected: false,
        name: SharedString::from(name.clone()),
        url: SharedString::from(url),
        state: SharedString::from("recovery-required"),
        state_label: SharedString::from("Needs recovery"),
        received_text: SharedString::from(crate::num::human_bytes(0.0)),
        total_text: SharedString::from(match e.size_hint {
            Some(t) => crate::num::human_bytes(t as f64),
            None => "unknown size".to_string(),
        }),
        percent: -1.0,
        speed_text: SharedString::from(""),
        eta_text: SharedString::from(""),
        transport: SharedString::from(""),
        transport_label: SharedString::from(""),
        segments_text: SharedString::from(""),
        error_text: SharedString::from(detail),
        path_text: SharedString::from(""),
        created_text: SharedString::from(util::format_timestamp(e.committed_at_ms)),
        can_pause: false,
        can_resume: false,
        can_cancel: false,
        can_retry: false,
        can_open_file: false,
        can_open_folder: false,
        can_remove: false,
        can_dismiss: false,
        hash_text: SharedString::from(""),
        glyph: SharedString::from(glyph_for(&name)),
        host: host.into(),
        ..Default::default()
    }
}

/// Read-only expired-integration notice. The sentence is the English i18n key
/// in `state_label` (the row translates it) and already translated in the
/// meta line. No task actions: every `can_*` flag stays false.
fn notice_row(notice: &ExpiredNotice, vietnamese: bool) -> TaskRow {
    let message = if vietnamese {
        crate::i18n::vi(EXPIRED_INTEGRATION_TEXT).to_string()
    } else {
        EXPIRED_INTEGRATION_TEXT.to_string()
    };
    let name = if notice.filename.is_empty() {
        message.clone()
    } else {
        notice.filename.clone()
    };
    TaskRow {
        id: -1.0,
        key: SharedString::from(notice_row_key(&notice.caller, &notice.tx)),
        selected: false,
        name: SharedString::from(name.clone()),
        url: SharedString::from(notice.url.clone()),
        state: SharedString::from("expired-integration"),
        state_label: SharedString::from(EXPIRED_INTEGRATION_TEXT),
        received_text: SharedString::from(""),
        total_text: SharedString::from(match notice.size_hint {
            Some(size) => crate::num::human_bytes(size as f64),
            None => String::new(),
        }),
        percent: -1.0,
        speed_text: SharedString::from(""),
        eta_text: SharedString::from(""),
        transport: SharedString::from("?"),
        transport_label: SharedString::from(""),
        segments_text: SharedString::from(""),
        error_text: SharedString::from(message),
        path_text: SharedString::from(""),
        created_text: SharedString::from(util::format_timestamp(notice.at_ms)),
        can_pause: false,
        can_resume: false,
        can_cancel: false,
        can_retry: false,
        can_open_file: false,
        can_open_folder: false,
        can_remove: false,
        can_dismiss: true,
        hash_text: SharedString::from(""),
        glyph: SharedString::from(if notice.filename.is_empty() {
            "FILE"
        } else {
            glyph_for(&name)
        }),
        host: crate::quick_add::host_of(&notice.url).into(),
        ..Default::default()
    }
}

/// Category badge for the downloads table, derived from the file extension.
pub(crate) fn glyph_for(name: &str) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "iso" | "img" | "wim" | "esd" | "vhd" | "vhdx" => "ISO",
        "zip" | "7z" | "rar" | "tar" | "gz" | "xz" | "bz2" | "zst" | "tgz" => "ZIP",
        "exe" | "msi" | "appx" | "msix" => "EXE",
        "mp4" | "mkv" | "avi" | "mov" | "webm" | "m4v" | "wmv" | "flv" | "ts" => "VID",
        "mp3" | "flac" | "wav" | "m4a" | "ogg" | "opus" | "aac" | "wma" => "AUD",
        "pdf" => "PDF",
        "doc" | "docx" | "odt" | "rtf" | "txt" | "md" => "DOC",
        "xls" | "xlsx" | "csv" | "ods" => "XLS",
        "ppt" | "pptx" | "odp" => "PPT",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "heic" => "IMG",
        "apk" | "deb" | "rpm" | "dmg" | "pkg" => "PKG",
        _ => "FILE",
    }
}

/// (free bytes, total bytes) of the volume that holds `path`; (0, 0) if the
/// OS call fails, which the UI renders as "measuring…".
pub(crate) fn disk_stats(path: &std::path::Path) -> (u64, u64) {
    usagi::util::volume_space(path).unwrap_or((0, 0))
}

// ------------------------------------------------------------------ actions

fn submit_add(g: &Rc<Gui>) {
    // Manual Add Download does not open a detail window. The only opener
    // is the integration dialog's Download action (`DetailSource::IntegrationDownload`).
    let Some(ui) = g.ui.upgrade() else { return };
    let urls = ui.get_add_urls().to_string();
    if !urls
        .lines()
        .any(|line| !line.trim().is_empty() && !line.trim().starts_with('#'))
    {
        toast(g, "Enter at least one download URL".into(), true);
        return;
    }
    let dir = ui.get_add_dir().to_string();
    let hash = ui.get_add_hash().to_string();
    let segments = ui.get_add_segments();
    let transport = transport_from_index(ui.get_add_transport_index());
    let start = ui.get_add_start_index();

    let expected = if hash.trim().is_empty() {
        None
    } else {
        match ExpectedHash::parse(hash.trim()) {
            Ok(h) => Some(h),
            Err(e) => {
                toast(g, format!("bad checksum: {e}"), true);
                return;
            }
        }
    };

    let mut added = 0usize;
    let mut queued = Vec::new();
    let mut last_error = String::new();
    for line in urls.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut req = AddRequest::new(line);
        // G2: pass Some only for an explicit user choice (typed or browsed,
        // even when it equals the default). An untouched or cleared field
        // stays None so the engine may auto-route by category.
        if *g.add_dir_explicit.borrow() && !dir.trim().is_empty() {
            req = req.dest_dir(dir.trim());
        }
        if segments > 0 {
            req = req.segments(segments as u32);
        }
        if let Some(h) = expected.clone() {
            req = req.expected_hash(h);
        }
        if let Some(referrer) = g.add_referrers.borrow().get(line) {
            req = req.referer(referrer);
        }
        req = req.transport_pref(transport).start_paused(start != 0);
        match g.engine.add(req) {
            Ok(id) => {
                added += 1;
                queued.push(id);
            }
            Err(e) => last_error = e.to_string(),
        }
    }
    if added == 0 && !last_error.is_empty() {
        toast(g, last_error, true);
        return;
    }
    if start == 1 {
        crate::queue_page::add(g, &queued, 0);
    }
    ui.set_add_urls(SharedString::default());
    ui.set_add_preview(SharedString::default());
    ui.set_add_url_count(0);
    g.add_referrers.borrow_mut().clear();
    *g.add_dir_explicit.borrow_mut() = false;
    ui.set_view(0);
    toast(
        g,
        if added == 1 {
            "download added".to_string()
        } else {
            format!("{added} {}", ui.invoke_translate("downloads added".into()))
        },
        false,
    );
    refresh(g);
}

/// Links the Add page will submit: non-empty lines that are not `#`
/// comments, the same rule `submit_add` applies.
fn count_add_links(urls: &str) -> usize {
    urls.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .count()
}

/// Add page Paste: appends the clipboard text to the list, on a new line
/// when the list already has text. Nothing is read beyond the clipboard
/// and nothing starts; the list is still the user's to submit.
fn paste_into_add(g: &Rc<Gui>) {
    let Some(ui) = g.ui.upgrade() else { return };
    let Some(text) = read_clipboard_text().filter(|t| !t.trim().is_empty()) else {
        toast(
            g,
            "The clipboard has no text. Copy a URL, then press Paste.".into(),
            true,
        );
        return;
    };
    let current = ui.get_add_urls().to_string();
    let joined = if current.trim().is_empty() {
        text.trim().to_string()
    } else {
        format!("{}\n{}", current.trim_end(), text.trim())
    };
    ui.set_add_urls(SharedString::from(joined));
    update_add_preview(g);
}

/// Links chosen on a page in the browser: they join the list on the Add
/// page, where the person picks the folder and starts them. Nothing is
/// requested before that.
pub(crate) fn list_page_links(g: &Rc<Gui>, links: Vec<usagi::integration::PageLink>) {
    let Some(ui) = g.ui.upgrade() else { return };
    let current = ui.get_add_urls().to_string();
    let mut lines: Vec<&str> = current.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let mut listed: HashSet<&str> = lines.iter().copied().collect();
    for link in &links {
        if listed.insert(&link.url) {
            lines.push(&link.url);
        }
        if let Some(referrer) = &link.referrer {
            g.add_referrers.borrow_mut().insert(link.url.clone(), referrer.clone());
        }
    }
    ui.set_add_urls(SharedString::from(lines.join("\n")));
    ui.set_view(1);
    update_add_preview(g);
    show_main_window(g);
}

/// G2 Add-form preview: the provisional destination for the first URL,
/// computed with the engine's own classifier. Shown only while
/// auto-categorize is on and no explicit folder was chosen; the final name
/// is known only after the probe, so the text is marked provisional and
/// nothing is created on disk.
fn update_add_preview(g: &Rc<Gui>) {
    let Some(ui) = g.ui.upgrade() else { return };
    ui.set_add_url_count(count_add_links(ui.get_add_urls().as_str()) as i32);
    let settings = g.engine.settings();
    if !settings.auto_categorize || *g.add_dir_explicit.borrow() {
        ui.set_add_preview(SharedString::default());
        return;
    }
    let first = ui
        .get_add_urls()
        .to_string()
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))
        .unwrap_or("")
        .to_string();
    let preview = url::Url::parse(&first)
        .ok()
        .and_then(|u| util::filename_from_url(&u))
        .and_then(|name| {
            usagi::category::preview_dest(
                &settings.download_dir(),
                Some(&name),
                &settings.category_rules(),
            )
        })
        .map(|p| {
            format!(
                "{}: {}",
                ui.invoke_translate("Provisional destination".into()),
                util::display_path(&p)
            )
        })
        .unwrap_or_default();
    ui.set_add_preview(SharedString::from(preview));
}

fn save_settings(g: &Rc<Gui>) {
    save_settings_with(g, false);
}

/// Settings save on change (redesign): same write as Save, without the
/// "settings saved" toast on success. Errors still surface.
fn save_settings_quiet(g: &Rc<Gui>) {
    save_settings_with(g, true);
}

fn save_settings_with(g: &Rc<Gui>, quiet: bool) {
    let Some(ui) = g.ui.upgrade() else { return };
    let mut s = g.engine.settings();
    // A preceding immediate preference command may still be queued. Read the
    // current controls so Save cannot enqueue older appearance values after it.
    read_appearance(&ui, &mut s);
    s.max_concurrent_tasks = ui.get_set_max_tasks().max(1) as u32;
    s.segments_per_task = ui.get_set_segments().max(1) as u32;
    s.default_download_dir = ui.get_set_download_dir().to_string();
    s.transport_pref = transport_from_index(ui.get_set_transport_index());
    s.conflict_policy = match ui.get_set_conflict_index() {
        1 => ConflictPolicy::Overwrite,
        2 => ConflictPolicy::Fail,
        _ => ConflictPolicy::UniqueSuffix,
    };
    s.http3_enabled = ui.get_set_http3();
    s.verify_checksums = ui.get_set_verify();
    s.auto_categorize = ui.get_set_auto_categorize();
    s.close_to_tray = ui.get_set_close_to_tray();
    s.minimize_to_tray = ui.get_set_minimize_to_tray();
    s.start_minimized = ui.get_set_start_minimized();
    s.start_with_windows = ui.get_set_start_with_windows();
    if !s.open_file_on_complete && ui.get_set_open_file_on_complete() {
        // Ignore completions that predate opt-in, including queued events.
        g.auto_open_seen.borrow_mut().extend(
            g.engine
                .snapshot()
                .iter()
                .filter(|s| s.state == TaskState::Completed)
                .map(|s| s.id),
        );
    }
    s.open_file_on_complete = ui.get_set_open_file_on_complete();
    s.notify_on_finish = ui.get_set_notify_on_finish();
    s.auto_retry = ui.get_set_auto_retry();
    s.resume_on_start = ui.get_set_resume_on_start();
    s.sounds = usagi::config::SOUND_CHOICES[ui.get_set_sounds().clamp(0, 2) as usize].into();
    crate::sound::choose(&s.sounds, ui.get_theme_family());
    ui.global::<crate::Material>().set_touch_sounds(crate::sound::touches());
    s.extract_on_complete = ui.get_set_extract_on_complete();
    s.keep_awake = ui.get_set_keep_awake();
    s.draw_on_cpu = ui.get_set_draw_on_cpu();
    s.user_agent = ui.get_set_user_agent().to_string();
    s.chrome_extension_id = ui.get_set_chrome_extension_id().to_string();
    s.log_level = match ui.get_set_log_index() {
        0 => "off".into(),
        1 => "error".into(),
        2 => "warn".into(),
        4 => "debug".into(),
        5 => "trace".into(),
        _ => "info".into(),
    };
    s.sanitize();
    match g.engine.update_settings(s.clone()) {
        Ok(()) => {
            crate::life::follow_level(&s.log_level);
            // G3 C2: the Run entry follows the saved toggle immediately.
            match crate::startup::sync(s.start_with_windows, s.start_minimized) {
                Ok(()) => {
                    if !quiet {
                        toast(g, "settings saved".into(), false);
                    }
                }
                Err(e) => toast(g, e, true),
            }
        }
        Err(e) => toast(g, e.to_string(), true),
    }
    // The total speed limit lives in the engine's speed policies, not in
    // Settings. A custom value the presets do not list is kept as it is.
    let current = g.engine.speed_limit();
    let wanted = match crate::speed_limit::choice(ui.get_set_speed_limit_index(), current) {
        crate::speed_limit::Choice::Off => None,
        crate::speed_limit::Choice::BytesPerSec(b) => Some(b),
        crate::speed_limit::Choice::Keep => current,
    };
    if wanted != current {
        if let Err(e) = g.engine.set_speed_limit(wanted) {
            toast(g, e.to_string(), true);
        }
    }
    push_settings_to_ui(&ui, &s, g.update_layout.as_ref());
    publish_speed_limit(&ui, &g.engine);
    refresh_browser_rows(g);
    ui.set_http3_available(g.engine.net().http3_available());
}

// ------------------------------------------------- category editor (A2)

/// Project the effective rules into editor rows. Built-in ids are localized
/// for display while the id underneath stays stable across rename and
/// language. "Other" is the fallthrough: no suffix list, not removable.
fn category_rule_rows(rules: &[CategoryRule], vietnamese: bool) -> Vec<CategoryRuleRow> {
    rules
        .iter()
        .map(|rule| CategoryRuleRow {
            id: SharedString::from(rule.id.as_str()),
            label: SharedString::from(category_item_label(&rule.id, vietnamese)),
            folder: SharedString::from(rule.folder.as_str()),
            suffixes: SharedString::from(rule.suffixes.join(", ")),
            removable: rule.id != "other",
            fallthrough: rule.id == "other",
        })
        .collect()
}

fn publish_category_rules(g: &Gui, ui: &AppWindow, rules: &[CategoryRule]) {
    let rows = category_rule_rows(rules, ui.get_language_index() == 1);
    if g.category_rules.row_count() == rows.len() {
        for (index, row) in rows.into_iter().enumerate() {
            g.category_rules.set_row_data(index, row);
        }
    } else {
        g.category_rules.set_vec(rows);
    }
}

/// Open the editor form. `None` starts a blank New; `Some(id)` loads that
/// rule for Edit. Form state lives in window properties, separate from the
/// list model, so a list rebuild never resets an open form.
fn open_category_editor(g: &Rc<Gui>, id: Option<&str>) {
    let Some(ui) = g.ui.upgrade() else { return };
    let rules = g.engine.settings().category_rules();
    match id {
        None => {
            ui.set_set_category_edit_id(SharedString::default());
            ui.set_set_category_edit_folder(SharedString::default());
            ui.set_set_category_edit_suffixes(SharedString::default());
            ui.set_set_category_edit_is_new(true);
            ui.set_set_category_edit_fallthrough(false);
        }
        Some(id) => {
            let Some(rule) = rules.iter().find(|r| r.id == id) else {
                toast(g, format!("category `{id}` no longer exists"), true);
                return;
            };
            ui.set_set_category_edit_id(SharedString::from(rule.id.as_str()));
            ui.set_set_category_edit_folder(SharedString::from(rule.folder.as_str()));
            ui.set_set_category_edit_suffixes(SharedString::from(rule.suffixes.join(", ")));
            ui.set_set_category_edit_is_new(false);
            ui.set_set_category_edit_fallthrough(rule.id == "other");
        }
    }
    ui.set_set_category_edit_error(SharedString::default());
    ui.set_set_category_editor_open(true);
}

/// The category folder is exactly one child-folder name under the
/// download root (validate_folder_name), so Browse fills the field with
/// the picked folder's leaf name - never the absolute path, which
/// validation would refuse. A root pick has no leaf name.
pub(crate) fn category_folder_leaf(path: &std::path::Path) -> Option<String> {
    path.file_name()
        .map(|name| name.to_string_lossy().to_string())
}

/// DLG1 Unit 3: Browse... in CategoryEditDialog. Reuses the rfd folder
/// picker of pick_into; only the leaf name lands in the form.
fn browse_category_folder(g: &Rc<Gui>) {
    let Some(ui) = g.ui.upgrade() else { return };
    let dialog = rfd::FileDialog::new().set_title(
        ui.invoke_translate("Choose a download folder".into())
            .as_str(),
    );
    let Some(dir) = dialog.pick_folder() else {
        return;
    };
    match category_folder_leaf(&dir) {
        Some(leaf) => {
            ui.set_set_category_edit_folder(SharedString::from(leaf));
            ui.set_set_category_edit_error(SharedString::default());
        }
        None => {
            ui.set_set_category_edit_error(SharedString::from(
                "pick a folder below the drive root; the category folder is one child name",
            ));
        }
    }
}

fn cancel_category_edit(g: &Rc<Gui>) {
    let Some(ui) = g.ui.upgrade() else { return };
    ui.set_set_category_editor_open(false);
    ui.set_set_category_edit_error(SharedString::default());
}

/// Persist the form. Read the latest live settings once, overlay only the
/// category set, validate before save, then save synchronously - the same
/// path as the sidebar toggle and quick-add. A validation or store failure
/// leaves the form open with the reason and the durable store untouched.
/// Success closes the form and refreshes the sidebar and editor projections.
fn save_category_edit(g: &Rc<Gui>) {
    let Some(ui) = g.ui.upgrade() else { return };
    let folder = ui.get_set_category_edit_folder().to_string();
    let suffixes = ui.get_set_category_edit_suffixes().to_string();
    let is_new = ui.get_set_category_edit_is_new();
    let id = ui.get_set_category_edit_id().to_string();
    let mut settings = g.engine.settings();
    let rules = settings.category_rules();
    let edit = if is_new {
        crate::integration_dialog::CategoryEdit::New {
            folder: &folder,
            suffixes: &suffixes,
        }
    } else {
        crate::integration_dialog::CategoryEdit::Edit {
            id: &id,
            folder: &folder,
            suffixes: &suffixes,
        }
    };
    let next = match crate::integration_dialog::apply_category_edit(&rules, edit) {
        Ok(next) => next,
        Err(error) => {
            ui.set_set_category_edit_error(SharedString::from(error));
            return;
        }
    };
    settings.categories = Some(next);
    if let Err(error) = g.engine.save_settings(settings) {
        ui.set_set_category_edit_error(SharedString::from(error.to_string()));
        return;
    }
    ui.set_set_category_editor_open(false);
    ui.set_set_category_edit_error(SharedString::default());
    toast(g, "category saved".into(), false);
    refresh_ui(g);
}

/// Remove a category. "Other" is refused by the overlay. The same
/// read-latest + synchronous save path applies; on success the sidebar
/// selection falls back to All if it pointed at the removed id, and an
/// editor open on that id closes.
fn remove_category(g: &Rc<Gui>, id: &str) {
    let Some(ui) = g.ui.upgrade() else { return };
    let mut settings = g.engine.settings();
    let rules = settings.category_rules();
    let next = match crate::integration_dialog::apply_category_edit(
        &rules,
        crate::integration_dialog::CategoryEdit::Remove { id },
    ) {
        Ok(next) => next,
        Err(error) => {
            toast(g, error, true);
            return;
        }
    };
    settings.categories = Some(next);
    if let Err(error) = g.engine.save_settings(settings) {
        toast(g, error.to_string(), true);
        return;
    }
    if ui.get_category().as_str() == id {
        ui.set_category(SharedString::default());
    }
    if ui.get_set_category_editor_open() && ui.get_set_category_edit_id().as_str() == id {
        ui.set_set_category_editor_open(false);
        ui.set_set_category_edit_error(SharedString::default());
    }
    toast(g, "category removed".into(), false);
    refresh_ui(g);
}

/// One immediate capture switch. The coordinator reads `Settings.capture`
/// for every offer, so the decision side changes at once. The auto-start
/// bit is also written to the host-visible file because the host may need
/// it while UDM is not running. A failed settings write reverts the switch.
fn set_capture_toggle(g: &Rc<Gui>, which: &str, enabled: bool) {
    let mut settings = g.engine.settings();
    match which {
        "capture" => settings.capture.enabled = enabled,
        "send-context" => settings.capture.send_context = enabled,
        "auto-start" => settings.capture.browser_may_start_udm = enabled,
        "ask" => settings.capture.ask = enabled,
        _ => return,
    }
    settings.capture.rev = settings.capture.rev.saturating_add(1);
    if let Err(error) = g.engine.save_settings(settings.clone()) {
        if let Some(ui) = g.ui.upgrade() {
            match which {
                "capture" => ui.set_set_capture_enabled(!enabled),
                "send-context" => ui.set_set_capture_send_context(!enabled),
                "ask" => ui.set_set_capture_ask(!enabled),
                _ => ui.set_set_capture_auto_start(!enabled),
            }
        }
        toast(g, error.to_string(), true);
        return;
    }
    if which == "auto-start" {
        let dir = usagi::integration::data_dir(g.engine.paths());
        if let Err(error) = usagi::capture_rules::write_host_settings(&dir, &settings.capture) {
            toast(
                g,
                format!("capture host settings not written: {error}"),
                true,
            );
            return;
        }
    }
    toast(g, "capture setting saved".into(), false);
}

// ------------------------------------------------- updater surface (W2)

/// Write the checks flag on the install base. Checks resolve on by default;
/// turning them off writes durable `off` content rather than deleting the
/// file (a deletion would resurrect the default). The scheduler reads the
/// resolved state in its poll: enabling starts the 6-hour clock but fires no
/// check by itself, and off stops new checks from starting while a check
/// already running finishes. On failure the checkbox reverts.
fn set_update_checks(g: &Rc<Gui>, enabled: bool) {
    let Some(layout) = g.update_layout.as_ref() else {
        if let Some(ui) = g.ui.upgrade() {
            ui.set_set_checks_enabled(!enabled);
        }
        toast(g, "cannot locate the install directory".into(), true);
        return;
    };
    match usagi::updater::set_checks_enabled(layout, enabled) {
        Ok(()) => {
            if let Some(ui) = g.ui.upgrade() {
                ui.set_set_checks_enabled(enabled);
            }
            toast(
                g,
                if enabled {
                    "update checks enabled"
                } else {
                    "update checks disabled"
                }
                .into(),
                false,
            );
        }
        Err(e) => {
            if let Some(ui) = g.ui.upgrade() {
                ui.set_set_checks_enabled(!enabled);
            }
            toast(g, e.to_string(), true);
        }
    }
}

// ------------------------------------------------- clipboard intake (A4)

/// Start or stop the Windows clipboard listener to match the opt-in. On a
/// listener-start failure monitoring reverts to off (the checkbox follows),
/// so the app never claims to watch a clipboard it cannot read. Stopping
/// unregisters the listener and drops the channel; the monitor's ephemeral
/// dedup keys are cleared by `set_enabled(false)`.
fn apply_clipboard_listener(g: &Rc<Gui>, enabled: bool) {
    if enabled {
        if g.clipboard_listener.borrow().is_none() {
            match crate::parity::clipboard::native::Listener::start() {
                Some((listener, rx)) => {
                    *g.clipboard_listener.borrow_mut() = Some(listener);
                    *g.clipboard_rx.borrow_mut() = Some(rx);
                }
                None => {
                    tracing::warn!("clipboard listener could not start; monitoring stays off");
                    g.clipboard.borrow_mut().set_enabled(false);
                    if let Some(ui) = g.ui.upgrade() {
                        ui.set_set_clipboard_monitor(false);
                    }
                }
            }
        }
    } else {
        let taken = g.clipboard_listener.borrow_mut().take();
        if let Some(mut listener) = taken {
            listener.stop();
        }
        *g.clipboard_rx.borrow_mut() = None;
    }
}

/// The Settings opt-in toggle. Persists the durable choice in the store's
/// additive intake key, starts/stops the listener and discloses the state.
/// GA4: enabling only arms intake; no probe or download happens here.
pub fn set_clipboard_monitor(g: &Rc<Gui>, enabled: bool) {
    g.clipboard.borrow_mut().set_enabled(enabled);
    apply_clipboard_listener(g, enabled);
    let actual = g.clipboard.borrow().is_enabled();
    let prefs = usagi::store::IntakePreferences {
        clipboard_monitor: actual,
    };
    if let Err(e) = g.engine.store().save_intake_preferences(&prefs) {
        tracing::warn!(error = %e, "cannot persist intake preferences");
    }
    if let Some(ui) = g.ui.upgrade() {
        ui.set_set_clipboard_monitor(actual);
    }
    toast(
        g,
        if actual {
            "clipboard monitoring on"
        } else {
            "clipboard monitoring off"
        }
        .into(),
        false,
    );
}

/// Apply the persisted opt-in at startup. A store with no intake key (or one
/// upgraded from an older schema) defaults off, so a restart while off stays
/// off and never reads the clipboard.
fn init_clipboard(g: &Rc<Gui>) {
    let saved = g
        .engine
        .store()
        .load_intake_preferences()
        .ok()
        .flatten()
        .map(|p| p.clipboard_monitor)
        .unwrap_or(false);
    if let Some(ui) = g.ui.upgrade() {
        ui.set_set_clipboard_monitor(saved);
    }
    if saved {
        g.clipboard.borrow_mut().set_enabled(true);
        apply_clipboard_listener(g, true);
    }
}

/// Refresh path: drain clipboard texts the listener forwarded and run them
/// through the opt-in monitor. One eligible URL opens the reviewed draft; a
/// list opens the explicit batch preview. Rejected text is dropped, never
/// logged or stored. Nothing here touches the network (GA4).
fn drain_clipboard(g: &Rc<Gui>) {
    if !g.clipboard.borrow().is_enabled() {
        return;
    }
    let mut texts = Vec::new();
    {
        let rx = g.clipboard_rx.borrow();
        let Some(rx) = rx.as_ref() else { return };
        while let Ok(text) = rx.try_recv() {
            texts.push(text);
        }
    }
    for text in texts {
        let intake = g.clipboard.borrow_mut().ingest(&text);
        if let crate::parity::clipboard::Intake::Urls(urls) = intake {
            match crate::parity::clipboard::route(urls) {
                Some(crate::parity::clipboard::Route::Draft(url)) => {
                    crate::quick_add::open_with_url(g, &url)
                }
                Some(crate::parity::clipboard::Route::Batch(list)) => {
                    crate::quick_add::open_batch(g, &list)
                }
                None => {}
            }
        }
    }
}

// ------------------------------------------------- browser integration (items 1-3)

/// Push the browser rows' live state into the Settings view (item 2):
/// toggle from the HKCU host key, status tier from the journal, the
/// registration-broken fault from the startup repair. Called at setup,
/// after every toggle, after Save, and (throttled) from the poll while
/// the Settings view is open. The Chrome ID field shows the stored
/// setting, or the registered caller when the setting is empty (the
/// user registered from the host CLI, or an earlier session did).
fn refresh_browser_rows(g: &Rc<Gui>) {
    let Some(ui) = g.ui.upgrade() else { return };
    let settings = g.engine.settings();
    let chrome_id = if settings.chrome_extension_id.is_empty() {
        crate::browser::registered_caller_ext_id(&g.paths, "chromium").unwrap_or_default()
    } else {
        settings.chrome_extension_id.clone()
    };
    ui.set_set_chrome_extension_id(SharedString::from(chrome_id));
    ui.set_set_browser_hint_visible(!settings.browser_hint_dismissed);
    // Family rows: each subtitle names the members the detection
    // tables find on this machine.
    let roots = crate::browser::Roots::from_env();
    let chromium_detected =
        crate::browser::detect_members(crate::browser::CHROMIUM_MEMBERS, &roots);
    let gecko_detected = crate::browser::detect_members(crate::browser::GECKO_MEMBERS, &roots);
    let member_names = |detected: &[crate::browser::DetectedMember]| {
        detected
            .iter()
            .map(|d| d.member.display)
            .collect::<Vec<_>>()
            .join(", ")
    };
    ui.set_set_chromium_members(SharedString::from(member_names(&chromium_detected)));
    ui.set_set_gecko_members(SharedString::from(member_names(&gecko_detected)));
    let broken = g.browser_broken.borrow();
    let busy = g.browser_toggle_target.borrow().clone();
    for browser in crate::browser::FAMILIES {
        let is_broken = broken.iter().any(|b| b == browser);
        let state = crate::browser::row_state(&g.paths, browser, is_broken);
        let enabled = !matches!(state.status, crate::browser::Status::NotRegistered);
        // While the worker runs, the registry key is still the old value.
        // Painting it would snap the switch back under the user's hand.
        let skip_switch = busy.as_deref() == Some(browser);
        let (tier, last_ms) = match state.status {
            crate::browser::Status::NotRegistered => (1, 0),
            crate::browser::Status::Registered => (2, 0),
            crate::browser::Status::Connected { last_ms } => (3, last_ms),
        };
        let last_text = if last_ms > 0 {
            util::format_timestamp(last_ms)
        } else {
            String::new()
        };
        match browser {
            "chromium" => {
                if !skip_switch {
                    ui.set_set_chrome_enabled(enabled);
                }
                ui.set_set_chrome_status(tier);
                ui.set_set_chrome_last_connected(SharedString::from(last_text));
                ui.set_set_chrome_broken(state.broken);
            }
            _ => {
                if !skip_switch {
                    ui.set_set_firefox_enabled(enabled);
                }
                ui.set_set_firefox_status(tier);
                ui.set_set_firefox_last_connected(SharedString::from(last_text));
                ui.set_set_firefox_broken(state.broken);
                // The paired caller may carry either the family token
                // or the legacy brand token.
                let reported = g.integration.borrow().as_ref().and_then(|c| {
                    crate::browser::alias_tokens(crate::browser::Family::Gecko)
                        .iter()
                        .filter_map(|token| {
                            c.reported_ext_version(&format!(
                                "{token}:{}",
                                crate::browser::FIREFOX_EXTENSION_ID
                            ))
                        })
                        .next()
                });
                let bundled = g
                    .paths
                    .exe_dir
                    .as_deref()
                    .and_then(usagi::integration::bundled_extension_version);
                let freshness = crate::browser::extension_freshness(
                    reported.as_deref(),
                    bundled.as_deref(),
                    tier == 3,
                );
                ui.set_set_firefox_outdated(freshness == crate::browser::ExtFreshness::Outdated);
                let notice = match crate::browser::gecko_notice(&gecko_detected, tier == 3) {
                    crate::browser::GeckoNotice::ZenRegression => "Zen Browser 1.21.15b and later has an upstream native-messaging regression (Zen issue #15432): pairing can fail even though UDM is registered. That is a Zen bug, not a UDM registration fault.",
                    crate::browser::GeckoNotice::LibreWolfSignedBuild => "LibreWolf: install the extension from Firefox Add-ons for the permanent signed build.",
                    crate::browser::GeckoNotice::None => "",
                };
                ui.set_set_gecko_notice(SharedString::from(notice));
            }
        }
    }
}

/// Throttled row refresh from the 150 ms poll, only while the
/// Settings view is open: an out-of-band register/unregister (the
/// host CLI, another UDM copy) shows up without a restart.
fn poll_browser_rows(g: &Rc<Gui>) {
    let Some(ui) = g.ui.upgrade() else { return };
    if ui.get_view() != 2 {
        return;
    }
    let mut at = g.browser_refresh_at.borrow_mut();
    if at.elapsed() < Duration::from_secs(2) {
        return;
    }
    *at = Instant::now();
    drop(at);
    // Status polling must not erase the extension ID being entered before
    // the user can enable integration (the first-registration path).
    let draft = ui.get_set_chrome_extension_id();
    refresh_browser_rows(g);
    ui.set_set_chrome_extension_id(draft);
}

/// Open the Firefox Add-ons listing in the detected Gecko browser so
/// install/update uses the signed store build (permanent, self-updating).
/// The bundled zip must not be the install path: it loads only as an
/// unverified temporary add-on that clears on browser restart. If no
/// Gecko browser is detected, fall back to the default browser so the
/// link still goes somewhere the user can act on.
fn open_firefox_addons(g: &Rc<Gui>) {
    #[cfg(not(test))]
    if crate::browser::open_gecko_url(FIREFOX_ADDONS_URL).is_err() {
        shell_open_url(FIREFOX_ADDONS_URL);
    }
    toast(
        g,
        "Firefox Add-ons opened - install or update the extension there".into(),
        false,
    );
}

fn open_firefox_extension_update(g: &Rc<Gui>) {
    open_firefox_addons(g);
}

/// The toggle handler (item 1), an immediate callback like
/// checks-toggled: ON spawns the sibling UDM-host.exe --register,
/// OFF spawns --unregister, never registering inside the GUI
/// process. Chrome takes the ID in the row's field, for an unpacked
/// (sideloaded) extension; an empty field means the store build, whose
/// IDs every registration allows anyway (CHROMIUM_STORE_EXTENSION_IDS),
/// so a store install needs no ID typed in. An illegal ID leaves the
/// toggle off and writes nothing.
/// On a failed spawn the toggle reverts and the error is toasted.
fn set_browser_toggle(g: &Rc<Gui>, browser: &str, enabled: bool) {
    let Some(ui) = g.ui.upgrade() else { return };
    let revert = |g: &Rc<Gui>, browser: &str, enabled: bool| {
        if let Some(ui) = g.ui.upgrade() {
            match browser {
                "chromium" | "chrome" => ui.set_set_chrome_enabled(!enabled),
                _ => ui.set_set_firefox_enabled(!enabled),
            }
        }
    };
    let ext_id = if browser == "chromium" || browser == "chrome" {
        let typed = ui.get_set_chrome_extension_id().trim().to_string();
        let id = if typed.is_empty() {
            usagi::integration::CHROMIUM_STORE_EXTENSION_IDS[0].to_string()
        } else {
            typed
        };
        if enabled && !crate::browser::valid_extension_id(&id) {
            revert(g, browser, enabled);
            toast(
                g,
                "that is not a Chrome extension ID - copy it from the extension options page, or leave the field empty for the store extension"
                    .into(),
                true,
            );
            return;
        }
        id
    } else {
        crate::browser::FIREFOX_EXTENSION_ID.to_string()
    };
    if g.browser_toggle_busy.get() {
        revert(g, browser, enabled);
        toast(g, "registration already in progress".into(), true);
        return;
    }
    // Command::output() waits for UDM-host. On the UI thread that
    // blocks the 150ms timer, so the window does not repaint.
    g.browser_toggle_busy.set(true);
    *g.browser_toggle_target.borrow_mut() = Some(browser.to_string());
    let (tx, rx) = std::sync::mpsc::channel::<BrowserToggleDone>();
    *g.browser_toggle_rx.borrow_mut() = Some(rx);
    let browser_owned = browser.to_string();
    std::thread::spawn(move || {
        let result = if enabled {
            crate::browser::spawn_register(&browser_owned, &ext_id)
        } else {
            crate::browser::spawn_unregister(&browser_owned)
        };
        let _ = tx.send(BrowserToggleDone {
            browser: browser_owned,
            enabled,
            ext_id,
            result,
        });
    });
}

/// One finished browser register/unregister worker result.
struct BrowserToggleDone {
    browser: String,
    enabled: bool,
    ext_id: String,
    result: Result<(), String>,
}

/// Drain the browser toggle worker. A failed spawn reverts the switch
/// and does not clear `browser_broken`. Success drops that browser
/// from the broken list before the row is painted.
fn poll_browser_toggle(g: &Rc<Gui>) {
    let done = {
        let mut slot = g.browser_toggle_rx.borrow_mut();
        let Some(rx) = slot.as_ref() else { return };
        match rx.try_recv() {
            Ok(done) => {
                *slot = None;
                done
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                *slot = None;
                g.browser_toggle_busy.set(false);
                *g.browser_toggle_target.borrow_mut() = None;
                return;
            }
        }
    };
    g.browser_toggle_busy.set(false);
    *g.browser_toggle_target.borrow_mut() = None;
    let browser = done.browser.as_str();
    let enabled = done.enabled;
    let ok = done.result.is_ok();
    let (broken, toast_key, revert) =
        crate::browser::apply_browser_toggle_done(&g.browser_broken.borrow(), browser, enabled, ok);
    if revert {
        if let Some(ui) = g.ui.upgrade() {
            match browser {
                "chromium" | "chrome" => ui.set_set_chrome_enabled(!enabled),
                _ => ui.set_set_firefox_enabled(!enabled),
            }
        }
        if let Err(error) = done.result {
            toast(g, error, true);
        }
        return;
    }
    *g.browser_broken.borrow_mut() = broken;
    if (browser == "chromium" || browser == "chrome") && enabled {
        let mut settings = g.engine.settings();
        if settings.chrome_extension_id != done.ext_id {
            settings.chrome_extension_id = done.ext_id;
            if let Err(e) = g.engine.update_settings(settings) {
                tracing::warn!(error = %e, "could not persist the Chrome extension ID");
            }
        }
    }
    apply_browser_session_effect(g);
    refresh_browser_rows(g);
    toast(g, toast_key.to_string(), false);
}

/// Running-session effect (item 1), exactly this mechanism: keep both
/// boot conditions. After a successful register, if the lease is
/// Some(n>0) and no coordinator is up, start it the same way startup
/// does (never a second pipe, never rotate the pairing secret outside
/// start). If a coordinator is up, hand it the freshly read caller
/// list; pairing refuses a removed caller on the next connection. A
/// stored null lease stays fully inert: the key is written, the pipe
/// does not start, and the row promises no live connection.
fn apply_browser_session_effect(g: &Rc<Gui>) {
    let lease = match g.engine.settings().integration_lease_secs {
        Some(n) if n > 0 => n,
        _ => return,
    };
    let _ = lease;
    if g.integration.borrow().is_none() {
        if let Some(coordinator) = crate::integration_boot::start(&g.paths, g.engine.clone()) {
            *g.integration.borrow_mut() = Some(coordinator);
        }
    } else if let Some(coordinator) = g.integration.borrow().as_ref() {
        // REGHEAL Fix 3: same runtime derivation as boot - recorded
        // callers plus published store ids of registered families.
        let recorded = usagi::integration::read_callers(&g.paths);
        let (admitted, added) = usagi::integration::derive_allowed_callers(&recorded);
        if !added.is_empty() {
            tracing::info!(
                added = %added.join(","),
                "integration: derived store callers admitted for registered family"
            );
        }
        coordinator.set_allowed_callers(admitted);
    }
}

/// The one-time first-run hint: dismissing it persists the dismissal
/// at once (it is not a Save-gated setting).
fn dismiss_browser_hint(g: &Rc<Gui>) {
    let mut settings = g.engine.settings();
    settings.browser_hint_dismissed = true;
    if let Err(e) = g.engine.update_settings(settings) {
        toast(g, e.to_string(), true);
        return;
    }
    refresh_browser_rows(g);
}

/// What the manual check leaves in the session offer. The button clears
/// the offer when it starts; completion puts it back only for an
/// available update. NoAcceptableUpdate stays cleared.
pub(crate) fn offer_after_manual(kind: CheckKind, version: Option<String>) -> Option<String> {
    if kind == CheckKind::Available {
        version
    } else {
        None
    }
}

/// How an automatic check changes a held offer. NoAcceptableUpdate
/// clears it, the same as AlreadyCurrent, and does not surface an error.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum AutomaticOffer {
    /// Replace the held offer. `None` means the outcome carried no version.
    Set(Option<String>),
    /// Drop the held offer and the badge.
    Clear,
    /// Leave the held offer alone (a failed or disabled check).
    Leave,
}

pub(crate) fn automatic_offer(kind: CheckKind, version: Option<String>) -> AutomaticOffer {
    match kind {
        CheckKind::Available => AutomaticOffer::Set(version),
        CheckKind::AlreadyCurrent | CheckKind::NoAcceptableUpdate => AutomaticOffer::Clear,
        CheckKind::Disabled | CheckKind::Failed => AutomaticOffer::Leave,
    }
}

/// The manual check (the Check for Updates button): the same factored
/// check the CLI runs, on a background thread so the UI never blocks.
/// Unlike the automatic path it clears the offer and result at start, and
/// its completion sets the offer from the outcome kind. A click while any
/// check is in flight is refused by the shared single-flight guard. Both
/// paths rewrite the same window clock when they start.
fn start_update_check(g: &Rc<Gui>) {
    let Some(layout) = g.update_layout.clone() else {
        toast(g, "cannot locate the install directory".into(), true);
        return;
    };
    if g.update_check_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    let Some(ui) = g.ui.upgrade() else {
        g.update_check_running.store(false, Ordering::SeqCst);
        return;
    };
    g.update_schedule
        .borrow_mut()
        .note_check_start(Instant::now());
    if let Ok(mut slot) = g.update_offered.lock() {
        *slot = None;
    }
    g.update_check_failed.store(false, Ordering::SeqCst);
    ui.set_update_check_busy(true);
    ui.set_update_available(false);
    ui.set_update_result(SharedString::default());
    let weak = g.ui.clone();
    let running = g.update_check_running.clone();
    let offered = g.update_offered.clone();
    let failed = g.update_check_failed.clone();
    let last_failed = g.update_last_failed.clone();
    ui.set_update_by_hand(false);
    std::thread::spawn(move || {
        let outcome = run_check_blocking(&layout);
        let _ = slint::invoke_from_event_loop(move || {
            failed.store(outcome.kind == CheckKind::Failed, Ordering::SeqCst);
            last_failed.store(outcome.kind == CheckKind::Failed, Ordering::SeqCst);
            if let Ok(mut slot) = offered.lock() {
                *slot = offer_after_manual(outcome.kind, outcome.version.clone());
            }
            let Some(ui) = weak.upgrade() else {
                running.store(false, Ordering::SeqCst);
                return;
            };
            ui.set_update_check_busy(false);
            ui.set_update_version(outcome.version.clone().unwrap_or_default().into());
            ui.set_update_available(outcome.kind == CheckKind::Available);
            ui.set_update_by_hand(outcome.kind == CheckKind::Failed);
            ui.set_update_result(told(&ui, &outcome).into());
            running.store(false, Ordering::SeqCst);
        });
    });
}

/// What a check found, in the language of the window.
fn told(ui: &AppWindow, outcome: &usagi::updater::CheckOutcome) -> String {
    match (&outcome.version, outcome.kind) {
        (Some(version), CheckKind::Available) if ui.get_language_index() == 1 => {
            format!("Có bản mới {version}.")
        }
        (Some(version), CheckKind::Available) => format!("Version {version} is available."),
        (_, CheckKind::AlreadyCurrent | CheckKind::NoAcceptableUpdate) => ui
            .invoke_translate("You have the latest version.".into())
            .into(),
        _ => ui.invoke_translate(outcome.notice.as_str().into()).into(),
    }
}

fn run_check_blocking(layout: &InstallLayout) -> usagi::updater::CheckOutcome {
    let now_unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    usagi::updater::run_check(layout, now_unix)
}

/// Recompute the tray update badge from the session offer: ON exactly
/// when a check has found a newer build this session, OFF otherwise.
/// Called at launch, on every check completion of any path, and after
/// apply. Display-only - no click behaviour, no toast, no settings
/// toggle.
fn refresh_update_badge(g: &Rc<Gui>) {
    let held = g
        .update_offered
        .lock()
        .map(|slot| slot.is_some())
        .unwrap_or(false);
    if let Some(tray) = g.tray.borrow_mut().as_mut() {
        tray.set_update_badge(held);
    }
}

/// The automatic-check scheduler. It runs in the 150 ms timer callback
/// itself, never inside `tray_poll` and never gated on the tray handle
/// existing, so a launch with no tray still performs its startup and
/// 6-hour checks. Each tick reads the resolved flag, observes the window
/// clock, recomputes the badge when a check has just completed, and fires
/// a check when the pure due rule says so.
fn poll_update_checks(g: &Rc<Gui>) {
    let resolved_on = g
        .update_layout
        .as_ref()
        .is_some_and(|layout| usagi::updater::checks_enabled(layout));
    let running = g.update_check_running.load(Ordering::SeqCst);

    // A check completion (running true->false) recomputes the badge from
    // the session offer. The completion closure cannot touch the tray
    // itself (the GUI handle is not `Send`), so the poll detects the
    // transition.
    let was_running = *g.was_check_running.borrow();
    if was_running && !running {
        refresh_update_badge(g);
        g.update_schedule
            .borrow_mut()
            .note_check_end(g.update_last_failed.load(Ordering::SeqCst));
    }
    *g.was_check_running.borrow_mut() = running;

    let now = Instant::now();
    let due = {
        let mut schedule = g.update_schedule.borrow_mut();
        schedule.observe(now, resolved_on);
        schedule.due(now, running, resolved_on)
    };
    if due {
        start_automatic_check(g);
    }
}

/// The automatic check: the same factored check and single-flight guard
/// as the manual path, but it does NOT clear an offer or result already
/// on screen except for the outcomes that mean the held offer is stale.
/// Available sets the offer. AlreadyCurrent and NoAcceptableUpdate clear
/// the offer and the badge and do not show an error. Failed and Disabled
/// leave the UI as it is. It never applies; apply stays a manual act.
fn start_automatic_check(g: &Rc<Gui>) {
    let Some(layout) = g.update_layout.clone() else {
        return;
    };
    if g.update_check_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    let Some(ui) = g.ui.upgrade() else {
        g.update_check_running.store(false, Ordering::SeqCst);
        return;
    };
    g.update_schedule
        .borrow_mut()
        .note_check_start(Instant::now());
    ui.set_update_check_busy(true);
    let weak = g.ui.clone();
    let running = g.update_check_running.clone();
    let offered = g.update_offered.clone();
    let last_failed = g.update_last_failed.clone();
    std::thread::spawn(move || {
        let outcome = run_check_blocking(&layout);
        let _ = slint::invoke_from_event_loop(move || {
            last_failed.store(outcome.kind == CheckKind::Failed, Ordering::SeqCst);
            match automatic_offer(outcome.kind, outcome.version.clone()) {
                AutomaticOffer::Set(version) => {
                    if let Ok(mut slot) = offered.lock() {
                        *slot = version;
                    }
                    if let Some(ui) = weak.upgrade() {
                        ui.set_update_version(outcome.version.clone().unwrap_or_default().into());
                        ui.set_update_available(true);
                        ui.set_update_by_hand(false);
                        ui.set_update_result(told(&ui, &outcome).into());
                    }
                }
                AutomaticOffer::Clear => {
                    if let Ok(mut slot) = offered.lock() {
                        *slot = None;
                    }
                    if let Some(ui) = weak.upgrade() {
                        ui.set_update_available(false);
                    }
                }
                AutomaticOffer::Leave => {}
            }
            if let Some(ui) = weak.upgrade() {
                ui.set_update_check_busy(false);
            }
            running.store(false, Ordering::SeqCst);
        });
    });
}

/// The explicit Apply action: download the offered build, verify it
/// (per-file .sha256 sidecar hash, then the Authenticode + SPKI gate on every
/// executable), swap it into the install tree, then relaunch into the
/// new build. The setup window shows how it goes. A failure changes nothing
/// outside the staging directory (a failed swap rolls back) and is told in that
/// window and in the update result text; the offer stands so the user can retry.
fn apply_update(g: &Rc<Gui>) {
    if g.update_layout.is_none() {
        toast(g, "cannot locate the install directory".into(), true);
        return;
    }
    if let Some(window) = g.update_window.borrow().as_ref() {
        if window.is_open() {
            window.bring_to_front();
            return;
        }
    }
    let Some(ui) = g.ui.upgrade() else { return };
    let version = g.update_offered.lock().ok().and_then(|slot| slot.clone());
    let Some(version) = version else {
        ui.set_update_available(false);
        toast(g, "no update is available".into(), false);
        return;
    };
    let start = {
        let (g, version) = (Rc::downgrade(g), version.clone());
        move || {
            if let Some(g) = g.upgrade() {
                install_update(&g, version.clone());
            }
        }
    };
    let finish = {
        let g = Rc::downgrade(g);
        move |theme: Option<&'static str>| {
            let Some(g) = g.upgrade() else { return };
            if let Some(theme) = theme {
                let mut settings = g.engine.settings();
                settings.theme_name = theme.to_string();
                if let Err(error) = g.engine.save_settings(settings) {
                    tracing::warn!(%error, "cannot keep the theme picked after the update");
                }
            }
            crate::life::quit("an update was installed");
        }
    };
    match crate::setup::update::UpdateWindow::open(&ui, &version, start, finish) {
        Ok(window) => *g.update_window.borrow_mut() = Some(window),
        Err(error) => {
            // The update matters more than the window.
            tracing::warn!(%error, "cannot open the update window");
            g.update_window.borrow_mut().take();
            install_update(g, version);
        }
    }
}

/// The work of [`apply_update`], on a thread of its own.
fn install_update(g: &Rc<Gui>, version: String) {
    let Some(layout) = g.update_layout.clone() else {
        return;
    };
    if g.update_apply_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    if let Some(ui) = g.ui.upgrade() {
        ui.set_update_check_busy(true);
    }
    let window = g.update_window.borrow().as_ref().map(|w| w.progress());
    let weak = g.ui.clone();
    let running = g.update_apply_running.clone();
    let relaunch = g.relaunch_after_apply.clone();
    std::thread::spawn(move || {
        let told = std::sync::atomic::AtomicU32::new(0);
        let result = crate::setup::update::perform(&layout, &version, &|part| {
            // One word per hundredth is enough for the scene.
            let hundredth = (part * 100.0) as u32;
            if told.swap(hundredth, Ordering::Relaxed) != hundredth {
                if let Some(window) = &window {
                    window.arrived(part);
                }
            }
        });
        let _ = slint::invoke_from_event_loop(move || {
            running.store(false, Ordering::SeqCst);
            if let Some(ui) = weak.upgrade() {
                ui.set_update_check_busy(false);
                if let Err(trouble) = &result {
                    ui.set_update_by_hand(true);
                    ui.set_update_result(trouble.in_short(ui.get_language_index() != 1).into());
                }
            }
            // main.rs starts the new exe only after the engine has shut down,
            // so both databases are released first.
            relaunch.store(result.is_ok(), Ordering::SeqCst);
            match &window {
                Some(window) => window.end(&result),
                None if result.is_ok() => crate::life::quit("an update was installed"),
                None => {}
            }
        });
    });
}

fn wire_list_key_action(ui: &AppWindow, gui: &Rc<Gui>) {
    let g = gui.clone();
    ui.on_list_key_action(move |tag, extend| {
        let Some(action) = crate::selection::KeyAction::from_tag(tag.as_str(), extend) else {
            return;
        };
        let order: Vec<u64> = g
            .tasks
            .iter()
            .filter_map(|row| parse_key(row.key.as_str()))
            .collect();
        let page_rows =
            g.ui.upgrade()
                .map(|ui| ui.get_table_visible_row_count().max(1) as usize)
                .unwrap_or(1);
        let effect = g
            .selection
            .borrow_mut()
            .apply_key(action, &order, page_rows);
        match effect {
            crate::selection::KeyEffect::None => {}
            crate::selection::KeyEffect::Activate(id) => {
                if let Some(s) = g.engine.snapshot().into_iter().find(|s| s.id == id) {
                    if s.state == TaskState::Completed {
                        shell_open(std::path::Path::new(&s.final_path), false);
                    }
                }
            }
            crate::selection::KeyEffect::Delete(ids) => {
                let mut handled = 0usize;
                let mut skipped = 0usize;
                for id in ids {
                    match g.engine.remove(id, false) {
                        Ok(()) => handled += 1,
                        Err(_) => skipped += 1,
                    }
                }
                g.selection.borrow_mut().clear();
                ui_set_bulk_remove_armed(&g, false);
                toast(&g, format!("removed {handled}, skipped {skipped}"), false);
            }
        }
        refresh(&g);
    });
}

/// Wire the SettingsView `appearance-changed` callback to apply the theme,
/// update the tray menu, persist settings, and resolve Auto if enabled.
fn wire_appearance_changed(ui: &AppWindow, gui: &Rc<Gui>) {
    let g = gui.clone();
    ui.on_appearance_changed(move || {
        let Some(ui) = g.ui.upgrade() else { return };
        crate::look::resolve(&ui);
        ui.invoke_apply_native_theme();
        settle_library(&ui);
        // The native tray menu follows the OS, not the app; keep it in
        // step with the effective theme (0.2.3, U9). Every theme funnel
        // in this file repeats this line after apply_native_theme.
        follow_native_theme(&ui);
        let mut settings = g.engine.settings();
        read_appearance(&ui, &mut settings);
        if let Err(error) = g.engine.save_settings(settings.clone()) {
            toast(&g, error.to_string(), true);
        }
        resolve_auto_theme(&ui, &settings);
        refresh(&g);
    });
    // Windows moved a value that may be on Auto. Nothing is saved: the
    // choice is still "auto".
    let g = gui.clone();
    ui.on_os_look_changed(move || {
        let Some(ui) = g.ui.upgrade() else { return };
        crate::look::resolve(&ui);
        ui.invoke_apply_native_theme();
        follow_native_theme(&ui);
        resolve_auto_theme(&ui, &g.engine.settings());
        refresh(&g);
    });
}

/// OS dark-mode preference for the Auto theme, delegating to the
/// Lane A `win32_theme::apps_use_light_theme` contract.
/// Falls back to dark, the product default, when it cannot be read.
fn os_prefers_dark() -> bool {
    crate::win32_theme::apps_use_light_theme()
        .map(|light| !light)
        .unwrap_or(true)
}

/// Resolve the Auto theme preference into `theme-index` from an explicit
/// OS dark-mode flag, re-apply, and request a repaint when it changed.
/// No-op for explicit dark/light preferences (Follow Windows off).
fn resolve_auto_theme_with(ui: &AppWindow, settings: &Settings, os_dark: bool) -> bool {
    if settings.theme != "auto" {
        return false;
    }
    let target = if os_dark { 0 } else { 1 };
    let changed = ui.get_theme_index() != target;
    ui.set_theme_index(target);
    ui.invoke_apply_native_theme();
    follow_native_theme(ui);
    if changed {
        ui.window().request_redraw();
    }
    changed
}

/// Native surfaces that follow the effective theme outside the Slint
/// scene: the Win32 backdrop (ClearGlass / Mica), the tray menu, and the
/// first-frame paint of the next window shown (first_frame). Every theme
/// funnel ends here.
fn follow_native_theme(ui: &AppWindow) {
    let dark = ui.get_theme_index() == 0;
    let family = ui.get_theme_family();
    let frame = ui.get_frame();
    let smooth = frame.native && frame.smooth;
    let (reduce, mica_active) = if family != 2 && crate::kit_frame::backdrop_is_active_glass() {
        // Let Slint present the opaque Cinder frame before stripping the DWM
        // glass backdrop so the previous translucent Liquid Glass swapchain
        // frame is never exposed unblurred for a beat.
        ui.window().request_redraw();
        let weak = ui.as_weak();
        slint::Timer::single_shot(std::time::Duration::from_millis(32), move || {
            if let Some(ui) = weak.upgrade() {
                let dark = ui.get_theme_index() == 0;
                let frame = ui.get_frame();
                let (reduce, mica_active) = crate::kit_frame::apply_backdrop(
                    ui.window(),
                    ui.get_theme_family(),
                    dark,
                    frame.native && frame.smooth,
                );
                let theme = ui.global::<crate::Theme>();
                theme.set_reduced_transparency(reduce);
                theme.set_mica_active(mica_active);
            }
        });
        (crate::kit_frame::reduced_transparency(), false)
    } else {
        crate::kit_frame::apply_backdrop(ui.window(), family, dark, smooth)
    };
    let theme = ui.global::<crate::Theme>();
    theme.set_reduced_transparency(reduce);
    theme.set_mica_active(mica_active);
    crate::glyphs::dress(&ui.global(), &theme, &ui.global(), &ui.global());
    ui.global::<crate::LandPage>().invoke_repaint();
    crate::tray::set_menu_theme(dark);
    crate::first_frame::set_background(ui.get_first_frame_bg());
}

/// Resolve the Auto theme preference into theme-index from the OS scheme
/// and re-apply. No-op for explicit dark/light preferences.
fn resolve_auto_theme(ui: &AppWindow, settings: &Settings) {
    let _ = resolve_auto_theme_with(ui, settings, os_prefers_dark());
}

/// By the index of the kit's `Theme.accents`. Aqua is one of Classic's only.
const ACCENTS: [&str; 6] = ["blue", "green", "orange", "pink", "purple", "aqua"];
/// Classic's blue has a name of its own, see `Settings::sanitize`.
const CLASSIC_BLUE: &str = "azure";

fn read_appearance(ui: &AppWindow, settings: &mut Settings) {
    settings.theme = match ui.get_theme_pref() {
        1 => "light",
        2 => "auto",
        _ => "dark",
    }
    .into();
    let events = ui.global::<crate::AppearanceEvents>();
    settings.language = if events.get_auto_language() {
        crate::look::AUTO
    } else if ui.get_language_index() == 1 {
        "vi"
    } else {
        "en"
    }
    .into();
    let classic = ui.get_theme_family() == crate::classic::FAMILY;
    let (mut own, mut its) = (ui.get_accent_index(), ui.get_other_accent());
    if classic {
        std::mem::swap(&mut own, &mut its);
    }
    let name = |index: i32| ACCENTS.get(index as usize).unwrap_or(&"blue").to_string();
    settings.classic_accent = match its {
        0 => CLASSIC_BLUE.into(),
        _ => name(its),
    };
    settings.accent = if events.get_auto_accent() {
        crate::look::AUTO.into()
    } else {
        name(own)
    };
    settings.theme_name = usagi::config::THEME_NAMES
        .get(ui.get_theme_family() as usize)
        .unwrap_or(&usagi::config::THEME_NAMES[0])
        .to_string();
}

/// Fill the Speed limit dropdown from the engine's total cap.
pub fn publish_speed_limit(ui: &AppWindow, engine: &Engine) {
    let vi = ui.get_language_index() == 1;
    let (labels, index) = crate::speed_limit::options(engine.speed_limit(), vi);
    let model: Vec<SharedString> = labels.into_iter().map(SharedString::from).collect();
    ui.set_set_speed_limit_options(ModelRc::new(VecModel::from(model)));
    ui.set_set_speed_limit_index(index);
}

pub fn push_settings_to_ui(ui: &AppWindow, s: &Settings, update_layout: Option<&InstallLayout>) {
    ui.set_theme_pref(match s.theme.as_str() {
        "light" => 1,
        "auto" => 2,
        _ => 0,
    });
    ui.set_theme_index(if s.theme == "light" { 1 } else { 0 });
    if s.theme == "auto" {
        ui.set_theme_index(if os_prefers_dark() { 0 } else { 1 });
    }
    ui.set_language_index(if s.language == "vi" { 1 } else { 0 });
    let place = |name: &str| ACCENTS.iter().position(|a| *a == name).unwrap_or(0) as i32;
    let (mut worn, mut other) = (place(&s.accent), place(&s.classic_accent)); // azure: 0
    if s.theme_name == usagi::config::THEME_NAMES[crate::classic::FAMILY as usize] {
        std::mem::swap(&mut worn, &mut other);
    }
    ui.set_accent_index(worn);
    ui.set_other_accent(other);
    ui.set_theme_family(
        usagi::config::THEME_NAMES
            .iter()
            .position(|t| *t == s.theme_name)
            .unwrap_or(0) as i32,
    );
    crate::look::set_os_look(ui, cino_ui::prefs::os_look());
    settle_library(ui);
    crate::look::push_choices(ui, s);
    crate::look::resolve(ui);
    ui.invoke_apply_native_theme();
    follow_native_theme(ui);
    ui.set_set_max_tasks(s.max_concurrent_tasks as i32);
    ui.set_set_segments(s.segments_per_task as i32);
    ui.set_set_download_dir(SharedString::from(s.default_download_dir.clone()));
    ui.set_set_transport_index(match s.transport_pref {
        TransportPref::Auto => 0,
        TransportPref::PreferHttp3 => 1,
        TransportPref::Http3Only => 2,
        TransportPref::NoHttp3 => 3,
    });
    ui.set_set_conflict_index(match s.conflict_policy {
        ConflictPolicy::UniqueSuffix => 0,
        ConflictPolicy::Overwrite => 1,
        ConflictPolicy::Fail => 2,
    });
    ui.set_set_http3(s.http3_enabled);
    crate::net_page::publish(ui, s);
    ui.set_set_verify(s.verify_checksums);
    ui.set_set_auto_categorize(s.auto_categorize);
    ui.set_set_close_to_tray(s.close_to_tray);
    ui.set_set_minimize_to_tray(s.minimize_to_tray);
    ui.set_set_start_minimized(s.start_minimized);
    // G3 C2: the startup toggle mirrors the registry as it actually is,
    // and the location warning follows the running executable's folder.
    ui.set_set_start_with_windows(crate::startup::is_enabled());
    ui.set_set_open_file_on_complete(s.open_file_on_complete);
    ui.set_set_notify_on_finish(s.notify_on_finish);
    let choice = usagi::config::SOUND_CHOICES.iter().position(|c| *c == s.sounds);
    ui.set_set_sounds(choice.unwrap_or(1) as i32);
    ui.set_set_extract_on_complete(s.extract_on_complete);
    ui.set_set_keep_awake(s.keep_awake);
    ui.set_set_draw_on_cpu(s.draw_on_cpu);
    ui.set_has_card(crate::kit_frame::has_card(s.draw_on_cpu));
    ui.set_set_auto_retry(s.auto_retry);
    ui.set_set_resume_on_start(s.resume_on_start);
    ui.set_set_startup_location_warn(crate::startup::exe_in_temp_or_downloads());
    // Wiring W2: the checks checkbox mirrors the flag file as it actually
    // is (like the startup toggle mirrors the registry). Save re-mirrors
    // it here but never writes it: the flag is not a Settings field.
    ui.set_set_checks_enabled(
        update_layout.is_some_and(|layout| usagi::updater::checks_enabled(layout)),
    );
    ui.set_set_user_agent(SharedString::from(s.user_agent.clone()));
    ui.set_set_log_index(match s.log_level.as_str() {
        "off" => 0,
        "error" => 1,
        "warn" => 2,
        "debug" => 4,
        "trace" => 5,
        _ => 3,
    });
    ui.set_set_capture_enabled(s.capture.enabled);
    ui.set_set_capture_send_context(s.capture.send_context);
    ui.set_set_capture_auto_start(s.capture.browser_may_start_udm);
    ui.set_set_capture_ask(s.capture.ask);
}

fn transport_from_index(i: i32) -> TransportPref {
    crate::parity::draft::transport_from_index(i)
}

fn pick_into(g: &Rc<Gui>, add_form: bool) {
    let Some(ui) = g.ui.upgrade() else { return };
    let dialog = rfd::FileDialog::new().set_title(
        ui.invoke_translate("Choose a download folder".into())
            .as_str(),
    );
    let Some(dir) = dialog.pick_folder() else {
        return;
    };
    let text = SharedString::from(dir.to_string_lossy().to_string());
    if add_form {
        // G2: browsing for a folder is an explicit destination choice, even
        // when the user picks the folder that equals the default.
        *g.add_dir_explicit.borrow_mut() = true;
        ui.set_add_dir(text);
        update_add_preview(g);
    } else {
        ui.set_set_download_dir(text);
    }
}

fn copy_task_url(g: &Rc<Gui>, id: u64) {
    let Some(s) = g.engine.task(id) else { return };
    // A4: suppress our own copy-out so the listener does not prompt on it.
    g.clipboard.borrow_mut().note_self_copy(&s.url);
    copy_to_clipboard(&s.url);
    toast(g, "URL copied to clipboard".into(), false);
}

/// Open the Replace link dialog for one task. A link already on the
/// clipboard is filled in, because copying it is how the user gets here.
pub(crate) fn open_replace_link(g: &Rc<Gui>, id: u64) {
    let Some(ui) = g.ui.upgrade() else { return };
    let Some(task) = g.engine.task(id) else { return };
    let copied = read_clipboard_text()
        .map(|text| text.trim().to_string())
        .filter(|text| text != &task.url && usagi::net::stack::validate(text).is_ok())
        .unwrap_or_default();
    ui.set_relink_id(id as f32);
    ui.set_relink_filename(SharedString::from(display_name(&task)));
    ui.set_relink_url(SharedString::from(copied));
    ui.set_relink_error(SharedString::new());
    ui.set_relink_open(true);
}

fn accept_replace_link(g: &Rc<Gui>) {
    let Some(ui) = g.ui.upgrade() else { return };
    let url = ui.get_relink_url();
    match g.engine.replace_url(ui.get_relink_id() as u64, url.trim()) {
        Ok(()) => {
            ui.set_relink_open(false);
            ui.invoke_focus_root();
            toast(g, "Checking the new link".into(), false);
            refresh(g);
        }
        Err(e) => {
            use usagi::error::Error;
            let message = match e {
                Error::InvalidUrl(_) | Error::UnsupportedScheme(_) => {
                    "Enter an HTTP or HTTPS link".to_string()
                }
                Error::BadState(_) | Error::NotFound(_) | Error::Unsupported(_) => {
                    "This download cannot take a new link now".to_string()
                }
                other => other.to_string(),
            };
            ui.set_relink_error(ui.invoke_translate(message.into()));
        }
    }
}

#[allow(dead_code)]
fn copy_task_destination(g: &Rc<Gui>, id: u64) {
    let Some(s) = g.engine.task(id) else { return };
    // Same self-copy suppression as copy_task_url: the clipboard
    // monitor must not prompt on our own copy-out.
    g.clipboard.borrow_mut().note_self_copy(&s.final_path);
    copy_to_clipboard(&s.final_path);
    toast(g, "Destination copied to clipboard".into(), false);
}

pub fn copy_to_clipboard(text: &str) {
    #[cfg(target_os = "windows")]
    {
        use std::io::Write;
        if let Ok(mut child) = std::process::Command::new("clip")
            .stdin(std::process::Stdio::piped())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            let _ = child.wait();
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        use std::io::Write;
        let cmd = if std::process::Command::new("which")
            .arg("wl-copy")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
        {
            "wl-copy"
        } else {
            "xclip"
        };
        let mut args = vec![];
        if cmd == "xclip" {
            args.push("-selection");
            args.push("clipboard");
        }
        if let Ok(mut child) = std::process::Command::new(cmd)
            .args(&args)
            .stdin(std::process::Stdio::piped())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            let _ = child.wait();
        }
    }
}

/// Read the clipboard as text, for the A5 Paste command (and later A4).
/// Windows reads CF_UNICODETEXT directly; elsewhere the same external tools
/// the copy path uses. `None` when the clipboard holds no text.
pub fn read_clipboard_text() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::System::DataExchange::{
            CloseClipboard, GetClipboardData, OpenClipboard,
        };
        use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
        use windows_sys::Win32::System::Ole::CF_UNICODETEXT;
        unsafe {
            if OpenClipboard(0) == 0 {
                return None;
            }
            let handle = GetClipboardData(CF_UNICODETEXT as u32);
            let text = if handle == 0 {
                None
            } else {
                let ptr = GlobalLock(handle as *mut _) as *const u16;
                if ptr.is_null() {
                    None
                } else {
                    let mut len = 0usize;
                    while *ptr.add(len) != 0 {
                        len += 1;
                    }
                    let text = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
                    GlobalUnlock(handle as *mut _);
                    Some(text)
                }
            };
            CloseClipboard();
            text
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let wayland = std::process::Command::new("which")
            .arg("wl-paste")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        let mut command = std::process::Command::new(if wayland { "wl-paste" } else { "xclip" });
        if wayland {
            command.arg("--no-newline");
        } else {
            command.args(["-selection", "clipboard", "-o"]);
        }
        let output = command.output().ok()?;
        if !output.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        if text.is_empty() {
            None
        } else {
            Some(text)
        }
    }
}

pub(crate) fn open_task_file(g: &Rc<Gui>, id: u64, folder: bool) {
    let _ = open_task_path(g, id, folder);
}

/// Open the task's folder. `Some` is the message already shown as a toast,
/// so the detail window can repeat it in its own action row.
pub(crate) fn open_task_folder(g: &Rc<Gui>, id: u64) -> Option<String> {
    open_task_path(g, id, true)
}

pub(crate) fn open_task_path(g: &Rc<Gui>, id: u64, folder: bool) -> Option<String> {
    let result = match g.engine.task(id) {
        None => Err(usagi::Error::NotFound(id).to_string()),
        Some(s) => {
            let path = std::path::PathBuf::from(&s.final_path);
            let target = if folder {
                path.parent().unwrap_or(&path)
            } else {
                &path
            };
            open_existing_path(target, folder, desktop_open)
        }
    };
    match result {
        Ok(()) => None,
        Err(message) => {
            toast(g, message.clone(), true);
            Some(message)
        }
    }
}

fn open_existing_path(
    path: &std::path::Path,
    folder: bool,
    open: impl FnOnce(&std::path::Path) -> Result<(), String>,
) -> Result<(), String> {
    if !(if folder {
        path.is_dir()
    } else {
        path.is_file()
    }) {
        return Err(format!(
            "{} no longer exists: {}",
            if folder { "folder" } else { "file" },
            path.display()
        ));
    }
    open(path)
}

fn desktop_open(path: &std::path::Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        // ShellExecute reports missing associations and launch failures,
        // unlike spawning Explorer, which only confirms Explorer started.
        #[link(name = "shell32")]
        unsafe extern "system" {
            fn ShellExecuteW(
                hwnd: *mut std::ffi::c_void,
                verb: *const u16,
                file: *const u16,
                parameters: *const u16,
                directory: *const u16,
                show: i32,
            ) -> isize;
        }
        let file: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let code = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                std::ptr::null(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
            )
        };
        if code <= 32 {
            return Err(format!(
                "cannot open {}: shell error {code}",
                path.display()
            ));
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let status = std::process::Command::new("xdg-open")
            .arg(path)
            .status()
            .map_err(|e| format!("cannot open {}: {e}", path.display()))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("cannot open {}: {status}", path.display()))
        }
    }
}

/// Open a web URL in the default browser.
pub fn shell_open_url(url: &str) {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer").arg(url).spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

/// Open a path with the desktop shell (Explorer / xdg-open / open).
pub fn shell_open(path: &std::path::Path, select: bool) {
    #[cfg(target_os = "windows")]
    {
        let mut cmd = std::process::Command::new("explorer");
        if select {
            cmd.arg(format!("/select,{}", path.display()));
        } else {
            cmd.arg(path);
        }
        let _ = cmd.spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = select;
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}

/// Headless Slint platform for GUI tests. Each test thread installs its
/// own context: the context slot is thread-local. `set_platform` also
/// stores the proxy from that call in a process-wide cell, and a proxy
/// there makes every other thread fail component creation ("initialized
/// in another thread"). `spawn_local` asks for a proxy again later, so
/// the install call returns none and the thread-local flag still gates
/// the later ask. Each component gets its own software window.
#[cfg(test)]
pub(crate) mod test_platform {
    use std::cell::Cell;
    use std::cell::RefCell;
    use std::rc::Rc;

    use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
    use slint::platform::{EventLoopProxy, Platform, WindowAdapter};

    thread_local! {
        static LATEST: RefCell<Option<Rc<MinimalSoftwareWindow>>> = const { RefCell::new(None) };
        static PROXY: Cell<bool> = const { Cell::new(true) };
        static INSTALLING: Cell<bool> = const { Cell::new(false) };
        static NEXT_REUSED: Cell<bool> = const { Cell::new(false) };
    }

    struct Headless;

    impl Platform for Headless {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
            let buffer_type = if NEXT_REUSED.with(|flag| flag.replace(false)) {
                RepaintBufferType::ReusedBuffer
            } else {
                RepaintBufferType::NewBuffer
            };
            let window = MinimalSoftwareWindow::new(buffer_type);
            LATEST.with(|slot| *slot.borrow_mut() = Some(window.clone()));
            Ok(window)
        }

        fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> {
            if INSTALLING.with(|flag| flag.get()) {
                return None;
            }
            if PROXY.with(|flag| flag.get()) {
                Some(Box::new(DropWake))
            } else {
                None
            }
        }
    }

    /// Accepts the wake `spawn_local` sends and does not run it here.
    /// Running it inline re-enters the future on this stack. The real
    /// winit backend queues the same wake onto the event loop.
    struct DropWake;

    impl EventLoopProxy for DropWake {
        fn quit_event_loop(&self) -> Result<(), slint::EventLoopError> {
            Ok(())
        }

        fn invoke_from_event_loop(
            &self,
            _event: Box<dyn FnOnce() + Send>,
        ) -> Result<(), slint::EventLoopError> {
            Ok(())
        }
    }

    pub fn install() {
        INSTALLING.with(|flag| flag.set(true));
        let result = slint::platform::set_platform(Box::new(Headless));
        INSTALLING.with(|flag| flag.set(false));
        // Already set on this thread. Another thread's context does not
        // occupy this slot, so a second thread still installs its own.
        let _ = result;
    }

    /// Makes the next window adapter reuse its frame buffer, then resets the switch.
    pub fn next_window_reuses_buffer() {
        NEXT_REUSED.with(|flag| flag.set(true));
    }

    pub fn latest_window() -> Rc<MinimalSoftwareWindow> {
        LATEST.with(|slot| {
            slot.borrow()
                .clone()
                .expect("a component created a window on this thread")
        })
    }

    /// Capture settled states after the approved 120/180ms transitions. The
    /// headless backend has no event loop advancing animations for us.
    pub fn settle_animations() {
        std::thread::sleep(std::time::Duration::from_millis(220));
        slint::platform::update_timers_and_animations();
    }

    /// `false` makes `slint::spawn_local` fail, which is what happens
    /// when no event-loop proxy exists yet.
    pub fn set_event_loop_proxy(enabled: bool) {
        PROXY.with(|flag| flag.set(enabled));
    }
}

/// A `Gui` with no main window, for integration tests. The dialog builds
/// its own component. No tray and no registry calls.
#[cfg(test)]
pub(crate) fn gui_for_test(engine: Arc<Engine>, integration: Option<Arc<Coordinator>>) -> Rc<Gui> {
    gui_for_test_with_ui(engine, integration, Weak::default())
}

/// A `Gui` bound to a real window, for render/integration tests that drive
/// the actual handlers. No tray and no registry calls.
#[cfg(test)]
pub(crate) fn gui_for_test_with_ui(
    engine: Arc<Engine>,
    integration: Option<Arc<Coordinator>>,
    ui: Weak<AppWindow>,
) -> Rc<Gui> {
    let tasks = Rc::new(VecModel::<TaskRow>::default());
    let endpoints = Rc::new(VecModel::<EndpointRow>::default());
    let category_nav = Rc::new(VecModel::<CategoryNav>::default());
    let category_rules = Rc::new(VecModel::<CategoryRuleRow>::default());
    Rc::new(Gui {
        engine: engine.clone(),
        tasks,
        selection: RefCell::new(crate::selection::SelectionState::default()),
        tray: RefCell::new(None),
        toaster: RefCell::new(Box::new(crate::toast::NoToaster)),
        endpoints,
        ui,
        slow: RefCell::new(Instant::now() - Duration::from_millis(SLOW_REFRESH_MS)),
        toast_until: RefCell::new(Instant::now()),
        add_dir_explicit: RefCell::new(false),
        add_referrers: RefCell::default(),
        tray_summary_at: RefCell::new(Instant::now() - Duration::from_secs(2)),
        tray_summary_key: RefCell::new(String::new()),
        minimized_seen: RefCell::new(false),
        last_normal_rect: RefCell::new(None),
        was_minimized: RefCell::new(false),
        repaint_pulses: RefCell::new(0),
        popup: RefCell::new(None),
        popup_open: RefCell::new(false),
        popup_area: RefCell::new(None),
        auto_open_seen: RefCell::new(
            engine
                .snapshot()
                .iter()
                .filter(|s| s.state == TaskState::Completed)
                .map(|s| s.id)
                .collect(),
        ),
        popup_anchor: RefCell::new(None),
        popup_icon: std::sync::Arc::new(std::sync::Mutex::new(None)),
        integration: RefCell::new(integration),
        integration_ui: RefCell::new(crate::integration_dialog::DialogSession::default()),
        detail: RefCell::new(crate::detail_window::DetailSession::default()),
        manual_detail: RefCell::new(crate::detail_manual::ManualSession::default()),
        quick_add: RefCell::new(crate::quick_add::QuickAddSession::default()),
        queue_page: RefCell::default(),
        after_done: RefCell::default(),
        carried_on: Default::default(),
        unpacker: RefCell::default(),
        taskbar: RefCell::default(),
        land: RefCell::default(),
        speeds: RefCell::default(),
        toast_clicks: std::sync::mpsc::channel().1,
        paths: engine.paths().clone(),
        browser_broken: RefCell::new(Vec::new()),
        browser_refresh_at: RefCell::new(Instant::now()),
        browser_toggle_rx: RefCell::new(None),
        browser_toggle_busy: Cell::new(false),
        browser_toggle_target: RefCell::new(None),
        update_layout: None,
        update_check_running: Arc::new(AtomicBool::new(false)),
        relaunch_after_apply: Arc::new(AtomicBool::new(false)),
        update_schedule: RefCell::new(UpdateSchedule::new(Instant::now())),
        was_check_running: RefCell::new(false),
        update_offered: Arc::new(std::sync::Mutex::new(None)),
        update_apply_running: Arc::new(AtomicBool::new(false)),
            update_window: RefCell::new(None),
        update_check_failed: Arc::new(AtomicBool::new(false)),
        update_last_failed: Arc::new(AtomicBool::new(false)),
        category_nav,
        category_rules,
        category_cache: RefCell::new(CategoryCache::new()),
        notice_dismissed: RefCell::new(BTreeSet::new()),
        notice_cache: RefCell::new(Vec::new()),
        notice_polled_at: RefCell::new(
            Instant::now()
                .checked_sub(NOTICE_POLL)
                .unwrap_or_else(Instant::now),
        ),
        ui_prefs: RefCell::new(initial_ui_prefs(&engine)),
        clipboard: RefCell::new(crate::parity::clipboard::ClipboardMonitor::default()),
        clipboard_listener: RefCell::new(None),
        clipboard_rx: RefCell::new(None),
        drop_target: RefCell::new(crate::drop_target::DropTargetSession::default()),
        batch: RefCell::new(crate::batch::BatchSession::default()),
        frame_timers: RefCell::new(Vec::new()),
    })
}

#[cfg(test)]
mod behavior_support {
    use super::*;
    use std::io::{Read, Write};
    use std::path::PathBuf;

    pub struct TestDir {
        pub root: PathBuf,
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    pub fn fresh_dir(prefix: &str) -> TestDir {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "udm-{prefix}-{}-{n}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|e| e.as_nanos())
                .unwrap_or(0)
        ));
        TestDir { root }
    }

    pub struct EngineFixture {
        pub dir: TestDir,
        pub engine: Arc<Engine>,
    }

    impl Drop for EngineFixture {
        fn drop(&mut self) {
            self.engine.shutdown();
        }
    }

    pub fn engine_fixture(prefix: &str) -> EngineFixture {
        let dir = fresh_dir(prefix);
        std::fs::create_dir_all(dir.root.join("downloads")).unwrap();
        let settings = usagi::config::Settings {
            http3_enabled: false,
            use_system_proxy: false,
            segments_per_task: 1,
            default_download_dir: dir.root.join("downloads").to_string_lossy().into(),
            ..usagi::config::Settings::default()
        };
        let engine = Arc::new(
            usagi::EngineBuilder::new()
                .paths(usagi::Paths {
                    root: dir.root.clone(),
                    db_file: dir.root.join("test.redb"),
                    log_file: dir.root.join("logs").join("test.log"),
                    temp_dir: dir.root.join("tmp"),
                    default_download_dir: dir.root.join("downloads"),
                    portable: true,
                    exe_dir: Some(dir.root.clone()),
                })
                .settings(settings)
                .worker_threads(2)
                .build()
                .unwrap(),
        );
        EngineFixture { dir, engine }
    }

    struct PayloadServer {
        port: u16,
        stop: Arc<std::sync::atomic::AtomicBool>,
        handle: Option<std::thread::JoinHandle<()>>,
    }

    impl Drop for PayloadServer {
        fn drop(&mut self) {
            self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    fn payload_server(payload: &[u8]) -> PayloadServer {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_rx = stop.clone();
        let payload = payload.to_vec();
        let handle = std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(60);
            while !stop_rx.load(std::sync::atomic::Ordering::Relaxed) {
                assert!(Instant::now() < deadline, "server outlived its test");
                let (mut stream, _) = match listener.accept() {
                    Ok(pair) => pair,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                        continue;
                    }
                    Err(e) => panic!("{e}"),
                };
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                let mut req = Vec::new();
                let mut byte = [0u8; 1];
                while !req.ends_with(b"\r\n\r\n") {
                    stream.read_exact(&mut byte).unwrap();
                    req.push(byte[0]);
                }
                let head = String::from_utf8_lossy(&req);
                if head.starts_with("HEAD ") {
                    write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        payload.len()
                    )
                    .unwrap();
                } else {
                    write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        payload.len()
                    )
                    .unwrap();
                    stream.write_all(&payload).unwrap();
                }
            }
        });
        PayloadServer {
            port,
            stop,
            handle: Some(handle),
        }
    }

    pub fn completed_download(engine: &Engine, payload: &[u8]) -> TaskSnapshot {
        let server = payload_server(payload);
        let id = engine
            .add(AddRequest::new(&format!(
                "http://127.0.0.1:{}/served.bin",
                server.port
            )))
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        let task = loop {
            let task = engine.task(id).unwrap();
            if task.state.is_terminal() {
                break task;
            }
            assert!(Instant::now() < deadline, "download never finished");
            std::thread::sleep(Duration::from_millis(20));
        };
        assert_eq!(task.state, TaskState::Completed);
        assert_eq!(std::fs::read(&task.final_path).unwrap(), payload);
        engine.save_settings(engine.settings()).unwrap();
        task
    }

    pub fn settle_engine(engine: &Engine) {
        engine.save_settings(engine.settings()).unwrap();
    }
}

#[cfg(test)]
mod recycle_completed_tests {
    use super::behavior_support::{completed_download, engine_fixture, settle_engine};
    use super::*;

    #[test]
    fn non_completed_task_never_confirms_and_keeps_record() {
        let f = engine_fixture("recycle-noncompleted");
        let id = f
            .engine
            .add(AddRequest::new("http://127.0.0.1:9/paused.bin").start_paused(true))
            .unwrap();
        let mut confirm_calls = Vec::new();
        let err = recycle_completed(&f.engine, id, |_| {
            confirm_calls.push(());
            true
        })
        .unwrap_err();
        assert!(err.to_string().contains("Only completed"));
        assert!(confirm_calls.is_empty());
        settle_engine(&f.engine);
        assert!(f.engine.task(id).is_some());
    }

    #[test]
    fn cancelled_confirmation_keeps_file_and_record() {
        let f = engine_fixture("recycle-cancelled");
        let payload = b"cancelled recycle confirmation".repeat(64);
        let task = completed_download(&f.engine, &payload);
        let mut confirm_paths = Vec::new();
        recycle_completed(&f.engine, task.id, |path| {
            confirm_paths.push(path.to_owned());
            false
        })
        .unwrap();
        assert_eq!(confirm_paths, vec![task.final_path.clone()]);
        assert!(std::path::Path::new(&task.final_path).is_file());
        settle_engine(&f.engine);
        assert!(f.engine.task(task.id).is_some());
    }

    #[test]
    fn bulk_recycle_leaves_unfinished_tasks_alone() {
        let f = engine_fixture("recycle-bulk-unfinished");
        let id = f
            .engine
            .add(AddRequest::new("http://127.0.0.1:9/part.bin").start_paused(true))
            .unwrap();
        assert_eq!(recycle_many(&f.engine, &[id]), (0, vec![]));
        assert!(f.engine.task(id).is_some());
    }

    #[test]
    fn missing_file_reports_recycle_error_and_keeps_record() {
        let f = engine_fixture("recycle-missing");
        let payload = b"missing before recycle".repeat(64);
        let task = completed_download(&f.engine, &payload);
        std::fs::remove_file(&task.final_path).unwrap();
        let err = recycle_completed(&f.engine, task.id, |_| true).unwrap_err();
        assert!(err.to_string().contains("Recycle Bin"));
        settle_engine(&f.engine);
        assert!(f.engine.task(task.id).is_some());
    }

    #[cfg(windows)]
    fn recycle_bin_item_count(root: &std::path::Path) -> i64 {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::Shell::{SHQueryRecycleBinW, SHQUERYRBINFO};

        let root: Vec<u16> = root.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut info = SHQUERYRBINFO {
            cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32,
            i64Size: 0,
            i64NumItems: 0,
        };
        let hr = unsafe { SHQueryRecycleBinW(root.as_ptr(), &mut info) };
        assert_eq!(hr, 0, "SHQueryRecycleBinW failed: 0x{hr:08x}");
        info.i64NumItems
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "moves one disposable file into the desktop Recycle Bin"]
    fn confirmed_recycle_removes_file_then_record() {
        let f = engine_fixture("recycle-confirmed");
        let payload = b"confirmed recycle".repeat(64);
        let task = completed_download(&f.engine, &payload);
        let path = std::path::PathBuf::from(&task.final_path);
        assert!(path.starts_with(&f.dir.root));
        let root = path.ancestors().last().unwrap().to_path_buf();
        let before = recycle_bin_item_count(&root);
        recycle_completed(&f.engine, task.id, |_| true).unwrap();
        settle_engine(&f.engine);
        let after = recycle_bin_item_count(&root);
        assert!(
            after >= before + 1,
            "Recycle Bin item count did not rise: before={before} after={after}"
        );
        assert!(!path.try_exists().unwrap());
        assert!(f.engine.task(task.id).is_none());
    }
}

#[cfg(test)]
mod selection_totals_tests {
    use super::behavior_support::{
        completed_download, engine_fixture, settle_engine, EngineFixture,
    };
    use super::*;

    struct GuiFixture {
        engine: EngineFixture,
        g: Rc<Gui>,
        ui: AppWindow,
    }

    impl Drop for GuiFixture {
        fn drop(&mut self) {
            let _ = self.ui.hide();
            self.engine.engine.shutdown();
        }
    }

    fn fixture() -> GuiFixture {
        test_platform::install();
        let ui = AppWindow::new().unwrap();
        ui.global::<crate::I18n>().on_translate(|key, language| {
            if language == 1 {
                crate::i18n::vi(key.as_str()).into()
            } else {
                key
            }
        });
        ui.show().unwrap();
        ui.set_language_index(0);
        ui.set_theme_pref(1);
        ui.set_theme_index(1);
        ui.invoke_apply_native_theme();
        ui.set_view(0);
        let engine = engine_fixture("selection-totals");
        let g = gui_for_test_with_ui(engine.engine.clone(), None, ui.as_weak());
        ui.set_tasks(ModelRc::from(g.tasks.clone()));
        ui.set_endpoints(ModelRc::from(g.endpoints.clone()));
        ui.set_category_nav(ModelRc::from(g.category_nav.clone()));
        ui.set_set_category_rules(ModelRc::from(g.category_rules.clone()));
        wire_selection_callbacks(&ui, &g);
        refresh_ui(&g);
        GuiFixture { engine, g, ui }
    }

    #[test]
    fn refresh_publishes_selection_totals_and_prunes_hidden_rows() {
        let f = fixture();
        let alpha = f
            .engine
            .engine
            .add(AddRequest::new("http://127.0.0.1:9/alpha.bin").start_paused(true))
            .unwrap();
        let beta = f
            .engine
            .engine
            .add(AddRequest::new("http://127.0.0.1:9/beta.bin").start_paused(true))
            .unwrap();
        settle_engine(&f.engine.engine);
        refresh_ui(&f.g);
        assert_eq!(f.engine.engine.task(alpha).unwrap().total_size, None);
        assert_eq!(f.engine.engine.task(beta).unwrap().total_size, None);

        f.ui.invoke_toggle_selection(alpha.to_string().into());
        f.ui.invoke_toggle_selection(beta.to_string().into());
        assert_eq!(f.ui.get_selected_count(), 2);
        assert_eq!(f.ui.get_selected_unknown(), 2);
        assert_eq!(f.ui.get_selected_size().to_string(), crate::num::human_bytes(0.0));

        f.ui.invoke_clear_selection();
        let payload = vec![0x42u8; 4097];
        let completed = completed_download(&f.engine.engine, &payload);
        assert_eq!(completed.total_size, Some(payload.len() as u64));
        f.ui.invoke_toggle_selection(completed.id.to_string().into());
        assert_eq!(f.ui.get_selected_unknown(), 0);
        assert_eq!(
            f.ui.get_selected_size().to_string(),
            crate::num::human_bytes(payload.len() as f64)
        );

        f.ui.invoke_toggle_selection(alpha.to_string().into());
        f.ui.invoke_toggle_selection(beta.to_string().into());
        assert_eq!(f.ui.get_selected_count(), 3);
        assert_eq!(f.ui.get_selected_unknown(), 2);
        assert_eq!(
            f.ui.get_selected_size().to_string(),
            crate::num::human_bytes(payload.len() as f64)
        );

        // refresh really prunes the selection itself to visible rows; the hidden
        // completed row and beta neither count here nor rejoin when the filter clears.
        f.ui.set_filter("alpha".into());
        refresh_ui(&f.g);
        assert_eq!(f.ui.get_selected_count(), 1);
        assert_eq!(f.ui.get_selected_unknown(), 1);
        assert_eq!(f.ui.get_selected_size().to_string(), crate::num::human_bytes(0.0));
        assert_eq!(f.g.selection.borrow().selected, BTreeSet::from([alpha]));
        f.ui.set_filter("".into());
        refresh_ui(&f.g);
        assert_eq!(f.ui.get_selected_count(), 1);
        assert_eq!(f.ui.get_selected_unknown(), 1);
        assert_eq!(f.ui.get_selected_size().to_string(), crate::num::human_bytes(0.0));
    }
}

#[cfg(test)]
mod show_guard_tests {
    use super::{placement_rescue_needed, show_guard_needed};

    #[test]
    fn w4_show_guard_reshows_only_intended_visible_lost_ws_visible() {
        // Jayce CP1 shape: intended visible, HWND exists, not
        // minimized, WS_VISIBLE lost.
        assert!(show_guard_needed(true, 1706048, false, false));
        // Healthy visible window: no-op.
        assert!(!show_guard_needed(true, 1706048, false, true));
        // Tray-hidden start / close-to-tray: never resurrect.
        assert!(!show_guard_needed(false, 1706048, false, false));
        // Minimized is a legitimate invisible state.
        assert!(!show_guard_needed(true, 1706048, true, false));
        // No HWND yet: bind/show paths own creation.
        assert!(!show_guard_needed(true, 0, false, false));
    }

    #[test]
    fn placement_rescue_ignores_minimized_window() {
        // Tray-show stuck at (-32000,-32000) with IsIconic == false: rescue.
        assert!(placement_rescue_needed(true, 1706048, false, true));
        // Legitimately taskbar-minimized (IsIconic == true): never un-minimize.
        assert!(!placement_rescue_needed(true, 1706048, true, true));
        // Tray-hidden: never rescue.
        assert!(!placement_rescue_needed(false, 1706048, false, true));
        // Normal on-screen window: no-op.
        assert!(!placement_rescue_needed(true, 1706048, false, false));
        // No HWND yet: no-op.
        assert!(!placement_rescue_needed(true, 0, false, true));
    }
}

#[cfg(all(test, windows))]
mod s2_render_tests {
    use super::test_platform;
    use super::*;
    use usagi::store::records::{TransportKind, TransportSummary};

    // Exercise the real row/detail bindings and software renderer at the minimum
    // width: family history must not silently elide the second family.
    #[test]
    fn s2_mixed_family_detail_headless_render() {
        test_platform::install();
        let ui = AppWindow::new().unwrap();
        let window = test_platform::latest_window();
        ui.global::<crate::I18n>().on_translate(|key, language| {
            if language == 1 {
                crate::i18n::vi(key.as_str()).into()
            } else {
                key
            }
        });
        let mut task = TaskSnapshot {
            id: 1,
            url: "https://localhost/proof.bin".into(),
            filename: "Mixed transport proof.bin".into(),
            dest_dir: "C:/proof/downloads".into(),
            state: TaskState::Downloading,
            state_label: "Downloading".into(),
            total_size: Some(262281),
            received: 131140,
            fraction: Some(0.5),
            speed_bps: 65536.0,
            avg_speed_bps: 65536.0,
            eta_secs: 2.0,
            segments_done: 2,
            segments_total: 4,
            active_requests: 2,
            error: None,
            retry_in: None,
            transport: None,
            transport_summary: TransportSummary::Mixed(vec![
                TransportKind::Http3,
                TransportKind::Http2,
            ]),
            paths: vec![
                usagi::net::lane::PathSnapshot {
                    generation: 1,
                    family: usagi::net::http12::Family::V4,
                    allocation_epoch: 0,
                    active_ranges: 1,
                    observed_protocols: vec![TransportKind::Http3],
                    logical_url: "https://localhost/proof.bin".into(),
                    endpoint: Some("127.0.0.1:8443".parse().unwrap()),
                },
                usagi::net::lane::PathSnapshot {
                    generation: 1,
                    family: usagi::net::http12::Family::V6,
                    allocation_epoch: 0,
                    active_ranges: 1,
                    observed_protocols: vec![TransportKind::Http2],
                    logical_url: "https://localhost/proof.bin".into(),
                    endpoint: Some("[::1]:443".parse().unwrap()),
                },
            ],
            created_at: 0,
            started_at: Some(0),
            finished_at: None,
            final_path: "C:/proof/downloads/proof.bin".into(),
            expected_hash: None,
            computed_hash: None,
            attempts: 0,
            segment_retry: None,
            verify_bps: 0.0,
            accept_ranges: true,
            ranges_observed: true,
        };
        ui.show().unwrap();
        ui.set_category_nav(ModelRc::new(VecModel::from(vec![
            CategoryNav {
                id: "".into(),
                label: "All categories".into(),
                badge: "6".into(),
                glyph: "*".into(),
                kind: 0,
            },
            CategoryNav {
                id: "documents".into(),
                label: "Documents".into(),
                badge: "2".into(),
                glyph: "D".into(),
                kind: 0,
            },
            CategoryNav {
                id: "music".into(),
                label: "Music".into(),
                badge: "1".into(),
                glyph: "M".into(),
                kind: 0,
            },
            CategoryNav {
                id: "".into(),
                label: "Finished".into(),
                badge: "1".into(),
                glyph: "\u{2713}".into(),
                kind: 1,
            },
            CategoryNav {
                id: "".into(),
                label: "Unfinished".into(),
                badge: "5".into(),
                glyph: "\u{2026}".into(),
                kind: 2,
            },
        ])));
        let mut palette_samples = [None, None];
        for vietnamese in [false, true] {
            for theme in [0, 1] {
                for (width, height) in [(800u32, 640u32), (1040, 720), (1600, 900)] {
                    ui.set_language_index(if vietnamese { 1 } else { 0 });
                    ui.set_theme_index(theme);
                    ui.set_theme_pref(theme);
                    ui.invoke_apply_native_theme();
                    crate::tray::set_menu_theme(ui.get_theme_index() == 0);
                    ui.set_tasks(ModelRc::new(VecModel::from(vec![row_from(
                        &task, vietnamese, false,
                    )])));
                    let connections = connection_text(&task, vietnamese);
                    assert!(connections.contains("IPv4: H3"));
                    assert!(connections.contains("IPv6: H2"));
                    window.set_size(slint::PhysicalSize::new(width, height));
                    window.request_redraw();
                    let mut pixels = vec![slint::Rgb8Pixel::default(); (width * height) as usize];
                    for pass in 0..4 {
                        window.request_redraw();
                        assert!(window.draw_if_needed(|renderer| {
                            renderer.render(&mut pixels, width as usize);
                        }));
                        if pass == 1 {
                            test_platform::settle_animations();
                        }
                    }
                    if !vietnamese && width == 800 {
                        palette_samples[theme as usize] = Some(pixels[0]);
                    }
                    if let Some(root) = std::env::var_os("UDM_S2_RENDER_DIR") {
                        let root = std::path::PathBuf::from(root);
                        std::fs::create_dir_all(&root).unwrap();
                        let bytes: Vec<_> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
                        image::save_buffer(
                            root.join(format!(
                                "mixed-{}-{theme}-{width}.png",
                                if vietnamese { "vi" } else { "en" }
                            )),
                            &bytes,
                            width,
                            height,
                            image::ColorType::Rgb8,
                        )
                        .unwrap();
                    }
                }
            }
        }
        assert_ne!(
            palette_samples[0], palette_samples[1],
            "dark and light renders must differ"
        );
        task.paths[0].active_ranges = 0;
        task.paths[0].observed_protocols.push(TransportKind::Http2);
        assert_eq!(
            connection_text(&task, false),
            "IPv4: H3/H2 (ready), IPv6: H2 (active)"
        );
        ui.hide().unwrap();
    }
}

/// A2 category editor through the real window: the handlers read and write
/// the live AppWindow properties, persist via the synchronous save path,
/// and the CATEGORIES section renders headless. This seat cannot read
/// images, so the render is verified programmatically (open vs closed and
/// populated vs minimal must differ) and PNGs are preserved under
/// UDM_A2_RENDER_DIR for visual review.
#[cfg(all(test, windows))]
mod a2_render_tests {
    use super::test_platform;
    use super::*;
    use usagi::category::default_categories;

    struct Dir {
        root: std::path::PathBuf,
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn fresh_dir() -> Dir {
        let root = std::env::temp_dir().join(format!(
            "udm-a2-render-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|e| e.as_nanos())
                .unwrap_or(0)
        ));
        Dir { root }
    }

    fn idle_engine(root: &std::path::Path) -> usagi::Engine {
        std::fs::create_dir_all(root.join("downloads")).unwrap();
        usagi::EngineBuilder::new()
            .paths(usagi::Paths {
                root: root.to_path_buf(),
                db_file: root.join("test.redb"),
                log_file: root.join("logs").join("test.log"),
                temp_dir: root.join("tmp"),
                default_download_dir: root.join("downloads"),
                portable: true,
                exe_dir: Some(root.to_path_buf()),
            })
            .idle(true)
            .worker_threads(2)
            .build()
            .expect("idle engine")
    }

    #[test]
    fn a2_category_editor_handlers_and_headless_render() {
        test_platform::install();
        let ui = AppWindow::new().unwrap();
        let window = test_platform::latest_window();
        ui.global::<crate::I18n>().on_translate(|key, language| {
            if language == 1 {
                crate::i18n::vi(key.as_str()).into()
            } else {
                key
            }
        });
        ui.show().unwrap();
        ui.set_language_index(0);
        ui.set_theme_index(0);
        ui.set_theme_pref(0);
        ui.invoke_apply_native_theme();
        ui.set_view(2);
        // Settings is split into pages; the category list is page 2.
        ui.set_settings_page(2);

        let dir = fresh_dir();
        let engine = Arc::new(idle_engine(&dir.root));
        let g = gui_for_test_with_ui(engine.clone(), None, ui.as_weak());
        ui.set_tasks(ModelRc::from(g.tasks.clone()));
        ui.set_endpoints(ModelRc::from(g.endpoints.clone()));
        ui.set_category_nav(ModelRc::from(g.category_nav.clone()));
        ui.set_set_category_rules(ModelRc::from(g.category_rules.clone()));
        refresh_ui(&g);

        let base = default_categories();
        assert_eq!(g.category_rules.row_count(), base.len());

        // New: blank form, save persists and closes, list grows by one.
        open_category_editor(&g, None);
        assert!(ui.get_set_category_editor_open());
        assert!(ui.get_set_category_edit_is_new());
        ui.set_set_category_edit_folder("Notes".into());
        ui.set_set_category_edit_suffixes(".note, .memo".into());
        save_category_edit(&g);
        assert!(!ui.get_set_category_editor_open());
        assert_eq!(ui.get_set_category_edit_error().as_str(), "");
        assert!(engine
            .settings()
            .category_rules()
            .iter()
            .any(|r| r.id == "notes"));
        assert_eq!(g.category_rules.row_count(), base.len() + 1);

        // Edit a built-in: the id survives the folder rename.
        open_category_editor(&g, Some("documents"));
        assert!(!ui.get_set_category_edit_is_new());
        assert_eq!(ui.get_set_category_edit_id().as_str(), "documents");
        ui.set_set_category_edit_folder("Papers".into());
        save_category_edit(&g);
        let doc = engine
            .settings()
            .category_rules()
            .into_iter()
            .find(|r| r.id == "documents")
            .unwrap();
        assert_eq!(doc.folder, "Papers");

        // Invalid folder: the form stays open with the reason, store untouched.
        let before_invalid = engine.settings().category_rules();
        open_category_editor(&g, None);
        ui.set_set_category_edit_folder("../evil".into());
        ui.set_set_category_edit_suffixes(".x".into());
        save_category_edit(&g);
        assert!(ui.get_set_category_editor_open());
        assert!(ui
            .get_set_category_edit_error()
            .as_str()
            .contains("invalid folder"));
        assert_eq!(engine.settings().category_rules(), before_invalid);
        cancel_category_edit(&g);
        assert!(!ui.get_set_category_editor_open());
        assert_eq!(ui.get_set_category_edit_error().as_str(), "");

        // Remove: the sidebar selection falls back to All; Other is refused.
        ui.set_category("music".into());
        remove_category(&g, "music");
        assert!(!engine
            .settings()
            .category_rules()
            .iter()
            .any(|r| r.id == "music"));
        assert_eq!(ui.get_category().as_str(), "");
        remove_category(&g, "other");
        assert!(engine
            .settings()
            .category_rules()
            .iter()
            .any(|r| r.id == "other"));

        let render = |tag: &str| -> Vec<slint::Rgb8Pixel> {
            let (w, h) = (1000u32, 2000u32);
            window.set_size(slint::PhysicalSize::new(w, h));
            window.request_redraw();
            let mut pixels = vec![slint::Rgb8Pixel::default(); (w * h) as usize];
            assert!(window.draw_if_needed(|r| {
                r.render(&mut pixels, w as usize);
            }));
            if let Some(root) = std::env::var_os("UDM_A2_RENDER_DIR") {
                let root = std::path::PathBuf::from(root);
                std::fs::create_dir_all(&root).unwrap();
                let bytes: Vec<_> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
                image::save_buffer(
                    root.join(format!("{tag}.png")),
                    &bytes,
                    w,
                    h,
                    image::ColorType::Rgb8,
                )
                .unwrap();
            }
            pixels
        };
        let differs = |a: &[slint::Rgb8Pixel], b: &[slint::Rgb8Pixel]| {
            a.iter().zip(b).filter(|(x, y)| x != y).count()
        };

        // Populated list, editor closed vs open: the inline form must render.
        refresh_ui(&g);
        ui.set_set_category_editor_open(false);
        let closed = render("categories-closed");
        open_category_editor(&g, None);
        let open = render("categories-editor-open");
        let d1 = differs(&closed, &open);
        assert!(d1 > 1000, "editor form must change the render, diff={d1}");

        // Minimal list (fallthrough only) vs populated: the repeater must render.
        let mut s = engine.settings();
        s.categories = Some(vec![CategoryRule {
            id: "other".into(),
            folder: "Other".into(),
            suffixes: vec![],
        }]);
        engine.save_settings(s).unwrap();
        refresh_ui(&g);
        cancel_category_edit(&g);
        assert_eq!(g.category_rules.row_count(), 1);
        let minimal = render("categories-minimal");
        let d2 = differs(&closed, &minimal);
        assert!(
            d2 > 1000,
            "list row count must change the render, diff={d2}"
        );

        // Vietnamese: the section still renders (localization survives).
        ui.set_language_index(1);
        refresh_ui(&g);
        let vi = render("categories-vi");
        assert!(
            differs(&minimal, &vi) > 0,
            "language must change the render"
        );

        ui.hide().unwrap();
        engine.shutdown();
    }
}

/// A3 sort/column layout through the real window: the handlers reorder only
/// the display projection, persist order/visibility/width/sort to redb, and
/// restore-default returns to a byte-identical default render. This seat
/// cannot read images, so the render is verified programmatically (default is
/// a fixed point of restore; sort/toggle/resize each change it) and PNGs are
/// preserved under UDM_A3_RENDER_DIR for visual review.
#[cfg(test)]
mod a3_render_tests {
    use super::test_platform;
    use super::*;

    struct Dir {
        root: std::path::PathBuf,
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn fresh_dir() -> Dir {
        let root = std::env::temp_dir().join(format!(
            "udm-a3-render-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|e| e.as_nanos())
                .unwrap_or(0)
        ));
        Dir { root }
    }

    fn idle_engine(root: &std::path::Path) -> usagi::Engine {
        std::fs::create_dir_all(root.join("downloads")).unwrap();
        usagi::EngineBuilder::new()
            .paths(usagi::Paths {
                root: root.to_path_buf(),
                db_file: root.join("test.redb"),
                log_file: root.join("logs").join("test.log"),
                temp_dir: root.join("tmp"),
                default_download_dir: root.join("downloads"),
                portable: true,
                exe_dir: Some(root.to_path_buf()),
            })
            .idle(true)
            .worker_threads(2)
            .build()
            .expect("idle engine")
    }

    #[test]
    fn a3_column_layout_handlers_and_headless_render() {
        test_platform::install();
        let ui = AppWindow::new().unwrap();
        let window = test_platform::latest_window();
        ui.global::<crate::I18n>().on_translate(|key, language| {
            if language == 1 {
                crate::i18n::vi(key.as_str()).into()
            } else {
                key
            }
        });
        ui.show().unwrap();
        ui.set_language_index(0);
        ui.set_theme_index(0);
        ui.set_theme_pref(0);
        ui.invoke_apply_native_theme();
        ui.set_view(0);

        let dir = fresh_dir();
        // Finished files: only their page has columns to sort, hide and size.
        // Each was added a minute after the one before.
        {
            let store = usagi::store::Store::open(dir.root.join("test.redb")).unwrap();
            let start = util::now_millis() - 600_000;
            for (i, name) in ["zebra.mp3", "apple.mp3", "mango.mp3"].iter().enumerate() {
                let mut record = usagi::store::TaskRecord::new(
                    store.next_task_id().unwrap(),
                    &format!("http://127.0.0.1:9/{name}"),
                    &dir.root.join("downloads"),
                    Some(name.to_string()),
                );
                // A finished task without its file is dropped at start.
                let bytes = vec![0u8; 100_000 * (i + 1)];
                std::fs::create_dir_all(dir.root.join("downloads")).unwrap();
                std::fs::write(dir.root.join("downloads").join(name), &bytes).unwrap();
                record.state = TaskState::Completed;
                record.total_size = Some(bytes.len() as u64);
                record.created_at = start + 60_000 * i as i64;
                record.finished_at = Some(record.created_at + 30_000);
                store.put_task(&record).unwrap();
            }
        }
        let engine = Arc::new(idle_engine(&dir.root));
        let g = gui_for_test_with_ui(engine.clone(), None, ui.as_weak());
        ui.set_tasks(ModelRc::from(g.tasks.clone()));
        ui.set_endpoints(ModelRc::from(g.endpoints.clone()));
        ui.set_category_nav(ModelRc::from(g.category_nav.clone()));
        ui.set_set_category_rules(ModelRc::from(g.category_rules.clone()));
        // Apply the default layout exactly as setup() does, then populate rows.
        ui.set_library(LIBRARY_FINISHED);
        push_columns_to_ui(&ui, &g.ui_prefs.borrow());
        refresh_ui(&g);
        assert_eq!(g.tasks.row_count(), 3);

        // Other builds share this volume and can change free-space text between
        // refreshes. Hold this unrelated live readout fixed while comparing the
        // entire frame for exact column restore behavior.
        let disk = ui.get_status();
        let render = |tag: &str| -> Vec<slint::Rgb8Pixel> {
            let mut status = ui.get_status();
            status.disk_text = disk.disk_text.clone();
            status.disk_free_text = disk.disk_free_text.clone();
            status.disk_note_text = disk.disk_note_text.clone();
            status.disk_fraction = disk.disk_fraction;
            ui.set_status(status);
            // 1040 is the window's preferred width, the width the Added
            // slack decision is made at. The second draw lets Lang.english
            // follow language-index before the probes are measured.
            let (w, h) = (1040u32, 640u32);
            window.set_size(slint::PhysicalSize::new(w, h));
            let mut pixels = vec![slint::Rgb8Pixel::default(); (w * h) as usize];
            for pass in 0..4 {
                window.request_redraw();
                assert!(window.draw_if_needed(|r| {
                    r.render(&mut pixels, w as usize);
                }));
                if pass == 1 {
                    test_platform::settle_animations();
                }
            }
            if let Some(root) = std::env::var_os("UDM_A3_RENDER_DIR") {
                let root = std::path::PathBuf::from(root);
                std::fs::create_dir_all(&root).unwrap();
                let bytes: Vec<_> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
                image::save_buffer(
                    root.join(format!("{tag}.png")),
                    &bytes,
                    w,
                    h,
                    image::ColorType::Rgb8,
                )
                .unwrap();
            }
            pixels
        };
        let differs = |a: &[slint::Rgb8Pixel], b: &[slint::Rgb8Pixel]| {
            a.iter().zip(b).filter(|(x, y)| x != y).count()
        };
        let names =
            |g: &Rc<Gui>| -> Vec<String> { g.tasks.iter().map(|r| r.name.to_string()).collect() };

        // Default resting render: no sort indicator, every column dynamic/visible.
        // Without a sort the latest file comes first.
        let default_names = names(&g);
        let default = render("a3-default");
        assert_eq!(ui.get_col_name_sort(), 0);
        assert_eq!(ui.get_col_size_sort(), 0);
        assert!(ui.get_col_name_visible());
        assert_eq!(ui.get_col_name_override(), -1.0);

        // Sort by added ascending: the rows turn around and the indicator
        // appears on the Added header.
        sort_column(&g, "created");
        assert_eq!(ui.get_col_added_sort(), 1);
        assert_eq!(names(&g), vec!["zebra.mp3", "apple.mp3", "mango.mp3"]);
        let sorted = render("a3-sorted-created");
        assert!(
            differs(&default, &sorted) > 100,
            "created sort must change the render"
        );

        // Restore default: byte-identical to the original default render.
        restore_columns(&g);
        assert_eq!(ui.get_col_added_sort(), 0);
        assert_eq!(names(&g), default_names, "restore returns to the first order");
        let restored = render("a3-restored");
        assert_eq!(
            differs(&default, &restored),
            0,
            "restore must return to the identical default render"
        );

        // Hide the size column: width collapses, the offset chain shifts left.
        toggle_column(&g, "size");
        assert!(!ui.get_col_size_visible());
        let hidden = render("a3-size-hidden");
        assert!(
            differs(&default, &hidden) > 100,
            "hiding a column must change the render"
        );
        restore_columns(&g);
        assert_eq!(differs(&default, &render("a3-restored2")), 0);

        // Resize the name column to a fixed width: applied verbatim and persisted.
        resize_column(&g, "name", 320.0);
        assert_eq!(ui.get_col_name_override(), 320.0);
        let resized = render("a3-name-resized");
        assert!(
            differs(&default, &resized) > 100,
            "a fixed width must change the render"
        );
        let saved = engine.store().load_ui_preferences().unwrap().unwrap();
        let name_col = saved.columns.iter().find(|c| c.id == "name").unwrap();
        assert!(name_col.fixed);
        assert_eq!(name_col.width, 320.0);
        restore_columns(&g);
        assert_eq!(differs(&default, &render("a3-restored3")), 0);

        // Vietnamese: the default layout still renders (localization survives).
        ui.set_language_index(1);
        push_columns_to_ui(&ui, &g.ui_prefs.borrow());
        refresh_ui(&g);
        let vi = render("a3-default-vi");
        assert!(
            differs(&default, &vi) > 0,
            "language must change the render"
        );

        // The last control of a row keeps its place in both languages. (Header
        // and cells are compared column by column in mainwin_redesign_tests.)
        let end_of_rows = |frame: &[slint::Rgb8Pixel]| {
            let (w, ground) = (1040usize, frame[600 * 1040 + 520]);
            let far = |p: &slint::Rgb8Pixel| p.g.abs_diff(ground.g) > 90;
            (900..w).rev().find(|x| (200..380).any(|y| far(&frame[y * w + x])))
        };
        let end = end_of_rows(&default).expect("a row ends in a control");
        assert!((960..1024).contains(&end), "the last control ends at {end}");
        assert_eq!(end_of_rows(&vi), Some(end));

        ui.hide().unwrap();
        engine.shutdown();
    }
}

/// A1 acceptance. Every menu and keyboard alias runs through the same guard the
/// toolbar strip uses, Show details owns a separate manual book, and the bar
/// renders at min/normal/max in EN/VI and light/dark. Pixel counts stand in for
/// eyeballing here; the PNGs under UDM_A1_RENDER_DIR are the evidence for QA.
#[cfg(test)] // not windows-gated: completion_open_tests shares this module fixture (E0433 on Linux test builds), and its software-renderer tests pass on Linux
mod a1_render_tests {
    use super::test_platform;
    use super::*;
    use crate::parity::commands::CommandState;
    use slint::platform::software_renderer::MinimalSoftwareWindow;
    use slint::platform::{Key, PointerEventButton, WindowEvent};

    const MIN: (u32, u32) = (800, 460);
    #[allow(dead_code)]
    const NORMAL: (u32, u32) = (1280, 760);
    #[allow(dead_code)]
    const MAX: (u32, u32) = (1600, 1000);
    // The sidebar is a fixed 220px (app.slint). Its nav scrollbar fades with
    // pointer movement, so byte-exact frame comparisons cover the content
    // column, which is the surface A1 adds to.
    #[allow(dead_code)]
    const SIDEBAR_W: u32 = 220;

    struct Dir {
        root: std::path::PathBuf,
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn fresh_dir() -> Dir {
        // The clock alone is not enough: the two tests start on parallel
        // threads and Windows' timestamp granularity let them collide on one
        // redb file, which the second open reports as DatabaseLocked.
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "udm-a1-render-{}-{}-{}",
            std::process::id(),
            n,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|e| e.as_nanos())
                .unwrap_or(0)
        ));
        Dir { root }
    }

    fn idle_engine(root: &std::path::Path) -> usagi::Engine {
        std::fs::create_dir_all(root.join("downloads")).unwrap();
        usagi::EngineBuilder::new()
            .paths(usagi::Paths {
                root: root.to_path_buf(),
                db_file: root.join("test.redb"),
                log_file: root.join("logs").join("test.log"),
                temp_dir: root.join("tmp"),
                default_download_dir: root.join("downloads"),
                portable: true,
                exe_dir: Some(root.to_path_buf()),
            })
            .idle(true)
            .worker_threads(2)
            .build()
            .expect("idle engine")
    }

    pub(super) struct Fixture {
        _dir: Dir,
        pub(super) engine: Arc<usagi::Engine>,
        pub(super) g: Rc<Gui>,
        pub(super) ui: AppWindow,
        window: Rc<MinimalSoftwareWindow>,
        pub(super) ids: Vec<u64>,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = self.ui.hide();
            self.engine.shutdown();
        }
    }

    pub(super) fn fixture() -> Fixture {
        test_platform::install();
        let ui = AppWindow::new().unwrap();
        let window = test_platform::latest_window();
        ui.global::<crate::I18n>().on_translate(|key, language| {
            if language == 1 {
                crate::i18n::vi(key.as_str()).into()
            } else {
                key
            }
        });
        ui.show().unwrap();
        ui.set_language_index(0);
        // theme-pref 1 is light; apply-native-theme resolves index from pref,
        // so the render does not depend on the host OS colour scheme.
        ui.set_theme_pref(1);
        ui.set_theme_index(1);
        ui.invoke_apply_native_theme();
        ui.set_view(0);

        let dir = fresh_dir();
        let engine = Arc::new(idle_engine(&dir.root));
        // Two paused tasks plus one the idle engine leaves Queued: Pause all and
        // Resume all are both live, and no transfer can start on its own.
        let mut ids = Vec::new();
        for name in ["alpha.bin", "beta.bin"] {
            ids.push(
                engine
                    .add(AddRequest::new(&format!("http://127.0.0.1:9/{name}")).start_paused(true))
                    .unwrap(),
            );
        }
        ids.push(
            engine
                .add(AddRequest::new("http://127.0.0.1:9/gamma.bin"))
                .unwrap(),
        );
        let g = gui_for_test_with_ui(engine.clone(), None, ui.as_weak());
        ui.set_tasks(ModelRc::from(g.tasks.clone()));
        ui.set_endpoints(ModelRc::from(g.endpoints.clone()));
        ui.set_category_nav(ModelRc::from(g.category_nav.clone()));
        ui.set_set_category_rules(ModelRc::from(g.category_rules.clone()));
        push_columns_to_ui(&ui, &g.ui_prefs.borrow());
        // The same three wirings setup() installs, so the tests drive the real
        // Slint callbacks instead of calling the Rust helpers directly.
        let gc = g.clone();
        ui.on_menu_command(move |id| {
            if let Some(command) = Command::from_id(id.as_str()) {
                invoke_command(&gc, command);
            }
        });
        let gc = g.clone();
        ui.on_find_requested(move || focus_filter(&gc));
        crate::queue_page::wire(&ui, &g);
        crate::after_done::wire(&ui, &g);
        crate::net_page::wire(&ui, &g);
        crate::land::wire(&ui, &g);
        ui.invoke_focus_root();
        refresh_ui(&g);
        // Park the pointer on the empty bar. Hover is pointer-driven and the
        // sidebar scrollbar reacts to it, so every baseline frame has to start
        // from the same position or unrelated pixels differ.
        window.dispatch_event(WindowEvent::PointerMoved {
            position: slint::LogicalPosition::new(700.0, 13.0),
        });
        Fixture {
            _dir: dir,
            engine,
            g,
            ui,
            window,
            ids,
        }
    }

    fn menu_from(state: CommandState) -> MenuState {
        MenuState {
            add_url: state.add_url,
            batch: state.batch,
            import: state.import,
            pause_all: state.pause_all,
            resume_all: state.resume_all,
            scheduler: state.scheduler,
            speed_limit: state.speed_limit,
            columns: state.columns,
            categories: state.categories,
            show_details: state.show_details,
            find: state.find,
            about: state.about,
        }
    }

    /// Count differing pixels inside one logical band, each buffer indexed with
    /// its own stride so renders of different sizes stay comparable.
    #[allow(dead_code)]
    fn band(
        a: &[slint::Rgb8Pixel],
        aw: u32,
        b: &[slint::Rgb8Pixel],
        bw: u32,
        x0: u32,
        x1: u32,
        y0: u32,
        y1: u32,
    ) -> usize {
        let mut n = 0;
        for y in y0..y1 {
            for x in x0..x1 {
                if a[(y * aw + x) as usize] != b[(y * bw + x) as usize] {
                    n += 1;
                }
            }
        }
        n
    }

    impl Fixture {
        fn select(&self, ids: &[u64]) {
            {
                let mut sel = self.g.selection.borrow_mut();
                sel.selected.clear();
                sel.selected.extend(ids.iter().copied());
            }
            refresh_ui(&self.g);
        }

        /// Engine verbs are queued on the supervisor. save_settings replies on
        /// the same command channel, so its return is a barrier; the repaint
        /// afterwards is what the poll tick does in production.
        fn settle(&self) {
            self.engine.save_settings(self.engine.settings()).unwrap();
            refresh_ui(&self.g);
        }

        fn states(&self) -> Vec<(u64, usagi::TaskState)> {
            let mut v: Vec<_> = self
                .engine
                .snapshot()
                .iter()
                .map(|t| (t.id, t.state))
                .collect();
            v.sort_by_key(|(id, _)| *id);
            v
        }

        pub(super) fn render(&self, tag: &str, size: (u32, u32)) -> Vec<slint::Rgb8Pixel> {
            let (w, h) = size;
            self.window.set_size(slint::PhysicalSize::new(w, h));
            let mut pixels = vec![slint::Rgb8Pixel::default(); (w * h) as usize];
            // Two passes: a resize settles layout on the first draw (the sidebar
            // scrollbar only appears once the nav content is measured), so the
            // frame under test is the second. Settled frames compare byte-exact.
            for pass in 0..4 {
                self.window.request_redraw();
                assert!(self.window.draw_if_needed(|r| {
                    r.render(&mut pixels, w as usize);
                }));
                if pass == 1 {
                    test_platform::settle_animations();
                }
            }
            if let Some(root) = std::env::var_os("UDM_A1_RENDER_DIR") {
                let root = std::path::PathBuf::from(root);
                std::fs::create_dir_all(&root).unwrap();
                let bytes: Vec<_> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
                image::save_buffer(
                    root.join(format!("{tag}.png")),
                    &bytes,
                    w,
                    h,
                    image::ColorType::Rgb8,
                )
                .unwrap();
            }
            pixels
        }

        pub(super) fn click(&self, x: f32, y: f32) {
            let position = slint::LogicalPosition::new(x, y);
            self.window
                .dispatch_event(WindowEvent::PointerMoved { position });
            self.window.dispatch_event(WindowEvent::PointerPressed {
                position,
                button: PointerEventButton::Left,
            });
            self.window.dispatch_event(WindowEvent::PointerReleased {
                position,
                button: PointerEventButton::Left,
            });
        }

        /// A real Ctrl-F: the modifier arrives as its own key event, exactly as
        /// a backend delivers it, so the capture sees modifiers.control set.
        fn ctrl_f(&self) {
            self.window.dispatch_event(WindowEvent::KeyPressed {
                text: Key::Control.into(),
            });
            self.window
                .dispatch_event(WindowEvent::KeyPressed { text: "f".into() });
            self.window
                .dispatch_event(WindowEvent::KeyReleased { text: "f".into() });
            self.window.dispatch_event(WindowEvent::KeyReleased {
                text: Key::Control.into(),
            });
        }
    }

    #[test]
    fn a1_aliases_share_one_guard_and_show_details_owns_its_own_book() {
        let f = fixture();
        let g = &f.g;
        let ui = &f.ui;
        assert_eq!(g.tasks.row_count(), 3);

        // The painted menu is the projection, for every selection shape.
        for (sel, want_details) in [
            (vec![], false),
            (vec![f.ids[0]], true),
            (f.ids.clone(), false),
            (vec![999_999], false),
        ] {
            f.select(&sel);
            let painted = ui.get_menu_state();
            assert_eq!(painted.show_details, want_details, "selection {sel:?}");
            assert!(painted.pause_all && painted.resume_all);
            assert!(painted.add_url && painted.columns && painted.categories);
            assert!(painted.find && painted.about);
            assert!(!painted.batch && !painted.import);
            assert!(painted.scheduler && painted.speed_limit);
            let snaps = f.engine.snapshot();
            assert_eq!(
                painted,
                menu_from(command_state(&snaps, &g.selection.borrow().selected)),
                "the bar and the guard read one projection"
            );
        }

        // Disabled ids are refused before dispatch, whatever the alias.
        f.select(&[]);
        for id in ["batch", "import", "show-details"] {
            ui.invoke_menu_command(id.into());
        }
        assert!(g.manual_detail.borrow().book.is_empty());
        assert_eq!(ui.get_view(), 0);
        ui.invoke_menu_command("scheduler".into());
        assert_eq!(ui.get_view(), 4);
        // Speed limit opens the total limit on Settings > Downloads.
        ui.invoke_menu_command("speed-limit".into());
        assert_eq!((ui.get_view(), ui.get_settings_page()), (2, 1));
        ui.set_view(0);
        f.select(&f.ids[..2]);
        ui.invoke_menu_command("show-details".into());
        assert!(g.manual_detail.borrow().book.is_empty(), "two selected");
        // Unknown ids are dropped, never guessed at.
        ui.invoke_menu_command("delete-file".into());
        ui.invoke_menu_command("".into());
        assert_eq!(ui.get_view(), 0);

        // A stale selection that refresh has not pruned yet is still refused:
        // the guard re-reads the live snapshot, not the painted state.
        {
            let mut sel = g.selection.borrow_mut();
            sel.selected.clear();
            sel.selected.insert(999_999);
        }
        ui.invoke_menu_command("show-details".into());
        assert!(g.manual_detail.borrow().book.is_empty());

        // One real selected task opens exactly one manual slot, and the browser
        // association book stays empty: separate identity bookkeeping.
        f.select(&[f.ids[0]]);
        ui.invoke_menu_command("show-details".into());
        assert!(g.manual_detail.borrow().book.is_open(f.ids[0]));
        assert_eq!(g.manual_detail.borrow().book.len(), 1);
        assert!(g.detail.borrow().book.open_slots().is_empty());
        ui.invoke_menu_command("show-details".into());
        assert_eq!(
            g.manual_detail.borrow().book.len(),
            1,
            "a repeat command focuses, it never duplicates"
        );
        assert_eq!(g.manual_detail.borrow().book.ids(), vec![f.ids[0]]);
        f.select(&[f.ids[1]]);
        ui.invoke_menu_command("show-details".into());
        assert_eq!(g.manual_detail.borrow().book.len(), 2);
        assert!(g.detail.borrow().book.open_slots().is_empty());

        // The task leaves the list: the slot survives, refresh must not panic,
        // and the shared model builder renders the gone state in both languages.
        f.engine.remove(f.ids[1], false).unwrap();
        f.settle();
        assert!(!f.states().iter().any(|(id, _)| *id == f.ids[1]));
        assert!(g.manual_detail.borrow().book.is_open(f.ids[1]));
        {
            let session = g.manual_detail.borrow();
            let slot = session.book.slot(f.ids[1]).unwrap();
            let identity = crate::detail_assoc::DetailIdentity {
                filename: &slot.filename,
                url: &slot.url,
                action_error: &slot.action_error,
            };
            let en = crate::detail_assoc::manual_view_model(f.ids[1], &identity, None, "", false);
            assert_eq!(en.status.as_str(), "Task no longer in list");
            let vi = crate::detail_assoc::manual_view_model(f.ids[1], &identity, None, "", true);
            assert_eq!(
                vi.status.as_str(),
                crate::i18n::vi("Task no longer in list")
            );
        }
        f.select(&[f.ids[1]]);
        assert!(
            !ui.get_menu_state().show_details,
            "a vanished id cannot reopen"
        );

        // Navigation aliases land on the existing views, inventing no surface.
        // A5: add-url opens the quick-add dialog instead of switching views.
        ui.invoke_menu_command("add-url".into());
        assert!(g.quick_add.borrow().is_open());
        assert_eq!(ui.get_view(), 0);
        crate::quick_add::close(g, true);
        assert!(!g.quick_add.borrow().is_open());
        ui.invoke_menu_command("categories".into());
        assert_eq!(ui.get_view(), 2);
        ui.invoke_menu_command("about".into());
        assert_eq!(ui.get_view(), 3);
        ui.invoke_menu_command("columns".into());
        assert_eq!(ui.get_view(), 0);

        // Find opens the search field in the caption strip from any page.
        ui.set_view(3);
        let token = ui.get_filter_focus_token();
        ui.invoke_menu_command("find".into());
        assert_eq!(ui.get_view(), 0);
        assert_eq!(ui.get_filter_focus_token(), token + 1);

        // Already on the list.
        ui.set_view(0);
        let token = ui.get_filter_focus_token();
        ui.invoke_menu_command("find".into());
        assert_eq!(ui.get_filter_focus_token(), token + 1);

        // The keyboard alias is the same Rust path, driven by real key events.
        ui.set_view(3);
        let token = ui.get_filter_focus_token();
        f.render("a1-find-from-about", (1040, 640));
        f.ctrl_f();
        assert_eq!(ui.get_view(), 0, "Ctrl-F must reach the shell capture");
        assert_eq!(ui.get_filter_focus_token(), token + 1);

        // Pause all / Resume all through the menu equal the tray/bulk path, and
        // the painted enablement flips with the same predicate.
        f.select(&[]);
        let start = f.states();
        ui.invoke_menu_command("pause-all".into());
        f.settle();
        let via_menu = f.states();
        assert_ne!(via_menu, start);
        assert!(via_menu.iter().all(|(_, s)| *s == usagi::TaskState::Paused));
        assert!(!ui.get_menu_state().pause_all);
        assert!(ui.get_menu_state().resume_all);
        // Pause lands on a fixed state, so it compares exactly. Resume restarts
        // real probes, whose transient state (Probing, then Queued or Failed)
        // is not pinnable; the stable claim is which ids left Paused.
        let resumed = |v: &[(u64, usagi::TaskState)]| -> Vec<u64> {
            v.iter()
                .filter(|(_, s)| *s != usagi::TaskState::Paused)
                .map(|(id, _)| *id)
                .collect()
        };
        let every: Vec<u64> = via_menu.iter().map(|(id, _)| *id).collect();
        assert!(resumed(&via_menu).is_empty());
        all_act(g, false);
        f.settle();
        let via_shared = f.states();
        assert_ne!(via_shared, via_menu);
        assert_eq!(resumed(&via_shared), every);
        assert!(ui.get_menu_state().pause_all);
        assert!(!ui.get_menu_state().resume_all);
        all_act(g, true);
        f.settle();
        assert_eq!(
            f.states(),
            via_menu,
            "menu Pause all and the tray/bulk path agree"
        );
        ui.invoke_menu_command("resume-all".into());
        f.settle();
        assert_eq!(
            resumed(&f.states()),
            resumed(&via_shared),
            "menu Resume all and the tray/bulk path agree"
        );
    }

    #[test]
    fn popup_rows_include_completed_and_failed_but_not_canceled() {
        // Seam regression for the 2026-12-08 17:44 widening ruling:
        // active_task_rows is the filter that kept completed/failed
        // rows out of the popup, which made the bar's Open File and
        // Retry controls decorative. Red on the pre-widening filter,
        // green after.
        let f = fixture();
        let g = &f.g;
        let row = |id: f32, state: &str| TaskRow {
            id,
            state: state.into(),
            ..TaskRow::default()
        };
        g.tasks.set_vec(vec![
            row(1.0, "downloading"),
            row(2.0, "completed"),
            row(3.0, "failed"),
            row(4.0, "canceled"),
        ]);
        let ids: Vec<f32> = active_task_rows(g).iter().map(|r| r.id).collect();
        assert_eq!(ids, vec![1.0, 2.0, 3.0]);
    }

    #[test]
    fn tray_popover_gear_opens_settings_and_open_main_lands_on_downloads() {
        let f = fixture();
        let g = &f.g;
        let ui = &f.ui;

        open_popup(g);
        assert!(*g.popup_open.borrow());
        {
            let borrowed = g.popup.borrow();
            let pop = borrowed.as_ref().unwrap();
            assert_eq!(pop.get_settings_label(), "Settings");
            ui.set_language_index(1);
            refresh_popup(g);
            // Hermetic form: the expectation comes from the terminology
            // catalog itself, never a frozen translation literal - the
            // test pins the routing (refresh_popup consults the catalog
            // for the current language), not one language's wording.
            // The catalog pins Settings to Settings (standard R9:
            // Settings is never "Cài đặt").
            assert_eq!(pop.get_settings_label(), crate::i18n::vi("Settings"));
            ui.set_language_index(0);

            // The gear fires open-settings, not open-main: the window shows
            // on the Settings view and the popover closes.
            ui.set_view(3);
            pop.invoke_open_settings();
        }
        assert!(!*g.popup_open.borrow());
        assert_eq!(ui.get_view(), 2);
        assert!(ui.window().is_visible());

        // "Mở UDM" lands on the downloads view even when the gear last left
        // the window on Settings, and closes the popover too.
        open_popup(g);
        assert!(*g.popup_open.borrow());
        {
            let borrowed = g.popup.borrow();
            borrowed.as_ref().unwrap().invoke_open_main();
        }
        assert!(!*g.popup_open.borrow());
        assert_eq!(ui.get_view(), 0);
        assert!(ui.window().is_visible());
    }

    #[test]
    fn tray_popover_update_button_follows_the_session_updater_facts() {
        use std::sync::atomic::Ordering;
        let f = fixture();
        let g = &f.g;
        open_popup(g);
        let borrowed = g.popup.borrow();
        let pop = borrowed.as_ref().unwrap();

        // Idle: the check label, enabled.
        assert_eq!(pop.get_update_label(), "Update");
        assert!(pop.get_update_enabled());

        // A held offer shortens to the action word and lights the pill;
        // the version moves to the kit Badge text.
        *g.update_offered.lock().unwrap() = Some("0.6.0".into());
        refresh_popup(g);
        assert_eq!(pop.get_update_label(), "Update");
        assert_eq!(pop.get_update_version(), "0.6.0");
        assert!(pop.get_update_available());
        assert!(pop.get_update_enabled());

        // A check in flight disables the button with the checking label,
        // even while an offer is held.
        g.update_check_running.store(true, Ordering::SeqCst);
        refresh_popup(g);
        assert_eq!(pop.get_update_label(), "Checking...");
        assert!(pop.get_update_checking());
        assert!(!pop.get_update_enabled());
        g.update_check_running.store(false, Ordering::SeqCst);

        // A failed manual check shows the short error label, enabled so a
        // click retries the check.
        *g.update_offered.lock().unwrap() = None;
        g.update_check_failed.store(true, Ordering::SeqCst);
        refresh_popup(g);
        assert_eq!(pop.get_update_label(), "Check failed");
        assert!(pop.get_update_enabled());

        // Vietnamese labels follow the language index.
        f.ui.set_language_index(1);
        refresh_popup(g);
        assert_eq!(pop.get_update_label(), "Kiểm tra lỗi");
        f.ui.set_language_index(0);

        // The click reaches the updater entry points: the fixture has no
        // install layout, so the check path toasts the layout error and
        // starts no worker.
        pop.invoke_update_clicked();
        assert_eq!(f.ui.get_toast(), "cannot locate the install directory");
        assert!(!g.update_check_running.load(Ordering::SeqCst));
        assert!(!g.update_apply_running.load(Ordering::SeqCst));
    }

    #[test]
    fn browser_status_poll_preserves_the_extension_id_draft() {
        let f = fixture();
        f.ui.set_view(2);
        f.ui.set_set_chrome_extension_id("hemfeeakmjofmpkbjfpdimmabgjohncm".into());
        *f.g.browser_refresh_at.borrow_mut() = Instant::now() - Duration::from_secs(3);
        poll_browser_rows(&f.g);
        assert_eq!(
            f.ui.get_set_chrome_extension_id(),
            "hemfeeakmjofmpkbjfpdimmabgjohncm"
        );
    }

    #[test]

    fn popup_update_action_pins_check_versus_apply() {
        assert_eq!(popup_update_action(false), PopupUpdateAction::Check);
        assert_eq!(popup_update_action(true), PopupUpdateAction::Apply);
    }

    #[test]
    fn tray_right_click_toggles_the_popover_both_directions_and_hide_closes_it() {
        // Unit 2 AC5 at the seam (Cino 22:23): the same handler the tray
        // RIGHT-click event drives. Left click maps to TrayAction::Show
        // (see tray::button_releases_map_to_show_and_popup_with_exact_anchor)
        // and never reaches this handler.
        let f = fixture();
        let g = &f.g;
        let anchor = crate::tray::ClickAnchor {
            point: (100, 100),
            icon: (80, 80, 120, 120),
        };
        assert!(!*g.popup_open.borrow());
        tray_click_popup(g, anchor);
        assert!(*g.popup_open.borrow(), "first right click opens");
        tray_click_popup(g, anchor);
        assert!(!*g.popup_open.borrow(), "second right click closes");
        tray_click_popup(g, anchor);
        assert!(*g.popup_open.borrow(), "third right click reopens");
        {
            let borrowed = g.popup.borrow();
            borrowed.as_ref().unwrap().invoke_close_popup();
        }
        assert!(!*g.popup_open.borrow(), "Esc closes immediately");
    }

    #[test]
    fn firefox_row_flips_outdated_until_the_new_extension_reports() {
        let f = fixture();
        let g = &f.g;

        // The fixture installs only the menu/find wirings; drive the real
        // Slint callback through the same handler setup() uses.
        let gc = g.clone();
        f.ui.on_set_firefox_update_clicked(move || open_firefox_extension_update(&gc));

        // The update action opens the Firefox Add-ons listing (signed
        // store build), never the bundled zip as a temporary add-on.
        f.ui.invoke_set_firefox_update_clicked();
        assert_eq!(
            f.ui.get_toast(),
            "Firefox Add-ons opened - install or update the extension there"
        );

        // Stage a bundled Firefox manifest in the fake install tree.
        let exe_dir = g.paths.exe_dir.clone().expect("fixture exe_dir");
        let ff = exe_dir.join("extension").join("firefox");
        std::fs::create_dir_all(&ff).unwrap();
        std::fs::write(ff.join("manifest.json"), r#"{"version":"0.6.0"}"#).unwrap();

        let caller = format!("firefox:{}", crate::browser::FIREFOX_EXTENSION_ID);
        let coordinator = Arc::new(
            usagi::integration::Coordinator::open(
                Box::new(usagi::integration::MemoryStore::new()),
                Arc::new(usagi::integration::EngineAdapter::new(f.engine.clone())),
                Arc::new(usagi::integration::SystemClock),
                usagi::integration::CoordinatorConfig {
                    lease: Duration::from_secs(60),
                    allowed_callers: vec![caller.clone()],
                    require_decision: false,
                },
            )
            .unwrap(),
        );
        *g.integration.borrow_mut() = Some(coordinator.clone());

        // No report and no journal row: unknown, not outdated.
        refresh_browser_rows(g);
        assert!(!f.ui.get_set_firefox_outdated());

        // A reported older version flips the row to the update action.
        coordinator.note_ext_version(&caller, "0.5.1");
        refresh_browser_rows(g);
        assert!(f.ui.get_set_firefox_outdated());

        // The new extension reports the bundled version: row flips current.
        coordinator.note_ext_version(&caller, "0.6.0");
        refresh_browser_rows(g);
        assert!(!f.ui.get_set_firefox_outdated());
    }

    #[test]
    fn settings_list_selection_and_completed_actions_render() {
        use slint::Model;
        let f = fixture();
        wire_selection_callbacks(&f.ui, &f.g);
        f.select(&f.ids);
        assert_eq!(f.ui.get_selected_count(), f.ids.len() as i32);
        let rows = f.ui.get_tasks();
        let mut row = rows.row_data(0).unwrap();
        row.can_open_file = true;
        row.can_resume = false;
        row.can_pause = false;
        row.can_cancel = false;
        row.can_remove = true;
        row.state_label = "Completed".into();
        rows.set_row_data(0, row);
        f.render("070-min-light", MIN);
        let selected = f.render("070-selected", (1440, 800));
        f.ui.set_theme_pref(0);
        f.ui.set_theme_index(0);
        f.ui.invoke_apply_native_theme();
        f.render("070-min-dark", MIN);
        assert_ne!(selected, f.render("070-selected-dark", (1440, 800)));
        f.ui.set_theme_pref(1);
        f.ui.set_theme_index(1);
        f.ui.invoke_apply_native_theme();
        assert!(selected.iter().any(|p| p != &selected[0]));
        f.ui.invoke_clear_selection();
        assert_eq!(f.ui.get_selected_count(), 0);
        assert_ne!(selected, f.render("070-cleared", (1440, 800)));
    }

    /// Browser page at its top, the hint banner off: the notes
    /// Instruction button sits right of the page header (y 122) and the
    /// Chromium and Gecko Instruction buttons end 8px before each row's
    /// switch (rows at y 236 and 292), so x 888 is inside both whatever
    /// the label's language.
    fn open_browser_settings_top(f: &Fixture) {
        f.ui.set_view(2);
        f.ui.set_settings_page(4);
        f.ui.set_set_browser_hint_visible(false);
        f.window.set_size(slint::PhysicalSize::new(1040, 640));
        slint::platform::update_timers_and_animations();
    }

    fn scroll_settings_to_bottom(f: &Fixture) {
        f.ui.set_view(2);
        f.ui.set_settings_page(4);
        f.window.set_size(slint::PhysicalSize::new(1040, 640));
        for _ in 0..20 {
            f.window.dispatch_event(WindowEvent::PointerScrolled {
                position: slint::LogicalPosition::new(500.0, 300.0),
                delta_x: 0.0,
                delta_y: -600.0,
            });
        }
        slint::platform::update_timers_and_animations();
    }

    fn key_press(f: &Fixture, text: slint::SharedString) {
        f.window
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        f.window.dispatch_event(WindowEvent::KeyReleased { text });
        slint::platform::update_timers_and_animations();
    }

    fn escape(f: &Fixture) {
        key_press(f, Key::Escape.into());
    }

    fn space(f: &Fixture) {
        key_press(f, " ".into());
    }

    #[test]
    fn fb3_instruction_buttons_open_matching_dialogs() {
        let f = fixture();
        open_browser_settings_top(&f);
        let _ = f.render("fb3-settings-browser-top", (1040, 640));
        assert_eq!(f.ui.get_set_guide_open(), 0);

        // Connected browsers card: Chromium's Instruction button sits left
        // of its switch, Gecko's in the row below.
        f.click(888.0, 210.0);
        assert_eq!(
            f.ui.get_set_guide_open(),
            1,
            "Chromium Instruction must open guide 1"
        );
        test_platform::settle_animations();
        escape(&f);
        assert_eq!(
            f.ui.get_set_guide_open(),
            0,
            "Esc must close the Chromium guide"
        );

        f.click(852.0, 264.0);
        assert_eq!(
            f.ui.get_set_guide_open(),
            2,
            "Gecko Instruction must open guide 2"
        );
        test_platform::settle_animations();
        escape(&f);
        assert_eq!(
            f.ui.get_set_guide_open(),
            0,
            "Esc must close the Gecko guide"
        );

        // The notes Instruction button sits right of the page header.
        f.click(918.0, 91.0);
        assert_eq!(
            f.ui.get_set_guide_open(),
            3,
            "section Instruction must open notes"
        );
        test_platform::settle_animations();
        escape(&f);
        assert_eq!(
            f.ui.get_set_guide_open(),
            0,
            "Esc must close the notes dialog"
        );
    }

    #[test]
    fn fb3_close_and_x_buttons_close_dialogs() {
        let f = fixture();
        f.ui.set_view(2);
        f.ui.set_set_guide_open(1);
        let _ = f.render("fb3-close-button-layout", (1040, 640));
        f.click(835.0, 464.0);
        assert_eq!(
            f.ui.get_set_guide_open(),
            0,
            "primary Close must close the dialog"
        );

        f.ui.set_set_guide_open(2);
        let _ = f.render("fb3-x-button-layout", (1040, 640));
        f.click(850.0, 216.0);
        assert_eq!(
            f.ui.get_set_guide_open(),
            0,
            "header X must close the dialog"
        );
    }

    #[test]
    fn replace_link_dialog_validates_then_hands_the_link_to_the_engine() {
        let f = fixture();
        let g = f.g.clone();
        f.ui.on_relink_accept(move || accept_replace_link(&g));
        let before = f.render("relink-closed", (1040, 640));
        open_replace_link(&f.g, f.ids[0]);
        f.ui.set_relink_url("".into());
        assert!(f.ui.get_relink_open());
        assert_eq!(f.ui.get_relink_filename(), "alpha.bin");
        f.ui.set_language_index(1);
        let open = f.render("relink-open-vi", (1040, 640));
        assert!(before != open);
        f.ui.set_language_index(0);

        f.ui.set_relink_url("ftp://127.0.0.1/a".into());
        f.ui.invoke_relink_accept();
        assert!(f.ui.get_relink_open(), "a bad link keeps the dialog open");
        assert_eq!(f.ui.get_relink_error(), "Enter an HTTP or HTTPS link");
        let _ = f.render("relink-error", (1040, 640));

        // Enter from the focused field accepts, and the dialog goes away.
        f.ui.set_relink_url(" http://127.0.0.1:9/fresh.bin ".into());
        key_press(&f, Key::Return.into());
        assert!(!f.ui.get_relink_open());
        assert_eq!(f.engine.task(f.ids[0]).unwrap().url, "http://127.0.0.1:9/fresh.bin");

        open_replace_link(&f.g, f.ids[1]);
        let _ = f.render("relink-reopened", (1040, 640));
        escape(&f);
        assert!(!f.ui.get_relink_open(), "Esc cancels");
        assert_eq!(f.engine.task(f.ids[1]).unwrap().url, "http://127.0.0.1:9/beta.bin");
    }

    #[test]
    fn fb3_tab_stays_in_dialog_and_focus_returns_to_opener() {
        let f = fixture();
        f.ui.set_view(2);
        f.ui.set_set_guide_open(1);
        let _ = f.render("fb3-focus-layout", (1040, 640));
        key_press(&f, Key::Tab.into());
        space(&f);
        assert_eq!(
            f.ui.get_set_guide_open(),
            0,
            "Tab then Space must activate the dialog's X rather than escaping to Settings"
        );

        open_browser_settings_top(&f);
        // Same Chromium Instruction position as above.
        f.click(888.0, 210.0);
        assert_eq!(f.ui.get_set_guide_open(), 1);
        test_platform::settle_animations();
        escape(&f);
        assert_eq!(f.ui.get_set_guide_open(), 0);
        space(&f);
        assert_eq!(
            f.ui.get_set_guide_open(),
            1,
            "Space after Esc must reactivate the Chromium Instruction button, proving focus returned to the opener"
        );
    }

    #[test]
    fn fb3_closing_guide_on_another_page_keeps_that_page_still() {
        // Open the Chromium guide from the Browser page, move to General
        // while it is open, then close it. Focus must not chase the hidden
        // Instruction button: that scrolled General down about 147px.
        let f = fixture();
        open_browser_settings_top(&f);
        let _ = f.render("fb3-guide-other-page-browser", (1040, 640));
        f.click(888.0, 210.0);
        assert_eq!(f.ui.get_set_guide_open(), 1);
        test_platform::settle_animations();
        f.ui.set_settings_page(0);
        slint::platform::update_timers_and_animations();
        escape(&f);
        assert_eq!(f.ui.get_set_guide_open(), 0, "Esc must close the guide");
        let after = f.render("fb3-guide-other-page-after", (1040, 640));

        let g = fixture();
        g.ui.set_view(2);
        g.ui.set_settings_page(0);
        let still = g.render("fb3-guide-other-page-still", (1040, 640));
        // Compare between the tabs and the status bar only: the two fixtures'
        // idle engines can report gamma.bin as active or queued at render
        // time, and those counts are not what this test is about.
        let page = 1040 * 44..1040 * 600;
        assert!(
            after[page.clone()] == still[page],
            "closing the guide must leave the General page unscrolled"
        );
    }

    #[test]
    fn fb3_dialog_bodies_are_distinct_when_open() {
        let f = fixture();
        f.ui.set_view(2);
        let one = {
            f.ui.set_set_guide_open(1);
            f.render("fb3-dialog-chromium", (1040, 640))
        };
        let two = {
            f.ui.set_set_guide_open(2);
            f.render("fb3-dialog-gecko", (1040, 640))
        };
        let three = {
            f.ui.set_set_guide_open(3);
            f.render("fb3-dialog-notes", (1040, 640))
        };
        assert!(one != two, "Chromium and Gecko guide bodies must differ");
        assert!(one != three, "Chromium guide and notes bodies must differ");
        assert!(two != three, "Gecko guide and notes bodies must differ");
    }

    #[test]
    fn fb3_settings_surface_source_keeps_guides_behind_dialogs() {
        let source = include_str!("../ui/views/settings.slint");
        assert!(!source.contains("chrome-guide-visible"));
        assert!(!source.contains("firefox-guide-visible"));
        let settings_start = source
            .find("export component SettingsView")
            .expect("SettingsView component");
        let overlay = source
            .find("guide-dialog := IntegrationGuideDialog")
            .expect("guide dialog overlay");
        let surface = &source[settings_start..overlay];
        for inline in [
            "Chromium guide: the extension ships",
            "Gecko guide: the extension ships",
            "After a successful register the connection starts",
            "Settings save on their own a moment after",
        ] {
            assert!(
                !surface.contains(inline),
                "guide/notes text must not remain on the always-visible settings surface: {inline}"
            );
        }
        for required in [
            "I18n.tr(\"Chromium guide\")",
            "I18n.tr(\"Gecko guide\")",
            "I18n.tr(\"Browser integration notes\")",
            "root.guide-open == 1 ? I18n.tr(\"Chromium guide: the extension ships",
            "root.guide-open == 2 ? I18n.tr(\"Gecko guide: install the extension from Firefox Add-ons",
            "I18n.tr(\"After a successful register the connection starts",
            "I18n.tr(\"Settings save on their own a moment after",
            "key-pressed(event) =>",
            "if (event.text == Key.Escape)",
            "if (event.text == Key.Tab || event.text == Key.Backtab)",
            "chromium-instruction.take-focus();",
            "gecko-instruction.take-focus();",
            "notes-instruction.take-focus();",
            "wrap: word-wrap;",
        ] {
            assert!(
                source.contains(required),
                "missing dialog contract snippet: {required}"
            );
        }
    }

    #[test]
    fn settings_070_buttons_wired_to_pack_icons() {
        let source = include_str!("../ui/views/settings.slint");
        assert!(
            source.contains("icon: Glyphs.update;"),
            "Check for Updates must carry the 0.4.8 pack icon"
        );
        assert!(
            source.contains("icon: Glyphs.target;"),
            "Open Drop Target must carry the 0.4.8 pack icon"
        );
        assert_eq!(
            source.matches("icon: Glyphs.log;").count(),
            3,
            "all three Instruction buttons carry the 0.4.8 pack icon"
        );
        for label in ["Check for Updates", "Open Drop Target", "Instruction"] {
            assert!(
                source.contains(&format!("I18n.tr(\"{label}\")")),
                "buttons keep their labels: {label}"
            );
        }
    }

    #[test]
    fn capture_settings_toggles_persist_immediately_and_rewrite_host_settings() {
        let f = fixture();
        let gc = f.g.clone();
        f.ui.on_set_capture_toggled(move |which, enabled| {
            set_capture_toggle(&gc, which.as_str(), enabled)
        });
        push_settings_to_ui(&f.ui, &f.engine.settings(), None);

        f.ui.invoke_set_capture_toggled("capture".into(), false);
        assert!(!f.engine.settings().capture.enabled);
        f.ui.invoke_set_capture_toggled("send-context".into(), false);
        assert!(!f.engine.settings().capture.send_context);
        f.ui.invoke_set_capture_toggled("auto-start".into(), false);
        assert!(!f.engine.settings().capture.browser_may_start_udm);
        f.ui.invoke_set_capture_toggled("ask".into(), false);
        assert!(!f.engine.settings().capture.ask);

        let host_path = usagi::integration::data_dir(f.engine.paths()).join("capture-host.json");
        let host = std::fs::read_to_string(&host_path).unwrap();
        assert!(host.contains("\"browser_may_start_udm\":false"), "{host}");
        f.ui.invoke_set_capture_toggled("auto-start".into(), true);
        let host = std::fs::read_to_string(&host_path).unwrap();
        assert!(host.contains("\"browser_may_start_udm\":true"), "{host}");
        // Ask is presentation-only: never host-visible, never in the file.
        assert!(!host.contains("ask"), "{host}");

        // The ask arm round-trips: an external settings write re-mirrors
        // it into the control through `push_settings_to_ui`.
        let mut settings = f.engine.settings();
        settings.capture.ask = true;
        f.engine.save_settings(settings).unwrap();
        push_settings_to_ui(&f.ui, &f.engine.settings(), None);
        assert!(f.ui.get_set_capture_ask());
    }

    #[test]
    fn settings_action_frames_in_both_themes() {
        let f = fixture();
        f.ui.set_view(2);
        let size = (1120, 2600);
        let light = f.render("070-settings-light", size);
        f.ui.set_theme_pref(0);
        f.ui.set_theme_index(0);
        f.ui.invoke_apply_native_theme();
        assert_ne!(light, f.render("070-settings-dark", size));
    }

    #[test]
    fn a31_capture_settings_switches_render_light_and_dark() {
        let f = fixture();
        scroll_settings_to_bottom(&f);
        f.ui.set_theme_pref(1);
        f.ui.set_theme_index(1);
        f.ui.invoke_apply_native_theme();
        let light = f.render("capture-settings-bottom-light", (1040, 640));
        let capture = f.g.engine.settings().capture;
        assert!(capture.enabled);
        assert!(capture.send_context);
        assert!(capture.browser_may_start_udm);

        f.ui.set_theme_pref(0);
        f.ui.set_theme_index(0);
        f.ui.invoke_apply_native_theme();
        let dark = f.render("capture-settings-bottom-dark", (1040, 640));
        assert_ne!(
            light, dark,
            "capture settings must repaint for the dark theme"
        );

        // A31 evidence is language-specific too: the Vietnamese labels are
        // longer and must render in both themes, not just exist in the catalog.
        f.ui.set_language_index(1);
        f.ui.invoke_apply_native_theme();
        let dark_vi = f.render("capture-settings-bottom-vi-dark", (1040, 640));
        f.ui.set_theme_pref(1);
        f.ui.set_theme_index(1);
        f.ui.invoke_apply_native_theme();
        let light_vi = f.render("capture-settings-bottom-vi-light", (1040, 640));
        assert_ne!(
            dark_vi, light_vi,
            "Vietnamese capture settings must repaint by theme"
        );
        assert_ne!(
            dark, dark_vi,
            "Vietnamese labels must change the dark render"
        );
        assert_ne!(light, light_vi, "Vietnamese labels must change the render");
        assert!(!crate::i18n::vi("Capture downloads in the browser").is_empty());
        assert!(!crate::i18n::vi("Send cookies and sign-in headers to UDM").is_empty());
        assert!(!crate::i18n::vi("Let the browser start UDM minimized").is_empty());
        assert!(!crate::i18n::vi("Ask before capturing downloads").is_empty());
    }

    #[test]
    fn fb3_vietnamese_instruction_labels_translate_and_render() {
        assert_eq!(crate::i18n::vi("Instruction"), "Hướng dẫn");
        assert_eq!(crate::i18n::vi("Chromium guide"), "Hướng dẫn Chromium");
        assert_eq!(crate::i18n::vi("Gecko guide"), "Hướng dẫn Gecko");
        assert_eq!(
            crate::i18n::vi("Browser integration notes"),
            "Ghi chú tích hợp trình duyệt"
        );

        let f = fixture();
        scroll_settings_to_bottom(&f);
        let en = f.render("fb3-settings-bottom-en", (1040, 640));
        f.ui.set_language_index(1);
        f.ui.invoke_apply_native_theme();
        let vi = f.render("fb3-settings-bottom-vi", (1040, 640));
        assert!(
            en != vi,
            "Vietnamese Settings must re-render the Instruction labels"
        );
    }
}

/// The automatic-check due rule and window clock, as pure logic. These run
/// on every platform (no GUI, no tray, no network): the scheduler's whole
/// decision is `update_check_due` plus the three clock-rewrite events.
#[cfg(test)]
mod update_schedule_tests {
    use super::*;

    const SIX_H: Duration = Duration::from_secs(6 * 60 * 60);
    const ONE_H: Duration = Duration::from_secs(60 * 60);
    const ONE_S: Duration = Duration::from_secs(1);

    #[test]
    fn off_is_never_due() {
        let t0 = Instant::now();
        // Even with the startup flag owed and a long window elapsed, OFF is
        // never due.
        assert!(!update_check_due(t0, t0, SIX_H, true, false, false));
        assert!(!update_check_due(t0 + SIX_H * 2, t0, SIX_H, true, false, false));
        assert!(!update_check_due(t0 + SIX_H * 2, t0, SIX_H, false, false, false));
        // Arming while OFF never owes a startup check.
        let mut s = UpdateSchedule::new(t0);
        s.observe(t0, false);
        assert!(!s.startup_pending);
        assert!(!s.due(t0 + SIX_H * 2, false, false));
    }

    #[test]
    fn on_at_launch_due_exactly_once_at_ready() {
        let t0 = Instant::now();
        let mut s = UpdateSchedule::new(t0);
        // The first ready evaluation with checks ON owes the startup check.
        s.observe(t0, true);
        assert!(s.startup_pending);
        assert!(s.due(t0, false, true));
        // The start consumes the flag and rewrites the clock.
        s.note_check_start(t0);
        assert!(!s.startup_pending);
        assert!(!s.due(t0, false, true));
        // No second startup firing inside the window.
        assert!(!s.due(t0 + ONE_H, false, true));
        assert!(!s.due(t0 + SIX_H - ONE_S, false, true));
    }

    #[test]
    fn enable_after_off_launch_not_due_until_enable_plus_six_hours() {
        let t0 = Instant::now();
        let mut s = UpdateSchedule::new(t0);
        s.observe(t0, false); // launch OFF
        assert!(!s.startup_pending);
        let t1 = t0 + ONE_H; // enable an hour later
        s.observe(t1, true); // OFF->ON flip rewrites the clock to t1
        assert!(!s.startup_pending); // enabling never fires a check by itself
        assert!(!s.due(t1, false, true));
        assert!(!s.due(t1 + SIX_H - ONE_S, false, true));
        assert!(s.due(t1 + SIX_H, false, true));
    }

    #[test]
    fn a_failed_check_is_tried_again_soon() {
        let mut now = Instant::now();
        let mut s = UpdateSchedule::new(now);
        s.observe(now, true);
        for minutes in [1, 5, 30, 6 * 60, 6 * 60] {
            s.note_check_start(now);
            s.note_check_end(true);
            let wait = Duration::from_secs(minutes * 60);
            assert!(!s.due(now + wait - ONE_S, false, true), "{minutes}");
            now += wait;
            assert!(s.due(now, false, true), "{minutes}");
        }
        s.note_check_start(now);
        s.note_check_end(false);
        assert!(!s.due(now + SIX_H - ONE_S, false, true));
        s.note_check_end(true);
        assert!(s.due(now + Duration::from_secs(60), false, true));
    }

    #[test]
    fn manual_start_resets_clock_and_clears_startup_pending() {
        let t0 = Instant::now();
        let mut s = UpdateSchedule::new(t0);
        s.observe(t0, true);
        assert!(s.startup_pending);
        // A manual start before the startup tick consumes the flag and
        // resets the window clock to the start instant.
        let tm = t0 + Duration::from_secs(120);
        s.note_check_start(tm);
        assert!(!s.startup_pending);
        assert_eq!(s.clock_base, tm);
        assert!(!s.due(tm + SIX_H - ONE_S, false, true));
        assert!(s.due(tm + SIX_H, false, true));
    }

    #[test]
    fn manual_check_clears_a_below_floor_offer() {
        assert_eq!(
            offer_after_manual(CheckKind::NoAcceptableUpdate, None),
            None
        );
        assert_eq!(
            offer_after_manual(CheckKind::Available, Some("0.3.4".into())),
            Some("0.3.4".into())
        );
        assert_eq!(offer_after_manual(CheckKind::Failed, None), None);
    }

    #[test]
    fn automatic_check_clears_a_stale_offer_without_an_error_notice() {
        assert_eq!(
            automatic_offer(CheckKind::NoAcceptableUpdate, None),
            AutomaticOffer::Clear
        );
        assert_eq!(
            automatic_offer(CheckKind::AlreadyCurrent, Some("0.3.2".into())),
            AutomaticOffer::Clear
        );
        assert_eq!(
            automatic_offer(CheckKind::Available, Some("0.3.4".into())),
            AutomaticOffer::Set(Some("0.3.4".into()))
        );
        assert_eq!(
            automatic_offer(CheckKind::Failed, None),
            AutomaticOffer::Leave
        );
        // Clear does not carry notice text. The automatic completion
        // sets the result string only for AutomaticOffer::Set.
        assert!(matches!(
            automatic_offer(CheckKind::NoAcceptableUpdate, None),
            AutomaticOffer::Clear
        ));
    }

    #[test]
    fn running_is_never_due() {
        let t0 = Instant::now();
        assert!(!update_check_due(t0, t0, SIX_H, true, true, true));
        assert!(!update_check_due(t0 + SIX_H * 2, t0, SIX_H, true, true, true));
        assert!(!update_check_due(t0 + SIX_H * 2, t0, SIX_H, false, true, true));
    }

    #[test]
    fn at_or_over_six_hours_since_clock_base_is_due() {
        let t0 = Instant::now();
        assert!(!update_check_due(
            t0 + SIX_H - ONE_S,
            t0,
            SIX_H,
            false,
            false,
            true
        ));
        assert!(update_check_due(t0 + SIX_H, t0, SIX_H, false, false, true));
        assert!(update_check_due(t0 + SIX_H + ONE_S, t0, SIX_H, false, false, true));
    }

    /// Rev.3 trace (i): start OFF at T0, flip ON at T1 at least 6h after T0.
    /// The flip rewrites the clock, so it is NOT due at T1 and due at T1+6h.
    #[test]
    fn rev3_trace_i_off_then_on_after_six_hours() {
        let t0 = Instant::now();
        let mut s = UpdateSchedule::new(t0);
        s.observe(t0, false);
        let t1 = t0 + SIX_H + ONE_H;
        s.observe(t1, true);
        assert!(!s.due(t1, false, true), "not due at the enable instant");
        assert!(
            s.due(t1 + SIX_H, false, true),
            "due a full window after enable"
        );
    }

    /// Rev.3 trace (ii): start OFF at T0, flip ON at T1 under 6h after T0.
    /// Due at T1+6h, NOT at T0+6h: the older window must not resurrect.
    #[test]
    fn rev3_trace_ii_off_then_on_before_six_hours() {
        let t0 = Instant::now();
        let mut s = UpdateSchedule::new(t0);
        s.observe(t0, false);
        let t1 = t0 + ONE_H;
        s.observe(t1, true);
        assert!(
            !s.due(t0 + SIX_H, false, true),
            "the old T0 window must not resurrect"
        );
        assert!(
            s.due(t1 + SIX_H, false, true),
            "due a full window after enable"
        );
    }
}

/// Sidebar category axis, Finished / Unfinished, one-pass counts, and
/// expired-integration notice placement. Pure: no window and no engine.
#[cfg(test)]
mod category_view_tests {
    use std::collections::BTreeSet;

    use usagi::category::default_categories;
    use usagi::integration::DiscoveryEntry;
    use usagi::store::records::TaskState;

    use super::{day_label, local_day};
    use super::{
        badge_text, category_bucket, category_item_label, collect_expired_notices, notice_row,
        notice_row_key, notices_in_view, parse_key, parse_notice_row_key, pass_task_list,
        status_matches, CategoryCache, CategoryRule, ExpiredNotice, ViewTask,
        EXPIRED_INTEGRATION_TEXT, LIBRARY_ACTIVE, LIBRARY_ALL, LIBRARY_FAILED, LIBRARY_FINISHED,
        LIBRARY_NOW, LIBRARY_UNFINISHED,
    };

    fn view<'a>(filename: &'a str, url: &'a str, state: TaskState) -> ViewTask<'a> {
        ViewTask {
            filename,
            url,
            state,
            today: false,
        }
    }

    fn rule(id: &str, folder: &str, suffixes: &[&str]) -> CategoryRule {
        CategoryRule {
            id: id.to_string(),
            folder: folder.to_string(),
            suffixes: suffixes
                .iter()
                .map(|suffix| (*suffix).to_string())
                .collect(),
        }
    }

    fn mixed() -> Vec<ViewTask<'static>> {
        vec![
            view("report.pdf", "https://ex/report.pdf", TaskState::Completed),
            view("song.mp3", "https://ex/song.mp3", TaskState::Failed),
            view("song.mp3", "https://ex/other", TaskState::Downloading),
            view("clip.mp4", "https://ex/clip.mp4", TaskState::Paused),
            view("", "https://ex/unknown", TaskState::Queued),
            view("notes.txt", "https://ex/notes.txt", TaskState::Canceled),
        ]
    }

    fn visible_names(tasks: &[ViewTask<'_>], indexes: &[usize]) -> Vec<String> {
        indexes
            .iter()
            .map(|&index| format!("{}|{}", tasks[index].filename, tasks[index].url))
            .collect()
    }

    fn discovery(caller: &str, tx: &str, expired: bool) -> DiscoveryEntry {
        DiscoveryEntry {
            caller: caller.to_string(),
            tx: tx.to_string(),
            intent: None,
            created_at_ms: 10,
            expires_at_ms: Some(20),
            expired,
            context_expected: false,
        }
    }

    /// The same gate refresh uses: notices are listed only in All on both axes,
    /// and a dismissed (caller, tx) stays out.
    fn shown_notice_keys(
        library: i32,
        category: &str,
        entries: &[DiscoveryEntry],
        dismissed: &BTreeSet<(String, String)>,
    ) -> Vec<String> {
        if !notices_in_view(library, category) {
            return Vec::new();
        }
        collect_expired_notices(entries, dismissed)
            .iter()
            .map(|notice| notice_row_key(&notice.caller, &notice.tx))
            .collect()
    }

    #[test]
    fn the_downloading_page_has_the_unfinished_and_what_is_done_today() {
        let rules = default_categories();
        let mut cache = CategoryCache::new();
        let mut tasks = mixed();
        let mut names = |tasks: &[ViewTask<'_>], filter: &str| {
            let list = pass_task_list(tasks, &rules, &mut cache, LIBRARY_NOW, "", filter);
            visible_names(tasks, &list.visible).len()
        };
        assert_eq!(names(&tasks, ""), 5, "the old finished report is left out");
        assert_eq!(names(&tasks, "report"), 1, "a search looks through everything");
        tasks[0].today = true;
        assert_eq!(names(&tasks, ""), 6);
    }

    #[test]
    fn a_day_gets_a_name_or_its_date() {
        let at = 1_798_000_000_000;
        let today = local_day(at);
        assert_eq!(day_label(at, today, false), "Today");
        assert_eq!(day_label(at - 86_400_000, today, true), "Hôm qua");
        let date = day_label(at - 3 * 86_400_000, today, true);
        assert_eq!(date.matches('/').count(), 2, "{date}");
    }

    #[test]
    fn empty_filename_and_none_classification_land_in_other() {
        let rules = default_categories();
        assert_eq!(category_bucket("", &rules), "other");
        assert_eq!(category_bucket("readme", &rules), "other");
        assert_eq!(category_bucket("a.pdf", &rules), "documents");
        let no_other: Vec<_> = rules
            .into_iter()
            .filter(|rule| rule.id != "other")
            .collect();
        assert!(usagi::category::classify("readme", &no_other).is_none());
        assert_eq!(category_bucket("readme", &no_other), "other");
        assert_eq!(category_bucket("", &no_other), "other");
        assert_eq!(category_bucket("a.pdf", &no_other), "documents");
    }

    #[test]
    fn unfinished_includes_failed_and_finished_is_completed() {
        let states = [
            TaskState::Queued,
            TaskState::Probing,
            TaskState::Downloading,
            TaskState::Verifying,
            TaskState::Paused,
            TaskState::Completed,
            TaskState::Failed,
            TaskState::Canceled,
        ];
        for state in states {
            assert_eq!(
                status_matches(LIBRARY_FINISHED, state, false),
                state == TaskState::Completed,
                "finished must be the completed set for {state:?}"
            );
            assert_eq!(
                status_matches(LIBRARY_UNFINISHED, state, false),
                state != TaskState::Completed,
                "unfinished must be everything except completed for {state:?}"
            );
        }
        assert!(status_matches(LIBRARY_UNFINISHED, TaskState::Failed, false));
        assert!(!status_matches(LIBRARY_UNFINISHED, TaskState::Completed, false));
        assert!(!status_matches(LIBRARY_ACTIVE, TaskState::Failed, false));
        assert!(status_matches(LIBRARY_ACTIVE, TaskState::Paused, false));
    }

    #[test]
    fn category_status_and_search_combine_and_counts_stay_global() {
        let tasks = mixed();
        let rules = default_categories();
        let mut cache = CategoryCache::new();
        let all = pass_task_list(&tasks, &rules, &mut cache, LIBRARY_ALL, "", "");
        assert_eq!(all.counts.total, 6);
        assert_eq!(all.counts.finished, 1);
        assert_eq!(all.counts.unfinished, 5);
        assert_eq!(all.counts.by_id.get("documents").copied(), Some(2));
        assert_eq!(all.counts.by_id.get("music").copied(), Some(2));
        assert_eq!(all.counts.by_id.get("videos").copied(), Some(1));
        assert_eq!(all.counts.by_id.get("other").copied(), Some(1));
        assert_eq!(all.counts.by_id.get("images").copied(), Some(0));
        assert_eq!(all.visible.len(), 6);

        let narrowed = pass_task_list(
            &tasks,
            &rules,
            &mut cache,
            LIBRARY_UNFINISHED,
            "music",
            "song",
        );
        assert_eq!(
            visible_names(&tasks, &narrowed.visible),
            vec![
                "song.mp3|https://ex/song.mp3".to_string(),
                "song.mp3|https://ex/other".to_string(),
            ]
        );
        assert_eq!(narrowed.counts.total, all.counts.total);
        assert_eq!(narrowed.counts.by_id, all.counts.by_id);
        assert_eq!(narrowed.counts.finished, all.counts.finished);
        assert_eq!(narrowed.counts.unfinished, all.counts.unfinished);

        let by_url = pass_task_list(
            &tasks,
            &rules,
            &mut cache,
            LIBRARY_UNFINISHED,
            "music",
            "other",
        );
        assert_eq!(
            visible_names(&tasks, &by_url.visible),
            vec!["song.mp3|https://ex/other".to_string()]
        );

        let finished_docs = pass_task_list(
            &tasks,
            &rules,
            &mut cache,
            LIBRARY_FINISHED,
            "documents",
            "",
        );
        assert_eq!(
            visible_names(&tasks, &finished_docs.visible),
            vec!["report.pdf|https://ex/report.pdf".to_string()]
        );
        let finished_ids: Vec<_> = tasks
            .iter()
            .enumerate()
            .filter(|(_, task)| task.state == TaskState::Completed)
            .map(|(index, _)| index)
            .collect();
        let finished_view = pass_task_list(&tasks, &rules, &mut cache, LIBRARY_FINISHED, "", "");
        assert_eq!(finished_view.visible, finished_ids);

        let unknown = pass_task_list(
            &tasks,
            &rules,
            &mut cache,
            LIBRARY_UNFINISHED,
            "",
            "https://ex/unknown",
        );
        assert_eq!(
            visible_names(&tasks, &unknown.visible),
            vec!["|https://ex/unknown".to_string()]
        );
        assert_eq!(unknown.counts.by_id.get("other").copied(), Some(1));
    }

    #[test]
    fn one_pass_classifies_each_filename_once_until_rules_change() {
        let tasks = mixed();
        let rules = default_categories();
        let mut cache = CategoryCache::new();
        let _ = pass_task_list(&tasks, &rules, &mut cache, LIBRARY_ALL, "", "");
        assert_eq!(cache.misses, 5, "duplicate song.mp3 is classified once");
        let _ = pass_task_list(
            &tasks,
            &rules,
            &mut cache,
            LIBRARY_UNFINISHED,
            "music",
            "song",
        );
        assert_eq!(cache.misses, 5, "a later refresh reuses the cache");

        let renamed = vec![
            rule("tunes", "Tunes", &[".mp3"]),
            rule("other", "Other", &[]),
        ];
        let again = pass_task_list(&tasks, &renamed, &mut cache, LIBRARY_ALL, "", "");
        assert_eq!(cache.misses, 10, "a new rules fingerprint drops the cache");
        assert_eq!(again.counts.by_id.get("tunes").copied(), Some(2));
        assert_eq!(again.counts.by_id.get("other").copied(), Some(4));
        assert_eq!(again.counts.total, 6);
    }

    #[test]
    fn custom_category_id_is_not_a_translation_key() {
        assert_eq!(category_item_label("documents", false), "Documents");
        assert_eq!(category_item_label("documents", true), "Tài liệu");
        assert_eq!(category_item_label("disk-images", true), "Ảnh đĩa");
        assert_eq!(category_item_label("Invoices", true), "Invoices");
        assert_eq!(crate::i18n::vi("Invoices"), "Invoices");
        assert_ne!(
            crate::i18n::vi(EXPIRED_INTEGRATION_TEXT),
            EXPIRED_INTEGRATION_TEXT
        );
        assert_eq!(badge_text(0), "");
        assert_eq!(badge_text(4), "4");
    }

    #[test]
    fn expired_notices_show_in_all_and_hide_under_a_category() {
        let entries = vec![
            discovery("chrome:ext", "tx-live", false),
            discovery("chrome:ext", "tx-old", true),
            discovery("firefox:ext", "tx-gone", true),
        ];
        let dismissed = BTreeSet::new();
        let all = shown_notice_keys(LIBRARY_ALL, "", &entries, &dismissed);
        assert_eq!(
            all,
            vec![
                notice_row_key("chrome:ext", "tx-old"),
                notice_row_key("firefox:ext", "tx-gone"),
            ]
        );
        assert!(shown_notice_keys(LIBRARY_ALL, "documents", &entries, &dismissed).is_empty());
        assert!(shown_notice_keys(LIBRARY_ALL, "music", &entries, &dismissed).is_empty());
        assert!(shown_notice_keys(LIBRARY_UNFINISHED, "", &entries, &dismissed).is_empty());
        assert!(shown_notice_keys(LIBRARY_FINISHED, "", &entries, &dismissed).is_empty());
        assert!(shown_notice_keys(LIBRARY_FAILED, "", &entries, &dismissed).is_empty());
        assert!(shown_notice_keys(LIBRARY_ACTIVE, "", &entries, &dismissed).is_empty());

        let mut dismissed = dismissed;
        dismissed.insert(("chrome:ext".to_string(), "tx-old".to_string()));
        assert_eq!(
            shown_notice_keys(LIBRARY_ALL, "", &entries, &dismissed),
            vec![notice_row_key("firefox:ext", "tx-gone")]
        );

        let notice = ExpiredNotice {
            caller: "chrome:ext".to_string(),
            tx: "tx-old".to_string(),
            url: "https://ex/file".to_string(),
            filename: "file.pdf".to_string(),
            size_hint: None,
            at_ms: 10,
        };
        let row = notice_row(&notice, false);
        assert!(parse_key(row.key.as_str()).is_none());
        assert_eq!(
            parse_notice_row_key(row.key.as_str()),
            Some(("chrome:ext", "tx-old"))
        );
        assert_eq!(row.state.as_str(), "expired-integration");
        assert!(!row.can_pause);
        assert!(!row.can_resume);
        assert!(!row.can_cancel);
        assert!(!row.can_retry);
        assert!(!row.can_remove);
        assert!(row.can_dismiss);
        assert!(!row.can_open_file);
        assert!(!row.can_open_folder);
        assert!(row.error_text.contains("was not downloaded"));
        let vietnamese = notice_row(&notice, true);
        assert!(vietnamese.error_text.contains("chưa được tải"));
    }
}

/// A2 category editor: the pure overlay (validate-before-save), the row
/// projection, and the durable read-latest + synchronous save path. The
/// engine's authoritative routing and no-reroute guarantee stay pinned by
/// the unmodified core suite; the freeze test below re-checks it through
/// the editor's own save path.
#[cfg(test)]
mod category_editor_tests {
    use super::{category_rule_rows, CategoryRule};
    use crate::integration_dialog::{apply_category_edit, CategoryEdit};
    use usagi::category::default_categories;
    use usagi::engine::AddRequest;
    use usagi::store::records::RouteState;

    fn rule(id: &str, folder: &str, suffixes: &[&str]) -> CategoryRule {
        CategoryRule {
            id: id.to_string(),
            folder: folder.to_string(),
            suffixes: suffixes.iter().map(|s| (*s).to_string()).collect(),
        }
    }

    fn ids(rules: &[CategoryRule]) -> Vec<String> {
        rules.iter().map(|r| r.id.clone()).collect()
    }

    // ---- pure overlay: positives ----

    #[test]
    fn new_inserts_before_other_and_derives_a_stable_id() {
        let base = default_categories();
        let next = apply_category_edit(
            &base,
            CategoryEdit::New {
                folder: "Notes",
                suffixes: ".note, .memo",
            },
        )
        .unwrap();
        assert_eq!(next.len(), base.len() + 1);
        let pos = next.iter().position(|r| r.id == "notes").unwrap();
        let other = next.iter().position(|r| r.id == "other").unwrap();
        assert!(pos < other, "new rule must precede the fallthrough");
        assert_eq!(next[pos].folder, "Notes");
        assert_eq!(next[pos].suffixes, vec![".note", ".memo"]);
    }

    #[test]
    fn edit_renames_the_folder_but_keeps_the_id() {
        let base = default_categories();
        let next = apply_category_edit(
            &base,
            CategoryEdit::Edit {
                id: "documents",
                folder: "Papers",
                suffixes: ".pdf, .docx",
            },
        )
        .unwrap();
        let doc = next.iter().find(|r| r.id == "documents").unwrap();
        assert_eq!(doc.folder, "Papers");
        assert_eq!(doc.suffixes, vec![".pdf", ".docx"]);
        assert_eq!(ids(&next), ids(&base), "rename must not re-key or reorder");
    }

    #[test]
    fn edit_other_forces_empty_suffixes() {
        let next = apply_category_edit(
            &default_categories(),
            CategoryEdit::Edit {
                id: "other",
                folder: "Misc",
                suffixes: ".pdf, .xyz",
            },
        )
        .unwrap();
        let other = next.iter().find(|r| r.id == "other").unwrap();
        assert_eq!(other.folder, "Misc");
        assert!(
            other.suffixes.is_empty(),
            "the fallthrough never carries suffixes"
        );
    }

    #[test]
    fn remove_drops_a_builtin_and_keeps_other() {
        let base = default_categories();
        let next = apply_category_edit(&base, CategoryEdit::Remove { id: "music" }).unwrap();
        assert!(!next.iter().any(|r| r.id == "music"));
        assert!(next.iter().any(|r| r.id == "other"));
        assert_eq!(next.len(), base.len() - 1);
    }

    // ---- pure overlay: negatives fail before any save ----

    #[test]
    fn new_rejects_empty_folder() {
        let err = apply_category_edit(
            &default_categories(),
            CategoryEdit::New {
                folder: "   ",
                suffixes: ".x",
            },
        )
        .unwrap_err();
        assert!(err.contains("empty"), "{err}");
    }

    #[test]
    fn new_rejects_a_duplicate_id() {
        // "Documents" derives id "documents", which already exists.
        let err = apply_category_edit(
            &default_categories(),
            CategoryEdit::New {
                folder: "Documents",
                suffixes: ".zzz",
            },
        )
        .unwrap_err();
        assert!(err.contains("duplicated"), "{err}");
    }

    #[test]
    fn new_rejects_a_conflicting_suffix() {
        let err = apply_category_edit(
            &default_categories(),
            CategoryEdit::New {
                folder: "Fresh",
                suffixes: ".pdf",
            },
        )
        .unwrap_err();
        assert!(err.contains("claimed by both"), "{err}");
    }

    #[test]
    fn edit_rejects_traversal_separators_and_reserved_names() {
        for folder in ["../evil", "a\\b", "a/b", "..", "CON"] {
            let err = apply_category_edit(
                &default_categories(),
                CategoryEdit::Edit {
                    id: "music",
                    folder,
                    suffixes: ".mp3",
                },
            )
            .unwrap_err();
            assert!(err.contains("invalid folder"), "{folder}: {err}");
        }
    }

    #[test]
    fn edit_rejects_a_conflicting_suffix() {
        let err = apply_category_edit(
            &default_categories(),
            CategoryEdit::Edit {
                id: "music",
                folder: "Music",
                suffixes: ".pdf",
            },
        )
        .unwrap_err();
        assert!(err.contains("claimed by both"), "{err}");
    }

    #[test]
    fn edit_and_remove_reject_a_missing_id() {
        let base = default_categories();
        let e1 = apply_category_edit(
            &base,
            CategoryEdit::Edit {
                id: "ghost",
                folder: "Ghost",
                suffixes: ".g",
            },
        )
        .unwrap_err();
        assert!(e1.contains("no longer exists"), "{e1}");
        let e2 = apply_category_edit(&base, CategoryEdit::Remove { id: "ghost" }).unwrap_err();
        assert!(e2.contains("no longer exists"), "{e2}");
    }

    #[test]
    fn remove_other_is_refused() {
        let err = apply_category_edit(&default_categories(), CategoryEdit::Remove { id: "other" })
            .unwrap_err();
        assert!(err.contains("fallthrough"), "{err}");
    }

    // ---- projection ----

    #[test]
    fn projection_localizes_builtin_keeps_custom_and_marks_other() {
        let mut rules = default_categories();
        let other = rules.iter().position(|r| r.id == "other").unwrap();
        rules.insert(other, rule("my-stuff", "My Stuff", &[".stuff"]));
        let en = category_rule_rows(&rules, false);
        let vi = category_rule_rows(&rules, true);
        let other_en = en.iter().find(|r| r.id == "other").unwrap();
        assert!(other_en.fallthrough && !other_en.removable);
        assert_eq!(other_en.suffixes.as_str(), "");
        let custom = en.iter().find(|r| r.id == "my-stuff").unwrap();
        assert_eq!(
            custom.label.as_str(),
            "my-stuff",
            "custom id is its own label"
        );
        assert!(custom.removable && !custom.fallthrough);
        assert_eq!(custom.suffixes.as_str(), ".stuff");
        // Built-in label is localized; the id underneath is identical.
        let doc_en = en.iter().find(|r| r.id == "documents").unwrap();
        let doc_vi = vi.iter().find(|r| r.id == "documents").unwrap();
        assert_eq!(doc_en.id, doc_vi.id);
        assert_ne!(doc_en.label, doc_vi.label);
        assert_eq!(doc_en.label.as_str(), "Documents");
        assert_eq!(doc_vi.label.as_str(), "Tài liệu");
    }

    // ---- durable save path (read-latest + synchronous) ----

    struct EngineDir {
        root: std::path::PathBuf,
    }

    impl Drop for EngineDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn fresh_dir() -> EngineDir {
        let root = std::env::temp_dir().join(format!(
            "udm-a2-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0)
        ));
        EngineDir { root }
    }

    fn idle_engine(root: &std::path::Path) -> usagi::Engine {
        std::fs::create_dir_all(root.join("downloads")).unwrap();
        usagi::EngineBuilder::new()
            .paths(usagi::Paths {
                root: root.to_path_buf(),
                db_file: root.join("test.redb"),
                log_file: root.join("logs").join("test.log"),
                temp_dir: root.join("tmp"),
                default_download_dir: root.join("downloads"),
                portable: true,
                exe_dir: Some(root.to_path_buf()),
            })
            .idle(true)
            .worker_threads(2)
            .build()
            .expect("idle engine")
    }

    /// The handler's core without a window: read latest, overlay only the
    /// category set, validate, then save synchronously.
    fn apply_edit(
        engine: &usagi::Engine,
        edit: CategoryEdit<'_>,
    ) -> Result<Vec<CategoryRule>, String> {
        let mut settings = engine.settings();
        let rules = settings.category_rules();
        let next = apply_category_edit(&rules, edit)?;
        settings.categories = Some(next.clone());
        engine.save_settings(settings).map_err(|e| e.to_string())?;
        Ok(next)
    }

    #[test]
    fn edit_round_trips_through_a_reload() {
        let dir = fresh_dir();
        let expected = {
            let engine = idle_engine(&dir.root);
            let next = apply_edit(
                &engine,
                CategoryEdit::Edit {
                    id: "documents",
                    folder: "Papers",
                    suffixes: ".pdf, .docx",
                },
            )
            .unwrap();
            assert_eq!(engine.settings().category_rules(), next);
            engine.shutdown();
            next
        };
        let engine = idle_engine(&dir.root);
        assert_eq!(engine.settings().category_rules(), expected);
        let doc = engine
            .settings()
            .category_rules()
            .into_iter()
            .find(|r| r.id == "documents")
            .unwrap();
        assert_eq!(doc.folder, "Papers");
        engine.shutdown();
    }

    #[test]
    fn failed_save_leaves_memory_and_disk_unchanged() {
        let dir = fresh_dir();
        let before = {
            let engine = idle_engine(&dir.root);
            let before = engine.settings().category_rules();
            engine.store().fail_next_settings_saves(1);
            let err = apply_edit(
                &engine,
                CategoryEdit::New {
                    folder: "Notes",
                    suffixes: ".note",
                },
            )
            .unwrap_err();
            assert!(err.contains("injected settings save failure"), "{err}");
            assert_eq!(
                engine.settings().category_rules(),
                before,
                "in-memory set untouched on failure"
            );
            engine.shutdown();
            before
        };
        let engine = idle_engine(&dir.root);
        assert_eq!(
            engine.settings().category_rules(),
            before,
            "disk untouched on failure"
        );
        engine.shutdown();
    }

    #[test]
    fn overlay_reads_the_latest_settings_and_preserves_other_fields() {
        let dir = fresh_dir();
        let engine = idle_engine(&dir.root);
        // An unrelated immediate preference lands first.
        let mut s = engine.settings();
        s.segments_per_task = 7;
        engine.save_settings(s).unwrap();
        // The editor reads latest, so the overlay must not clobber it.
        apply_edit(
            &engine,
            CategoryEdit::New {
                folder: "Notes",
                suffixes: ".note",
            },
        )
        .unwrap();
        let live = engine.settings();
        assert_eq!(live.segments_per_task, 7);
        assert!(live.category_rules().iter().any(|r| r.id == "notes"));
        engine.shutdown();
    }

    #[test]
    fn a_paused_task_route_snapshot_is_byte_identical_after_an_edit() {
        let dir = fresh_dir();
        let engine = idle_engine(&dir.root);
        // Auto-categorize defaults off; turn it on so enqueue freezes a route.
        let mut s = engine.settings();
        s.auto_categorize = true;
        engine.save_settings(s).unwrap();
        let id = engine
            .add(AddRequest::new("http://127.0.0.1:9/song.mp3").start_paused(true))
            .unwrap();
        let before = engine.store().get_task(id).unwrap().unwrap();
        let before_route = before.route.clone();
        let before_dest = before.dest_dir.clone();
        assert!(
            matches!(before_route, RouteState::Pending { .. }),
            "expected a frozen pending route, got {before_route:?}"
        );
        // Rename the matching category through the editor's own save path.
        apply_edit(
            &engine,
            CategoryEdit::Edit {
                id: "music",
                folder: "AudioX",
                suffixes: ".mp3",
            },
        )
        .unwrap();
        let after = engine.store().get_task(id).unwrap().unwrap();
        assert_eq!(
            after.route, before_route,
            "route snapshot must stay byte-identical"
        );
        assert_eq!(after.dest_dir, before_dest);
        engine.shutdown();
    }
}

/// Settings field widths from U5. The same clamps are written in
/// `views/settings.slint` (`ua-w`, `id-w`); these lock the numbers.
#[cfg(test)]
mod settings_field_width_tests {
    fn user_agent_width(text_px: f32, form_px: f32) -> f32 {
        let sized = (text_px + 24.0).clamp(180.0, 420.0);
        sized.min(form_px)
    }

    fn extension_id_width(cell_px: f32, form_px: f32) -> f32 {
        (cell_px + 24.0).min(360.0).min(form_px)
    }

    #[test]
    fn user_agent_clamps_to_text_padding_then_the_form() {
        assert_eq!(user_agent_width(100.0, 580.0), 180.0);
        assert_eq!(user_agent_width(200.0, 580.0), 224.0);
        assert_eq!(user_agent_width(500.0, 580.0), 420.0);
        assert_eq!(user_agent_width(200.0, 150.0), 150.0);
    }

    #[test]
    fn extension_id_is_thirty_two_cells_plus_padding_capped_at_360() {
        assert_eq!(extension_id_width(200.0, 580.0), 224.0);
        assert_eq!(extension_id_width(400.0, 580.0), 360.0);
        assert_eq!(extension_id_width(200.0, 100.0), 100.0);
    }

    #[test]
    fn chrome_save_as_note_has_a_vietnamese_rendering() {
        let english = "If Chrome shows a Save As dialog before UDM receives the download, you can turn off 'Ask where to save each file before downloading' in Chrome's Downloads settings. UDM does not read or change this setting.";
        let vietnamese = crate::i18n::vi(english);
        assert_ne!(vietnamese, english);
        assert!(vietnamese.contains("Save As") || vietnamese.contains("UDM"));
        assert!(vietnamese.contains("không"));
    }
}

/// Toolbar widths and the selection matrix. Widths match the expressions
/// in `app.slint` (`url-w`, `filter-w`): content is the window minus the
/// 220px sidebar and 32px of padding.
#[cfg(test)]
mod toolbar_tests {
    use super::strip_enablement;
    use crate::task_actions::{caps_for_state, StripCaps};
    use usagi::store::records::TaskState;

    fn content(window_px: f32) -> f32 {
        window_px - 220.0 - 32.0
    }

    fn quick_url_width(content_px: f32, submit_px: f32) -> f32 {
        let ideal = (content_px * 0.75).min(600.0);
        let room = (content_px - submit_px - 8.0).max(0.0);
        ideal.min(room).max(240.0)
    }

    fn filter_width(content_px: f32) -> f32 {
        (content_px * 0.5).min(320.0).max(120.0)
    }

    #[test]
    fn field_widths_match_the_1040_and_800_references() {
        let wide = content(1040.0);
        let narrow = content(800.0);
        assert_eq!(wide, 788.0);
        assert_eq!(narrow, 548.0);
        assert_eq!(quick_url_width(wide, 40.0), 591.0);
        assert_eq!(filter_width(wide), 320.0);
        // 411 is the 75% figure; a normal submit button still fits.
        assert_eq!(quick_url_width(narrow, 60.0), 411.0);
        assert_eq!(filter_width(narrow), 274.0);
        // A huge submit button clamps the URL field to the 240px floor.
        assert_eq!(quick_url_width(narrow, 400.0), 240.0);
        assert_eq!(filter_width(100.0), 120.0);
        assert_eq!(quick_url_width(2000.0, 40.0), 600.0);
    }

    fn states(list: &[TaskState]) -> Vec<StripCaps> {
        list.iter().copied().map(caps_for_state).collect()
    }

    #[test]
    fn strip_follows_selection_for_each_state_and_for_a_mix() {
        let off = strip_enablement(&[]);
        assert!(!off.resume && !off.pause && !off.cancel && !off.remove);
        assert!(!off.open_file && !off.open_folder && !off.copy_url && !off.retry);

        // A notice is not a real task: every capability stays off.
        let notice = strip_enablement(&[StripCaps {
            can_pause: false,
            can_resume: false,
            can_cancel: false,
            can_retry: false,
            can_open_file: false,
            can_open_folder: false,
            can_remove: false,
            can_copy: false,
        }]);
        assert_eq!(notice, off);

        for state in [
            TaskState::Queued,
            TaskState::Probing,
            TaskState::Downloading,
            TaskState::Verifying,
        ] {
            let one = strip_enablement(&states(&[state]));
            assert!(
                one.pause && one.cancel && one.remove && one.copy_url,
                "{state:?}"
            );
            assert!(!one.resume && !one.retry && !one.open_file && !one.open_folder);
        }

        let paused = strip_enablement(&states(&[TaskState::Paused]));
        assert!(paused.resume && paused.open_folder && paused.copy_url && paused.remove);
        assert!(!paused.pause && !paused.cancel && !paused.open_file && !paused.retry);

        let canceled = strip_enablement(&states(&[TaskState::Canceled]));
        assert!(canceled.resume && canceled.copy_url && canceled.remove);
        assert!(!canceled.open_folder && !canceled.pause && !canceled.cancel);

        let failed = strip_enablement(&states(&[TaskState::Failed]));
        assert!(failed.resume && failed.retry && failed.remove && failed.copy_url);
        assert!(!failed.pause && !failed.cancel && !failed.open_file);

        let done = strip_enablement(&states(&[TaskState::Completed]));
        assert!(done.open_file && done.open_folder && done.copy_url && done.remove);
        assert!(!done.resume && !done.pause && !done.cancel && !done.retry);

        let both_live = strip_enablement(&states(&[TaskState::Downloading, TaskState::Queued]));
        assert!(both_live.pause && both_live.remove);
        assert!(!both_live.resume && !both_live.cancel && !both_live.copy_url);
        assert!(!both_live.open_file && !both_live.open_folder && !both_live.retry);

        let both_paused = strip_enablement(&states(&[TaskState::Paused, TaskState::Canceled]));
        assert!(both_paused.resume && both_paused.remove);
        assert!(!both_paused.pause && !both_paused.open_folder && !both_paused.copy_url);

        let mixed = strip_enablement(&states(&[TaskState::Downloading, TaskState::Paused]));
        assert!(mixed.remove);
        assert!(!mixed.pause && !mixed.resume && !mixed.cancel);
        assert!(!mixed.open_file && !mixed.open_folder && !mixed.copy_url && !mixed.retry);

        let both_failed = strip_enablement(&states(&[TaskState::Failed, TaskState::Failed]));
        assert!(both_failed.remove);
        assert!(!both_failed.resume && !both_failed.retry && !both_failed.copy_url);

        let both_done = strip_enablement(&states(&[TaskState::Completed, TaskState::Completed]));
        assert!(both_done.remove);
        assert!(!both_done.open_file && !both_done.open_folder && !both_done.copy_url);
    }
}

/// A4 clipboard intake wiring: opt-in persistence, listener lifecycle,
/// drain routing into the reviewed draft/batch, self-copy suppression and
/// GA4 (the server observes nothing until Start). Render evidence for the
/// new surfaces lives in drop_target::a4_render_tests.
#[cfg(test)]
mod a4_intake_tests {
    use super::test_platform;
    use super::*;
    use crate::parity::clipboard::Intake;

    struct Dir {
        root: std::path::PathBuf,
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn fresh_dir() -> Dir {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "udm-a4-intake-{}-{}-{}",
            std::process::id(),
            n,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|e| e.as_nanos())
                .unwrap_or(0)
        ));
        Dir { root }
    }

    fn idle_engine(root: &std::path::Path) -> usagi::Engine {
        std::fs::create_dir_all(root.join("downloads")).unwrap();
        usagi::EngineBuilder::new()
            .paths(usagi::Paths {
                root: root.to_path_buf(),
                db_file: root.join("test.redb"),
                log_file: root.join("logs").join("test.log"),
                temp_dir: root.join("tmp"),
                default_download_dir: root.join("downloads"),
                portable: true,
                exe_dir: Some(root.to_path_buf()),
            })
            .idle(true)
            .worker_threads(2)
            .build()
            .expect("idle engine")
    }

    pub(super) struct Fixture {
        _dir: Dir,
        engine: Arc<usagi::Engine>,
        g: Rc<Gui>,
        ui: AppWindow,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            set_clipboard_monitor(&self.g, false);
            crate::quick_add::close(&self.g, true);
            let _ = self.ui.hide();
            self.engine.shutdown();
        }
    }

    pub(super) fn fixture() -> Fixture {
        test_platform::install();
        let ui = AppWindow::new().unwrap();
        ui.global::<crate::I18n>().on_translate(|key, language| {
            if language == 1 {
                crate::i18n::vi(key.as_str()).into()
            } else {
                key
            }
        });
        ui.show().unwrap();
        ui.set_language_index(0);
        ui.set_theme_pref(1);
        ui.set_theme_index(1);
        ui.invoke_apply_native_theme();
        let dir = fresh_dir();
        let engine = Arc::new(idle_engine(&dir.root));
        let g = gui_for_test_with_ui(engine.clone(), None, ui.as_weak());
        refresh_ui(&g);
        Fixture {
            _dir: dir,
            engine,
            g,
            ui,
        }
    }

    /// Enable the monitor with a test-owned channel standing in for the
    /// Windows listener, so drain can be fed deterministic text.
    fn arm_channel(g: &Rc<Gui>) -> std::sync::mpsc::Sender<String> {
        let (tx, rx) = std::sync::mpsc::channel();
        g.clipboard.borrow_mut().set_enabled(true);
        *g.clipboard_rx.borrow_mut() = Some(rx);
        tx
    }

    #[test]
    fn fresh_defaults_off_and_restart_while_off_stays_off() {
        let f = fixture();
        assert!(!f.g.clipboard.borrow().is_enabled());
        assert!(f.g.clipboard_listener.borrow().is_none());
        assert!(!f.ui.get_set_clipboard_monitor());
        assert_eq!(f.engine.store().load_intake_preferences().unwrap(), None);
        // The startup path on a store that never saved the key stays off.
        init_clipboard(&f.g);
        assert!(!f.g.clipboard.borrow().is_enabled());
        assert!(f.g.clipboard_listener.borrow().is_none());
        assert!(!f.ui.get_set_clipboard_monitor());
    }

    #[test]
    fn opt_in_persists_and_listener_follows_the_toggle() {
        let f = fixture();
        set_clipboard_monitor(&f.g, true);
        #[cfg(windows)]
        {
            assert!(f.g.clipboard.borrow().is_enabled());
            assert!(f.g.clipboard_listener.borrow().is_some());
            assert!(f.ui.get_set_clipboard_monitor());
            assert_eq!(
                f.engine.store().load_intake_preferences().unwrap(),
                Some(usagi::store::IntakePreferences {
                    clipboard_monitor: true
                })
            );
        }
        #[cfg(not(windows))]
        {
            // No listener surface exists: the toggle honestly reverts to off
            // rather than claiming to watch a clipboard it cannot read.
            assert!(!f.g.clipboard.borrow().is_enabled());
            assert!(!f.ui.get_set_clipboard_monitor());
        }
        set_clipboard_monitor(&f.g, false);
        assert!(!f.g.clipboard.borrow().is_enabled());
        assert!(f.g.clipboard_listener.borrow().is_none());
        assert!(f.g.clipboard_rx.borrow().is_none());
        assert!(!f.ui.get_set_clipboard_monitor());
        assert_eq!(
            f.engine.store().load_intake_preferences().unwrap(),
            Some(usagi::store::IntakePreferences {
                clipboard_monitor: false
            })
        );
    }

    #[cfg(windows)]
    #[test]
    fn restart_while_on_restores_the_watch() {
        let f = fixture();
        set_clipboard_monitor(&f.g, true);
        // A second Gui over the same store stands in for an app restart.
        let g2 = gui_for_test_with_ui(f.engine.clone(), None, f.ui.as_weak());
        init_clipboard(&g2);
        assert!(g2.clipboard.borrow().is_enabled());
        assert!(g2.clipboard_listener.borrow().is_some());
        assert!(f.ui.get_set_clipboard_monitor());
        set_clipboard_monitor(&g2, false);
        set_clipboard_monitor(&f.g, false);
    }

    #[test]
    fn drain_routes_single_to_draft_and_list_to_batch() {
        let f = fixture();
        let tx = arm_channel(&f.g);
        tx.send("https://a.test/x.bin".into()).unwrap();
        drain_clipboard(&f.g);
        assert!(f.g.quick_add.borrow().is_open());
        let w = crate::quick_add::window(&f.g).expect("draft window");
        assert_eq!(w.get_url_text().as_str(), "https://a.test/x.bin");
        assert_eq!(f.engine.snapshot().len(), 0, "intake admitted a task");
        crate::quick_add::close(&f.g, true);

        tx.send("https://a.test/y.bin\nhttps://a.test/z.bin".into())
            .unwrap();
        drain_clipboard(&f.g);
        assert!(!f.g.quick_add.borrow().is_open());
        assert_eq!(f.ui.get_view(), 1, "list must open the batch preview");
        let add = f.ui.get_add_urls().to_string();
        assert!(add.contains("https://a.test/y.bin"));
        assert!(add.contains("https://a.test/z.bin"));
        assert_eq!(f.engine.snapshot().len(), 0);
    }

    #[test]
    fn self_copy_private_and_rejected_text_are_dropped() {
        let f = fixture();
        let tx = arm_channel(&f.g);
        f.g.clipboard
            .borrow_mut()
            .note_self_copy("https://a.test/self.bin");
        tx.send("https://a.test/self.bin".into()).unwrap();
        tx.send(
            "file:///C:/secret.txt javascript:alert(1) plain notes C:\\Users\\me\\app.exe".into(),
        )
        .unwrap();
        drain_clipboard(&f.g);
        assert!(!f.g.quick_add.borrow().is_open());
        assert_eq!(f.ui.get_view(), 0);
        assert_eq!(f.engine.snapshot().len(), 0);
        // The durable record holds only the opt-in boolean, never text.
        set_clipboard_monitor(&f.g, false);
        let prefs = f.engine.store().load_intake_preferences().unwrap().unwrap();
        assert_eq!(
            prefs,
            usagi::store::IntakePreferences {
                clipboard_monitor: false
            }
        );
        let shown = format!("{prefs:?}");
        assert!(!shown.contains("a.test") && !shown.contains("secret"));
    }

    #[test]
    fn disable_mid_prompt_stops_watch_and_keeps_draft() {
        let f = fixture();
        let tx = arm_channel(&f.g);
        tx.send("https://a.test/x.bin".into()).unwrap();
        drain_clipboard(&f.g);
        assert!(f.g.quick_add.borrow().is_open());
        set_clipboard_monitor(&f.g, false);
        assert!(
            f.g.quick_add.borrow().is_open(),
            "the reviewed draft survives disable"
        );
        assert!(f.g.clipboard_listener.borrow().is_none());
        assert!(f.g.clipboard_rx.borrow().is_none());
        // Text arriving after disable is not drained into a new prompt;
        // disable dropped the receiver, so the send itself fails.
        let _ = tx.send("https://a.test/new.bin".into());
        drain_clipboard(&f.g);
        let w = crate::quick_add::window(&f.g).expect("draft window");
        assert_eq!(w.get_url_text().as_str(), "https://a.test/x.bin");
        // Ephemeral keys were dropped on disable: after re-enable the same
        // resource is fresh again.
        f.g.clipboard.borrow_mut().set_enabled(true);
        assert_eq!(
            f.g.clipboard.borrow_mut().ingest("https://a.test/x.bin"),
            Intake::Urls(vec!["https://a.test/x.bin".into()])
        );
    }

    /// A local HTTP server that records every request method (the A5 E2E
    /// pattern): HEAD answers metadata only, GET serves the payload.
    #[test]
    fn links_of_a_page_wait_on_the_add_page_and_keep_their_referrer() {
        let f = fixture();
        let srv = server(b"links".to_vec());
        let one = format!("http://127.0.0.1:{}/one.bin", srv.port);
        f.ui.set_add_urls("https://a.test/typed.bin".into());
        let link = |url: &str, referrer: Option<&str>| usagi::integration::PageLink {
            url: url.into(),
            referrer: referrer.map(str::to_string),
        };
        list_page_links(
            &f.g,
            vec![
                link(&one, Some("https://a.test/list")),
                link("https://a.test/typed.bin", None),
                link("https://b.test/two.zip", None),
            ],
        );
        assert_eq!(f.ui.get_view(), 1);
        assert_eq!(f.ui.get_add_url_count(), 3, "one line for each address");
        assert!(f.engine.snapshot().is_empty(), "nothing starts by itself");
        submit_add(&f.g);
        assert_eq!(f.engine.snapshot().len(), 3);
        assert!(f.g.add_referrers.borrow().is_empty());
        let until = Instant::now() + Duration::from_secs(20);
        while srv.heads.lock().unwrap().is_empty() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        let heads = srv.heads.lock().unwrap();
        assert!(heads[0].contains("referer: https://a.test/list"), "{heads:?}");
    }

    struct Server {
        port: u16,
        seen: Arc<std::sync::Mutex<Vec<String>>>,
        /// Whole request heads, in the order of `seen`.
        heads: Arc<std::sync::Mutex<Vec<String>>>,
        stop: Arc<std::sync::atomic::AtomicBool>,
        handle: Option<std::thread::JoinHandle<()>>,
    }

    impl Drop for Server {
        fn drop(&mut self) {
            self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    fn server(payload: Vec<u8>) -> Server {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let heads = Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen_tx = seen.clone();
        let heads_tx = heads.clone();
        let stop_rx = stop.clone();
        let handle = std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(60);
            while !stop_rx.load(std::sync::atomic::Ordering::Relaxed) {
                assert!(Instant::now() < deadline, "server outlived its test");
                let (mut stream, _) = match listener.accept() {
                    Ok(pair) => pair,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                        continue;
                    }
                    Err(e) => panic!("{e}"),
                };
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                let mut req = Vec::new();
                let mut byte = [0u8; 1];
                while !req.ends_with(b"\r\n\r\n") {
                    stream.read_exact(&mut byte).unwrap();
                    req.push(byte[0]);
                }
                let head = String::from_utf8_lossy(&req);
                let method = head.split(' ').next().unwrap_or("").to_string();
                seen_tx.lock().unwrap().push(method.clone());
                heads_tx.lock().unwrap().push(head.to_lowercase());
                if method == "HEAD" {
                    write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        payload.len()
                    )
                    .unwrap();
                } else {
                    write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        payload.len()
                    )
                    .unwrap();
                    stream.write_all(&payload).unwrap();
                }
            }
        });
        Server {
            port,
            seen,
            heads,
            stop,
            handle: Some(handle),
        }
    }

    /// GA4: clipboard intake opens the reviewed draft and the server
    /// observes nothing — not even a HEAD — until the user presses Start.
    #[test]
    fn intake_makes_no_request_until_start() {
        test_platform::install();
        let ui = AppWindow::new().unwrap();
        ui.global::<crate::I18n>().on_translate(|key, language| {
            if language == 1 {
                crate::i18n::vi(key.as_str()).into()
            } else {
                key
            }
        });
        ui.show().unwrap();
        ui.set_theme_pref(1);
        ui.set_theme_index(1);
        ui.invoke_apply_native_theme();

        let payload = vec![0x5Au8; 32 * 1024];
        let mut hasher = usagi::hash::hasher(usagi::HashAlgo::Sha256);
        hasher.update(&payload);
        let digest = hasher.finish_hex();
        let srv = server(payload.clone());
        let url = format!("http://127.0.0.1:{}/served.bin", srv.port);

        let dir = fresh_dir();
        std::fs::create_dir_all(dir.root.join("downloads")).unwrap();
        let settings = usagi::config::Settings {
            http3_enabled: false,
            use_system_proxy: false,
            segments_per_task: 1,
            verify_checksums: true,
            default_download_dir: dir.root.join("downloads").to_string_lossy().into(),
            ..usagi::config::Settings::default()
        };
        let engine = Arc::new(
            usagi::EngineBuilder::new()
                .paths(usagi::Paths {
                    root: dir.root.clone(),
                    db_file: dir.root.join("test.redb"),
                    log_file: dir.root.join("logs").join("test.log"),
                    temp_dir: dir.root.join("tmp"),
                    default_download_dir: dir.root.join("downloads"),
                    portable: true,
                    exe_dir: Some(dir.root.clone()),
                })
                .settings(settings)
                .build()
                .unwrap(),
        );
        let g = gui_for_test_with_ui(engine.clone(), None, ui.as_weak());
        refresh_ui(&g);

        let tx = arm_channel(&g);
        tx.send(url.clone()).unwrap();
        drain_clipboard(&g);
        assert!(g.quick_add.borrow().is_open());
        let w = crate::quick_add::window(&g).expect("draft window");
        assert_eq!(w.get_url_text().as_str(), url);
        // Give any stray request time to land, then assert the server saw
        // nothing and no task exists before the explicit commit.
        std::thread::sleep(Duration::from_millis(300));
        assert!(
            srv.seen.lock().unwrap().is_empty(),
            "intake contacted the server: {:?}",
            srv.seen.lock().unwrap()
        );
        assert_eq!(engine.snapshot().len(), 0);

        w.set_hash_text(format!("sha256:{digest}").into());
        w.invoke_start();
        assert!(!g.quick_add.borrow().is_open());
        assert_eq!(engine.snapshot().len(), 1);
        let id = engine.snapshot()[0].id;
        let deadline = Instant::now() + Duration::from_secs(30);
        let task = loop {
            let task = engine.task(id).unwrap();
            if task.state.is_terminal() {
                break task;
            }
            assert!(Instant::now() < deadline, "download never finished");
            std::thread::sleep(Duration::from_millis(20));
        };
        assert_eq!(task.state, usagi::TaskState::Completed);
        assert_eq!(task.computed_hash.as_deref(), Some(digest.as_str()));
        assert_eq!(std::fs::read(&task.final_path).unwrap(), payload);
        assert!(srv.seen.lock().unwrap().iter().any(|m| m == "GET"));

        crate::quick_add::close(&g, true);
        let _ = ui.hide();
        engine.shutdown();
    }
}

/// A6 batch generation: characterization of the existing literal multi-URL
/// Add path (pinned before the generator lands), then the generator session
/// contract — whole-plan validation, zero network before submission, exact
/// accepted-id reporting and retry of only unresolved items (GA4).
#[cfg(test)]
mod a6_batch_tests {
    use super::test_platform;
    use super::*;

    struct Dir {
        root: std::path::PathBuf,
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn fresh_dir() -> Dir {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "udm-a6-batch-{}-{}-{}",
            std::process::id(),
            n,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|e| e.as_nanos())
                .unwrap_or(0)
        ));
        Dir { root }
    }

    fn idle_engine(root: &std::path::Path) -> usagi::Engine {
        std::fs::create_dir_all(root.join("downloads")).unwrap();
        usagi::EngineBuilder::new()
            .paths(usagi::Paths {
                root: root.to_path_buf(),
                db_file: root.join("test.redb"),
                log_file: root.join("logs").join("test.log"),
                temp_dir: root.join("tmp"),
                default_download_dir: root.join("downloads"),
                portable: true,
                exe_dir: Some(root.to_path_buf()),
            })
            .idle(true)
            .worker_threads(2)
            .build()
            .expect("idle engine")
    }

    pub(super) struct Fixture {
        _dir: Dir,
        engine: Arc<usagi::Engine>,
        g: Rc<Gui>,
        ui: AppWindow,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            crate::batch::close(&self.g);
            let _ = self.ui.hide();
            self.engine.shutdown();
        }
    }

    pub(super) fn fixture() -> Fixture {
        test_platform::install();
        let ui = AppWindow::new().unwrap();
        ui.global::<crate::I18n>().on_translate(|key, language| {
            if language == 1 {
                crate::i18n::vi(key.as_str()).into()
            } else {
                key
            }
        });
        ui.show().unwrap();
        ui.set_language_index(0);
        ui.set_theme_pref(1);
        ui.set_theme_index(1);
        ui.invoke_apply_native_theme();
        let dir = fresh_dir();
        let engine = Arc::new(idle_engine(&dir.root));
        let g = gui_for_test_with_ui(engine.clone(), None, ui.as_weak());
        refresh_ui(&g);
        Fixture {
            _dir: dir,
            engine,
            g,
            ui,
        }
    }

    /// Characterization (existing behavior, pinned before A6): the literal
    /// multi-URL Add path never interprets `*`. A wildcard-looking URL is
    /// admitted as exactly one task whose URL stays literal; comment and
    /// blank lines are skipped; no expansion happens anywhere.
    #[test]
    fn literal_add_never_expands_wildcards() {
        let f = fixture();
        f.ui.set_add_urls(
            "https://a.test/file*.bin\n# a comment line\n\nhttps://a.test/other[1].bin".into(),
        );
        submit_add(&f.g);
        let snap = f.engine.snapshot();
        assert_eq!(snap.len(), 2, "literal lines only, no expansion");
        assert!(
            snap.iter().any(|s| s.url.contains("file*.bin")),
            "the wildcard URL must stay literal: {:?}",
            snap.iter().map(|s| &s.url).collect::<Vec<_>>()
        );
        assert!(snap.iter().any(|s| s.url.contains("other[1].bin")));
        assert!(!snap.iter().any(|s| s.url.contains("comment")));
    }

    struct Server {
        port: u16,
        seen: Arc<std::sync::Mutex<Vec<String>>>,
        stop: Arc<std::sync::atomic::AtomicBool>,
        handle: Option<std::thread::JoinHandle<()>>,
    }

    impl Drop for Server {
        fn drop(&mut self) {
            self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    fn server(payload: Vec<u8>) -> Server {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let seen_tx = seen.clone();
        let stop_rx = stop.clone();
        let handle = std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(60);
            while !stop_rx.load(std::sync::atomic::Ordering::Relaxed) {
                assert!(Instant::now() < deadline, "server outlived its test");
                let (mut stream, _) = match listener.accept() {
                    Ok(pair) => pair,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                        continue;
                    }
                    Err(e) => panic!("{e}"),
                };
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                let mut req = Vec::new();
                let mut byte = [0u8; 1];
                while !req.ends_with(b"\r\n\r\n") {
                    stream.read_exact(&mut byte).unwrap();
                    req.push(byte[0]);
                }
                let head = String::from_utf8_lossy(&req);
                let method = head.split(' ').next().unwrap_or("").to_string();
                seen_tx.lock().unwrap().push(method.clone());
                if method == "HEAD" {
                    write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        payload.len()
                    )
                    .unwrap();
                } else {
                    write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        payload.len()
                    )
                    .unwrap();
                    stream.write_all(&payload).unwrap();
                }
            }
        });
        Server {
            port,
            seen,
            stop,
            handle: Some(handle),
        }
    }

    /// GA4: the batch builder reviews a whole plan locally and the server
    /// observes nothing — not even a HEAD — until Start. Then every
    /// candidate downloads to completion with the exact served bytes.
    #[test]
    fn batch_makes_no_request_until_start() {
        test_platform::install();
        let ui = AppWindow::new().unwrap();
        ui.global::<crate::I18n>().on_translate(|key, language| {
            if language == 1 {
                crate::i18n::vi(key.as_str()).into()
            } else {
                key
            }
        });
        ui.show().unwrap();
        ui.set_theme_pref(1);
        ui.set_theme_index(1);
        ui.invoke_apply_native_theme();

        let payload = vec![0x5Au8; 16 * 1024];
        let srv = server(payload.clone());

        let dir = fresh_dir();
        std::fs::create_dir_all(dir.root.join("downloads")).unwrap();
        let settings = usagi::config::Settings {
            http3_enabled: false,
            use_system_proxy: false,
            segments_per_task: 1,
            verify_checksums: true,
            default_download_dir: dir.root.join("downloads").to_string_lossy().into(),
            ..usagi::config::Settings::default()
        };
        let engine = Arc::new(
            usagi::EngineBuilder::new()
                .paths(usagi::Paths {
                    root: dir.root.clone(),
                    db_file: dir.root.join("test.redb"),
                    log_file: dir.root.join("logs").join("test.log"),
                    temp_dir: dir.root.join("tmp"),
                    default_download_dir: dir.root.join("downloads"),
                    portable: true,
                    exe_dir: Some(dir.root.clone()),
                })
                .settings(settings)
                .build()
                .unwrap(),
        );
        let g = gui_for_test_with_ui(engine.clone(), None, ui.as_weak());
        refresh_ui(&g);

        crate::batch::open(&g);
        let w = crate::batch::window(&g).expect("batch window");
        w.set_pattern_text(format!("http://127.0.0.1:{}/b*.bin", srv.port).into());
        w.set_range_text("0..2".into());
        w.set_width_text("0".into());
        w.invoke_edited();
        assert!(w.get_can_submit());
        assert!(w.get_preview_text().to_string().contains("Total: 3"));
        // Give any stray request time to land: the review touched nothing.
        std::thread::sleep(Duration::from_millis(300));
        assert!(
            srv.seen.lock().unwrap().is_empty(),
            "batch review contacted the server: {:?}",
            srv.seen.lock().unwrap()
        );
        assert_eq!(engine.snapshot().len(), 0);

        w.invoke_start();
        assert_eq!(engine.snapshot().len(), 3);
        let ids: Vec<u64> = engine.snapshot().iter().map(|s| s.id).collect();
        let deadline = Instant::now() + Duration::from_secs(30);
        for id in ids {
            let task = loop {
                let task = engine.task(id).unwrap();
                if task.state.is_terminal() {
                    break task;
                }
                assert!(Instant::now() < deadline, "download never finished");
                std::thread::sleep(Duration::from_millis(20));
            };
            assert_eq!(task.state, usagi::TaskState::Completed);
            // Batch items carry no expected checksum, so the engine does not
            // populate computed_hash; exact served bytes are the integrity proof.
            assert_eq!(std::fs::read(&task.final_path).unwrap(), payload);
        }
        assert!(srv.seen.lock().unwrap().iter().any(|m| m == "GET"));

        crate::batch::close(&g);
        let _ = ui.hide();
        engine.shutdown();
    }
}

#[cfg(test)]
mod completion_open_tests {
    use super::*;
    #[test]
    fn only_fresh_completion_events_open_once_and_off_is_not_retroactive() {
        let mut seen = BTreeSet::from([1]);
        let completed = |id| Event::TaskCompleted {
            id,
            path: "proof.txt".into(),
        };
        assert_eq!(completion_open_id(&completed(1), true, &mut seen), None);
        assert_eq!(completion_open_id(&completed(2), false, &mut seen), None);
        assert_eq!(completion_open_id(&completed(2), true, &mut seen), None);
        assert_eq!(
            completion_open_id(
                &Event::TaskStateChanged {
                    id: 3,
                    state: TaskState::Completed
                },
                true,
                &mut seen
            ),
            None
        );
        assert_eq!(completion_open_id(&completed(3), true, &mut seen), Some(3));
        assert_eq!(completion_open_id(&completed(3), true, &mut seen), None);
        assert_eq!(
            completion_open_id(
                &Event::TaskFailed {
                    id: 4,
                    error: "failed".into()
                },
                true,
                &mut seen
            ),
            None
        );
        // Integration and direct tasks share the same completion event contract.
        assert_eq!(completion_open_id(&completed(4), true, &mut seen), Some(4));
    }
    #[test]
    fn vanished_file_and_shell_failure_are_returned_without_launching_missing_file() {
        let path = std::env::temp_dir().join(format!("udm-open-error-{}.txt", std::process::id()));
        std::fs::write(&path, b"proof").unwrap();
        assert_eq!(
            open_existing_path(&path, false, |_| Err("no association".into())),
            Err("no association".into())
        );
        assert!(open_existing_path(&path, false, |_| Ok(())).is_ok());
        std::fs::remove_file(&path).unwrap();
        let error =
            open_existing_path(&path, false, |_| panic!("missing file reached shell")).unwrap_err();
        assert!(error.contains("file no longer exists"));
    }

    struct HoldServer {
        port: u16,
        stop: Arc<std::sync::atomic::AtomicBool>,
        handle: Option<std::thread::JoinHandle<()>>,
    }

    impl Drop for HoldServer {
        fn drop(&mut self) {
            self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    /// Serve a valid small transfer very slowly so a task stays active while
    /// the GUI refresh path is exercised. Connection threads are detached but
    /// share `stop`; each stream closes when the test drops the server.
    fn hold_server() -> HoldServer {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_rx = stop.clone();
        let handle = std::thread::spawn(move || {
            while !stop_rx.load(std::sync::atomic::Ordering::Relaxed) {
                let (stream, _) = match listener.accept() {
                    Ok(pair) => pair,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    Err(_) => continue,
                };
                let conn_stop = stop_rx.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let _ = stream.set_read_timeout(Some(Duration::from_millis(100)));
                    let mut req = Vec::new();
                    let mut byte = [0u8; 1];
                    while !req.ends_with(b"\r\n\r\n") && req.len() < 16 * 1024 {
                        match stream.read(&mut byte) {
                            Ok(0) => return,
                            Ok(_) => req.push(byte[0]),
                            Err(_) => return,
                        }
                    }
                    let head = String::from_utf8_lossy(&req);
                    if head.starts_with("HEAD ") {
                        let _ = write!(
                            stream,
                            "HTTP/1.1 200 OK\r\nContent-Length: 131072\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n"
                        );
                        return;
                    }
                    if write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: 131072\r\nConnection: close\r\n\r\n"
                    )
                    .is_err()
                    {
                        return;
                    }
                    while !conn_stop.load(std::sync::atomic::Ordering::Relaxed) {
                        if stream.write_all(&[0x55u8; 64]).is_err() {
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(50));
                    }
                });
            }
        });
        HoldServer {
            port,
            stop,
            handle: Some(handle),
        }
    }

    #[test]
    fn item20_deselect_hides_detail_and_active_refresh_does_not_resurrect_it() {
        let f = a1_render_tests::fixture();
        wire_selection_callbacks(&f.ui, &f.g);

        let order: Vec<u64> =
            f.g.tasks
                .iter()
                .filter_map(|r| parse_key(r.key.as_str()))
                .collect();
        assert_eq!(order.len(), 3);

        // Select row -> detail populates; deselecting that last selected row hides it.
        f.ui.invoke_list_key_action("down".into(), false);
        assert_eq!(f.ui.get_selected_count(), 1);
        assert!(f.g.selection.borrow().focused.is_some());
        f.ui.invoke_toggle_selection(order[0].to_string().into());
        assert_eq!(f.ui.get_selected_count(), 0);
        assert_eq!(f.g.selection.borrow().focused, None);

        // Selecting another row repopulates detail; the explicit clear path hides it.
        f.ui.invoke_toggle_selection(order[1].to_string().into());
        assert!(f.g.selection.borrow().focused.is_some());
        assert_eq!(f.g.selection.borrow().focused, Some(order[1]));
        f.ui.invoke_clear_selection();
        assert_eq!(f.ui.get_selected_count(), 0);
        assert_eq!(f.g.selection.borrow().focused, None);

        // Negative case: while a selected task is actively transferring, deselecting
        // it must remain authoritative across subsequent refresh/progress ticks.
        let srv = hold_server();
        let active_id =
            f.g.engine
                .add(
                    AddRequest::new(&format!("http://127.0.0.1:{}/active.bin", srv.port))
                        .start_paused(true),
                )
                .unwrap();
        refresh_ui(&f.g);
        f.ui.invoke_toggle_selection(active_id.to_string().into());
        assert!(f.g.selection.borrow().focused.is_some());
        f.g.engine.resume(active_id).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let state = f.g.engine.task(active_id).unwrap().state;
            if matches!(state, TaskState::Probing | TaskState::Downloading) {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "active task never started: {state:?}"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        f.ui.invoke_toggle_selection(active_id.to_string().into());
        assert_eq!(f.g.selection.borrow().focused, None);
        for _ in 0..3 {
            f.g.engine.save_settings(f.g.engine.settings()).unwrap();
            refresh_ui(&f.g);
            assert_eq!(f.g.selection.borrow().focused, None);
        }
    }

    #[test]
    fn item20_detail_selected_deselected_render_pair() {
        let f = a1_render_tests::fixture();
        wire_selection_callbacks(&f.ui, &f.g);
        let window = test_platform::latest_window();
        window.set_size(slint::PhysicalSize::new(1040, 640));
        f.ui.set_view(0);

        let order: Vec<u64> =
            f.g.tasks
                .iter()
                .filter_map(|r| parse_key(r.key.as_str()))
                .collect();
        f.ui.invoke_toggle_selection(order[0].to_string().into());
        assert!(f.g.selection.borrow().focused.is_some());
        let selected = settled_pixels(&window);

        f.ui.invoke_toggle_selection(order[0].to_string().into());
        assert_eq!(f.g.selection.borrow().focused, None);
        let deselected = settled_pixels(&window);
        assert_ne!(
            selected, deselected,
            "deselecting the final row must take the command bar away"
        );

        if let Some(root) = std::env::var_os("UDM_ITEM20_RENDER_DIR") {
            let root = std::path::PathBuf::from(root);
            std::fs::create_dir_all(&root).unwrap();
            for (tag, pixels) in [
                ("item20-selected", &selected),
                ("item20-deselected", &deselected),
            ] {
                let bytes: Vec<_> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
                image::save_buffer(
                    root.join(format!("{tag}.png")),
                    &bytes,
                    1040,
                    640,
                    image::ColorType::Rgb8,
                )
                .unwrap();
            }
        }
    }

    #[test]
    fn u7a_keyboard_actions_prune_and_bulk_detail_on_last_checked() {
        let f = a1_render_tests::fixture();
        wire_selection_callbacks(&f.ui, &f.g);

        let order: Vec<u64> =
            f.g.tasks
                .iter()
                .filter_map(|r| parse_key(r.key.as_str()))
                .collect();
        assert_eq!(order.len(), 3);

        // Down selects first row and updates detail focus.
        f.ui.invoke_list_key_action("down".into(), false);
        assert_eq!(f.ui.get_selected_count(), 1);
        assert!(f.g.selection.borrow().focused.is_some());
        assert_eq!(f.g.selection.borrow().focused, Some(order[0]));

        // Shift+Down extends range over display order.
        f.ui.invoke_list_key_action("down".into(), true);
        assert_eq!(f.ui.get_selected_count(), 2);
        assert_eq!(f.g.selection.borrow().focused, Some(order[1]));

        // Checkbox toggle on third row keeps detail on last-checked.
        f.ui.invoke_toggle_selection(order[2].to_string().into());
        assert_eq!(f.ui.get_selected_count(), 3);
        assert_eq!(f.g.selection.borrow().focused, Some(order[2]));

        // Text filter prunes hidden rows from selection.
        f.ui.set_filter("alpha".into());
        refresh_ui(&f.g);
        assert_eq!(f.ui.get_selected_count(), 1);

        // Clear filter, Select All, then Delete removes all 3 and prunes.
        f.ui.set_filter("".into());
        refresh_ui(&f.g);
        f.ui.invoke_select_all();
        assert_eq!(f.ui.get_selected_count(), 3);
        f.ui.invoke_list_key_action("delete".into(), false);
        f.g.engine.save_settings(f.g.engine.settings()).unwrap();
        refresh_ui(&f.g);
        assert_eq!(f.ui.get_selected_count(), 0);
        assert_eq!(f.g.selection.borrow().focused, None);
    }

    #[test]
    fn u6_no_toolbar_leak_and_storage_single_fill_both_themes() {
        let f = a1_render_tests::fixture();
        let window = test_platform::latest_window();
        window.set_size(slint::PhysicalSize::new(1040, 640));

        // Render Downloads (view 0) vs Settings (view 2) in both Dark (0) and Light (1).
        for theme in [0, 1] {
            f.ui.set_theme_pref(theme);
            f.ui.set_theme_index(theme);
            f.ui.invoke_apply_native_theme();

            f.ui.set_view(0);
            let mut px_dl = vec![slint::Rgb8Pixel::default(); 1040 * 640];
            window.request_redraw();
            assert!(window.draw_if_needed(|r| {
                r.render(&mut px_dl, 1040);
            }));

            f.ui.set_view(2);
            let mut px_set = vec![slint::Rgb8Pixel::default(); 1040 * 640];
            window.request_redraw();
            assert!(window.draw_if_needed(|r| {
                r.render(&mut px_set, 1040);
            }));

            // Switching to Settings removes the toolbar card, so the top-right
            // content band differs from Downloads and matches the view's bg.
            assert_ne!(px_dl, px_set);
        }
        // Switching back to view 0 resets scroll without panicking.
        f.ui.set_view(0);
    }

    /// Settle-until-stable pixel capture (screenshot_evidence discipline):
    /// render frames until two consecutive frames are byte-identical,
    /// bounded at 30 frames, failing loud if the UI never settles. The
    /// behavior assertion stays exact pixel equality of settled frames:
    /// no weakening, no retry-to-green.
    fn settled_pixels(
        window: &Rc<slint::platform::software_renderer::MinimalSoftwareWindow>,
    ) -> Vec<slint::Rgb8Pixel> {
        const W: usize = 1040;
        const H: usize = 640;
        let mut prev = vec![slint::Rgb8Pixel::default(); W * H];
        window.request_redraw();
        assert!(window.draw_if_needed(|r| {
            r.render(&mut prev, W);
        }));
        for _ in 0..30 {
            test_platform::settle_animations();
            let mut next = vec![slint::Rgb8Pixel::default(); W * H];
            window.request_redraw();
            assert!(window.draw_if_needed(|r| {
                r.render(&mut next, W);
            }));
            if prev == next {
                return next;
            }
            prev = next;
        }
        panic!("settled capture: frame never stabilized after 30 renders");
    }

    #[test]
    fn u6_view_switch_resets_settings_scroll() {
        let f = a1_render_tests::fixture();
        let window = test_platform::latest_window();
        window.set_size(slint::PhysicalSize::new(1040, 640));

        f.ui.set_view(2);
        let px_top = settled_pixels(&window);

        // Scroll down inside SettingsView's settings-scroll CinoScrollView.
        window.dispatch_event(slint::platform::WindowEvent::PointerScrolled {
            position: slint::LogicalPosition::new(500.0, 300.0),
            delta_x: 0.0,
            delta_y: -300.0,
        });
        let px_scrolled = settled_pixels(&window);
        assert_ne!(
            px_top, px_scrolled,
            "settings-scroll should scroll before view switch"
        );

        // Switching away and back triggers changed view -> settings-view.reset-scroll().
        f.ui.set_view(0);
        window.request_redraw();
        let mut px_dl = vec![slint::Rgb8Pixel::default(); 1040 * 640];
        let _ = window.draw_if_needed(|r| {
            r.render(&mut px_dl, 1040);
        });
        f.ui.set_view(2);
        window.dispatch_event(slint::platform::WindowEvent::PointerMoved {
            position: slint::LogicalPosition::new(0.0, 0.0),
        });
        let px_reset = settled_pixels(&window);
        assert!(
            px_top == px_reset,
            "changed view must reset settings-scroll to top"
        );
    }

    fn wait_for_settings_theme(engine: &Engine, expected: &str) {
        assert_eq!(engine.settings().theme, expected);
    }

    /// The General page's Color mode control is one segmented row (Follow
    /// Windows | Light | Dark) on the right of the card row under the
    /// theme pictures, at y 410 in a 1040 x 640
    /// window. Segment widths follow the label, so
    /// walk in from the right edge until the click lands the wanted pref
    /// (0 dark, 1 light, 2 follow Windows). Fails if the control is inert.
    fn click_theme_segment(f: &a1_render_tests::Fixture, want_pref: i32) {
        for x in (636..=951).rev().step_by(6) {
            f.click(x as f32, 410.0);
            if f.ui.get_theme_pref() == want_pref {
                return;
            }
        }
        panic!("no Color mode segment set theme-pref {want_pref}");
    }

    #[test]
    fn u5_dark_toggle_control_drives_theme_and_persists() {
        let f = a1_render_tests::fixture();
        wire_appearance_changed(&f.ui, &f.g);
        let window = test_platform::latest_window();
        window.set_size(slint::PhysicalSize::new(1040, 640));

        // Start in Light manual mode (theme-pref = 1, theme-index = 1).
        f.ui.set_view(2);
        f.ui.set_theme_pref(1);
        f.ui.set_theme_index(1);
        f.ui.invoke_apply_native_theme();
        let mut px_before = vec![slint::Rgb8Pixel::default(); 1040 * 640];
        window.request_redraw();
        assert!(window.draw_if_needed(|r| {
            r.render(&mut px_before, 1040);
        }));

        // Pick Dark in the Theme segmented control.
        click_theme_segment(&f, 0);
        assert_eq!(
            f.ui.get_theme_index(),
            0,
            "Dark toggle must switch theme-index to 0"
        );
        assert_eq!(
            f.ui.get_theme_pref(),
            0,
            "Dark toggle must set manual dark pref (0)"
        );
        wait_for_settings_theme(&f.g.engine, "dark");

        let mut px_dark = vec![slint::Rgb8Pixel::default(); 1040 * 640];
        window.request_redraw();
        assert!(window.draw_if_needed(|r| {
            r.render(&mut px_dark, 1040);
        }));
        assert_ne!(px_before, px_dark, "Dark toggle must repaint SettingsView");

        // Pick Light to return to Light manual mode.
        click_theme_segment(&f, 1);
        assert_eq!(
            f.ui.get_theme_index(),
            1,
            "Dark toggle off must switch theme-index to 1"
        );
        assert_eq!(
            f.ui.get_theme_pref(),
            1,
            "Dark toggle off must set manual light pref (1)"
        );
        wait_for_settings_theme(&f.g.engine, "light");
    }

    #[test]
    fn u5_follow_windows_checkbox_control_drives_auto_and_persists() {
        let f = a1_render_tests::fixture();
        wire_appearance_changed(&f.ui, &f.g);
        let window = test_platform::latest_window();
        window.set_size(slint::PhysicalSize::new(1040, 640));

        f.ui.set_view(2);
        f.ui.set_theme_pref(1);
        f.ui.set_theme_index(1);
        f.ui.invoke_apply_native_theme();
        let mut px_dummy = vec![slint::Rgb8Pixel::default(); 1040 * 640];
        window.request_redraw();
        let _ = window.draw_if_needed(|r| {
            r.render(&mut px_dummy, 1040);
        });

        // Pick Follow Windows in the Theme segmented control.
        click_theme_segment(&f, 2);
        assert_eq!(
            f.ui.get_theme_pref(),
            2,
            "Follow Windows ON must set theme-pref to 2"
        );
        wait_for_settings_theme(&f.g.engine, "auto");

        // Picking a manual theme leaves Follow Windows (theme-pref ==
        // theme-index again).
        click_theme_segment(&f, 0);
        assert_eq!(f.ui.get_theme_pref(), 0, "Dark must leave Follow Windows");
        assert_eq!(f.ui.get_theme_index(), 0);
        wait_for_settings_theme(&f.g.engine, "dark");
    }

    #[test]
    fn u5_transition_row1_dark_on_follow_off() {
        let f = a1_render_tests::fixture();
        wire_appearance_changed(&f.ui, &f.g);
        let window = test_platform::latest_window();
        window.set_size(slint::PhysicalSize::new(1040, 640));

        f.ui.set_view(2);
        f.ui.set_theme_pref(1);
        f.ui.set_theme_index(1);
        f.ui.invoke_apply_native_theme();
        let mut px = vec![slint::Rgb8Pixel::default(); 1040 * 640];
        window.request_redraw();
        let _ = window.draw_if_needed(|r| {
            r.render(&mut px, 1040);
        });

        click_theme_segment(&f, 0);
        assert_eq!(f.ui.get_theme_index(), 0);
        assert_eq!(f.ui.get_theme_pref(), 0);
        wait_for_settings_theme(&f.g.engine, "dark");
    }

    #[test]
    fn u5_transition_row2_dark_off_follow_off() {
        let f = a1_render_tests::fixture();
        wire_appearance_changed(&f.ui, &f.g);
        let window = test_platform::latest_window();
        window.set_size(slint::PhysicalSize::new(1040, 640));

        f.ui.set_view(2);
        f.ui.set_theme_pref(0);
        f.ui.set_theme_index(0);
        f.ui.invoke_apply_native_theme();
        let mut px = vec![slint::Rgb8Pixel::default(); 1040 * 640];
        window.request_redraw();
        let _ = window.draw_if_needed(|r| {
            r.render(&mut px, 1040);
        });

        click_theme_segment(&f, 1);
        assert_eq!(f.ui.get_theme_index(), 1);
        assert_eq!(f.ui.get_theme_pref(), 1);
        wait_for_settings_theme(&f.g.engine, "light");
    }

    #[test]
    fn u5_transition_row3_follow_on_os_dark() {
        let f = a1_render_tests::fixture();
        wire_appearance_changed(&f.ui, &f.g);
        let window = test_platform::latest_window();
        window.set_size(slint::PhysicalSize::new(1040, 640));

        f.ui.set_view(2);
        f.ui.set_theme_pref(1);
        f.ui.set_theme_index(1);
        f.ui.invoke_apply_native_theme();
        let mut px = vec![slint::Rgb8Pixel::default(); 1040 * 640];
        window.request_redraw();
        let _ = window.draw_if_needed(|r| {
            r.render(&mut px, 1040);
        });

        click_theme_segment(&f, 2);
        assert_eq!(f.ui.get_theme_pref(), 2);
        wait_for_settings_theme(&f.g.engine, "auto");
        let settings = f.g.engine.settings();

        // Simulate OS Dark signal from win32_theme::install_theme_refresh.
        let _ = resolve_auto_theme_with(&f.ui, &settings, true);
        assert_eq!(
            f.ui.get_theme_index(),
            0,
            "Auto + OS Dark must resolve to Dark (0)"
        );
        assert_eq!(f.ui.get_theme_pref(), 2);
    }

    #[test]
    fn u5_transition_row4_follow_on_os_light() {
        let f = a1_render_tests::fixture();
        wire_appearance_changed(&f.ui, &f.g);
        let window = test_platform::latest_window();
        window.set_size(slint::PhysicalSize::new(1040, 640));

        f.ui.set_view(2);
        f.ui.set_theme_pref(0);
        f.ui.set_theme_index(0);
        f.ui.invoke_apply_native_theme();
        let mut px = vec![slint::Rgb8Pixel::default(); 1040 * 640];
        window.request_redraw();
        let _ = window.draw_if_needed(|r| {
            r.render(&mut px, 1040);
        });

        click_theme_segment(&f, 2);
        assert_eq!(f.ui.get_theme_pref(), 2);
        wait_for_settings_theme(&f.g.engine, "auto");
        let settings = f.g.engine.settings();

        // Simulate OS Light signal from win32_theme::install_theme_refresh.
        let _ = resolve_auto_theme_with(&f.ui, &settings, false);
        assert_eq!(
            f.ui.get_theme_index(),
            1,
            "Auto + OS Light must resolve to Light (1)"
        );
        assert_eq!(f.ui.get_theme_pref(), 2);
    }

    #[test]
    fn auto_language_and_accent_follow_windows_and_are_saved() {
        let f = a1_render_tests::fixture();
        wire_appearance_changed(&f.ui, &f.g);
        let look = |english, accent| cino_ui::prefs::OsLook {
            dark: Some(true),
            english: Some(english),
            accent: Some(accent),
        };
        let accent = || f.ui.global::<crate::Theme>().get_accent();
        let events = f.ui.global::<crate::AppearanceEvents>();
        f.ui.set_accent_index(1);
        f.ui.set_language_index(0);
        f.ui.invoke_apply_native_theme();
        let green = accent();

        // Windows values alone change nothing for a choice made by hand.
        crate::look::set_os_look(&f.ui, look(false, [9, 105, 218]));
        f.ui.invoke_os_look_changed();
        assert_eq!((f.ui.get_language_index(), accent()), (0, green));

        events.set_auto_language(true);
        events.set_auto_accent(true);
        f.ui.invoke_appearance_changed();
        // Cinder burns in the flame nearest to the colour of Windows.
        let material = f.ui.global::<crate::Material>();
        let blue = accent();
        assert_eq!((f.ui.get_language_index(), material.get_burning()), (1, 3));
        assert_eq!(blue, material.invoke_flame_fill(3));
        let saved = f.g.engine.settings();
        assert_eq!(
            (saved.language.as_str(), saved.accent.as_str()),
            ("auto", "auto")
        );

        // Windows changes both while UDM runs.
        crate::look::set_os_look(&f.ui, look(true, [113, 65, 187]));
        f.ui.invoke_os_look_changed();
        let violet = material.invoke_flame_fill(4);
        assert_eq!((f.ui.get_language_index(), accent()), (0, violet));
        assert_eq!(f.g.engine.settings().language, "auto");

        // Back to a choice of one's own.
        events.set_auto_language(false);
        events.set_auto_accent(false);
        f.ui.set_language_index(1);
        f.ui.invoke_appearance_changed();
        assert_eq!((f.ui.get_language_index(), accent()), (1, green));
        let saved = f.g.engine.settings();
        assert_eq!(
            (saved.language.as_str(), saved.accent.as_str()),
            ("vi", "green")
        );
    }

    #[test]
    fn classic_has_its_own_accent_and_lists() {
        let f = a1_render_tests::fixture();
        wire_appearance_changed(&f.ui, &f.g);
        let mut settings = f.g.engine.settings();
        settings.accent = "green".into();
        settings.classic_accent = "purple".into();
        settings.theme_name = "classic".into();
        f.g.engine.update_settings(settings.clone()).unwrap();
        push_settings_to_ui(&f.ui, &settings, None);
        assert_eq!((f.ui.get_accent_index(), f.ui.get_other_accent()), (4, 1));
        assert_eq!(f.ui.get_library(), LIBRARY_ALL);
        refresh(&f.g);
        let page = f.ui.global::<crate::ClassicPage>();
        assert_eq!(page.get_total(), f.ids.len().to_string());

        // Another accent is the one of Classic only.
        f.ui.set_accent_index(3);
        f.ui.invoke_appearance_changed();
        let saved = f.g.engine.settings();
        assert_eq!(
            (saved.accent.as_str(), saved.classic_accent.as_str()),
            ("green", "pink")
        );
        for (index, name) in [(0, "azure"), (5, "aqua")] {
            f.ui.set_accent_index(index);
            f.ui.invoke_appearance_changed();
            assert_eq!(f.g.engine.settings().classic_accent, name);
            push_settings_to_ui(&f.ui, &f.g.engine.settings(), None);
            assert_eq!(f.ui.get_accent_index(), index);
        }
        f.ui.set_accent_index(3);
        f.ui.invoke_appearance_changed();

        // One file fills the panel, none or two empty it.
        for (chosen, shown) in [(1, true), (2, false), (0, false), (1, true)] {
            f.g.selection.borrow_mut().selected = f.ids.iter().take(chosen).copied().collect();
            refresh(&f.g);
            assert_eq!(page.get_shown(), shown, "{chosen}");
        }
        assert!(!page.get_file().name.is_empty() && !page.get_folder().is_empty());

        // The other themes have no such list.
        f.ui.set_library(LIBRARY_UNFINISHED);
        settings = f.g.engine.settings();
        settings.theme_name = "paper".into();
        push_settings_to_ui(&f.ui, &settings, None);
        assert_eq!(f.ui.get_library(), LIBRARY_NOW);
        assert_eq!((f.ui.get_accent_index(), f.ui.get_other_accent()), (1, 3));
    }

    #[test]
    fn u5_live_auto_os_flip_repaints_while_custom_ignores_os_flip() {
        let f = a1_render_tests::fixture();
        wire_appearance_changed(&f.ui, &f.g);
        let window = test_platform::latest_window();
        window.set_size(slint::PhysicalSize::new(1040, 640));
        f.ui.set_view(2);

        // Enable Follow Windows (Auto).
        let mut auto_settings = f.g.engine.settings();
        auto_settings.theme = "auto".into();
        f.g.engine.update_settings(auto_settings.clone()).unwrap();
        f.ui.set_theme_pref(2);

        assert!(resolve_auto_theme_with(&f.ui, &auto_settings, true));
        assert_eq!(f.ui.get_theme_index(), 0);
        let mut px_dark = vec![slint::Rgb8Pixel::default(); 1040 * 640];
        assert!(window.draw_if_needed(|r| {
            r.render(&mut px_dark, 1040);
        }));

        // Live OS flip Dark -> Light updates state + requests redraw + repaints.
        assert!(resolve_auto_theme_with(&f.ui, &auto_settings, false));
        assert_eq!(f.ui.get_theme_index(), 1);
        let mut px_light = vec![slint::Rgb8Pixel::default(); 1040 * 640];
        assert!(window.draw_if_needed(|r| {
            r.render(&mut px_light, 1040);
        }));
        assert_ne!(
            px_dark, px_light,
            "OS flip while Follow Windows is on must repaint"
        );

        // Switch to Custom (Follow Windows off: manual dark) -> OS flip is ignored.
        let mut custom_settings = f.g.engine.settings();
        custom_settings.theme = "dark".into();
        f.g.engine.update_settings(custom_settings.clone()).unwrap();
        f.ui.set_theme_pref(0);
        f.ui.set_theme_index(0);
        f.ui.invoke_apply_native_theme();
        assert!(
            !resolve_auto_theme_with(&f.ui, &custom_settings, false),
            "Custom mode must ignore OS Light flip"
        );
        assert_eq!(f.ui.get_theme_index(), 0);
    }

    #[test]
    fn u5_hidden_window_restore_resolves_os_theme() {
        let f = a1_render_tests::fixture();
        let mut settings = f.g.engine.settings();
        settings.theme = "auto".into();
        f.g.engine.save_settings(settings.clone()).unwrap();
        f.ui.set_theme_pref(2);
        // Simulate stale theme-index while hidden, then restore.
        let expected = if os_prefers_dark() { 0 } else { 1 };
        f.ui.set_theme_index(1 - expected);
        f.ui.window().hide().unwrap();
        show_main_window(&f.g);
        assert_eq!(
            f.ui.get_theme_index(),
            expected,
            "Restoring a hidden window under Auto must resolve the current OS theme"
        );
    }

    #[test]
    fn u5_settings_renders_460px_and_default_dark_light() {
        let f = a1_render_tests::fixture();
        let window = test_platform::latest_window();
        f.ui.set_view(2);

        for theme in [0, 1] {
            f.ui.set_theme_pref(theme);
            f.ui.set_theme_index(theme);
            f.ui.invoke_apply_native_theme();
            for (w, h) in [(460u32, 720u32), (1040u32, 640u32)] {
                window.set_size(slint::PhysicalSize::new(w, h));
                window.request_redraw();
                let mut px = vec![slint::Rgb8Pixel::default(); (w * h) as usize];
                assert!(
                    window.draw_if_needed(|r| {
                        r.render(&mut px, w as usize);
                    }),
                    "SettingsView failed to render at {w}x{h} theme={theme}"
                );
            }
        }
    }

    #[test]
    fn u7b_clamp_bounds_on_downloads_viewport() {
        let f = a1_render_tests::fixture();
        let window = test_platform::latest_window();
        window.set_size(slint::PhysicalSize::new(1040, 640));
        f.ui.set_view(0);

        for i in 0..16 {
            f.g.engine
                .add(
                    AddRequest::new(&format!("http://127.0.0.1:9/u7b-{i:02}.bin"))
                        .start_paused(true),
                )
                .unwrap();
        }
        refresh_ui(&f.g);
        let mut px = vec![slint::Rgb8Pixel::default(); 1040 * 640];
        window.request_redraw();
        assert!(window.draw_if_needed(|r| {
            r.render(&mut px, 1040);
        }));

        // Scroll horizontally and vertically, then shrink/delete so viewport would be out of bounds.
        window.dispatch_event(slint::platform::WindowEvent::PointerScrolled {
            position: slint::LogicalPosition::new(500.0, 320.0),
            delta_x: -400.0,
            delta_y: -900.0,
        });
        let mut px2 = vec![slint::Rgb8Pixel::default(); 1040 * 640];
        window.request_redraw();
        let _ = window.draw_if_needed(|r| {
            r.render(&mut px2, 1040);
        });

        // Remove all added tasks except 1 so content-height shrinks below scroll offset.
        for s in f.g.engine.snapshot().into_iter().skip(1) {
            let _ = f.g.engine.remove(s.id, false);
        }
        refresh_ui(&f.g);
        assert!(
            !f.ui.get_table_needs_scroll_clamp(),
            "refresh_ui must clamp downloads viewport back into bounds"
        );
        // Header-excluded whole-row count at 1040x640 (72px row height) is < 10.
        let vrows = f.ui.get_table_visible_row_count();
        assert!(
            vrows >= 1 && vrows < 10,
            "unexpected visible_row_count={vrows}"
        );
    }

    #[test]
    fn u7b_pagedown_steps_by_visible_rows_and_clamps() {
        let f = a1_render_tests::fixture();
        wire_list_key_action(&f.ui, &f.g);
        let gc = f.g.clone();
        f.ui.on_row_clicked(move |key, ctrl, shift| {
            if let Some(id) = parse_key(key.as_str()) {
                let order: Vec<u64> = gc
                    .tasks
                    .iter()
                    .filter_map(|row| parse_key(row.key.as_str()))
                    .collect();
                gc.selection.borrow_mut().click(id, ctrl, shift, &order);
                refresh(&gc);
            }
        });

        let window = test_platform::latest_window();
        window.set_size(slint::PhysicalSize::new(1040, 640));
        f.ui.set_view(0);

        for i in 0..17 {
            f.g.engine
                .add(
                    AddRequest::new(&format!("http://127.0.0.1:9/pg-{i:02}.bin"))
                        .start_paused(true),
                )
                .unwrap();
        }
        refresh_ui(&f.g);

        let mut px_top = vec![slint::Rgb8Pixel::default(); 1040 * 640];
        window.request_redraw();
        assert!(window.draw_if_needed(|r| {
            r.render(&mut px_top, 1040);
        }));

        // Click the first row to focus the downloads list-scope and select row 0.
        f.click(350.0, 165.0);
        let mut px_selected = vec![slint::Rgb8Pixel::default(); 1040 * 640];
        window.request_redraw();
        let _ = window.draw_if_needed(|r| {
            r.render(&mut px_selected, 1040);
        });
        let vrows = f.ui.get_table_visible_row_count() as usize;
        assert!(
            vrows >= 1 && vrows < 10,
            "visible_row_count={vrows} should be < 10"
        );

        let order: Vec<u64> =
            f.g.tasks
                .iter()
                .filter_map(|row| parse_key(row.key.as_str()))
                .collect();
        assert_eq!(f.g.selection.borrow().focused, Some(order[0]));

        // Press PageDown: selection cursor moves by visible_row_count, AND list scrolls.
        window.dispatch_event(slint::platform::WindowEvent::KeyPressed {
            text: slint::platform::Key::PageDown.into(),
        });
        window.dispatch_event(slint::platform::WindowEvent::KeyReleased {
            text: slint::platform::Key::PageDown.into(),
        });

        let expected_idx = vrows.min(order.len() - 1);
        assert_eq!(
            f.g.selection.borrow().focused,
            Some(order[expected_idx]),
            "PageDown must advance selection by visible_row_count ({vrows}), not hardcoded 10"
        );

        let mut px_pg1 = vec![slint::Rgb8Pixel::default(); 1040 * 640];
        window.request_redraw();
        assert!(window.draw_if_needed(|r| {
            r.render(&mut px_pg1, 1040);
        }));
        assert_ne!(px_top, px_pg1, "PageDown must scroll the downloads list");

        // Repeated PageDown clamps cleanly at the bottom without out-of-bounds scroll.
        for _ in 0..12 {
            window.dispatch_event(slint::platform::WindowEvent::KeyPressed {
                text: slint::platform::Key::PageDown.into(),
            });
            window.dispatch_event(slint::platform::WindowEvent::KeyReleased {
                text: slint::platform::Key::PageDown.into(),
            });
        }
        assert_eq!(f.g.selection.borrow().focused, Some(*order.last().unwrap()));
        assert!(!f.ui.get_table_needs_scroll_clamp());
    }

    #[test]
    fn u7b_empty_state_min_one_row_and_renders_460_and_default_dark_light() {
        let f = a1_render_tests::fixture();
        let window = test_platform::latest_window();
        f.ui.set_view(0);

        // Render non-empty first at 1040x640 light for comparison.
        window.set_size(slint::PhysicalSize::new(1040, 640));
        let mut px_nonempty = vec![slint::Rgb8Pixel::default(); 1040 * 640];
        window.request_redraw();
        assert!(window.draw_if_needed(|r| {
            r.render(&mut px_nonempty, 1040);
        }));

        // Clear tasks -> empty state shows empty hint and min-one-row floor holds.
        f.g.tasks.clear();
        f.ui.set_selected_count(0);
        f.ui.invoke_clamp_table_scroll();
        assert_eq!(f.g.tasks.row_count(), 0);

        // Even at a tiny height (200px), visible_row_count is floored to 1 (min-one-row).
        window.set_size(slint::PhysicalSize::new(460, 200));
        let mut px_tiny = vec![slint::Rgb8Pixel::default(); 460 * 200];
        window.request_redraw();
        assert!(window.draw_if_needed(|r| {
            r.render(&mut px_tiny, 460);
        }));
        assert_eq!(f.ui.get_table_visible_row_count(), 1);
        assert!(!f.ui.get_table_needs_scroll_clamp());

        // Render empty DownloadsView at 460px + default width (1040px) in Dark (0) and Light (1).
        for theme in [0, 1] {
            f.ui.set_theme_pref(theme);
            f.ui.set_theme_index(theme);
            f.ui.invoke_apply_native_theme();
            for (w, h) in [(460u32, 720u32), (1040u32, 640u32)] {
                window.set_size(slint::PhysicalSize::new(w, h));
                window.request_redraw();
                let mut px = vec![slint::Rgb8Pixel::default(); (w * h) as usize];
                assert!(
                    window.draw_if_needed(|r| {
                        r.render(&mut px, w as usize);
                    }),
                    "Empty DownloadsView failed to render at {w}x{h} theme={theme}"
                );
                if theme == 1 && w == 1040 && h == 640 {
                    assert_ne!(
                        px, px_nonempty,
                        "Empty state hint must differ from populated list"
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod repaint_guard_tests {
    use super::*;
    use slint::ComponentHandle;

    fn drain_repaint_guard(g: &Rc<Gui>) {
        for _ in 0..10 {
            repaint_guard(g);
            if *g.repaint_pulses.borrow() == 0 {
                break;
            }
        }
    }

    #[test]
    fn restore_pulse_burst_ends_at_rest_on_every_arm() {
        test_platform::install();
        let ui = AppWindow::new().unwrap();
        let fixture = behavior_support::engine_fixture("repaint-guard");
        let g = gui_for_test_with_ui(fixture.engine.clone(), None, ui.as_weak());
        ui.set_repaint_pulse(false);
        arm_repaint(&g);
        drain_repaint_guard(&g);
        assert_eq!(*g.repaint_pulses.borrow(), 0);
        assert!(
            !ui.get_repaint_pulse(),
            "first restore pulse burst must end on the rest brush"
        );
        arm_repaint(&g);
        drain_repaint_guard(&g);
        assert_eq!(*g.repaint_pulses.borrow(), 0);
        assert!(
            !ui.get_repaint_pulse(),
            "second restore pulse burst must also end on the rest brush"
        );
    }

    #[test]
    fn rearm_mid_burst_still_ends_at_rest() {
        test_platform::install();
        let ui = AppWindow::new().unwrap();
        let fixture = behavior_support::engine_fixture("repaint-guard-midburst");
        let g = gui_for_test_with_ui(fixture.engine.clone(), None, ui.as_weak());
        ui.set_repaint_pulse(false);
        arm_repaint(&g);
        repaint_guard(&g);
        assert!(ui.get_repaint_pulse());
        assert_eq!(*g.repaint_pulses.borrow(), 3);
        arm_repaint(&g);
        assert_eq!(*g.repaint_pulses.borrow(), 5);
        drain_repaint_guard(&g);
        assert_eq!(*g.repaint_pulses.borrow(), 0);
        assert!(
            !ui.get_repaint_pulse(),
            "a mid-burst re-arm must add the extra flip back to rest"
        );
    }
}
#[cfg(test)]
mod tray_cycle_tests {
    use super::{WindowOp, MINIMIZE_TO_TRAY_OPS, SHOW_FROM_TRAY_OPS};

    /// Minimal Windows window-state model for the tray cycle:
    /// showing an iconic window does not restore it, and restoring
    /// a hidden window does not clear its iconic state.
    #[derive(Clone, Copy, Debug)]
    struct Model {
        visible: bool,
        minimized: bool,
    }

    impl Model {
        fn apply(&mut self, ops: &[WindowOp]) {
            for op in ops {
                match op {
                    WindowOp::Show => self.visible = true,
                    WindowOp::Hide => self.visible = false,
                    WindowOp::Restore => {
                        // SetWindowPos + SWP_SHOWWINDOW: surfaces the
                        // window at the stored rect, iconic cleared.
                        self.visible = true;
                        self.minimized = false;
                    }
                }
            }
        }
        fn shown(&self) -> bool {
            self.visible && !self.minimized
        }
    }

    #[test]
    fn show_ops_restore_before_show() {
        // L4 regression pin (r3): restore BEFORE Slint show. Showing
        // a hidden-while-iconic window first surfaces it at the
        // iconic rect and clobbers rcNormalPosition to the sentinel,
        // after which placement restore is a no-op (Sona r2 FAIL
        // 0/3, rescue fired 6 s with zero movement). Restore is
        // SetWindowPos(stored rect, SWP_SHOWWINDOW).
        assert_eq!(SHOW_FROM_TRAY_OPS, [WindowOp::Restore, WindowOp::Show]);
        assert_eq!(MINIMIZE_TO_TRAY_OPS, [WindowOp::Hide]);
    }

    #[test]
    fn minimize_to_tray_hide_show_cycle_repeats() {
        // Window open, minimise-to-tray on. Each round: user
        // minimises (taskbar/tray click), the poll converts it to a
        // tray hide, then the user clicks again to show.
        let mut w = Model {
            visible: true,
            minimized: false,
        };
        for round in 0..3 {
            w.minimized = true; // user minimise
            w.apply(&MINIMIZE_TO_TRAY_OPS);
            assert!(!w.shown(), "round {round}: hidden after minimise");
            w.apply(&SHOW_FROM_TRAY_OPS);
            assert!(w.shown(), "round {round}: shown again after click");
        }
    }
}

#[cfg(test)]
mod first_frame_theme_tests {
    use super::*;

    /// The production theme funnel hands the scene's own Theme.window-bg
    /// (light #f3f3f3, dark #202020: the Windows 11 surfaces of cino-ui
    /// 0.6.0) to the first-frame paint, so the next window shown starts
    /// in the theme color, never black.
    #[test]
    fn theme_funnel_sets_the_first_frame_color_from_the_scene() {
        test_platform::install();
        let ui = AppWindow::new().unwrap();
        for (theme, want) in [
            ("light", 0x00f3_f3f3),
            ("dark", 0x0020_2020),
            ("light", 0x00f3_f3f3),
        ] {
            let settings = Settings {
                theme: theme.into(),
                ..Settings::default()
            };
            push_settings_to_ui(&ui, &settings, None);
            assert_eq!(
                crate::first_frame::background(),
                want,
                "{theme}: first-frame color must be Theme.window-bg"
            );
        }
    }
}

#[cfg(test)]
#[path = "queue_page_tests.rs"]
mod queue_page_tests;
