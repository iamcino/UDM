//! A1 manual detail windows: an explicit **Show details** command on one
//! selected task.
//!
//! Identity is a task id, held in [`crate::parity::detail_book::ManualBook`].
//! This module never touches the browser association book, never forges a
//! `(caller, tx)` pair and never queries the integration coordinator. Rendering,
//! placement, appearance and the restore-repaint pulse are the shared code the
//! browser detail window already uses; only the bookkeeping is separate.
//!
//! Contracts kept from the browser window: the poll repaints but never moves or
//! focuses; a refused click stores its message on the slot and leaves the
//! painted state on the snapshot; a closed window is retired, not reused, and
//! comes back only from a new explicit command. A task id that leaves the
//! snapshot keeps its window and renders "Task no longer in list".

use std::rc::Rc;

use slint::ComponentHandle;

use usagi::engine::TaskSnapshot;

use crate::detail_assoc::{
    decide_transport_for_id, manual_view_model, DetailIdentity, DetailModel, TransportCall,
    TransportRequest,
};
use crate::detail_window::{apply_model, folder_outcome, native_window_settled, RestorePulse};
use crate::integration_dialog::{
    appearance_pending, apply_placement, native_size_settled, MonitorSnap, NativeSize,
};
use crate::parity::detail_book::ManualBook;
use crate::state::{
    category_label_for, refresh_ui, run_task_verb, show_main_window, show_toast, Gui, TaskVerb,
};

pub struct ManualSession {
    pub book: ManualBook,
    windows: Vec<ManualWindow>,
    /// Hidden windows the user already closed, kept so a close callback does
    /// not drop the component it is running on. Never shown again.
    retired: Vec<Rc<crate::DetailWindow>>,
    next_cascade: u32,
}

impl Default for ManualSession {
    fn default() -> Self {
        ManualSession {
            book: ManualBook::new(),
            windows: Vec::new(),
            retired: Vec::new(),
            next_cascade: 0,
        }
    }
}

struct ManualWindow {
    task_id: u64,
    window: Rc<crate::DetailWindow>,
    monitor: MonitorSnap,
    cascade_index: u32,
    placed: bool,
    appearance_applied: bool,
    pulse: RestorePulse,
}

/// Open (or focus) the manual detail window for one task. The command guard in
/// `state::invoke_command` has already refused anything but a single selected
/// task that is present in the snapshot.
pub fn open(g: &Rc<Gui>, task_id: u64) {
    let snapshots = g.engine.snapshot();
    let Some(snapshot) = snapshots.iter().find(|snapshot| snapshot.id == task_id) else {
        return;
    };
    let url = snapshot.url.clone();
    let filename = crate::state::display_name(snapshot);
    let already_open = {
        let mut session = g.manual_detail.borrow_mut();
        !session.book.open(task_id, &filename, &url)
    };
    if already_open {
        focus_existing(g, task_id);
        return;
    }
    let monitor = crate::integration_dialog::presentation_target().1;
    let created = match crate::DetailWindow::new() {
        Ok(window) => window,
        Err(error) => {
            tracing::error!(%error, task_id, "manual detail window: cannot create the window");
            g.manual_detail.borrow_mut().book.close(task_id);
            return;
        }
    };
    created
        .global::<crate::I18n>()
        .on_translate(|text, language| {
            if language == 1 {
                crate::i18n::vi(text.as_str()).into()
            } else {
                text
            }
        });
    crate::land::wire_pictures(&created.global());
    let weak = Rc::downgrade(g);
    created.window().on_close_requested(move || {
        if let Some(g) = weak.upgrade() {
            // HideWindow performs the hide. Do not hide again here.
            close(&g, task_id, false);
        }
        slint::CloseRequestResponse::HideWindow
    });
    let weak = Rc::downgrade(g);
    created.on_close_window(move || {
        if let Some(g) = weak.upgrade() {
            close(&g, task_id, true);
        }
    });
    crate::wire_fixed_dialog_chrome_ops!(created, g);
    wire_transport(&created, g, task_id);
    let window = Rc::new(created);
    let cascade_index = {
        let mut session = g.manual_detail.borrow_mut();
        let index = session.next_cascade;
        session.next_cascade = session.next_cascade.saturating_add(1);
        session.windows.push(ManualWindow {
            task_id,
            window: Rc::clone(&window),
            monitor,
            cascade_index: index,
            placed: false,
            appearance_applied: false,
            pulse: RestorePulse::default(),
        });
        index
    };
    paint_open(g, &snapshots);
    let _ = window.show();
    present(g, task_id);
    tracing::info!(
        task_id,
        cascade = cascade_index,
        "manual detail window opened"
    );
}

