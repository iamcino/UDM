//! IDM-parity clipboard & drop intake (A4). Opt-in, off by default. The
//! pure intake logic here parses eligible HTTP(S) URL text, ignores
//! non-URLs, suppresses the app's own copy-out and deduplicates in memory.
//! It never touches the network, never logs clipboard content and never
//! saves nonaccepted text: a rejected clipboard string is dropped, not
//! persisted. GA4: nothing here probes or downloads — intake only opens the
//! reviewed draft (A5) or the explicit batch preview, and the server sees
//! no request until the user presses Start.
//!
//! The Windows listener is a message-only window on its own thread so it
//! does not depend on Slint's event loop exposing WM_CLIPBOARDUPDATE. It
//! reads the clipboard only while monitoring is enabled and forwards raw
//! text to the GUI, which runs it through [`ClipboardMonitor::ingest`].

use std::collections::VecDeque;

use super::draft;

/// A single eligible URL opens the reviewed quick-add draft; a URL list
/// opens the explicit batch preview (the multi-URL Add intake). IDM routes
/// lists to batch rather than auto-starting; UDM keeps the review step.
pub const BATCH_THRESHOLD: usize = 2;

/// Bounded in-memory dedup window. Only canonical URL keys live here, never
/// the raw clipboard text, and it is cleared on disable so no ephemeral
/// clipboard content outlives the opt-in.
const DEDUP_CAP: usize = 64;

/// Extract eligible HTTP(S) URLs from arbitrary clipboard/drop text. Tokens
/// are split on whitespace (URLs never contain raw whitespace); non-URLs
/// are ignored. Duplicates within the text collapse by canonical key while
/// the first spelling is kept for display. Order is preserved.
pub fn parse_urls(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for token in text.split_whitespace() {
        let t = token.trim();
        if t.is_empty() || draft::validate_url(t).is_err() {
            continue;
        }
        let Some(key) = draft::duplicate_key(t) else {
            continue;
        };
        if seen.iter().any(|k| k == &key) {
            continue;
        }
        seen.push(key);
        out.push(t.to_string());
    }
    out
}

/// Where an accepted intake goes: one URL to the reviewed draft, a list to
/// the explicit batch preview. `None` when there is nothing to admit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    Draft(String),
    Batch(Vec<String>),
}

pub fn route(urls: Vec<String>) -> Option<Route> {
    match urls.len() {
        0 => None,
        1 => Some(Route::Draft(urls.into_iter().next().expect("len 1"))),
        _ => Some(Route::Batch(urls)),
    }
}

/// A drop is either URL text (accepted into the reviewed path) or file
/// content (rejected). A dropped file path or executable never creates a
/// task and is never executed; it is classified as `File` so the UI can say
/// so honestly. Empty/whitespace drops are `Ignored`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DropContent {
    Urls(Vec<String>),
    File,
    Ignored,
}

pub fn classify_drop(text: &str) -> DropContent {
    let urls = parse_urls(text);
    if !urls.is_empty() {
        return DropContent::Urls(urls);
    }
    if text.trim().is_empty() {
        DropContent::Ignored
    } else {
        DropContent::File
    }
}

/// Outcome of feeding clipboard text to the monitor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Intake {
    /// Disabled, non-URL, self-copy, already-seen or contended owner: the
    /// text is dropped without a prompt and without being stored.
    Ignored,
    Urls(Vec<String>),
}

/// In-memory clipboard intake state. Holds only canonical URL keys (never
/// raw clipboard text) and only while enabled. The app's own copy-out is
/// suppressed by seeding the dedup window with the copied keys, so the
/// listener firing on our own copy finds them already seen and ignores it.
#[derive(Default)]
pub struct ClipboardMonitor {
    enabled: bool,
    seen: VecDeque<String>,
}

