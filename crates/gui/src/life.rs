//! What `udm.log` holds, and how each run of UDM ended.
//!
//! - The level comes from Settings and changes at once. `UDM_LOG` wins over
//!   it for the whole run.
//! - Every way out goes through [`quit`], so the log names the reason.
//! - A small file beside the log exists only while UDM runs. Found at a
//!   start, the run before ended without a word: a crash, a kill or a power
//!   cut. That start says so.
//! - On Windows a crash outside Rust writes one line before it ends UDM.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use tracing::level_filters::LevelFilter;
use tracing_subscriber::filter::Targets;
use tracing_subscriber::{layer::SubscriberExt, reload, util::SubscriberInitExt, Registry};

type LevelHandle = reload::Handle<Targets, Registry>;

/// Only set when Settings decides the level.
static LEVEL: OnceLock<LevelHandle> = OnceLock::new();
static REASON: Mutex<Option<&'static str>> = Mutex::new(None);
static MARKER: Mutex<Option<PathBuf>> = Mutex::new(None);

fn level(name: &str) -> LevelFilter {
    match name {
        // "off" still keeps errors: without them a failure leaves nothing.
        "off" | "error" => LevelFilter::ERROR,
        "warn" => LevelFilter::WARN,
        "debug" => LevelFilter::DEBUG,
        "trace" => LevelFilter::TRACE,
        _ => LevelFilter::INFO,
    }
}

/// UDM's own lines at the chosen level. Libraries stop at `info`: below
/// that some write request headers, and those can hold cookies.
fn filter(name: &str) -> Targets {
    let own = level(name);
    Targets::new()
        .with_default(own.min(LevelFilter::INFO))
        .with_target("UDM", own)
        .with_target("usagi", own)
}

/// Start the log. Nothing in it leaves this computer.
pub fn init_logging(log_file: &Path) {
    let writer = match crate::log_rotate::RotatingLogWriter::open(log_file.to_path_buf()) {
        Ok(writer) => writer,
        Err(e) => {
            eprintln!("UDM: cannot open log file {}: {e}", log_file.display());
            return;
        }
    };
    let forced = std::env::var("UDM_LOG").ok();
    let start = match forced.as_deref() {
        Some(name) => Targets::new().with_default(level(name)),
        None => filter("info"),
    };
    let (chosen, handle) = reload::Layer::new(start);
    tracing_subscriber::registry()
        .with(chosen)
        .with(
            tracing_subscriber::fmt::layer()
                .with_writer(writer)
                .with_ansi(false)
                .with_target(true),
        )
        .init();
    if forced.is_none() {
        let _ = LEVEL.set(handle);
    }
}

/// Follow the level chosen in Settings.
pub fn follow_level(name: &str) {
    if let Some(handle) = LEVEL.get() {
        let _ = handle.reload(filter(name));
    }
}

/// Call once this process holds the data folder.
pub fn started(log_file: &Path) {
    let marker = log_file.with_file_name("running");
    if let Some(before) = left_open(&marker) {
        tracing::warn!(
            run = %before,
            "the last run ended without closing: a crash, a kill or a power cut"
        );
    }
    let now = format!("pid {} since {}", std::process::id(), timestamp());
    if let Err(e) = std::fs::write(&marker, now) {
        tracing::warn!(error = %e, "cannot note that UDM runs");
    }
    *MARKER.lock().unwrap_or_else(|e| e.into_inner()) = Some(marker);
}

/// What the run before wrote about itself, if it never closed properly.
fn left_open(marker: &Path) -> Option<String> {
    let bytes = std::fs::read(marker).ok()?;
    Some(String::from_utf8_lossy(&bytes).trim().to_string())
}

/// End UDM and say why. The first reason stays.
pub fn quit(reason: &'static str) {
    note(reason);
    let _ = slint::quit_event_loop();
}

fn note(reason: &'static str) {
    let mut kept = REASON.lock().unwrap_or_else(|e| e.into_inner());
    if kept.is_none() {
        *kept = Some(reason);
        tracing::info!(reason, "UDM is closing");
    }
}

/// The event loop is over. It only ends through [`quit`], so no reason is
/// worth a warning.
pub fn loop_ended() {
    if REASON.lock().unwrap_or_else(|e| e.into_inner()).is_none() {
        tracing::warn!("the event loop ended and UDM did not ask for it");
    }
}

/// The last line of a run that closed properly.
pub fn stopped() {
    if let Some(marker) = MARKER.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = std::fs::remove_file(marker);
    }
    tracing::info!("udm stopped");
}

/// Windows signs out, restarts or shuts down. It ends the process right
/// after this, so the usual way out never runs.
#[cfg(windows)]
pub fn session_ended() {
    note("Windows signed out, restarted or shut down");
    stopped();
}

fn timestamp() -> String {
    use tracing_subscriber::fmt::{format::Writer, time::FormatTime, time::SystemTime};
    let mut text = String::new();
    let _ = SystemTime.format_time(&mut Writer::new(&mut text));
    text
}

/// Write one line to the log when code outside Rust crashes. Windows still
/// makes its own report afterwards.
#[cfg(windows)]
pub fn watch_for_crashes(log_file: &Path) {
    use windows_sys::Win32::System::Diagnostics::Debug::SetUnhandledExceptionFilter;
    let _ = crash::LOG.set(log_file.to_path_buf());
    unsafe {
        SetUnhandledExceptionFilter(Some(crash::record));
    }
}