/// Poll path. Repaints every open manual window from the shared snapshot.
/// Does not query the coordinator, does not move, does not focus.
pub fn sync(g: &Rc<Gui>, snapshots: &[TaskSnapshot]) {
    if g.manual_detail.borrow().windows.is_empty() {
        return;
    }
    paint_open(g, snapshots);
}

fn wire_transport(window: &crate::DetailWindow, g: &Rc<Gui>, task_id: u64) {
    let weak = Rc::downgrade(g);
    window.on_pause(move || {
        if let Some(g) = weak.upgrade() {
            transport_clicked(&g, task_id, TransportRequest::Pause);
        }
    });
    let weak = Rc::downgrade(g);
    window.on_resume_or_retry(move || {
        if let Some(g) = weak.upgrade() {
            transport_clicked(&g, task_id, TransportRequest::ResumeOrRetry);
        }
    });
    let weak = Rc::downgrade(g);
    window.on_cancel(move || {
        if let Some(g) = weak.upgrade() {
            transport_clicked(&g, task_id, TransportRequest::Cancel);
        }
    });
    let weak = Rc::downgrade(g);
    window.on_open_folder(move || {
        if let Some(g) = weak.upgrade() {
            transport_clicked(&g, task_id, TransportRequest::OpenFolder);
        }
    });
    let weak = Rc::downgrade(g);
    window.on_open_file(move || {
        if let Some(g) = weak.upgrade() {
            transport_clicked(&g, task_id, TransportRequest::OpenFile);
        }
    });
    let weak = Rc::downgrade(g);
    window.on_open_udm(move || {
        if let Some(g) = weak.upgrade() {
            show_main_window(&g);
        }
    });
}

/// Run one click through the toolbar's handlers, under the same predicate the
/// browser detail window uses. A rejection is stored on the slot and toasted;
/// it does not flip the painted state.
fn transport_clicked(g: &Rc<Gui>, task_id: u64, request: TransportRequest) {
    if !g.manual_detail.borrow().book.is_open(task_id) {
        return;
    }
    let snapshots = g.engine.snapshot();
    let snapshot = snapshots.iter().find(|snapshot| snapshot.id == task_id);
    let decision = decide_transport_for_id(task_id, snapshot, request);
    if let Some(message) = decision.error {
        g.manual_detail
            .borrow_mut()
            .book
            .set_action_error(task_id, message);
        show_toast(g, message.to_string(), true);
        refresh_ui(g);
        return;
    }
    let Some(call) = decision.call else {
        refresh_ui(g);
        return;
    };
    let outcome = match call {
        TransportCall::Pause => run_task_verb(g, task_id, TaskVerb::Pause),
        TransportCall::Resume => run_task_verb(g, task_id, TaskVerb::Resume),
        TransportCall::Cancel => run_task_verb(g, task_id, TaskVerb::Cancel),
        TransportCall::Retry => run_task_verb(g, task_id, TaskVerb::Retry),
        TransportCall::OpenFolder => folder_outcome(g, task_id),
        TransportCall::OpenFile => crate::detail_window::file_outcome(g, task_id),
    };
    match outcome {
        Ok(()) => {
            g.manual_detail
                .borrow_mut()
                .book
                .clear_action_error(task_id);
        }
        Err(message) => {
            g.manual_detail
                .borrow_mut()
                .book
                .set_action_error(task_id, &message);
        }
    }
    refresh_ui(g);
}

fn close(g: &Gui, task_id: u64, hide: bool) {
    let removed = {
        let mut session = g.manual_detail.borrow_mut();
        if !session.book.close(task_id) {
            return;
        }
        session
            .windows
            .iter()
            .position(|live| live.task_id == task_id)
            .map(|index| session.windows.remove(index))
    };
    let Some(live) = removed else {
        return;
    };
    if hide {
        let _ = live.window.hide();
    }
    g.manual_detail.borrow_mut().retired.push(live.window);
    tracing::info!(task_id, "manual detail window closed by the user");
}

