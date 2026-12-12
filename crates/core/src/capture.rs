//! U4 capture rules: the browser extension sends facts, UDM decides.
//!
//! A verdict is [`CaptureAction::Capture`] (take it, the dialog stays shut),
//! [`CaptureAction::Ask`] (present the decision dialog) or
//! [`CaptureAction::Ignore`] (discard the offer; the browser cancelled it
//! for integration, so nobody else resumes it). Rules are evaluated in
//! stored order and the first match wins; the global `capture_enabled`
//! switch outranks every rule. The shapes mirror [`crate::category`]: a
//! stored set that no longer validates is dropped at load, never retried.

use crate::category;
use crate::config::Settings;
use crate::error::{Error, Result};
use crate::integration::{
    Coordinator, DiscoveryEntry, IntegrationIntent, IntegrationStatus, UserDecision,
};
use crate::paths::display;
use crate::util;
use serde::{Deserialize, Serialize};

/// What a matched verdict does with the offer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CaptureAction {
    Capture,
    #[default]
    Ask,
    Ignore,
}

/// One capture rule. All present predicates must match (AND); a rule
/// with no predicate would swallow every download and is rejected.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CaptureRule {
    pub id: String,
    pub action: CaptureAction,
    pub url_contains: Option<String>,
    /// Exact host, or `*.suffix` covering the apex and its subdomains
    /// (same wildcard shape as the extension-side exclusions).
    pub host: Option<String>,
    /// Filename suffix with or without the leading dot, case-insensitive.
    pub filename_suffix: Option<String>,
    /// Paired browser family: `chrome` or `firefox`.
    pub browser: Option<String>,
}

/// The facts a decision may use. `filename` is the intent's hint only —
/// a suffix rule must not fire on a name nobody sent.
#[derive(Clone, Copy, Debug)]
pub struct CaptureFacts<'a> {
    pub url: &'a str,
    pub filename: Option<&'a str>,
    pub browser: Option<&'a str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaptureVerdict {
    pub action: CaptureAction,
    /// The rule that decided, `None` for the global switch or the
    /// no-match fallback.
    pub rule_id: Option<String>,
}

/// The paired caller identity (`chrome:<id>` / `firefox:<id>`, freeze §6)
/// is the only trustworthy source of the browser family: a payload never
/// carries it.
pub fn browser_of_caller(caller: &str) -> Option<&str> {
    let (family, _ext) = caller.split_once(':')?;
    match family {
        "chrome" | "firefox" => Some(family),
        _ => None,
    }
}

/// Normalize and check one rule set: unique non-empty ids, at least one
/// predicate per rule, well-shaped predicate values. Returns the
/// normalized set (hosts, needles and suffixes lowercased, suffix with a
/// leading dot).
pub fn validate_capture_rules(rules: &[CaptureRule]) -> Result<Vec<CaptureRule>> {
    let mut out = Vec::with_capacity(rules.len());
    let mut seen: Vec<&str> = Vec::with_capacity(rules.len());
    for rule in rules {
        let id = rule.id.trim();
        if id.is_empty() {
            return Err(Error::Other("capture rule: empty id".into()));
        }
        if seen.contains(&id) {
            return Err(Error::Other(format!("capture rule: duplicate id `{id}`")));
        }
        seen.push(id);
        let mut url_contains = None;
        if let Some(needle) = &rule.url_contains {
            let needle = needle.trim().to_lowercase();
            if needle.is_empty() {
                return Err(Error::Other(format!(
                    "capture rule `{id}`: url_contains is blank"
                )));
            }
            url_contains = Some(needle);
        }
        let mut host = None;
        if let Some(pat) = &rule.host {
            let pat = pat.trim().to_lowercase();
            let bare = pat.strip_prefix("*.").unwrap_or(&pat);
            let has_char = pat.chars().any(|c| c.is_ascii_alphanumeric());
            let bad_shape = !has_char
                || bare.is_empty()
                || bare.contains('*')
                || bare.contains('/')
                || bare.contains('\\')
                || bare.contains('@')
                || bare.contains(':')
                || bare.chars().any(|c| c.is_whitespace());
            if bad_shape {
                return Err(Error::Other(format!(
                    "capture rule `{id}`: host `{pat}` is not a host or a *.suffix wildcard"
                )));
            }
            host = Some(pat);
        }
        let mut filename_suffix = None;
        if let Some(sfx) = &rule.filename_suffix {
            let sfx = sfx.trim().to_lowercase();
            if sfx.is_empty() || sfx.contains('/') || sfx.contains('\\') {
                return Err(Error::Other(format!(
                    "capture rule `{id}`: filename_suffix `{sfx}` is blank or holds a separator"
                )));
            }
            filename_suffix = Some(if sfx.starts_with('.') {
                sfx
            } else {
                format!(".{sfx}")
            });
        }
        let mut browser = None;
        if let Some(b) = &rule.browser {
            let b = b.trim().to_lowercase();
            if b != "chrome" && b != "firefox" {
                return Err(Error::Other(format!(
                    "capture rule `{id}`: browser must be chrome or firefox, got `{b}`"
                )));
            }
            browser = Some(b);
        }
        if url_contains.is_none()
            && host.is_none()
            && filename_suffix.is_none()
            && browser.is_none()
        {
            return Err(Error::Other(format!(
                "capture rule `{id}`: a rule needs at least one predicate"
            )));
        }
        out.push(CaptureRule {
            id: id.to_string(),
            action: rule.action,
            url_contains,
            host,
            filename_suffix,
            browser,
        });
    }
    Ok(out)
}

