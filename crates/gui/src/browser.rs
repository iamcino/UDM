//! Browser integration (envelope rev.5, items 1-3): the Settings rows'
//! live state, the register/unregister spawn, and the portable
//! relocation repair that runs on every GUI start.
//!
//! The registry key paths and host names below are the same strings the
//! host binary uses in `crates/host/src/reg.rs` (the GUI crate cannot
//! depend on the host binary crate); keep the two in sync. The journal
//! and manifest helpers live in `usagi::integration`, which owns the
//! `<data>/integration` file layout.

use std::path::PathBuf;

use usagi::integration::{last_connection_ms, repoint_manifest};
use usagi::Paths;

/// Browsers this build can register. Edge is a follow-on (item 6).
pub const BROWSERS: [&str; 2] = ["chrome", "firefox"];
/// Firefox registers this fixed extension ID; the row has no ID field.
pub const FIREFOX_EXTENSION_ID: &str = "udm-integration@cino.pw";

/// Browser engine families (Phase 1): the Settings surface and the
/// host registration speak in family tokens; the brand tokens stay as
/// read-side aliases so state written by 0.5.x keeps resolving. The
/// identifiers themselves (host names, registry leaf names, the
/// Firefox extension ID) are frozen - the rename package owns their
/// migration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Chromium,
    Gecko,
}

/// The family a stored browser token names, brand or family token.
pub fn family_of(token: &str) -> Option<Family> {
    match token {
        "chrome" | "chromium" => Some(Family::Chromium),
        "firefox" | "gecko" => Some(Family::Gecko),
        _ => None,
    }
}

/// The canonical token a family writes from Phase 1 on.
pub fn family_token(family: Family) -> &'static str {
    match family {
        Family::Chromium => "chromium",
        Family::Gecko => "gecko",
    }
}

/// Every token that names this family, canonical first: stored state
/// may carry any of them and reads must accept all.
pub fn alias_tokens(family: Family) -> [&'static str; 2] {
    match family {
        Family::Chromium => ["chromium", "chrome"],
        Family::Gecko => ["gecko", "firefox"],
    }
}

/// The family tokens, for row iteration.
pub const FAMILIES: [&str; 2] = ["chromium", "gecko"];

/// The Native Messaging host name for one browser or family token.
pub fn host_name(browser: &str) -> Option<&'static str> {
    match family_of(browser)? {
        Family::Chromium => Some("pw.cino.udm.integration.chrome"),
        Family::Gecko => Some("pw.cino.udm.integration.firefox"),
    }
}

/// The HKCU host-key path for one browser or family token.
pub fn registry_key(browser: &str) -> Option<String> {
    match family_of(browser)? {
        Family::Chromium => Some(
            r"Software\Google\Chrome\NativeMessagingHosts\pw.cino.udm.integration.chrome"
                .to_string(),
        ),
        Family::Gecko => Some(
            r"Software\Mozilla\NativeMessagingHosts\pw.cino.udm.integration.firefox".to_string(),
        ),
    }
}

/// The host manifest path for one browser under the current data root.
pub fn manifest_path(paths: &Paths, browser: &str) -> PathBuf {
    usagi::integration::data_dir(paths).join(format!("host-manifest-{browser}.json"))
}

/// The manifest a family actually has on disk: the canonical family
/// file when present, else the legacy brand file a 0.5.x build wrote,
/// else the canonical path (for creation).
pub fn existing_manifest_path(paths: &Paths, family: Family) -> PathBuf {
    let canonical = manifest_path(paths, family_token(family));
    if canonical.exists() {
        return canonical;
    }
    let legacy = manifest_path(paths, alias_tokens(family)[1]);
    if legacy.exists() {
        return legacy;
    }
    canonical
}

