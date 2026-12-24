//! A5 quick-add draft dialog: one reviewed intake window opened by the
//! Tasks > Add URL command or the toolbar Add Download button.
//!
//! Contracts: one draft at a time (a second open focuses, never stacks);
//! the poll repaints but never moves or focuses; Download with an
//! existing task for the same URL opens the in-window duplicate review
//! and nothing is admitted until the user answers (DLG1 Q1=B: no Later
//! paused path; GA3 - no queue association, `integration_tx` never set);
//! Preview reads metadata through `NetStack::probe` and never payload
//! (GA4); size/type chips stay hidden until Preview resolves and the
//! prefilled file name (last non-empty URL segment) is only overwritten
//! by Preview while the user has not edited it; the remember checkbox
//! (Q3) opens unchecked, is non-sticky, and persists only on checked +
//! Download to the category selected at commit; an admission failure
//! keeps the window, the draft and the real error. Ids stay u64 in
//! Rust and travel to Slint as decimal strings.

use std::panic::AssertUnwindSafe;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use usagi::util;

use crate::detail_window::{native_window_settled, RestorePulse};
use crate::integration_dialog::{
    appearance_pending, apply_placement, native_size_settled, MonitorSnap, NativeSize,
};
use crate::media_pick::{self, MediaPick};
use crate::parity::draft::{self, Draft, DuplicateDecision};
use crate::state::{category_item_label, refresh_ui, show_toast, Gui};

pub struct QuickAddSession {
    window: Option<Rc<crate::QuickAddWindow>>,
    /// Hidden windows the user already closed, kept so a close callback
    /// does not drop the component it is running on. Never shown again.
    retired: Vec<Rc<crate::QuickAddWindow>>,
    draft: Draft,
    /// The user edited the name field (filename_dirty); URL edits and
    /// Preview hints stop overwriting it.
    filename_dirty: bool,
    /// Q3 remember checkbox for this draft only; opens unchecked.
    remember_dir: bool,
    /// Category picked in the dropdown (None = Auto), captured for the
    /// remember write at Download commit time.
    selected_category_id: Option<String>,
    empty_category_folder: bool,
    monitor: Option<MonitorSnap>,
    placed: bool,
    appearance_applied: bool,
    pulse: RestorePulse,
    review: Option<Review>,
    probe_generation: u64,
    probe_rx: Option<mpsc::Receiver<ProbeDone>>,
    probe_busy: bool,
    preview_text: String,
    preview_resolved: bool,
    preview_size_text: String,
    preview_type_text: String,
    /// The server answered the metadata read with byte ranges (resume).
    preview_resumable: bool,
    /// What the playlist behind the link offers, once read.
    media: Option<MediaPick>,
    error: String,
    /// Guards the `changed` callbacks while Rust writes fields.
    suppress: bool,
}

impl Default for QuickAddSession {
    fn default() -> Self {
        QuickAddSession {
            window: None,
            retired: Vec::new(),
            draft: Draft::default(),
            filename_dirty: false,
            remember_dir: false,
            selected_category_id: None,
            empty_category_folder: false,
            monitor: None,
            placed: false,
            appearance_applied: false,
            pulse: RestorePulse::default(),
            review: None,
            probe_generation: 0,
            probe_rx: None,
            probe_busy: false,
            preview_text: String::new(),
            preview_resolved: false,
            preview_size_text: String::new(),
            preview_type_text: String::new(),
            preview_resumable: false,
            media: None,
            error: String::new(),
            suppress: false,
        }
    }
}

impl QuickAddSession {
    pub fn is_open(&self) -> bool {
        self.window.is_some()
    }
}

/// The pending admission held while the duplicate review is on screen.
/// Default client size, logical pixels - mirrors quickadd.slint
/// preferred/min size so every control is visible at open (DLG1).
pub const QUICKADD_DEFAULT_LOGICAL_W: f64 = 560.0;
pub const QUICKADD_DEFAULT_LOGICAL_H: f64 = 584.0;
pub const QUICKADD_MIN_LOGICAL_W: f64 = 560.0;
pub const QUICKADD_MIN_LOGICAL_H: f64 = 584.0;

struct Review {
    /// Ids captured when the review opened; labels refresh from the
    /// snapshot, a vanished task renders "Task no longer in list".
    rows: Vec<(u64, String)>,
}

struct ProbeDone {
    generation: u64,
    landed: bool,
    filename: Option<String>,
    size: Option<u64>,
    accept_ranges: bool,
    media: Option<MediaPick>,
    error: Option<String>,
}

pub(crate) fn window(g: &Gui) -> Option<Rc<crate::QuickAddWindow>> {
    g.quick_add.borrow().window.clone()
}

fn tr(g: &Gui, key: &str) -> String {
    g.ui.upgrade()
        .map(|ui| ui.invoke_translate(key.into()).to_string())
        .unwrap_or_else(|| key.to_string())
}

