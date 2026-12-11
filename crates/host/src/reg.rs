//! Registration for `UDM-host` (G5 slice 2): the disclosed, user-invoked
//! opt-in that AGENTS.md §7 requires. Nothing here runs at app start and
//! nothing registers itself.
//!
//! Registration is per browser FAMILY (browser families Phase 1,
//! Unit 2). For one family, registration writes:
//!
//! * the manifest JSON into `<data>/integration/host-manifest-<family>.json`
//!   with the registered id's origin plus the published store origins
//!   (Gecko: the one registered extension) - only the registered id and
//!   the published store ids can ever launch the host;
//! * the HKCU Native Messaging host keys whose default value is that
//!   manifest path: Chromium writes the SAME host name under the Chrome,
//!   Edge, Vivaldi and Opera vendor keys, Gecko under the single Mozilla
//!   key - every key in BOTH registry views (64-bit and WOW6432Node),
//!   each write verified by read-back;
//! * the caller sidecar `udm-host.caller` next to the executable (this is
//!   how the running host knows which browser launched it);
//! * the caller into `<data>/integration/callers.json`, the coordinator's
//!   allow-list source. The write side migrates the file to
//!   `schema_version: 2` with canonical family tokens (`chromium:`,
//!   `gecko:`); legacy brand tokens canonicalize on any write, and the
//!   v1 shape stays readable in both directions (a 0.5.x reader sees the
//!   same `callers` array).
//!
//! The legacy brand tokens `chrome`/`firefox` stay accepted as aliases
//! of the family tokens.
//!
//! Install scope (installer Unit 3): the installer never writes Native
//! Messaging keys; it records the chosen scope as the `InstallScope`
//! string value (`machine` or `user`) under the UDM uninstall key in
//! the scope's hive. This module is the single source of truth for
//! registration: `register` resolves the scope from that marker (HKLM
//! first, then HKCU; no marker means a 0.5.x per-user install) and
//! writes the keys in the resolved hive only, and `unregister`
//! deletes in the resolved hive only, for both the current
//! `integration.*` family and the legacy `handoff.*` family. The
//! other hive's keys are removed exclusively by the installer's
//! elevated /HKLMONLY pass, under its gate (TC-16 contract): a
//! best-effort cross-hive delete here would succeed whenever the
//! calling process holds an admin-capable token and would strip
//! machine keys during an ordinary per-user uninstall. A per-machine registration is
//! invoked elevated by the installer at install end; run unprivileged
//! against a machine-scope marker, the HKLM write fails with access
//! denied and the failure surfaces - it is never silently redirected
//! to HKCU.
//!
//! Unregistration removes every key registration writes, in both views
//! (which also covers the legacy two-key set), and the caller, and
//! removes the sidecar when it names that family.

use serde_json::{json, Value};
use usagi::Paths;

pub struct BrowserSpec {
    pub browser: &'static str,
    pub host_name: &'static str,
    pub registry_key: String,
    pub caller: String,
}

/// Describe one supported browser's registration, or `None` for an
/// unsupported browser name.
pub fn describe(browser: &str, ext_id: &str) -> Option<BrowserSpec> {
    match browser {
        "chrome" => Some(BrowserSpec {
            browser: "chrome",
            host_name: "pw.cino.udm.integration.chrome",
            registry_key:
                r"Software\Google\Chrome\NativeMessagingHosts\pw.cino.udm.integration.chrome"
                    .to_string(),
            caller: format!("chrome:{ext_id}"),
        }),
        "firefox" => Some(BrowserSpec {
            browser: "firefox",
            host_name: "pw.cino.udm.integration.firefox",
            registry_key: r"Software\Mozilla\NativeMessagingHosts\pw.cino.udm.integration.firefox"
                .to_string(),
            caller: format!("firefox:{ext_id}"),
        }),
        _ => None,
    }
}

/// The Native Messaging manifest for one browser. Chrome pins the
/// allowed extensions via `allowed_origins` (the registered id plus the
/// published store ids); Firefox via `allowed_extensions`. Only the
/// registered id and the published store ids can ever launch the host.
pub fn manifest_json(spec: &BrowserSpec, ext_id: &str, exe_path: &str) -> Value {
    let mut manifest = json!({
        "name": spec.host_name,
        "description": "UDM browser integration host",
        "path": exe_path,
        "type": "stdio",
    });
    if spec.browser == "chrome" {
        manifest["allowed_origins"] = json!(usagi::integration::chromium_allowed_origins(ext_id));
    } else {
        manifest["allowed_extensions"] = json!([ext_id]);
    }
    manifest
}

/// One browser family's registration shape (browser families Phase 1).
pub struct FamilySpec {
    /// Canonical family token: `chromium` or `gecko`.
    pub family: &'static str,
    /// The frozen Native Messaging host name for the family.
    pub host_name: &'static str,
    /// Every HKCU key registration writes (leaf = `host_name`).
    pub registry_keys: Vec<String>,
    /// The canonical caller string, `<family>:<extension id>`.
    pub caller: String,
    /// Legacy brand tokens that name this family.
    pub aliases: &'static [&'static str],
}

/// Describe one family's registration from a family token or a legacy
/// brand alias, or `None` for an unsupported token.
pub fn family_describe(token: &str, ext_id: &str) -> Option<FamilySpec> {
    match token {
        "chromium" | "chrome" => {
            let host_name = "pw.cino.udm.integration.chrome";
            Some(FamilySpec {
                family: "chromium",
                host_name,
                registry_keys: [
                    r"Software\Google\Chrome\NativeMessagingHosts",
                    r"Software\Microsoft\Edge\NativeMessagingHosts",
                    r"Software\Vivaldi\NativeMessagingHosts",
                    r"Software\Opera Software\NativeMessagingHosts",
                ]
                .iter()
                .map(|root| format!(r"{root}\{host_name}"))
                .collect(),
                caller: format!("chromium:{ext_id}"),
                aliases: &["chrome"],
            })
        }
        "gecko" | "firefox" => {
            let host_name = "pw.cino.udm.integration.firefox";
            Some(FamilySpec {
                family: "gecko",
                host_name,
                registry_keys: vec![format!(
                    r"Software\Mozilla\NativeMessagingHosts\{host_name}"
                )],
                caller: format!("gecko:{ext_id}"),
                aliases: &["firefox"],
            })
        }
        _ => None,
    }
}