/// The extension-ID rule, mirrored from the host (`reg.rs`): empty, or
/// containing a path separator, a space or a quote, is illegal. The GUI
/// refuses to register with such an ID; the host refuses it again at
/// `--register`. Never invent or hard-code a Chrome ID.
pub fn valid_extension_id(id: &str) -> bool {
    udm_host::reg::valid_extension_id(id)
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
    // Journal rows carry the token the pairing build wrote; a family
    // row reads every alias and takes the newest evidence.
    let last = match family_of(browser) {
        Some(family) => alias_tokens(family)
            .iter()
            .filter_map(|token| last_connection_ms(paths, token))
            .max(),
        None => last_connection_ms(paths, browser),
    };
    let status = match last {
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
/// Kept for the pre-family call sites; new code uses the Gecko table.
pub fn firefox_exe_path() -> Option<PathBuf> {
    if let Some(path) = platform::app_paths_firefox() {
        if path.exists() {
            return Some(path);
        }
    }
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(dir) = std::env::var_os(var) {
            let path = PathBuf::from(dir)
                .join("Mozilla Firefox")
                .join("firefox.exe");
            if path.exists() {
                return Some(path);
            }
        }
    }
    None
}

/// Which root a member's install-dir candidate hangs off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootKind {
    LocalAppData,
    ProgramFiles,
    ProgramFilesX86,
}

/// One browser build the family tables know how to find. `candidates`
/// are install directories in probe order (install directories first;
/// the App Paths registration is the fallback, probed separately).
#[derive(Clone, Copy, Debug)]
pub struct MemberSpec {
    pub id: &'static str,
    pub display: &'static str,
    pub exe_name: &'static str,
    pub candidates: &'static [(RootKind, &'static str)],
}

/// The Gecko family. Zen is the field case: a Zen-only machine must
/// resolve zen.exe, where the Firefox-only probe used to error out.
pub const GECKO_MEMBERS: &[MemberSpec] = &[
    MemberSpec {
        id: "firefox",
        display: "Firefox",
        exe_name: "firefox.exe",
        candidates: &[
            (RootKind::LocalAppData, "Mozilla Firefox"),
            (RootKind::ProgramFiles, "Mozilla Firefox"),
            (RootKind::ProgramFilesX86, "Mozilla Firefox"),
        ],
    },
    MemberSpec {
        id: "zen",
        display: "Zen Browser",
        exe_name: "zen.exe",
        candidates: &[
            (RootKind::LocalAppData, r"Programs\Zen Browser"),
            (RootKind::ProgramFiles, "Zen Browser"),
            (RootKind::ProgramFilesX86, "Zen Browser"),
        ],
    },
    MemberSpec {
        id: "librewolf",
        display: "LibreWolf",
        exe_name: "librewolf.exe",
        candidates: &[
            (RootKind::LocalAppData, r"Programs\LibreWolf"),
            (RootKind::ProgramFiles, "LibreWolf"),
            (RootKind::ProgramFilesX86, "LibreWolf"),
        ],
    },
    MemberSpec {
        id: "floorp",
        display: "Floorp",
        exe_name: "floorp.exe",
        candidates: &[
            (RootKind::LocalAppData, r"Programs\Floorp"),
            (RootKind::ProgramFiles, "Floorp"),
            (RootKind::ProgramFilesX86, "Floorp"),
        ],
    },
    MemberSpec {
        id: "waterfox",
        display: "Waterfox",
        exe_name: "waterfox.exe",
        candidates: &[
            (RootKind::LocalAppData, r"Programs\Waterfox"),
            (RootKind::ProgramFiles, "Waterfox"),
            (RootKind::ProgramFilesX86, "Waterfox"),
        ],
    },
];