/// Open (or focus) the quick-add draft. An explicit user command, so
/// focusing an already-open window is allowed.
pub fn open(g: &Rc<Gui>) {
    if g.quick_add.borrow().is_open() {
        focus_existing(g);
        return;
    }
    let monitor = crate::integration_dialog::presentation_target().1;
    let created = match crate::QuickAddWindow::new() {
        Ok(window) => window,
        Err(error) => {
            tracing::error!(%error, "quick-add: cannot create the window");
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
    wire(&created, g);
    let window = Rc::new(created);
    {
        let mut session = g.quick_add.borrow_mut();
        session.draft = Draft::default();
        session.draft.dest_dir = util::display_path(&g.engine.settings().download_dir());
        session.filename_dirty = false;
        session.remember_dir = false;
        session.selected_category_id = None;
        session.empty_category_folder = false;
        session.monitor = Some(monitor);
        session.placed = false;
        session.appearance_applied = false;
        session.review = None;
        session.preview_text = String::new();
        session.preview_resolved = false;
        session.preview_size_text = String::new();
        session.preview_type_text = String::new();
        session.preview_resumable = false;
        session.error = String::new();
        session.window = Some(Rc::clone(&window));
    }
    paint(g);
    let _ = window.show();
    if let Some(main) = g.ui.upgrade() {
        crate::kit_frame::backdrop_like_main(&main, window.window());
    }
    present(g);
    tracing::info!("quick-add draft opened");
}

/// A4 clipboard/drop intake: open the reviewed draft prefilled with one
/// eligible URL. Same reviewed path as a manual open + paste - nothing is
/// admitted and no request is made until the user presses Download (GA4).
pub fn open_with_url(g: &Rc<Gui>, url: &str) {
    open(g);
    if !g.quick_add.borrow().is_open() {
        return;
    }
    if let Some(window) = window(g) {
        set_suppressed(g, true);
        window.set_url_text(SharedString::from(url));
        set_suppressed(g, false);
    }
    url_edited(g);
}

/// A4 long-list intake: route a URL list to the explicit batch preview (the
/// advanced multi-URL Add form). A6 later adds the `*` generator on top of
/// this same reviewed intake; nothing here probes or downloads.
pub fn open_batch(g: &Rc<Gui>, urls: &[String]) {
    let Some(ui) = g.ui.upgrade() else { return };
    ui.set_add_urls(SharedString::from(urls.join("\n")));
    ui.set_view(1);
    ui.invoke_add_urls_edited();
}

fn wire(created: &crate::QuickAddWindow, g: &Rc<Gui>) {
    crate::wire_fixed_dialog_chrome_ops!(*created, g);
    let weak = Rc::downgrade(g);
    created.window().on_close_requested(move || {
        if let Some(g) = weak.upgrade() {
            close(&g, false);
        }
        slint::CloseRequestResponse::HideWindow
    });
    let weak = Rc::downgrade(g);
    created.on_dismiss(move || {
        if let Some(g) = weak.upgrade() {
            close(&g, true);
        }
    });
    let weak = Rc::downgrade(g);
    created.on_media_picked(move |index| {
        if let Some(g) = weak.upgrade() {
            media_picked(&g, index);
        }
    });
    let weak = Rc::downgrade(g);
    created.on_url_edited(move || {
        if let Some(g) = weak.upgrade() {
            url_edited(&g);
        }
    });
    let weak = Rc::downgrade(g);
    created.on_filename_edited(move || {
        if let Some(g) = weak.upgrade() {
            if g.quick_add.borrow().suppress {
                return;
            }
            let Some(window) = window(&g) else { return };
            let text = window.get_filename_text().to_string();
            let mut session = g.quick_add.borrow_mut();
            // A deferred echo of our own repaint is not a user edit; only a
            // real change marks the name touched (see url_edited).
            if text == session.draft.filename {
                return;
            }
            session.filename_dirty = true;
            session.draft.filename = text;
        }
    });
    let weak = Rc::downgrade(g);
    created.on_dir_edited(move || {
        if let Some(g) = weak.upgrade() {
            if g.quick_add.borrow().suppress {
                return;
            }
            let Some(window) = window(&g) else { return };
            let text = window.get_dir_text().to_string();
            let mut session = g.quick_add.borrow_mut();
            // Deferred repaint echo, not typing (see url_edited).
            if text == session.draft.dest_dir {
                return;
            }
            session.draft.dest_dir = text;
            // G2: typing is an explicit choice even when it equals the default.
            session.draft.dest_explicit = true;
        }
    });
    let weak = Rc::downgrade(g);
    created.on_browse(move || {
        if let Some(g) = weak.upgrade() {
            browse_dir(&g);
        }
    });
    let weak = Rc::downgrade(g);
    created.on_category_picked(move |index| {
        if let Some(g) = weak.upgrade() {
            category_picked(&g, index);
        }
    });
    let weak = Rc::downgrade(g);
    created.on_paste_url(move || {
        if let Some(g) = weak.upgrade() {
            paste_url(&g);
        }
    });
    let weak = Rc::downgrade(g);
    created.on_preview(move || {
        if let Some(g) = weak.upgrade() {
            start_preview(&g);
        }
    });
    let weak = Rc::downgrade(g);
    created.on_start(move || {
        if let Some(g) = weak.upgrade() {
            attempt_admit(&g);
        }
    });
    let weak = Rc::downgrade(g);
    created.on_new_category(move || {
        if let Some(g) = weak.upgrade() {
            open_new_category(&g);
        }
    });
    let weak = Rc::downgrade(g);
    created.on_remember_dir_toggled(move |checked| {
        if let Some(g) = weak.upgrade() {
            if !g.quick_add.borrow().suppress {
                g.quick_add.borrow_mut().remember_dir = checked;
            }
        }
    });
    let weak = Rc::downgrade(g);
    created.on_show_existing(move |id| {
        if let Some(g) = weak.upgrade() {
            // The id arrives as a decimal string and parses back to the
            // exact u64 - no float ever carries it.
            if let Ok(task_id) = id.as_str().parse::<u64>() {
                answer_review(&g, DuplicateDecision::ShowExisting(task_id));
            }
        }
    });
    let weak = Rc::downgrade(g);
    created.on_add_another(move || {
        if let Some(g) = weak.upgrade() {
            answer_review(&g, DuplicateDecision::AddAnother);
        }
    });
    let weak = Rc::downgrade(g);
    created.on_fresh_restart(move || {
        if let Some(g) = weak.upgrade() {
            answer_review(&g, DuplicateDecision::FreshRestart);
        }
    });
    let weak = Rc::downgrade(g);
    created.on_review_cancel(move || {
        if let Some(g) = weak.upgrade() {
            answer_review(&g, DuplicateDecision::Cancel);
        }
    });
    let weak = Rc::downgrade(g);
    created.on_open_advanced(move || {
        if let Some(g) = weak.upgrade() {
            open_advanced(&g);
        }
    });
}

fn url_edited(g: &Rc<Gui>) {
    if g.quick_add.borrow().suppress {
        return;
    }
    let Some(window) = window(g) else { return };
    let url = window.get_url_text().to_string();
    // Slint delivers `changed` callbacks deferred, after paint() has reset
    // `suppress`, so the flag alone cannot tell a programmatic repaint echo
    // from a user edit. A write that leaves the field equal to the draft is
    // our own echo: ignore it, or it clears the review and repaints forever.
    if url == g.quick_add.borrow().draft.url {
        return;
    }
    let suggestion = if g.quick_add.borrow().filename_dirty {
        None
    } else {
        prefill_filename(&url)
    };
    {
        let mut session = g.quick_add.borrow_mut();
        if !session.draft.dest_explicit {
            session.draft.dest_dir = crate::net_page::usual_dir(&g.engine.settings(), &url);
        }
        session.draft.url = url;
        session.error.clear();
        // A changed URL invalidates an open review and a stale preview.
        session.review = None;
        session.preview_text.clear();
        session.preview_resolved = false;
        session.preview_size_text.clear();
        session.preview_type_text.clear();
        session.preview_resumable = false;
        session.media = None;
        session.draft.media = None;
        // An answer about the old link must not land on this one.
        session.probe_generation = session.probe_generation.wrapping_add(1);
        session.probe_busy = false;
        if let Some(name) = suggestion {
            session.draft.filename = name;
        } else if !session.filename_dirty {
            session.draft.filename = String::new();
        }
    }
    // The qualities of a stream are part of the choice, not extra detail.
    let playlist = {
        let session = g.quick_add.borrow();
        usagi::media::is_playlist_url(session.draft.url.trim())
    };
    if playlist {
        start_preview(g);
    } else {
        paint(g);
    }
}

fn media_picked(g: &Rc<Gui>, index: i32) {
    {
        let mut session = g.quick_add.borrow_mut();
        let Some(media) = session.media.as_mut() else {
            return;
        };
        media.selected = index.max(0) as usize;
        apply_media(&mut session);
    }
    paint(g);
}

/// Carry the picked quality into the draft and the file card.
fn apply_media(session: &mut QuickAddSession) {
    let Some(media) = &session.media else {
        return;
    };
    let choice = media.choice();
    session.preview_size_text = media.summary();
    if !session.filename_dirty {
        session.draft.filename =
            usagi::media::suggested_name(session.draft.url.trim(), None, &choice);
    }
    session.draft.media = Some(choice);
}

fn browse_dir(g: &Rc<Gui>) {
    let title = tr(g, "Choose a download folder");
    let Some(dir) = rfd::FileDialog::new().set_title(title).pick_folder() else {
        return;
    };
    let text = dir.to_string_lossy().to_string();
    {
        let mut session = g.quick_add.borrow_mut();
        session.draft.dest_dir = text.clone();
        session.draft.dest_explicit = true;
    }
    if let Some(window) = window(g) {
        set_suppressed(g, true);
        window.set_dir_text(SharedString::from(text));
        set_suppressed(g, false);
    }
}

/// DEC3: the category combo is an explicit per-intake destination choice.
/// Index 0 (Auto) hands routing back to the engine; a picked category
/// pins its folder (the remembered override when one exists, U4). An
/// empty category folder falls back to the default download dir with
/// the inline hint (AC-DLG-EMPTY-CAT). Switching category never
/// clears the remember checkbox (Q3).
fn category_picked(g: &Rc<Gui>, index: i32) {
    if g.quick_add.borrow().suppress || index < 0 {
        return;
    }
    let settings = g.engine.settings();
    let dir = if index == 0 {
        let mut session = g.quick_add.borrow_mut();
        let text = crate::net_page::usual_dir(&settings, &session.draft.url);
        session.draft.dest_dir = text.clone();
        session.draft.dest_explicit = false;
        session.selected_category_id = None;
        session.empty_category_folder = false;
        text
    } else {
        let rules = settings.category_rules();
        let Some(rule) = rules.get(index as usize - 1) else {
            return;
        };
        let remembered = settings.remember_dir_by_category.get(&rule.id);
        let dir = match remembered {
            Some(dir) => std::path::PathBuf::from(dir),
            None if rule.folder.trim().is_empty() => settings.download_dir(),
            None => settings.download_dir().join(&rule.folder),
        };
        let text = util::display_path(&dir);
        let mut session = g.quick_add.borrow_mut();
        session.draft.dest_dir = text.clone();
        session.draft.dest_explicit = true;
        session.selected_category_id = Some(rule.id.clone());
        session.empty_category_folder = remembered.is_none() && rule.folder.trim().is_empty();
        text
    };
    if let Some(window) = window(g) {
        set_suppressed(g, true);
        window.set_dir_text(SharedString::from(dir));
        window.set_empty_category_folder(g.quick_add.borrow().empty_category_folder);
        set_suppressed(g, false);
    }
}

/// DLG1 "+": open the existing settings category-add editor on the
/// main window; the draft stays open behind it.
fn open_new_category(g: &Rc<Gui>) {
    if let Some(ui) = g.ui.upgrade() {
        ui.set_view(2);
        ui.invoke_set_category_new();
    }
    crate::state::show_main_window(g);
}

/// DLG1 pre-resolution file name: the last non-empty URL path segment,
/// percent-decoded and sanitised, editable in the field. Unlike the
/// engine suggestion this keeps a trailing-slash URL's last real
/// segment and a bare "download" segment.
fn prefill_filename(url: &str) -> Option<String> {
    let url = url.trim();
    if usagi::media::is_playlist_url(url) {
        return Some(usagi::media::suggested_name(url, None, &Default::default()));
    }
    let parsed = url::Url::parse(url.trim()).ok()?;
    let segment = parsed
        .path_segments()?
        .rev()
        .find(|segment| !segment.is_empty())?;
    let decoded = percent_decode(segment);
    let clean = util::sanitize_filename(&decoded);
    if clean.is_empty() {
        None
    } else {
        Some(clean)
    }
}

fn percent_decode(segment: &str) -> String {
    let bytes = segment.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(byte) = u8::from_str_radix(hex, 16) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Type chip text from a resolved file name: upper-case extension, or
/// the translated Unknown when the name carries none.
fn preview_type_text(g: &Gui, name: Option<&str>) -> String {
    match name
        .and_then(|name| name.rsplit_once('.'))
        .filter(|(stem, suffix)| !stem.is_empty() && !suffix.is_empty())
    {
        Some((_, suffix)) => suffix.to_ascii_uppercase(),
        None => tr(g, "Unknown"),
    }
}

fn paste_url(g: &Rc<Gui>) {
    let Some(text) = crate::state::read_clipboard_text() else {
        set_error(g, &tr(g, "The clipboard is empty."));
        return;
    };
    let text = text.trim().to_string();
    if draft::validate_url(&text).is_err() {
        set_error(g, &tr(g, "The clipboard does not contain a download URL."));
        return;
    }
    if let Some(window) = window(g) {
        set_suppressed(g, true);
        window.set_url_text(SharedString::from(text));
        set_suppressed(g, false);
    }
    // Drive the edit path directly so a program write refreshes the draft
    // and suggestion without depending on changed-callback delivery timing.
    url_edited(g);
}

/// GA4: metadata preview. Explicit button, probe only, labeled result,
/// honest unknown on failure. The thread pattern is the integration probe's.
fn start_preview(g: &Rc<Gui>) {
    let url = g.quick_add.borrow().draft.url.trim().to_string();
    if let Err(error) = draft::validate_url(&url) {
        set_error(g, &error);
        return;
    }
    let generation = {
        let mut session = g.quick_add.borrow_mut();
        session.probe_generation = session.probe_generation.wrapping_add(1);
        session.probe_busy = true;
        session.preview_text.clear();
        session.preview_resolved = false;
        session.preview_size_text.clear();
        session.preview_type_text.clear();
        session.preview_resumable = false;
        session.error.clear();
        session.probe_generation
    };
    let net = g.engine.net();
    let pref = g.engine.settings().transport_pref;
    let timeout = Duration::from_secs(g.engine.settings().connect_timeout_secs.max(1));
    let (sender, receiver) = mpsc::channel();
    g.quick_add.borrow_mut().probe_rx = Some(receiver);
    if std::thread::Builder::new()
        .name("udm-quickadd-probe".into())
        .spawn(move || {
            let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
                probe_blocking(net, &url, pref, timeout)
            }));
            let (landed, read, error) = match result {
                Ok(Ok(read)) => (true, read, None),
                Ok(Err(error)) => (false, ReadLink::default(), Some(error)),
                Err(_) => {
                    tracing::warn!("quick-add: probe thread panicked");
                    let error = Some("probe thread panicked".to_string());
                    (false, ReadLink::default(), error)
                }
            };
            let _ = sender.send(ProbeDone {
                generation,
                landed,
                filename: read.filename,
                size: read.size,
                accept_ranges: read.accept_ranges,
                media: read.media,
                error,
            });
        })
        .is_err()
    {
        tracing::warn!("quick-add: could not start the probe thread");
        g.quick_add.borrow_mut().probe_busy = false;
    }
    paint(g);
}