impl ClipboardMonitor {
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Enable/disable monitoring. Disabling drops all ephemeral keys so no
    /// clipboard-derived state outlives the opt-in; re-enabling starts fresh.
    pub fn set_enabled(&mut self, on: bool) {
        if !on {
            self.seen.clear();
        }
        self.enabled = on;
    }

    /// Record the app's own copy-out so the listener does not prompt on it.
    /// Seeding the dedup window with the copied URL keys suppresses the next
    /// ingest of the same resource (repeated self-copy included).
    pub fn note_self_copy(&mut self, text: &str) {
        for url in parse_urls(text) {
            if let Some(key) = draft::duplicate_key(&url) {
                self.remember(key);
            }
        }
    }

    /// Feed raw clipboard text. Returns the eligible, not-yet-seen URLs, or
    /// `Ignored`. Never stores rejected text. A contended clipboard owner
    /// yields empty/None text upstream, which lands here as `Ignored`.
    pub fn ingest(&mut self, text: &str) -> Intake {
        if !self.enabled {
            return Intake::Ignored;
        }
        let urls = parse_urls(text);
        if urls.is_empty() {
            return Intake::Ignored;
        }
        let mut fresh: Vec<String> = Vec::new();
        for url in urls {
            let Some(key) = draft::duplicate_key(&url) else {
                continue;
            };
            if self.seen.iter().any(|k| k == &key) {
                continue;
            }
            self.remember(key);
            fresh.push(url);
        }
        if fresh.is_empty() {
            Intake::Ignored
        } else {
            Intake::Urls(fresh)
        }
    }

    fn remember(&mut self, key: String) {
        if self.seen.iter().any(|k| k == &key) {
            return;
        }
        self.seen.push_back(key);
        while self.seen.len() > DEDUP_CAP {
            self.seen.pop_front();
        }
    }
}

/// The Windows clipboard listener: a message-only window on a dedicated
/// thread that receives WM_CLIPBOARDUPDATE and forwards clipboard text to
/// the GUI over a channel. Created only on opt-in; `stop` unregisters the
/// listener and ends the thread, dropping all ephemeral text.
#[cfg(target_os = "windows")]
pub mod native {
    use std::sync::mpsc::{channel, Sender};
    use std::thread::JoinHandle;

    use windows_sys::Win32::Foundation::{
        GetLastError, ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, WPARAM,
    };
    use windows_sys::Win32::System::DataExchange::{
        AddClipboardFormatListener, RemoveClipboardFormatListener,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
        PostMessageW, RegisterClassW, TranslateMessage, HWND_MESSAGE, MSG, WM_APP,
        WM_CLIPBOARDUPDATE, WNDCLASSW,
    };

    /// Custom stop message: cleanup runs on the listener thread because
    /// DestroyWindow must be called from the thread that created the window.
    const WM_STOP: u32 = WM_APP + 1;

