//! A6 batch download builder session. An explicit window opened from the
//! Add view: pattern + range edits revalidate the whole plan locally and
//! repaint the review (first/second/last, exact total, capped rows with
//! per-item name/destination and duplicate flags). GA4: no probe, no
//! request and no task exists before Start/Later; submission admits items
//! one by one through the engine, reports every accepted id and every
//! failure, and retries only the unresolved URLs. Later commits every
//! accepted task paused (GA3: `start_paused` only, no queue association).
//! The literal multi-URL Add path is untouched and never interprets `*`.

use std::rc::Rc;

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use usagi::engine::AddRequest;

use crate::parity::batch::{self, Item, Plan, Report};
use crate::parity::draft;
use crate::state::Gui;

pub struct BatchSession {
    window: Option<Rc<crate::BatchWindow>>,
    open: bool,
    /// The last fully validated plan. `None` while the fields are empty or
    /// any validation error stands; submission revalidates regardless.
    plan: Option<Plan>,
    /// Per-item outcome of the last submission (lossless u64 ids).
    report: Option<Report>,
    /// Whether the last submission was "Later" (paused); retries keep it.
    last_paused: bool,
}

impl Default for BatchSession {
    fn default() -> Self {
        BatchSession {
            window: None,
            open: false,
            plan: None,
            report: None,
            last_paused: false,
        }
    }
}

pub(crate) fn window(g: &Gui) -> Option<Rc<crate::BatchWindow>> {
    g.batch.borrow().window.clone()
}

fn tr(g: &Gui, key: &str) -> String {
    g.ui.upgrade()
        .map(|ui| ui.invoke_translate(key.into()).to_string())
        .unwrap_or_else(|| key.to_string())
}