/// What reading a link gave.
#[derive(Default)]
struct ReadLink {
    filename: Option<String>,
    size: Option<u64>,
    accept_ranges: bool,
    media: Option<MediaPick>,
}

fn probe_blocking(
    net: usagi::net::NetStack,
    url: &str,
    pref: usagi::config::TransportPref,
    timeout: Duration,
) -> std::result::Result<ReadLink, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("probe runtime failed: {error}"))?;
    runtime.block_on(async {
        let late = || format!("probe timed out after {}s", timeout.as_secs());
        if usagi::media::is_playlist_url(url) {
            let read = media_pick::read(&net, url, pref, &[]);
            let media = tokio::time::timeout(timeout, read)
                .await
                .map_err(|_| late())??;
            if media.is_some() {
                return Ok(ReadLink {
                    accept_ranges: true,
                    media,
                    ..ReadLink::default()
                });
            }
        }
        match tokio::time::timeout(timeout, net.probe(url, pref)).await {
            Ok(Ok(info)) => Ok(ReadLink {
                filename: info.filename_hint,
                size: info.size,
                accept_ranges: info.accept_ranges,
                media: None,
            }),
            Ok(Err(error)) => Err(error.to_string()),
            Err(_) => Err(late()),
        }
    })
}

fn drain_probe(g: &Rc<Gui>) {
    let pending = {
        let session = g.quick_add.borrow();
        let Some(rx) = session.probe_rx.as_ref() else {
            return;
        };
        let mut pending = Vec::new();
        while let Ok(item) = rx.try_recv() {
            pending.push(item);
        }
        pending
    };
    if pending.is_empty() {
        return;
    }
    let mut dirty = false;
    for item in pending {
        let mut session = g.quick_add.borrow_mut();
        if item.generation != session.probe_generation {
            continue;
        }
        session.probe_busy = false;
        dirty = true;
        if item.landed {
            let hint = item.filename.filter(|hint| !hint.trim().is_empty());
            let name = hint
                .clone()
                .or_else(|| draft::suggest_filename(&session.draft.url));
            session.preview_resolved = true;
            session.preview_resumable = item.accept_ranges;
            session.preview_size_text = crate::num::human_bytes_opt(item.size);
            session.preview_type_text = preview_type_text(g, name.as_deref());
            session.preview_text = format!(
                "{}: {} - {}",
                tr(g, "Metadata"),
                name.unwrap_or_else(|| tr(g, "(unknown)")),
                crate::num::human_bytes_opt(item.size)
            );
            if !session.filename_dirty {
                if let Some(hint) = hint {
                    session.draft.filename = hint;
                }
            }
            if item.media.is_some() {
                session.media = item.media;
                apply_media(&mut session);
            }
        } else {
            session.preview_text = match item.error.as_deref() {
                // A refusal is the answer, not a failed read.
                Some(error) if error.starts_with("not supported: ") => {
                    crate::i18n::reason(error, |key| tr(g, key))
                }
                Some(error) if !error.trim().is_empty() => {
                    format!("{}: {}", tr(g, "Probe failed"), crate::i18n::reason(error, |key| tr(g, key)))
                }
                _ => tr(
                    g,
                    "Metadata unavailable - the server did not answer. The download may still work.",
                ),
            };
        }
    }
    if dirty {
        paint(g);
    }
}

/// Download pressed. Validates, rechecks duplicates at admission time
/// (two drafts can race), and either opens the review or admits.
fn attempt_admit(g: &Rc<Gui>) {
    let Some(window) = window(g) else { return };
    {
        let mut session = g.quick_add.borrow_mut();
        session.draft.note = window.get_note_text().to_string();
        session.draft.transport_index = window.get_transport_index();
        session.draft.hash_spec = window.get_hash_text().to_string();
        session.draft.show_details = window.get_show_details();
        let segments = window.get_segments_text().to_string();
        let segments = segments.trim();
        if segments.is_empty() {
            session.draft.segments = 0;
        } else {
            match segments.parse::<u32>() {
                Ok(n) => session.draft.segments = n,
                Err(_) => {
                    session.error = tr(g, "Segments must be a whole number.");
                    drop(session);
                    paint(g);
                    return;
                }
            }
        }
    }
    let request = {
        let session = g.quick_add.borrow();
        match draft::admission_request(&session.draft, false, session.filename_dirty) {
            Ok(request) => request,
            Err(error) => {
                drop(session);
                set_error(g, &error);
                return;
            }
        }
    };
    let snapshots = g.engine.snapshot();
    let duplicates = draft::find_duplicates(&request.url, &snapshots);
    if !duplicates.is_empty() {
        let rows = duplicates
            .iter()
            .map(|snapshot| (snapshot.id, snapshot.filename.clone()))
            .collect();
        g.quick_add.borrow_mut().review = Some(Review { rows });
        paint(g);
        return;
    }
    admit(g, request);
}

/// Add another / Start fresh: the user answered the review. Both admit
/// one new task; the engine's conflict policy owns the on-disk name and
/// the existing task and its partial are never touched.
fn answer_review(g: &Rc<Gui>, decision: DuplicateDecision) {
    match &decision {
        DuplicateDecision::ShowExisting(task_id) => {
            show_existing(g, *task_id);
            return;
        }
        DuplicateDecision::Cancel => {
            g.quick_add.borrow_mut().review = None;
            paint(g);
            return;
        }
        _ => {}
    }
    if !decision.admits_new_task() {
        return;
    }
    {
        let mut session = g.quick_add.borrow_mut();
        if session.review.take().is_none() {
            return;
        }
    }
    let request = {
        let session = g.quick_add.borrow();
        match draft::admission_request(&session.draft, false, session.filename_dirty) {
            Ok(request) => request,
            Err(error) => {
                drop(session);
                set_error(g, &error);
                return;
            }
        }
    };
    admit(g, request);
}