/// The Chromium family, for the row subtitle. Registration is one
/// manifest for the whole family (the host's Unit 2); this table only
/// names what is installed.
pub const CHROMIUM_MEMBERS: &[MemberSpec] = &[
    MemberSpec {
        id: "chrome",
        display: "Google Chrome",
        exe_name: "chrome.exe",
        candidates: &[
            (RootKind::LocalAppData, r"Google\Chrome\Application"),
            (RootKind::ProgramFiles, r"Google\Chrome\Application"),
            (RootKind::ProgramFilesX86, r"Google\Chrome\Application"),
        ],
    },
    MemberSpec {
        id: "edge",
        display: "Microsoft Edge",
        exe_name: "msedge.exe",
        candidates: &[
            (RootKind::ProgramFiles, r"Microsoft\Edge\Application"),
            (RootKind::ProgramFilesX86, r"Microsoft\Edge\Application"),
        ],
    },
    MemberSpec {
        id: "brave",
        display: "Brave",
        exe_name: "brave.exe",
        candidates: &[
            (
                RootKind::LocalAppData,
                r"BraveSoftware\Brave-Browser\Application",
            ),
            (
                RootKind::ProgramFiles,
                r"BraveSoftware\Brave-Browser\Application",
            ),
            (
                RootKind::ProgramFilesX86,
                r"BraveSoftware\Brave-Browser\Application",
            ),
        ],
    },
    MemberSpec {
        id: "vivaldi",
        display: "Vivaldi",
        exe_name: "vivaldi.exe",
        candidates: &[
            (RootKind::LocalAppData, r"Vivaldi\Application"),
            (RootKind::ProgramFiles, r"Vivaldi\Application"),
            (RootKind::ProgramFilesX86, r"Vivaldi\Application"),
        ],
    },
    MemberSpec {
        id: "opera",
        display: "Opera",
        exe_name: "opera.exe",
        candidates: &[
            (RootKind::LocalAppData, r"Programs\Opera"),
            (RootKind::ProgramFiles, "Opera"),
            (RootKind::ProgramFilesX86, "Opera"),
        ],
    },
];

/// The three install roots, read from the environment on Windows.
#[derive(Clone, Default)]
pub struct Roots {
    pub local_app_data: Option<PathBuf>,
    pub program_files: Option<PathBuf>,
    pub program_files_x86: Option<PathBuf>,
}

impl Roots {
    pub fn from_env() -> Roots {
        Roots {
            local_app_data: std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
            program_files: std::env::var_os("ProgramFiles").map(PathBuf::from),
            program_files_x86: std::env::var_os("ProgramFiles(x86)").map(PathBuf::from),
        }
    }
    fn get(&self, kind: RootKind) -> Option<&std::path::Path> {
        match kind {
            RootKind::LocalAppData => self.local_app_data.as_deref(),
            RootKind::ProgramFiles => self.program_files.as_deref(),
            RootKind::ProgramFilesX86 => self.program_files_x86.as_deref(),
        }
    }
}

/// A path inside a Tor Browser bundle. Tor ships a firefox.exe that
/// must never be selected as a Gecko member.
pub fn is_tor_bundle_path(path: &std::path::Path) -> bool {
    // Split on both separators: a Windows path inspected on a
    // non-Windows host is a single Path component there.
    path.to_string_lossy()
        .split(['/', '\\'])
        .any(|part| part.eq_ignore_ascii_case("Tor Browser"))
}

/// The ordered probe paths for one member: install directories in
/// table order, the App Paths value last (the fallback).
pub fn member_candidates(
    member: &MemberSpec,
    roots: &Roots,
    app_paths: Option<PathBuf>,
) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = member
        .candidates
        .iter()
        .filter_map(|(kind, rel)| {
            roots.get(*kind).map(|root| {
                // Join with the root's own separator: the tables carry
                // Windows install paths, and on a non-Windows host
                // Path::join would insert '/' into a '\\' path.
                let base = root.to_string_lossy();
                let sep = if base.contains('\\') { "\\" } else { "/" };
                PathBuf::from(format!("{base}{sep}{rel}{sep}{}", member.exe_name))
            })
        })
        .collect();
    if let Some(path) = app_paths {
        out.push(path);
    }
    out
}

/// The first candidate that exists and is not a Tor bundle path.
pub fn select_member_path(
    candidates: &[PathBuf],
    exists: impl Fn(&std::path::Path) -> bool,
) -> Option<PathBuf> {
    candidates
        .iter()
        .find(|path| exists(path) && !is_tor_bundle_path(path))
        .cloned()
}

/// A member found on this machine, with the exe to launch.
#[derive(Clone, Debug)]
pub struct DetectedMember {
    pub member: &'static MemberSpec,
    pub exe: PathBuf,
}

/// Detect every member of one family table on this machine.
pub fn detect_members(table: &'static [MemberSpec], roots: &Roots) -> Vec<DetectedMember> {
    table
        .iter()
        .filter_map(|member| {
            let app_paths = platform::app_paths_exe(member.exe_name);
            let candidates = member_candidates(member, roots, app_paths);
            select_member_path(&candidates, |path| path.exists())
                .map(|exe| DetectedMember { member, exe })
        })
        .collect()
}

