//! IDM-parity batch generation (A6). Pure model: one `*` wildcard expanded
//! over an integer inclusive range (with zero-pad width) or a same-case
//! ASCII letter range. Whole-plan validation happens here before any task
//! exists: reverse ranges, multiple/missing wildcards, invalid URLs and
//! overflow past the candidate cap are errors, never partial expansions.
//! GA4: nothing in this module touches the network, extracts credentials
//! or guesses metadata; query strings are preserved verbatim. The literal
//! multi-URL Add path is separate and never reinterprets `*`.

use super::draft;

/// Hard expansion cap. A plan that would exceed it is an error, not a
/// silently truncated batch.
pub const MAX_CANDIDATES: usize = 10_000;

/// Review list cap. The preview shows at most this many rows plus the
/// first/second/last URLs and the exact total; larger batches need an
/// explicit acknowledgment in the session layer before submission.
pub const PREVIEW_CAP: usize = 100;

/// An inclusive expansion range. Numbers carry the zero-pad width (0 =
/// natural width); letters are same-case ASCII only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Range {
    Numbers { start: i64, end: i64, width: usize },
    Letters { start: u8, end: u8 },
}

impl Range {
    pub fn count(&self) -> u64 {
        match self {
            Range::Numbers { start, end, .. } => (*end as i128 - *start as i128 + 1) as u64,
            Range::Letters { start, end } => *end as u64 - *start as u64 + 1,
        }
    }

    fn value(&self, i: u64) -> String {
        match self {
            Range::Numbers { start, width, .. } => {
                let n = *start as i128 + i as i128;
                format!("{n:0width$}")
            }
            Range::Letters { start, .. } => char::from(*start + i as u8).to_string(),
        }
    }
}

/// Parse `start..end` (inclusive). Both sides integers → numeric range with
/// the given zero-pad width; both sides single same-case ASCII letters →
/// letter range. Reverse ranges, mixed kinds/case and unparseable numbers
/// are errors.
pub fn parse_range(text: &str, width: usize) -> Result<Range, String> {
    let (a, b) = text
        .split_once("..")
        .ok_or_else(|| "range must look like 1..100 or A..Z".to_string())?;
    let (a, b) = (a.trim(), b.trim());
    if let (Ok(start), Ok(end)) = (a.parse::<i64>(), b.parse::<i64>()) {
        if start > end {
            return Err("the range runs backwards (start is after end)".into());
        }
        return Ok(Range::Numbers { start, end, width });
    }
    let letter = |s: &str| -> Option<u8> {
        let bytes = s.as_bytes();
        if bytes.len() == 1 && bytes[0].is_ascii_alphabetic() {
            Some(bytes[0])
        } else {
            None
        }
    };
    match (letter(a), letter(b)) {
        (Some(start), Some(end)) => {
            if start.is_ascii_lowercase() != end.is_ascii_lowercase() {
                return Err("letter ranges must stay in one case (A..Z or a..z)".into());
            }
            if start > end {
                return Err("the range runs backwards (start is after end)".into());
            }
            Ok(Range::Letters { start, end })
        }
        _ => Err("range must be two integers (1..100) or two same-case letters (A..Z)".into()),
    }
}

/// A fully validated expansion. Every URL passed engine-grade validation
/// before the plan exists, so submission never discovers an invalid
/// candidate halfway through.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub urls: Vec<String>,
}

/// Expand the pattern over the range, validating the whole plan. Exactly
/// one `*` is required; the substitution is textual so query strings and
/// every other character survive verbatim. Credential-bearing URLs are
/// rejected: the generator never extracts or guesses authentication.
pub fn expand(pattern: &str, range: &Range) -> Result<Plan, String> {
    let stars = pattern.matches('*').count();
    if stars == 0 {
        return Err("the URL pattern needs exactly one * wildcard".into());
    }
    if stars > 1 {
        return Err("only one * wildcard is supported".into());
    }
    if range.count() > MAX_CANDIDATES as u64 {
        return Err(format!(
            "the range expands to {} URLs; the limit is {MAX_CANDIDATES}",
            range.count()
        ));
    }
    let (prefix, suffix) = pattern.split_once('*').expect("one star");
    let mut urls = Vec::with_capacity(range.count() as usize);
    for i in 0..range.count() {
        let candidate = format!("{prefix}{}{suffix}", range.value(i));
        draft::validate_url(&candidate)
            .map_err(|e| format!("candidate {} is not a valid URL: {e}", i + 1))?;
        let parsed = url::Url::parse(&candidate).map_err(|e| e.to_string())?;
        if !parsed.username().is_empty() || parsed.password().is_some() {
            return Err("credentials in URLs are not supported by the batch generator".into());
        }
        urls.push(candidate);
    }
    Ok(Plan { urls })
}

