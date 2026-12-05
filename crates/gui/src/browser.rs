//! Browser integration (envelope rev.5, items 1-3): the Settings rows'
//! live state, the register/unregister spawn, and the portable
//! relocation repair that runs on every GUI start.
//!
//! The registry key paths and host names below are the same strings the
//! host binary uses in `crates/host/src/reg.rs` (the GUI crate cannot
//! depend on the host binary crate); keep the two in sync. The journal
//! and manifest helpers live in `usagi::handoff`, which owns the
//! `<data>/handoff` file layout.

use std::path::PathBuf;

use usagi::handoff::{last_connection_ms, repoint_manifest};
use usagi::Paths;

/// Browsers this build can register. Edge is a follow-on (item 6).
pub const BROWSERS: [&str; 2] = ["chrome", "firefox"];
/// Firefox registers this fixed extension ID; the row has no ID field.
pub const FIREFOX_EXTENSION_ID: &str = "udm-handoff@cino.pw";

/// The Native Messaging host name for one browser.
pub fn host_name(browser: &str) -> Option<&'static str> {
    match browser {
        "chrome" => Some("pw.cino.udm.handoff.chrome"),
        "firefox" => Some("pw.cino.udm.handoff.firefox"),
        _ => None,
    }
}

/// The HKCU host-key path for one browser.
pub fn registry_key(browser: &str) -> Option<String> {
    match browser {
        "chrome" => Some(
            r"Software\Google\Chrome\NativeMessagingHosts\pw.cino.udm.handoff.chrome".to_string(),
        ),
        "firefox" => {
            Some(r"Software\Mozilla\NativeMessagingHosts\pw.cino.udm.handoff.firefox".to_string())
        }
        _ => None,
    }
}

/// The host manifest path for one browser under the current data root.
pub fn manifest_path(paths: &Paths, browser: &str) -> PathBuf {
    paths
        .root
        .join("handoff")
        .join(format!("host-manifest-{browser}.json"))
}

/// The extension-ID rule, mirrored from the host (`reg.rs`): empty, or
/// containing a path separator, a space or a quote, is illegal. The GUI
/// refuses to register with such an ID; the host refuses it again at
/// `--register`. Never invent or hard-code a Chrome ID.
pub fn valid_extension_id(id: &str) -> bool {
    !id.is_empty() && !id.contains(['/', '\\', ' ', '"'])
}

/// Status-light tier for one browser (item 2). Tier 1 = no HKCU host
/// key; tier 2 = key present, no journal row; tier 3 = newest journal
/// row for this browser. `broken` is a fault shown on a registered
/// row (item 3), not a fourth tier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    NotRegistered,
    Registered,
    Connected { last_ms: i64 },
}

#[derive(Clone, Copy, Debug)]
pub struct RowState {
    pub status: Status,
    pub broken: bool,
}

/// Read one row's live state from the registry and the journal.
/// Never touches the coordinator and never probes a host process.
/// host.log is not a source (it records refusals only).
pub fn row_state(paths: &Paths, browser: &str, broken: bool) -> RowState {
    if !key_exists(browser) {
        return RowState {
            status: Status::NotRegistered,
            broken: false,
        };
    }
    let status = match last_connection_ms(paths, browser) {
        Some(last_ms) => Status::Connected { last_ms },
        None => Status::Registered,
    };
    RowState { status, broken }
}

/// Freshness of the paired Firefox extension against the bundled build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtFreshness {
    /// No bundled manifest to compare against, or no connection evidence
    /// yet: the row cannot claim either state.
    Unknown,
    Current,
    /// The reported version differs from the bundle, or the extension
    /// paired without ever reporting a version (the shipped 0.5.1 build):
    /// older than the reporting build, treat as stale.
    Outdated,
}

/// Pure mismatch detection for the Settings row. `connected` is the
/// tier-3 journal evidence that a caller of this browser paired at some
/// point; a silent extension with that evidence is stale, not unknown.
pub fn extension_freshness(
    reported: Option<&str>,
    bundled: Option<&str>,
    connected: bool,
) -> ExtFreshness {
    let Some(bundled) = bundled else {
        return ExtFreshness::Unknown;
    };
    match reported {
        Some(v) if v == bundled => ExtFreshness::Current,
        Some(_) => ExtFreshness::Outdated,
        None if connected => ExtFreshness::Outdated,
        None => ExtFreshness::Unknown,
    }
}

/// The installed Firefox executable: the App Paths registration first
/// (a read-only HKLM lookup), then the standard install directories.
pub fn firefox_exe_path() -> Option<PathBuf> {
    if let Some(path) = platform::app_paths_firefox() {
        if path.exists() {
            return Some(path);
        }
    }
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(dir) = std::env::var_os(var) {
            let path = PathBuf::from(dir).join("Mozilla Firefox").join("firefox.exe");
            if path.exists() {
                return Some(path);
            }
        }
    }
    None
}

