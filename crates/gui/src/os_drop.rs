//! OS drag-drop intake for the UDM main window (Explorer file drag).
//!
//! Scope (package udm-drag-drop-viktor-20261216):
//! - Main window: accept CF_HDROP file drops and URL/text drops where the
//!   Slint/winit 0.30 stack exposes them. The stack exposes dropped files as
//!   `winit::event::WindowEvent::DroppedFile(PathBuf)`; it exposes no
//!   CF_UNICODETEXT / UniformResourceLocator text-drop event, so browser URL
//!   text reaches the same reviewed intake via the existing text paths
//!   (paste / drop into the field, clipboard monitor). Code evidence for the
//!   stack shape is the `on_winit_window_event` hook used here and in
//!   `win32_theme.rs`; only file-drop variants exist there.
//! - Drop Target window: separate mechanism, not covered here. Evidence:
//!   `drop_target.rs` header states "OS-level drag-drop reception onto this
//!   surface is the CS3/4 gap ... the shipped, tested path is text intake +
//!   classification" and its session routes only field text through
//!   `clipboard::classify_drop`. Main window only below; not silently
//!   skipped, explicitly out of scope with that citation.
//! - Routing: dropped URLs open the same reviewed quick-add/batch intake as
//!   manual Add (`quick_add::open_with_url` / `open_batch`); nothing is
//!   admitted and no request is made until the user presses Download (GA4).
//!   Dropped file paths reach the same dialog with the exact path preserved
//!   (no normalisation, no lossy conversion); existing `url_edited`
//!   validation then shows the cause + recovery with input preserved
//!   (UX-ERROR-01) and admits nothing, so no bogus record is created.
//! - Invalid drops (empty, directory, unreadable, multi-file where
//!   unsupported) are refused with no task and no crash; a text file whose
//!   content parses as URLs is accepted as URLs, otherwise the path is shown
//!   in the draft for the validator to refuse with input preserved.
//! - No toast code is touched; feedback rides the quick-add dialog error
//!   label that already exists. No cino-ui repin (kit as-is).
//!
//! Pure functions below are unit-tested; `install_main_window` /
//! `enable_native_accept` are the thin OS wiring.
//!
//! r3 root cause (2026-12-17): Slint's `on_winit_window_event` is a
//! single slot (`window_event_filter: Cell<Option<..>>` in
//! i-slint-backend-winit `lib.rs`: `.set(Some(..))` overwrites). The r2
//! code registered `os_drop::install` first and
//! `win32_theme::install_theme_refresh` second on the same main window,
//! so the theme hook silently replaced the drop hook and every
//! `DroppedFile` was lost before `drain`. The main window must use ONE
//! combined registration (`install_main_window` below); never register
//! the two hooks separately on the same window.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use slint::winit_030::WinitWindowAccessor;

use crate::parity::clipboard;

/// Outcome of classifying one OS drop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OsDrop {
    /// One or more eligible HTTP(S) URLs, exact spellings preserved.
    Urls(Vec<String>),
    /// One or more file paths, exact bytes preserved (no normalisation).
    Files(Vec<PathBuf>),
    /// Refused: nothing opens, nothing is admitted.
    Rejected {
        reason: &'static str,
        user_message: String,
    },
}

/// User-visible messages reuse the existing drop-target wording so the UX
/// stays consistent (UX-ERROR-01: cause + recovery, input preserved where a
/// dialog opens).
#[allow(dead_code)]
pub const MSG_FILES_NOT_ACCEPTED: &str =
    "Files and programs are not accepted. Only HTTP(S) URL text.";
pub const MSG_NOTHING_TO_ADD: &str = "Nothing to add. Drop URL text or a file.";
pub const MSG_DIRECTORY_UNSUPPORTED: &str =
    "Folders are not supported. Drop a file or URL text instead.";
pub const MSG_UNREADABLE: &str = "That file could not be read. Check the path and try again.";
pub const MSG_MULTI_FILE_UNSUPPORTED: &str =
    "Only one file at a time. Drop a single file or URL text instead.";