    thread_local! {
        static SENDER: std::cell::RefCell<Option<Sender<String>>> =
            const { std::cell::RefCell::new(None) };
    }

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match msg {
            WM_CLIPBOARDUPDATE => {
                // Read only while the listener exists (i.e. opted in). A
                // contended owner returns None and nothing is forwarded.
                if let Some(text) = crate::state::read_clipboard_text() {
                    SENDER.with(|s| {
                        if let Some(tx) = s.borrow().as_ref() {
                            let _ = tx.send(text);
                        }
                    });
                }
                0
            }
            WM_STOP => {
                RemoveClipboardFormatListener(hwnd);
                DestroyWindow(hwnd);
                windows_sys::Win32::UI::WindowsAndMessaging::PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }

    pub struct Listener {
        hwnd: HWND,
        handle: Option<JoinHandle<()>>,
    }

    impl Listener {
        /// Spawn the listener thread. Returns the listener handle and the
        /// receiver the GUI drains. `None` if the window cannot be created.
        pub fn start() -> Option<(Listener, std::sync::mpsc::Receiver<String>)> {
            let (tx, rx) = channel::<String>();
            let (hwnd_tx, hwnd_rx) = channel::<HWND>();
            let handle = std::thread::spawn(move || {
                SENDER.with(|s| *s.borrow_mut() = Some(tx));
                unsafe {
                    let hinstance = GetModuleHandleW(std::ptr::null());
                    let class_name: Vec<u16> = "UDMClipboardListener\0"
                        .encode_utf16()
                        .collect();
                    let wc = WNDCLASSW {
                        lpfnWndProc: Some(wndproc),
                        hInstance: hinstance,
                        lpszClassName: class_name.as_ptr(),
                        ..std::mem::zeroed()
                    };
                    // The class lives for the whole process; a re-enable (or
                    // a second listener) finds it already registered, which
                    // is success, not a failure to start watching.
                    if RegisterClassW(&wc) == 0
                        && GetLastError() != ERROR_CLASS_ALREADY_EXISTS
                    {
                        let _ = hwnd_tx.send(0);
                        return;
                    }
                    let hwnd = CreateWindowExW(
                        0,
                        class_name.as_ptr(),
                        std::ptr::null(),
                        0,
                        0,
                        0,
                        0,
                        0,
                        HWND_MESSAGE,
                        0,
                        hinstance,
                        std::ptr::null(),
                    );
                    if hwnd == 0 {
                        let _ = hwnd_tx.send(0);
                        return;
                    }
                    AddClipboardFormatListener(hwnd);
                    let _ = hwnd_tx.send(hwnd);
                    let mut msg: MSG = std::mem::zeroed();
                    while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                SENDER.with(|s| *s.borrow_mut() = None);
            });
            let hwnd = hwnd_rx.recv().ok()?;
            if hwnd == 0 {
                let _ = handle.join();
                return None;
            }
            Some((
                Listener {
                    hwnd,
                    handle: Some(handle),
                },
                rx,
            ))
        }

        /// Unregister the listener and end the thread. Idempotent.
        pub fn stop(&mut self) {
            unsafe {
                PostMessageW(self.hwnd, WM_STOP, 0, 0);
            }
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            self.stop();
        }
    }
}

/// Clipboard watching is a Windows surface (the product targets Windows 11).
/// Elsewhere the opt-in persists but no listener runs, so intake stays inert.
#[cfg(not(target_os = "windows"))]
pub mod native {
    use std::sync::mpsc::Receiver;

    pub struct Listener;

    impl Listener {
        pub fn start() -> Option<(Listener, Receiver<String>)> {
            None
        }
        pub fn stop(&mut self) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_keeps_only_eligible_http_urls_in_order() {
        let text = "see https://a.test/x.bin and http://b.test/y.iso\nftp://c.test/z ftp://no";
        assert_eq!(
            parse_urls(text),
            vec!["https://a.test/x.bin", "http://b.test/y.iso"]
        );
    }

    #[test]
    fn parse_ignores_non_url_private_and_garbage_text() {
        assert!(parse_urls("just some notes").is_empty());
        assert!(parse_urls("").is_empty());
        assert!(parse_urls("file:///C:/secret.txt").is_empty());
        assert!(parse_urls("javascript:alert(1)").is_empty());
        assert!(parse_urls("C:\\Users\\me\\app.exe").is_empty());
        // A bare host without a scheme is not an eligible URL.
        assert!(parse_urls("example.test/a.bin").is_empty());
    }

    #[test]
    fn parse_collapses_duplicates_by_canonical_key() {
        let text = "https://a.test/x.bin HTTPS://A.test:443/x.bin#frag https://a.test/x.bin";
        assert_eq!(parse_urls(text), vec!["https://a.test/x.bin"]);
    }

    #[test]
    fn disabled_monitor_ignores_everything() {
        let mut m = ClipboardMonitor::default();
        assert!(!m.is_enabled());
        assert_eq!(m.ingest("https://a.test/x.bin"), Intake::Ignored);
    }

    #[test]
    fn enabled_monitor_prompts_once_then_dedups() {
        let mut m = ClipboardMonitor::default();
        m.set_enabled(true);
        assert_eq!(
            m.ingest("https://a.test/x.bin"),
            Intake::Urls(vec!["https://a.test/x.bin".into()])
        );
        // Same resource again (even respelled) is deduped in memory.
        assert_eq!(m.ingest("HTTPS://A.test/x.bin#f"), Intake::Ignored);
        // A different resource still prompts.
        assert_eq!(
            m.ingest("https://a.test/y.bin"),
            Intake::Urls(vec!["https://a.test/y.bin".into()])
        );
    }

    #[test]
    fn self_copy_is_suppressed_including_repeats() {
        let mut m = ClipboardMonitor::default();
        m.set_enabled(true);
        m.note_self_copy("https://a.test/x.bin");
        // The listener firing on our own copy-out finds it already seen.
        assert_eq!(m.ingest("https://a.test/x.bin"), Intake::Ignored);
        assert_eq!(m.ingest("https://a.test/x.bin"), Intake::Ignored);
        // A genuine new copy still prompts.
        assert_eq!(
            m.ingest("https://a.test/new.bin"),
            Intake::Urls(vec!["https://a.test/new.bin".into()])
        );
    }

    #[test]
    fn contended_owner_empty_text_is_ignored() {
        let mut m = ClipboardMonitor::default();
        m.set_enabled(true);
        assert_eq!(m.ingest(""), Intake::Ignored);
        assert_eq!(m.ingest("   \n\t "), Intake::Ignored);
    }

    #[test]
    fn disable_drops_ephemeral_keys_and_reenable_starts_fresh() {
        let mut m = ClipboardMonitor::default();
        m.set_enabled(true);
        m.ingest("https://a.test/x.bin");
        m.set_enabled(false);
        assert!(!m.is_enabled());
        assert_eq!(m.ingest("https://a.test/x.bin"), Intake::Ignored);
        m.set_enabled(true);
        // The previously-seen key was dropped on disable, so it prompts again.
        assert_eq!(
            m.ingest("https://a.test/x.bin"),
            Intake::Urls(vec!["https://a.test/x.bin".into()])
        );
    }

    #[test]
    fn dedup_window_is_bounded() {
        let mut m = ClipboardMonitor::default();
        m.set_enabled(true);
        for i in 0..(DEDUP_CAP + 20) {
            let url = format!("https://a.test/{i}.bin");
            assert_eq!(m.ingest(&url), Intake::Urls(vec![url.clone()]));
        }
        // The oldest key fell out of the bounded window and prompts again.
        assert_eq!(
            m.ingest("https://a.test/0.bin"),
            Intake::Urls(vec!["https://a.test/0.bin".into()])
        );
    }

    #[test]
    fn route_single_to_draft_and_list_to_batch() {
        assert_eq!(route(vec![]), None);
        assert_eq!(
            route(vec!["https://a.test/x.bin".into()]),
            Some(Route::Draft("https://a.test/x.bin".into()))
        );
        let list = vec!["https://a.test/x.bin".into(), "https://a.test/y.bin".into()];
        assert_eq!(route(list.clone()), Some(Route::Batch(list)));
        assert!(BATCH_THRESHOLD >= 2);
    }

    #[test]
    fn drop_url_list_accepted_file_and_executable_rejected() {
        assert_eq!(
            classify_drop("https://a.test/x.bin\nhttps://a.test/y.bin"),
            DropContent::Urls(vec![
                "https://a.test/x.bin".into(),
                "https://a.test/y.bin".into()
            ])
        );
        assert_eq!(classify_drop("C:\\Users\\me\\malware.exe"), DropContent::File);
        assert_eq!(classify_drop("/home/me/secret.pdf"), DropContent::File);
        assert_eq!(classify_drop(""), DropContent::Ignored);
        assert_eq!(classify_drop("   "), DropContent::Ignored);
    }
}