/// The one-click guided Firefox update: open about:debugging in Firefox
/// and reveal the bundled zip in Explorer so the Load Temporary Add-on
/// picker lands on the right file. Release Firefox cannot permanently
/// install an unsigned zip (AMO signing is 0.6.0 scope); the temporary
/// route is the one the packaging itself documents for the shipped zip.
pub fn open_firefox_update(exe_dir: &std::path::Path, version: &str) -> Result<(), String> {
    let zip = usagi::handoff::bundled_firefox_zip(exe_dir, version);
    if !zip.exists() {
        return Err(format!("bundled extension zip is missing: {}", zip.display()));
    }
    let firefox =
        firefox_exe_path().ok_or_else(|| "cannot locate Firefox on this machine".to_string())?;
    std::process::Command::new(&firefox)
        .arg("about:debugging#/runtime/this-firefox")
        .spawn()
        .map_err(|e| format!("cannot open Firefox: {e}"))?;
    // explorer /select exits 1 even on success; spawn and move on.
    let _ = std::process::Command::new("explorer.exe")
        .arg(format!("/select,{}", zip.display()))
        .spawn();
    Ok(())
}

/// The extension ID of one browser's registered caller in
/// callers.json, if any (`"<browser>:<id>"`). Used to prefill the
/// Chrome ID field when the stored setting is empty.
pub fn registered_caller_ext_id(paths: &Paths, browser: &str) -> Option<String> {
    let prefix = format!("{browser}:");
    usagi::handoff::read_callers(paths)
        .into_iter()
        .find(|c| c.starts_with(&prefix))
        .map(|c| c[prefix.len()..].to_string())
}

/// Portable relocation repair (item 3): on every GUI start, for each
/// browser whose HKCU key exists, repoint the key value at the current
/// host-manifest path under the current data root and set the manifest
/// `path` field to the sibling UDM-host.exe of the running app.
/// Returns the browsers that could not be repaired (exe or manifest
/// cannot be placed): their keys are left alone and their rows are
/// marked registration-broken; re-toggle is the remedy. No timer, no
/// second repair loop; not gated on the autostart setting.
pub fn repair_on_start(paths: &Paths) -> Vec<String> {
    let mut broken = Vec::new();
    for browser in BROWSERS {
        if !key_exists(browser) {
            continue;
        }
        let Some(exe) = host_exe_path() else {
            tracing::warn!(browser, "browser host repair: cannot locate the app exe");
            broken.push(browser.to_string());
            continue;
        };
        if !exe.exists() {
            tracing::warn!(browser, exe = %exe.display(), "browser host repair: UDM-host.exe is missing");
            broken.push(browser.to_string());
            continue;
        }
        let manifest = match ensure_manifest(paths, browser, &exe) {
            Ok(manifest) => manifest,
            Err(reason) => {
                tracing::warn!(browser, %reason, "browser host repair: manifest cannot be placed");
                broken.push(browser.to_string());
                continue;
            }
        };
        if let Err(reason) = set_key_value(browser, &manifest.to_string_lossy()) {
            tracing::warn!(browser, %reason, "browser host repair: cannot write the host key");
            broken.push(browser.to_string());
        }
    }
    broken
}

/// Place the host manifest at the current data root. A file that
/// repoints cleanly is kept. Any repoint error (missing, unreadable,
/// wrong shape) is recreated when the extension id is known: callers.json
/// first, the fixed Firefox id second. Chrome with no caller id stays
/// broken and writes nothing.
fn ensure_manifest(
    paths: &Paths,
    browser: &str,
    exe: &std::path::Path,
) -> Result<std::path::PathBuf, String> {
    let manifest = manifest_path(paths, browser);
    if manifest.exists() {
        match repoint_manifest(paths, browser, exe) {
            Ok(path) => return Ok(path),
            Err(error) => {
                tracing::warn!(browser, %error, "browser host repair: repoint failed; trying a fresh manifest");
            }
        }
    }
    let ext_id = registered_caller_ext_id(paths, browser)
        .or_else(|| (browser == "firefox").then(|| FIREFOX_EXTENSION_ID.to_string()))
        .ok_or_else(|| "manifest missing and no caller extension ID is known".to_string())?;
    let name = host_name(browser).ok_or_else(|| format!("unsupported browser '{browser}'"))?;
    let written = usagi::handoff::write_host_manifest(paths, browser, name, exe, &ext_id)
        .map_err(|e| e.to_string())?;
    tracing::info!(browser, "browser host repair: recreated the host manifest");
    Ok(written)
}