fn admit(g: &Rc<Gui>, request: usagi::engine::AddRequest) {
    let (show_details, remember) = {
        let session = g.quick_add.borrow();
        // Q3: capture before close() resets the draft. Persist only
        // when checked, to the category selected at commit time; an
        // unchecked Download writes nothing.
        let remember = if session.remember_dir {
            session
                .selected_category_id
                .clone()
                .map(|id| (id, session.draft.dest_dir.clone()))
        } else {
            None
        };
        (session.draft.show_details, remember)
    };
    match g.engine.add(request) {
        Ok(id) => {
            if let Some((category, dir)) = remember {
                let mut settings = g.engine.settings();
                if settings.remember_dir_by_category.get(&category) != Some(&dir) {
                    settings.remember_dir_by_category.insert(category, dir);
                    if let Err(error) = g.engine.update_settings(settings) {
                        tracing::warn!(%error, "quick-add: remembered folder was not saved");
                    }
                }
            }
            close(g, true);
            show_toast(g, tr(g, "download added"), false);
            refresh_ui(g);
            // DEC2: manual progress opens only on the opt-in checkbox.
            if show_details {
                crate::detail_manual::open(g, id);
            }
        }
        Err(error) => {
            set_error(g, &error.to_string());
        }
    }
}

/// Show existing: close the draft and open the A1 manual detail window
/// for that task.
fn show_existing(g: &Rc<Gui>, task_id: u64) {
    let snapshots = g.engine.snapshot();
    if !snapshots.iter().any(|snapshot| snapshot.id == task_id) {
        set_error(g, &tr(g, "Task no longer in list"));
        return;
    }
    close(g, true);
    crate::detail_manual::open(g, task_id);
}

fn open_advanced(g: &Rc<Gui>) {
    let url = g.quick_add.borrow().draft.url.clone();
    if let Some(ui) = g.ui.upgrade() {
        if !url.trim().is_empty() {
            ui.set_add_urls(SharedString::from(url));
        }
        ui.set_view(1);
    }
    close(g, true);
}

fn set_error(g: &Rc<Gui>, message: &str) {
    g.quick_add.borrow_mut().error = message.to_string();
    paint(g);
}

fn set_suppressed(g: &Gui, value: bool) {
    g.quick_add.borrow_mut().suppress = value;
}

/// Poll path. Drains the probe, repaints appearance and review labels.
/// Never moves, never focuses.
pub fn sync(g: &Rc<Gui>) {
    if g.quick_add.borrow().window.is_none() {
        return;
    }
    drain_probe(g);
    sample_repaint_pulse(g);
    paint(g);
}

fn sample_repaint_pulse(g: &Gui) {
    let window = g.quick_add.borrow().window.clone();
    let Some(window) = window else { return };
    let minimized = window.window().is_minimized();
    let mut session = g.quick_add.borrow_mut();
    if let Some(pulse) = session.pulse.sample(minimized) {
        window.set_repaint_pulse(pulse);
        window.window().request_redraw();
    }
}

