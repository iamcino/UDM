//! The capture decision engine (0.7.0, design D5). Pure: no I/O, no
//! clock, deterministic. Called only from `integration_wire::dispatch`
//! for `offer`. The extension runs the same rules as a prefilter
//! (`extension/capture_rules.js`); both implementations are checked
//! against `crates/core/tests/data/capture_rules_vectors.json` (A15).
//!
//! Order of evaluation, first match wins (D5.2):
//!
//! | # | Rule | Verdict |
//! |---|---|---|
//! | 1 | capture off | leave `off` |
//! | 2 | scheme not http/https | leave `scheme` |
//! | 3 | host in the exclude list (`host`, `*.host`) | leave `excluded-host` |
//! | 4 | URL contains an exclude substring | leave `excluded-url` |
//! | 4b | file name ends with an excluded suffix (legacy `.ext` rule) | leave `excluded-type` |
//! | 5 | include-only list set and host not in it | leave `not-included` |
//! | 6 | body truncated / method not replayable | leave `not-replayable` |
//! | 7 | `content_length` known and below the minimum | leave `too-small` |
//! | 8 | attachment filename, listed suffix, or listed MIME | take `type` |
//! | 9 | the browser itself decided it is a download, and "capture every browser download" is on | take `browser-download` |
//! | 10 | otherwise | leave `not-a-download` |
//!
//! Rule 4b is additive to D5.2: it carries the extension's legacy
//! `.ext` exclusions (D5.4) without changing their meaning.

use serde::{Deserialize, Serialize};

/// File name, in `<data>/integration/`, of the switches the native host
/// needs while the app is not running (`browser_may_start_udm`).
pub const HOST_SETTINGS_FILE: &str = "capture-host.json";

/// Write the host-visible switches (app start; D2.2). Best effort.
pub fn write_host_settings(
    integration_dir: &std::path::Path,
    rules: &CaptureRules,
) -> std::io::Result<()> {
    std::fs::create_dir_all(integration_dir)?;
    let path = integration_dir.join(HOST_SETTINGS_FILE);
    let tmp = path.with_extension("json.tmp");
    let body = serde_json::json!({"browser_may_start_udm": rules.browser_may_start_udm});
    std::fs::write(&tmp, serde_json::to_vec(&body)?)?;
    std::fs::rename(&tmp, &path)
}

/// The persisted capture rule set (`Settings::capture`). Field names are
/// the D5.3 snapshot names the extension receives in `hello`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CaptureRules {
    /// Snapshot revision; bumped on every change so clients can tell a
    /// stale prefilter.
    pub rev: u64,
    /// Capture on/off (rule 1).
    pub enabled: bool,
    /// Ask before capturing: a take is presented as the confirmation
    /// dialog (default, the 0.6.x behavior); off, the GUI auto-commits
    /// the decision the dialog would have started with. Presentation
    /// only - the extension never sees this bit.
    pub ask: bool,
    /// Excluded hosts: `host` matches exactly, `*.host` matches the host
    /// and every subdomain.
    pub exclude_hosts: Vec<String>,
    /// Excluded URL substrings (case-insensitive).
    pub exclude_urls: Vec<String>,
    /// Excluded file-name suffixes, without the dot (legacy `.ext`).
    pub exclude_types: Vec<String>,
    /// Include-only hosts; empty means every host.
    pub include_hosts: Vec<String>,
    /// Minimum size in bytes when the size is known; 0 = no minimum.
    pub min_size: u64,
    /// File-name suffixes that are downloads, without the dot.
    pub types: Vec<String>,
    /// MIME types that are downloads; `type/*` matches a whole family.
    pub mimes: Vec<String>,
    /// Take anything the browser itself started as a download (rule 9).
    /// On by default: 0.6.x captured every browser download, so this
    /// keeps the old reach while the type rules add the new decisions.
    pub all_browser_downloads: bool,
    /// Send cookies and sign-in headers with an offer (owner Q1: on).
    pub send_context: bool,
    /// The native host may start UDM minimized (owner Q4: on).
    pub browser_may_start_udm: bool,
    /// Serve the loopback WebSocket endpoint (D1).
    pub ws_enabled: bool,
    /// The user edited the rule lists in Settings. Legacy extension
    /// exclusions are merged only while this is false (D5.4).
    pub user_edited: bool,
}

/// UDM's own default download suffixes (archives, installers, disk
/// images, audio/video containers, office/PDF).
pub const DEFAULT_TYPES: &[&str] = &[
    "zip",
    "7z",
    "rar",
    "tar",
    "gz",
    "tgz",
    "bz2",
    "xz",
    "zst",
    "iso",
    "img",
    "dmg",
    "exe",
    "msi",
    "msix",
    "msixbundle",
    "appx",
    "apk",
    "deb",
    "rpm",
    "pkg",
    "bin",
    "mp4",
    "mkv",
    "avi",
    "mov",
    "webm",
    "m4v",
    "mp3",
    "flac",
    "wav",
    "m4a",
    "ogg",
    "opus",
    "pdf",
    "doc",
    "docx",
    "xls",
    "xlsx",
    "ppt",
    "pptx",
    "odt",
    "ods",
    "odp",
    "epub",
];