/// A second Show details for an open task focuses that window. It is an
/// explicit user command, so focusing is allowed; it is not a new presentation
/// and does not change position.
fn focus_existing(g: &Gui, task_id: u64) {
    let window = {
        let session = g.manual_detail.borrow();
        session
            .windows
            .iter()
            .find(|live| live.task_id == task_id)
            .map(|live| Rc::clone(&live.window))
    };
    let Some(window) = window else {
        return;
    };
    use slint::winit_030::WinitWindowAccessor;
    let _ = window.window().with_winit_window(|winit_window| {
        winit_window.focus_window();
    });
    window.invoke_grab_focus();
}

fn present(g: &Rc<Gui>, task_id: u64) {
    let settled = {
        let session = g.manual_detail.borrow();
        let Some(live) = session.windows.iter().find(|live| live.task_id == task_id) else {
            return;
        };
        native_window_settled(live.window.as_ref())
    };
    if settled {
        place_window(g, task_id);
    } else {
        defer_present(g, task_id);
    }
}

/// The winit backend materialises the native window only once the event loop
/// runs, so the first placement may have to wait for it. One continuation,
/// like the browser window's; it never re-places an already placed window.
fn defer_present(g: &Rc<Gui>, task_id: u64) {
    let window = {
        let session = g.manual_detail.borrow();
        let Some(live) = session.windows.iter().find(|live| live.task_id == task_id) else {
            return;
        };
        Rc::clone(&live.window)
    };
    let weak = window.as_weak();
    let gui = Rc::downgrade(g);
    if let Err(error) = slint::spawn_local(async move {
        let Some(window) = weak.upgrade() else {
            return;
        };
        let ready = {
            use slint::winit_030::WinitWindowAccessor;
            window.window().winit_window().await.is_ok()
        };
        if !ready {
            tracing::error!(
                task_id,
                "manual detail window: presentation continuation lost the native window"
            );
            return;
        }
        let Some(g) = gui.upgrade() else {
            return;
        };
        let pending = {
            let session = g.manual_detail.borrow();
            session
                .windows
                .iter()
                .find(|live| live.task_id == task_id)
                .map(|live| !live.placed)
                .unwrap_or(false)
        };
        if pending {
            place_window(&g, task_id);
        }
    }) {
        tracing::error!(%error, task_id, "manual detail window: the presentation continuation was not scheduled");
    }
}

fn place_window(g: &Gui, task_id: u64) {
    let (window, monitor, cascade_index) = {
        let session = g.manual_detail.borrow();
        let Some(live) = session.windows.iter().find(|live| live.task_id == task_id) else {
            return;
        };
        (Rc::clone(&live.window), live.monitor, live.cascade_index)
    };
    use slint::winit_030::WinitWindowAccessor;
    let placed = window.window().with_winit_window(|winit_window| {
        let inner = winit_window.inner_size();
        let outer = winit_window.outer_size();
        let native = if native_size_settled(inner.width, inner.height, outer.width, outer.height) {
            NativeSize {
                inner_width: inner.width,
                inner_height: inner.height,
                outer_width: outer.width,
                outer_height: outer.height,
            }
        } else {
            NativeSize {
                inner_width: 0,
                inner_height: 0,
                outer_width: 0,
                outer_height: 0,
            }
        };
        let placed = crate::detail_assoc::detail_placement(
            &monitor,
            native,
            cascade_index,
            window.get_fit_height(),
        );
        apply_placement(winit_window, placed);
        winit_window.focus_window();
        placed
    });
    if let Some(placed) = placed {
        window.invoke_grab_focus();
        if let Some(live) = g
            .manual_detail
            .borrow_mut()
            .windows
            .iter_mut()
            .find(|live| live.task_id == task_id)
        {
            live.placed = true;
        }
        tracing::info!(
            task_id,
            x = placed.x,
            y = placed.y,
            "manual detail window placed once"
        );
    }
}

