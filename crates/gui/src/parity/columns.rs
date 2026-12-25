//! A3 stable column ids, shipped default layout and sort comparators.
//!
//! Presentation only. Sorting reorders a *view projection* of the admitted
//! task list; it never changes stored engine order, queue admission or
//! routing. Unknown values sort last in either direction and the stable task
//! id breaks every tie, so a reorder is deterministic and selection-by-id
//! survives it. Column ids are opaque strings in the persisted record; this
//! module owns the known set, the defaults and the comparators. Ids from a
//! newer build are preserved verbatim by [`reconcile`], never coerced.

use std::cmp::Ordering;

use usagi::engine::TaskSnapshot;
use usagi::store::{ColumnLayout, SortLayout, UiPreferences};
use usagi::TaskState;

/// Stable column ids. `description` is reserved: the task snapshot carries no
/// note field yet, so it has no comparator data and is never offered as a
/// visible column until a later intake unit actually sources it. No fabricated
/// referer/parent-page/last-try ids exist (spec A3).
pub const NAME: &str = "name";
pub const SIZE: &str = "size";
pub const STATE: &str = "state";
pub const ETA: &str = "eta";
pub const RATE: &str = "rate";
pub const CREATED: &str = "created";
pub const DESTINATION: &str = "destination";
pub const DESCRIPTION: &str = "description";

/// Canonical column order. Name, Size, Status and Added are the shipped
/// physical columns; `rate` shows inside Status while bytes move, `eta` and
/// `destination` are available snapshot fields hidden by default;
/// `description` is reserved/hidden.
const CANONICAL: &[&str] = &[
    NAME,
    SIZE,
    STATE,
    ETA,
    RATE,
    CREATED,
    DESTINATION,
    DESCRIPTION,
];

/// Ids that have a physical column in the shipped table and may be toggled
/// visible by the chooser. Hidden available fields stay out of the chooser
/// until a physical column exists for them.
const PHYSICAL: &[&str] = &[NAME, SIZE, STATE, CREATED];

/// Nominal informational widths (logical px) for the default layout. These
/// are never applied while `fixed == false`; the GUI keeps its responsive,
/// language-probed Slint bindings. They only need to be finite and positive
/// so the store accepts a default-layout save.
const NOMINAL_WIDTH: f32 = 120.0;

pub fn is_known(id: &str) -> bool {
    CANONICAL.contains(&id)
}

pub fn is_physical(id: &str) -> bool {
    PHYSICAL.contains(&id)
}

/// The shipped default layout: the physical columns visible in table
/// order, the available/reserved fields hidden, every width dynamic
/// (`fixed == false`) and no sort (engine admission order). A fresh or
/// upgraded store loads `None` and the GUI uses this, rendering byte-identical
/// to the pre-A3 table.
pub fn default_layout() -> UiPreferences {
    UiPreferences {
        columns: CANONICAL
            .iter()
            .map(|id| ColumnLayout {
                id: (*id).to_string(),
                visible: is_physical(id),
                width: NOMINAL_WIDTH,
                fixed: false,
            })
            .collect(),
        sort: None,
    }
}

/// Reconcile a loaded layout with this build's known ids without disturbing
/// persisted order, visibility, widths or sort. Unknown ids (from a newer
/// build) are kept verbatim in place; known ids missing from an older layout
/// are appended hidden and dynamic so they never silently appear. The result
/// is what the GUI applies and re-saves. A sort on a known column that no
/// longer has a header (Speed) is dropped: the user would see a reordered
/// list with no mark on it and no way to turn it off.
pub fn reconcile(loaded: UiPreferences) -> UiPreferences {
    let mut columns = loaded.columns;
    for id in CANONICAL {
        if !columns.iter().any(|c| c.id == *id) {
            columns.push(ColumnLayout {
                id: (*id).to_string(),
                visible: false,
                width: NOMINAL_WIDTH,
                fixed: false,
            });
        }
    }
    UiPreferences {
        columns,
        sort: loaded
            .sort
            .filter(|s| !is_known(&s.column) || is_physical(&s.column)),
    }
}

