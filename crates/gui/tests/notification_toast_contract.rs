//! Action Center contract for the download-finished notification.
//!
//! A tray balloon (Shell_NotifyIcon NIF_INFO) shows on screen but is not
//! kept in the Windows Notification Center (Action Center) once it leaves
//! the screen. The notification must be a WinRT toast sent under a
//! registered AppUserModelID. Windows keeps an unpackaged app's toast in
//! Action Center only when that registration names an activator CLSID.
//! The tray balloon stays as the named fallback.

use std::path::PathBuf;

fn source(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src").join(name);
    std::fs::read_to_string(&path).unwrap_or_default()
}

/// The download-finished block of the refresh in state.rs.
fn completion_block() -> String {
    let state = source("state.rs");
    let start = state
        .find("notify_on_finish &&")
        .expect("state.rs no longer gates notifications on notify_on_finish");
    let rest = &state[start..];
    let end = rest.find("// --- rows").unwrap_or(rest.len());
    rest[..end].to_string()
}

#[test]
fn completion_notifications_go_through_the_winrt_toast() {
    let block = completion_block();
    assert!(
        !block.contains("tray.notify(&note)"),
        "completion notifications still go straight to the tray balloon:\n{block}"
    );
    assert!(
        block.contains("crate::toast::deliver("),
        "completion notifications do not go through the toast path:\n{block}"
    );
    let toast = source("toast.rs");
    assert!(
        toast.contains("ToastNotificationManager::CreateToastNotifierWithId"),
        "no WinRT toast notifier in crates/gui/src/toast.rs"
    );
    assert!(
        toast.contains(r#"<binding template=\"ToastGeneric\">"#),
        "no ToastGeneric toast XML in crates/gui/src/toast.rs"
    );
}

#[test]
fn the_toast_aumid_is_registered_with_an_activator() {
    let toast = source("toast.rs");
    assert!(
        toast.contains(r"Software\Classes\AppUserModelId"),
        "no AppUserModelID registration in crates/gui/src/toast.rs"
    );
    for value in ["DisplayName", "IconUri", "CustomActivator"] {
        assert!(
            toast.contains(&format!("\"{value}\"")),
            "AppUserModelID registration does not write {value}"
        );
    }
}
