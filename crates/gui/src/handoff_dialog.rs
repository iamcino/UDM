//! Handoff confirmation dialog: queue, destination decision, and the
//! checks that must be true before a commit or a discard.
//!
//! The window commit calls these helpers. Until that wiring lands, a
//! non-test build does not reference them.
#![allow(dead_code)]
//!
//! The window calls [`Coordinator`] methods directly. Nothing here holds
//! the coordinator lock across a user wait or a probe. A timer or a
//! cached discovery row is never enough to commit or discard: the
//! transition asks [`transition_gate`] after `Coordinator::query`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use usagi::category::{classify, validate_categories, CategoryRule};
use usagi::handoff::{DiscoveryEntry, HandoffIntent, HandoffStatus, UserDecision};
use usagi::util::{self, display_path};

/// Newest-first cap for `settings.recent_download_dirs`.
pub const RECENT_DIR_CAP: usize = 8;

/// One ordered, de-duplicated view of discovery.
///
/// Order is preparation time, then caller, then transaction id. The same
/// `(caller, tx)` is kept once. A later live copy replaces an expired
/// copy of that key so a stale notice cannot hide a still-prepared
/// transaction, and a second live copy cannot open a second dialog.
pub fn queue_from_discovery(entries: &[DiscoveryEntry]) -> Vec<DiscoveryEntry> {
    let mut sorted = entries.to_vec();
    sorted.sort_by(|a, b| {
        a.created_at_ms
            .cmp(&b.created_at_ms)
            .then(a.caller.cmp(&b.caller))
            .then(a.tx.cmp(&b.tx))
    });
    let mut seen: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut out: Vec<DiscoveryEntry> = Vec::with_capacity(sorted.len());
    for entry in sorted {
        let key = (entry.caller.clone(), entry.tx.clone());
        if let Some(&position) = seen.get(&key) {
            if out[position].expired && !entry.expired {
                out[position] = entry;
            }
            continue;
        }
        seen.insert(key, out.len());
        out.push(entry);
    }
    out
}

/// The next Prepared row to present. Expired rows and keys in `skip`
/// (the row already on screen, or one this session already closed)
/// stay out of the dialog.
pub fn next_live<'a>(
    queue: &'a [DiscoveryEntry],
    skip: &BTreeSet<(String, String)>,
) -> Option<&'a DiscoveryEntry> {
    queue.iter().find(|entry| {
        !entry.expired && !skip.contains(&(entry.caller.clone(), entry.tx.clone()))
    })
}

/// What a fresh discovery pass says about the row currently on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrontUpdate {
    StillLive,
    LockExpired,
    /// No longer in discovery: committed, discarded, or otherwise gone.
    /// Close the window. Do not commit or discard again.
    ClosedElsewhere,
}

pub fn reconcile_front(caller: &str, tx: &str, queue: &[DiscoveryEntry]) -> FrontUpdate {
    match queue
        .iter()
        .find(|entry| entry.caller == caller && entry.tx == tx)
    {
        Some(entry) if entry.expired => FrontUpdate::LockExpired,
        Some(_) => FrontUpdate::StillLive,
        None => FrontUpdate::ClosedElsewhere,
    }
}

/// Authoritative answer of `Coordinator::query` before a button acts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransitionGate {
    /// Still `Prepared`. The button may commit or discard.
    Proceed,
    /// Expired. Lock submit. Closing only dismisses.
    LockExpired,
    /// Already committed, discarded, or otherwise not Prepared.
    /// Close. Do not send another transition.
    AlreadyHandled,
}

pub fn transition_gate(status: HandoffStatus) -> TransitionGate {
    match status {
        HandoffStatus::Prepared => TransitionGate::Proceed,
        HandoffStatus::Expired => TransitionGate::LockExpired,
        HandoffStatus::Committed
        | HandoffStatus::Discarded
        | HandoffStatus::Aborted
        | HandoffStatus::RecoveryRequired
        | HandoffStatus::NotFound
        | HandoffStatus::Conflict => TransitionGate::AlreadyHandled,
    }
}