/// What the review shows without network: the exact total, the first /
/// second / last URLs and at most `PREVIEW_CAP` rows.
#[derive(Clone, Debug, Default)]
pub struct Preview {
    pub total: usize,
    pub first: Option<String>,
    pub second: Option<String>,
    pub last: Option<String>,
    pub rows: Vec<String>,
}

pub fn preview(plan: &Plan) -> Preview {
    let urls = &plan.urls;
    Preview {
        total: urls.len(),
        first: urls.first().cloned(),
        second: urls.get(1).cloned(),
        last: urls.last().cloned(),
        rows: urls.iter().take(PREVIEW_CAP).cloned().collect(),
    }
}

/// One submission item. `dest` pins an explicit destination (None leaves
/// routing to the engine); `skip` is the reviewed duplicate policy outcome
/// for this exact URL.
#[derive(Clone, Debug)]
pub struct Item {
    pub url: String,
    pub dest: Option<String>,
    pub skip: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub url: String,
    pub error: String,
}

/// Per-item submission outcome: every accepted task id (lossless u64),
/// every failure with its real error, and every URL the duplicate policy
/// skipped. Never a bare count.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub accepted: Vec<(String, u64)>,
    pub failed: Vec<Failure>,
    pub skipped: Vec<String>,
}

/// Submit a validated plan item by item. A failing item never aborts the
/// rest; its error is recorded against its exact URL. `add` is the durable
/// admission call (the engine in production).
pub fn submit(items: &[Item], mut add: impl FnMut(&Item) -> Result<u64, String>) -> Report {
    let mut report = Report::default();
    for item in items {
        if item.skip {
            report.skipped.push(item.url.clone());
            continue;
        }
        match add(item) {
            Ok(id) => report.accepted.push((item.url.clone(), id)),
            Err(error) => report.failed.push(Failure {
                url: item.url.clone(),
                error,
            }),
        }
    }
    report
}

impl Report {
    /// Fold a retry of only the previously failed items into this report.
    /// Accepted ids are never re-added or duplicated; still-failing items
    /// keep their place with the new error.
    pub fn merge_retry(&mut self, retry: Report) {
        for (url, id) in retry.accepted {
            self.failed.retain(|f| f.url != url);
            self.accepted.push((url, id));
        }
        for failure in retry.failed {
            if let Some(slot) = self.failed.iter_mut().find(|f| f.url == failure.url) {
                slot.error = failure.error;
            }
        }
    }