/// The pre-rename (legacy) registration for one family, plan M2: the
/// same registry roots as `family_describe`, under the legacy host
/// name (`pw.cino.udm.handoff.*`). Registration deletes these keys in
/// the same pass that writes the current ones; unregistration deletes
/// both sets. The two key sets are disjoint by construction - they
/// differ in the leaf - so a delete can never remove a key the same
/// pass just wrote.
pub fn legacy_family_describe(token: &str, ext_id: &str) -> Option<FamilySpec> {
    let spec = family_describe(token, ext_id)?;
    let legacy_host = match spec.family {
        "chromium" => "pw.cino.udm.handoff.chrome",
        _ => "pw.cino.udm.handoff.firefox",
    };
    let registry_keys = spec
        .registry_keys
        .iter()
        .map(|k| k.replace(spec.host_name, legacy_host))
        .collect();
    Some(FamilySpec {
        family: spec.family,
        host_name: legacy_host,
        registry_keys,
        caller: spec.caller.clone(),
        aliases: spec.aliases,
    })
}

/// The Native Messaging manifest for one family. Chromium pins the
/// allowed extensions via `allowed_origins` (the registered id plus the
/// published store ids); Gecko via `allowed_extensions`. Only the
/// registered id and the published store ids can ever launch the host.
pub fn manifest_json_family(spec: &FamilySpec, ext_id: &str, exe_path: &str) -> Value {
    let mut manifest = json!({
        "name": spec.host_name,
        "description": "UDM browser integration host",
        "path": exe_path,
        "type": "stdio",
    });
    if spec.family == "chromium" {
        manifest["allowed_origins"] = json!(usagi::integration::chromium_allowed_origins(ext_id));
    } else {
        manifest["allowed_extensions"] = json!([ext_id]);
    }
    manifest
}

/// A registry hive a registration can live in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hive {
    LocalMachine,
    CurrentUser,
}

/// The install scope chosen at install time (installer Unit 3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InstallScope {
    Machine,
    User,
    Portable,
}

impl InstallScope {
    /// The hive this scope registers in.
    pub fn hive(self) -> Hive {
        match self {
            InstallScope::Machine => Hive::LocalMachine,
            InstallScope::User | InstallScope::Portable => Hive::CurrentUser,
        }
    }
}

/// The uninstall key the installer writes the scope marker under, in
/// the scope's hive.
pub const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\UDM";

/// The string value under [`UNINSTALL_KEY`] carrying the scope:
/// `machine` or `user`.
pub const SCOPE_VALUE_NAME: &str = "InstallScope";

/// The legacy `handoff.*` key set for one family: the same vendor
/// roots with the pre-rename host name. Unregistration sweeps these
/// alongside the current family keys.
pub fn legacy_registry_keys(spec: &FamilySpec) -> Vec<String> {
    spec.registry_keys
        .iter()
        .map(|k| k.replace("pw.cino.udm.integration.", "pw.cino.udm.handoff."))
        .collect()
}

/// One planned registration from `--register-all`: the hive the
/// resolved scope dictates, the family token, and the extension id.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlannedRegistration {
    pub hive: Hive,
    pub family: &'static str,
    pub ext_id: String,
}

/// Plan `--register-all` from the recorded callers: canonicalize each
/// caller, keep the two browser families, drop anything else and any
/// duplicate, and bind every entry to the resolved scope's hive -
/// never both hives. An empty caller list plans nothing (the mode is
/// a no-op success then).
pub fn plan_registrations(callers: &[String], scope: InstallScope) -> Vec<PlannedRegistration> {
    let mut out: Vec<PlannedRegistration> = Vec::new();
    for caller in callers {
        let canonical = canonical_caller(caller);
        let Some((family, ext_id)) = canonical.split_once(':') else {
            continue;
        };
        let family: &'static str = match family {
            "chromium" => "chromium",
            "gecko" => "gecko",
            _ => continue,
        };
        if ext_id.is_empty() {
            continue;
        }
        let planned = PlannedRegistration {
            hive: scope.hive(),
            family,
            ext_id: ext_id.to_string(),
        };
        if !out.contains(&planned) {
            out.push(planned);
        }
    }
    out
}

/// Canonicalize one caller string to its family token: a legacy brand
/// prefix (`chrome:`, `firefox:`) becomes the family prefix; anything
/// else passes through unchanged.
pub fn canonical_caller(caller: &str) -> String {
    if let Some(id) = caller.strip_prefix("chrome:") {
        format!("chromium:{id}")
    } else if let Some(id) = caller.strip_prefix("firefox:") {
        format!("gecko:{id}")
    } else {
        caller.to_string()
    }
}

/// The callers.json schema version the write side emits. Version 1 (the
/// implicit pre-migration shape) carried only the `callers` array;
/// version 2 adds this field and canonical family tokens. Readers key
/// off the `callers` array only, so both versions read in both
/// directions.
pub const CALLERS_SCHEMA_VERSION: u32 = 2;

/// Shape the callers file body: schema_version 2, every caller
/// canonicalized to its family token, duplicates after
/// canonicalization collapsed, order preserved.
pub fn callers_json(callers: &[String]) -> Value {
    let mut out: Vec<String> = Vec::new();
    for c in callers {
        let c = canonical_caller(c);
        if !out.contains(&c) {
            out.push(c);
        }
    }
    json!({"schema_version": CALLERS_SCHEMA_VERSION, "callers": out})
}

fn callers_path(paths: &Paths) -> std::path::PathBuf {
    usagi::integration::data_dir(paths).join("callers.json")
}