fn paint(g: &Rc<Gui>) {
    let Some(window) = window(g) else { return };
    let lang =
        g.ui.upgrade()
            .map(|ui| ui.get_language_index())
            .unwrap_or(0);
    let theme = g.ui.upgrade().map(|ui| ui.get_theme_index()).unwrap_or(0);
    let accent = g.ui.upgrade().map(|ui| ui.get_accent_index()).unwrap_or(0);
    let family = g.ui.upgrade().map(|ui| ui.get_theme_family()).unwrap_or(0);
    let vietnamese = lang == 1;
    let settings = g.engine.settings();
    let rules = settings.category_rules();
    let mut category_labels: Vec<SharedString> = vec![SharedString::from(tr(g, "Auto (by type)"))];
    category_labels.extend(
        rules
            .iter()
            .map(|rule| SharedString::from(category_item_label(&rule.id, vietnamese))),
    );
    let mut category_ids: Vec<SharedString> = vec![SharedString::from("")];
    category_ids.extend(
        rules
            .iter()
            .map(|rule| SharedString::from(rule.id.as_str())),
    );
    let transport_labels: Vec<SharedString> = [
        "Auto - HTTP/3 when offered",
        "Prefer HTTP/3",
        "HTTP/3 only",
        "Never HTTP/3",
    ]
    .iter()
    .map(|key| SharedString::from(tr(g, key)))
    .collect();

    let (
        draft,
        review_rows,
        review_open,
        preview_text,
        preview_busy,
        preview_resolved,
        preview_size_text,
        preview_type_text,
        preview_resumable,
        remember_dir,
        empty_category_folder,
        error,
        apply_appearance,
    ) = {
        let session = g.quick_add.borrow();
        let review_rows: Vec<crate::DuplicateRow> = session
            .review
            .as_ref()
            .map(|review| {
                let snapshots = g.engine.snapshot();
                review
                    .rows
                    .iter()
                    .map(|(id, filename)| {
                        let state_label = snapshots
                            .iter()
                            .find(|snapshot| snapshot.id == *id)
                            .map(|snapshot| {
                                if vietnamese {
                                    crate::i18n::vi(&snapshot.state_label).to_string()
                                } else {
                                    snapshot.state_label.clone()
                                }
                            })
                            .unwrap_or_else(|| tr(g, "Task no longer in list"));
                        crate::DuplicateRow {
                            id: SharedString::from(id.to_string()),
                            state_label: SharedString::from(state_label),
                            filename: SharedString::from(filename.clone()),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        let differs = window.get_language_index() != lang
            || window.get_theme_index() != theme
            || window.get_accent_index() != accent
            || window.get_theme_family() != family;
        (
            session.draft.clone(),
            review_rows,
            session.review.is_some(),
            session.preview_text.clone(),
            session.probe_busy,
            session.preview_resolved,
            session.preview_size_text.clone(),
            session.preview_type_text.clone(),
            session.preview_resumable,
            session.remember_dir,
            session.empty_category_folder,
            session.error.clone(),
            appearance_pending(session.appearance_applied, differs),
        )
    };

    set_suppressed(g, true);
    if apply_appearance {
        window.set_language_index(lang);
        window.set_theme_index(theme);
        window.set_accent_index(accent);
        window.set_theme_family(family);
        window.invoke_apply_appearance();
    }
    if let Some(main) = g.ui.upgrade() {
        crate::kit_frame::follow_main_theme(&main, &window.global::<crate::Theme>());
        crate::glyphs::dress(&window.global(), &window.global(), &window.global(), &window.global());
    }
    window.set_url_text(SharedString::from(draft.url.clone()));
    window.set_filename_text(SharedString::from(draft.filename.clone()));
    window.set_dir_text(SharedString::from(draft.dest_dir.clone()));
    window.set_category_labels(ModelRc::new(VecModel::from(category_labels)));
    window.set_category_ids(ModelRc::new(VecModel::from(category_ids)));
    window.set_transport_labels(ModelRc::new(VecModel::from(transport_labels)));
    window.set_transport_index(draft.transport_index);
    window.set_preview_text(SharedString::from(preview_text));
    window.set_preview_busy(preview_busy);
    window.set_preview_resolved(preview_resolved);
    window.set_preview_size_text(SharedString::from(preview_size_text));
    window.set_preview_type_text(SharedString::from(preview_type_text));
    window.set_preview_resumable(preview_resumable);
    {
        let session = g.quick_add.borrow();
        let media = session.media.as_ref();
        window.set_media_labels(media_pick::model(media, |key| tr(g, key)));
        window.set_media_index(media.map_or(0, |media| media.selected as i32));
    }
    window.set_host_text(SharedString::from(host_of(&draft.url)));
    let kind_name = if draft.filename.trim().is_empty() {
        draft::suggest_filename(&draft.url).unwrap_or_default()
    } else {
        draft.filename.clone()
    };
    let file_kind = if kind_name.is_empty() {
        String::new()
    } else {
        usagi::category::classify(&kind_name, &rules)
            .map(|rule| rule.id.clone())
            .unwrap_or_default()
    };
    window.set_file_kind(SharedString::from(file_kind));
    window.set_remember_dir(remember_dir);
    window.set_empty_category_folder(empty_category_folder);
    window.set_review_open(review_open);
    window.set_review_text(SharedString::from(tr(
        g,
        "This URL is already in the list. Show an existing task, or add a new one - the old download and its partial file are kept.",
    )));
    window.set_duplicates(ModelRc::new(VecModel::from(review_rows)));
    window.set_error_text(SharedString::from(error));
    set_suppressed(g, false);

    if apply_appearance {
        g.quick_add.borrow_mut().appearance_applied = true;
    }
}

/// Host of a link for the file card ("releases.ubuntu.com"): scheme,
/// user info, port and path dropped. Empty when the text has no host.
pub(crate) fn host_of(url: &str) -> String {
    let rest = url.trim();
    let rest = rest.split_once("://").map(|(_, tail)| tail).unwrap_or("");
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let authority = authority
        .rsplit_once('@')
        .map(|(_, host)| host)
        .unwrap_or(authority);
    let host = if authority.starts_with('[') {
        authority
            .split_once(']')
            .map(|(h, _)| &h[1..])
            .unwrap_or(authority)
    } else {
        authority.split(':').next().unwrap_or(authority)
    };
    host.trim_start_matches("www.").to_string()
}

pub(crate) fn close(g: &Rc<Gui>, hide: bool) {
    let removed = {
        let mut session = g.quick_add.borrow_mut();
        let Some(window) = session.window.take() else {
            return;
        };
        session.probe_generation = session.probe_generation.wrapping_add(1);
        session.probe_rx = None;
        session.probe_busy = false;
        session.review = None;
        session.draft = Draft::default();
        session.filename_dirty = false;
        session.remember_dir = false;
        session.selected_category_id = None;
        session.empty_category_folder = false;
        session.preview_text.clear();
        session.preview_resolved = false;
        session.preview_size_text.clear();
        session.preview_type_text.clear();
        session.preview_resumable = false;
        session.error.clear();
        window
    };
    if hide {
        let _ = removed.hide();
    }
    g.quick_add.borrow_mut().retired.push(removed);
    tracing::info!("quick-add draft closed");
}

fn focus_existing(g: &Gui) {
    let Some(window) = window(g) else { return };
    use slint::winit_030::WinitWindowAccessor;
    let _ = window.window().with_winit_window(|winit_window| {
        winit_window.focus_window();
    });
    window.invoke_grab_focus();
}

fn present(g: &Rc<Gui>) {
    let settled = {
        let session = g.quick_add.borrow();
        let Some(window) = session.window.as_ref() else {
            return;
        };
        native_window_settled(window.as_ref())
    };
    if settled {
        place_window(g);
    } else {
        defer_present(g);
    }
}

/// The winit backend materialises the native window only once the event
/// loop runs; one continuation, like the detail windows'.
fn defer_present(g: &Rc<Gui>) {
    let Some(window) = window(g) else { return };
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
            tracing::error!("quick-add: presentation continuation lost the native window");
            return;
        }
        let Some(g) = gui.upgrade() else {
            return;
        };
        let pending = {
            let session = g.quick_add.borrow();
            session.window.is_some() && !session.placed
        };
        if pending {
            place_window(&g);
        }
    }) {
        tracing::error!(%error, "quick-add: the presentation continuation was not scheduled");
    }
}

fn place_window(g: &Gui) {
    let (window, monitor) = {
        let session = g.quick_add.borrow();
        let Some(window) = session.window.as_ref() else {
            return;
        };
        let Some(monitor) = session.monitor else {
            return;
        };
        (Rc::clone(window), monitor)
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
        let placed = crate::detail_assoc::window_placement(
            &monitor,
            native,
            0,
            QUICKADD_DEFAULT_LOGICAL_W,
            QUICKADD_DEFAULT_LOGICAL_H,
            QUICKADD_MIN_LOGICAL_W,
            QUICKADD_MIN_LOGICAL_H,
        );
        apply_placement(winit_window, placed);
        winit_window.focus_window();
        placed
    });
    if let Some(placed) = placed {
        window.invoke_grab_focus();
        g.quick_add.borrow_mut().placed = true;
        tracing::info!(x = placed.x, y = placed.y, "quick-add window placed once");
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn host_of_reads_the_link_host_for_the_file_card() {
        assert_eq!(
            super::host_of("https://releases.ubuntu.com/26.04/ubuntu.iso"),
            "releases.ubuntu.com"
        );
        assert_eq!(
            super::host_of("http://user:pw@www.example.com:8080/a?b"),
            "example.com"
        );
        assert_eq!(super::host_of("https://[::1]:443/x"), "::1");
        assert_eq!(super::host_of("not a link"), "");
    }

    use super::*;
    use crate::state::{gui_for_test_with_ui, test_platform};
    use slint::platform::WindowEvent;
    use slint::Model;
    use std::sync::Arc;
    use std::time::Instant;
    use usagi::engine::AddRequest;
    use usagi::TaskState;

    #[test]
    fn quickadd_default_size_shows_all_controls() {
        // DLG1 rig finding: QuickAdd inherited the detail 600x292
        // placement and clipped Save-to/category/remember. Its own
        // constants mirror quickadd.slint preferred/min size.
        assert_eq!(QUICKADD_DEFAULT_LOGICAL_W, 560.0);
        assert_eq!(QUICKADD_DEFAULT_LOGICAL_H, 584.0);
        assert_eq!(crate::detail_assoc::DETAIL_DEFAULT_LOGICAL_W, 560.0);
    }

    #[test]
    fn session_starts_closed() {
        let session = QuickAddSession::default();
        assert!(!session.is_open());
        assert!(session.review.is_none());
        assert!(!session.draft.show_details);
        assert!(!session.draft.dest_explicit);
    }

    pub(super) struct Dir {
        pub root: std::path::PathBuf,
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    pub(super) fn fresh_dir() -> Dir {
        // Parallel test threads need distinct redb files; the clock alone
        // collided on Windows' timestamp granularity (see a1_render_tests).
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "udm-a5-test-{}-{}-{}",
            std::process::id(),
            n,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|e| e.as_nanos())
                .unwrap_or(0)
        ));
        Dir { root }
    }

    pub(super) fn idle_engine(root: &std::path::Path) -> usagi::Engine {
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
        pub _dir: Dir,
        pub engine: Arc<usagi::Engine>,
        pub g: Rc<Gui>,
        pub ui: crate::AppWindow,
        pub ids: Vec<u64>,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            close(&self.g, true);
            let _ = self.ui.hide();
            self.engine.shutdown();
        }
    }

    pub(super) fn fixture() -> Fixture {
        test_platform::install();
        let ui = crate::AppWindow::new().unwrap();
        ui.global::<crate::I18n>().on_translate(|key, language| {
            if language == 1 {
                crate::i18n::vi(key.as_str()).into()
            } else {
                key
            }
        });
        ui.show().unwrap();
        ui.set_language_index(0);
        // theme-pref 1 is light, host-independent (same trick as A1).
        ui.set_theme_pref(1);
        ui.set_theme_index(1);
        ui.invoke_apply_native_theme();
        let dir = fresh_dir();
        let engine = Arc::new(idle_engine(&dir.root));
        let mut ids = Vec::new();
        for name in ["alpha.bin", "beta.bin"] {
            ids.push(
                engine
                    .add(AddRequest::new(&format!("http://127.0.0.1:9/{name}")).start_paused(true))
                    .unwrap(),
            );
        }
        let g = gui_for_test_with_ui(engine.clone(), None, ui.as_weak());
        refresh_ui(&g);
        Fixture {
            _dir: dir,
            engine,
            g,
            ui,
            ids,
        }
    }

    pub(super) fn quick(g: &Rc<Gui>) -> Rc<crate::QuickAddWindow> {
        g.quick_add.borrow().window.clone().expect("draft open")
    }

    /// Engine verbs are queued; save_settings replies on the same command
    /// channel, so its return is a barrier (the A1 settle pattern).
    fn settle(f: &Fixture) {
        f.engine.save_settings(f.engine.settings()).unwrap();
        refresh_ui(&f.g);
    }

    fn task_count(f: &Fixture) -> usize {
        f.engine.snapshot().len()
    }

    /// Headless edit driving: set the property, then fire the change signal
    /// the UI emits on a user edit. The software platform does not deliver
    /// `changed` callbacks from Rust setters synchronously, so the test
    /// invokes the same callback the TextField binding would.
    pub(super) fn edit_url(w: &crate::QuickAddWindow, text: &str) {
        w.set_url_text(text.into());
        w.invoke_url_edited();
    }

    pub(super) fn edit_dir(w: &crate::QuickAddWindow, text: &str) {
        w.set_dir_text(text.into());
        w.invoke_dir_edited();
    }

    #[test]
    fn cancel_and_title_close_create_nothing_download_commits_active() {
        let f = fixture();
        let g = &f.g;
        let base = task_count(&f);

        // Cancel button: nothing admitted, draft discarded.
        open(g);
        let w = quick(g);
        edit_url(&w, "http://127.0.0.1:9/new.bin");
        assert_eq!(g.quick_add.borrow().draft.filename, "new.bin");
        w.invoke_dismiss();
        assert!(!g.quick_add.borrow().is_open());
        assert_eq!(task_count(&f), base);

        // Title-bar close: same contract, nothing admitted.
        open(g);
        let w = quick(g);
        edit_url(&w, "http://127.0.0.1:9/new.bin");
        w.window().dispatch_event(WindowEvent::CloseRequested);
        assert!(!g.quick_add.borrow().is_open());
        assert_eq!(task_count(&f), base);

        // Download: exactly one new task, admitted active (not paused). The
        // supervisor may already have moved it Queued -> Probing by the
        // settle barrier, so the contract is "not paused", not a fixed state.
        open(g);
        let w = quick(g);
        edit_url(&w, "http://127.0.0.1:9/start.bin");
        w.invoke_start();
        settle(&f);
        assert!(!g.quick_add.borrow().is_open());
        assert_eq!(task_count(&f), base + 1);
        let snaps = f.engine.snapshot();
        let started = snaps
            .iter()
            .find(|s| s.url.ends_with("start.bin"))
            .expect("start task");
        assert_ne!(started.state, TaskState::Paused);

        // A second open focuses the one draft, never stacks a window.
        open(g);
        let first = quick(g);
        open(g);
        assert!(Rc::ptr_eq(&first, &quick(g)));
    }

    #[test]
    fn duplicate_review_gates_admission_until_answered() {
        let f = fixture();
        let g = &f.g;
        let base = task_count(&f);
        let alpha = format!("http://127.0.0.1:9/alpha.bin");

        open(g);
        let w = quick(g);
        edit_url(&w, &alpha);
        w.invoke_start();
        // Review open, nothing admitted, the existing id painted exactly.
        assert!(w.get_review_open());
        assert_eq!(w.get_duplicates().row_count(), 1);
        assert_eq!(
            w.get_duplicates().row_data(0).unwrap().id.as_str(),
            f.ids[0].to_string()
        );
        assert_eq!(task_count(&f), base);

        // Editing the URL invalidates the stale review.
        edit_url(&w, "http://127.0.0.1:9/other.bin");
        assert!(!w.get_review_open());
        edit_url(&w, &alpha);
        w.invoke_start();
        assert!(w.get_review_open());

        // Cancel keeps the draft and admits nothing.
        w.invoke_review_cancel();
        assert!(!w.get_review_open());
        assert_eq!(g.quick_add.borrow().draft.url, alpha);
        assert_eq!(task_count(&f), base);

        // Add another admits exactly one; the old task is untouched.
        w.invoke_start();
        w.invoke_add_another();
        settle(&f);
        assert!(!g.quick_add.borrow().is_open());
        assert_eq!(task_count(&f), base + 1);
        assert_eq!(f.engine.task(f.ids[0]).unwrap().state, TaskState::Paused);

        // Start fresh admits a new active task (no paused path, Q1=B).
        open(g);
        let w = quick(g);
        edit_url(&w, &alpha);
        w.invoke_start();
        assert!(w.get_review_open());
        w.invoke_fresh_restart();
        settle(&f);
        assert_eq!(task_count(&f), base + 2);
        let snaps = f.engine.snapshot();
        let newest = snaps
            .iter()
            .filter(|s| s.url == alpha)
            .max_by_key(|s| s.id)
            .unwrap();
        assert_ne!(newest.state, TaskState::Paused);

        // Show existing closes the draft and opens the A1 manual detail.
        open(g);
        let w = quick(g);
        edit_url(&w, &alpha);
        w.invoke_start();
        w.invoke_show_existing(f.ids[0].to_string().into());
        assert!(!g.quick_add.borrow().is_open());
        assert!(g.manual_detail.borrow().book.is_open(f.ids[0]));
        assert_eq!(task_count(&f), base + 2);
    }

    /// Regression for the live duplicate-admission hang (brief 5). The
    /// unit tests above invoke callbacks directly and never deliver the
    /// deferred Slint `changed` callbacks the real event loop runs. This
    /// drives the same path the GUI uses: open the duplicate review, then
    /// pump the event loop (change handlers + the 150 ms poll) exactly as
    /// winit does. The review must reach a stable fixed point - still open,
    /// draft intact, nothing admitted - not churn or tear itself down.
    #[test]
    fn duplicate_review_survives_the_live_event_loop() {
        let f = fixture();
        let g = &f.g;
        let base = task_count(&f);
        let alpha = "http://127.0.0.1:9/alpha.bin".to_string();

        // Both live legs: Download and the clipboard draft.
        for leg in 0..2 {
            let w = if leg == 1 {
                open_with_url(g, &alpha);
                let w = quick(g);
                w.invoke_start();
                w
            } else {
                open(g);
                let w = quick(g);
                edit_url(&w, &alpha);
                w.invoke_start();
                w
            };
            assert!(w.get_review_open(), "leg {leg}: review must open");
            assert_eq!(w.get_duplicates().row_count(), 1);

            // Pump the loop the way the running GUI does: each iteration
            // runs the deferred changed callbacks, then the poll repaint.
            // A busy feedback loop shows up as the review being torn down
            // or the draft mutating while no user input arrives.
            for _ in 0..40 {
                slint::platform::update_timers_and_animations();
                sync(g);
            }

            assert!(
                w.get_review_open(),
                "leg {leg}: review must stay open across the live poll"
            );
            assert_eq!(w.get_duplicates().row_count(), 1);
            let session = g.quick_add.borrow();
            assert_eq!(session.draft.url, alpha);
            assert!(
                !session.filename_dirty,
                "leg {leg}: repaint echo must not mark the name touched"
            );
            drop(session);
            assert_eq!(task_count(&f), base, "leg {leg}: nothing admitted");
            close(g, true);
        }
    }

    /// AC-QUICKADD-PRERES: prefill from the last non-empty URL segment
    /// (trailing slash, percent-encoding), chips hidden pre-HEAD, and
    /// Preview fills chips + filename only while not user-edited.
    #[test]
    fn dlg1_preres_prefill_and_preview_dirty_guard() {
        assert_eq!(
            prefill_filename("https://example.test/a/my%20app.bin/").as_deref(),
            Some("my app.bin")
        );
        assert_eq!(
            prefill_filename("https://example.test/download").as_deref(),
            Some("download")
        );
        assert!(prefill_filename("https://example.test/").is_none());

        let f = fixture();
        let g = &f.g;
        open(g);
        let w = quick(g);
        edit_url(&w, "http://127.0.0.1:9/files/report.pdf/");
        assert_eq!(g.quick_add.borrow().draft.filename, "report.pdf");
        assert!(!w.get_preview_resolved());
        assert!(w.get_preview_size_text().is_empty());

        // User edits the name: Preview must not overwrite it.
        w.set_filename_text("mine.pdf".into());
        w.invoke_filename_edited();
        assert!(g.quick_add.borrow().filename_dirty);
        let (sender, receiver) = mpsc::channel();
        {
            let mut session = g.quick_add.borrow_mut();
            session.probe_generation = 7;
            session.probe_rx = Some(receiver);
        }
        sender
            .send(ProbeDone {
                generation: 7,
                landed: true,
                filename: Some("served.pdf".into()),
                size: Some(2048),
                accept_ranges: true,
                media: None,
                error: None,
            })
            .unwrap();
        drain_probe(g);
        assert_eq!(g.quick_add.borrow().draft.filename, "mine.pdf");
        assert!(w.get_preview_resolved());
        assert_eq!(w.get_preview_type_text().as_str(), "PDF");
        assert!(!w.get_preview_size_text().is_empty());
        close(g, true);

        // Untouched name: Preview hint fills it.
        open(g);
        let w = quick(g);
        edit_url(&w, "http://127.0.0.1:9/files/report.pdf");
        let (sender, receiver) = mpsc::channel();
        {
            let mut session = g.quick_add.borrow_mut();
            session.probe_generation = 3;
            session.probe_rx = Some(receiver);
        }
        sender
            .send(ProbeDone {
                generation: 3,
                landed: true,
                filename: Some("served.pdf".into()),
                size: Some(10),
                accept_ranges: false,
                media: None,
                error: None,
            })
            .unwrap();
        drain_probe(g);
        assert_eq!(g.quick_add.borrow().draft.filename, "served.pdf");
        close(g, true);
    }

    /// AC-DLG-REMEMBER (quick-add leg): unchecked Download persists
    /// nothing; checked persists to the category selected at commit;
    /// switching category keeps the box checked. The empty-folder
    /// fallback in category_picked is defensive: settings sanitize
    /// rejects an empty category folder today, so that leg is proven
    /// at draft/control level (integration_dialog, b114), not here.
    #[test]
    fn dlg1_remember_q3_persists_only_when_checked() {
        let f = fixture();
        let g = &f.g;
        let rules = f.engine.settings().category_rules();
        let first = rules[0].clone();
        assert!(!first.folder.trim().is_empty());

        // Unchecked: pick a category, Download, nothing remembered.
        open(g);
        let w = quick(g);
        assert!(!w.get_remember_dir(), "checkbox opens unchecked");
        edit_url(&w, "http://127.0.0.1:9/unchecked.bin");
        w.invoke_category_picked(1);
        assert_eq!(
            g.quick_add.borrow().selected_category_id.as_deref(),
            Some(first.id.as_str())
        );
        w.invoke_start();
        settle(&f);
        assert!(
            f.engine.settings().remember_dir_by_category.is_empty(),
            "unchecked Download persists nothing"
        );

        // Checked + category switch keeps it checked; commit persists
        // to the category selected at Download time.
        open(g);
        let w = quick(g);
        assert!(!w.get_remember_dir(), "next draft opens unchecked again");
        edit_url(&w, "http://127.0.0.1:9/checked.bin");
        w.invoke_category_picked(1);
        w.invoke_remember_dir_toggled(true);
        assert!(g.quick_add.borrow().remember_dir);
        w.invoke_category_picked(2);
        assert!(
            g.quick_add.borrow().remember_dir,
            "category switch does not clear the checkbox"
        );
        let second = rules[1].clone();
        let expected_dir = g.quick_add.borrow().draft.dest_dir.clone();
        w.invoke_start();
        let deadline = Instant::now() + Duration::from_secs(3);
        let map = loop {
            let map = f.engine.settings().remember_dir_by_category;
            if map.contains_key(&second.id) || Instant::now() >= deadline {
                break map;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(map.get(&second.id), Some(&expected_dir));
        assert!(!map.contains_key(&first.id));
    }

    #[test]
    fn failed_admission_keeps_the_draft_and_the_real_error() {
        let f = fixture();
        let g = &f.g;
        let base = task_count(&f);

        open(g);
        let w = quick(g);
        // Empty URL: engine-grade validation refuses, dialog stays.
        w.invoke_start();
        assert!(g.quick_add.borrow().is_open());
        assert!(!w.get_error_text().is_empty());
        assert_eq!(task_count(&f), base);

        // Non-numeric segments: the parse error is shown, nothing admitted.
        edit_url(&w, "http://127.0.0.1:9/ok.bin");
        w.set_segments_text("abc".into());
        w.invoke_start();
        assert!(g.quick_add.borrow().is_open());
        assert_eq!(
            w.get_error_text().as_str(),
            "Segments must be a whole number."
        );
        assert_eq!(task_count(&f), base);

        // Directory failure: dest is an existing file, create_dir_all fails.
        // The draft and the window survive with the engine's real error.
        let blocker = f._dir.root.join("blocker");
        std::fs::write(&blocker, b"x").unwrap();
        w.set_segments_text("".into());
        edit_dir(&w, &blocker.to_string_lossy());
        w.invoke_start();
        assert!(g.quick_add.borrow().is_open());
        assert!(!w.get_error_text().is_empty());
        assert_eq!(g.quick_add.borrow().draft.url, "http://127.0.0.1:9/ok.bin");
        assert_eq!(task_count(&f), base);
    }

    #[test]
    fn review_ids_cross_the_slint_boundary_as_exact_decimal_strings() {
        let f = fixture();
        let g = &f.g;
        open(g);
        let w = quick(g);
        // 2^53 + 1: the first integer a JS/Slint float cannot carry.
        let big: u64 = 9_007_199_254_740_993;
        g.quick_add.borrow_mut().review = Some(Review {
            rows: vec![(big, "big.bin".into())],
        });
        paint(g);
        assert!(w.get_review_open());
        let row = w.get_duplicates().row_data(0).unwrap();
        assert_eq!(row.id.as_str(), "9007199254740993");
        // A vanished task renders the honest label, never a forged state.
        assert_eq!(row.state_label.as_str(), "Task no longer in list");
        // Show existing parses the decimal back to the exact u64; the task
        // is gone, so the dialog stays with the honest error.
        w.invoke_show_existing(row.id.clone());
        assert!(g.quick_add.borrow().is_open());
        assert_eq!(w.get_error_text().as_str(), "Task no longer in list");
    }

    /// A local HTTP server that records every request method. HEAD answers
    /// metadata only; GET serves the payload. The stop flag ends the loop.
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
                // On Windows the accepted socket inherits the listener's
                // non-blocking mode; read_exact would then fail with
                // WouldBlock before the client finishes sending. Block it.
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
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nContent-Disposition: attachment; filename=\"served.bin\"\r\nConnection: close\r\n\r\n",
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

    /// A real engine that verifies checksums, behind a shown main window.
    fn fixture_engine() -> (Dir, Arc<usagi::Engine>, crate::AppWindow, Rc<Gui>) {
        test_platform::install();
        let ui = crate::AppWindow::new().unwrap();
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
        (dir, engine, ui, g)
    }

    /// Answers `/Talk/master.m3u8` and everything it names.
    fn stream_server() -> u16 {
        use std::io::{BufRead, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut lines = std::io::BufReader::new(stream.try_clone().unwrap()).lines();
                let first = lines.next().unwrap().unwrap();
                while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
                let name = first.split(' ').nth(1).unwrap().rsplit('/').next().unwrap();
                let list = include_str!("../../core/tests/fixtures/media/stream/ts.m3u8");
                let body: Vec<u8> = match name {
                    "master.m3u8" => concat!(
                        "#EXTM3U\n",
                        "#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"s\",NAME=\"Tiếng Việt\",URI=\"vi.m3u8\"\n",
                        "#EXT-X-STREAM-INF:BANDWIDTH=8000000,RESOLUTION=1920x1080,SUBTITLES=\"s\"\nts.m3u8\n",
                        "#EXT-X-STREAM-INF:BANDWIDTH=3000000,RESOLUTION=1280x720,SUBTITLES=\"s\"\nts.m3u8\n",
                        "#EXT-X-STREAM-INF:BANDWIDTH=900000,RESOLUTION=640x360,SUBTITLES=\"s\"\nts.m3u8\n",
                    )
                    .into(),
                    "ts.m3u8" => list.into(),
                    "live.m3u8" => list
                        .replace("#EXT-X-ENDLIST", "")
                        .replace("#EXT-X-PLAYLIST-TYPE:VOD", "")
                        .into(),
                    name => std::fs::read(
                        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                            .join("../core/tests/fixtures/media/stream")
                            .join(name),
                    )
                    .unwrap(),
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(&body);
            }
        });
        port
    }

    fn save(window: &slint::Window, tag: &str) {
        let Some(dir) = std::env::var_os("UDM_MEDIA_RENDER_DIR") else {
            return;
        };
        window.set_size(slint::PhysicalSize::new(560, 600));
        let shot = window.take_snapshot().unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        image::save_buffer(
            std::path::Path::new(&dir).join(format!("{tag}.png")),
            shot.as_bytes(),
            shot.width(),
            shot.height(),
            image::ColorType::Rgba8,
        )
        .unwrap();
    }

    #[test]
    fn a_playlist_link_offers_its_qualities_and_starts_the_picked_one() {
        let (_dir, engine, ui, g) = fixture_engine();
        ui.set_language_index(1);
        ui.invoke_apply_native_theme();
        let port = stream_server();
        open(&g);
        let w = quick(&g);
        let read = || {
            let deadline = Instant::now() + Duration::from_secs(15);
            while w.get_preview_busy() {
                assert!(Instant::now() < deadline, "the playlist was never read");
                std::thread::sleep(Duration::from_millis(20));
                sync(&g);
            }
        };

        // Why a live stream is refused, in the user's language.
        edit_url(&w, &format!("http://127.0.0.1:{port}/Talk/live.m3u8"));
        read();
        assert!(
            w.get_preview_text().starts_with("Đang phát trực tiếp"),
            "{}",
            w.get_preview_text()
        );
        assert_eq!(w.get_media_labels().row_count(), 0);

        // No tap needed: the qualities are part of the choice.
        edit_url(&w, &format!("http://127.0.0.1:{port}/Talk/master.m3u8"));
        assert!(w.get_preview_busy());
        read();
        let labels: Vec<_> = w.get_media_labels().iter().map(String::from).collect();
        assert_eq!(
            labels,
            [
                "1080p",
                "720p",
                "360p",
                "Chỉ âm thanh",
                "Phụ đề: Tiếng Việt"
            ]
        );
        assert_eq!(w.get_filename_text(), "Talk.mp4");
        assert!(w.get_preview_size_text().starts_with('~'));
        save(w.window(), "quickadd");
        w.invoke_media_picked(3);
        assert_eq!(w.get_media_index(), 3);
        assert_eq!(w.get_filename_text(), "Talk.m4a");

        w.invoke_start();
        let id = engine.snapshot()[0].id;
        let deadline = Instant::now() + Duration::from_secs(30);
        while !engine.task(id).unwrap().state.is_terminal() {
            assert!(Instant::now() < deadline, "the stream never finished");
            std::thread::sleep(Duration::from_millis(20));
        }
        let task = engine.task(id).unwrap();
        assert_eq!(task.state, TaskState::Completed, "{:?}", task.error);
        assert!(task.final_path.ends_with("Talk.m4a"));

        // The handoff window for the store pictures, with sample data.
        for (index, language) in ["en", "vi"].into_iter().enumerate() {
            let tr = move |key: &str| match index {
                0 => key.to_string(),
                _ => crate::i18n::vi(key).to_string(),
            };
            let list = |items: &[String]| {
                ModelRc::new(VecModel::from_iter(items.iter().map(SharedString::from)))
            };
            let handoff = crate::IntegrationWindow::new().unwrap();
            handoff
                .global::<crate::I18n>()
                .on_translate(move |key, _| tr(&key).into());
            handoff.set_language_index(index as i32);
            handoff.set_theme_index(1);
            // Worn as a new install wears it: charcoal, burning orange.
            handoff.set_accent_index(2);
            handoff.invoke_apply_appearance();
            crate::glyphs::dress(
                &handoff.global(),
                &handoff.global(),
                &handoff.global(),
                &handoff.global(),
            );
            handoff.set_filename_text("Aurora over the fjord.mp4".into());
            handoff.set_host_text("video.example".into());
            handoff.set_size_text("~512 MiB \u{b7} 12:30".into());
            handoff.set_size_state(2);
            handoff.set_media_labels(list(&[
                "2160p".into(),
                "1080p".into(),
                "720p".into(),
                tr("Audio only"),
                format!("{}: English", tr("Subtitles")),
            ]));
            handoff.set_media_index(1);
            handoff.set_dir_text(r"C:\Users\Public\Videos".into());
            handoff.set_category_ids(list(
                &[
                    "documents",
                    "music",
                    "videos",
                    "images",
                    "archives",
                    "programs",
                ]
                .map(String::from),
            ));
            handoff.set_category_index(2);
            handoff.set_category_labels(list(
                &[
                    "Documents",
                    "Music",
                    "Videos",
                    "Images",
                    "Archives",
                    "Programs",
                ]
                .map(tr),
            ));
            handoff.show().unwrap();
            save(handoff.window(), &format!("handoff-{language}"));
            let _ = handoff.hide();
        }
        close(&g, true);
        let _ = ui.hide();
        engine.shutdown();
    }

    #[test]
    fn preview_reads_metadata_only_then_start_downloads_with_checksum() {
        let payload = vec![0x5Au8; 32 * 1024];
        let mut hasher = usagi::hash::hasher(usagi::HashAlgo::Sha256);
        hasher.update(&payload);
        let digest = hasher.finish_hex();
        let srv = server(payload.clone());
        let url = format!("http://127.0.0.1:{}/served.bin", srv.port);

        let (_dir, engine, ui, g) = fixture_engine();

        open(&g);
        let w = quick(&g);
        edit_url(&w, &url);
        assert_eq!(engine.snapshot().len(), 0);
        // Pre-resolution: filename prefilled, chips hidden.
        assert_eq!(g.quick_add.borrow().draft.filename, "served.bin");
        assert!(!w.get_preview_resolved());

        // GA4: Preview probes metadata. The server must see HEAD only and
        // no task may exist before the user commits.
        w.invoke_preview();
        assert!(w.get_preview_busy());
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            sync(&g);
            if !w.get_preview_text().is_empty() {
                break;
            }
            assert!(Instant::now() < deadline, "preview never landed");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!w.get_preview_busy());
        assert!(
            w.get_preview_text().as_str().contains("served.bin"),
            "preview: {}",
            w.get_preview_text()
        );
        // The probe hint fills the untouched name field, and the
        // size/type chips resolve only now (AC-QUICKADD-PRERES).
        assert_eq!(g.quick_add.borrow().draft.filename, "served.bin");
        assert!(w.get_preview_resolved());
        assert!(!w.get_preview_size_text().is_empty());
        assert_eq!(w.get_preview_type_text().as_str(), "BIN");
        assert!(
            srv.seen.lock().unwrap().iter().all(|m| m == "HEAD"),
            "payload fetched before commit: {:?}",
            srv.seen.lock().unwrap()
        );
        assert_eq!(engine.snapshot().len(), 0);

        // Start with the real checksum: one task, downloaded and verified.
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
        assert_eq!(task.state, TaskState::Completed);
        assert_eq!(task.computed_hash.as_deref(), Some(digest.as_str()));
        let downloaded = std::fs::read(&task.final_path).unwrap();
        assert_eq!(downloaded, payload);
        assert!(
            srv.seen.lock().unwrap().iter().any(|m| m == "GET"),
            "commit never fetched the payload"
        );

        close(&g, true);
        let _ = ui.hide();
        engine.shutdown();
    }
}

