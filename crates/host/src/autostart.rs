//! Auto-start of the desktop app from the native-messaging host (0.7.0,
//! design D2.2, owner decision Q4).
//!
//! When the bridge cannot reach the coordinator for a request that stands
//! for a real browser download (`offer`, `prepare`, `links`), and the user has not
//! switched it off, the host starts `UDM.exe --minimized` beside itself,
//! detached and with no inherited stdio (stdout belongs to the browser's
//! framing), then waits for the pipe with backoff 100 -> 500 ms, at most
//! 10 s. At most one start attempt per 30 s per host process. Routine
//! traffic (`hello`, `query`, polling) never starts the app, so opening
//! the browser alone does not launch UDM (RESEARCH R7). The app's
//! database lock already makes a second instance exit, so a race with a
//! user launch is harmless.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Ops that may start the app: a browser download is in flight.
pub const STARTING_OPS: &[&str] = &["offer", "prepare", "links"];
/// One start attempt per this long per host process.
pub const START_INTERVAL: Duration = Duration::from_secs(30);
/// Default wait for the pipe after a start.
pub const START_WAIT: Duration = Duration::from_secs(10);
/// Test hook: the app executable to start instead of `UDM.exe` beside the host.
pub const APP_EXE_ENV: &str = "UDM_HOST_APP_EXE";
/// Test hook: the wait in milliseconds.
pub const START_WAIT_ENV: &str = "UDM_HOST_START_WAIT_MS";

/// `<data>/integration/capture-host.json`, written by the app at start.
pub fn settings_path(integration_dir: &Path) -> PathBuf {
    integration_dir.join(usagi::capture_rules::HOST_SETTINGS_FILE)
}

/// Whether the user allows the browser to start UDM. The app writes the
/// file from its Settings each start; absent or unreadable means the
/// owner default (Q4: on).
pub fn browser_may_start(integration_dir: &Path) -> bool {
    std::fs::read(settings_path(integration_dir))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v.get("browser_may_start_udm").and_then(|b| b.as_bool()))
        .unwrap_or(true)
}

/// Pure gate (unit-tested): may this request start the app now?
pub fn should_start(op: &str, allowed: bool, last_start: Option<Instant>, now: Instant) -> bool {
    allowed
        && STARTING_OPS.contains(&op)
        && last_start
            .map(|t| now.duration_since(t) >= START_INTERVAL)
            .unwrap_or(true)
}

/// The app executable: the test override, else `UDM.exe` beside the host.
pub fn app_exe() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os(APP_EXE_ENV) {
        return Some(PathBuf::from(p));
    }
    let exe = std::env::current_exe().ok()?.with_file_name("UDM.exe");
    exe.is_file().then_some(exe)
}

/// How long to wait for the pipe after a start.
pub fn start_wait() -> Duration {
    std::env::var(START_WAIT_ENV)
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .map(Duration::from_millis)
        .unwrap_or(START_WAIT)
}

/// Start the app detached and minimized. Never inherits stdio.
pub fn spawn_app(exe: &Path) -> std::io::Result<()> {
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--minimized")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP: the app outlives
        // the browser's host process and gets no console.
        cmd.creation_flags(0x0000_0008 | 0x0000_0200);
    }
    cmd.spawn().map(|_| ())
}

/// Backoff schedule while waiting: 100, 200, 300, 400, then 500 ms.
pub fn backoff(attempt: u32) -> Duration {
    Duration::from_millis(u64::from((attempt + 1).min(5)) * 100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_download_ops_start_and_only_once_per_interval() {
        let now = Instant::now();
        assert!(should_start("offer", true, None, now));
        assert!(should_start("prepare", true, None, now));
        assert!(should_start("links", true, None, now));
        for op in ["hello", "query", "discovery", "release", "commit", ""] {
            assert!(!should_start(op, true, None, now), "{op}");
        }
        assert!(!should_start("offer", false, None, now));
        assert!(!should_start(
            "offer",
            true,
            Some(now),
            now + Duration::from_secs(29)
        ));
        assert!(should_start(
            "offer",
            true,
            Some(now),
            now + Duration::from_secs(30)
        ));
    }

    #[test]
    fn setting_file_defaults_on_and_reads_off() {
        let dir = tempfile::tempdir().unwrap();
        assert!(browser_may_start(dir.path()));
        std::fs::write(
            settings_path(dir.path()),
            br#"{"browser_may_start_udm":false}"#,
        )
        .unwrap();
        assert!(!browser_may_start(dir.path()));
        std::fs::write(settings_path(dir.path()), b"garbage").unwrap();
        assert!(browser_may_start(dir.path()));
    }

    #[test]
    fn backoff_is_100_to_500() {
        assert_eq!(backoff(0), Duration::from_millis(100));
        assert_eq!(backoff(3), Duration::from_millis(400));
        assert_eq!(backoff(9), Duration::from_millis(500));
    }
}