fn read_callers(paths: &Paths) -> Vec<String> {
    usagi::integration::read_callers(paths)
}

fn write_callers(paths: &Paths, callers: &[String]) -> std::io::Result<()> {
    let dir = usagi::integration::data_dir(paths);
    std::fs::create_dir_all(&dir)?;
    let text =
        serde_json::to_string_pretty(&callers_json(callers)).map_err(std::io::Error::other)?;
    std::fs::write(callers_path(paths), text)
}

fn sidecar_path() -> std::io::Result<std::path::PathBuf> {
    let exe = std::env::current_exe()?;
    Ok(exe.with_file_name("udm-host.caller"))
}

/// IDs cross the elevation command line as single ASCII tokens. Reject shell
/// metacharacters, control bytes and argument delimiters before requesting it.
pub fn valid_extension_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 256
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"@._-{}".contains(&b))
}

fn machine_operation(browser: &str, id: Option<&str>) -> i32 {
    match machine_operation_result(browser, id) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("UDM-host: {e}");
            1
        }
    }
}

fn machine_operation_result(browser: &str, id: Option<&str>) -> std::io::Result<()> {
    // This runs before creating a directory or opening a write-capable key.
    // A direct unelevated helper invocation is a refusal, not another runas.
    crate::elevation::authorize_write(Hive::LocalMachine)?;
    if id.is_some_and(|id| !valid_extension_id(id)) {
        return Err(std::io::Error::other("invalid extension ID"));
    }
    let spec = family_describe(browser, id.unwrap_or("x"))
        .ok_or_else(|| std::io::Error::other("unsupported browser family"))?;
    let exe = std::env::current_exe()?;
    let dir = exe
        .parent()
        .ok_or_else(|| std::io::Error::other("host directory missing"))?
        .join("integration");
    let manifest = dir.join(format!("host-manifest-{}.json", spec.family));
    if let Some(id) = id {
        std::fs::create_dir_all(&dir)?;
        let text =
            serde_json::to_vec_pretty(&manifest_json_family(&spec, id, &exe.to_string_lossy()))?;
        std::fs::write(&manifest, text)?;
        platform::set_host_keys(&spec, &manifest.to_string_lossy(), Hive::LocalMachine)?;
    } else {
        platform::delete_host_keys(&spec, Hive::LocalMachine)?;
    }
    platform::delete_legacy_host_keys(&spec, Hive::LocalMachine)?;
    if let Some(legacy) = legacy_family_describe(browser, id.unwrap_or("x")) {
        platform::delete_host_keys(&legacy, Hive::LocalMachine)?;
    }
    Ok(())
}

/// Read status in the same hive that registration uses. Never opens for write.
pub fn registration_present(paths: &Paths, browser: &str) -> bool {
    let Some(spec) = family_describe(browser, "x") else {
        return false;
    };
    #[cfg(windows)]
    return platform::VIEW_FLAGS.iter().any(|&view| {
        platform::read_key_default_value(
            &spec.registry_keys[0],
            view,
            crate::scope::discover(paths).hive(),
        )
        .is_ok_and(|path| !path.is_empty() && std::path::Path::new(&path).is_file())
    });
    #[cfg(not(windows))]
    {
        let _ = (paths, spec);
        false
    }
}

pub fn run(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("--register") if args.len() == 3 => register(&args[1], &args[2]),
        Some("--unregister") if args.len() == 2 => unregister(&args[1], false),
        Some("--unregister-local") if args.len() == 2 => unregister(&args[1], true),
        Some("--register-all") if args.len() == 1 => register_all(),
        Some("--machine-register") if args.len() == 3 => {
            machine_operation(&args[1], Some(&args[2]))
        }
        Some("--machine-unregister") if args.len() == 2 => machine_operation(&args[1], None),
        _ => {
            eprintln!("usage: UDM-host --register <chromium|gecko|chrome|firefox> <extension-id>");
            eprintln!("       UDM-host --unregister <chromium|gecko|chrome|firefox>");
            eprintln!("       UDM-host --register-all");
            eprintln!("       UDM-host            (bridge mode, run by the browser)");
            2
        }
    }
}

/// Re-register every recorded caller into the resolved scope's hive.
/// This is the installer's install-end entry for a per-machine
/// install (installer Unit 3): the installer is already elevated, so
/// the HKLM writes the scope resolver selects can succeed. It reads
/// callers.json only - no caller file, no registrations; zero callers
/// is a no-op success. Each caller goes through the same `register`
/// path as an explicit `--register`, which re-resolves the scope, so
/// a plan entry and its execution can never disagree about the hive
/// inside one process.
fn register_all() -> i32 {
    let paths = match Paths::discover() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("UDM-host: cannot locate the data directory: {e}");
            return 1;
        }
    };
    let scope = crate::scope::discover(&paths);
    let plan = plan_registrations(&read_callers(&paths), scope);
    if plan.is_empty() {
        println!("register-all: no recorded callers, nothing to register");
        return 0;
    }
    let mut rc = 0;
    for entry in &plan {
        if register(entry.family, &entry.ext_id) != 0 {
            rc = 1;
        }
    }
    rc
}

