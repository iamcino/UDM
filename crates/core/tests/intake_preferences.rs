//! A4 acceptance (additive): the `IntakePreferences` record under the
//! additive `"intake"` key of the same `ui_preferences.v1` table (schema 4).
//!
//! GA1: no existing test is modified. The A3 layout record and its pinned
//! tests are untouched; these tests use only the public store API to prove
//! the intake opt-in defaults off, round-trips, survives reopen, and is
//! independent of the layout record sharing its table.

use usagi::store::{ColumnLayout, IntakePreferences, Store, UiPreferences};

#[test]
fn fresh_store_has_no_intake_preferences() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("intake.redb")).unwrap();
    assert_eq!(store.load_intake_preferences().unwrap(), None);
}

#[test]
fn default_record_is_off() {
    assert!(!IntakePreferences::default().clipboard_monitor);
}

#[test]
fn opt_in_round_trips_and_survives_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("intake.redb");
    let store = Store::open(&path).unwrap();
    let saved = IntakePreferences {
        clipboard_monitor: true,
    };
    store.save_intake_preferences(&saved).unwrap();
    assert_eq!(
        store.load_intake_preferences().unwrap(),
        Some(saved.clone())
    );
    drop(store);

    let reopened = Store::open(&path).unwrap();
    assert_eq!(reopened.load_intake_preferences().unwrap(), Some(saved));
}

#[test]
fn turning_off_persists_as_off_not_absent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("intake.redb");
    let store = Store::open(&path).unwrap();
    store
        .save_intake_preferences(&IntakePreferences {
            clipboard_monitor: true,
        })
        .unwrap();
    store
        .save_intake_preferences(&IntakePreferences {
            clipboard_monitor: false,
        })
        .unwrap();
    drop(store);

    let reopened = Store::open(&path).unwrap();
    assert_eq!(
        reopened.load_intake_preferences().unwrap(),
        Some(IntakePreferences {
            clipboard_monitor: false,
        })
    );
}

#[test]
fn intake_and_layout_keys_are_independent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("intake.redb");
    let store = Store::open(&path).unwrap();
    let layout = UiPreferences {
        columns: vec![ColumnLayout {
            id: "name".to_string(),
            visible: true,
            width: 240.0,
            fixed: false,
        }],
        sort: None,
    };
    store.save_ui_preferences(&layout).unwrap();
    store
        .save_intake_preferences(&IntakePreferences {
            clipboard_monitor: true,
        })
        .unwrap();
    assert_eq!(store.load_ui_preferences().unwrap(), Some(layout.clone()));

    // Overwriting the layout must not disturb the intake opt-in.
    let changed = UiPreferences {
        columns: Vec::new(),
        sort: None,
    };
    store.save_ui_preferences(&changed).unwrap();
    assert_eq!(
        store.load_intake_preferences().unwrap(),
        Some(IntakePreferences {
            clipboard_monitor: true,
        })
    );
    drop(store);

    let reopened = Store::open(&path).unwrap();
    assert_eq!(reopened.load_ui_preferences().unwrap(), Some(changed));
    assert_eq!(
        reopened.load_intake_preferences().unwrap(),
        Some(IntakePreferences {
            clipboard_monitor: true,
        })
    );
}
