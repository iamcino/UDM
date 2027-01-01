//! User settings. Everything is stored locally in the redb database; nothing is
//! ever sent anywhere.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::paths::{display, system_download_dir};
use crate::DEFAULT_USER_AGENT;

/// Which transport the engine should prefer for a task.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum TransportPref {
    /// Use HTTP/3 when the origin advertises it, otherwise HTTP/2 or 1.1.
    #[default]
    Auto,
    /// Try HTTP/3 first even without a cached `Alt-Svc` entry; fall back on error.
    PreferHttp3,
    /// Only HTTP/3. The task fails if the origin has no QUIC endpoint.
    Http3Only,
    /// Never use HTTP/3 (HTTP/2 and HTTP/1.1 only).
    NoHttp3,
}

impl TransportPref {
    pub fn as_str(&self) -> &'static str {
        match self {
            TransportPref::Auto => "auto",
            TransportPref::PreferHttp3 => "prefer-http3",
            TransportPref::Http3Only => "http3-only",
            TransportPref::NoHttp3 => "no-http3",
        }
    }

    pub fn parse(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" | "" => Ok(TransportPref::Auto),
            "prefer-http3" | "prefer-h3" | "h3" => Ok(TransportPref::PreferHttp3),
            "http3-only" | "h3-only" | "quic-only" => Ok(TransportPref::Http3Only),
            "no-http3" | "no-h3" | "http2" | "http1" => Ok(TransportPref::NoHttp3),
            other => Err(Error::Other(format!(
                "unknown transport preference `{other}`"
            ))),
        }
    }

    /// May this task use HTTP/3 at all?
    pub fn http3_allowed(&self) -> bool {
        !matches!(self, TransportPref::NoHttp3)
    }

    /// Should we dial QUIC before we have seen an `Alt-Svc` header?
    pub fn http3_eager(&self) -> bool {
        matches!(self, TransportPref::PreferHttp3 | TransportPref::Http3Only)
    }
}

/// What to do when the destination file already exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ConflictPolicy {
    /// `movie.mkv` -> `movie (1).mkv`
    #[default]
    UniqueSuffix,
    /// Replace the existing file.
    Overwrite,
    /// Refuse to start and report the conflict.
    Fail,
}

impl ConflictPolicy {
    pub fn as_str(&self) -> &'static str {
        match self {
            ConflictPolicy::UniqueSuffix => "unique-suffix",
            ConflictPolicy::Overwrite => "overwrite",
            ConflictPolicy::Fail => "fail",
        }
    }

    pub fn parse(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "unique-suffix" | "rename" | "unique" => Ok(ConflictPolicy::UniqueSuffix),
            "overwrite" | "replace" => Ok(ConflictPolicy::Overwrite),
            "fail" | "error" => Ok(ConflictPolicy::Fail),
            other => Err(Error::Other(format!("unknown conflict policy `{other}`"))),
        }
    }
}

/// None, when something finished or failed, or for each press as well.
pub const SOUND_CHOICES: [&str; 3] = ["off", "notices", "all"];

/// Theme families the desktop app knows, in picker order (the GUI's
/// `ThemeTiles` lists the same themes). Saved by name so a new
/// theme can be inserted anywhere without changing anyone's choice.
pub const THEME_NAMES: &[&str] = &[
    "cinder",
    "porcelain",
    "glass",
    "paper",
    "ink",
    "christmas",
    "tet",
    "classic",
];

/// What the extension shows for a theme it does not know: the plain theme in
/// the accent nearest to the colour of the material.
fn for_extension<'a>(theme_name: &'a str, accent: &'a str) -> (&'a str, &'a str) {
    match theme_name {
        "porcelain" => ("cinder", "blue"),
        // The extension has a glass look of its own.
        "glass" => ("liquid-glass", "blue"),
        "paper" => ("cinder", "orange"),
        "ink" => ("cinder", "purple"),
        "christmas" => ("cinder", "pink"),
        "tet" => ("cinder", "orange"),
        "classic" => ("cinder", "blue"),
        _ => (theme_name, accent),
    }
}

/// Appearance snapshot for the browser extension (wire v2 `hello`, field
/// `appearance`). Read by key from the serialized Settings so whatever theme
/// keys the app persists (`theme`, `theme_name`, `frosted`, and `accent`)
/// reach the extension from the one source of truth, never a copy.
pub fn appearance_snapshot(settings: &Settings) -> serde_json::Value {
    appearance_from_value(&serde_json::to_value(settings).unwrap_or(serde_json::Value::Null))
}

/// Pure half of [`appearance_snapshot`]: exactly {theme, theme_name, frosted,
/// accent}, and `material` when the theme is one. Extensions up to 0.11 do not
/// read that and take the nearest look they have.
pub fn appearance_from_value(v: &serde_json::Value) -> serde_json::Value {
    let theme = v
        .get("theme")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("dark");
    let theme_name = v
        .get("theme_name")
        .and_then(serde_json::Value::as_str)
        .unwrap_or(THEME_NAMES[0]);
    let frosted = v
        .get("frosted")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let accent = v
        .get("accent")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("blue");
    let material = THEME_NAMES[1..].contains(&theme_name).then_some(theme_name);
    let (theme_name, accent) = for_extension(theme_name, accent);
    let mut out = serde_json::json!({"theme": theme, "theme_name": theme_name, "frosted": frosted, "accent": accent});
    if let Some(material) = material {
        // The extension has no Classic yet; white with blue is the nearest.
        let material = if material == "classic" { "porcelain" } else { material };
        out["material"] = material.into();
    }
    out
}

/// A second total speed limit that replaces the usual one between two times
/// of the day, every day.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SpeedHours {
    pub on: bool,
    /// `HH:MM`, local time. `to` before `from` runs past midnight.
    pub from: String,
    pub to: String,
    /// 0 means no limit in these hours.
    pub bytes_per_sec: u64,
}

impl Default for SpeedHours {
    fn default() -> Self {
        SpeedHours {
            on: false,
            from: "08:00".into(),
            to: "18:00".into(),
            bytes_per_sec: 1024 * 1024,
        }
    }
}

impl SpeedHours {
    /// Whether the hours cover `now`.
    pub fn covers(&self, now: crate::engine::schedule::LocalTime) -> bool {
        let (Ok(from), Ok(to)) = (self.from.parse(), self.to.parse()) else {
            return false;
        };
        self.on
            && if from <= to {
                from <= now && now < to
            } else {
                now >= from || now < to
            }
    }
}

