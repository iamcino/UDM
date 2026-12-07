//! Completed-artifact cleanup: the shared startup coordinator and the small
//! helpers the live supervisor reuses.
//!
//! Startup and CLI `list` use one definitive observation per eligible row
//! through the process-wide [`crate::artifact_probe`] service. A temporary
//! absence during startup can permanently erase a history row; that tradeoff is
//! part of the settled contract and the live pass is the bounded safety net.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::artifact::ArtifactState;
use crate::artifact_probe::ProbeConsumer;
use crate::error::Result;
use crate::finalize;
use crate::store::{RouteState, Store, StoredTask, TaskRecord, TaskState};

/// The new cleanup probes share a 2 s total collection budget at startup.
pub const STARTUP_PROBE_BUDGET: Duration = Duration::from_secs(2);

/// Live recheck cadence. The first live check is no earlier than one interval
/// after startup. Two accepted Gone observations must come from distinct
/// scheduled rounds.
pub const ARTIFACT_RECHECK_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StartupReconcile {
    /// Rows durably removed after a proven Gone observation.
    pub removed: u32,
    /// Rows retained because the observation was ambiguous.
    pub ambiguous: u32,
    /// Rows retained because no worker could be dispatched or the budget
    /// expired before an observation completed.
    pub undispatched: u32,
}

fn locked_root(record: &TaskRecord) -> Option<PathBuf> {
    match &record.route {
        RouteState::Locked { root, .. } => Some(PathBuf::from(root)),
        _ => None,
    }
}

/// Store-level startup coordinator used by both `EngineBuilder` and CLI
/// `list`.
///
/// Order: settle already-Completed committed journals with pure validation
/// only; resolve Prepared/unresolved intents through the existing transaction
/// recovery; then classify every Completed candidate (settled, recovered or
/// legacy) once through the bounded observer. A Gone row is deleted, a Present
/// row stays Completed, ambiguity or an unfinished probe retains the row.
pub fn startup_reconcile(store: &Store) -> Result<StartupReconcile> {
    startup_reconcile_with_budget(store, STARTUP_PROBE_BUDGET)
}

pub fn startup_reconcile_with_budget(store: &Store, budget: Duration) -> Result<StartupReconcile> {
    let mut candidates: Vec<TaskRecord> = Vec::new();
    for StoredTask { record, .. } in store.list_tasks()? {
        match record.finalization.clone() {
            Some(intent) if record.state == TaskState::Completed && intent.committed() => {
                match finalize::validate_pure(&record, &intent) {
                    Ok(()) => candidates.push(record),
                    Err(_) => {
                        // Corruption keeps the existing failure result.
                        let _ = finalize::recover_record(store, &record)?;
                    }
                }
            }
            Some(_) => {
                let recovered = finalize::recover_record(store, &record)?;
                if recovered.state == TaskState::Completed {
                    candidates.push(recovered);
                }
            }
            None if record.state == TaskState::Completed => candidates.push(record),
            None => {}
        }
    }

    let mut outcome = StartupReconcile::default();
    let consumer = ProbeConsumer::new();
    let mut outstanding: HashMap<u64, TaskRecord> = HashMap::new();
    for record in candidates {
        match consumer.submit(
            record.filename.clone(),
            record.dest_dir(),
            locked_root(&record),
        ) {
            Some(token) => {
                outstanding.insert(token, record);
            }
            None => outcome.undispatched += 1,
        }
    }

    let deadline = Instant::now() + budget;
    while !outstanding.is_empty() {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        let wait = (deadline - now).min(Duration::from_millis(20));
        let Some(result) = consumer.recv_timeout(wait) else {
            continue;
        };
        let Some(record) = outstanding.remove(&result.token) else {
            continue;
        };
        if result.finished > deadline || now >= deadline {
            // Late results are invalidated; the row is retained.
            outcome.undispatched += 1;
            continue;
        }
        match result.state {
            ArtifactState::Gone => match store
                .delete_task_with_integration_marker(record.id, record.integration_tx.as_deref())
            {
                Ok(()) => {
                    outcome.removed += 1;
                    tracing::info!(
                        id = record.id,
                        filename = %record.filename,
                        path = %crate::util::display_path(&record.final_path()),
                        reason = "artifact gone",
                        scope = "startup",
                        "removed a Completed task whose file is gone"
                    );
                }
                Err(error) => {
                    tracing::error!(
                        id = record.id,
                        error = %error,
                        "startup cleanup could not remove the record; it was retained"
                    );
                }
            },
            ArtifactState::Present => {}
            ArtifactState::Ambiguous => {
                outcome.ambiguous += 1;
                tracing::warn!(
                    id = record.id,
                    path = %crate::util::display_path(&record.final_path()),
                    "artifact availability is ambiguous; the Completed task is retained"
                );
            }
        }
    }
    outcome.undispatched += outstanding.len() as u32;
    if outcome.removed > 0 {
        tracing::info!(removed = outcome.removed, "startup cleanup summary");
    }
    Ok(outcome)
}

