//! Settings > General > "When a download finishes" > "Show a Windows
//! notification".
//!
//! Each refresh collects the downloads that finished and the ones that
//! failed for good (no automatic retry pending), and turns them into at most
//! two notifications: one for the finished files, one for the failed ones.
//! A batch of fifty files finishing together is one notification, not fifty.
//!
//! The text is built here and is platform-neutral. It is shown as a toast
//! that stays in Action Center ([`crate::toast`]); the tray balloon
//! ([`crate::tray::Tray::notify`]) is the fallback when the toast fails.

/// One notification: a title line and a body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub title: String,
    pub body: String,
    /// A failure: shown with the warning icon.
    pub warning: bool,
    /// The one finished download this is about. A click opens its file;
    /// without it a click shows the main window.
    pub task: Option<u64>,
    /// The language of the buttons on it.
    pub vi: bool,
    /// UDM made a sound for it already.
    pub quiet: bool,
}

/// File names listed in the body before "and N more".
const LISTED: usize = 3;

/// The notifications for one refresh.
pub fn notes(done: &[(u64, String)], failed: &[String], vi: bool) -> Vec<Note> {
    let mut out = Vec::new();
    if !done.is_empty() {
        out.push(Note {
            title: match (done.len(), vi) {
                (1, true) => "Đã tải xong".to_string(),
                (1, false) => "Download finished".to_string(),
                (n, true) => format!("Đã tải xong {n} tệp"),
                (n, false) => format!("{n} downloads finished"),
            },
            body: listing(done.iter().map(|(_, name)| name), vi),
            warning: false,
            vi,
            quiet: false,
            task: match done {
                [(id, _)] => Some(*id),
                _ => None,
            },
        });
    }
    if !failed.is_empty() {
        out.push(Note {
            title: match (failed.len(), vi) {
                (1, true) => "Tải không thành công".to_string(),
                (1, false) => "Download failed".to_string(),
                (n, true) => format!("{n} tệp tải không thành công"),
                (n, false) => format!("{n} downloads failed"),
            },
            body: listing(failed.iter(), vi),
            warning: true,
            vi,
            quiet: false,
            task: None,
        });
    }
    out
}

fn listing<'a>(names: impl ExactSizeIterator<Item = &'a String>, vi: bool) -> String {
    let more = names.len().saturating_sub(LISTED);
    let mut lines: Vec<String> = names.take(LISTED).cloned().collect();
    if more > 0 {
        lines.push(if vi {
            format!("và {more} tệp khác")
        } else {
            format!("and {more} more")
        });
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(n: usize) -> Vec<String> {
        (1..=n).map(|i| format!("file-{i}.zip")).collect()
    }

    fn done(n: usize) -> Vec<(u64, String)> {
        (1..).zip(names(n)).collect()
    }

    #[test]
    fn nothing_happened_means_no_notification() {
        assert!(notes(&[], &[], true).is_empty());
    }

    #[test]
    fn one_finished_file_names_it() {
        let n = notes(&done(1), &[], true);
        assert_eq!(
            n,
            vec![Note {
                title: "Đã tải xong".into(),
                body: "file-1.zip".into(),
                warning: false,
                task: Some(1),
                vi: true,
                quiet: false,
            }]
        );
        assert_eq!(notes(&done(1), &[], false)[0].title, "Download finished");
    }

    #[test]
    fn a_batch_is_one_notification_with_a_short_list() {
        let n = notes(&done(50), &[], true);
        assert_eq!(n.len(), 1);
        assert_eq!(n[0].title, "Đã tải xong 50 tệp");
        assert_eq!(n[0].task, None);
        assert_eq!(
            n[0].body,
            "file-1.zip\nfile-2.zip\nfile-3.zip\nvà 47 tệp khác"
        );
        assert_eq!(
            notes(&done(4), &[], false)[0].body.lines().last(),
            Some("and 1 more")
        );
    }

    #[test]
    fn failures_get_their_own_warning() {
        let n = notes(&done(2), &names(1), true);
        assert_eq!(n.len(), 2);
        assert!(!n[0].warning);
        assert!(n[1].warning);
        assert_eq!(n[1].title, "Tải không thành công");
        assert_eq!(notes(&[], &names(2), false)[0].title, "2 downloads failed");
    }
}