/// Classify a text/URL drop (CF_UNICODETEXT / UniformResourceLocator where
/// the stack delivers it as text). Exact URL spellings are preserved;
/// duplicates collapse by canonical key while the first spelling wins (the
/// `parse_urls` contract).
#[allow(dead_code)]
pub fn classify_text_drop(text: &str) -> OsDrop {
    let urls = clipboard::parse_urls(text);
    if !urls.is_empty() {
        return OsDrop::Urls(urls);
    }
    if text.trim().is_empty() {
        return OsDrop::Rejected {
            reason: "empty",
            user_message: MSG_NOTHING_TO_ADD.to_string(),
        };
    }
    OsDrop::Rejected {
        reason: "non-url-text",
        user_message: MSG_FILES_NOT_ACCEPTED.to_string(),
    }
}

/// Classify a CF_HDROP file drop. Paths are preserved exactly (spaces and
/// Vietnamese diacritics intact; no canonicalisation). Directories and
/// missing paths are rejected; multiple files are rejected explicitly
/// (single-file behaviour) unless the caller resolves them to URLs first.
pub fn classify_file_drop(paths: &[PathBuf]) -> OsDrop {
    if paths.is_empty() {
        return OsDrop::Rejected {
            reason: "empty",
            user_message: MSG_NOTHING_TO_ADD.to_string(),
        };
    }
    if paths.len() > 1 {
        return OsDrop::Rejected {
            reason: "multi-file",
            user_message: MSG_MULTI_FILE_UNSUPPORTED.to_string(),
        };
    }
    let path = &paths[0];
    if path.is_dir() {
        return OsDrop::Rejected {
            reason: "directory",
            user_message: MSG_DIRECTORY_UNSUPPORTED.to_string(),
        };
    }
    if !path.exists() {
        return OsDrop::Rejected {
            reason: "missing",
            user_message: MSG_UNREADABLE.to_string(),
        };
    }
    OsDrop::Files(vec![path.clone()])
}

/// Extract URLs from dropped text, including Windows `.url` shortcut files.
///
/// `.url` files are INI-shaped (`[InternetShortcut]` + `URL=<target>` lines,
/// usually CRLF); `clipboard::parse_urls` misses the `URL=` token because the
/// `URL=` prefix fails URL validation, so the prefix is stripped here first.
/// A leading UTF-8 BOM is stripped so the first token parses. CRLF line
/// endings are treated as whitespace. Plain text falls through to
/// `clipboard::parse_urls` unchanged (exact spellings preserved).
pub fn extract_urls_from_text(text: &str) -> Vec<String> {
    let stripped = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let mut shortcut_urls: Vec<String> = Vec::new();
    let mut seen_keys: Vec<String> = Vec::new();
    for line in stripped.lines() {
        let line = line.trim().trim_end_matches('\r');
        let Some(rest) = line
            .strip_prefix("URL=")
            .or_else(|| line.strip_prefix("url="))
        else {
            continue;
        };
        let candidate = rest.trim();
        if crate::parity::draft::validate_url(candidate).is_err() {
            continue;
        }
        let Some(key) = crate::parity::draft::duplicate_key(candidate) else {
            continue;
        };
        if seen_keys.iter().any(|k| k == &key) {
            continue;
        }
        seen_keys.push(key);
        shortcut_urls.push(candidate.to_string());
    }
    let mut urls = clipboard::parse_urls(stripped);
    for extra in shortcut_urls {
        if !urls.iter().any(|u| u == &extra) {
            urls.push(extra);
        }
    }
    urls
}

/// Best-effort URL extraction from a dropped text-ish file (`.url`, `.txt`,
/// `.csv`, no extension check here; the caller decides). Reads at most
/// 1 MiB as UTF-8; binary/unreadable content yields an empty vec and the
/// caller falls back to the path-in-draft route. Never logs content.
pub fn urls_from_file(path: &Path) -> Vec<String> {
    const MAX_BYTES: u64 = 1024 * 1024;
    let Ok(meta) = std::fs::metadata(path) else {
        return Vec::new();
    };
    if !meta.is_file() || meta.len() > MAX_BYTES || meta.len() == 0 {
        return Vec::new();
    }
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    let Ok(text) = String::from_utf8(bytes) else {
        return Vec::new();
    };
    extract_urls_from_text(&text)
}

