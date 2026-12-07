//! A3 acceptance: the presentation-only `ui_preferences.v1` record (schema 4).
//!
//! These tests use only the public store API. They prove the layout record
//! round-trips, that invalid widths are refused without corrupting a previously
//! saved layout, that unknown column ids are stored verbatim (forward
//! compatibility), and that reopening a store preserves both tasks and layout.
//! The raw 3->4 byte-preservation and downgrade-refusal fixtures live in the
//! store's internal test module, where the schema marker is reachable.

use usagi::store::{ColumnLayout, SortLayout, Store, TaskRecord, UiPreferences};

fn prefs(columns: Vec<ColumnLayout>, sort: Option<SortLayout>) -> UiPreferences {
    UiPreferences { columns, sort }
}

fn col(id: &str, visible: bool, width: f32) -> ColumnLayout {
    ColumnLayout {
        id: id.to_string(),
        visible,
        width,
        fixed: false,
    }
}

fn fixed_col(id: &str, visible: bool, width: f32) -> ColumnLayout {
    ColumnLayout {
        id: id.to_string(),
        visible,
        width,
        fixed: true,
    }
}

#[test]
fn fresh_store_has_no_layout() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("ui.redb")).unwrap();
    assert_eq!(store.load_ui_preferences().unwrap(), None);
}

#[test]
fn layout_round_trips_columns_and_sort() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ui.redb");
    let store = Store::open(&path).unwrap();
    let saved = prefs(
        vec![
            col("name", true, 240.0),
            col("size", true, 90.0),
            col("state", false, 120.0),
        ],
        Some(SortLayout {
            column: "size".to_string(),
            descending: true,
        }),
    );
    store.save_ui_preferences(&saved).unwrap();
    assert_eq!(store.load_ui_preferences().unwrap(), Some(saved.clone()));
    drop(store);

    let reopened = Store::open(&path).unwrap();
    assert_eq!(reopened.load_ui_preferences().unwrap(), Some(saved));
}

#[test]
fn fixed_width_flag_round_trips_and_defaults_to_dynamic() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ui.redb");
    let store = Store::open(&path).unwrap();
    let saved = prefs(
        vec![col("name", true, 240.0), fixed_col("size", true, 90.0)],
        None,
    );
    store.save_ui_preferences(&saved).unwrap();
    drop(store);

    let reopened = Store::open(&path).unwrap();
    let loaded = reopened.load_ui_preferences().unwrap().unwrap();
    assert!(!loaded.columns[0].fixed, "un-resized column stays dynamic");
    assert!(
        loaded.columns[1].fixed,
        "user-resized width is marked fixed"
    );
    assert_eq!(loaded, saved);
}

#[test]
fn legacy_record_without_fixed_loads_as_dynamic() {
    // A layout written before the `fixed` flag existed must load as dynamic,
    // never silently freezing the responsive widths.
    let json = r#"{"columns":[{"id":"name","visible":true,"width":240.0}],"sort":null}"#;
    let parsed: UiPreferences = serde_json::from_str(json).unwrap();
    assert_eq!(parsed.columns.len(), 1);
    assert!(!parsed.columns[0].fixed);
}

#[test]
fn empty_sort_round_trips_as_none() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("ui.redb")).unwrap();
    let saved = prefs(vec![col("name", true, 200.0)], None);
    store.save_ui_preferences(&saved).unwrap();
    let loaded = store.load_ui_preferences().unwrap().unwrap();
    assert_eq!(loaded.sort, None);
    assert_eq!(loaded.columns.len(), 1);
}

#[test]
fn invalid_widths_are_refused_and_prior_layout_survives() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("ui.redb")).unwrap();
    let good = prefs(vec![col("name", true, 200.0)], None);
    store.save_ui_preferences(&good).unwrap();

    for bad in [0.0_f32, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let attempt = prefs(vec![col("name", true, bad)], None);
        let err = store.save_ui_preferences(&attempt).unwrap_err();
        assert!(
            matches!(err, usagi::Error::Storage(ref m) if m.contains("invalid width")),
            "width {bad} should be refused, got {err:?}"
        );
        // The refused save must not disturb the previously durable layout.
        assert_eq!(store.load_ui_preferences().unwrap(), Some(good.clone()));
    }
}

#[test]
fn unknown_column_ids_are_stored_verbatim() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ui.redb");
    let store = Store::open(&path).unwrap();
    // A layout written by a future build with ids this build does not know.
    let future = prefs(
        vec![
            col("name", true, 200.0),
            col("referer", true, 140.0),
            col("parent-page", false, 140.0),
            col("last-try", true, 90.0),
        ],
        Some(SortLayout {
            column: "referer".to_string(),
            descending: false,
        }),
    );
    store.save_ui_preferences(&future).unwrap();
    drop(store);

    let reopened = Store::open(&path).unwrap();
    let loaded = reopened.load_ui_preferences().unwrap().unwrap();
    assert_eq!(
        loaded, future,
        "unknown ids must survive verbatim, never coerced"
    );
}

#[test]
fn reopen_preserves_tasks_and_layout_together() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ui.redb");
    let store = Store::open(&path).unwrap();
    let mut record = TaskRecord::new(
        7,
        "https://example.test/a.bin",
        dir.path(),
        Some("a.bin".into()),
    );
    record.integration_tx = Some("tx-reopen".into());
    store.put_task(&record).unwrap();
    let saved = prefs(
        vec![col("name", true, 220.0), col("created", true, 120.0)],
        Some(SortLayout {
            column: "created".to_string(),
            descending: false,
        }),
    );
    store.save_ui_preferences(&saved).unwrap();
    drop(store);

    let reopened = Store::open(&path).unwrap();
    assert_eq!(reopened.get_task(7).unwrap().unwrap().url, record.url);
    assert_eq!(reopened.integration_task_id("tx-reopen").unwrap(), Some(7));
    assert_eq!(reopened.load_ui_preferences().unwrap(), Some(saved));
    // A second reopen is idempotent at the current schema.
    drop(reopened);
    let again = Store::open(&path).unwrap();
    assert_eq!(again.get_task(7).unwrap().unwrap().url, record.url);
    assert_eq!(
        again.load_ui_preferences().unwrap().unwrap().columns.len(),
        2
    );
}
