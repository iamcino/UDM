//! Footer right: dynamic build version + Copyright Cino (task 781725).
#[test]
fn footer_right_shows_dynamic_version_and_copyright() {
    let app = include_str!("../ui/app.slint");
    assert!(app.contains("Copyright"), "footer copyright missing");
    assert!(app.contains("Cino"), "footer owner missing");
    assert!(
        app.contains("\"v\" + root.version-text"),
        "footer version must bind dynamic version-text, not hardcoded"
    );
    let state = include_str!("state.rs");
    assert!(state.contains("CARGO_PKG_VERSION"), "version from build");
}

#[test]
fn no_menu_bar_list_commands_live_in_more_actions() {
    // Cino 16/12: the menu bar is gone, as in the canvas. Its list-wide
    // commands sit in the strip's More menu; the rest have their own place
    // (Add and Batch buttons, the filter field, the sidebar).
    let app = include_str!("../ui/app.slint");
    assert!(app.contains("AppLayout {"), "main window uses kit AppLayout");
    assert!(
        !app.contains("WindowChrome {"),
        "local WindowChrome workaround retired from app.slint"
    );
    assert!(!app.contains("AppMenuBar"), "menu bar removed");
    let list = include_str!("../ui/views/downloads.slint");
    for id in ["pause-all", "resume-all", "import", "speed-limit", "scheduler", "show-details"] {
        assert!(
            list.contains(&format!("root.menu-command(\"{id}\")")),
            "{id} missing from More actions"
        );
    }
    let kit = include_str!("kit_frame.rs");
    assert!(!kit.contains("[236, 0, 540, 26]"), "flush-top exclusion removed");
}