fn register(browser: &str, ext_id: &str) -> i32 {
    let Some(spec) = family_describe(browser, ext_id) else {
        eprintln!("UDM-host: unsupported browser '{browser}' (chromium, gecko, chrome or firefox)");
        return 2;
    };
    if !valid_extension_id(ext_id) {
        eprintln!("UDM-host: extension id looks invalid");
        return 2;
    }
    let paths = match Paths::discover() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("UDM-host: cannot locate the data directory: {e}");
            return 1;
        }
    };
    usagi::integration::migrate_data_dir(&paths);
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("UDM-host: cannot locate this executable: {e}");
            return 1;
        }
    };
    let exe_str = exe.to_string_lossy().to_string();
    let scope = crate::scope::discover(&paths);
    // REGHEAL Fix 1: one scope, one manifest path. Machine scope
    // writes only the install-dir manifest the HKLM keys point to
    // (inside the elevated machine operation); writing a second
    // per-user copy here is what let the two diverge in the field.
    // User/portable scope writes the data-dir manifest its HKCU keys
    // point to.
    let install_dir = exe.parent().map(std::path::Path::to_path_buf);
    let manifest_path = match &install_dir {
        Some(dir) => usagi::integration::scope_manifest_path(
            scope == InstallScope::Machine,
            dir,
            &paths,
            spec.family,
        ),
        None => usagi::integration::data_dir(&paths)
            .join(format!("host-manifest-{}.json", spec.family)),
    };
    if scope != InstallScope::Machine {
        let dir = usagi::integration::data_dir(&paths);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            eprintln!("UDM-host: cannot create {}: {e}", dir.display());
            return 1;
        }
        let manifest = manifest_json_family(&spec, ext_id, &exe_str);
        let text = serde_json::to_string_pretty(&manifest).unwrap_or_default();
        if let Err(e) = std::fs::write(&manifest_path, text) {
            eprintln!("UDM-host: cannot write the manifest: {e}");
            return 1;
        }
    }
    let result = if scope == InstallScope::Machine {
        if crate::elevation::is_elevated() {
            machine_operation_result(browser, Some(ext_id))
        } else {
            crate::elevation::request(
                &format!("--machine-register {} {}", spec.family, ext_id),
                scope,
            )
        }
    } else {
        platform::set_host_keys(&spec, &manifest_path.to_string_lossy(), scope.hive())
    };
    if let Err(e) = result {
        eprintln!("UDM-host: registration failed: {e}");
        return 1;
    }
    if scope == InstallScope::Machine {
        // HKCU wins browser discovery over HKLM. Remove this account's stale
        // registration only after the approved machine registration succeeds.
        if let Err(e) = platform::delete_host_keys(&spec, Hive::CurrentUser) {
            eprintln!("UDM-host: cannot remove the superseded user registration: {e}");
            return 1;
        }
        let _ = platform::delete_legacy_host_keys(&spec, Hive::CurrentUser);
    }
    // M2: the same pass removes the legacy (pre-rename) host keys,
    // so a browser never sees two UDM hosts. Best-effort: the write
    // above already succeeded, and the legacy keys are inert without
    // a registration pointing at them.
    if scope != InstallScope::Machine {
        if let Some(legacy) = legacy_family_describe(browser, ext_id) {
            let _ = platform::delete_host_keys(&legacy, scope.hive());
        }
    }
    // Program Files is read-only to the original caller. The browser launch
    // validates its per-family manifest, never this legacy bare-launch file.
    if scope != InstallScope::Machine {
        match sidecar_path() {
            Ok(sidecar) => {
                if let Err(e) = std::fs::write(&sidecar, format!("{}\n", spec.caller)) {
                    eprintln!("UDM-host: cannot write the caller sidecar: {e}");
                    return 1;
                }
            }
            Err(e) => {
                eprintln!("UDM-host: cannot locate the sidecar path: {e}");
                return 1;
            }
        }
    }
    let mut callers = read_callers(&paths);
    if !callers.contains(&spec.caller) {
        callers.push(spec.caller.clone());
    }
    if let Err(e) = write_callers(&paths, &callers) {
        eprintln!("UDM-host: cannot write the callers list: {e}");
        return 1;
    }
    println!(
        "registered {} for {} ({}) scope={scope:?}",
        spec.host_name, spec.family, spec.caller
    );
    println!("manifest: {}", manifest_path.display());
    0
}

fn unregister(browser: &str, local_only: bool) -> i32 {
    // The extension id is not needed to undo: describe with a placeholder
    // to recover the key list, then strip any caller of this family -
    // canonical or legacy brand token - from the list.
    let Some(spec) = family_describe(browser, "x") else {
        eprintln!("UDM-host: unsupported browser '{browser}' (chromium, gecko, chrome or firefox)");
        return 2;
    };
    // Delete in the resolved scope's hive ONLY, for both name
    // families (a failure there fails the run). The other hive is
    // never touched here: its cleanup belongs exclusively to the
    // installer's elevated /HKLMONLY pass under the remove-all /
    // machine-scope gate (TC-16 contract). A best-effort cross-hive
    // delete succeeds under an admin-capable token and stripped the
    // HKLM legacy keys during plain per-user uninstalls (Unit 3 rig
    // TC16-UNCHECKED / TC16-SILENT, 2026-12-08).
    let paths = match Paths::discover() {
        Ok(paths) => paths,
        Err(e) => {
            eprintln!("UDM-host: cannot locate the data directory: {e}");
            return 1;
        }
    };
    // The uninstaller owns its elevated HKLM sweep. This entry cleans only
    // the invoking account's metadata/keys, even after ARP was removed.
    let scope = if local_only {
        InstallScope::User
    } else {
        crate::scope::discover(&paths)
    };
    let result = if scope == InstallScope::Machine {
        if crate::elevation::is_elevated() {
            machine_operation_result(browser, None)
        } else {
            crate::elevation::request(&format!("--machine-unregister {}", spec.family), scope)
        }
    } else {
        platform::delete_host_keys(&spec, scope.hive())
    };
    if let Err(e) = result {
        eprintln!("UDM-host: registry delete failed: {e}");
        return 1;
    }
    if scope != InstallScope::Machine {
        let _ = platform::delete_legacy_host_keys(&spec, scope.hive());
        // M2: unregistration removes the legacy (pre-rename) key set
        // too - same roots, legacy leaf (see legacy_family_describe) -
        // deleted in the resolved scope's hive, like the deletes above.
        if let Some(legacy) = legacy_family_describe(browser, "x") {
            let _ = platform::delete_host_keys(&legacy, scope.hive());
        }
    }
    if let Ok(paths) = Paths::discover() {
        let prefix = format!("{}:", spec.family);
        let callers: Vec<String> = read_callers(&paths)
            .into_iter()
            .filter(|c| !canonical_caller(c).starts_with(&prefix))
            .collect();
        let _ = write_callers(&paths, &callers);
    }
    if scope != InstallScope::Machine {
        if let Ok(sidecar) = sidecar_path() {
            if let Ok(text) = std::fs::read_to_string(&sidecar) {
                let head = text.trim_start();
                let names_family = head.starts_with(&format!("{}:", spec.family))
                    || spec
                        .aliases
                        .iter()
                        .any(|a| head.starts_with(&format!("{a}:")));
                if names_family {
                    let _ = std::fs::remove_file(&sidecar);
                }
            }
        }
    }
    println!("unregistered the {} integration host", spec.family);
    0
}

