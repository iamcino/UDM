//! Launch classification and invocation-identity validation for
//! `UDM-host` (extension P1, blockers B1 and B2).
//!
//! B1: the process must route by invocation shape. Documented browser
//! native-messaging launches go to the bridge; the registry CLI keeps
//! its explicit subcommand surface; argument shapes that match neither
//! are rejected cleanly (usage on stderr, exit status 2, stdout
//! untouched — stdout is reserved for framed bridge replies).
//!
//! Documented launch shapes (Chrome and Firefox native-messaging
//! protocols, as recorded in the extension groundwork at bcdb55f):
//!
//! * Chromium family (Chrome, Edge, Chromium): the extension origin
//!   `chrome-extension://<extension-id>/` as the first argument,
//!   optionally followed by `--parent-window=<handle>` on Windows.
//! * Firefox: the application-manifest path (a `.json` file) as the
//!   first argument and the add-on ID as the second.
//! * No arguments: a bare launch (developer harness / manual stdio
//!   testing). The bridge runs with the legacy sidecar caller.
//!
//! B2: a browser launch carries its claimed identity in its arguments.
//! The bridge validates that claim against the registered allowed
//! identity for that browser — the generated host manifest at
//! `<data>/integration/host-manifest-<browser>.json`, whose
//! `allowed_origins` / `allowed_extensions` are exactly what
//! registration recorded — and only then pairs with the coordinator
//! under the caller string `"<browser>:<extension-id>"`. The single
//! shared `udm-host.caller` sidecar is never consulted for a browser
//! launch, so registering one browser can no longer relabel another
//! browser's traffic (the single-sidecar conflict).

use serde_json::Value;

/// A browser native-messaging launch, parsed from the process
/// arguments. The identity is a *claim* until [`registered_caller`]
/// validates it against the registered allowed identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserInvocation {
    /// `"chrome"` for the Chromium family (Chrome, Edge, Chromium —
    /// same launch shape, same host manifest), `"firefox"` for Firefox.
    pub browser: &'static str,
    /// The extension / add-on ID the browser claims launched this host.
    pub extension_id: String,
}

/// What a process invocation means, decided from its argument shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Launch {
    /// Run the stdio bridge. `Some` carries the parsed browser
    /// invocation whose identity must be validated before use; `None`
    /// is a bare launch, which keeps the legacy sidecar caller.
    Bridge(Option<BrowserInvocation>),
    /// A registry CLI invocation (`--register` / `--unregister`). The
    /// arguments go to `reg::run`, which validates their exact shape.
    Maintenance,
    /// Matches no documented shape: reject cleanly.
    Reject,
}

/// Classify a process invocation by its argument shape. Pure: no I/O,
/// no environment access.
pub fn classify(args: &[String]) -> Launch {
    let Some(first) = args.first() else {
        return Launch::Bridge(None);
    };
    if matches!(
        first.as_str(),
        "--register"
            | "--unregister"
            | "--unregister-local"
            | "--register-all"
            | "--machine-register"
            | "--machine-unregister"
    ) {
        return Launch::Maintenance;
    }
    if let Some(id) = parse_chrome_origin(first) {
        // Documented Chromium-family shape: the origin, optionally
        // followed by exactly one --parent-window=<handle> on Windows.
        let rest = &args[1..];
        if rest.is_empty() || (rest.len() == 1 && is_parent_window(&rest[0])) {
            return Launch::Bridge(Some(BrowserInvocation {
                browser: "chrome",
                extension_id: id,
            }));
        }
        return Launch::Reject;
    }
    if args.len() == 2 && is_manifest_path(first) {
        // Documented Firefox shape: application-manifest path + add-on ID.
        if let Some(id) = parse_addon_id(&args[1]) {
            return Launch::Bridge(Some(BrowserInvocation {
                browser: "firefox",
                extension_id: id,
            }));
        }
        return Launch::Reject;
    }
    Launch::Reject
}

/// Parse a Chromium-family origin argument,
/// `chrome-extension://<extension-id>/`. Returns the claimed extension
/// ID, or `None` when the argument is not a well-formed origin (in
/// which case it is not a Chrome launch at all).
fn parse_chrome_origin(arg: &str) -> Option<String> {
    let rest = arg.strip_prefix("chrome-extension://")?;
    let id = rest.strip_suffix('/')?;
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return None;
    }
    Some(id.to_string())
}

/// True for Chrome's Windows companion argument,
/// `--parent-window=<handle>` with a numeric handle.
fn is_parent_window(arg: &str) -> bool {
    match arg.strip_prefix("--parent-window=") {
        Some(handle) => !handle.is_empty() && handle.chars().all(|c| c.is_ascii_digit()),
        None => false,
    }
}