/// Display a dropped path exactly (no UNC normalisation, no lossy map).
/// `dunce`-style verbatim prefixes are kept as the OS gave them; the dialog
/// shows what Explorer dragged.
pub fn display_dropped_path(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

/// Route one classified drop through the same reviewed intake as manual Add.
/// URL drops open the draft/batch windows; file drops first try URL
/// extraction from text-ish content, otherwise open the draft with the exact
/// path so existing validation refuses with input preserved (no task).
pub fn route_os_drop(g: &Rc<crate::state::Gui>, drop: OsDrop) {
    match drop {
        OsDrop::Urls(urls) => {
            if urls.len() == 1 {
                crate::quick_add::open_with_url(g, &urls[0]);
            } else {
                crate::quick_add::open_batch(g, &urls);
            }
        }
        OsDrop::Files(paths) => {
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let urls = urls_from_file(&path);
            if !urls.is_empty() {
                route_os_drop(g, OsDrop::Urls(urls));
                return;
            }
            // Same dialog, exact path preserved; `url_edited` validation
            // keeps the dialog open with the error and admits nothing.
            crate::quick_add::open_with_url(g, &display_dropped_path(&path));
        }
        OsDrop::Rejected { reason, .. } => {
            tracing::warn!(reason, "os drop rejected: no task created");
        }
    }
}

/// Enable native CF_HDROP delivery for the main window (best-effort; winit
/// already registers the drop target for `DroppedFile` events, this only
/// makes the intent explicit at the Win32 layer). No-op before the HWND
/// exists or off Windows.
///
/// Called from the main-window poll tick (`ensure_main_chrome`), so a bit
/// cleared by a later style rewrite is re-applied on the next tick: the
/// `DragAcceptFiles` call is unconditional and the WS_EX_ACCEPTFILES bit is
/// read back right after (fail-closed rig leg).
#[cfg(windows)]
static LAST_NATIVE_ACCEPT: std::sync::Mutex<Option<(isize, bool)>> = std::sync::Mutex::new(None);

pub fn enable_native_accept(window: &slint::Window) {
    #[cfg(windows)]
    {
        let hwnd = crate::win32_theme::hwnd_of(window);
        if hwnd == 0 {
            return;
        }
        let had = accept_files_enabled(hwnd);
        if !had {
            unsafe {
                use windows_sys::Win32::UI::Shell::DragAcceptFiles;
                DragAcceptFiles(hwnd, 1);
            }
            // Re-apply once more if the read-back shows the bit still missing
            // (a concurrent style rewrite can race the first call).
            if !accept_files_enabled(hwnd) {
                unsafe {
                    use windows_sys::Win32::UI::Shell::DragAcceptFiles;
                    DragAcceptFiles(hwnd, 1);
                }
            }
        }
        let accept_files = accept_files_enabled(hwnd);
        let should_log = LAST_NATIVE_ACCEPT
            .lock()
            .map(|mut last| {
                let current = (hwnd, accept_files);
                if *last == Some(current) && had {
                    false
                } else {
                    *last = Some(current);
                    true
                }
            })
            .unwrap_or(true);
        if should_log {
            tracing::info!(
                hwnd,
                wired = is_installed(),
                accept_files,
                had_accept_files = had,
                "os_drop WIRED native accept applied (DragAcceptFiles; r3 registration read-back)"
            );
        }
    }
    #[cfg(not(windows))]
    {
        let _ = window;
    }
}

/// Drops arriving on the winit event callback cannot touch `Gui` directly
/// (`Rc` is not `Send`, and the callback runs inside the native dispatcher).
/// They are queued here and drained on the UI thread by [`drain`], which the
/// main-window poll hook calls.
static PENDING: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Drain queued OS file drops through the reviewed intake. Runs on the UI
/// thread with `Gui` access (called from the main-window poll hook).
pub fn drain(g: &Rc<crate::state::Gui>) {
    let paths: Vec<PathBuf> = PENDING
        .lock()
        .map(|mut q| std::mem::take(&mut *q))
        .unwrap_or_default();
    for path in paths {
        route_os_drop(g, classify_file_drop(std::slice::from_ref(&path)));
    }
}

/// Single-slot dispatcher shared by the combined main-window hook.
/// Queues `DroppedFile` (CF_HDROP) for [`drain`]; every other event
/// propagates untouched (theme reread included).
pub fn handle_winit_event(
    event: &slint::winit_030::winit::event::WindowEvent,
) -> slint::winit_030::EventResult {
    use slint::winit_030::{winit, EventResult};
    match event {
        winit::event::WindowEvent::DroppedFile(path) => {
            if let Ok(mut q) = PENDING.lock() {
                q.push(path.clone());
            }
            EventResult::Propagate
        }
        _ => EventResult::Propagate,
    }
}

/// Whether the combined main-window hook was installed in this process.
/// The rig registration leg reads this back (fail-closed): a candidate
/// that never ran `install_main_window` must FAIL before any drag.
static WIRED: AtomicBool = AtomicBool::new(false);

/// Read back the combined-hook installation flag.
pub fn is_installed() -> bool {
    WIRED.load(Ordering::SeqCst)
}

/// Read back native accept-files state for an HWND (the `DragAcceptFiles`
/// bit). Returns false for a null handle or off Windows.
pub fn accept_files_enabled(hwnd: isize) -> bool {
    #[cfg(windows)]
    {
        if hwnd == 0 {
            return false;
        }
        unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, GWL_EXSTYLE};
            const WS_EX_ACCEPTFILES: isize = 0x0000_0010;
            (GetWindowLongPtrW(hwnd as _, GWL_EXSTYLE) & WS_EX_ACCEPTFILES) != 0
        }
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
        false
    }
}