/// Result of a finished register/unregister, applied on the UI timer.
/// Success drops that browser from the broken list. A failed spawn
/// leaves the list alone and asks the switch to revert.
pub(crate) fn apply_browser_toggle_done(
    broken: &[String],
    browser: &str,
    enabled: bool,
    ok: bool,
) -> (Vec<String>, &'static str, bool) {
    let toast = match (browser, enabled) {
        ("chrome", true) => "Chrome handoff registered",
        ("chrome", false) => "Chrome handoff unregistered",
        (_, true) => "Firefox handoff registered",
        (_, false) => "Firefox handoff unregistered",
    };
    if !ok {
        return (broken.to_vec(), toast, true);
    }
    let broken = broken
        .iter()
        .filter(|entry| entry.as_str() != browser)
        .cloned()
        .collect();
    (broken, toast, false)
}

/// The sibling UDM-host.exe of the running app, if the executable
/// directory could be determined.
pub fn host_exe_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(exe.with_file_name(usagi::caps::HOST_EXE))
}

/// Spawn the sibling UDM-host.exe to register one browser and wait
/// for it. Never registers inside the GUI process (it would publish
/// UDM.exe as the host).
pub fn spawn_register(browser: &str, ext_id: &str) -> Result<(), String> {
    let exe = host_exe_path().ok_or_else(|| "cannot locate UDM-host.exe".to_string())?;
    let out = std::process::Command::new(&exe)
        .arg("--register")
        .arg(browser)
        .arg(ext_id)
        .output()
        .map_err(|e| format!("cannot run UDM-host: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let detail = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if detail.is_empty() {
            Err(format!("UDM-host --register failed (exit {})", out.status))
        } else {
            Err(detail)
        }
    }
}

/// Spawn the sibling UDM-host.exe to unregister one browser.
pub fn spawn_unregister(browser: &str) -> Result<(), String> {
    let exe = host_exe_path().ok_or_else(|| "cannot locate UDM-host.exe".to_string())?;
    let out = std::process::Command::new(&exe)
        .arg("--unregister")
        .arg(browser)
        .output()
        .map_err(|e| format!("cannot run UDM-host: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let detail = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if detail.is_empty() {
            Err(format!(
                "UDM-host --unregister failed (exit {})",
                out.status
            ))
        } else {
            Err(detail)
        }
    }
}

#[cfg(windows)]
mod platform {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// The Firefox executable registered under App Paths, if any.
    /// Read-only HKLM lookup; nothing is written.
    pub fn app_paths_firefox() -> Option<std::path::PathBuf> {
        let path = wide(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\firefox.exe");
        let mut key: HKEY = 0;
        let rc = unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, path.as_ptr(), 0, KEY_READ, &mut key) };
        if rc != ERROR_SUCCESS {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = (buf.len() * 2) as u32;
        let rc = unsafe {
            RegQueryValueExW(
                key,
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                buf.as_mut_ptr() as *mut u8,
                &mut len,
            )
        };
        unsafe { RegCloseKey(key) };
        if rc != ERROR_SUCCESS {
            return None;
        }
        let chars = (len as usize / 2).min(buf.len());
        let text = String::from_utf16_lossy(&buf[..chars]);
        let text = text.trim_end_matches('\0');
        if text.is_empty() {
            None
        } else {
            Some(std::path::PathBuf::from(text))
        }
    }