/// True when the argument looks like the path of a native-messaging
/// application manifest (the Firefox launch's first argument): a path
/// ending in `.json`.
fn is_manifest_path(arg: &str) -> bool {
    arg.len() > 5 && arg.to_lowercase().ends_with(".json")
}

/// Validate a Firefox add-on ID claim (the launch's second argument):
/// non-empty, no whitespace or path separators. Add-on IDs are email-
/// shaped (`udm-integration@cino.pw`) or GUID-shaped (`{...}`).
fn parse_addon_id(arg: &str) -> Option<String> {
    if arg.is_empty()
        || !arg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "@._-{}".contains(c))
    {
        return None;
    }
    Some(arg.to_string())
}

/// Validate a parsed invocation against the registered allowed identity
/// for its browser, recorded in the generated host manifest under
/// `<data_root>/integration/`. Returns the coordinator caller string
/// (`"<browser>:<extension-id>"`) on an exact match, `None` when the
/// browser was never registered here, the manifest is unreadable, or
/// the claimed identity is not the registered one. Never consults the
/// `udm-host.caller` sidecar: a browser launch stands or falls by its
/// own browser's registration.
pub fn registered_caller(data_root: &std::path::Path, inv: &BrowserInvocation) -> Option<String> {
    // Manifest resolution mirrors the GUI repair path: the canonical
    // family file first, the legacy brand file second, and the first
    // existing file is authoritative. Registration writes the family
    // file (`host-manifest-chromium.json` / `host-manifest-gecko.json`,
    // caller `<family>:<id>`) while a launch still claims the brand
    // token (`chrome` / `firefox`) - reading only the brand file missed
    // every fresh family registration. The returned caller carries the
    // token of the file that resolved: the canonical family token for
    // a family resolution (and for Chromium also for the legacy file,
    // whose registered caller the family rename superseded), the brand
    // token for a legacy Firefox resolution.
    let candidates: &[(&str, &str)] = match inv.browser {
        "chrome" => &[("chromium", "chromium"), ("chrome", "chromium")],
        "firefox" => &[("gecko", "gecko"), ("firefox", "firefox")],
        _ => &[(inv.browser, inv.browser)],
    };
    let dir = usagi::integration::data_dir_for_root(data_root);
    let key = if inv.browser == "chrome" {
        "allowed_origins"
    } else {
        "allowed_extensions"
    };
    let claimed = if inv.browser == "chrome" {
        format!("chrome-extension://{}/", inv.extension_id)
    } else {
        inv.extension_id.clone()
    };
    let check = |manifest_path: &std::path::Path, caller_token: &str| -> Option<String> {
        let text = std::fs::read_to_string(manifest_path).ok()?;
        let manifest: Value = serde_json::from_str(&text).ok()?;
        let allowed = manifest[key].as_array()?;
        if allowed.iter().any(|a| a.as_str() == Some(claimed.as_str())) {
            Some(format!("{}:{}", caller_token, inv.extension_id))
        } else {
            None
        }
    };
    // Per-user data-dir manifests first (user/portable scope, and the
    // legacy identity copy a pre-REGHEAL machine registration left,
    // which boot re-assert keeps in sync).
    if let Some((manifest_path, caller_token)) = candidates
        .iter()
        .map(|(file, caller)| (dir.join(format!("host-manifest-{file}.json")), *caller))
        .find(|(p, _)| p.exists())
    {
        if let Some(caller) = check(&manifest_path, caller_token) {
            return Some(caller);
        }
    }
    // REGHEAL Fix 1: machine scope keeps its one manifest in the
    // install directory, beside this executable - the file the HKLM
    // keys point to. A store caller the stale per-user copy refused
    // still validates against the scope-correct file.
    let exe = std::env::current_exe().ok()?;
    let install_manifest = exe
        .parent()?
        .join(usagi::integration::DATA_DIR_NAME)
        .join(format!("host-manifest-{}.json", candidates[0].0));
    check(&install_manifest, candidates[0].1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args_of(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn bare_launch_is_bridge_without_invocation() {
        assert_eq!(classify(&[]), Launch::Bridge(None));
    }

    #[test]
    fn maintenance_surface_routes_to_the_registry_cli() {
        for command in [
            "--register-all",
            "--unregister-local",
            "--machine-register",
            "--machine-unregister",
        ] {
            assert_eq!(classify(&args_of(&[command])), Launch::Maintenance);
        }
        assert_eq!(
            classify(&args_of(&["--register", "chrome", "abc"])),
            Launch::Maintenance
        );
        assert_eq!(
            classify(&args_of(&["--unregister", "firefox"])),
            Launch::Maintenance
        );
        // Malformed maintenance shapes still route to the CLI, which
        // owns their exact validation and usage text.
        assert_eq!(classify(&args_of(&["--register"])), Launch::Maintenance);
    }

    #[test]
    fn chrome_launch_shapes_are_bridge_invocations() {
        let plain = classify(&args_of(&["chrome-extension://abc123/"]));
        assert_eq!(
            plain,
            Launch::Bridge(Some(BrowserInvocation {
                browser: "chrome",
                extension_id: "abc123".to_string(),
            }))
        );
        // The documented Windows shape carries --parent-window.
        let with_window = classify(&args_of(&[
            "chrome-extension://abc123/",
            "--parent-window=123456",
        ]));
        assert_eq!(with_window, plain);
    }

    #[test]
    fn firefox_launch_shape_is_a_bridge_invocation() {
        let launch = classify(&args_of(&[
            r"C:\Users\x\AppData\Local\udm\integration\host-manifest-firefox.json",
            "udm-integration@cino.pw",
        ]));
        assert_eq!(
            launch,
            Launch::Bridge(Some(BrowserInvocation {
                browser: "firefox",
                extension_id: "udm-integration@cino.pw".to_string(),
            }))
        );
    }

    #[test]
    fn undocumented_shapes_are_rejected() {
        for shape in [
            vec!["--frobnicate"],
            vec!["hello"],
            vec!["--parent-window=123"], // companion arg without an origin
            vec!["chrome-extension://abc123/", "--bogus"],
            vec!["chrome-extension://abc123/", "--parent-window="],
            vec!["chrome-extension://abc123/", "--parent-window=12x"],
            vec!["chrome-extension://abc123/", "extra", "args"],
            vec!["chrome-extension://"],                // no id, no slash
            vec!["chrome-extension:///"],               // empty id
            vec!["chrome-extension://a b/"],            // whitespace in id
            vec!["chrome-extension://a/b/"],            // path segment in id
            vec![r"C:\udm\host-manifest-firefox.json"], // firefox path without id
            vec![
                r"C:\udm\host-manifest-firefox.json",
                "udm-integration@cino.pw",
                "x",
            ],
            vec![r"C:\udm\host-manifest-firefox.json", "bad id"],
            vec!["not-a-manifest.txt", "udm-integration@cino.pw"],
        ] {
            assert_eq!(
                classify(&args_of(&shape)),
                Launch::Reject,
                "shape {shape:?} must be rejected"
            );
        }
    }

    fn write_manifest(root: &std::path::Path, browser: &str, ext_id: &str) {
        // Build the manifest exactly the way registration does, so the
        // validation reads the real registered format.
        let spec = crate::reg::describe(browser, ext_id).unwrap();
        let manifest = crate::reg::manifest_json(&spec, ext_id, r"C:\udm\udm-host.exe");
        let dir = root.join("integration");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(format!("host-manifest-{browser}.json")),
            serde_json::to_string_pretty(&manifest).unwrap(),
        )
        .unwrap();
    }

    fn inv(browser: &'static str, id: &str) -> BrowserInvocation {
        BrowserInvocation {
            browser,
            extension_id: id.to_string(),
        }
    }

    #[test]
    fn registered_identity_validates_per_browser() {
        let dir = tempfile::tempdir().unwrap();
        write_manifest(dir.path(), "chrome", "abc123");
        write_manifest(dir.path(), "firefox", "udm-integration@cino.pw");
        assert_eq!(
            registered_caller(dir.path(), &inv("chrome", "abc123")),
            Some("chromium:abc123".to_string())
        );
        assert_eq!(
            registered_caller(dir.path(), &inv("firefox", "udm-integration@cino.pw")),
            Some("firefox:udm-integration@cino.pw".to_string())
        );
    }

    #[test]
    fn identity_isolation_between_browsers() {
        // The single-sidecar defect: registering Firefox after Chrome
        // made Chrome traffic pair as Firefox. With validated launch
        // identity, each browser's claim is checked only against its
        // own browser's registration.
        let dir = tempfile::tempdir().unwrap();
        write_manifest(dir.path(), "chrome", "abc123");
        write_manifest(dir.path(), "firefox", "udm-integration@cino.pw");
        // Chrome launch claiming the Firefox ID: not a Chrome identity.
        assert_eq!(
            registered_caller(dir.path(), &inv("chrome", "udm-integration@cino.pw")),
            None
        );
        // Firefox launch claiming the Chrome ID: not a Firefox identity.
        assert_eq!(
            registered_caller(dir.path(), &inv("firefox", "abc123")),
            None
        );
        // Unregistered ID for a registered browser: refused.
        assert_eq!(
            registered_caller(dir.path(), &inv("chrome", "zzz999")),
            None
        );
    }

    #[test]
    fn unregistered_browser_or_broken_manifest_validates_to_none() {
        let dir = tempfile::tempdir().unwrap();
        // Nothing registered at all.
        assert_eq!(
            registered_caller(dir.path(), &inv("chrome", "abc123")),
            None
        );
        // A manifest that is not JSON.
        let integration = dir.path().join("integration");
        std::fs::create_dir_all(&integration).unwrap();
        std::fs::write(integration.join("host-manifest-chrome.json"), "{oops").unwrap();
        assert_eq!(
            registered_caller(dir.path(), &inv("chrome", "abc123")),
            None
        );
    }

    fn write_family_manifest(root: &std::path::Path, token: &str, ext_id: &str) {
        // Build the manifest exactly the way the family register path
        // does (reg.rs register()): family_describe + manifest_json_family,
        // filed under the canonical family name.
        let spec = crate::reg::family_describe(token, ext_id).unwrap();
        let manifest = crate::reg::manifest_json_family(&spec, ext_id, r"C:\udm\udm-host.exe");
        let dir = root.join("integration");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(format!("host-manifest-{}.json", spec.family)),
            serde_json::to_string_pretty(&manifest).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn family_manifest_resolves_chromium_launch_identity() {
        // A fresh family registration writes only the family file; a
        // chrome-brand launch must still resolve, under the canonical
        // family caller token.
        let dir = tempfile::tempdir().unwrap();
        write_family_manifest(dir.path(), "chromium", "abc123");
        assert_eq!(
            registered_caller(dir.path(), &inv("chrome", "abc123")),
            Some("chromium:abc123".to_string())
        );
        // An unregistered ID against the family file: refused.
        assert_eq!(
            registered_caller(dir.path(), &inv("chrome", "zzz999")),
            None
        );
    }

    #[test]
    fn family_manifest_wins_over_legacy_brand_file() {
        // Both files present (a 0.5.x brand registration beside the
        // family one): the family file is authoritative.
        let dir = tempfile::tempdir().unwrap();
        write_manifest(dir.path(), "chrome", "legacy1");
        write_family_manifest(dir.path(), "chromium", "abc123");
        assert_eq!(
            registered_caller(dir.path(), &inv("chrome", "abc123")),
            Some("chromium:abc123".to_string())
        );
        assert_eq!(
            registered_caller(dir.path(), &inv("chrome", "legacy1")),
            None
        );
    }

    #[test]
    fn family_manifest_resolves_gecko_launch_identity() {
        // The gecko side of the same split: a fresh family registration
        // writes only host-manifest-gecko.json; a firefox-brand launch
        // must still resolve, under the canonical family caller token.
        let dir = tempfile::tempdir().unwrap();
        write_family_manifest(dir.path(), "gecko", "udm-integration@cino.pw");
        assert_eq!(
            registered_caller(dir.path(), &inv("firefox", "udm-integration@cino.pw")),
            Some("gecko:udm-integration@cino.pw".to_string())
        );
        // An unregistered ID against the family file: refused.
        assert_eq!(
            registered_caller(dir.path(), &inv("firefox", "other@cino.pw")),
            None
        );
    }

    #[test]
    fn store_ids_launch_beside_the_registered_sideload_id() {
        // A family manifest written for the sideload id lists the
        // published store origins too: launches claiming the sideload
        // id OR either store id validate, an unrelated id does not.
        let dir = tempfile::tempdir().unwrap();
        write_family_manifest(dir.path(), "chromium", "abcdefghijklmnopabcdefghijklmnop");
        assert_eq!(
            registered_caller(
                dir.path(),
                &inv("chrome", "abcdefghijklmnopabcdefghijklmnop")
            ),
            Some("chromium:abcdefghijklmnopabcdefghijklmnop".to_string())
        );
        for store_id in usagi::integration::CHROMIUM_STORE_EXTENSION_IDS {
            assert_eq!(
                registered_caller(dir.path(), &inv("chrome", store_id)),
                Some(format!("chromium:{store_id}"))
            );
        }
        assert_eq!(
            registered_caller(dir.path(), &inv("chrome", "zzz999")),
            None
        );
    }

    #[test]
    fn gecko_family_manifest_wins_over_legacy_brand_file() {
        // Both files present: the family file is authoritative, and a
        // legacy-only resolution keeps the brand caller token.
        let dir = tempfile::tempdir().unwrap();
        write_manifest(dir.path(), "firefox", "legacy@cino.pw");
        assert_eq!(
            registered_caller(dir.path(), &inv("firefox", "legacy@cino.pw")),
            Some("firefox:legacy@cino.pw".to_string())
        );
        write_family_manifest(dir.path(), "gecko", "udm-integration@cino.pw");
        assert_eq!(
            registered_caller(dir.path(), &inv("firefox", "udm-integration@cino.pw")),
            Some("gecko:udm-integration@cino.pw".to_string())
        );
        assert_eq!(
            registered_caller(dir.path(), &inv("firefox", "legacy@cino.pw")),
            None
        );
    }
}
