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
fn menu_bar_below_titlebar_no_caption_overlap() {
    let app = include_str!("../ui/app.slint");
    assert!(
        app.contains("AppLayout {"),
        "main window uses kit AppLayout"
    );
    assert!(
        !app.contains("WindowChrome {"),
        "local WindowChrome workaround retired from app.slint"
    );
    let layout_pos = app.find("AppLayout {").expect("AppLayout");
    let menu_pos = app.find("AppMenuBar {").expect("AppMenuBar");
    assert!(
        layout_pos < menu_pos,
        "AppMenuBar sits inside AppLayout below TitleBar"
    );
    let kit = include_str!("kit_frame.rs");
    assert!(
        !kit.contains("[236, 0, 540, 26]"),
        "flush-top exclusion removed"
    );
}