    /// The unresolved items to retry: exactly the failed URLs, never the
    /// accepted or skipped ones.
    pub fn unresolved(&self) -> Vec<String> {
        self.failed.iter().map(|f| f.url.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(start: i64, end: i64, width: usize) -> Range {
        Range::Numbers { start, end, width }
    }

    #[test]
    fn numeric_width_and_leading_zeros() {
        let plan = expand("https://a.test/f*.bin", &numbers(1, 3, 3)).unwrap();
        assert_eq!(
            plan.urls,
            vec![
                "https://a.test/f001.bin",
                "https://a.test/f002.bin",
                "https://a.test/f003.bin"
            ]
        );
        // Width never truncates a number that outgrows it.
        let plan = expand("https://a.test/f*.bin", &numbers(98, 102, 2)).unwrap();
        assert_eq!(plan.urls[2], "https://a.test/f100.bin");
        assert_eq!(plan.urls.len(), 5);
        // Width 0 keeps the natural spelling.
        let plan = expand("https://a.test/f*.bin", &numbers(7, 9, 0)).unwrap();
        assert_eq!(plan.urls[0], "https://a.test/f7.bin");
    }

    #[test]
    fn zero_to_hundred_is_inclusive_with_exact_preview() {
        let plan = expand("https://a.test/p*.html", &numbers(0, 100, 0)).unwrap();
        assert_eq!(plan.urls.len(), 101);
        let p = preview(&plan);
        assert_eq!(p.total, 101);
        assert_eq!(p.first.as_deref(), Some("https://a.test/p0.html"));
        assert_eq!(p.second.as_deref(), Some("https://a.test/p1.html"));
        assert_eq!(p.last.as_deref(), Some("https://a.test/p100.html"));
        assert_eq!(p.rows.len(), PREVIEW_CAP);
    }

    #[test]
    fn letter_ranges_both_cases() {
        let plan = expand("https://a.test/v*.mp4", &parse_range("A..Z", 0).unwrap()).unwrap();
        assert_eq!(plan.urls.len(), 26);
        assert_eq!(plan.urls[0], "https://a.test/vA.mp4");
        assert_eq!(plan.urls[25], "https://a.test/vZ.mp4");
        let plan = expand("https://a.test/v*.mp4", &parse_range("a..c", 0).unwrap()).unwrap();
        assert_eq!(
            plan.urls,
            vec![
                "https://a.test/va.mp4",
                "https://a.test/vb.mp4",
                "https://a.test/vc.mp4"
            ]
        );
    }

    #[test]
    fn ten_thousand_boundary_and_overflow() {
        let plan = expand("https://a.test/x*.bin", &numbers(0, 9_999, 0)).unwrap();
        assert_eq!(plan.urls.len(), MAX_CANDIDATES);
        let err = expand("https://a.test/x*.bin", &numbers(0, 10_000, 0)).unwrap_err();
        assert!(err.contains("10000") || err.contains("10,000") || err.contains("limit"));
        // Overflow is an error before any allocation of candidates.
        let err = expand("https://a.test/x*.bin", &numbers(0, i64::MAX, 0)).unwrap_err();
        assert!(err.contains("limit"));
    }

    #[test]
    fn reverse_mixed_and_malformed_ranges_are_errors() {
        assert!(parse_range("5..1", 0).is_err());
        assert!(parse_range("Z..A", 0).is_err());
        assert!(parse_range("A..z", 0).is_err());
        assert!(parse_range("a..Z", 0).is_err());
        assert!(parse_range("1..Z", 0).is_err());
        assert!(parse_range("AA..ZZ", 0).is_err());
        assert!(parse_range("1", 0).is_err());
        assert!(parse_range("1..2..3", 0).is_err());
        assert!(parse_range("99999999999999999999..100000000000000000000", 0).is_err());
        assert!(parse_range("é..z", 0).is_err());
    }

    #[test]
    fn wildcard_count_is_enforced() {
        let r = numbers(1, 2, 0);
        assert!(expand("https://a.test/plain.bin", &r).is_err());
        assert!(expand("https://a.test/*/*.bin", &r).is_err());
        assert!(expand("", &r).is_err());
    }

    #[test]
    fn invalid_candidates_fail_the_whole_plan() {
        // Unsupported scheme: every candidate is invalid, nothing is built.
        assert!(expand("ftp://a.test/f*.bin", &numbers(1, 3, 0)).is_err());
        // Not a URL at all.
        assert!(expand("notaurl*", &numbers(1, 3, 0)).is_err());
        // A star in the scheme position cannot produce an eligible scheme.
        assert!(expand("*://a.test/file.bin", &numbers(1, 3, 0)).is_err());
    }

    #[test]
    fn query_strings_survive_verbatim() {
        let plan = expand(
            "https://a.test/f*.bin?token=abc&part=1#frag",
            &numbers(1, 2, 0),
        )
        .unwrap();
        assert_eq!(
            plan.urls,
            vec![
                "https://a.test/f1.bin?token=abc&part=1#frag",
                "https://a.test/f2.bin?token=abc&part=1#frag"
            ]
        );
    }

    #[test]
    fn credentials_are_rejected_not_extracted() {
        assert!(expand("https://user:pass@a.test/f*.bin", &numbers(1, 2, 0)).is_err());
        assert!(expand("https://user@a.test/f*.bin", &numbers(1, 2, 0)).is_err());
    }

    #[test]
    fn preview_caps_rows_but_keeps_exact_total() {
        let plan = expand("https://a.test/x*.bin", &numbers(0, 9_999, 0)).unwrap();
        let p = preview(&plan);
        assert_eq!(p.total, 10_000);
        assert_eq!(p.rows.len(), PREVIEW_CAP);
        assert_eq!(p.first.as_deref(), Some("https://a.test/x0.bin"));
        assert_eq!(p.second.as_deref(), Some("https://a.test/x1.bin"));
        assert_eq!(p.last.as_deref(), Some("https://a.test/x9999.bin"));
        let empty = preview(&Plan::default());
        assert_eq!(empty.total, 0);
        assert!(empty.first.is_none() && empty.last.is_none());
    }

    fn item(url: &str) -> Item {
        Item {
            url: url.into(),
            dest: None,
            skip: false,
        }
    }

    #[test]
    fn partial_failure_reports_exact_accepted_ids() {
        let items = vec![
            item("https://a.test/1.bin"),
            item("https://a.test/2.bin"),
            item("https://a.test/3.bin"),
        ];
        let report = submit(&items, |it| {
            if it.url.ends_with("2.bin") {
                Err("disk full".into())
            } else {
                Ok(if it.url.ends_with("1.bin") { 7 } else { 9 })
            }
        });
        assert_eq!(
            report.accepted,
            vec![
                ("https://a.test/1.bin".to_string(), 7),
                ("https://a.test/3.bin".to_string(), 9)
            ]
        );
        assert_eq!(report.failed.len(), 1);
        assert_eq!(report.failed[0].url, "https://a.test/2.bin");
        assert_eq!(report.failed[0].error, "disk full");
        assert_eq!(report.unresolved(), vec!["https://a.test/2.bin"]);
    }

    #[test]
    fn retry_touches_only_unresolved_and_never_duplicates() {
        let items = vec![
            item("https://a.test/1.bin"),
            item("https://a.test/2.bin"),
            item("https://a.test/3.bin"),
        ];
        let mut report = submit(&items, |it| {
            if it.url.ends_with("2.bin") {
                Err("locked".into())
            } else {
                Ok(100)
            }
        });
        let mut calls: Vec<String> = Vec::new();
        let retry_items: Vec<Item> = report
            .unresolved()
            .into_iter()
            .map(|url| Item {
                url,
                dest: None,
                skip: false,
            })
            .collect();
        let retry = submit(&retry_items, |it| {
            calls.push(it.url.clone());
            Ok(200)
        });
        report.merge_retry(retry);
        assert_eq!(
            calls,
            vec!["https://a.test/2.bin"],
            "retry re-added accepted items"
        );
        assert_eq!(report.accepted.len(), 3);
        assert!(report.failed.is_empty());
        assert_eq!(
            report.accepted[2],
            ("https://a.test/2.bin".to_string(), 200)
        );
    }

    #[test]
    fn skip_policy_is_per_item_and_reported() {
        let items = vec![
            Item {
                url: "https://a.test/1.bin".into(),
                dest: None,
                skip: true,
            },
            item("https://a.test/2.bin"),
        ];
        let report = submit(&items, |_| Ok(5));
        assert_eq!(report.skipped, vec!["https://a.test/1.bin"]);
        assert_eq!(report.accepted.len(), 1);
        assert!(report.failed.is_empty());
    }

    #[test]
    fn failed_retry_keeps_error_and_place() {
        let mut report = Report {
            accepted: vec![("https://a.test/1.bin".into(), 1)],
            failed: vec![Failure {
                url: "https://a.test/2.bin".into(),
                error: "old".into(),
            }],
            skipped: vec![],
        };
        report.merge_retry(Report {
            failed: vec![Failure {
                url: "https://a.test/2.bin".into(),
                error: "new".into(),
            }],
            ..Report::default()
        });
        assert_eq!(report.accepted.len(), 1);
        assert_eq!(report.failed.len(), 1);
        assert_eq!(report.failed[0].error, "new");
    }
}
