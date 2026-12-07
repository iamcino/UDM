//! Tray package unit 3: the bundled extension version derives from the
//! staged Firefox manifest (single source, never a second hardcoded copy),
//! and the ready-to-install zip path follows the packaging layout
//! (`extension/udm-extension-firefox-<version>.zip` at the install root).

use usagi::integration::{bundled_extension_version, bundled_firefox_zip};

fn fresh_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "udm-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn bundled_version_reads_the_staged_firefox_manifest() {
    let dir = fresh_dir("ext-bundle");
    let ff = dir.join("extension").join("firefox");
    std::fs::create_dir_all(&ff).unwrap();

    // No manifest staged (a dev tree): unknown, never a guessed version.
    assert_eq!(bundled_extension_version(&dir), None);

    std::fs::write(
        ff.join("manifest.json"),
        r#"{"manifest_version":3,"name":"Universal Download Manager","version":"0.6.0"}"#,
    )
    .unwrap();
    assert_eq!(bundled_extension_version(&dir).as_deref(), Some("0.6.0"));

    // Malformed or empty versions are unknown, not errors.
    std::fs::write(ff.join("manifest.json"), "not-json").unwrap();
    assert_eq!(bundled_extension_version(&dir), None);
    std::fs::write(ff.join("manifest.json"), r#"{"version":""}"#).unwrap();
    assert_eq!(bundled_extension_version(&dir), None);

    assert_eq!(
        bundled_firefox_zip(&dir, "0.6.0"),
        dir.join("extension").join("udm-extension-firefox-0.6.0.zip")
    );

    let _ = std::fs::remove_dir_all(&dir);
}