/// A commit landed when the record is `Committed`, including the
/// association-pending reply. An expiry reply is not a success.
pub fn commit_accepted(status: HandoffStatus, state_committed: bool) -> bool {
    state_committed
        && matches!(
            status,
            HandoffStatus::Committed | HandoffStatus::RecoveryRequired
        )
}

/// Submit buttons lock once `now` has reached the record deadline.
/// A missing deadline does not lock: discovery still has to say expired.
pub fn submit_locked(now_ms: i64, expires_at_ms: Option<i64>) -> bool {
    expires_at_ms.is_some_and(|deadline| now_ms >= deadline)
}

/// Whole seconds left until the deadline. Zero once the deadline has passed.
pub fn countdown_seconds(now_ms: i64, expires_at_ms: Option<i64>) -> i64 {
    let Some(deadline) = expires_at_ms else {
        return 0;
    };
    deadline.saturating_sub(now_ms).max(0) / 1000
}

pub fn format_countdown(seconds: i64) -> String {
    let seconds = seconds.max(0);
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Where the size figure came from. A probe that disagrees with the
/// browser hint is shown as the probe value, with that disagreement
/// named. Neither source is treated as proof.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeProvenance {
    FromBrowser,
    Probed,
    ProbedDiffers,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SizeView {
    pub bytes: Option<u64>,
    pub provenance: SizeProvenance,
}

/// `probed` is `None` until the worker returns. `Some(None)` means the
/// probe finished and the server gave no length.
pub fn size_view(browser: Option<u64>, probed: Option<Option<u64>>) -> SizeView {
    if let Some(Some(probed_size)) = probed {
        let provenance = if browser.is_some() && browser != Some(probed_size) {
            SizeProvenance::ProbedDiffers
        } else {
            SizeProvenance::Probed
        };
        return SizeView {
            bytes: Some(probed_size),
            provenance,
        };
    }
    if let Some(browser_size) = browser {
        SizeView {
            bytes: Some(browser_size),
            provenance: SizeProvenance::FromBrowser,
        }
    } else {
        SizeView {
            bytes: None,
            provenance: SizeProvenance::Unknown,
        }
    }
}

/// Filename field seed: the browser hint when it has text, otherwise
/// the URL's last path segment. Empty when neither yields a name.
pub fn initial_filename(intent: &HandoffIntent) -> String {
    if let Some(hint) = intent
        .filename_hint
        .as_deref()
        .map(str::trim)
        .filter(|hint| !hint.is_empty())
    {
        return hint.to_string();
    }
    url::Url::parse(&intent.url)
        .ok()
        .and_then(|parsed| util::filename_from_url(&parsed))
        .unwrap_or_default()
}

/// Unaccepted destination choices for the dialog that is on screen.
///
/// `category_explicit` and `dir_override` survive later filename and
/// probe updates. Until either is set, a filename change classifies
/// again and the destination preview follows. Turning Use Category off
/// stores the download root itself unless a manual directory is set,
/// so a global auto-categorize setting cannot route the file elsewhere.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogDraft {
    pub use_category: bool,
    pub category_explicit: bool,
    pub category_id: Option<String>,
    pub dir_override: bool,
    pub manual_dir: String,
    pub filename_raw: String,
    pub filename_edited: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecisionPreview {
    pub dest_dir: String,
    pub filename: String,
    pub filename_differs: bool,
    pub category_id: Option<String>,
}

impl DialogDraft {
    pub fn initial(use_category: bool, filename_raw: &str, rules: &[CategoryRule]) -> Self {
        let mut draft = DialogDraft {
            use_category,
            category_explicit: false,
            category_id: None,
            dir_override: false,
            manual_dir: String::new(),
            filename_raw: filename_raw.to_string(),
            filename_edited: false,
        };
        draft.recompute_inference(rules);
        draft
    }

    /// Classify the current filename when the user has not picked a
    /// category and has not typed a directory. Either of those sticks.
    pub fn recompute_inference(&mut self, rules: &[CategoryRule]) {
        if self.category_explicit || self.dir_override {
            return;
        }
        let filename = util::sanitize_filename(&self.filename_raw);
        self.category_id = classify(&filename, rules).map(|rule| rule.id.clone());
    }

    pub fn note_filename_edit(&mut self, raw: &str, rules: &[CategoryRule]) {
        self.filename_raw = raw.to_string();
        self.filename_edited = true;
        self.recompute_inference(rules);
    }

    /// Fill the filename from a probe only while the user has not edited it.
    /// Returns whether the field changed. A directory override is left alone.
    pub fn note_probe_filename(&mut self, hint: &str, rules: &[CategoryRule]) -> bool {
        if self.filename_edited {
            return false;
        }
        self.filename_raw = hint.to_string();
        self.recompute_inference(rules);
        true
    }

    pub fn note_category_pick(&mut self, id: Option<String>) {
        self.category_id = id.clone();
        self.category_explicit = id.is_some();
    }

    /// A non-empty directory is a manual override and sticks. Clearing
    /// the field drops the override so category routing can resume.
    pub fn note_dir_edit(&mut self, dir: &str) {
        let dir = dir.trim();
        if dir.is_empty() {
            self.dir_override = false;
            self.manual_dir.clear();
            return;
        }
        self.dir_override = true;
        self.manual_dir = dir.to_string();
    }

    /// Settings or rule edits may refresh an unaccepted preview. An
    /// explicit category or a manual directory is not replaced.
    pub fn refresh_rules(&mut self, rules: &[CategoryRule]) {
        self.recompute_inference(rules);
    }

    pub fn preview(&self, root: &Path, rules: &[CategoryRule]) -> DecisionPreview {
        let filename = util::sanitize_filename(&self.filename_raw);
        let filename_differs = filename != self.filename_raw;
        let dest_dir = if self.dir_override {
            self.manual_dir.clone()
        } else if self.use_category {
            match self
                .category_id
                .as_deref()
                .and_then(|id| rules.iter().find(|rule| rule.id == id))
            {
                Some(rule) => display_path(&root.join(&rule.folder)),
                None => display_path(root),
            }
        } else {
            display_path(root)
        };
        DecisionPreview {
            dest_dir,
            filename,
            filename_differs,
            category_id: self.category_id.clone(),
        }
    }

    pub fn decision(&self, root: &Path, rules: &[CategoryRule], start_paused: bool) -> UserDecision {
        let preview = self.preview(root, rules);
        UserDecision {
            dest_dir: preview.dest_dir,
            filename: preview.filename,
            start_paused,
        }
    }
}

pub fn category_index(rules: &[CategoryRule], id: Option<&str>) -> Option<usize> {
    let id = id?;
    rules.iter().position(|rule| rule.id == id)
}

/// Stable id for a quick-added folder: lower case, non-alphanumerics
/// collapsed to single hyphens. The folder text itself is the folder name.
pub fn category_id_from_folder(folder: &str) -> String {
    let mut id = String::new();
    let mut hyphen = false;
    for ch in folder.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            id.push(ch.to_ascii_lowercase());
            hyphen = false;
        } else if !hyphen && !id.is_empty() {
            id.push('-');
            hyphen = true;
        }
    }
    while id.ends_with('-') {
        id.pop();
    }
    id
}