    pub fn key_exists(browser: &str) -> bool {
        let Some(key_path) = super::registry_key(browser) else {
            return false;
        };
        let path = wide(&key_path);
        let mut key: HKEY = 0;
        let rc = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, KEY_READ, &mut key) };
        if rc == ERROR_SUCCESS {
            unsafe { RegCloseKey(key) };
            true
        } else {
            false
        }
    }

    pub fn set_key_value(browser: &str, value: &str) -> Result<(), String> {
        let Some(key_path) = super::registry_key(browser) else {
            return Err(format!("unsupported browser '{browser}'"));
        };
        let path = wide(&key_path);
        let data = wide(value);
        unsafe {
            let mut key: HKEY = 0;
            let rc = RegCreateKeyExW(
                HKEY_CURRENT_USER,
                path.as_ptr(),
                0,
                std::ptr::null_mut(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                std::ptr::null(),
                &mut key,
                std::ptr::null_mut(),
            );
            if rc != ERROR_SUCCESS {
                return Err(format!("cannot open the host key (code {rc})"));
            }
            let rc = RegSetValueExW(
                key,
                std::ptr::null_mut(),
                0,
                REG_SZ,
                data.as_ptr() as *const u8,
                (data.len() * 2) as u32,
            );
            RegCloseKey(key);
            if rc != ERROR_SUCCESS {
                return Err(format!("cannot write the host key value (code {rc})"));
            }
            Ok(())
        }
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn key_exists(_browser: &str) -> bool {
        false
    }

    pub fn set_key_value(_browser: &str, _value: &str) -> Result<(), String> {
        Err("registration exists only on Windows".to_string())
    }

    pub fn app_paths_firefox() -> Option<std::path::PathBuf> {
        None
    }
}

pub use platform::{key_exists, set_key_value};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_freshness_maps_report_bundle_and_connection_evidence() {
        use ExtFreshness::{Current, Outdated, Unknown};
        // No bundle to compare against: never a claim.
        assert_eq!(extension_freshness(Some("0.5.1"), None, true), Unknown);
        assert_eq!(extension_freshness(None, None, true), Unknown);
        // Equal report: current, with or without a journal row yet.
        assert_eq!(extension_freshness(Some("0.6.0"), Some("0.6.0"), false), Current);
        assert_eq!(extension_freshness(Some("0.6.0"), Some("0.6.0"), true), Current);
        // Mismatch: stale.
        assert_eq!(extension_freshness(Some("0.5.1"), Some("0.6.0"), true), Outdated);
        assert_eq!(extension_freshness(Some("0.7.0"), Some("0.6.0"), true), Outdated);
        // Paired but silent (the shipped 0.5.1 build): older than the
        // reporting build, treat as stale. No connection evidence yet:
        // unknown, not stale.
        assert_eq!(extension_freshness(None, Some("0.6.0"), true), Outdated);
        assert_eq!(extension_freshness(None, Some("0.6.0"), false), Unknown);
    }

    #[test]
    fn extension_id_rule_mirrors_the_host() {
        assert!(valid_extension_id("abcdefghijklmnopabcdefghijklmnop"));
        assert!(valid_extension_id("udm-handoff@cino.pw"));
        assert!(!valid_extension_id(""));
        assert!(!valid_extension_id("has space"));
        assert!(!valid_extension_id("has/slash"));
        assert!(!valid_extension_id(r"has\backslash"));
        assert!(!valid_extension_id("has\"quote"));
    }

    #[test]
    fn host_names_and_keys_match_the_host_crate() {
        assert_eq!(host_name("chrome"), Some("pw.cino.udm.handoff.chrome"));
        assert_eq!(host_name("firefox"), Some("pw.cino.udm.handoff.firefox"));
        assert_eq!(host_name("edge"), None);
        assert_eq!(
            registry_key("chrome").as_deref(),
            Some(r"Software\Google\Chrome\NativeMessagingHosts\pw.cino.udm.handoff.chrome")
        );
        assert_eq!(
            registry_key("firefox").as_deref(),
            Some(r"Software\Mozilla\NativeMessagingHosts\pw.cino.udm.handoff.firefox")
        );
    }

    #[test]
    fn toggle_success_clears_only_that_browser() {
        let broken = vec!["chrome".to_string(), "firefox".to_string()];
        let (next, toast, revert) = apply_browser_toggle_done(&broken, "firefox", true, true);
        assert_eq!(next, vec!["chrome".to_string()]);
        assert_eq!(toast, "Firefox handoff registered");
        assert!(!revert);
        let (still, _, revert) = apply_browser_toggle_done(&broken, "firefox", true, false);
        assert_eq!(still, broken);
        assert!(revert);
    }

    #[test]
    fn ensure_manifest_recreates_firefox_and_refuses_chrome_without_an_id() {
        let dir = std::env::temp_dir().join(format!(
            "udm-ensure-manifest-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let paths = usagi::Paths {
            root: dir.clone(),
            db_file: dir.join("udm.redb"),
            log_file: dir.join("udm.log"),
            temp_dir: dir.join("tmp"),
            default_download_dir: dir.clone(),
            portable: true,
            exe_dir: None,
        };
        let exe = std::path::Path::new(r"C:\udm\udm-host.exe");
        let err = ensure_manifest(&paths, "chrome", exe).unwrap_err();
        assert!(err.contains("no caller"));
        assert!(!dir
            .join("handoff")
            .join("host-manifest-chrome.json")
            .exists());

        let written = ensure_manifest(&paths, "firefox", exe).unwrap();
        let text = std::fs::read_to_string(&written).unwrap();
        assert!(text.contains(FIREFOX_EXTENSION_ID));
        assert!(text.contains("allowed_extensions"));
        assert!(text.contains(r"C:\\udm\\udm-host.exe") || text.contains(r"C:\udm\udm-host.exe"));

        std::fs::write(
            dir.join("handoff").join("host-manifest-firefox.json"),
            b"not-json",
        )
        .unwrap();
        let again = ensure_manifest(&paths, "firefox", exe).unwrap();
        let text = std::fs::read_to_string(&again).unwrap();
        assert!(text.contains("allowed_extensions"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sibling_host_exe_is_beside_the_running_app() {
        let exe = host_exe_path().expect("current exe must be known in tests");
        assert_eq!(
            exe.file_name().and_then(|n| n.to_str()),
            Some("UDM-host.exe")
        );
    }
}