/// All tunables. Serialised as JSON into the `settings` table.
///
/// There is deliberately **no** field for analytics, telemetry, update
/// endpoints, device identifiers or "improve the product" opt-ins.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    // --- queue ---------------------------------------------------------------
    /// How many tasks may transfer at the same time.
    pub max_concurrent_tasks: u32,
    /// Connections (segments) per task.
    pub segments_per_task: u32,
    /// Never create a segment smaller than this (bytes).
    pub min_segment_bytes: u64,

    // --- destinations --------------------------------------------------------
    /// Empty means "the system Downloads folder".
    pub default_download_dir: String,
    /// G2: route new downloads into per-category subfolders of the download
    /// root. Off by default, and existing configs load with it off.
    pub auto_categorize: bool,
    /// G2: category rules (id, folder, suffixes). `None` means the built-in
    /// defaults from `category::default_categories()`.
    pub categories: Option<Vec<crate::category::CategoryRule>>,

    // --- transport -----------------------------------------------------------
    pub transport_pref: TransportPref,
    /// Enable the QUIC/HTTP3 stack at all.
    pub http3_enabled: bool,
    /// Direct IPv4 and IPv6 family paths for one transfer (Happy Eyeballs
    /// across both families). On by default from 0.14; a transfer uses it
    /// only when the address is not routed through a proxy, the file is
    /// bound to one representation, and both families answer the probe.
    /// Otherwise the ordinary single-path transfer runs unchanged.
    pub dual_stack_paths: bool,
    /// True once the person has set `dual_stack_paths` themselves (the CLI
    /// is the only switch). Absent from settings written before 0.14,
    /// whose stored `false` was the old factory default rather than a
    /// choice: loading those turns the paths on once and records the
    /// choice, so a later opt-out sticks.
    #[serde(default)]
    pub dual_stack_paths_chosen: bool,
    /// Remember `Alt-Svc: h3` advertisements and reuse them.
    pub learn_alt_svc: bool,
    /// Seconds a cached `Alt-Svc` entry stays usable at most.
    pub alt_svc_max_age_secs: u64,
    /// Use the OS proxy settings (WinHTTP/IE proxy) for HTTP/1.1+2 requests.
    pub use_system_proxy: bool,
    /// UDM's own proxy. While it is on, the system proxy is not used.
    /// Absent before 0.14, which loads it off.
    pub own_proxy: crate::sites::OwnProxy,
    /// Folder, connections and login per site. Absent before 0.14.
    pub site_rules: Vec<crate::sites::SiteRule>,
    /// Another total speed limit for part of the day. Absent before 0.14.
    pub speed_hours: SpeedHours,
    pub user_agent: String,
    /// Maximum number of HTTP redirects to follow.
    pub max_redirects: u32,

    // --- robustness ----------------------------------------------------------
    pub connect_timeout_secs: u64,
    /// Abort a connection that delivers nothing for this long.
    pub stall_timeout_secs: u64,
    pub max_retries: u32,
    /// Bytes buffered per segment before hitting the disk.
    pub write_buffer_bytes: usize,

    // --- integrity -----------------------------------------------------------
    /// Verify a supplied checksum after the download completes and refuse to
    /// rename the `.part` file when it does not match.
    pub verify_checksums: bool,

    // --- housekeeping --------------------------------------------------------
    pub conflict_policy: ConflictPolicy,
    /// How often in-flight progress is flushed to redb (ms).
    pub persist_interval_ms: u64,
    /// Delete `.part` files when a task is removed from the list.
    pub delete_part_on_remove: bool,
    /// Keep completed tasks in the list forever (`false` prunes after N days).
    pub keep_history_days: u32,

    // --- ui ------------------------------------------------------------------
    /// "dark", "light" or "auto" (the color mode).
    pub theme: String,
    /// Theme family by name, lowercase: one of [`THEME_NAMES`]. "cinder" is
    /// the cino-ui palette and the only one so far.
    pub theme_name: String,
    /// An option of the glass theme up to 0.13. Unused, but settings files
    /// have it, and an unknown key would make them unreadable.
    pub frosted: bool,
    /// Desktop language: "auto" (the one Windows uses), "en" or "vi". Protocol/error diagnostics stay verbatim.
    pub language: String,
    /// Desktop accent: auto (the one Windows uses), blue, green, orange,
    /// pink, or purple.
    pub accent: String,
    /// The same choice while the Classic theme is worn: aqua at first, azure,
    /// green, orange, pink or purple. `accent` on "auto" goes for both.
    pub classic_accent: String,
    /// tracing level written to the local log file.
    pub log_level: String,

    // --- browser integration (G5) ----------------------------------------------
    /// Lease for a prepared browser integration, in seconds. The owner set
    /// the production value to 60 s on 2026-11-09 (closing the freeze
    /// section 5 question), so fresh configs default to `Some(60)`. An
    /// explicitly stored `null` still loads as `None` — the coordinator
    /// is never started and the feature is fully inert — so installs
    /// that persisted `None` are never silently enabled. Serving the
    /// pipe additionally requires the disclosed registration (a callers
    /// list), which remains the user opt-in gate.
    ///
    /// Renamed from `handoff_lease_secs` in 0.6.0. The alias keeps real
    /// 0.5.3 settings blobs loadable (`deny_unknown_fields` would
    /// otherwise reject them as corrupt and lose every stored setting);
    /// the value is preserved and the next save writes the new name.
    #[serde(alias = "handoff_lease_secs")]
    pub integration_lease_secs: Option<u64>,
    /// Directories the integration dialog has confirmed, newest first.
    /// Empty for pre-0.3.0 configs. Core does not consume the list;
    /// the dialog writes it through settings.
    #[serde(default)]
    pub recent_download_dirs: Vec<String>,
    /// U4: last confirmed save directory per category id, written by the
    /// integration dialog only when "Remember folder for this category" is
    /// checked, and preselected on the next integration of that category.
    /// Empty for pre-0.4.0 configs. Core does not consume the map; the
    /// dialog reads and writes it through settings.
    #[serde(default)]
    pub remember_dir_by_category: BTreeMap<String, String>,
    /// Chrome extension ID for browser integration item 1, copied
    /// from the extension options page (chrome.runtime.id) into the
    /// Settings row. Empty means the Chrome toggle cannot turn on.
    /// Never invented: the GUI refuses to register with an empty or
    /// illegal ID, and the host refuses it again at --register.
    pub chrome_extension_id: String,
    /// The one-time first-run browser hint in Settings was dismissed.
    /// False shows the hint; dismissing it persists true here.
    pub browser_hint_dismissed: bool,
    /// Browser capture rules and switches (0.7.0, design D5). Absent from
    /// 0.6.x settings JSON, which loads the defaults.
    pub capture: crate::capture_rules::CaptureRules,

    // --- window lifecycle (G3) ---------------------------------------------
    /// Closing the window hides it to the tray instead of exiting
    /// (default on, per the settled G3 defaults). The tray menu's Exit
    /// item always exits for real.
    pub close_to_tray: bool,
    /// Minimizing the window hides it to the tray (default off).
    pub minimize_to_tray: bool,
    /// Start with the main window hidden in the tray (default off).
    pub start_minimized: bool,
    /// Register the per-user HKCU Run entry so UDM starts at logon
    /// (default off; disclosed opt-in, see `gui::startup`).
    pub start_with_windows: bool,
    /// Open a task's file with the desktop shell when it completes fresh.
    /// Off by default; never retroactive.
    pub open_file_on_complete: bool,
    /// Unpack a finished archive into a folder beside it. The archive stays.
    /// Off by default; never retroactive.
    pub extract_on_complete: bool,
    /// Show a Windows notification when a download finishes or fails.
    /// Several finishing in the same moment share one notification.
    /// Absent from 0.7.x settings JSON, which loads it on.
    pub notify_on_finish: bool,
    /// Sounds of the theme while UDM is in front, one of [`SOUND_CHOICES`].
    pub sounds: String,
    /// Try a download again by itself after a network failure, and wait for
    /// the network when it stays away ([`crate::engine::auto_retry`]). Server
    /// refusals, checksum and disk errors are never retried this way.
    /// Absent from 0.7.x settings JSON, which loads it on.
    pub auto_retry: bool,
    /// Go on with the downloads that were running when UDM last closed,
    /// without asking. Absent from 0.14 settings JSON, which loads it off.
    pub resume_on_start: bool,
    /// Keep the computer from going to sleep by itself while something
    /// downloads. Absent from 0.13 settings JSON, which loads it on.
    pub keep_awake: bool,
    /// Draw the windows without the graphics card, which takes far less
    /// memory. Counts from the next start. Absent from 0.15 settings JSON,
    /// which loads it off.
    pub draw_on_cpu: bool,
    /// Library group in the sidebar is collapsed. Absent from 0.3.0
    /// settings JSON, which loads expanded (false). The sidebar UI
    /// reads this later; Save must keep the stored value.
    pub sidebar_library_collapsed: bool,
    /// Categories group in the sidebar is collapsed. Same default and
    /// compatibility rule as [`Settings::sidebar_library_collapsed`].
    pub sidebar_categories_collapsed: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            max_concurrent_tasks: 3,
            segments_per_task: 8,
            min_segment_bytes: 2 * 1024 * 1024,
            default_download_dir: String::new(),
            auto_categorize: false,
            categories: None,
            transport_pref: TransportPref::Auto,
            http3_enabled: true,
            dual_stack_paths: true,
            dual_stack_paths_chosen: true,
            learn_alt_svc: true,
            alt_svc_max_age_secs: 24 * 3600,
            use_system_proxy: true,
            own_proxy: Default::default(),
            site_rules: Vec::new(),
            speed_hours: SpeedHours::default(),
            user_agent: DEFAULT_USER_AGENT.to_string(),
            max_redirects: 10,
            connect_timeout_secs: 20,
            stall_timeout_secs: 30,
            max_retries: 5,
            write_buffer_bytes: 256 * 1024,
            verify_checksums: true,
            conflict_policy: ConflictPolicy::UniqueSuffix,
            persist_interval_ms: 1000,
            delete_part_on_remove: true,
            keep_history_days: 0,
            theme: "dark".to_string(),
            theme_name: THEME_NAMES[0].to_string(),
            frosted: false,
            language: "en".to_string(),
            accent: "orange".to_string(),
            classic_accent: "aqua".to_string(),
            log_level: "info".to_string(),
            integration_lease_secs: Some(60),
            recent_download_dirs: Vec::new(),
            remember_dir_by_category: BTreeMap::new(),
            chrome_extension_id: String::new(),
            browser_hint_dismissed: false,
            capture: crate::capture_rules::CaptureRules::default(),
            close_to_tray: true,
            minimize_to_tray: false,
            start_minimized: false,
            start_with_windows: false,
            open_file_on_complete: false,
            extract_on_complete: false,
            notify_on_finish: true,
            sounds: SOUND_CHOICES[1].to_string(),
            auto_retry: true,
            resume_on_start: false,
            keep_awake: true,
            draw_on_cpu: false,
            sidebar_library_collapsed: false,
            sidebar_categories_collapsed: false,
        }
    }
}