/// Map a Windows default-browser ProgId to a Gecko member, if the
/// default browser is one. ProgIds look like "FirefoxURL-308046B0AF4A39CB"
/// or "ZenHTML"; a prefix match on the member's brand is the rule.
pub fn gecko_member_for_progid(progid: &str) -> Option<&'static MemberSpec> {
    let lower = progid.to_ascii_lowercase();
    GECKO_MEMBERS.iter().find(|member| {
        lower.starts_with(&member.id.to_ascii_lowercase())
            || (member.id == "firefox" && lower.starts_with("firefoxurl"))
    })
}

/// Pick which detected Gecko browser the guided update launches:
/// the Windows default browser when it is a detected member, else
/// the first detected member in table order.
pub fn pick_gecko<'a>(
    detected: &'a [DetectedMember],
    default_progid: Option<&str>,
) -> Option<&'a DetectedMember> {
    if let Some(progid) = default_progid {
        if let Some(member) = gecko_member_for_progid(progid) {
            if let Some(found) = detected.iter().find(|d| d.member.id == member.id) {
                return Some(found);
            }
        }
    }
    detected.first()
}

/// The notice a Gecko row shows instead of a state claim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeckoNotice {
    None,
    /// Zen is detected but has never paired: Zen 1.21.15b+ carries an
    /// upstream native-messaging regression (issue #15432), so an
    /// unpaired Zen must not read as a registration fault.
    ZenRegression,
    /// LibreWolf is detected: the guided temporary install works,
    /// permanent install needs the signed build.
    LibreWolfSignedBuild,
}

/// Notice selection: the Zen regression notice wins over the
/// LibreWolf documentation note; a paired Zen clears it.
pub fn gecko_notice(detected: &[DetectedMember], paired: bool) -> GeckoNotice {
    let has = |id: &str| detected.iter().any(|d| d.member.id == id);
    if has("zen") && !paired {
        return GeckoNotice::ZenRegression;
    }
    if has("librewolf") {
        return GeckoNotice::LibreWolfSignedBuild;
    }
    GeckoNotice::None
}

/// The one-click guided Firefox update: open about:debugging in Firefox
/// and reveal the bundled zip in Explorer so the Load Temporary Add-on
/// picker lands on the right file. Release Firefox cannot permanently
/// install an unsigned zip (AMO signing is 0.6.0 scope); the temporary
/// route is the one the packaging itself documents for the shipped zip.
pub fn open_firefox_update(exe_dir: &std::path::Path, version: &str) -> Result<(), String> {
    open_gecko_update(exe_dir, version)
}

