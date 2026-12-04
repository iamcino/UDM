//! Windows exe caps branding (0.5.0): UDM is an abbreviation and the
//! binaries show it in ALL CAPS. Bridge installs (the 0.5.0 portable
//! zip keeps lowercase member names for the shipped 0.4.0 updater)
//! rename themselves to caps on startup. Renaming a running exe is
//! permitted on Windows; failures are non-fatal and retried next start.

use std::path::{Path, PathBuf};

/// Caps exe names, the primary spelling from 0.5.0.
pub const GUI_EXE: &str = "UDM.exe";
pub const CLI_EXE: &str = "UDM-cli.exe";
pub const HOST_EXE: &str = "UDM-host.exe";

/// (bridge lowercase, caps) pairs.
const NAME_PAIRS: [(&str, &str); 3] = [
    ("udm.exe", GUI_EXE),
    ("udm-cli.exe", CLI_EXE),
    ("udm-host.exe", HOST_EXE),
];

/// Intermediate-name suffix for case-only renames on case-insensitive
/// volumes, where a direct udm.exe -> UDM.exe rename may no-op.
const FLIP_SUFFIX: &str = ".capsflip";

/// Pure rename decision over exact directory entry names: a lowercase
/// exe becomes caps; an item already caps (or present in both cases on
/// a case-sensitive volume) is left alone; a leftover intermediate
/// name from an interrupted flip is recovered.
pub fn caps_rename_plan(entries: &[String]) -> Vec<(String, String)> {
    let mut plan = Vec::new();
    for (lower, caps) in NAME_PAIRS {
        if entries.iter().any(|e| e == caps) {
            continue;
        }
        if entries.iter().any(|e| e == lower) {
            plan.push((lower.to_string(), caps.to_string()));
        } else {
            let temp = format!("{lower}{FLIP_SUFFIX}");
            if entries.iter().any(|e| e == &temp) {
                plan.push((temp, caps.to_string()));
            }
        }
    }
    plan
}

/// Apply the caps rename plan in `dir`. Returns the new path of the
/// running executable when it was one of the renamed files.
pub fn ensure_caps_exe_names(dir: &Path) -> Option<PathBuf> {
    let entries: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    let running = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()));
    let mut renamed_running = None;
    for (from, to) in caps_rename_plan(&entries) {
        let src = dir.join(&from);
        let dst = dir.join(&to);
        let result = if from.ends_with(FLIP_SUFFIX) {
            std::fs::rename(&src, &dst)
        } else {
            let temp = dir.join(format!("{from}{FLIP_SUFFIX}"));
            std::fs::rename(&src, &temp).and_then(|()| std::fs::rename(&temp, &dst))
        };
        match result {
            Ok(()) => {
                tracing::info!(from = %src.display(), to = %dst.display(), "caps exe rename");
                if running.as_deref() == Some(from.as_str()) {
                    renamed_running = Some(dst);
                }
            }
            Err(e) => {
                tracing::warn!(from = %src.display(), error = %e, "caps exe rename failed; retrying next start");
            }
        }
    }
    renamed_running
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn lowercase_bridge_listing_plans_all_three() {
        assert_eq!(
            caps_rename_plan(&list(&[
                "udm.exe",
                "udm-cli.exe",
                "udm-host.exe",
                "udm.portable"
            ])),
            vec![
                ("udm.exe".to_string(), "UDM.exe".to_string()),
                ("udm-cli.exe".to_string(), "UDM-cli.exe".to_string()),
                ("udm-host.exe".to_string(), "UDM-host.exe".to_string()),
            ]
        );
    }

    #[test]
    fn caps_listing_is_a_no_op() {
        assert!(caps_rename_plan(&list(&["UDM.exe", "UDM-cli.exe", "UDM-host.exe"])).is_empty());
    }

    #[test]
    fn an_item_present_in_both_cases_is_left_alone() {
        assert_eq!(
            caps_rename_plan(&list(&["udm.exe", "UDM.exe", "udm-cli.exe"])),
            vec![("udm-cli.exe".to_string(), "UDM-cli.exe".to_string())]
        );
    }

    #[test]
    fn leftover_flip_temp_is_recovered() {
        assert_eq!(
            caps_rename_plan(&list(&["udm.exe.capsflip"])),
            vec![("udm.exe.capsflip".to_string(), "UDM.exe".to_string())]
        );
    }

    #[test]
    fn flip_temp_is_ignored_when_caps_exists() {
        assert!(caps_rename_plan(&list(&["UDM.exe", "udm.exe.capsflip"])).is_empty());
    }

    #[test]
    fn unrelated_entries_are_ignored() {
        assert!(caps_rename_plan(&list(&["README.txt", "udm.redb", "data"])).is_empty());
    }
}