impl CaptureRule {
    /// Case-insensitive match on stored-shape or normalized-shape
    /// predicates (a hand-edited db row is matched as carefully as
    /// `apply_pair` output).
    pub fn matches(&self, facts: &CaptureFacts) -> bool {
        if let Some(needle) = self
            .url_contains
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if !facts.url.to_lowercase().contains(&needle.to_lowercase()) {
                return false;
            }
        }
        if let Some(pat) = self
            .host
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let pat = pat.to_lowercase();
            let Some(url_host) = url_host(facts.url) else {
                return false;
            };
            if let Some(apex) = pat.strip_prefix("*.") {
                let apex = apex.trim_end_matches('.');
                if apex.is_empty() {
                    return false;
                }
                if url_host != apex && !url_host.ends_with(&format!(".{apex}")) {
                    return false;
                }
            } else if url_host != pat {
                return false;
            }
        }
        if let Some(sfx) = self
            .filename_suffix
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let sfx = if sfx.starts_with('.') {
                sfx.to_lowercase()
            } else {
                format!(".{}", sfx.to_lowercase())
            };
            let Some(name) = facts.filename else {
                return false;
            };
            if !name.to_lowercase().ends_with(&sfx) {
                return false;
            }
        }
        if let Some(b) = self
            .browser
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let wanted = b.to_lowercase();
            if facts.browser.map(str::to_lowercase).as_deref() != Some(wanted.as_str()) {
                return false;
            }
        }
        true
    }
}

fn url_host(url: &str) -> Option<String> {
    url::Url::parse(url)
        .ok()?
        .host_str()
        .map(|h| h.to_lowercase())
}

/// Decide one offer. Extension facts in, verdict out — the GUI applies
/// the verdict, it never invents one.
pub fn decide(settings: &Settings, facts: &CaptureFacts) -> CaptureVerdict {
    if !settings.capture_enabled {
        return CaptureVerdict {
            action: CaptureAction::Ignore,
            rule_id: None,
        };
    }
    if let Some(rules) = settings.capture_rules.as_deref() {
        for rule in rules {
            if rule.matches(facts) {
                return CaptureVerdict {
                    action: rule.action,
                    rule_id: Some(rule.id.clone()),
                };
            }
        }
    }
    CaptureVerdict {
        action: if settings.ask_before_capture {
            CaptureAction::Ask
        } else {
            CaptureAction::Capture
        },
        rule_id: None,
    }
}

/// Filename the dialog would have pre-filled: the hint when usable,
/// otherwise the URL path segment. `None` when neither names a file.
pub fn intent_filename(intent: &IntegrationIntent) -> Option<String> {
    if let Some(hint) = intent
        .filename_hint
        .as_deref()
        .map(str::trim)
        .filter(|hint| !hint.is_empty())
    {
        return Some(hint.to_string());
    }
    url::Url::parse(&intent.url)
        .ok()
        .and_then(|parsed| util::filename_from_url(&parsed))
}