/// A5 render evidence: the quick-add draft drawn through the software
/// renderer at min/normal/wide sizes, EN/VI, light/dark, plus the review,
/// advanced and error states. Pixel-diff assertions stand in for eyes at
/// this seat; PNGs land in UDM_A5_RENDER_DIR for the Windows reviewer.
#[cfg(all(test, windows))]
mod a5_render_tests {
    use super::tests::{edit_url, fresh_dir, idle_engine, Dir};
    use super::*;
    use crate::state::{gui_for_test_with_ui, test_platform};
    use slint::platform::software_renderer::MinimalSoftwareWindow;
    use slint::platform::WindowEvent;
    use slint::Model;
    use std::sync::Arc;
    use usagi::engine::AddRequest;

    const MIN: (u32, u32) = (480, 420);
    const NORMAL: (u32, u32) = (560, 584);
    const WIDE: (u32, u32) = (900, 700);

    struct Fixture {
        _dir: Dir,
        engine: Arc<usagi::Engine>,
        g: Rc<Gui>,
        ui: crate::AppWindow,
        quick: Rc<crate::QuickAddWindow>,
        window: Rc<MinimalSoftwareWindow>,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            close(&self.g, true);
            let _ = self.ui.hide();
            self.engine.shutdown();
        }
    }

    fn fixture() -> Fixture {
        test_platform::install();
        let ui = crate::AppWindow::new().unwrap();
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
        for name in ["alpha.bin", "beta.bin"] {
            engine
                .add(AddRequest::new(&format!("http://127.0.0.1:9/{name}")).start_paused(true))
                .unwrap();
        }
        let g = gui_for_test_with_ui(engine.clone(), None, ui.as_weak());
        refresh_ui(&g);
        open(&g);
        let quick = g.quick_add.borrow().window.clone().expect("draft open");
        // open() created the quick-add window last, so its software adapter
        // is the one under test.
        let window = test_platform::latest_window();
        // Park the pointer on the outer padding: hover is pointer-driven and
        // every baseline frame must start from the same position.
        window.dispatch_event(WindowEvent::PointerMoved {
            position: slint::LogicalPosition::new(5.0, 5.0),
        });
        Fixture {
            _dir: dir,
            engine,
            g,
            ui,
            quick,
            window,
        }
    }

    impl Fixture {
        fn render(&self, tag: &str, size: (u32, u32)) -> Vec<slint::Rgb8Pixel> {
            let (w, h) = size;
            self.window.set_size(slint::PhysicalSize::new(w, h));
            let mut pixels = vec![slint::Rgb8Pixel::default(); (w * h) as usize];
            // Two passes: the first settles layout after a resize, the second
            // is the frame under test (the A1 pattern).
            for _ in 0..2 {
                self.window.request_redraw();
                assert!(self.window.draw_if_needed(|r| {
                    r.render(&mut pixels, w as usize);
                }));
            }
            if let Some(root) = std::env::var_os("UDM_A5_RENDER_DIR") {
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
    }

    fn diff(a: &[slint::Rgb8Pixel], b: &[slint::Rgb8Pixel]) -> usize {
        assert_eq!(a.len(), b.len());
        a.iter().zip(b).filter(|(x, y)| x != y).count()
    }

    /// Pixels that differ from the window background (the corner pixel),
    /// i.e. actual drawn content rather than an empty surface.
    fn content(frame: &[slint::Rgb8Pixel]) -> usize {
        let bg = frame[0];
        frame.iter().filter(|p| **p != bg).count()
    }

    #[test]
    fn a5_draft_renders_en_vi_light_dark_min_normal_wide() {
        let f = fixture();
        let en_light = f.render("a5-en-light-normal", NORMAL);
        // Settled frames are deterministic: a repeat draw is byte-exact.
        let repeat = f.render("a5-en-light-normal-repeat", NORMAL);
        assert_eq!(en_light, repeat, "settled frame must be deterministic");
        assert!(content(&en_light) > 1000, "normal frame is blank");

        // Vietnamese repaints the labels.
        f.ui.set_language_index(1);
        sync(&f.g);
        let vi_light = f.render("a5-vi-light-normal", NORMAL);
        assert!(
            diff(&en_light, &vi_light) > 200,
            "VI labels did not repaint"
        );

        // Dark theme repaints the surface.
        f.ui.set_language_index(0);
        f.ui.set_theme_index(0);
        sync(&f.g);
        let en_dark = f.render("a5-en-dark-normal", NORMAL);
        assert!(
            diff(&en_light, &en_dark) > 5000,
            "dark theme did not repaint"
        );

        // Min and wide both draw real content.
        f.ui.set_theme_index(1);
        sync(&f.g);
        let min = f.render("a5-en-light-min", MIN);
        let wide = f.render("a5-en-light-wide", WIDE);
        assert!(content(&min) > 1000, "min frame is blank");
        assert!(content(&wide) > 1000, "wide frame is blank");
    }

    #[test]
    fn a5_review_advanced_and_error_states_render() {
        let f = fixture();
        let base = f.render("a5-review-base", NORMAL);

        // The duplicate review through the real Start callback.
        edit_url(&f.quick, "http://127.0.0.1:9/alpha.bin");
        f.quick.invoke_start();
        assert!(f.quick.get_review_open());
        assert_eq!(f.quick.get_duplicates().row_count(), 1);
        let review = f.render("a5-review-open", NORMAL);
        assert!(diff(&base, &review) > 200, "review did not repaint");

        // Advanced options expand the form.
        f.quick.invoke_review_cancel();
        f.quick.set_advanced_open(true);
        let advanced = f.render("a5-advanced-open", NORMAL);
        assert!(
            diff(&base, &advanced) > 100,
            "advanced section did not repaint"
        );

        // A refused admission paints the error line.
        edit_url(&f.quick, "not a url");
        f.quick.invoke_start();
        assert!(!f.quick.get_error_text().is_empty());
        let error = f.render("a5-error", NORMAL);
        assert!(diff(&advanced, &error) > 50, "error line did not repaint");
    }
}