/// Cycle the sort for a clicked column: unsorted (or a different column) ->
/// ascending -> descending -> unsorted. Returning `None` restores engine
/// admission order.
pub fn cycle_sort(current: Option<&SortLayout>, column: &str) -> Option<SortLayout> {
    match current {
        Some(s) if s.column == column => {
            if s.descending {
                None
            } else {
                Some(SortLayout {
                    column: column.to_string(),
                    descending: true,
                })
            }
        }
        _ => Some(SortLayout {
            column: column.to_string(),
            descending: false,
        }),
    }
}

/// A sortable key. `Unknown` always sorts last regardless of direction.
#[derive(Debug)]
enum Key {
    Text(String),
    U64(u64),
    I64(i64),
    F64(f64),
    Unknown,
}

fn state_rank(state: TaskState) -> u8 {
    match state {
        TaskState::Queued => 0,
        TaskState::Probing => 1,
        TaskState::Downloading => 2,
        TaskState::Verifying => 3,
        TaskState::Paused => 4,
        TaskState::Completed => 5,
        TaskState::Failed => 6,
        TaskState::Canceled => 7,
    }
}

fn key(s: &TaskSnapshot, column: &str) -> Key {
    match column {
        NAME => {
            if s.filename.is_empty() {
                Key::Unknown
            } else {
                Key::Text(s.filename.to_lowercase())
            }
        }
        SIZE => match s.total_size {
            Some(t) => Key::U64(t),
            None => Key::Unknown,
        },
        STATE => Key::U64(state_rank(s.state) as u64),
        ETA => {
            if s.eta_secs.is_finite() && s.eta_secs > 0.0 {
                Key::F64(s.eta_secs)
            } else {
                Key::Unknown
            }
        }
        RATE => {
            if s.speed_bps.is_finite() {
                Key::F64(s.speed_bps)
            } else {
                Key::Unknown
            }
        }
        CREATED => {
            if s.created_at > 0 {
                Key::I64(s.created_at)
            } else {
                Key::Unknown
            }
        }
        DESTINATION => {
            if s.dest_dir.is_empty() {
                Key::Unknown
            } else {
                Key::Text(s.dest_dir.to_lowercase())
            }
        }
        // Reserved: no snapshot source yet, so every task is unknown and the
        // stable id order is preserved. Never fabricated.
        _ => Key::Unknown,
    }
}

fn cmp_key(a: &Key, b: &Key, descending: bool) -> Ordering {
    use Key::*;
    let ord = match (a, b) {
        // Unknowns stay last in BOTH directions: return before the reverse.
        (Unknown, Unknown) => return Ordering::Equal,
        (Unknown, _) => return Ordering::Greater,
        (_, Unknown) => return Ordering::Less,
        (Text(x), Text(y)) => x.cmp(y),
        (U64(x), U64(y)) => x.cmp(y),
        (I64(x), I64(y)) => x.cmp(y),
        (F64(x), F64(y)) => x.total_cmp(y),
        // A column maps to a single variant; mixed variants cannot occur.
        _ => Ordering::Equal,
    };
    if descending {
        ord.reverse()
    } else {
        ord
    }
}

/// Compare two tasks for the active sort column. Unknowns sort last in either
/// direction; the stable task id breaks ties ascending so the projection is
/// deterministic and independent of engine iteration order.
pub fn compare(a: &TaskSnapshot, b: &TaskSnapshot, column: &str, descending: bool) -> Ordering {
    cmp_key(&key(a, column), &key(b, column), descending).then_with(|| a.id.cmp(&b.id))
}