/// The facts a discovery row carries. The filename fact is the hint the
/// browser sent, never a name UDM derived: a suffix rule must not fire
/// on a name nobody reported.
pub fn facts_from_intent<'a>(intent: &'a IntegrationIntent, caller: &'a str) -> CaptureFacts<'a> {
    CaptureFacts {
        url: &intent.url,
        filename: intent
            .filename_hint
            .as_deref()
            .map(str::trim)
            .filter(|hint| !hint.is_empty()),
        browser: browser_of_caller(caller),
    }
}

/// Apply the verdicts to a discovery pass. `Ignore` discards the row,
/// `Capture` commits it with the dialog's own default decision, `Ask`
/// (and anything the core cannot complete — no nameable default, an
/// unattested row, a conflict, a failed call) passes the row through so
/// the dialog lane keeps working exactly as before. Expired notice rows
/// are never verdicted; they belong to the notice lane.
pub fn apply_verdicts(
    coordinator: &Coordinator,
    settings: &Settings,
    entries: &[DiscoveryEntry],
) -> Vec<DiscoveryEntry> {
    let mut kept = Vec::new();
    for entry in entries {
        if entry.expired {
            kept.push(entry.clone());
            continue;
        }
        let Some(intent) = entry.intent.as_ref() else {
            kept.push(entry.clone());
            continue;
        };
        let verdict = decide(settings, &facts_from_intent(intent, &entry.caller));
        let take = match verdict.action {
            CaptureAction::Ask => false,
            CaptureAction::Ignore => match coordinator.discard(&entry.caller, &entry.tx) {
                Ok(reply) => matches!(
                    reply.status,
                    IntegrationStatus::Discarded | IntegrationStatus::NotFound
                ),
                Err(_) => false,
            },
            CaptureAction::Capture => match default_decision(settings, intent) {
                Some(decision) => {
                    match coordinator.commit(&entry.caller, &entry.tx, true, Some(decision)) {
                        Ok(reply) => reply.status == IntegrationStatus::Committed,
                        Err(_) => false,
                    }
                }
                None => false,
            },
        };
        if !take {
            kept.push(entry.clone());
        }
    }
    kept
}

/// The decision an auto-capture stands in for: the dialog's own default
/// name and category-routed directory. `None` means no default exists —
/// the caller must keep the offer for the dialog instead of guessing.
pub fn default_decision(settings: &Settings, intent: &IntegrationIntent) -> Option<UserDecision> {
    let raw = intent_filename(intent)?;
    let filename = util::sanitize_filename(&raw);
    if filename.is_empty() {
        return None;
    }
    let root = settings.download_dir();
    let dest_dir = if settings.auto_categorize {
        let rules = settings.category_rules();
        match category::classify(&filename, &rules) {
            Some(rule) => root.join(&rule.folder),
            None => root,
        }
    } else {
        root
    };
    let mut decision = UserDecision {
        dest_dir: display(&dest_dir),
        filename,
        start_paused: false,
    };
    decision.validate_and_normalize().ok()?;
    Some(decision)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(id: &str, action: CaptureAction) -> CaptureRule {
        CaptureRule {
            id: id.to_string(),
            action,
            ..Default::default()
        }
    }

    #[test]
    fn action_serde_shape_is_the_settings_json_shape() {
        let json = r#"{"id":"a","action":"ignore","host":"Example.COM","filename_suffix":"zip"}"#;
        let parsed: CaptureRule = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.action, CaptureAction::Ignore);
        let out = validate_capture_rules(&[parsed]).unwrap();
        assert_eq!(out[0].host.as_deref(), Some("example.com"));
        assert_eq!(out[0].filename_suffix.as_deref(), Some(".zip"));
    }

    #[test]
    fn blank_optional_strings_are_not_predicates_for_matching() {
        // sanitize would have dropped this set; matching still refuses
        // to let a blank predicate silently pass or block.
        let mut r = rule("blankish", CaptureAction::Ignore);
        r.url_contains = Some(" ".into());
        let facts = CaptureFacts {
            url: "https://example.com/a",
            filename: None,
            browser: None,
        };
        assert!(r.matches(&facts), "a blank needle is skipped");
    }
}