/// True when `ua` has the factory shape `udm/<version>` that
/// `Settings::default` seeds. A value the user typed themselves could in
/// principle collide with the shape, but refreshing it then yields exactly
/// the current default, which is what the shape asks for anyway.
fn is_factory_user_agent(ua: &str) -> bool {
    let Some(rest) = ua.strip_prefix("udm/") else {
        return false;
    };
    let core = rest.split(['-', '+']).next().unwrap_or("");
    !core.is_empty()
        && core
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

impl Settings {
    /// Clamp nonsense values into a sane range (also used after loading from
    /// disk, so a hand-edited database cannot make the engine misbehave).
    pub fn sanitize(&mut self) {
        if !matches!(self.language.as_str(), "auto" | "en" | "vi") {
            self.language = "en".into();
        }
        if !matches!(
            self.accent.as_str(),
            "auto" | "blue" | "green" | "orange" | "pink" | "purple"
        ) {
            self.accent = "orange".into();
        }
        if !matches!(
            self.classic_accent.as_str(),
            "aqua" | "azure" | "green" | "orange" | "pink" | "purple"
        ) {
            // "blue" too: 0.17.0 started with it and saved it for everyone,
            // chosen or not. Blue that is chosen is saved as "azure".
            self.classic_accent = "aqua".into();
        }
        if !SOUND_CHOICES.contains(&self.sounds.as_str()) {
            self.sounds = SOUND_CHOICES[1].into();
        }
        self.max_concurrent_tasks = self.max_concurrent_tasks.clamp(1, 32);
        self.segments_per_task = self.segments_per_task.clamp(1, 64);
        self.min_segment_bytes = self.min_segment_bytes.clamp(64 * 1024, 1024 * 1024 * 1024);
        self.connect_timeout_secs = self.connect_timeout_secs.clamp(3, 300);
        self.stall_timeout_secs = self.stall_timeout_secs.clamp(5, 3600);
        self.max_retries = self.max_retries.clamp(0, 100);
        self.max_redirects = self.max_redirects.clamp(0, 50);
        self.write_buffer_bytes = self.write_buffer_bytes.clamp(16 * 1024, 64 * 1024 * 1024);
        self.persist_interval_ms = self.persist_interval_ms.clamp(200, 60_000);
        self.alt_svc_max_age_secs = self.alt_svc_max_age_secs.clamp(60, 30 * 86400);
        if self.user_agent.trim().is_empty() {
            self.user_agent = DEFAULT_USER_AGENT.to_string();
        }
        if is_factory_user_agent(&self.user_agent) && self.user_agent != DEFAULT_USER_AGENT {
            // Seeded by an older release and never customized (a custom
            // value never has the factory shape): follow the compiled
            // version instead of advertising the old one forever.
            self.user_agent = DEFAULT_USER_AGENT.to_string();
        }
        if !matches!(self.theme.as_str(), "dark" | "light" | "auto") {
            self.theme = "dark".to_string();
        }
        // Up to 0.13 glass was the "liquid-glass" theme of the kit.
        if self.theme_name == "liquid-glass" {
            self.theme_name = "glass".to_string();
        }
        if !THEME_NAMES.contains(&self.theme_name.as_str()) {
            self.theme_name = THEME_NAMES[0].to_string();
        }
        if !matches!(
            self.log_level.as_str(),
            "off" | "error" | "warn" | "info" | "debug" | "trace"
        ) {
            self.log_level = "info".to_string();
        }
        // G2: a stored rule set that no longer validates (hand-edited db,
        // a rule the contract now rejects) must not break every download:
        // drop it back to the built-in defaults rather than failing loads.
        if let Some(rules) = &self.categories {
            if crate::category::validate_categories(rules).is_err() {
                self.categories = None;
            }
        }
        // U4: a remembered folder is only meaningful with both a category
        // id and a non-empty path; drop blank entries from hand-edited db.
        self.remember_dir_by_category
            .retain(|id, dir| !id.trim().is_empty() && !dir.trim().is_empty());
        // Rules a hand-edited database broke must not break every download.
        self.site_rules
            .retain(|rule| crate::sites::parse_site(&rule.site).is_ok_and(|s| s == rule.site));
        self.site_rules.truncate(crate::sites::MAX_SITES);
        for rule in &mut self.site_rules {
            rule.connections = rule.connections.min(64);
        }
        if self.own_proxy.on && crate::sites::parse_proxy(&self.own_proxy.address).is_err() {
            self.own_proxy.on = false;
        }
        if !self.http3_enabled {
            self.transport_pref = TransportPref::NoHttp3;
        }
        if self.transport_pref == TransportPref::NoHttp3 {
            self.learn_alt_svc = false;
        }
    }

    /// The effective G2 category rules: the user's stored set when present
    /// (already validated by `sanitize`), otherwise the built-in defaults.
    pub fn category_rules(&self) -> Vec<crate::category::CategoryRule> {
        match &self.categories {
            Some(rules) => rules.clone(),
            None => crate::category::default_categories(),
        }
    }

    /// Resolve [`Settings::default_download_dir`] to a concrete directory,
    /// falling back to the OS Downloads folder.
    pub fn download_dir(&self) -> PathBuf {
        if self.default_download_dir.trim().is_empty() {
            system_download_dir()
        } else {
            PathBuf::from(&self.default_download_dir)
        }
    }

    /// Key/value view used by `UDM-cli settings` and the Settings view.
    pub fn to_pairs(&self) -> Vec<(String, String)> {
        let json = serde_json::to_value(self).unwrap_or_default();
        let mut out: Vec<(String, String)> = match json {
            serde_json::Value::Object(map) => map
                .into_iter()
                .filter(|(k, _)| k != "dual_stack_paths_chosen")
                .map(|(k, v)| {
                    let s = match v {
                        serde_json::Value::String(s) => s,
                        other => other.to_string(),
                    };
                    (k, s)
                })
                .collect(),
            _ => Vec::new(),
        };
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    /// Apply `key=value` (as typed in the CLI or the Settings view).
    pub fn apply_pair(&mut self, key: &str, value: &str) -> Result<()> {
        let key = key.trim();
        let value = value.trim();
        macro_rules! num {
            ($field:ident, $ty:ty) => {{
                let v: $ty = value.parse().map_err(|_| {
                    Error::Other(format!("`{value}` is not a valid number for {key}"))
                })?;
                self.$field = v;
            }};
        }
        match key {
            "max_concurrent_tasks" => num!(max_concurrent_tasks, u32),
            "segments_per_task" => num!(segments_per_task, u32),
            "min_segment_bytes" => num!(min_segment_bytes, u64),
            "connect_timeout_secs" => num!(connect_timeout_secs, u64),
            "stall_timeout_secs" => num!(stall_timeout_secs, u64),
            "max_retries" => num!(max_retries, u32),
            "max_redirects" => num!(max_redirects, u32),
            "write_buffer_bytes" => num!(write_buffer_bytes, usize),
            "persist_interval_ms" => num!(persist_interval_ms, u64),
            "alt_svc_max_age_secs" => num!(alt_svc_max_age_secs, u64),
            "keep_history_days" => num!(keep_history_days, u32),
            "default_download_dir" => {
                let p = if value.is_empty() {
                    String::new()
                } else {
                    display(&PathBuf::from(value))
                };
                self.default_download_dir = p;
            }
            "transport_pref" => self.transport_pref = TransportPref::parse(value)?,
            "conflict_policy" => self.conflict_policy = ConflictPolicy::parse(value)?,
            "http3_enabled"
            | "learn_alt_svc"
            | "use_system_proxy"
            | "verify_checksums"
            | "delete_part_on_remove"
            | "auto_categorize"
            | "close_to_tray"
            | "minimize_to_tray"
            | "start_minimized"
            | "start_with_windows"
            | "notify_on_finish"
            | "auto_retry"
            | "extract_on_complete"
            | "resume_on_start"
            | "keep_awake"
            | "draw_on_cpu" => {
                let b = parse_bool(value)
                    .ok_or_else(|| Error::Other(format!("`{value}` is not true/false")))?;
                match key {
                    "http3_enabled" => self.http3_enabled = b,
                    "learn_alt_svc" => self.learn_alt_svc = b,
                    "use_system_proxy" => self.use_system_proxy = b,
                    "verify_checksums" => self.verify_checksums = b,
                    "delete_part_on_remove" => self.delete_part_on_remove = b,
                    "close_to_tray" => self.close_to_tray = b,
                    "minimize_to_tray" => self.minimize_to_tray = b,
                    "start_minimized" => self.start_minimized = b,
                    "start_with_windows" => self.start_with_windows = b,
                    "auto_categorize" => self.auto_categorize = b,
                    "notify_on_finish" => self.notify_on_finish = b,
                    "auto_retry" => self.auto_retry = b,
                    "extract_on_complete" => self.extract_on_complete = b,
                    "resume_on_start" => self.resume_on_start = b,
                    "keep_awake" => self.keep_awake = b,
                    "draw_on_cpu" => self.draw_on_cpu = b,
                    _ => unreachable!(),
                }
            }
            "dual_stack_paths" => {
                self.dual_stack_paths = parse_bool(value)
                    .ok_or_else(|| Error::Other(format!("`{value}` is not true/false")))?;
                self.dual_stack_paths_chosen = true;
            }
            "categories" => {
                // The whole rule set as JSON (same shape as stored). It is
                // validated strictly: an invalid set is rejected, never
                // sanitised into different routing.
                let rules: Vec<crate::category::CategoryRule> = serde_json::from_str(value)
                    .map_err(|e| Error::Other(format!("`categories` is not valid JSON: {e}")))?;
                crate::category::validate_categories(&rules)?;
                self.categories = Some(rules);
            }
            "remember_dir_by_category" => {
                // U4: the whole map as JSON (same shape as stored). Parsed
                // strictly; blank entries are dropped by sanitize below.
                let map: BTreeMap<String, String> = serde_json::from_str(value).map_err(|e| {
                    Error::Other(format!("`remember_dir_by_category` is not valid JSON: {e}"))
                })?;
                self.remember_dir_by_category = map;
            }
            "user_agent" => self.user_agent = value.to_string(),
            "theme" => self.theme = value.to_string(),
            "theme_name" => self.theme_name = value.to_string(),
            "language" => self.language = value.to_string(),
            "accent" => self.accent = value.to_string(),
            "classic_accent" => {
                self.classic_accent = if value == "blue" { "azure" } else { value }.to_string()
            }
            "sounds" => self.sounds = value.to_string(),
            "log_level" => self.log_level = value.to_string(),
            other => {
                return Err(Error::Other(format!(
                    "unknown setting `{other}` (try `UDM-cli settings --list`)"
                )))
            }
        }
        self.sanitize();
        Ok(())
    }

    pub fn from_json(json: &[u8]) -> Result<Settings> {
        let mut s: Settings = serde_json::from_slice(json)?;
        if !s.dual_stack_paths_chosen {
            // Settings written before 0.14 carry the old factory `false`
            // for the family paths; that was never a person's choice.
            // Turn them on once, as 0.14 ships them, and record it so an
            // explicit opt-out after the upgrade is kept.
            s.dual_stack_paths = true;
            s.dual_stack_paths_chosen = true;
        }
        s.sanitize();
        Ok(s)
    }

    pub fn to_json(&self) -> Result<Vec<u8>> {
        Ok(serde_json::to_vec_pretty(self)?)
    }
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "y" | "on" => Some(true),
        "0" | "false" | "no" | "n" | "off" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appearance_defaults_match_the_extension_contract() {
        assert_eq!(
            appearance_snapshot(&Settings::default()),
            serde_json::json!({"theme":"dark","theme_name":"cinder","frosted":false,"accent":"orange"})
        );
    }

    #[test]
    fn appearance_passes_light_and_auto_through() {
        for theme in ["light", "auto"] {
            let mut settings = Settings::default();
            settings.theme = theme.to_string();
            assert_eq!(appearance_snapshot(&settings)["theme"], theme);
        }
    }

    #[test]
    fn the_old_glass_theme_becomes_the_new_one() {
        let mut settings = Settings {
            theme_name: "liquid-glass".into(),
            ..Settings::default()
        };
        settings.sanitize();
        assert_eq!(settings.theme_name, "glass");
        // The extension keeps showing its glass.
        let shown = appearance_snapshot(&settings);
        assert_eq!(shown["theme_name"], "liquid-glass");
        assert_eq!(shown["material"], "glass");
        let plain = appearance_snapshot(&Settings::default());
        assert!(plain.get("material").is_none());
    }

    #[test]
    fn appearance_from_value_keeps_exactly_the_four_contract_keys() {
        let value = serde_json::json!({
            "theme": "light",
            "theme_name": "liquid glass",
            "frosted": true,
            "accent": "pink",
            "unrelated": {"nested": true}
        });
        assert_eq!(
            appearance_from_value(&value),
            serde_json::json!({"theme":"light","theme_name":"liquid glass","frosted":true,"accent":"pink"})
        );
    }

    #[test]
    fn appearance_from_value_defaults_missing_and_wrong_types() {
        assert_eq!(
            appearance_from_value(
                &serde_json::json!({"theme": 3, "theme_name": null, "frosted": "yes", "accent": 99})
            ),
            serde_json::json!({"theme":"dark","theme_name":"cinder","frosted":false,"accent":"blue"})
        );
        assert_eq!(
            appearance_from_value(&serde_json::Value::Null),
            serde_json::json!({"theme":"dark","theme_name":"cinder","frosted":false,"accent":"blue"})
        );
    }

    #[test]
    fn stale_factory_user_agent_follows_the_compiled_version() {
        let mut s = Settings::default();
        s.user_agent = "udm/0.1.0".to_string();
        s.sanitize();
        assert_eq!(s.user_agent, DEFAULT_USER_AGENT);
    }

    #[test]
    fn custom_user_agent_survives_sanitize() {
        let mut s = Settings::default();
        s.user_agent = "Mozilla/5.0 (compatible)".to_string();
        s.sanitize();
        assert_eq!(s.user_agent, "Mozilla/5.0 (compatible)");
    }

    #[test]
    fn defaults_round_trip() {
        let s = Settings::default();
        let json = s.to_json().unwrap();
        let back = Settings::from_json(&json).unwrap();
        assert_eq!(back.max_concurrent_tasks, s.max_concurrent_tasks);
        assert_eq!(back.transport_pref, s.transport_pref);
    }

    #[test]
    fn unknown_fields_are_rejected() {
        // Guards against silently ignoring a renamed setting.
        let bad = br#"{"max_concurrent_tasks": 2, "telemetry_endpoint": "https://evil.example"}"#;
        assert!(Settings::from_json(bad).is_err());
    }

    #[test]
    fn speed_hours_may_run_past_midnight() {
        use crate::engine::schedule::LocalTime;
        let at = |h, m| LocalTime::new(h, m).unwrap();
        let mut hours = SpeedHours {
            on: true,
            ..SpeedHours::default()
        };
        assert!(hours.covers(at(8, 0)) && hours.covers(at(17, 59)));
        assert!(!hours.covers(at(7, 59)) && !hours.covers(at(18, 0)));
        hours.from = "22:00".into();
        hours.to = "06:00".into();
        assert!(hours.covers(at(23, 0)) && hours.covers(at(0, 0)) && hours.covers(at(5, 59)));
        assert!(!hours.covers(at(6, 0)) && !hours.covers(at(12, 0)));
        hours.to = "nonsense".into();
        assert!(!hours.covers(at(23, 0)));
        hours.to = "06:00".into();
        hours.on = false;
        assert!(!hours.covers(at(23, 0)));
    }

    #[test]
    fn broken_site_rules_and_proxies_are_dropped_on_load() {
        let json =
            br#"{"site_rules":[{"site":"ok.test","connections":999},{"site":"a b"},{"site":""}],
            "own_proxy":{"on":true,"address":"nonsense://x"}}"#;
        let s = Settings::from_json(json).unwrap();
        assert_eq!(s.site_rules.len(), 1);
        assert_eq!(s.site_rules[0].connections, 64);
        assert!(!s.own_proxy.on);
    }

    #[test]
    fn legacy_settings_gain_local_appearance_defaults() {
        let settings = Settings::from_json(br#"{"theme":"light","segments_per_task":12}"#).unwrap();
        assert_eq!(settings.theme, "light");
        assert_eq!(settings.language, "en");
        assert_eq!(settings.accent, "orange");
        assert_eq!(settings.segments_per_task, 12);
    }

    #[test]
    fn appearance_round_trip_and_invalid_values() {
        let mut settings = Settings::default();
        settings.apply_pair("language", "vi").unwrap();
        settings.apply_pair("accent", "green").unwrap();
        settings.apply_pair("theme", "light").unwrap();
        let loaded = Settings::from_json(&settings.to_json().unwrap()).unwrap();
        assert_eq!(
            (
                loaded.theme.as_str(),
                loaded.language.as_str(),
                loaded.accent.as_str()
            ),
            ("light", "vi", "green")
        );
        for name in ["language", "accent"] {
            settings.apply_pair(name, "auto").unwrap();
        }
        let loaded = Settings::from_json(&settings.to_json().unwrap()).unwrap();
        assert_eq!(
            (loaded.language.as_str(), loaded.accent.as_str()),
            ("auto", "auto")
        );
        settings.language = "xx".into();
        settings.accent = "invisible".into();
        settings.sanitize();
        assert_eq!(
            (settings.language.as_str(), settings.accent.as_str()),
            ("en", "orange")
        );
    }

    #[test]
    fn legacy_settings_default_auto_categorize_off() {
        // A pre-G2 settings JSON has neither G2 field.
        let s = Settings::from_json(br#"{"theme":"dark"}"#).unwrap();
        assert!(!s.auto_categorize);
        assert!(s.categories.is_none());
        assert_eq!(s.category_rules().len(), 8);
    }

    #[test]
    fn categories_apply_pair_validates() {
        let mut s = Settings::default();
        s.apply_pair("auto_categorize", "true").unwrap();
        assert!(s.auto_categorize);
        let good = r#"[{"id":"docs","folder":"Docs","suffixes":[".pdf"]}]"#;
        s.apply_pair("categories", good).unwrap();
        assert_eq!(s.category_rules()[0].folder, "Docs");
        // Traversal folder + duplicate suffix are rejected, not sanitised.
        let bad = r#"[{"id":"x","folder":"..","suffixes":[".pdf"]}]"#;
        assert!(s.apply_pair("categories", bad).is_err());
        let dup = r#"[{"id":"a","folder":"A","suffixes":[".pdf"]},{"id":"b","folder":"B","suffixes":[".PDF"]}]"#;
        assert!(s.apply_pair("categories", dup).is_err());
        // An invalid stored set falls back to defaults on sanitize.
        s.categories = Some(vec![crate::category::CategoryRule {
            id: "x".into(),
            folder: "..".into(),
            suffixes: vec![],
        }]);
        s.sanitize();
        assert!(s.categories.is_none());
    }

    #[test]
    fn sanitize_clamps() {
        let mut s = Settings {
            max_concurrent_tasks: 0,
            segments_per_task: 9999,
            stall_timeout_secs: 1,
            theme: "neon".into(),
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.max_concurrent_tasks, 1);
        assert_eq!(s.segments_per_task, 64);
        assert_eq!(s.stall_timeout_secs, 5);
        assert_eq!(s.theme, "dark");
    }

    #[test]
    fn disabling_http3_forces_the_preference() {
        let mut s = Settings {
            http3_enabled: false,
            transport_pref: TransportPref::Http3Only,
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.transport_pref, TransportPref::NoHttp3);
        assert!(!s.learn_alt_svc);
    }

    #[test]
    fn integration_lease_default_is_the_owner_set_60s() {
        // Fresh configs carry the owner-set production lease (2026-11-09).
        assert_eq!(Settings::default().integration_lease_secs, Some(60));
        // A config with no key at all takes the struct default too.
        let fresh: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(fresh.integration_lease_secs, Some(60));
        // An explicitly stored null is preserved as None: upgrades never
        // silently enable the coordinator for existing installs.
        let stored: Settings = serde_json::from_str(r#"{"integration_lease_secs": null}"#).unwrap();
        assert_eq!(stored.integration_lease_secs, None);
        // And an explicit value round-trips.
        let set: Settings = serde_json::from_str(r#"{"integration_lease_secs": 120}"#).unwrap();
        assert_eq!(set.integration_lease_secs, Some(120));
    }

    #[test]
    fn settings_053_fixture_with_handoff_lease_secs_loads() {
        // Step 3 upgrade-journey regression (2026-12-09): 0.5.3 persisted
        // the browser-integration lease as `handoff_lease_secs`; 0.6.0
        // renamed the field to `integration_lease_secs` with no alias, and
        // `deny_unknown_fields` then rejected every real 0.5.3 settings
        // blob as corrupt, losing user settings (language, segments) on
        // upgrade. Fixture is the verbatim 0.5.3 seed dump from the journey
        // log (language=vi, segments_per_task=7, handoff_lease_secs=60).
        let fixture = r#"{
            "accent": "blue",
            "alt_svc_max_age_secs": 86400,
            "auto_categorize": false,
            "browser_hint_dismissed": false,
            "categories": null,
            "chrome_extension_id": "",
            "close_to_tray": true,
            "conflict_policy": "unique-suffix",
            "connect_timeout_secs": 20,
            "default_download_dir": "",
            "delete_part_on_remove": true,
            "dual_stack_paths": false,
            "handoff_lease_secs": 60,
            "http3_enabled": true,
            "keep_history_days": 0,
            "language": "vi",
            "learn_alt_svc": true,
            "log_level": "info",
            "max_concurrent_tasks": 3,
            "max_redirects": 10,
            "max_retries": 5,
            "min_segment_bytes": 2097152,
            "minimize_to_tray": false,
            "open_file_on_complete": false,
            "persist_interval_ms": 1000,
            "recent_download_dirs": [],
            "remember_dir_by_category": {},
            "segments_per_task": 7,
            "sidebar_categories_collapsed": false,
            "sidebar_library_collapsed": false,
            "stall_timeout_secs": 30,
            "start_minimized": false,
            "start_with_windows": false,
            "theme": "dark",
            "transport_pref": "auto",
            "use_system_proxy": true,
            "user_agent": "udm/0.5.3",
            "verify_checksums": true,
            "write_buffer_bytes": 262144
        }"#;
        let s: Settings = serde_json::from_str(fixture)
            .expect("0.5.3 settings with handoff_lease_secs must load on 0.6.0");
        // The renamed field keeps the value 0.5.3 stored.
        assert_eq!(s.integration_lease_secs, Some(60));
        // Seeded user settings survive the upgrade untouched.
        assert_eq!(s.language, "vi");
        assert_eq!(s.segments_per_task, 7);
        // Saving migrates the key: the old name never comes back.
        let saved = serde_json::to_string(&s).unwrap();
        assert!(saved.contains("\"integration_lease_secs\""));
        assert!(!saved.contains("handoff_lease_secs"));
    }

    #[test]
    fn dual_stack_paths_on_by_default_and_old_factory_false_migrates_on() {
        assert!(Settings::default().dual_stack_paths);
        // Settings written before 0.14 stored the old factory false and
        // have no chosen marker: loading turns the family paths on.
        let old = Settings::from_json(br#"{"dual_stack_paths":false}"#).unwrap();
        assert!(old.dual_stack_paths);
        assert!(old.dual_stack_paths_chosen);
        // An explicit opt-out after the upgrade sticks across a reload.
        let mut opted_out = old;
        opted_out.apply_pair("dual_stack_paths", "false").unwrap();
        let reloaded = Settings::from_json(&opted_out.to_json().unwrap()).unwrap();
        assert!(!reloaded.dual_stack_paths);
        assert!(reloaded.dual_stack_paths_chosen);
    }

    #[test]
    fn recent_download_dirs_default_empty_and_round_trip() {
        assert!(Settings::default().recent_download_dirs.is_empty());
        let fresh: Settings = serde_json::from_str("{}").unwrap();
        assert!(fresh.recent_download_dirs.is_empty());
        let set: Settings =
            serde_json::from_str(r#"{"recent_download_dirs":["C:/a","D:/b"]}"#).unwrap();
        assert_eq!(
            set.recent_download_dirs,
            vec!["C:/a".to_string(), "D:/b".to_string()]
        );
    }

    #[test]
    fn remember_dir_by_category_default_empty_and_round_trip() {
        // U4 / GA3: a new core Settings JSON field, default empty, loads
        // empty for pre-0.4.0 configs, and round-trips through serde.
        assert!(Settings::default().remember_dir_by_category.is_empty());
        let fresh: Settings = serde_json::from_str("{}").unwrap();
        assert!(fresh.remember_dir_by_category.is_empty());
        let legacy: Settings = serde_json::from_str(r#"{"theme": "auto"}"#).unwrap();
        assert!(legacy.remember_dir_by_category.is_empty());
        let set: Settings = serde_json::from_str(
            r#"{"remember_dir_by_category":{"compressed":"C:/dl/Compressed"}}"#,
        )
        .unwrap();
        assert_eq!(
            set.remember_dir_by_category
                .get("compressed")
                .map(String::as_str),
            Some("C:/dl/Compressed")
        );
        let json = serde_json::to_string(&set).unwrap();
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(back.remember_dir_by_category, set.remember_dir_by_category);
    }

    #[test]
    fn remember_dir_by_category_sanitize_drops_blank_entries() {
        let mut s = Settings::default();
        s.remember_dir_by_category
            .insert("compressed".to_string(), "C:/dl/Compressed".to_string());
        s.remember_dir_by_category
            .insert("".to_string(), "C:/dl/x".to_string());
        s.remember_dir_by_category
            .insert("  ".to_string(), "C:/dl/y".to_string());
        s.remember_dir_by_category
            .insert("video".to_string(), "".to_string());
        s.remember_dir_by_category
            .insert("audio".to_string(), "   ".to_string());
        s.sanitize();
        assert_eq!(s.remember_dir_by_category.len(), 1);
        assert_eq!(
            s.remember_dir_by_category
                .get("compressed")
                .map(String::as_str),
            Some("C:/dl/Compressed")
        );
    }

    #[test]
    fn remember_dir_by_category_apply_pair_and_to_pairs() {
        let mut s = Settings::default();
        s.apply_pair(
            "remember_dir_by_category",
            r#"{"compressed":"C:/dl/Compressed"}"#,
        )
        .unwrap();
        assert_eq!(
            s.remember_dir_by_category
                .get("compressed")
                .map(String::as_str),
            Some("C:/dl/Compressed")
        );
        // Strict JSON: malformed input and non-string values are rejected.
        assert!(s
            .apply_pair("remember_dir_by_category", "{not json")
            .is_err());
        assert!(s
            .apply_pair("remember_dir_by_category", r#"{"compressed":5}"#)
            .is_err());
        // The key/value view exposes the field as a JSON object string.
        let pairs = s.to_pairs();
        let value = pairs
            .iter()
            .find(|(k, _)| k == "remember_dir_by_category")
            .map(|(_, v)| v.clone());
        assert!(value.is_some());
        let parsed: BTreeMap<String, String> = serde_json::from_str(&value.unwrap()).unwrap();
        assert_eq!(
            parsed.get("compressed").map(String::as_str),
            Some("C:/dl/Compressed")
        );
    }

    #[test]
    fn apply_pair_works() {
        let mut s = Settings::default();
        s.apply_pair("segments_per_task", "16").unwrap();
        s.apply_pair("http3_enabled", "false").unwrap();
        s.apply_pair("transport_pref", "prefer-h3").unwrap();
        assert_eq!(s.segments_per_task, 16);
        assert!(!s.http3_enabled);
        assert!(s.apply_pair("nope", "1").is_err());
    }

    #[test]
    fn classic_reaches_the_extension_as_its_nearest_look() {
        let mut s = Settings::default();
        s.theme_name = "classic".into();
        s.classic_accent = "nothing".into();
        s.sanitize();
        assert_eq!((s.theme_name.as_str(), s.classic_accent.as_str()), ("classic", "aqua"));
        let sent = appearance_snapshot(&s);
        assert_eq!(sent["material"], "porcelain");
        assert_eq!(sent["accent"], "blue");
        assert!(sent.get("classic_accent").is_none());
    }

    #[test]
    fn the_first_blue_of_classic_becomes_aqua_and_a_chosen_one_stays() {
        let mut s = Settings::default();
        assert_eq!(s.classic_accent, "aqua");
        for (saved, kept) in [("blue", "aqua"), ("green", "green"), ("azure", "azure")] {
            s.classic_accent = saved.into();
            s.sanitize();
            assert_eq!(s.classic_accent, kept);
        }
        s.apply_pair("classic_accent", "blue").unwrap();
        s.sanitize();
        assert_eq!(s.classic_accent, "azure");
    }

    #[test]
    fn theme_name_defaults_to_cinder_and_rejects_unknown_names() {
        // Configs saved before the theme picker have no theme_name.
        let legacy = Settings::from_json(br#"{"theme":"light"}"#).unwrap();
        assert_eq!(legacy.theme_name, "cinder");
        assert_eq!(legacy.theme, "light");
        // A name this build does not know (a theme from a newer build, or a
        // typo) falls back to Cinder instead of failing the load.
        let mut s = Settings::default();
        s.theme_name = "lagoon".into();
        s.sanitize();
        assert_eq!(s.theme_name, "cinder");
        s.apply_pair("theme_name", "cinder").unwrap();
        assert_eq!(s.theme_name, "cinder");
        // Saved by name, and the name survives a round trip.
        let json = serde_json::to_string(&Settings::default()).unwrap();
        assert!(json.contains(r#""theme_name":"cinder""#));
    }

    #[test]
    fn apply_pair_accepts_lifecycle_keys() {
        // 0.2.3 U3: the GUI-written lifecycle settings must be settable
        // through the same key/value path the CLI uses; they used to be
        // rejected as unknown while `settings --list` showed them.
        let mut s = Settings::default();
        s.apply_pair("close_to_tray", "false").unwrap();
        s.apply_pair("minimize_to_tray", "true").unwrap();
        s.apply_pair("start_minimized", "true").unwrap();
        s.apply_pair("start_with_windows", "true").unwrap();
        assert!(!s.close_to_tray);
        assert!(s.minimize_to_tray);
        assert!(s.start_minimized);
        assert!(s.start_with_windows);
        assert!(s.apply_pair("close_to_tray", "banana").is_err());
    }

    #[test]
    fn lifecycle_fields_round_trip_and_legacy_defaults() {
        // Settled G3 defaults on a fresh config.
        let d = Settings::default();
        assert!(d.close_to_tray);
        assert!(!d.minimize_to_tray);
        assert!(!d.start_minimized);
        assert!(!d.start_with_windows);
        // Non-default values survive a JSON round trip.
        let mut s = Settings::default();
        s.close_to_tray = false;
        s.minimize_to_tray = true;
        s.start_minimized = true;
        s.start_with_windows = true;
        let json = serde_json::to_string(&s).unwrap();
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert!(!back.close_to_tray);
        assert!(back.minimize_to_tray);
        assert!(back.start_minimized);
        assert!(back.start_with_windows);
        // A legacy config without the lifecycle keys loads with defaults.
        let legacy: Settings = serde_json::from_str(r#"{"theme": "auto"}"#).unwrap();
        assert!(legacy.close_to_tray);
        assert!(!legacy.minimize_to_tray);
        assert!(!legacy.start_minimized);
        assert!(!legacy.start_with_windows);
        assert_eq!(legacy.theme, "auto");
    }

    #[test]
    fn sidebar_collapse_round_trips_and_old_json_stays_expanded() {
        let fresh = Settings::default();
        assert!(!fresh.sidebar_library_collapsed);
        assert!(!fresh.sidebar_categories_collapsed);

        // A 0.3.0 row has neither key. Stored neighbours must not move,
        // and a second load/save must not invent further changes.
        let old = br#"{"theme":"light","segments_per_task":12,"close_to_tray":false,"language":"vi","accent":"green"}"#;
        let loaded = Settings::from_json(old).unwrap();
        assert!(!loaded.sidebar_library_collapsed);
        assert!(!loaded.sidebar_categories_collapsed);
        assert_eq!(loaded.theme, "light");
        assert_eq!(loaded.segments_per_task, 12);
        assert!(!loaded.close_to_tray);
        assert_eq!(loaded.language, "vi");
        assert_eq!(loaded.accent, "green");
        let once = serde_json::to_value(&loaded).unwrap();
        let again = Settings::from_json(&loaded.to_json().unwrap()).unwrap();
        assert_eq!(once, serde_json::to_value(&again).unwrap());
        assert_eq!(once["sidebar_library_collapsed"], false);
        assert_eq!(once["sidebar_categories_collapsed"], false);

        let mut both = loaded.clone();
        both.sidebar_library_collapsed = true;
        both.sidebar_categories_collapsed = true;
        let back = Settings::from_json(&both.to_json().unwrap()).unwrap();
        assert!(back.sidebar_library_collapsed);
        assert!(back.sidebar_categories_collapsed);
        assert_eq!(back.theme, both.theme);
        assert_eq!(back.segments_per_task, both.segments_per_task);
        assert_eq!(back.close_to_tray, both.close_to_tray);
        assert_eq!(
            serde_json::to_value(&both).unwrap(),
            serde_json::to_value(&back).unwrap()
        );

        let mut mixed = both;
        mixed.sidebar_library_collapsed = false;
        mixed.sidebar_categories_collapsed = true;
        let back = Settings::from_json(&mixed.to_json().unwrap()).unwrap();
        assert!(!back.sidebar_library_collapsed);
        assert!(back.sidebar_categories_collapsed);
        assert_eq!(
            serde_json::to_value(&mixed).unwrap(),
            serde_json::to_value(&back).unwrap()
        );
    }
}