/// The one-click guided Gecko update: open about:debugging in the
/// detected Gecko browser and reveal the bundled zip in Explorer so
/// the Load Temporary Add-on picker lands on the right file. The
/// browser is whichever Gecko member the detection table finds (the
/// Windows default breaks ties) - on a Zen-only machine this launches
/// zen.exe, where the Firefox-only launcher used to error out.
pub fn open_gecko_update(exe_dir: &std::path::Path, version: &str) -> Result<(), String> {
    let zip = usagi::integration::bundled_firefox_zip(exe_dir, version);
    if !zip.exists() {
        return Err(format!(
            "bundled extension zip is missing: {}",
            zip.display()
        ));
    }
    let roots = Roots::from_env();
    let detected = detect_members(GECKO_MEMBERS, &roots);
    let progid = platform::default_browser_progid();
    let picked = pick_gecko(&detected, progid.as_deref()).ok_or_else(|| {
        "cannot locate a Gecko browser (Firefox, Zen, LibreWolf, Floorp, Waterfox) on this machine"
            .to_string()
    })?;
    std::process::Command::new(&picked.exe)
        .arg("about:debugging#/runtime/this-firefox")
        .spawn()
        .map_err(|e| format!("cannot open {}: {e}", picked.member.display))?;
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
    let callers = usagi::integration::read_callers(paths);
    // A family lookup accepts every alias token's callers; a brand
    // lookup stays exact.
    let prefixes: Vec<String> = match family_of(browser) {
        Some(family) if browser == family_token(family) => alias_tokens(family)
            .iter()
            .map(|token| format!("{token}:"))
            .collect(),
        _ => vec![format!("{browser}:")],
    };
    for prefix in &prefixes {
        if let Some(found) = callers.iter().find(|c| c.starts_with(prefix.as_str())) {
            return Some(found[prefix.len()..].to_string());
        }
    }
    None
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
    for family_token_name in FAMILIES {
        // Repair under whichever token actually has state on disk:
        // the canonical family token, or the legacy brand token when
        // only a 0.5.x manifest exists. The registry key is the same.
        let family = family_of(family_token_name).expect("family token");
        let browser = if manifest_path(paths, family_token_name).exists()
            || !manifest_path(paths, alias_tokens(family)[1]).exists()
        {
            family_token_name
        } else {
            alias_tokens(family)[1]
        };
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
        // Machine keys point at a protected manifest. Startup repairs only
        // this user's identity file; elevation is restricted to toggles.
        if udm_host::scope::discover(paths) == udm_host::reg::InstallScope::Machine {
            continue;
        }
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
        .or_else(|| {
            (family_of(browser) == Some(Family::Gecko)).then(|| FIREFOX_EXTENSION_ID.to_string())
        })
        .ok_or_else(|| "manifest missing and no caller extension ID is known".to_string())?;
    let name = host_name(browser).ok_or_else(|| format!("unsupported browser '{browser}'"))?;
    let written = usagi::integration::write_host_manifest(paths, browser, name, exe, &ext_id)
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
    let toast = match (family_of(browser), enabled) {
        (Some(Family::Chromium), true) => "Chromium integration registered",
        (Some(Family::Chromium), false) => "Chromium integration unregistered",
        (_, true) => "Gecko integration registered",
        (_, false) => "Gecko integration unregistered",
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
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_OPTION_NON_VOLATILE,
        REG_SZ,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// The Firefox executable registered under App Paths, if any.
    /// Read-only HKLM lookup; nothing is written.
    pub fn app_paths_firefox() -> Option<std::path::PathBuf> {
        app_paths_exe("firefox.exe")
    }

    /// The executable registered under App Paths for `exe_name`, if
    /// any. Read-only HKLM lookup; nothing is written.
    pub fn app_paths_exe(exe_name: &str) -> Option<std::path::PathBuf> {
        let path = wide(&format!(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{exe_name}"
        ));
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

    /// The Windows default browser's ProgId for https, from the
    /// per-user UserChoice association. Read-only; nothing is written.
    pub fn default_browser_progid() -> Option<String> {
        let path =
            wide(r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice");
        let value_name = wide("ProgId");
        let mut key: HKEY = 0;
        let rc = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, KEY_READ, &mut key) };
        if rc != ERROR_SUCCESS {
            return None;
        }
        let mut buf = [0u16; 256];
        let mut len = (buf.len() * 2) as u32;
        let rc = unsafe {
            RegQueryValueExW(
                key,
                value_name.as_ptr(),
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
            Some(text.to_string())
        }
    }

    pub fn key_exists(browser: &str) -> bool {
        usagi::Paths::discover()
            .is_ok_and(|paths| udm_host::reg::registration_present(&paths, browser))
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

    pub fn app_paths_exe(_exe_name: &str) -> Option<std::path::PathBuf> {
        None
    }

    pub fn default_browser_progid() -> Option<String> {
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
        assert_eq!(
            extension_freshness(Some("0.6.0"), Some("0.6.0"), false),
            Current
        );
        assert_eq!(
            extension_freshness(Some("0.6.0"), Some("0.6.0"), true),
            Current
        );
        // Mismatch: stale.
        assert_eq!(
            extension_freshness(Some("0.5.1"), Some("0.6.0"), true),
            Outdated
        );
        assert_eq!(
            extension_freshness(Some("0.7.0"), Some("0.6.0"), true),
            Outdated
        );
        // Paired but silent (the shipped 0.5.1 build): older than the
        // reporting build, treat as stale. No connection evidence yet:
        // unknown, not stale.
        assert_eq!(extension_freshness(None, Some("0.6.0"), true), Outdated);
        assert_eq!(extension_freshness(None, Some("0.6.0"), false), Unknown);
    }

    #[test]
    fn extension_id_rule_mirrors_the_host() {
        assert!(valid_extension_id("abcdefghijklmnopabcdefghijklmnop"));
        assert!(valid_extension_id("udm-integration@cino.pw"));
        assert!(!valid_extension_id(""));
        assert!(!valid_extension_id("has space"));
        assert!(!valid_extension_id("has/slash"));
        assert!(!valid_extension_id(r"has\backslash"));
        assert!(!valid_extension_id("has\"quote"));
    }

    #[test]
    fn host_names_and_keys_match_the_host_crate() {
        assert_eq!(host_name("chrome"), Some("pw.cino.udm.integration.chrome"));
        assert_eq!(
            host_name("firefox"),
            Some("pw.cino.udm.integration.firefox")
        );
        // Family tokens resolve to the same frozen identifiers.
        assert_eq!(
            host_name("chromium"),
            Some("pw.cino.udm.integration.chrome")
        );
        assert_eq!(host_name("gecko"), Some("pw.cino.udm.integration.firefox"));
        assert_eq!(registry_key("chromium"), registry_key("chrome"));
        assert_eq!(registry_key("gecko"), registry_key("firefox"));
        assert_eq!(host_name("edge"), None);
        assert_eq!(
            registry_key("chrome").as_deref(),
            Some(r"Software\Google\Chrome\NativeMessagingHosts\pw.cino.udm.integration.chrome")
        );
        assert_eq!(
            registry_key("firefox").as_deref(),
            Some(r"Software\Mozilla\NativeMessagingHosts\pw.cino.udm.integration.firefox")
        );
    }

    #[test]
    fn toggle_success_clears_only_that_browser() {
        let broken = vec!["chrome".to_string(), "firefox".to_string()];
        let (next, toast, revert) = apply_browser_toggle_done(&broken, "firefox", true, true);
        assert_eq!(next, vec!["chrome".to_string()]);
        assert_eq!(toast, "Gecko integration registered");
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
            .join("integration")
            .join("host-manifest-chrome.json")
            .exists());

        let written = ensure_manifest(&paths, "firefox", exe).unwrap();
        let text = std::fs::read_to_string(&written).unwrap();
        assert!(text.contains(FIREFOX_EXTENSION_ID));
        assert!(text.contains("allowed_extensions"));
        assert!(text.contains(r"C:\\udm\\udm-host.exe") || text.contains(r"C:\udm\udm-host.exe"));

        std::fs::write(
            dir.join("integration").join("host-manifest-firefox.json"),
            b"not-json",
        )
        .unwrap();
        let again = ensure_manifest(&paths, "firefox", exe).unwrap();
        let text = std::fs::read_to_string(&again).unwrap();
        assert!(text.contains("allowed_extensions"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn test_roots() -> Roots {
        Roots {
            local_app_data: Some(PathBuf::from(r"C:\Users\u\AppData\Local")),
            program_files: Some(PathBuf::from(r"C:\Program Files")),
            program_files_x86: Some(PathBuf::from(r"C:\Program Files (x86)")),
        }
    }

    #[test]
    fn gecko_probe_table_orders_install_dirs_before_app_paths() {
        let roots = test_roots();
        let zen = &GECKO_MEMBERS[1];
        assert_eq!(zen.id, "zen");
        let candidates =
            member_candidates(zen, &roots, Some(PathBuf::from(r"C:\AppPaths\zen.exe")));
        assert_eq!(
            candidates,
            vec![
                PathBuf::from(r"C:\Users\u\AppData\Local\Programs\Zen Browser\zen.exe"),
                PathBuf::from(r"C:\Program Files\Zen Browser\zen.exe"),
                PathBuf::from(r"C:\Program Files (x86)\Zen Browser\zen.exe"),
                PathBuf::from(r"C:\AppPaths\zen.exe"),
            ]
        );
    }

    #[test]
    fn zen_only_machine_resolves_zen_exe() {
        let roots = test_roots();
        let zen_exe = PathBuf::from(r"C:\Program Files\Zen Browser\zen.exe");
        // Every Gecko candidate misses except the Zen install dir.
        let detected: Vec<DetectedMember> = GECKO_MEMBERS
            .iter()
            .filter_map(|member| {
                let candidates = member_candidates(member, &roots, None);
                select_member_path(&candidates, |path| path == zen_exe)
                    .map(|exe| DetectedMember { member, exe })
            })
            .collect();
        assert_eq!(detected.len(), 1);
        assert_eq!(detected[0].member.id, "zen");
        let picked = pick_gecko(&detected, None).expect("zen must be pickable");
        assert_eq!(picked.exe, zen_exe);
    }

    #[test]
    fn tor_bundle_paths_are_never_selected() {
        let tor = PathBuf::from(r"C:\Users\u\Desktop\Tor Browser\Browser\firefox.exe");
        assert!(is_tor_bundle_path(&tor));
        assert!(!is_tor_bundle_path(&PathBuf::from(
            r"C:\Program Files\Mozilla Firefox\firefox.exe"
        )));
        // Even when the Tor path exists and a real Firefox does not,
        // the probe must come up empty rather than pick Tor.
        let picked = select_member_path(&[tor], |_| true);
        assert!(picked.is_none());
    }

    #[test]
    fn default_browser_progid_breaks_gecko_ties() {
        assert_eq!(
            gecko_member_for_progid("FirefoxURL-308046B0AF4A39CB").map(|m| m.id),
            Some("firefox")
        );
        assert_eq!(
            gecko_member_for_progid("ZenHTML").map(|m| m.id),
            Some("zen")
        );
        assert_eq!(
            gecko_member_for_progid("LibreWolfHTML").map(|m| m.id),
            Some("librewolf")
        );
        assert_eq!(gecko_member_for_progid("ChromeHTML").map(|m| m.id), None);
        let mk = |id: &'static str| {
            let member = GECKO_MEMBERS.iter().find(|m| m.id == id).unwrap();
            DetectedMember {
                member,
                exe: PathBuf::from(format!(r"C:\{id}\{}.exe", member.exe_name)),
            }
        };
        let detected = vec![mk("firefox"), mk("zen")];
        // Default browser Zen wins over table order.
        assert_eq!(
            pick_gecko(&detected, Some("ZenHTML")).unwrap().member.id,
            "zen"
        );
        // A Chromium default leaves the table order in charge.
        assert_eq!(
            pick_gecko(&detected, Some("ChromeHTML")).unwrap().member.id,
            "firefox"
        );
        assert_eq!(pick_gecko(&detected, None).unwrap().member.id, "firefox");
    }

    #[test]
    fn zen_notice_needs_detection_without_pairing() {
        let mk = |id: &'static str| {
            let member = GECKO_MEMBERS.iter().find(|m| m.id == id).unwrap();
            DetectedMember {
                member,
                exe: PathBuf::from("x.exe"),
            }
        };
        assert_eq!(
            gecko_notice(&[mk("zen")], false),
            GeckoNotice::ZenRegression
        );
        assert_eq!(gecko_notice(&[mk("zen")], true), GeckoNotice::None);
        assert_eq!(
            gecko_notice(&[mk("librewolf")], false),
            GeckoNotice::LibreWolfSignedBuild
        );
        // The regression notice wins when both are present and unpaired.
        assert_eq!(
            gecko_notice(&[mk("zen"), mk("librewolf")], false),
            GeckoNotice::ZenRegression
        );
        assert_eq!(gecko_notice(&[mk("firefox")], false), GeckoNotice::None);
    }

    #[test]
    fn family_alias_tokens_round_trip() {
        assert_eq!(family_of("chrome"), Some(Family::Chromium));
        assert_eq!(family_of("chromium"), Some(Family::Chromium));
        assert_eq!(family_of("firefox"), Some(Family::Gecko));
        assert_eq!(family_of("gecko"), Some(Family::Gecko));
        assert_eq!(family_of("edge"), None);
        assert_eq!(family_token(Family::Chromium), "chromium");
        assert_eq!(family_token(Family::Gecko), "gecko");
        assert_eq!(alias_tokens(Family::Gecko), ["gecko", "firefox"]);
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