/// UDM's own default download MIME types.
pub const DEFAULT_MIMES: &[&str] = &[
    "application/zip",
    "application/x-zip-compressed",
    "application/x-7z-compressed",
    "application/vnd.rar",
    "application/x-rar-compressed",
    "application/x-tar",
    "application/gzip",
    "application/x-gzip",
    "application/x-bzip2",
    "application/x-xz",
    "application/zstd",
    "application/x-iso9660-image",
    "application/x-apple-diskimage",
    "application/x-msdownload",
    "application/x-msi",
    "application/vnd.microsoft.portable-executable",
    "application/vnd.android.package-archive",
    "application/vnd.debian.binary-package",
    "application/x-rpm",
    "application/octet-stream",
    "binary/octet-stream",
    "application/pdf",
    "application/epub+zip",
    "video/*",
    "audio/*",
];

impl Default for CaptureRules {
    fn default() -> Self {
        CaptureRules {
            rev: 1,
            enabled: true,
            ask: true,
            exclude_hosts: Vec::new(),
            exclude_urls: Vec::new(),
            exclude_types: Vec::new(),
            include_hosts: Vec::new(),
            min_size: 0,
            types: DEFAULT_TYPES.iter().map(|s| s.to_string()).collect(),
            mimes: DEFAULT_MIMES.iter().map(|s| s.to_string()).collect(),
            all_browser_downloads: true,
            send_context: true,
            browser_may_start_udm: true,
            ws_enabled: true,
            user_edited: false,
        }
    }
}

/// What the rules need to know about one offer. Built by the wire layer;
/// the JS prefilter builds the same view from its own data.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OfferView {
    /// The URL UDM would fetch (final URL when known).
    pub url: String,
    pub method: String,
    pub body_truncated: bool,
    /// True only when a POST body is present, decodable and within the
    /// 256 KiB replay cap (A21). Built by the wire layer or JS mirror.
    pub body_replayable: bool,
    pub content_length: Option<u64>,
    pub content_type: Option<String>,
    pub disposition_filename: Option<String>,
    /// Best known file name (hint, attachment name, or URL path tail).
    pub filename: Option<String>,
    /// `download` when the browser itself decided this is a download.
    pub trigger: Option<String>,
}

/// One decision.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Verdict {
    pub take: bool,
    /// Rule id (stable): the reason code of the deciding rule.
    pub rule: String,
    pub reason: String,
}

impl Verdict {
    fn take(reason: &str) -> Verdict {
        Verdict {
            take: true,
            rule: reason.to_string(),
            reason: reason.to_string(),
        }
    }

    fn leave(reason: &str) -> Verdict {
        Verdict {
            take: false,
            rule: reason.to_string(),
            reason: reason.to_string(),
        }
    }
}

/// Split `scheme://authority/path...` without a URL crate: scheme
/// (lower-case), host (lower-case, no port/userinfo), path (no query).
fn split_url(url: &str) -> Option<(String, String, String)> {
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    let tail = &rest[end..];
    let authority = authority.rsplit('@').next().unwrap_or("");
    let host = if let Some(stripped) = authority.strip_prefix('[') {
        stripped.split(']').next().unwrap_or("").to_string()
    } else {
        authority.split(':').next().unwrap_or("").to_string()
    };
    let path_end = tail.find(['?', '#']).unwrap_or(tail.len());
    Some((
        scheme,
        host.to_ascii_lowercase(),
        tail[..path_end].to_string(),
    ))
}

fn norm(s: &str) -> String {
    s.trim().to_ascii_lowercase()
}

/// `host` matches exactly; `*.host` matches the host and its subdomains.
pub fn host_matches(host: &str, rule: &str) -> bool {
    let rule = norm(rule);
    if rule.is_empty() {
        return false;
    }
    if let Some(base) = rule.strip_prefix("*.") {
        host == base || host.ends_with(&format!(".{base}"))
    } else {
        host == rule
    }
}

/// The lower-case suffix after the last dot of the last path segment.
fn suffix_of(name: &str) -> Option<String> {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let (_, ext) = base.rsplit_once('.')?;
    if ext.is_empty() {
        return None;
    }
    Some(ext.to_ascii_lowercase())
}

fn mime_matches(content_type: &str, rule: &str) -> bool {
    let mime = norm(content_type.split(';').next().unwrap_or(""));
    let rule = norm(rule);
    if mime.is_empty() || rule.is_empty() {
        return false;
    }
    match rule.strip_suffix("/*") {
        Some(family) => mime.split('/').next() == Some(family),
        None => mime == rule,
    }
}

fn list_has_suffix(list: &[String], suffix: &str) -> bool {
    list.iter()
        .any(|t| norm(t).trim_start_matches('.') == suffix)
}