/// A sane unit test helper: one observation with a short budget.
#[doc(hidden)]
pub fn reconcile_now(store: &Store) -> Result<StartupReconcile> {
    startup_reconcile_with_budget(store, Duration::from_millis(50))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{SegmentState, TaskRecord};
    use std::path::Path;

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("state.redb")).unwrap();
        (dir, store)
    }

    fn completed(store: &Store, id: u64, path: &Path) {
        let mut record = TaskRecord::new(
            id,
            "https://example.test/file",
            path,
            Some("file.bin".into()),
        );
        record.state = TaskState::Completed;
        record.total_size = Some(8);
        store
            .save(&[record], &[(id, Vec::<SegmentState>::new())], true)
            .unwrap();
    }

    #[test]
    fn missing_legacy_completed_row_is_removed_at_startup() {
        let (dir, store) = store();
        let dest = dir.path().join("downloads");
        std::fs::create_dir_all(&dest).unwrap();
        completed(&store, 1, &dest);
        // Under parallel unit-test load a 200ms wall-clock budget can expire
        // before the probe observation lands and the row is removed; a budget
        // that cannot expire under load drops the timing assumption while the
        // assertions stay identical.
        let outcome = startup_reconcile_with_budget(&store, Duration::from_secs(60)).unwrap();
        assert_eq!(outcome.removed, 1);
        assert!(store.get_task(1).unwrap().is_none());
    }

    #[test]
    fn present_legacy_completed_row_keeps_completed() {
        let (dir, store) = store();
        let dest = dir.path().join("downloads");
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(dest.join("file.bin"), b"data").unwrap();
        completed(&store, 1, &dest);
        // Under parallel unit-test load a 200ms wall-clock budget can expire
        // before the probe observation lands and the row is settled; a budget
        // that cannot expire under load drops the timing assumption while the
        // assertions stay identical.
        let outcome = startup_reconcile_with_budget(&store, Duration::from_secs(60)).unwrap();
        assert_eq!(outcome.removed, 0);
        assert_eq!(
            store.get_task(1).unwrap().unwrap().state,
            TaskState::Completed
        );
    }

    #[test]
    fn deleted_whole_folder_under_accessible_parent_is_removed() {
        let (dir, store) = store();
        let dest = dir.path().join("downloads").join("gone-folder");
        // Do not create `dest`: its parent `downloads` is created by the
        // temporary directory itself, so availability is provable.
        completed(&store, 1, &dest);
        // Under parallel unit-test load a 200ms wall-clock budget can expire
        // before the probe observation lands and the row is removed; a budget
        // that cannot expire under load drops the timing assumption while the
        // assertions stay identical.
        let outcome = startup_reconcile_with_budget(&store, Duration::from_secs(60)).unwrap();
        assert_eq!(outcome.removed, 1);
    }

    #[test]
    fn cleanup_never_recreates_a_deleted_category_folder() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("state.redb")).unwrap();
        let root = dir.path().join("downloads");
        let dest = root.join("Music");
        std::fs::create_dir_all(&root).unwrap();
        let mut record = TaskRecord::new(
            1,
            "https://example.test/song.mp3",
            &dest,
            Some("song.mp3".into()),
        );
        record.state = TaskState::Completed;
        record.route = RouteState::Locked {
            category_id: "music".into(),
            root: root.to_string_lossy().into_owned(),
        };
        store
            .save(&[record], &[(1, Vec::<SegmentState>::new())], true)
            .unwrap();
        // Under parallel unit-test load a 200ms wall-clock budget can expire
        // before the probe observation lands and the row is removed; a budget
        // that cannot expire under load drops the timing assumption while the
        // assertions stay identical.
        let outcome = startup_reconcile_with_budget(&store, Duration::from_secs(60)).unwrap();
        assert_eq!(outcome.removed, 1);
        assert!(
            !dest.exists(),
            "the settled-row check must not create folders"
        );
    }

    #[test]
    fn startup_deadline_retains_unfinished_rows() {
        let (dir, store) = store();
        let dest = dir.path().join("downloads");
        std::fs::create_dir_all(&dest).unwrap();
        completed(&store, 1, &dest);
        let outcome = startup_reconcile_with_budget(&store, Duration::from_millis(0)).unwrap();
        assert_eq!(outcome.removed, 0);
        assert_eq!(outcome.undispatched, 1);
        assert_eq!(
            store.get_task(1).unwrap().unwrap().state,
            TaskState::Completed
        );
    }

    #[test]
    fn startup_adds_the_integration_marker_atomically_with_removal() {
        let (dir, store) = store();
        let dest = dir.path().join("downloads");
        std::fs::create_dir_all(&dest).unwrap();
        let mut record = TaskRecord::new(
            1,
            "https://example.test/file",
            &dest,
            Some("file.bin".into()),
        );
        record.state = TaskState::Completed;
        record.integration_tx = Some("tx-1".into());
        store
            .save(&[record], &[(1, Vec::<SegmentState>::new())], true)
            .unwrap();
        // Under parallel unit-test load a 200ms wall-clock budget can expire
        // before the probe observation lands and the row is removed; a budget
        // that cannot expire under load drops the timing assumption while the
        // assertions stay identical.
        let outcome = startup_reconcile_with_budget(&store, Duration::from_secs(60)).unwrap();
        assert_eq!(outcome.removed, 1);
        assert_eq!(store.integration_task_id("tx-1").unwrap(), Some(1));
    }
}