fn parse_extensions(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| {
            if part.starts_with('.') {
                part.to_string()
            } else {
                format!(".{part}")
            }
        })
        .collect()
}

/// Validate the whole effective set after appending one rule.
///
/// The returned set is the normalized one `validate_categories` accepts.
/// On conflict nothing here is persisted; the caller keeps the previous set.
/// The new rule is inserted just before `other` when that rule exists.
pub fn quick_add_rules(
    existing: &[CategoryRule],
    folder: &str,
    extensions: &str,
) -> Result<Vec<CategoryRule>, String> {
    let folder = folder.trim();
    if folder.is_empty() {
        return Err("category folder name is empty".into());
    }
    let id = category_id_from_folder(folder);
    if id.is_empty() {
        return Err("category id derived from the folder is empty".into());
    }
    let rule = CategoryRule {
        id,
        folder: folder.to_string(),
        suffixes: parse_extensions(extensions),
    };
    let mut rules = existing.to_vec();
    if let Some(position) = rules.iter().position(|rule| rule.id == "other") {
        rules.insert(position, rule);
    } else {
        rules.push(rule);
    }
    validate_categories(&rules).map_err(|error| error.to_string())
}

/// Most-recent-first, duplicates removed, capped at [`RECENT_DIR_CAP`].
/// An empty directory does not change the list.
pub fn push_recent_dir(existing: &[String], dir: &str) -> Vec<String> {
    let dir = dir.trim();
    if dir.is_empty() {
        return existing.to_vec();
    }
    let mut out = Vec::with_capacity(RECENT_DIR_CAP.min(existing.len() + 1));
    out.push(dir.to_string());
    for item in existing {
        if item == dir {
            continue;
        }
        if out.len() == RECENT_DIR_CAP {
            break;
        }
        out.push(item.clone());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use usagi::category::default_categories;
    use usagi::handoff::HandoffStatus;

    fn intent(url: &str, filename: Option<&str>, size: Option<u64>) -> HandoffIntent {
        HandoffIntent {
            url: url.into(),
            method: "GET".into(),
            filename_hint: filename.map(str::to_string),
            size_hint: size,
            browser_download_id: "dl-1".into(),
            dest_dir: None,
        }
    }

    fn entry(caller: &str, tx: &str, at: i64, expired: bool) -> DiscoveryEntry {
        DiscoveryEntry {
            caller: caller.into(),
            tx: tx.into(),
            intent: Some(intent("https://example.com/file.bin", None, None)),
            created_at_ms: at,
            expires_at_ms: Some(at + 600_000),
            expired,
        }
    }

    #[test]
    fn queue_orders_and_dedupes_by_caller_and_tx() {
        let rows = queue_from_discovery(&[
            entry("firefox", "b", 30, false),
            entry("chrome", "b", 10, false),
            entry("chrome", "a", 20, false),
            entry("chrome", "b", 10, true),
            entry("chrome", "a", 5, false),
        ]);
        let keys: Vec<_> = rows
            .iter()
            .map(|row| (row.caller.as_str(), row.tx.as_str(), row.created_at_ms, row.expired))
            .collect();
        assert_eq!(
            keys,
            vec![
                ("chrome", "a", 5, false),
                ("chrome", "b", 10, false),
                ("firefox", "b", 30, false),
            ]
        );
        let skip = BTreeSet::from([("chrome".into(), "a".into())]);
        let next = next_live(&rows, &skip).unwrap();
        assert_eq!((next.caller.as_str(), next.tx.as_str()), ("chrome", "b"));
        let expired = vec![entry("chrome", "old", 1, true), entry("chrome", "new", 2, false)];
        let queued = queue_from_discovery(&expired);
        assert!(next_live(&queued, &BTreeSet::new())
            .unwrap()
            .tx
            .eq("new"));
    }

    #[test]
    fn reconcile_locks_expired_and_closes_when_the_row_is_gone() {
        let queue = vec![entry("chrome", "live", 1, false), entry("chrome", "old", 2, true)];
        assert_eq!(
            reconcile_front("chrome", "live", &queue),
            FrontUpdate::StillLive
        );
        assert_eq!(
            reconcile_front("chrome", "old", &queue),
            FrontUpdate::LockExpired
        );
        assert_eq!(
            reconcile_front("chrome", "gone", &queue),
            FrontUpdate::ClosedElsewhere
        );
    }

    #[test]
    fn query_must_still_be_prepared_before_a_transition() {
        assert_eq!(
            transition_gate(HandoffStatus::Prepared),
            TransitionGate::Proceed
        );
        assert_eq!(
            transition_gate(HandoffStatus::Expired),
            TransitionGate::LockExpired
        );
        for status in [
            HandoffStatus::Committed,
            HandoffStatus::Discarded,
            HandoffStatus::RecoveryRequired,
            HandoffStatus::Conflict,
        ] {
            assert_eq!(transition_gate(status), TransitionGate::AlreadyHandled);
        }
        assert!(commit_accepted(HandoffStatus::Committed, true));
        assert!(commit_accepted(HandoffStatus::RecoveryRequired, true));
        assert!(!commit_accepted(HandoffStatus::RecoveryRequired, false));
        assert!(!commit_accepted(HandoffStatus::Expired, false));
    }

    #[test]
    fn expiry_locks_submit_at_the_deadline() {
        assert!(!submit_locked(1_000, Some(2_000)));
        assert!(submit_locked(2_000, Some(2_000)));
        assert!(submit_locked(2_001, Some(2_000)));
        assert!(!submit_locked(9_000, None));
        assert_eq!(countdown_seconds(1_000, Some(65_000)), 64);
        assert_eq!(countdown_seconds(65_000, Some(65_000)), 0);
        assert_eq!(format_countdown(64), "1:04");
    }

    #[test]
    fn decision_covers_category_and_manual_override() {
        let rules = default_categories();
        let root = Path::new(r"C:\Downloads");
        let mut on = DialogDraft::initial(true, "song.mp3", &rules);
        let download = on.decision(root, &rules, false);
        assert_eq!(download.dest_dir, display_path(&root.join("Music")));
        assert_eq!(download.filename, "song.mp3");
        assert!(!download.start_paused);

        on.note_dir_edit(r"D:\Manual");
        let overridden = on.decision(root, &rules, false);
        assert_eq!(overridden.dest_dir, r"D:\Manual");

        let mut off = DialogDraft::initial(false, "song.mp3", &rules);
        let root_only = off.decision(root, &rules, true);
        assert_eq!(root_only.dest_dir, display_path(root));
        assert!(root_only.start_paused);
        assert_ne!(root_only.dest_dir, display_path(&root.join("Music")));

        off.note_dir_edit(r"D:\Manual");
        let off_override = off.decision(root, &rules, true);
        assert_eq!(off_override.dest_dir, r"D:\Manual");
    }

    #[test]
    fn filename_edits_recompute_until_a_pick_or_override_sticks() {
        let rules = default_categories();
        let root = Path::new(r"C:\Downloads");
        let mut draft = DialogDraft::initial(true, "song.mp3", &rules);
        assert_eq!(draft.category_id.as_deref(), Some("music"));

        draft.note_filename_edit("photo.png", &rules);
        assert_eq!(draft.category_id.as_deref(), Some("images"));
        assert_eq!(
            draft.preview(root, &rules).dest_dir,
            display_path(&root.join("Images"))
        );

        draft.note_category_pick(Some("videos".into()));
        draft.note_filename_edit("notes.pdf", &rules);
        assert_eq!(draft.category_id.as_deref(), Some("videos"));
        assert_eq!(
            draft.preview(root, &rules).dest_dir,
            display_path(&root.join("Videos"))
        );

        draft.note_dir_edit(r"D:\keep");
        draft.note_filename_edit("clip.mkv", &rules);
        assert_eq!(draft.category_id.as_deref(), Some("videos"));
        assert_eq!(draft.preview(root, &rules).dest_dir, r"D:\keep");

        let mut inferred = DialogDraft::initial(true, "song.mp3", &rules);
        inferred.note_dir_edit(r"D:\keep");
        inferred.note_filename_edit("photo.png", &rules);
        assert_eq!(inferred.category_id.as_deref(), Some("music"));
        assert_eq!(inferred.manual_dir, r"D:\keep");

        assert!(!inferred.note_probe_filename("from-server.bin", &rules));
        assert!(inferred.filename_edited);
        inferred.filename_edited = false;
        assert!(inferred.note_probe_filename("from-server.bin", &rules));
        assert_eq!(inferred.filename_raw, "from-server.bin");
        assert_eq!(inferred.manual_dir, r"D:\keep");
        assert_eq!(inferred.category_id.as_deref(), Some("music"));

        let mut fresh = DialogDraft::initial(true, "song.mp3", &rules);
        assert!(fresh.note_probe_filename("clip.mkv", &rules));
        assert_eq!(fresh.category_id.as_deref(), Some("videos"));

        let mut sticky = DialogDraft::initial(true, "song.mp3", &rules);
        sticky.note_category_pick(Some("archives".into()));
        sticky.refresh_rules(&rules);
        assert_eq!(sticky.category_id.as_deref(), Some("archives"));

        let mut open = DialogDraft::initial(true, "song.mp3", &rules);
        let only_images = vec![CategoryRule {
            id: "images".into(),
            folder: "Images".into(),
            suffixes: vec![".mp3".into(), ".png".into()],
        }];
        open.refresh_rules(&only_images);
        assert_eq!(open.category_id.as_deref(), Some("images"));

        let dirty = DialogDraft::initial(true, "a<b>.mp3", &rules);
        let preview = dirty.preview(root, &rules);
        assert_eq!(preview.filename, "a_b_.mp3");
        assert!(preview.filename_differs);
    }

    #[test]
    fn quick_add_reports_a_suffix_conflict_and_keeps_the_normalized_set() {
        let rules = default_categories();
        let conflict = quick_add_rules(&rules, "Extra", "pdf").unwrap_err();
        assert!(conflict.contains(".pdf"), "{conflict}");
        assert!(quick_add_rules(&rules, "Documents", "epub")
            .unwrap_err()
            .contains("duplicated"));
        let added = quick_add_rules(&rules, "Ebooks", "cbz, .azw3").unwrap();
        assert_eq!(rules.len(), default_categories().len());
        let ebooks = added.iter().find(|rule| rule.id == "ebooks").unwrap();
        assert_eq!(ebooks.folder, "Ebooks");
        assert_eq!(ebooks.suffixes, vec![".cbz".to_string(), ".azw3".to_string()]);
        assert_eq!(added.iter().position(|rule| rule.id == "ebooks"), Some(added.len() - 2));
        assert_eq!(added.last().unwrap().id, "other");
    }

    #[test]
    fn recent_dirs_are_newest_first_deduped_and_capped() {
        let mut dirs = Vec::new();
        dirs = push_recent_dir(&dirs, r"C:\a");
        dirs = push_recent_dir(&dirs, r"C:\b");
        assert_eq!(dirs, vec![r"C:\b".to_string(), r"C:\a".to_string()]);
        dirs = push_recent_dir(&dirs, r"C:\a");
        assert_eq!(dirs, vec![r"C:\a".to_string(), r"C:\b".to_string()]);
        dirs = push_recent_dir(&dirs, "  ");
        assert_eq!(dirs.len(), 2);
        for index in 0..10 {
            dirs = push_recent_dir(&dirs, &format!(r"C:\d{index}"));
        }
        assert_eq!(dirs.len(), RECENT_DIR_CAP);
        assert_eq!(dirs[0], r"C:\d9");
        assert!(!dirs.iter().any(|dir| dir == r"C:\a"));
    }

    #[test]
    fn size_line_names_browser_probe_or_unknown() {
        assert_eq!(
            size_view(Some(10), None).provenance,
            SizeProvenance::FromBrowser
        );
        assert_eq!(
            size_view(Some(10), Some(Some(10))).provenance,
            SizeProvenance::Probed
        );
        let differs = size_view(Some(10), Some(Some(12)));
        assert_eq!(differs.provenance, SizeProvenance::ProbedDiffers);
        assert_eq!(differs.bytes, Some(12));
        assert_eq!(size_view(None, None).provenance, SizeProvenance::Unknown);
        assert_eq!(
            size_view(Some(10), Some(None)).provenance,
            SizeProvenance::FromBrowser
        );
    }
}
