//! IDM-parity quick-add draft (A5). Pure model for the reviewed intake
//! dialog: validation, filename suggestion, duplicate detection and the
//! admission request builder. No Slint dependency so both GUI compile
//! modes can unit-test it. GA3: `integration_tx` is never set here — manual
//! intake is not a browser transaction. GA4: nothing in this module
//! touches the network; the metadata preview lives in the session layer
//! and uses `NetStack::probe` only.

use std::path::PathBuf;

use usagi::config::TransportPref;
use usagi::engine::{AddRequest, TaskSnapshot};
use usagi::hash::ExpectedHash;
use usagi::net;
use usagi::util;

/// One editable quick-add draft. Plain values mirror the Slint fields;
/// the session layer syncs them on every edit.
#[derive(Clone, Debug)]
pub struct Draft {
    pub url: String,
    /// Suggested name, prefilled from the URL and editable. Empty means
    /// "let the engine decide" (probe hint, then URL name).
    pub filename: String,
    pub dest_dir: String,
    /// G2: only an explicit user choice (typed or browsed) may pin the
    /// destination; an untouched field leaves routing to the engine.
    pub dest_explicit: bool,
    pub note: String,
    /// 0 = engine default (`settings.segments_per_task`).
    pub segments: u32,
    pub transport_index: i32,
    pub hash_spec: String,
    /// DEC2: opt-in, default off.
    pub show_details: bool,
    /// What to take when the link is a playlist.
    pub media: Option<usagi::media::MediaChoice>,
}

impl Default for Draft {
    fn default() -> Self {
        Draft {
            url: String::new(),
            filename: String::new(),
            dest_dir: String::new(),
            dest_explicit: false,
            note: String::new(),
            segments: 0,
            transport_index: 0,
            hash_spec: String::new(),
            show_details: false,
            media: None,
        }
    }
}

/// Same index mapping as the advanced Add form (single source of truth).
pub fn transport_from_index(i: i32) -> TransportPref {
    match i {
        1 => TransportPref::PreferHttp3,
        2 => TransportPref::Http3Only,
        3 => TransportPref::NoHttp3,
        _ => TransportPref::Auto,
    }
}

/// Engine-grade URL validation, error flattened for display.
pub fn validate_url(url: &str) -> Result<(), String> {
    net::stack::validate(url)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Canonical key for duplicate detection: the engine-validated URL with
/// the fragment dropped. The `url` crate already normalises scheme/host
/// case, default ports and dot segments, so equal keys mean the same
/// resource. `None` for invalid input (nothing to compare yet).
pub fn duplicate_key(url: &str) -> Option<String> {
    let mut parsed = net::stack::validate(url).ok()?;
    parsed.set_fragment(None);
    Some(parsed.into())
}

/// Best-effort filename suggestion from the URL path, using the engine's
/// own decoder/sanitiser. A suggestion only — the final name is known
/// after the probe unless the user keeps an explicit override.
pub fn suggest_filename(url: &str) -> Option<String> {
    let parsed = net::stack::validate(url).ok()?;
    util::filename_from_url(&parsed)
}

/// Existing tasks pointing at the same resource, in list order. Detection
/// is by canonical URL only; the engine's conflict policy still owns the
/// on-disk filename outcome at admission.
pub fn find_duplicates<'a>(url: &str, snapshots: &'a [TaskSnapshot]) -> Vec<&'a TaskSnapshot> {
    let Some(key) = duplicate_key(url) else {
        return Vec::new();
    };
    snapshots
        .iter()
        .filter(|s| duplicate_key(&s.url).as_deref() == Some(key.as_str()))
        .collect()
}

/// Outcome of the in-dialog duplicate review. `AddAnother` and
/// `FreshRestart` both admit one new task and never touch the existing
/// task or its partial file; they differ only in the user's stated
/// intent, which the review UI records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DuplicateDecision {
    ShowExisting(u64),
    AddAnother,
    FreshRestart,
    Cancel,
}