/// Explicit open (or focus) from the Add view's generator button.
pub fn open(g: &Rc<Gui>) {
    if g.batch.borrow().window.is_none() {
        let created = match crate::BatchWindow::new() {
            Ok(window) => window,
            Err(error) => {
                tracing::error!(%error, "batch: cannot create the window");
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
        g.batch.borrow_mut().window = Some(Rc::new(created));
    }
    g.batch.borrow_mut().open = true;
    paint(g);
    let window = g.batch.borrow().window.clone();
    if let Some(window) = window {
        let _ = window.show();
        if let Some(main) = g.ui.upgrade() {
            crate::kit_frame::backdrop_like_main(&main, window.window());
        }
            window.invoke_grab_focus();
    }
    tracing::info!("batch builder opened");
}

/// Explicit close. Drops the plan, the report and the field text; nothing
/// typed here outlives the session and no task is ever created by closing.
pub fn close(g: &Rc<Gui>) {
    let window = g.batch.borrow().window.clone();
    if let Some(window) = window {
        window.set_pattern_text(SharedString::new());
        window.set_from_text(SharedString::new());
        window.set_to_text(SharedString::new());
        window.set_range_text(SharedString::new());
        window.set_width_text(SharedString::new());
        window.set_dest_text(SharedString::new());
        window.set_ack_large(false);
        window.set_preview_text(SharedString::new());
        window.set_error_text(SharedString::new());
        window.set_result_text(SharedString::new());
        window.set_rows(ModelRc::new(VecModel::<crate::BatchRow>::default()));
        clear_counts(&window);
        window.set_can_submit(false);
        window.set_can_retry(false);
        window.set_needs_ack(false);
        let _ = window.hide();
    }
    let mut session = g.batch.borrow_mut();
    session.open = false;
    session.plan = None;
    session.report = None;
    session.last_paused = false;
}

/// Poll path: appearance only, and only while open.
pub fn refresh(g: &Rc<Gui>) {
    if g.batch.borrow().open {
        paint(g);
    }
}

fn wire(created: &crate::BatchWindow, g: &Rc<Gui>) {
    crate::wire_frameless_chrome_ops!(*created, g);
    let weak = Rc::downgrade(g);
    created.on_edited(move || {
        if let Some(g) = weak.upgrade() {
            revalidate(&g);
        }
    });
    let weak = Rc::downgrade(g);
    created.on_start(move || {
        if let Some(g) = weak.upgrade() {
            submit_window(&g, false);
        }
    });
    let weak = Rc::downgrade(g);
    created.on_later(move || {
        if let Some(g) = weak.upgrade() {
            submit_window(&g, true);
        }
    });
    let weak = Rc::downgrade(g);
    created.on_retry(move || {
        if let Some(g) = weak.upgrade() {
            retry_unresolved(&g);
        }
    });
    let weak = Rc::downgrade(g);
    created.on_browse(move || {
        if let Some(g) = weak.upgrade() {
            browse_dir(&g);
        }
    });
    let weak = Rc::downgrade(g);
    created.on_dismiss(move || {
        if let Some(g) = weak.upgrade() {
            close(&g);
        }
    });
    let weak = Rc::downgrade(g);
    created.window().on_close_requested(move || {
        if let Some(g) = weak.upgrade() {
            close(&g);
        }
        slint::CloseRequestResponse::HideWindow
    });
}

fn browse_dir(g: &Rc<Gui>) {
    let title = tr(g, "Choose a download folder");
    let Some(dir) = rfd::FileDialog::new().set_title(title).pick_folder() else {
        return;
    };
    if let Some(window) = window(g) {
        window.set_dest_text(SharedString::from(dir.to_string_lossy().to_string()));
        revalidate(g);
    }
}

/// Read the fields and validate the whole plan. Pure: expansion, URL
/// validation and the classifier preview never touch the network (GA4).
fn revalidate(g: &Rc<Gui>) {
    let Some(window) = window(g) else { return };
    let pattern = window.get_pattern_text().to_string();
    let range_text = window.get_range_text().to_string();
    let width_text = window.get_width_text().to_string();
    let dest = window.get_dest_text().to_string();
    let skip_dup = window.get_skip_duplicates();
    let ack = window.get_ack_large();

    if pattern.trim().is_empty() && range_text.trim().is_empty() {
        g.batch.borrow_mut().plan = None;
        window.set_preview_text(SharedString::new());
        window.set_error_text(SharedString::new());
        window.set_rows(ModelRc::new(VecModel::<crate::BatchRow>::default()));
        clear_counts(&window);
        window.set_needs_ack(false);
        window.set_can_submit(false);
        return;
    }

    let width = if width_text.trim().is_empty() {
        0
    } else {
        match width_text.trim().parse::<usize>() {
            Ok(w) => w,
            Err(_) => {
                fail(g, &window, tr(g, "Zero-pad width must be a whole number."));
                return;
            }
        }
    };
    let range = match batch::parse_range(&range_text, width) {
        Ok(r) => r,
        Err(e) => {
            fail(g, &window, e);
            return;
        }
    };
    let plan = match batch::expand(&pattern, &range) {
        Ok(p) => p,
        Err(e) => {
            fail(g, &window, e);
            return;
        }
    };

    let preview = batch::preview(&plan);
    let needs_ack = preview.total > batch::PREVIEW_CAP;
    let mut summary = format!("{}: {}", tr(g, "Total"), preview.total);
    if let Some(first) = &preview.first {
        summary.push_str(&format!("\n{}: {first}", tr(g, "First")));
    }
    if let Some(second) = &preview.second {
        summary.push_str(&format!("\n{}: {second}", tr(g, "Second")));
    }
    if let Some(last) = &preview.last {
        if preview.total > 2 {
            summary.push_str(&format!("\n{}: {last}", tr(g, "Last")));
        }
    }
    if preview.total > preview.rows.len() {
        summary.push_str(&format!(
            "\n{}",
            tr(g, "Showing the first rows only; the total above is exact.")
        ));
    }

    let rows = review_rows(g, &preview.rows, &dest, skip_dup);
    let (count, more) = count_texts(g, preview.total, rows.len());
    window.set_total(preview.total.min(i32::MAX as usize) as i32);
    window.set_count_text(SharedString::from(count));
    window.set_more_text(SharedString::from(more));
    window.set_preview_text(SharedString::from(summary));
    window.set_error_text(SharedString::new());
    window.set_rows(ModelRc::new(VecModel::from(rows)));
    window.set_needs_ack(needs_ack);
    window.set_can_submit(!needs_ack || ack);
    g.batch.borrow_mut().plan = Some(plan);
}

fn fail(g: &Rc<Gui>, window: &crate::BatchWindow, error: String) {
    g.batch.borrow_mut().plan = None;
    window.set_error_text(SharedString::from(error));
    window.set_preview_text(SharedString::new());
    window.set_rows(ModelRc::new(VecModel::<crate::BatchRow>::default()));
    clear_counts(window);
    window.set_needs_ack(false);
    window.set_can_submit(false);
}

fn clear_counts(window: &crate::BatchWindow) {
    window.set_total(0);
    window.set_count_text(SharedString::new());
    window.set_more_text(SharedString::new());
}

/// Badge text and the remainder line under the capped preview list.
fn count_texts(g: &Gui, total: usize, shown: usize) -> (String, String) {
    let vi = g.ui.upgrade().map(|ui| ui.get_language_index() == 1).unwrap_or(false);
    let count = if vi {
        format!("{total} \u{111}\u{1b0}\u{1edd}ng d\u{1eab}n")
    } else if total == 1 {
        "1 link".to_string()
    } else {
        format!("{total} links")
    };
    let rest = total.saturating_sub(shown);
    let more = if rest == 0 {
        String::new()
    } else if vi {
        format!("\u{2026} v\u{e0} {rest} \u{111}\u{1b0}\u{1edd}ng d\u{1eab}n kh\u{e1}c")
    } else {
        format!("\u{2026} and {rest} more")
    };
    (count, more)
}

/// Per-item review: suggested name, provisional destination (explicit dir
/// or the engine classifier's preview — never a reservation) and the exact
/// duplicate flag against the current task list.
fn review_rows(g: &Rc<Gui>, urls: &[String], dest: &str, skip_dup: bool) -> Vec<crate::BatchRow> {
    let settings = g.engine.settings();
    let snap = g.engine.snapshot();
    let dup_label = tr(g, "already in list");
    urls.iter()
        .map(|url| {
            let name = draft::suggest_filename(url).unwrap_or_default();
            let dest_display = if !dest.trim().is_empty() {
                dest.trim().to_string()
            } else if settings.auto_categorize {
                usagi::category::preview_dest(
                    &settings.download_dir(),
                    Some(&name),
                    &settings.category_rules(),
                )
                .map(|p| usagi::util::display_path(&p))
                .unwrap_or_else(|| usagi::util::display_path(&settings.download_dir()))
            } else {
                usagi::util::display_path(&settings.download_dir())
            };
            let duplicate = !draft::find_duplicates(url, &snap).is_empty();
            crate::BatchRow {
                url: SharedString::from(url.as_str()),
                name: SharedString::from(name),
                dest: SharedString::from(dest_display),
                flag: if duplicate {
                    SharedString::from(if skip_dup {
                        format!("{dup_label} — {}", tr(g, "will skip"))
                    } else {
                        dup_label.clone()
                    })
                } else {
                    SharedString::new()
                },
            }
        })
        .collect()
}

/// Build submission items from a validated plan and the reviewed choices.
fn items_from_plan(g: &Rc<Gui>, plan: &Plan, dest: &str) -> Vec<Item> {
    let skip_dup = window(g).map(|w| w.get_skip_duplicates()).unwrap_or(true);
    let snap = g.engine.snapshot();
    let dest = dest.trim();
    plan.urls
        .iter()
        .map(|url| Item {
            url: url.clone(),
            dest: if dest.is_empty() {
                None
            } else {
                Some(dest.to_string())
            },
            skip: skip_dup && !draft::find_duplicates(url, &snap).is_empty(),
        })
        .collect()
}

/// Start/Later: revalidate the whole plan, honor the large-batch
/// acknowledgment, then admit item by item. A failed item never aborts the
/// rest and never hides its error.
fn submit_window(g: &Rc<Gui>, paused: bool) {
    revalidate(g);
    let Some(window) = window(g) else { return };
    if !window.get_can_submit() {
        if window.get_needs_ack() && !window.get_ack_large() {
            window.set_result_text(SharedString::from(tr(
                g,
                "Confirm the large-batch checkbox before submitting.",
            )));
            window.set_result_error(true);
        }
        return;
    }
    let plan = g.batch.borrow().plan.clone();
    let Some(plan) = plan else { return };
    let dest = window.get_dest_text().to_string();
    let items = items_from_plan(g, &plan, &dest);
    run_submit(g, &items, paused);
}

/// The durable admission loop. Every accepted id and every failure is
/// recorded against its exact URL; the report is the submission contract.
fn run_submit(g: &Rc<Gui>, items: &[Item], paused: bool) -> Report {
    let report = batch::submit(items, |item| {
        let mut req = AddRequest::new(&item.url);
        if let Some(dest) = &item.dest {
            req = req.dest_dir(dest);
        }
        req = req.start_paused(paused);
        g.engine.add(req).map_err(|e| e.to_string())
    });
    let mut session = g.batch.borrow_mut();
    session.report = Some(report.clone());
    session.last_paused = paused;
    drop(session);
    show_report(g, &report);
    crate::state::refresh_ui(g);
    report
}

/// Retry only the unresolved URLs from the last report, with the current
/// destination/duplicate choices. Accepted tasks are never re-added.
fn retry_unresolved(g: &Rc<Gui>) {
    let unresolved = g
        .batch
        .borrow()
        .report
        .as_ref()
        .map(|r| r.unresolved())
        .unwrap_or_default();
    if unresolved.is_empty() {
        return;
    }
    let Some(window) = window(g) else { return };
    let dest = window.get_dest_text().to_string();
    let dest = dest.trim().to_string();
    let snap = g.engine.snapshot();
    let skip_dup = window.get_skip_duplicates();
    let items: Vec<Item> = unresolved
        .into_iter()
        .map(|url| Item {
            skip: skip_dup && !draft::find_duplicates(&url, &snap).is_empty(),
            url,
            dest: if dest.is_empty() {
                None
            } else {
                Some(dest.clone())
            },
        })
        .collect();
    let paused = g.batch.borrow().last_paused;
    let retry = batch::submit(&items, |item| {
        let mut req = AddRequest::new(&item.url);
        if let Some(dest) = &item.dest {
            req = req.dest_dir(dest);
        }
        req = req.start_paused(paused);
        g.engine.add(req).map_err(|e| e.to_string())
    });
    let mut merged = g.batch.borrow().report.clone().unwrap_or_default();
    merged.merge_retry(retry);
    g.batch.borrow_mut().report = Some(merged.clone());
    show_report(g, &merged);
    crate::state::refresh_ui(g);
}

/// Render the per-item outcome: counts, every failure with its real error,
/// and the accepted ids (decimal strings, lossless). Very large accepted
/// lists show the first ids plus the exact remainder count; the full
/// lossless report stays in the session.
fn show_report(g: &Rc<Gui>, report: &Report) {
    let Some(window) = window(g) else { return };
    let mut text = format!(
        "{}: {}  ·  {}: {}  ·  {}: {}",
        tr(g, "Accepted"),
        report.accepted.len(),
        tr(g, "Failed"),
        report.failed.len(),
        tr(g, "Skipped"),
        report.skipped.len()
    );
    const ID_CAP: usize = 100;
    if !report.accepted.is_empty() {
        let ids: Vec<String> = report
            .accepted
            .iter()
            .take(ID_CAP)
            .map(|(url, id)| format!("#{id} {url}"))
            .collect();
        text.push_str(&format!("\n{}", ids.join("\n")));
        if report.accepted.len() > ID_CAP {
            text.push_str(&format!(
                "\n… {} {}",
                report.accepted.len() - ID_CAP,
                tr(g, "more accepted (all listed in the task list)")
            ));
        }
    }
    for failure in &report.failed {
        text.push_str(&format!(
            "\n{}: {} — {}",
            tr(g, "FAILED"),
            failure.url,
            failure.error
        ));
    }
    window.set_result_text(SharedString::from(text));
    window.set_result_error(!report.failed.is_empty());
    window.set_can_retry(!report.failed.is_empty());
}

fn paint(g: &Rc<Gui>) {
    let Some(ui) = g.ui.upgrade() else { return };
    let Some(window) = window(g) else { return };
     let lang = ui.get_language_index();
     let theme = ui.get_theme_index();
     let accent = ui.get_accent_index();
     let family = ui.get_theme_family();
     let frosted = ui.get_theme_frosted();
     window.set_language_index(lang);
     window.set_theme_index(theme);
     window.set_accent_index(accent);
     window.set_theme_family(family);
     window.set_theme_frosted(frosted);
     window.invoke_apply_appearance();
     crate::kit_frame::follow_main_theme(&ui, &window.global::<crate::Theme>());
     crate::glyphs::dress(&window.global(), &window.global(), &window.global(), &window.global());
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{gui_for_test_with_ui, refresh_ui, test_platform};
    use slint::Model;
    use std::sync::Arc;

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
            "udm-a6-session-{}-{}-{}",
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

    struct Fixture {
        _dir: Dir,
        engine: Arc<usagi::Engine>,
        g: Rc<Gui>,
        ui: crate::AppWindow,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            close(&self.g);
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
        let g = gui_for_test_with_ui(engine.clone(), None, ui.as_weak());
        refresh_ui(&g);
        Fixture {
            _dir: dir,
            engine,
            g,
            ui,
        }
    }

    fn win(g: &Rc<Gui>) -> Rc<crate::BatchWindow> {
        window(g).expect("batch window")
    }

    fn set_plan(g: &Rc<Gui>, pattern: &str, range: &str, width: &str) {
        let w = win(g);
        w.set_pattern_text(pattern.into());
        w.set_range_text(range.into());
        w.set_width_text(width.into());
        // Slint does not deliver `changed` from Rust setters; pump the
        // edited callback explicitly, as the quick-add tests do.
        w.invoke_edited();
    }

    #[test]
    fn open_edit_previews_without_tasks_or_network() {
        let f = fixture();
        open(&f.g);
        set_plan(&f.g, "https://a.test/f*.bin", "1..3", "3");
        let w = win(&f.g);
        assert!(w.get_can_submit());
        assert!(w.get_error_text().is_empty());
        assert!(w.get_preview_text().to_string().contains("Total: 3"));
        assert_eq!(w.get_rows().row_count(), 3);
        // GA4: an idle engine plus a fully reviewed plan still has no task
        // and the session never probes.
        assert!(f.engine.snapshot().is_empty());
        assert!(f.g.batch.borrow().plan.is_some());
    }

    #[test]
    fn whole_plan_errors_block_submission() {
        let f = fixture();
        open(&f.g);
        for (pattern, range, width) in [
            ("https://a.test/f*.bin", "5..1", "0"),
            ("https://a.test/*/*.bin", "1..3", "0"),
            ("https://a.test/f*.bin", "0..10000", "0"),
            ("https://a.test/f*.bin", "1..3", "abc"),
            ("ftp://a.test/f*.bin", "1..3", "0"),
        ] {
            set_plan(&f.g, pattern, range, width);
            let w = win(&f.g);
            assert!(!w.get_can_submit(), "{pattern} {range} {width}");
            assert!(!w.get_error_text().is_empty(), "{pattern} {range} {width}");
            assert!(f.g.batch.borrow().plan.is_none());
        }
        assert!(f.engine.snapshot().is_empty());
    }

    #[test]
    fn large_batch_requires_explicit_ack() {
        let f = fixture();
        open(&f.g);
        set_plan(&f.g, "https://a.test/p*.html", "0..100", "0");
        let w = win(&f.g);
        assert!(w.get_needs_ack());
        assert!(!w.get_can_submit());
        assert_eq!(w.get_rows().row_count(), batch::PREVIEW_CAP);
        // Start without the acknowledgment creates nothing.
        w.invoke_start();
        assert!(f.engine.snapshot().is_empty());
        assert!(w.get_result_text().to_string().contains("large-batch"));
        w.set_ack_large(true);
        w.invoke_edited();
        assert!(w.get_can_submit());
        w.invoke_start();
        assert_eq!(f.engine.snapshot().len(), 101);
    }

    #[test]
    fn start_reports_exact_ids_and_later_is_paused() {
        let f = fixture();
        open(&f.g);
        set_plan(&f.g, "https://a.test/f*.bin", "1..3", "0");
        let w = win(&f.g);
        w.invoke_later();
        let snap = f.engine.snapshot();
        assert_eq!(snap.len(), 3);
        assert!(snap.iter().all(|s| s.state == usagi::TaskState::Paused));
        let report = f.g.batch.borrow().report.clone().unwrap();
        assert_eq!(report.accepted.len(), 3);
        assert!(report.failed.is_empty());
        let mut ids: Vec<u64> = report.accepted.iter().map(|(_, id)| *id).collect();
        ids.sort_unstable();
        let mut snap_ids: Vec<u64> = snap.iter().map(|s| s.id).collect();
        snap_ids.sort_unstable();
        assert_eq!(ids, snap_ids, "reported ids must equal the real task ids");
        assert!(!w.get_can_retry());
    }

    #[test]
    fn real_partial_failure_then_retry_only_unresolved() {
        let f = fixture();
        open(&f.g);
        // A real engine partial failure: one explicit destination is an
        // existing file, so create_dir_all fails for exactly that item.
        let blocked = f._dir.root.join("blocked");
        std::fs::write(&blocked, b"not a dir").unwrap();
        let good = f._dir.root.join("good");
        let items = vec![
            Item {
                url: "https://a.test/1.bin".into(),
                dest: Some(good.to_string_lossy().into()),
                skip: false,
            },
            Item {
                url: "https://a.test/2.bin".into(),
                dest: Some(blocked.to_string_lossy().into()),
                skip: false,
            },
            Item {
                url: "https://a.test/3.bin".into(),
                dest: Some(good.to_string_lossy().into()),
                skip: false,
            },
        ];
        let report = run_submit(&f.g, &items, true);
        assert_eq!(report.accepted.len(), 2);
        assert_eq!(report.failed.len(), 1);
        assert_eq!(report.failed[0].url, "https://a.test/2.bin");
        assert!(!report.failed[0].error.is_empty());
        assert_eq!(f.engine.snapshot().len(), 2);
        let w = win(&f.g);
        assert!(w.get_can_retry());
        assert!(w.get_result_text().to_string().contains("FAILED"));

        // Fix the destination and retry through the real window wiring:
        // only the unresolved URL is re-admitted, accepted ids never repeat.
        w.set_dest_text(good.to_string_lossy().to_string().into());
        w.invoke_retry();
        let merged = f.g.batch.borrow().report.clone().unwrap();
        assert_eq!(merged.accepted.len(), 3);
        assert!(merged.failed.is_empty());
        let snap = f.engine.snapshot();
        assert_eq!(snap.len(), 3);
        assert_eq!(
            snap.iter()
                .filter(|s| s.url == "https://a.test/2.bin")
                .count(),
            1,
            "retry duplicated an item"
        );
        assert!(snap.iter().all(|s| s.state == usagi::TaskState::Paused));
        assert!(!w.get_can_retry());
    }

    #[test]
    fn duplicate_policy_skips_and_reports() {
        let f = fixture();
        f.engine
            .add(AddRequest::new("https://a.test/f1.bin").start_paused(true))
            .unwrap();
        open(&f.g);
        set_plan(&f.g, "https://a.test/f*.bin", "1..3", "0");
        let w = win(&f.g);
        assert!(w.get_skip_duplicates());
        w.invoke_start();
        let report = f.g.batch.borrow().report.clone().unwrap();
        assert_eq!(report.skipped, vec!["https://a.test/f1.bin"]);
        assert_eq!(report.accepted.len(), 2);
        assert_eq!(f.engine.snapshot().len(), 3);
    }

    #[test]
    fn cancel_before_start_creates_nothing_and_drops_text() {
        let f = fixture();
        open(&f.g);
        set_plan(&f.g, "https://a.test/f*.bin", "1..3", "0");
        close(&f.g);
        assert!(f.engine.snapshot().is_empty());
        assert!(f.g.batch.borrow().plan.is_none());
        assert!(f.g.batch.borrow().report.is_none());
        open(&f.g);
        let w = win(&f.g);
        assert!(w.get_pattern_text().is_empty());
        assert!(w.get_range_text().is_empty());
        assert!(!w.get_can_submit());
    }

    #[test]
    fn title_and_labels_follow_language_on_create_paint_and_reopen() {
        let f = fixture();
        open(&f.g);
        let w = win(&f.g);
        assert_eq!(w.get_title_text(), "Batch Download");
        assert_eq!(w.get_start_label_text(), "Start Download");

        f.ui.set_language_index(1);
        refresh(&f.g);
        assert_eq!(w.get_title_text(), "Tải hàng loạt");
        assert_eq!(w.get_start_label_text(), "Bắt đầu tải");

        close(&f.g);
        f.ui.set_language_index(0);
        open(&f.g);
        let w = win(&f.g);
        assert_eq!(w.get_title_text(), "Batch Download");
        assert_eq!(w.get_start_label_text(), "Start Download");
    }

    #[test]
    fn batch_has_exactly_one_caption_close_control() {
        let source = include_str!("../ui/batch.slint");
        assert_eq!(
            source.matches("close => { root.dismiss(); }").count(),
            1,
            "the ChromeOverlay caption close must be the only close control"
        );
        assert!(
            !source.contains("label: \"\\u{00d7}\""),
            "the in-body duplicate X must stay removed; footer Cancel is a separate action"
        );
    }

    #[test]
    fn canvas_render_dump() {
        let Some(dir) = std::env::var_os("UDM_BATCH_RENDER_DIR") else { return };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = fixture();
        for (vi, dark) in [(true, true), (true, false)] {
            f.ui.set_language_index(if vi { 1 } else { 0 });
            f.ui.set_theme_index(if dark { 0 } else { 1 });
            open(&f.g);
            let w = win(&f.g);
            w.set_theme_index(if dark { 0 } else { 1 });
            w.set_language_index(if vi { 1 } else { 0 });
            w.invoke_apply_appearance();
            w.set_from_text("1".into());
            w.set_to_text("50".into());
            w.set_range_text("1..50".into());
            w.set_width_text("2".into());
            w.set_pattern_text("https://cdn.example.vn/khoa-hoc/bai-*.mp4".into());
            w.invoke_edited();
            let window = crate::state::test_platform::latest_window();
            let (width, height) = (680u32, 660u32);
            window.set_size(slint::PhysicalSize::new(width, height));
            let mut pixels = vec![slint::Rgb8Pixel::default(); (width * height) as usize];
            for _ in 0..2 {
                slint::platform::update_timers_and_animations();
                window.request_redraw();
                window.draw_if_needed(|r| {
                    r.render(&mut pixels, width as usize);
                });
            }
            let bytes: Vec<_> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
            image::save_buffer(
                dir.join(format!("batch-{}.png", if dark { "dark" } else { "light" })),
                &bytes,
                width,
                height,
                image::ColorType::Rgb8,
            )
            .unwrap();
            close(&f.g);
        }
    }
}