#[cfg(windows)]
pub(crate) mod platform {
    use super::{FamilySpec, Hive};
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegOpenKeyExW, RegQueryValueExW,
        RegSetValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY,
        KEY_WOW64_64KEY, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
    };

    fn hive_root(hive: Hive) -> HKEY {
        match hive {
            Hive::LocalMachine => HKEY_LOCAL_MACHINE,
            Hive::CurrentUser => HKEY_CURRENT_USER,
        }
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn check(code: u32, what: &str) -> std::io::Result<()> {
        if code == 0 {
            Ok(())
        } else {
            Err(std::io::Error::other(format!("{what}: os error {code}")))
        }
    }

    /// The two registry views every registration key is written in:
    /// the native 64-bit view and the WOW6432Node 32-bit view.
    pub const VIEW_FLAGS: [u32; 2] = [KEY_WOW64_64KEY, KEY_WOW64_32KEY];

    /// Set one key's default (unnamed) value to a string in one view.
    pub fn set_key_default_value(
        key_path: &str,
        value: &str,
        view: u32,
        hive: Hive,
    ) -> std::io::Result<()> {
        crate::elevation::authorize_write(hive)?;
        unsafe {
            let key = to_wide(key_path);
            let mut hkey: HKEY = 0;
            let code = RegCreateKeyExW(
                hive_root(hive),
                key.as_ptr(),
                0,
                std::ptr::null_mut(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE | view,
                std::ptr::null(),
                &mut hkey,
                std::ptr::null_mut(),
            );
            check(code, "create key")?;
            let wide = to_wide(value);
            let bytes = (wide.len() * 2) as u32;
            let code = RegSetValueExW(
                hkey,
                std::ptr::null_mut(),
                0,
                REG_SZ,
                wide.as_ptr() as *const u8,
                bytes,
            );
            let _ = RegCloseKey(hkey);
            check(code, "set manifest path")?;
            Ok(())
        }
    }

    /// Read one key's default value in one view.
    pub fn read_key_default_value(
        key_path: &str,
        view: u32,
        hive: Hive,
    ) -> std::io::Result<String> {
        unsafe {
            let key = to_wide(key_path);
            let mut hkey: HKEY = 0;
            let code = RegOpenKeyExW(hive_root(hive), key.as_ptr(), 0, KEY_READ | view, &mut hkey);
            check(code, "open key")?;
            let mut buf = vec![0u16; 1024];
            let mut bytes = (buf.len() * 2) as u32;
            let mut ty: u32 = 0;
            let code = RegQueryValueExW(
                hkey,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut ty,
                buf.as_mut_ptr() as *mut u8,
                &mut bytes,
            );
            let _ = RegCloseKey(hkey);
            check(code, "read value")?;
            let units = (bytes as usize / 2).min(buf.len());
            buf.truncate(units);
            while buf.last() == Some(&0) {
                buf.pop();
            }
            Ok(String::from_utf16_lossy(&buf))
        }
    }

    /// Delete one key tree in one view. An absent key is success.
    pub fn delete_key_tree(key_path: &str, view: u32, hive: Hive) -> std::io::Result<()> {
        crate::elevation::authorize_write(hive)?;
        unsafe {
            let Some(split) = key_path.rfind('\\') else {
                return Err(std::io::Error::other("key path has no parent"));
            };
            let (parent_path, leaf) = (&key_path[..split], &key_path[split + 1..]);
            let parent = to_wide(parent_path);
            let mut hkey: HKEY = 0;
            let code = RegOpenKeyExW(
                hive_root(hive),
                parent.as_ptr(),
                0,
                KEY_WRITE | view,
                &mut hkey,
            );
            // 2 == ERROR_FILE_NOT_FOUND: already gone is success here.
            if code == 2 {
                return Ok(());
            }
            check(code, "open parent key")?;
            let leaf_w = to_wide(leaf);
            let code = RegDeleteTreeW(hkey, leaf_w.as_ptr());
            let _ = RegCloseKey(hkey);
            if code == 2 {
                return Ok(());
            }
            check(code, "delete key")
        }
    }

    /// Read one NAMED string value under a key in one view. `Ok(None)`
    /// when the key or the value is absent.
    pub fn read_named_value(
        key_path: &str,
        name: &str,
        view: u32,
        hive: Hive,
    ) -> std::io::Result<Option<String>> {
        unsafe {
            let key = to_wide(key_path);
            let mut hkey: HKEY = 0;
            let code = RegOpenKeyExW(hive_root(hive), key.as_ptr(), 0, KEY_READ | view, &mut hkey);
            // 2 == ERROR_FILE_NOT_FOUND: no key, so no value.
            if code == 2 {
                return Ok(None);
            }
            check(code, "open key for named value")?;
            let name_w = to_wide(name);
            let mut buf = vec![0u16; 256];
            let mut bytes = (buf.len() * 2) as u32;
            let mut ty: u32 = 0;
            let code = RegQueryValueExW(
                hkey,
                name_w.as_ptr(),
                std::ptr::null_mut(),
                &mut ty,
                buf.as_mut_ptr() as *mut u8,
                &mut bytes,
            );
            let _ = RegCloseKey(hkey);
            if code == 2 {
                return Ok(None);
            }
            check(code, "read named value")?;
            let units = (bytes as usize / 2).min(buf.len());
            buf.truncate(units);
            while buf.last() == Some(&0) {
                buf.pop();
            }
            Ok(Some(String::from_utf16_lossy(&buf)))
        }
    }

    /// Write every key of the family in both views of one hive, each
    /// verified by read-back in the same view.
    pub fn set_host_keys(
        spec: &FamilySpec,
        manifest_path: &str,
        hive: Hive,
    ) -> std::io::Result<()> {
        for key in &spec.registry_keys {
            for view in VIEW_FLAGS {
                set_key_default_value(key, manifest_path, view, hive)?;
                let back = read_key_default_value(key, view, hive)?;
                if back != manifest_path {
                    return Err(std::io::Error::other(format!(
                        "read-back mismatch for {key} (view {view}): {back}"
                    )));
                }
            }
        }
        Ok(())
    }

    /// Remove every key of the family in both views of one hive. This
    /// also covers the legacy two-key set: the pre-family code wrote
    /// the same leaf under the Google and Mozilla roots, in the
    /// writer's native view. Callers pass the legacy spec separately
    /// for the pre-rename key set (see legacy_family_describe); this
    /// function removes exactly the keys of the spec it is given.
    pub fn delete_host_keys(spec: &FamilySpec, hive: Hive) -> std::io::Result<()> {
        for key in &spec.registry_keys {
            for view in VIEW_FLAGS {
                delete_key_tree(key, view, hive)?;
            }
        }
        Ok(())
    }

    /// Remove the legacy `handoff.*` keys of the family in both views
    /// of one hive.
    pub fn delete_legacy_host_keys(spec: &FamilySpec, hive: Hive) -> std::io::Result<()> {
        for key in super::legacy_registry_keys(spec) {
            for view in VIEW_FLAGS {
                delete_key_tree(&key, view, hive)?;
            }
        }
        Ok(())
    }
}

#[cfg(not(windows))]
pub(crate) mod platform {
    use super::{FamilySpec, Hive};

    pub fn set_host_keys(
        _spec: &FamilySpec,
        _manifest_path: &str,
        _hive: Hive,
    ) -> std::io::Result<()> {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "registration exists only on Windows",
        ))
    }

    pub fn delete_host_keys(_spec: &FamilySpec, _hive: Hive) -> std::io::Result<()> {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "registration exists only on Windows",
        ))
    }

    pub fn delete_legacy_host_keys(_spec: &FamilySpec, _hive: Hive) -> std::io::Result<()> {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "registration exists only on Windows",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chrome_manifest_pins_the_registered_and_store_extensions() {
        let spec = describe("chrome", "abc123").unwrap();
        assert_eq!(spec.caller, "chrome:abc123");
        let m = manifest_json(&spec, "abc123", r"C:\udm\udm-host.exe");
        let origins = m["allowed_origins"].as_array().unwrap();
        assert_eq!(origins[0], "chrome-extension://abc123/");
        assert_eq!(
            origins.len(),
            1 + usagi::integration::CHROMIUM_STORE_EXTENSION_IDS.len()
        );
        for store_id in usagi::integration::CHROMIUM_STORE_EXTENSION_IDS {
            assert!(origins.contains(&json!(format!("chrome-extension://{store_id}/"))));
        }
        assert_eq!(m["type"], "stdio");
    }

    #[test]
    fn firefox_manifest_uses_allowed_extensions() {
        let spec = describe("firefox", "ext@example.com").unwrap();
        assert_eq!(spec.caller, "firefox:ext@example.com");
        let m = manifest_json(&spec, "ext@example.com", r"C:\udm\udm-host.exe");
        assert_eq!(m["allowed_extensions"][0], "ext@example.com");
    }

    #[test]
    fn unknown_browser_is_rejected() {
        assert!(describe("safari", "x").is_none());
    }

    #[test]
    fn chromium_keys_are_the_four_vendor_keys() {
        let spec = family_describe("chromium", "abc123").unwrap();
        assert_eq!(spec.family, "chromium");
        assert_eq!(spec.host_name, "pw.cino.udm.integration.chrome");
        assert_eq!(
            spec.registry_keys,
            [
                r"Software\Google\Chrome\NativeMessagingHosts\pw.cino.udm.integration.chrome",
                r"Software\Microsoft\Edge\NativeMessagingHosts\pw.cino.udm.integration.chrome",
                r"Software\Vivaldi\NativeMessagingHosts\pw.cino.udm.integration.chrome",
                r"Software\Opera Software\NativeMessagingHosts\pw.cino.udm.integration.chrome",
            ]
        );
        assert_eq!(spec.caller, "chromium:abc123");
    }

    #[test]
    fn gecko_key_is_the_single_mozilla_key() {
        let spec = family_describe("gecko", "ext@example.com").unwrap();
        assert_eq!(spec.family, "gecko");
        assert_eq!(
            spec.registry_keys,
            [r"Software\Mozilla\NativeMessagingHosts\pw.cino.udm.integration.firefox"]
        );
        assert_eq!(spec.caller, "gecko:ext@example.com");
    }

    #[test]
    fn legacy_chromium_keys_carry_the_handoff_leaf() {
        let spec = legacy_family_describe("chromium", "abc123").unwrap();
        assert_eq!(spec.family, "chromium");
        assert_eq!(spec.host_name, "pw.cino.udm.handoff.chrome");
        assert_eq!(
            spec.registry_keys,
            [
                r"Software\Google\Chrome\NativeMessagingHosts\pw.cino.udm.handoff.chrome",
                r"Software\Microsoft\Edge\NativeMessagingHosts\pw.cino.udm.handoff.chrome",
                r"Software\Vivaldi\NativeMessagingHosts\pw.cino.udm.handoff.chrome",
                r"Software\Opera Software\NativeMessagingHosts\pw.cino.udm.handoff.chrome",
            ]
        );
        assert_eq!(spec.caller, "chromium:abc123");
    }

    #[test]
    fn legacy_gecko_key_carries_the_handoff_leaf() {
        let spec = legacy_family_describe("gecko", "ext@example.com").unwrap();
        assert_eq!(spec.family, "gecko");
        assert_eq!(
            spec.registry_keys,
            [r"Software\Mozilla\NativeMessagingHosts\pw.cino.udm.handoff.firefox"]
        );
        assert_eq!(spec.caller, "gecko:ext@example.com");
    }

    #[test]
    fn legacy_and_current_key_sets_are_disjoint() {
        // The M2 same-pass guarantee: registration writes the current
        // set and deletes the legacy set in one pass, so the delete
        // set must never contain a key the same pass just wrote.
        for token in ["chromium", "gecko", "chrome", "firefox"] {
            let current = family_describe(token, "x").unwrap();
            let legacy = legacy_family_describe(token, "x").unwrap();
            assert_eq!(current.registry_keys.len(), legacy.registry_keys.len());
            for key in &legacy.registry_keys {
                assert!(
                    !current.registry_keys.contains(key),
                    "legacy key {key} collides with the current set"
                );
            }
            // Same roots: each legacy key is its current counterpart
            // with only the leaf swapped.
            for (now, old) in current.registry_keys.iter().zip(&legacy.registry_keys) {
                assert_eq!(now.replace(current.host_name, legacy.host_name), *old);
            }
        }
    }

    #[test]
    fn legacy_aliases_resolve_to_the_family_spec() {
        let via_alias = family_describe("chrome", "abc123").unwrap();
        let via_family = family_describe("chromium", "abc123").unwrap();
        assert_eq!(via_alias.registry_keys, via_family.registry_keys);
        assert_eq!(via_alias.caller, "chromium:abc123");
        let via_alias = family_describe("firefox", "e@x").unwrap();
        let via_family = family_describe("gecko", "e@x").unwrap();
        assert_eq!(via_alias.registry_keys, via_family.registry_keys);
        assert_eq!(via_alias.caller, "gecko:e@x");
        assert!(family_describe("safari", "x").is_none());
    }

    #[test]
    fn family_manifests_pin_the_registered_and_store_extensions() {
        let spec = family_describe("chromium", "abcdefghijklmnopabcdefghijklmnop").unwrap();
        let m = manifest_json_family(
            &spec,
            "abcdefghijklmnopabcdefghijklmnop",
            r"C:\udm\udm-host.exe",
        );
        let origins = m["allowed_origins"].as_array().unwrap();
        // The registered (sideload) id first, then every published
        // store id: Chrome Web Store, then Edge Add-ons.
        assert_eq!(
            origins[0],
            "chrome-extension://abcdefghijklmnopabcdefghijklmnop/"
        );
        assert_eq!(
            origins.len(),
            1 + usagi::integration::CHROMIUM_STORE_EXTENSION_IDS.len()
        );
        assert!(origins.contains(&json!(
            "chrome-extension://alcngbbggbcbjkbhlmampinlcioihcmm/"
        )));
        assert!(origins.contains(&json!(
            "chrome-extension://icddgiofbkoggmmpbjobhhlgkklhdneh/"
        )));
        // Registering a store id itself yields no duplicate entry.
        let spec = family_describe("chromium", "alcngbbggbcbjkbhlmampinlcioihcmm").unwrap();
        let m = manifest_json_family(
            &spec,
            "alcngbbggbcbjkbhlmampinlcioihcmm",
            r"C:\udm\udm-host.exe",
        );
        let dup = m["allowed_origins"].as_array().unwrap();
        assert_eq!(
            dup.len(),
            usagi::integration::CHROMIUM_STORE_EXTENSION_IDS.len()
        );
        assert_eq!(
            dup.iter()
                .filter(
                    |o| o.as_str() == Some("chrome-extension://alcngbbggbcbjkbhlmampinlcioihcmm/")
                )
                .count(),
            1
        );
        // Gecko still pins exactly the one registered extension.
        let spec = family_describe("gecko", "ext@example.com").unwrap();
        let m = manifest_json_family(&spec, "ext@example.com", r"C:\udm\udm-host.exe");
        let exts = m["allowed_extensions"].as_array().unwrap();
        assert_eq!(exts.len(), 1);
        assert_eq!(exts[0], "ext@example.com");
    }

    #[test]
    fn canonical_caller_maps_legacy_tokens() {
        assert_eq!(canonical_caller("chrome:abc"), "chromium:abc");
        assert_eq!(canonical_caller("firefox:e@x"), "gecko:e@x");
        assert_eq!(canonical_caller("chromium:abc"), "chromium:abc");
        assert_eq!(canonical_caller("installer:udm-host"), "installer:udm-host");
    }

    #[test]
    fn callers_json_migrates_tokens_and_dedups() {
        let body = callers_json(&[
            "chrome:abc".to_string(),
            "chromium:abc".to_string(),
            "firefox:e@x".to_string(),
        ]);
        assert_eq!(body["schema_version"], CALLERS_SCHEMA_VERSION);
        assert_eq!(body["callers"], json!(["chromium:abc", "gecko:e@x"]));
    }

    #[test]
    fn callers_json_keeps_the_v1_readable_shape() {
        // The downgrade property: a pre-migration reader keys off the
        // `callers` array of strings only, and still finds it unchanged
        // in a schema_version 2 file.
        let body = callers_json(&["chromium:abc".to_string()]);
        let callers = body["callers"].as_array().unwrap();
        assert!(callers.iter().all(|v| v.is_string()));
        assert_eq!(callers[0], "chromium:abc");
    }

    #[cfg(windows)]
    #[test]
    fn both_views_share_hkcu_software_with_readback() {
        use super::platform::{
            delete_key_tree, read_key_default_value, set_key_default_value, VIEW_FLAGS,
        };
        // HKCU\Software is a SHARED key across the WOW64 views:
        // KEY_WOW64_64KEY / KEY_WOW64_32KEY redirection covers
        // HKLM\Software and specific HKCU\Software\Classes subkeys,
        // not HKCU\Software\<vendor>. A write through one view is
        // therefore the same key read through the other. Production
        // set/delete still runs in BOTH views (VIEW_FLAGS unchanged):
        // idempotent on shared keys, and correct on the subkeys
        // Windows does redirect. This test pins the true semantics.
        //
        // The guard deletes the test key in both views on drop, so
        // even a panicking assert leaves no residue that could flip
        // the next run.
        struct Cleanup(String);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                for view in VIEW_FLAGS {
                    let _ = delete_key_tree(&self.0, view, Hive::CurrentUser);
                }
            }
        }
        let scratch = format!(r"Software\UDM-Test-U2-{}", std::process::id());
        let key = format!(r"{scratch}\NativeMessagingHosts\pw.cino.udm.test");
        let v64 = VIEW_FLAGS[0];
        let v32 = VIEW_FLAGS[1];
        let _cleanup = Cleanup(key.clone());
        let _ = delete_key_tree(&key, v64, Hive::CurrentUser);
        let _ = delete_key_tree(&key, v32, Hive::CurrentUser);
        // Write via the 32-bit view; the SAME value reads back
        // through both views (one shared key, not two hives).
        set_key_default_value(&key, "path-shared", v32, Hive::CurrentUser).unwrap();
        assert_eq!(
            read_key_default_value(&key, v32, Hive::CurrentUser).unwrap(),
            "path-shared"
        );
        assert_eq!(
            read_key_default_value(&key, v64, Hive::CurrentUser).unwrap(),
            "path-shared"
        );
        // Delete via the 64-bit view; gone through both.
        delete_key_tree(&key, v64, Hive::CurrentUser).unwrap();
        assert!(read_key_default_value(&key, v64, Hive::CurrentUser).is_err());
        assert!(read_key_default_value(&key, v32, Hive::CurrentUser).is_err());
        // Deleting an absent key is success.
        delete_key_tree(&key, v32, Hive::CurrentUser).unwrap();
    }

    #[test]
    fn scope_maps_to_its_hive() {
        assert_eq!(InstallScope::Machine.hive(), Hive::LocalMachine);
        assert_eq!(InstallScope::User.hive(), Hive::CurrentUser);
        assert_eq!(InstallScope::Portable.hive(), Hive::CurrentUser);
    }

    #[test]
    fn elevation_ids_are_single_safe_tokens() {
        assert!(valid_extension_id("hemfeeakmjofmpkbjfpdimmabgjohncm"));
        assert!(valid_extension_id("udm-integration@cino.pw"));
        for bad in ["", "x y", "x\ty", "x\ny", "x\"y", "x\\y", "x/y", "x&y"] {
            assert!(!valid_extension_id(bad), "{bad:?}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn unelevated_machine_set_and_delete_refuse_before_registry_open() {
        if crate::elevation::is_elevated() {
            return;
        }
        let key = format!(r"Software\UDM-scope-refusal-{}", std::process::id());
        for view in platform::VIEW_FLAGS {
            let set =
                platform::set_key_default_value(&key, "never-written", view, Hive::LocalMachine)
                    .unwrap_err();
            assert_eq!(set.kind(), std::io::ErrorKind::PermissionDenied);
            assert!(set.to_string().contains("refused before registry write"));
            let delete = platform::delete_key_tree(&key, view, Hive::LocalMachine).unwrap_err();
            assert_eq!(delete.kind(), std::io::ErrorKind::PermissionDenied);
        }
    }

    #[test]
    fn register_all_plan_binds_every_caller_to_the_machine_hive() {
        let plan = plan_registrations(
            &["chromium:abc".to_string(), "gecko:e@x".to_string()],
            InstallScope::Machine,
        );
        assert_eq!(plan.len(), 2);
        assert!(plan.iter().all(|p| p.hive == Hive::LocalMachine));
        assert_eq!(plan[0].family, "chromium");
        assert_eq!(plan[0].ext_id, "abc");
        assert_eq!(plan[1].family, "gecko");
        assert_eq!(plan[1].ext_id, "e@x");
    }

    #[test]
    fn register_all_plan_binds_every_caller_to_the_user_hive() {
        let plan = plan_registrations(&["chromium:abc".to_string()], InstallScope::User);
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].hive, Hive::CurrentUser);
    }

    #[test]
    fn register_all_plan_with_zero_callers_is_empty() {
        assert!(plan_registrations(&[], InstallScope::Machine).is_empty());
        assert!(plan_registrations(&[], InstallScope::User).is_empty());
    }

    #[test]
    fn register_all_plan_canonicalizes_dedups_and_skips_junk() {
        let plan = plan_registrations(
            &[
                "chrome:abc".to_string(),
                "chromium:abc".to_string(),
                "installer:udm-host".to_string(),
                "chromium:".to_string(),
                "no-separator".to_string(),
            ],
            InstallScope::User,
        );
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].family, "chromium");
        assert_eq!(plan[0].ext_id, "abc");
    }

    #[test]
    fn legacy_keys_mirror_the_family_roots_with_the_handoff_leaf() {
        let spec = family_describe("chromium", "abc123").unwrap();
        assert_eq!(
            legacy_registry_keys(&spec),
            [
                r"Software\Google\Chrome\NativeMessagingHosts\pw.cino.udm.handoff.chrome",
                r"Software\Microsoft\Edge\NativeMessagingHosts\pw.cino.udm.handoff.chrome",
                r"Software\Vivaldi\NativeMessagingHosts\pw.cino.udm.handoff.chrome",
                r"Software\Opera Software\NativeMessagingHosts\pw.cino.udm.handoff.chrome",
            ]
        );
        let spec = family_describe("gecko", "e@x").unwrap();
        assert_eq!(
            legacy_registry_keys(&spec),
            [r"Software\Mozilla\NativeMessagingHosts\pw.cino.udm.handoff.firefox"]
        );
    }
}
