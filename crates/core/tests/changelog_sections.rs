//! Regression guard for the 0.5.0 bump defect: the bump replaced the
//! `## 0.4.0` heading instead of adding `## 0.5.0` above it, silently
//! merging the previous release's notes into the new section. Every
//! version bump must keep the previous release's section in both
//! changelogs. Update PREVIOUS_RELEASE at each bump.

const PREVIOUS_RELEASE: &str = "0.5.1";

fn headings(file: &str) -> Vec<String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(file);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    text.lines()
        .filter_map(|l| l.strip_prefix("## "))
        .map(|h| h.trim().to_string())
        .collect()
}

fn version_key(v: &str) -> Vec<u64> {
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

#[test]
fn changelogs_keep_current_and_previous_release_sections() {
    let current = env!("CARGO_PKG_VERSION");
    for file in ["CHANGELOG.md", "CHANGELOG.vi.md"] {
        let hs = headings(file);
        assert!(
            hs.iter().any(|h| h == current),
            "{file} has no ## {current} section (headings: {hs:?})"
        );
        assert!(
            hs.iter().any(|h| h == PREVIOUS_RELEASE),
            "{file} lost its ## {PREVIOUS_RELEASE} section - a bump must add a section, never replace one (headings: {hs:?})"
        );
        let keys: Vec<Vec<u64>> = hs.iter().map(|h| version_key(h)).collect();
        for pair in keys.windows(2) {
            assert!(
                pair[0] > pair[1],
                "{file} headings not strictly descending: {hs:?}"
            );
        }
    }
}