impl DuplicateDecision {
    pub fn admits_new_task(self) -> bool {
        matches!(
            self,
            DuplicateDecision::AddAnother | DuplicateDecision::FreshRestart
        )
    }
}

/// Build the admission request from a reviewed draft. `start_paused`
/// implements Later (GA3: paused only, no queue association in 0.4.0).
/// Errors keep the dialog open with the draft intact.
pub fn admission_request(
    draft: &Draft,
    start_paused: bool,
    filename_explicit: bool,
) -> Result<AddRequest, String> {
    let url = draft.url.trim();
    validate_url(url)?;
    let mut req = AddRequest::new(url);
    // An untouched suggestion is the URL basename. Leaving filename
    // unset lets the probe apply Content-Disposition. A name the user
    // typed is explicit and stays.
    if filename_explicit {
        let name = draft.filename.trim();
        if !name.is_empty() {
            req = req.filename(name);
        }
    }
    let dir = draft.dest_dir.trim();
    if draft.dest_explicit && !dir.is_empty() {
        req = req.dest_dir(PathBuf::from(dir));
    }
    if draft.segments > 0 {
        req = req.segments(draft.segments);
    }
    let hash = draft.hash_spec.trim();
    if !hash.is_empty() {
        req = req.expected_hash(ExpectedHash::parse(hash).map_err(|e| e.to_string())?);
    }
    req = req
        .transport_pref(transport_from_index(draft.transport_index))
        .start_paused(start_paused)
        .note(draft.note.trim());
    req.media = draft.media.clone();
    Ok(req)
}

#[cfg(test)]
mod tests {
    use super::*;
    use usagi::store::records::{TaskState, TransportSummary};

    fn snapshot(id: u64, url: &str, state: TaskState) -> TaskSnapshot {
        TaskSnapshot {
            id,
            url: url.into(),
            filename: "a.bin".into(),
            dest_dir: "D:/Downloads".into(),
            state,
            state_label: state.label().into(),
            total_size: None,
            received: 0,
            fraction: None,
            speed_bps: 0.0,
            avg_speed_bps: 0.0,
            eta_secs: f64::INFINITY,
            segments_done: 0,
            segments_total: 1,
            active_requests: 0,
            error: None,
            retry_in: None,
            transport: None,
            transport_summary: TransportSummary::Unknown,
            paths: Vec::new(),
            created_at: 0,
            started_at: None,
            finished_at: None,
            final_path: String::new(),
            expected_hash: None,
            computed_hash: None,
            attempts: 1,
            segment_retry: None,
            verify_bps: 0.0,
            accept_ranges: false,
            ranges_observed: false,
        }
    }

    #[test]
    fn validation_matches_engine_rules() {
        assert!(validate_url("https://example.test/a.bin").is_ok());
        assert!(validate_url("  http://example.test/a.bin  ").is_ok());
        assert!(validate_url("").is_err());
        assert!(validate_url("ftp://example.test/a.bin").is_err());
        assert!(validate_url("not a url").is_err());
    }

    #[test]
    fn duplicate_key_normalises_and_drops_fragment() {
        let a = duplicate_key("HTTPS://Example.TEST:443/dir/../a.bin#frag").unwrap();
        let b = duplicate_key("https://example.test/a.bin").unwrap();
        assert_eq!(a, b);
        assert_ne!(duplicate_key("https://example.test/a.bin?v=2").unwrap(), b);
        assert!(duplicate_key("ftp://example.test/a.bin").is_none());
        assert!(duplicate_key("").is_none());
    }

    #[test]
    fn suggestion_decodes_sanitises_and_declines_bare_hosts() {
        assert_eq!(
            suggest_filename("https://example.test/files/my%20app.bin").as_deref(),
            Some("my app.bin")
        );
        assert_eq!(
            suggest_filename("https://example.test/a/b/../c.bin").as_deref(),
            Some("c.bin")
        );
        assert!(suggest_filename("https://example.test/").is_none());
        assert!(suggest_filename("https://example.test/download").is_none());
        assert!(suggest_filename("nonsense").is_none());
    }