/// What UDM does with a take (presentation, not ownership): the dialog
/// asks, or the head is committed with the dialog-default decision.
/// A leave is always `Ignore`. The wire reply stays take/leave; only the
/// GUI reads this.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureAction {
    Ignore,
    Ask,
    AutoCommit,
}

pub fn capture_action(verdict: &Verdict, rules: &CaptureRules) -> CaptureAction {
    if !verdict.take {
        return CaptureAction::Ignore;
    }
    if rules.ask {
        CaptureAction::Ask
    } else {
        CaptureAction::AutoCommit
    }
}

/// Decide one offer (D5.2). First match wins.
pub fn decide(offer: &OfferView, rules: &CaptureRules) -> Verdict {
    if !rules.enabled {
        return Verdict::leave("off");
    }
    let (scheme, host, path) = match split_url(offer.url.trim()) {
        Some(parts) => parts,
        None => return Verdict::leave("scheme"),
    };
    if scheme != "http" && scheme != "https" {
        return Verdict::leave("scheme");
    }
    if rules.exclude_hosts.iter().any(|r| host_matches(&host, r)) {
        return Verdict::leave("excluded-host");
    }
    let url_lower = offer.url.to_ascii_lowercase();
    if rules
        .exclude_urls
        .iter()
        .map(|r| norm(r))
        .any(|r| !r.is_empty() && url_lower.contains(&r))
    {
        return Verdict::leave("excluded-url");
    }
    let filename = offer
        .filename
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or(offer
            .disposition_filename
            .as_deref()
            .filter(|s| !s.trim().is_empty()))
        .map(str::to_string)
        .unwrap_or(path);
    let suffix = suffix_of(&filename);
    let name_lower = filename.to_ascii_lowercase();
    if rules.exclude_types.iter().map(|t| norm(t)).any(|t| {
        let t = t.trim_start_matches('.');
        !t.is_empty() && name_lower.ends_with(&format!(".{t}"))
    }) {
        return Verdict::leave("excluded-type");
    }
    if !rules.include_hosts.is_empty()
        && !rules.include_hosts.iter().any(|r| host_matches(&host, r))
    {
        return Verdict::leave("not-included");
    }
    // Unknown is not GET: an empty method means the extension never
    // observed the request (no host permission); taking it would replay
    // a form POST as GET. Leave it to the browser.
    if offer.method.trim().is_empty() {
        return Verdict::leave("method-unknown");
    }
    let method = offer.method.trim().to_ascii_uppercase();
    if offer.body_truncated || (method != "GET" && !(method == "POST" && offer.body_replayable)) {
        return Verdict::leave("not-replayable");
    }
    // The user pressed the download button for this media, so what it is
    // and how big its playlist is no longer matter.
    if offer.trigger.as_deref() == Some("media") {
        return Verdict::take("media");
    }
    if let Some(len) = offer.content_length {
        if rules.min_size > 0 && len < rules.min_size {
            return Verdict::leave("too-small");
        }
    }
    let attachment = offer
        .disposition_filename
        .as_deref()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    let typed = suffix
        .as_deref()
        .map(|s| list_has_suffix(&rules.types, s))
        .unwrap_or(false);
    let mimed = offer
        .content_type
        .as_deref()
        .map(|ct| rules.mimes.iter().any(|r| mime_matches(ct, r)))
        .unwrap_or(false);
    if attachment || typed || mimed {
        return Verdict::take("type");
    }
    if offer.trigger.as_deref() == Some("download") && rules.all_browser_downloads {
        return Verdict::take("browser-download");
    }
    Verdict::leave("not-a-download")
}

/// D5.4: merge the extension's legacy `storage.local` exclusions into the
/// rule set, once, while the user has never edited the rules in UDM.
/// Same syntax as 0.6.x `isEligible`: `*.host` and `host` are host rules,
/// `.ext` a file-name suffix, anything else a URL substring. Merging is a
/// set union, so a repeated `hello` never duplicates (A17). Returns true
/// when the rule set changed (and `rev` was bumped).
pub fn merge_legacy_exclusions(rules: &mut CaptureRules, legacy: &[String]) -> bool {
    if rules.user_edited {
        return false;
    }
    let mut changed = false;
    let mut push = |list: &mut Vec<String>, value: String| {
        if !list.iter().any(|v| norm(v) == value) {
            list.push(value);
            changed = true;
        }
    };
    for raw in legacy.iter().take(256) {
        let rule = norm(raw);
        if rule.is_empty() || rule.len() > 512 {
            continue;
        }
        if rule.starts_with("*.") {
            push(&mut rules.exclude_hosts, rule);
        } else if let Some(ext) = rule.strip_prefix('.') {
            if !ext.is_empty() {
                push(&mut rules.exclude_types, ext.to_string());
            }
        } else {
            // 0.6.x matched a plain rule as the exact host OR a URL
            // substring; the substring test alone covers both.
            push(&mut rules.exclude_urls, rule);
        }
    }
    if changed {
        rules.rev = rules.rev.saturating_add(1);
    }
    changed
}