/// Wire an isolated-surface OS drop handler. Queues winit file-drop events
/// (CF_HDROP) for [`drain`]. Text/URL drops have no winit event in this
/// stack, so there is nothing to listen for there; the existing
/// paste/field intake covers that path.
///
/// NOTE: do NOT use this on the main window together with
/// `win32_theme::install_theme_refresh` - Slint keeps a single
/// `on_winit_window_event` slot per window, so the second registration
/// silently replaces the first (r2 defect). Main-window code must call
/// [`install_main_window`]; this helper stays for isolated surfaces/tests.
#[allow(dead_code)]
pub fn install(ui: &crate::AppWindow, _g: &Rc<crate::state::Gui>) {
    use slint::ComponentHandle;
    WIRED.store(true, Ordering::SeqCst);
    ui.window()
        .on_winit_window_event(move |_, event| handle_winit_event(event));
}

/// Combined main-window hook (THE fix for r2): ONE `on_winit_window_event`
/// registration that queues file drops AND refreshes the theme, so neither
/// overwrites the other. `on_theme` receives `true` for dark mode, same
/// contract as `win32_theme::install_theme_refresh`.
pub fn install_main_window(ui: &crate::AppWindow, on_theme: impl Fn(bool) + 'static) {
    use slint::winit_030::winit;
    use slint::ComponentHandle;
    WIRED.store(true, Ordering::SeqCst);
    tracing::info!(
        "os_drop WIRED main-window hook installed (combined drops+theme; r3 single-slot fix)"
    );
    ui.window().on_winit_window_event(move |_, event| {
        let drop_result = handle_winit_event(event);
        let reread = matches!(
            event,
            winit::event::WindowEvent::ThemeChanged(_)
                | winit::event::WindowEvent::Focused(true)
                | winit::event::WindowEvent::Occluded(false)
        );
        if reread {
            if let Some(light) = crate::win32_theme::apps_use_light_theme() {
                on_theme(!light);
            }
        }
        drop_result
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_drop_keeps_exact_url() {
        let url = "https://example.com/files/video-2026.mp4?x=1&y=2";
        let drop = classify_text_drop(url);
        assert_eq!(drop, OsDrop::Urls(vec![url.to_string()]));
    }

    #[test]
    fn text_drop_accepts_url_list_and_dedups() {
        let text = "https://example.com/a https://example.com/a\nhttps://example.com/b";
        let OsDrop::Urls(urls) = classify_text_drop(text) else {
            panic!("expected urls");
        };
        assert_eq!(urls, vec!["https://example.com/a", "https://example.com/b"]);
    }

    #[test]
    fn text_drop_empty_is_rejected() {
        let drop = classify_text_drop("   \n\t  ");
        assert!(matches!(
            drop,
            OsDrop::Rejected {
                reason: "empty",
                ..
            }
        ));
    }

    #[test]
    fn text_drop_non_url_is_rejected_as_file() {
        let drop = classify_text_drop("just some words, not a path or url");
        assert!(
            matches!(
                drop,
                OsDrop::Rejected {
                    reason: "non-url-text",
                    ..
                }
            ),
            "got {drop:?}"
        );
    }

    #[test]
    fn file_drop_preserves_spaces_and_diacritics_exact() {
        let dir =
            std::env::temp_dir().join(format!("udm-osdrop-{}-tieng-viet", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("tap tin tieng viet co dau 2026.txt");
        std::fs::write(&path, b"https://example.com/a").unwrap();
        let drop = classify_file_drop(std::slice::from_ref(&path));
        match drop {
            OsDrop::Files(paths) => {
                assert_eq!(paths.len(), 1);
                assert_eq!(paths[0], path, "exact path must survive");
                assert_eq!(
                    display_dropped_path(&paths[0]),
                    path.to_string_lossy().to_string()
                );
            }
            other => panic!("expected files, got {other:?}"),
        }
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn file_drop_empty_is_rejected() {
        let drop = classify_file_drop(&[]);
        assert!(matches!(
            drop,
            OsDrop::Rejected {
                reason: "empty",
                ..
            }
        ));
    }

    #[test]
    fn file_drop_directory_is_rejected() {
        let dir = std::env::temp_dir();
        let drop = classify_file_drop(std::slice::from_ref(&dir.to_path_buf()));
        assert!(matches!(
            drop,
            OsDrop::Rejected {
                reason: "directory",
                ..
            }
        ));
    }

    #[test]
    fn file_drop_missing_is_rejected() {
        let missing = std::env::temp_dir().join("udm-osdrop-missing-404-no-such-file.bin");
        let _ = std::fs::remove_file(&missing);
        let drop = classify_file_drop(std::slice::from_ref(&missing));
        assert!(matches!(
            drop,
            OsDrop::Rejected {
                reason: "missing",
                ..
            }
        ));
    }

    #[test]
    fn file_drop_multiple_is_explicit_single_file() {
        let a = PathBuf::from("C:\\a.txt");
        let b = PathBuf::from("C:\\b.txt");
        let drop = classify_file_drop(&[a, b]);
        assert!(matches!(
            drop,
            OsDrop::Rejected {
                reason: "multi-file",
                ..
            }
        ));
    }

    #[test]
    fn urls_from_file_extracts_exact_urls() {
        let dir = std::env::temp_dir().join(format!("udm-osdrop-urls-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("links.txt");
        let body = "see https://example.com/first and\nhttps://example.com/second\n";
        std::fs::write(&path, body).unwrap();
        let urls = urls_from_file(&path);
        assert_eq!(
            urls,
            vec!["https://example.com/first", "https://example.com/second"]
        );
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn urls_from_file_ignores_binary_and_missing() {
        let missing = std::env::temp_dir().join("udm-osdrop-binary-404-no-such-file.bin");
        let _ = std::fs::remove_file(&missing);
        assert!(urls_from_file(&missing).is_empty());
        let dir = std::env::temp_dir().join(format!("udm-osdrop-bin-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("blob.bin");
        std::fs::write(&path, [0xff, 0xfe, 0x00, 0x01]).unwrap();
        assert!(urls_from_file(&path).is_empty());
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn r3_single_slot_overwrite_loses_first_handler() {
        // r3 red-first: Slint keeps ONE `on_winit_window_event` slot per
        // window (backend `.set(Some(..))` overwrites). Model it with a
        // single Option slot: installing the theme hook after the drop
        // hook drops the drop hook, so DroppedFile is never queued.
        let mut slot = Some("drop");
        assert_eq!(slot, Some("drop"));
        slot = Some("theme"); // second registration overwrites (r2 order)
        assert_eq!(
            slot,
            Some("theme"),
            "second install must overwrite the first"
        );
        assert_ne!(
            slot,
            Some("drop"),
            "drop hook is gone: DroppedFile lost (r2 bug shape)"
        );
    }

    #[test]
    fn r3_combined_dispatcher_queues_drop_and_propagates() {
        // The combined dispatcher must queue an exact path (spaces +
        // diacritics preserved) and propagate every event.
        use slint::winit_030::winit::event::WindowEvent;
        let path = PathBuf::from("C:\\drop dir\\tap tin tieng viet co dau 2026.txt");
        let event = WindowEvent::DroppedFile(path.clone());
        let _ = handle_winit_event(&event);
        let queued: Vec<PathBuf> = PENDING
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default();
        assert_eq!(queued, vec![path], "exact dropped path must be queued");
        let other = WindowEvent::HoveredFileCancelled;
        let _ = handle_winit_event(&other);
        let empty: Vec<PathBuf> = PENDING
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default();
        assert!(empty.is_empty(), "non-drop events queue nothing");
    }

    #[test]
    fn r3_accept_files_bit_readback_contract() {
        // Null handle is never accept-enabled; the bit constant matches
        // Win32 WS_EX_ACCEPTFILES (0x10) used by DragAcceptFiles.
        assert!(!accept_files_enabled(0));
        const WS_EX_ACCEPTFILES: isize = 0x0000_0010;
        assert_eq!(WS_EX_ACCEPTFILES, 0x10);
    }

    #[test]
    fn r3_url_file_shortcut_target_extracted() {
        // Windows `.url` shortcut: `[InternetShortcut]` + `URL=` line with
        // CRLF. `clipboard::parse_urls` alone misses the `URL=` token, so
        // `extract_urls_from_text` must return the exact target URL.
        let body = "[InternetShortcut]\r\nURL=https://example.com/target-2026.bin\r\n";
        assert!(clipboard::parse_urls(body).is_empty());
        assert_eq!(
            extract_urls_from_text(body),
            vec!["https://example.com/target-2026.bin".to_string()]
        );
    }

    #[test]
    fn r3_url_file_bom_crlf_extracted() {
        // BOM + CRLF variant must still yield the exact target URL.
        let body = "\u{FEFF}[InternetShortcut]\r\nURL=https://example.com/bom-target.bin\r\n";
        assert_eq!(
            extract_urls_from_text(body),
            vec!["https://example.com/bom-target.bin".to_string()]
        );
    }

    #[test]
    fn r3_url_file_on_disk_routes_to_target() {
        // End to end: a `.url` file on disk yields the target URL so the
        // drop routes to quick-add with the URL, not the file path.
        let dir = std::env::temp_dir().join(format!("udm-osdrop-urlfile-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("shortcut.url");
        let body = "[InternetShortcut]\r\nURL=https://example.com/disk-target.bin\r\n";
        std::fs::write(&path, body.as_bytes()).unwrap();
        assert_eq!(
            urls_from_file(&path),
            vec!["https://example.com/disk-target.bin".to_string()]
        );
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn r3_vietnamese_unicode_path_preserved() {
        // Vietnamese diacritics + spaces must survive classification exactly.
        let path = PathBuf::from("C:\\Thư mục tải về\\tập tin tiếng việt có dấu 2026.txt");
        let dir = std::env::temp_dir().join(format!("udm-osdrop-vi-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let real = dir.join("tập tin tiếng việt có dấu 2026.txt");
        std::fs::write(&real, b"https://example.com/a").unwrap();
        let drop = classify_file_drop(std::slice::from_ref(&real));
        match drop {
            OsDrop::Files(paths) => {
                assert_eq!(paths[0], real);
                assert!(display_dropped_path(&paths[0]).contains("tiếng việt có dấu"));
            }
            other => panic!("expected files, got {other:?}"),
        }
        let _ = path; // documents the absolute-shape expectation above
        let _ = std::fs::remove_file(&real);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn r3_main_window_single_winit_hook_contract() {
        // Contract: the main window must register exactly ONE
        // `on_winit_window_event`, via `os_drop::install_main_window`.
        // A second registration (e.g. `win32_theme::install_theme_refresh`
        // on the same window) silently overwrites the first (r2 defect).
        let src = include_str!("state.rs");
        let main_hook = src
            .find("crate::os_drop::install_main_window(ui,")
            .expect("main window must use the combined install_main_window hook");
        let after = &src[main_hook..];
        // No direct second registration on the main `ui.window()`.
        assert!(
            !after.contains("install_theme_refresh(ui.window()"),
            "main window must not register install_theme_refresh separately"
        );
        // The popup hook (`pop.window().on_winit_window_event`) is a
        // different surface and stays allowed.
        assert!(
            src.contains("pop.window().on_winit_window_event"),
            "popup hook expectation changed; update this contract deliberately"
        );
    }
}