fn paint_open(g: &Gui, snapshots: &[TaskSnapshot]) {
    sample_repaint_pulses(g);
    let lang =
        g.ui.upgrade()
            .map(|ui| ui.get_language_index())
            .unwrap_or(0);
    let theme = g.ui.upgrade().map(|ui| ui.get_theme_index()).unwrap_or(0);
    let accent = g.ui.upgrade().map(|ui| ui.get_accent_index()).unwrap_or(0);
    let family = g.ui.upgrade().map(|ui| ui.get_theme_family()).unwrap_or(0);
    let frosted = g.ui.upgrade().map(|ui| ui.get_theme_frosted()).unwrap_or(false);
    let vietnamese = lang == 1;
    let rules = g.engine.settings().category_rules();
    let jobs: Vec<PaintJob> = {
        let session = g.manual_detail.borrow();
        session
            .windows
            .iter()
            .filter_map(|live| {
                let slot = session.book.slot(live.task_id)?;
                let identity = DetailIdentity {
                    filename: &slot.filename,
                    url: &slot.url,
                    action_error: &slot.action_error,
                };
                let snapshot = snapshots
                    .iter()
                    .find(|snapshot| snapshot.id == live.task_id);
                let category = snapshot
                    .map(|snapshot| {
                        let name = if snapshot.filename.is_empty() {
                            slot.filename.as_str()
                        } else {
                            snapshot.filename.as_str()
                        };
                        category_label_for(name, &rules, vietnamese)
                    })
                    .unwrap_or_default();
                let model =
                    manual_view_model(live.task_id, &identity, snapshot, &category, vietnamese);
                let differs = live.window.get_language_index() != lang
                    || live.window.get_theme_index() != theme
                    || live.window.get_accent_index() != accent
                    || live.window.get_theme_family() != family
                    || live.window.get_theme_frosted() != frosted;
                Some(PaintJob {
                    task_id: live.task_id,
                    window: Rc::clone(&live.window),
                    model,
                    apply_appearance: appearance_pending(live.appearance_applied, differs),
                    lang,
                    theme,
                    accent,
                    family,
                    frosted,
                })
            })
            .collect()
    };
    let main_ui = g.ui.upgrade();
    for job in &jobs {
        if job.apply_appearance {
            job.window.set_language_index(job.lang);
            job.window.set_theme_index(job.theme);
            job.window.set_accent_index(job.accent);
            job.window.set_theme_family(job.family);
            job.window.set_theme_frosted(job.frosted);
            job.window.invoke_apply_appearance();
            crate::kit_frame::apply_window_backdrop(
                job.window.window(),
                job.family,
                job.frosted,
                job.theme == 0,
            );
        }
        if let Some(ref main_ui) = main_ui {
            crate::kit_frame::sync_kit_theme(
                &main_ui.global::<crate::Theme>(),
                &job.window.global::<crate::Theme>(),
            );
            crate::glyphs::dress(&job.window.global(), &job.window.global(), &job.window.global(), &job.window.global());
        }
        apply_model(&job.window, &job.model);
        let parts = crate::land::parts_text(&g.engine.parts(job.task_id));
        job.window.set_parts(parts.as_str().into());
    }
    if jobs.iter().any(|job| job.apply_appearance) {
        let mut session = g.manual_detail.borrow_mut();
        for job in &jobs {
            if !job.apply_appearance {
                continue;
            }
            if let Some(live) = session
                .windows
                .iter_mut()
                .find(|live| live.task_id == job.task_id)
            {
                live.appearance_applied = true;
            }
        }
    }
}

/// Sample every open manual window on the existing poll, exactly as the
/// browser session does: pulses are never spent while minimized.
fn sample_repaint_pulses(g: &Gui) {
    let mut session = g.manual_detail.borrow_mut();
    for live in &mut session.windows {
        let minimized = live.window.window().is_minimized();
        if let Some(pulse) = live.pulse.sample(minimized) {
            live.window.set_repaint_pulse(pulse);
            live.window.window().request_redraw();
        }
    }
}

struct PaintJob {
    task_id: u64,
    window: Rc<crate::DetailWindow>,
    model: DetailModel,
    apply_appearance: bool,
    lang: i32,
    theme: i32,
    accent: i32,
    family: i32,
    frosted: bool,
}