/// Reorder a view projection in place. `None`, or an unrecognized column id,
/// leaves the engine admission order untouched (the byte-identical default).
/// This mutates only the GUI's display vector, never the engine or store.
pub fn sort_projection(visible: &mut [&TaskSnapshot], sort: Option<&SortLayout>) {
    let Some(sort) = sort else {
        return;
    };
    if !is_known(&sort.column) {
        return;
    }
    visible.sort_by(|a, b| compare(a, b, &sort.column, sort.descending));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(id: u64) -> TaskSnapshot {
        TaskSnapshot {
            id,
            url: format!("https://example.test/{id}"),
            filename: format!("file{id}.bin"),
            dest_dir: "C:/downloads".into(),
            state: TaskState::Downloading,
            state_label: "Downloading".into(),
            total_size: Some(1000),
            received: 0,
            fraction: Some(0.0),
            speed_bps: 0.0,
            avg_speed_bps: 0.0,
            eta_secs: 0.0,
            segments_done: 0,
            segments_total: 1,
            active_requests: 0,
            error: None,
            retry_in: None,
            transport: None,
            transport_summary: Default::default(),
            paths: vec![],
            created_at: 1_700_000_000 + id as i64,
            started_at: None,
            finished_at: None,
            final_path: String::new(),
            expected_hash: None,
            computed_hash: None,
            attempts: 0,
            segment_retry: None,
            verify_bps: 0.0,
            accept_ranges: false,
            ranges_observed: false,
        }
    }

    fn ids(visible: &[&TaskSnapshot]) -> Vec<u64> {
        visible.iter().map(|s| s.id).collect()
    }

    #[test]
    fn default_layout_matches_shipped_physical_columns() {
        let d = default_layout();
        assert_eq!(d.sort, None);
        let visible: Vec<&str> = d
            .columns
            .iter()
            .filter(|c| c.visible)
            .map(|c| c.id.as_str())
            .collect();
        assert_eq!(visible, vec![NAME, SIZE, STATE, CREATED]);
        assert!(d.columns.iter().all(|c| !c.fixed));
        assert!(d
            .columns
            .iter()
            .all(|c| c.width > 0.0 && c.width.is_finite()));
        // The reserved/available hidden fields are present but not visible.
        for hidden in [ETA, RATE, DESTINATION, DESCRIPTION] {
            let c = d.columns.iter().find(|c| c.id == hidden).unwrap();
            assert!(!c.visible);
        }
    }

    #[test]
    fn no_sort_preserves_engine_order() {
        let a = snap(3);
        let b = snap(1);
        let c = snap(2);
        let mut v = vec![&a, &b, &c];
        sort_projection(&mut v, None);
        assert_eq!(ids(&v), vec![3, 1, 2]);
    }

    #[test]
    fn unknown_sort_column_preserves_engine_order() {
        let a = snap(3);
        let b = snap(1);
        let mut v = vec![&a, &b];
        sort_projection(
            &mut v,
            Some(&SortLayout {
                column: "referer".into(),
                descending: false,
            }),
        );
        assert_eq!(ids(&v), vec![3, 1]);
    }

    #[test]
    fn size_unknowns_sort_last_both_directions() {
        let known_small = {
            let mut s = snap(1);
            s.total_size = Some(10);
            s
        };
        let known_big = {
            let mut s = snap(2);
            s.total_size = Some(900);
            s
        };
        let unknown_a = {
            let mut s = snap(3);
            s.total_size = None;
            s
        };
        let unknown_b = {
            let mut s = snap(4);
            s.total_size = None;
            s
        };
        let mut v = vec![&unknown_a, &known_big, &unknown_b, &known_small];
        sort_projection(
            &mut v,
            Some(&SortLayout {
                column: SIZE.into(),
                descending: false,
            }),
        );
        assert_eq!(ids(&v), vec![1, 2, 3, 4], "asc: known then unknowns by id");
        sort_projection(
            &mut v,
            Some(&SortLayout {
                column: SIZE.into(),
                descending: true,
            }),
        );
        assert_eq!(
            ids(&v),
            vec![2, 1, 3, 4],
            "desc: known reversed, unknowns still last by id"
        );
    }

    #[test]
    fn reconcile_drops_a_sort_whose_header_is_gone() {
        let with_sort = |column: &str| {
            let mut prefs = default_layout();
            prefs.sort = Some(SortLayout {
                column: column.into(),
                descending: true,
            });
            reconcile(prefs).sort.map(|s| s.column)
        };
        assert_eq!(with_sort(RATE), None);
        assert_eq!(with_sort(SIZE).as_deref(), Some(SIZE));
        assert_eq!(
            with_sort("from-a-newer-build").as_deref(),
            Some("from-a-newer-build")
        );
    }

    #[test]
    fn rate_zero_is_known_and_unknown_eta_sorts_last() {
        let paused = {
            let mut s = snap(1);
            s.speed_bps = 0.0; // known zero, not unknown
            s
        };
        let fast = {
            let mut s = snap(2);
            s.speed_bps = 5000.0;
            s
        };
        let mut v = vec![&fast, &paused];
        sort_projection(
            &mut v,
            Some(&SortLayout {
                column: RATE.into(),
                descending: false,
            }),
        );
        assert_eq!(ids(&v), vec![1, 2]);

        let no_eta = snap(3); // eta_secs 0.0 -> unknown
        let with_eta = {
            let mut s = snap(4);
            s.eta_secs = 120.0;
            s
        };
        let mut e = vec![&no_eta, &with_eta];
        sort_projection(
            &mut e,
            Some(&SortLayout {
                column: ETA.into(),
                descending: true,
            }),
        );
        assert_eq!(
            ids(&e),
            vec![4, 3],
            "known eta first even descending, unknown last"
        );
    }

    #[test]
    fn created_and_name_and_destination_sort() {
        let old = {
            let mut s = snap(5);
            s.created_at = 100;
            s
        };
        let new = {
            let mut s = snap(2);
            s.created_at = 900;
            s
        };
        let mut v = vec![&new, &old];
        sort_projection(
            &mut v,
            Some(&SortLayout {
                column: CREATED.into(),
                descending: false,
            }),
        );
        assert_eq!(ids(&v), vec![5, 2]);

        let beta = {
            let mut s = snap(9);
            s.filename = "Beta.bin".into();
            s
        };
        let alpha = {
            let mut s = snap(4);
            s.filename = "alpha.bin".into();
            s
        };
        let mut n = vec![&beta, &alpha];
        sort_projection(
            &mut n,
            Some(&SortLayout {
                column: NAME.into(),
                descending: false,
            }),
        );
        assert_eq!(ids(&n), vec![4, 9], "name sort is case-insensitive");

        let d1 = {
            let mut s = snap(1);
            s.dest_dir = "C:/AAA".into();
            s
        };
        let d2 = {
            let mut s = snap(2);
            s.dest_dir = "C:/bbb".into();
            s
        };
        let mut d = vec![&d2, &d1];
        sort_projection(
            &mut d,
            Some(&SortLayout {
                column: DESTINATION.into(),
                descending: false,
            }),
        );
        assert_eq!(ids(&d), vec![1, 2]);
    }

    #[test]
    fn state_sort_groups_by_lifecycle_rank() {
        let done = {
            let mut s = snap(1);
            s.state = TaskState::Completed;
            s
        };
        let active = {
            let mut s = snap(2);
            s.state = TaskState::Downloading;
            s
        };
        let queued = {
            let mut s = snap(3);
            s.state = TaskState::Queued;
            s
        };
        let mut v = vec![&done, &active, &queued];
        sort_projection(
            &mut v,
            Some(&SortLayout {
                column: STATE.into(),
                descending: false,
            }),
        );
        assert_eq!(ids(&v), vec![3, 2, 1]);
    }

    #[test]
    fn ties_break_by_id_ascending_regardless_of_direction() {
        let a = {
            let mut s = snap(7);
            s.total_size = Some(500);
            s
        };
        let b = {
            let mut s = snap(3);
            s.total_size = Some(500);
            s
        };
        let c = {
            let mut s = snap(9);
            s.total_size = Some(500);
            s
        };
        for descending in [false, true] {
            let mut v = vec![&a, &b, &c];
            sort_projection(
                &mut v,
                Some(&SortLayout {
                    column: SIZE.into(),
                    descending,
                }),
            );
            assert_eq!(ids(&v), vec![3, 7, 9]);
        }
    }

    #[test]
    fn description_is_reserved_unknown_and_keeps_id_order() {
        let a = snap(5);
        let b = snap(2);
        let mut v = vec![&a, &b];
        sort_projection(
            &mut v,
            Some(&SortLayout {
                column: DESCRIPTION.into(),
                descending: true,
            }),
        );
        assert_eq!(ids(&v), vec![2, 5]);
    }

    #[test]
    fn cycle_sort_none_asc_desc_none() {
        assert_eq!(
            cycle_sort(None, SIZE),
            Some(SortLayout {
                column: SIZE.into(),
                descending: false
            })
        );
        let asc = SortLayout {
            column: SIZE.into(),
            descending: false,
        };
        assert_eq!(
            cycle_sort(Some(&asc), SIZE),
            Some(SortLayout {
                column: SIZE.into(),
                descending: true
            })
        );
        let desc = SortLayout {
            column: SIZE.into(),
            descending: true,
        };
        assert_eq!(cycle_sort(Some(&desc), SIZE), None);
        // Clicking a different column restarts at ascending.
        assert_eq!(
            cycle_sort(Some(&desc), NAME),
            Some(SortLayout {
                column: NAME.into(),
                descending: false
            })
        );
    }

    #[test]
    fn reconcile_preserves_unknown_ids_and_appends_missing_hidden() {
        let loaded = UiPreferences {
            columns: vec![
                ColumnLayout {
                    id: "referer".into(),
                    visible: true,
                    width: 140.0,
                    fixed: true,
                },
                ColumnLayout {
                    id: NAME.into(),
                    visible: true,
                    width: 300.0,
                    fixed: true,
                },
            ],
            sort: Some(SortLayout {
                column: "referer".into(),
                descending: true,
            }),
        };
        let out = reconcile(loaded);
        // Unknown id kept verbatim in place, with its fixed width and sort.
        assert_eq!(out.columns[0].id, "referer");
        assert!(out.columns[0].fixed);
        assert_eq!(out.columns[0].width, 140.0);
        assert_eq!(out.columns[1].id, NAME);
        assert_eq!(out.sort.as_ref().unwrap().column, "referer");
        // Every known id now present; the missing ones appended hidden/dynamic.
        for id in CANONICAL {
            assert!(out.columns.iter().any(|c| c.id == *id));
        }
        let size = out.columns.iter().find(|c| c.id == SIZE).unwrap();
        assert!(!size.visible && !size.fixed);
        // The persisted name entry was not overwritten.
        assert_eq!(
            out.columns.iter().find(|c| c.id == NAME).unwrap().width,
            300.0
        );
    }

    #[test]
    fn reconcile_of_default_is_idempotent() {
        let d = default_layout();
        assert_eq!(reconcile(d.clone()), d);
    }

    #[test]
    fn sort_is_stable_under_repeated_application() {
        let a = {
            let mut s = snap(4);
            s.total_size = None;
            s
        };
        let b = {
            let mut s = snap(2);
            s.total_size = Some(10);
            s
        };
        let c = {
            let mut s = snap(8);
            s.total_size = None;
            s
        };
        let sort = SortLayout {
            column: SIZE.into(),
            descending: true,
        };
        let mut v = vec![&a, &b, &c];
        sort_projection(&mut v, Some(&sort));
        let once = ids(&v);
        sort_projection(&mut v, Some(&sort));
        assert_eq!(once, ids(&v));
        assert_eq!(once, vec![2, 4, 8]);
    }
}