    #[test]
    fn duplicates_match_by_canonical_url_in_list_order() {
        let snaps = vec![
            snapshot(7, "https://example.test/a.bin", TaskState::Completed),
            snapshot(9, "https://example.test/other.bin", TaskState::Paused),
            snapshot(12, "HTTPS://Example.test/a.bin#x", TaskState::Failed),
        ];
        let dups = find_duplicates("https://example.test/a.bin", &snaps);
        assert_eq!(dups.iter().map(|s| s.id).collect::<Vec<_>>(), vec![7, 12]);
        assert!(find_duplicates("https://example.test/new.bin", &snaps).is_empty());
        assert!(find_duplicates("garbage", &snaps).is_empty());
    }

    #[test]
    fn later_commits_paused_and_start_commits_queued() {
        let mut draft = Draft::default();
        draft.url = "https://example.test/a.bin".into();
        let later = admission_request(&draft, true, false).unwrap();
        assert!(later.start_paused);
        let start = admission_request(&draft, false, false).unwrap();
        assert!(!start.start_paused);
        // GA3: manual intake never carries a integration transaction.
        assert!(later.integration_tx.is_none());
        assert!(start.integration_tx.is_none());
    }

    #[test]
    fn untouched_draft_leaves_routing_and_name_to_engine() {
        let mut draft = Draft::default();
        draft.url = "https://example.test/a.bin".into();
        draft.dest_dir = "D:/Downloads".into(); // present but not explicit
        draft.filename = "gDHSHcqJ".into();
        let req = admission_request(&draft, false, false).unwrap();
        assert!(req.dest_dir.is_none());
        assert!(req.filename.is_none());
        assert!(req.segments.is_none());
        assert!(req.expected_hash.is_none());
        assert_eq!(req.transport_pref, Some(TransportPref::Auto));
    }

    #[test]
    fn explicit_choices_are_carried_verbatim() {
        let mut draft = Draft::default();
        draft.url = " https://example.test/a.bin ".into();
        draft.filename = "  keep-me.bin  ".into();
        draft.dest_dir = " D:/Elsewhere ".into();
        draft.dest_explicit = true;
        draft.segments = 4;
        draft.transport_index = 2;
        draft.hash_spec = format!("sha256:{}", "ab".repeat(32));
        draft.note = " from the quick dialog ".into();
        let req = admission_request(&draft, false, true).unwrap();
        assert_eq!(req.url, "https://example.test/a.bin");
        assert_eq!(req.filename.as_deref(), Some("keep-me.bin"));
        assert_eq!(req.dest_dir, Some(PathBuf::from("D:/Elsewhere")));
        assert_eq!(req.segments, Some(4));
        assert_eq!(req.transport_pref, Some(TransportPref::Http3Only));
        assert!(req.expected_hash.is_some());
        assert_eq!(req.note, "from the quick dialog");
    }

    #[test]
    fn bad_input_keeps_errors_displayable() {
        let mut draft = Draft::default();
        assert!(admission_request(&draft, false, false).is_err());
        draft.url = "https://example.test/a.bin".into();
        draft.hash_spec = "sha256:zz".into();
        let err = admission_request(&draft, false, false).unwrap_err();
        assert!(!err.is_empty());
    }

    #[test]
    fn review_decisions_admit_only_new_task_variants() {
        assert!(DuplicateDecision::AddAnother.admits_new_task());
        assert!(DuplicateDecision::FreshRestart.admits_new_task());
        assert!(!DuplicateDecision::ShowExisting(7).admits_new_task());
        assert!(!DuplicateDecision::Cancel.admits_new_task());
    }

    #[test]
    fn show_details_defaults_off() {
        assert!(!Draft::default().show_details);
    }
}