#[cfg(windows)]
mod crash {
    use super::*;
    use windows_sys::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS;
    use windows_sys::Win32::System::LibraryLoader::{
        GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
        GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    };

    pub static LOG: OnceLock<PathBuf> = OnceLock::new();
    const CONTINUE_SEARCH: i32 = 0;

    /// Opens the log by itself: the thread that crashed may hold the lock of
    /// the usual writer.
    pub unsafe extern "system" fn record(info: *const EXCEPTION_POINTERS) -> i32 {
        use std::io::Write;
        let (Some(log), false) = (LOG.get(), info.is_null()) else {
            return CONTINUE_SEARCH;
        };
        let record = (*info).ExceptionRecord;
        if record.is_null() {
            return CONTINUE_SEARCH;
        }
        let code = (*record).ExceptionCode as u32;
        let address = (*record).ExceptionAddress as usize;
        if let Ok(mut file) = std::fs::OpenOptions::new().append(true).open(log) {
            // The bare facts first: the rest may fail in a broken process.
            let _ = write!(file, "{} ERROR CRASH code={code:#010x}", timestamp());
            let _ = writeln!(file, " at={}", place(address));
            let _ = file.sync_all();
        }
        CONTINUE_SEARCH
    }

    /// `module.dll+0x1234`, which stays the same from run to run.
    unsafe fn place(address: usize) -> String {
        let mut module = 0;
        let flags =
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
        if GetModuleHandleExW(flags, address as *const u16, &mut module) == 0 {
            return format!("{address:#x}");
        }
        let mut path = [0u16; 260];
        let len = GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) as usize;
        let path = String::from_utf16_lossy(&path[..len.min(path.len())]);
        // The name only: the folder can hold the person's name.
        let name = path.rsplit('\\').next().unwrap_or_default();
        format!("{name}+{:#x}", address - module as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracing::Level;

    #[test]
    fn the_chosen_level_opens_udm_but_never_the_headers_of_libraries() {
        for (name, own) in [
            ("off", Level::ERROR),
            ("error", Level::ERROR),
            ("warn", Level::WARN),
            ("info", Level::INFO),
            ("debug", Level::DEBUG),
            ("trace", Level::TRACE),
        ] {
            let f = filter(name);
            for target in ["UDM::state", "usagi::net"] {
                for l in [
                    Level::ERROR,
                    Level::WARN,
                    Level::INFO,
                    Level::DEBUG,
                    Level::TRACE,
                ] {
                    assert_eq!(f.would_enable(target, &l), l <= own, "{name} {target} {l}");
                }
            }
            assert!(!f.would_enable("h2::codec", &Level::DEBUG), "{name}");
        }
        // The names above are the real ones.
        assert!(module_path!().starts_with("UDM::"), "{}", module_path!());
    }

    #[test]
    fn a_new_level_takes_effect_at_once() {
        #[derive(Clone, Default)]
        struct Lines(std::sync::Arc<Mutex<Vec<u8>>>);
        impl std::io::Write for Lines {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let lines = Lines::default();
        let writer = lines.clone();
        let (chosen, handle) = reload::Layer::new(filter("info"));
        let log = tracing_subscriber::registry()
            .with(chosen)
            .with(tracing_subscriber::fmt::layer().with_writer(move || writer.clone()));
        tracing::subscriber::with_default(log, || {
            for (name, word) in [("info", "one"), ("debug", "two"), ("warn", "three")] {
                handle.reload(filter(name)).unwrap();
                tracing::debug!(target: "usagi::net", word);
                tracing::info!(target: "usagi::net", "{name} said");
            }
        });
        let text = String::from_utf8(lines.0.lock().unwrap().clone()).unwrap();
        assert!(!text.contains("one") && text.contains("two"), "{text}");
        assert!(!text.contains("three"), "{text}");
        assert!(text.contains("info said") && text.contains("debug said"));
        assert!(!text.contains("warn said"), "{text}");
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("udm-life-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_run_that_never_closed_is_seen_by_the_next_one() {
        let dir = scratch("run");
        let log = dir.join("udm.log");
        let marker = dir.join("running");
        assert_eq!(left_open(&marker), None);
        started(&log);
        let seen = left_open(&marker).expect("noted while it runs");
        assert!(seen.starts_with(&format!("pid {} since 2", std::process::id())));
        stopped();
        assert_eq!(left_open(&marker), None, "closed properly");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The child half of the test below; does nothing in a normal run.
    #[cfg(windows)]
    #[test]
    fn crash_child() {
        use windows_sys::Win32::System::Diagnostics::Debug::{SetErrorMode, SEM_NOGPFAULTERRORBOX};
        let Some(log) = std::env::var_os("UDM_CRASH_CHILD_LOG") else {
            return;
        };
        watch_for_crashes(Path::new(&log));
        unsafe {
            SetErrorMode(SEM_NOGPFAULTERRORBOX);
            std::ptr::write_volatile(std::hint::black_box(8 as *mut u32), 1);
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_crash_outside_rust_leaves_a_line_in_the_log() {
        let dir = scratch("crash");
        let log = dir.join("udm.log");
        std::fs::write(&log, "before\n").unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "life::tests::crash_child"])
            .env("UDM_CRASH_CHILD_LOG", &log)
            .status()
            .unwrap();
        assert!(!status.success());
        let text = std::fs::read_to_string(&log).unwrap();
        assert!(text.starts_with("before\n"), "{text}");
        assert!(text.contains("CRASH code=0xc0000005 at="), "{text}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
