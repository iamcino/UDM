//! Persistence: one [`redb`] file holds every task, every segment, the settings
//! and the learned `Alt-Svc` (HTTP/3) endpoints.
//!
//! Why redb: ACID, crash-safe, zero-copy reads, no server, no external files,
//! and it needs no privileges beyond writing inside the user's data directory.
//!
//! Durability policy
//! * the periodic progress flush (every `persist_interval_ms`, default 1 s)
//!   commits with [`Durability::Immediate`]: redb's [`Durability::None`]
//!   keeps data *only in process memory* until a later durable commit, so a
//!   non-durable progress flush would be lost on any hard kill - defeating
//!   the whole point of resume. One small fsync per second is cheap.
//! * minor in-between updates (e.g. non-terminal state changes) may still
//!   use [`Durability::None`]; the next durable commit promotes them,
//! * everything that changes *what* a task is (creation, completion, deletion,
//!   settings) uses [`Durability::Immediate`].

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use redb::{
    Database, Durability, ReadableDatabase, ReadableTable, ReadableTableMetadata, TableDefinition,
};
use serde::{Deserialize, Serialize};

mod db;
pub mod managed;
pub mod records;

use crate::config::Settings;
use crate::error::{Error, Result};
use crate::net::AltSvcEntry;

pub use records::{
    is_part_file, ColumnLayout, IntakePreferences, RepresentationBound, RouteState, SegmentState,
    SortLayout, TaskRecord, TaskState, TransportKind, UiPreferences, HEADER_SCOPE_NONE, OPEN_ENDED,
};

/// Version 2 prevents older engines from ignoring a pending finalize intent.
/// Version 3 is the integration-marker fence: a pre-change v2 executable would
/// accept a v2 store, ignore the only remaining dedup evidence and re-add a
/// download after a lost association write. Version 4 adds the presentation-only
/// `ui_preferences.v1` table (A3 column/sort layout); it changes no task,
/// segment, route, finalization or integration record. Version 5 adds `queues.v1`,
/// `queue_members.v1`, `run_ledger.v1` and `speed_policies.v1` in the same
/// durable transaction as the marker. It writes no Main queue, no membership
/// and no default speed policy. Existing v1-named tables/rows are retained
/// when the schema marker is upgraded. This is an internal store change, not
/// the product version.
pub const SCHEMA_VERSION: u32 = 5;

/// The error of a paused task that was running when UDM last closed. It goes
/// away once the user says what to do with the task.
pub const INTERRUPTED: &str = "interrupted by a previous session";

const TASKS: TableDefinition<u64, &[u8]> = TableDefinition::new("tasks.v1");
const SEGMENTS: TableDefinition<u64, &[u8]> = TableDefinition::new("segments.v1");
const META: TableDefinition<&str, &[u8]> = TableDefinition::new("meta.v1");
const COUNTERS: TableDefinition<&str, u64> = TableDefinition::new("counters.v1");
const ALT_SVC: TableDefinition<&str, &[u8]> = TableDefinition::new("alt_svc.v1");
/// Browser-integration dedup evidence retained after an automatic record removal.
/// Keyed by transaction id, value is the original task id. The marker lives
/// as long as the coordinator journal entry for the same transaction.
const INTEGRATION_MARKERS: TableDefinition<&str, u64> = TableDefinition::new("integration_markers.v1");
/// Presentation-only column/sort layout (A3, schema 4). Never read by the
/// engine's transfer, admission or routing paths.
const UI_PREFERENCES: TableDefinition<&str, &[u8]> = TableDefinition::new("ui_preferences.v1");

const SETTINGS_KEY: &str = "settings";
const SCHEMA_KEY: &str = "schema_version";
const TASK_ID_COUNTER: &str = "task_id";
const UI_PREFERENCES_KEY: &str = "layout";
/// A4 intake opt-in rides the same `ui_preferences.v1` table under its own
/// key, additive at schema 4: no migration, and the A3 layout record and its
/// acceptance tests are untouched.
const INTAKE_PREFERENCES_KEY: &str = "intake";

/// A task together with its segment layout, as loaded from disk.
#[derive(Clone, Debug)]
pub struct StoredTask {
    pub record: TaskRecord,
    pub segments: Vec<SegmentState>,
}

/// Summary numbers for the About view / `udm-cli doctor`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct StoreStats {
    pub tasks: u64,
    pub active: u64,
    pub completed: u64,
    pub failed: u64,
    pub bytes_on_disk: u64,
    pub db_bytes: u64,
    pub alt_svc_entries: u64,
    pub schema_version: u32,
}

/// Handle to the redb database.
///
/// Cheap to clone-by-`Arc`; all operations are short transactions.
#[derive(Debug)]
pub struct Store {
    db: db::Db,
    path: PathBuf,
    /// In-memory mirror of the `Alt-Svc` table so transport selection never
    /// blocks on a read transaction.
    alt_svc_cache: Mutex<std::collections::HashMap<String, AltSvcEntry>>,
    /// Fault injection for tests: while non-zero, `save` decrements it and
    /// fails, so fixtures can prove behaviour when a durable write fails
    /// (the G2 route-lock persist is the critical case). Armed only through
    /// [`Store::fail_next_saves`], which integration tests use via the
    /// engine handle; it is never armed in production paths.
    fail_saves: std::sync::atomic::AtomicU32,
    /// Fault injection for tests of the settings write that quick-add waits
    /// on. While non-zero, [`Store::save_settings`] decrements it and fails
    /// before touching the database. Task [`Store::save`] does not consume
    /// this counter. Armed only through [`Store::fail_next_settings_saves`];
    /// production leaves it at zero.
    fail_settings_saves: std::sync::atomic::AtomicU32,
    /// Phase-scoped fault injection for tests: while `true`, EVERY `save`
    /// fails. Fixtures that need a whole phase of persistence failure
    /// (arm -> act -> clear -> act) use [`Store::set_save_failure`]
    /// instead of a huge `fail_next_saves` count: a countdown is consumed
    /// by unrelated background saves, so how many failures remain at
    /// clear time is unknowable and one can land in the cleared phase.
    /// The switch has no quantity - a save fails if and only if it starts
    /// while the switch is on. Never armed in production paths.
    fail_all_saves: std::sync::atomic::AtomicBool,
    /// Test hook invoked once inside [`Store::save`], before the write, so a
    /// fixture can move a task's persist epoch while a saver is in the
    /// commit it must not leave as the last pair. Production leaves it empty.
    save_observer: Mutex<SaveObserver>,
    /// Fault injection for the automatic record deletion. While non-zero,
    /// [`Store::delete_task_with_integration_marker`] fails before touching the
    /// database. Armed only by tests; production leaves it at zero.
    fail_deletes: std::sync::atomic::AtomicU32,
}

#[derive(Default)]
struct SaveObserver {
    hook: Option<std::sync::Arc<dyn Fn() + Send + Sync>>,
}

impl std::fmt::Debug for SaveObserver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SaveObserver")
            .field("armed", &self.hook.is_some())
            .finish()
    }
}

/// True when the database at `path` holds user data: any task row,
/// any saved settings, any UI preference, queue, queue membership or
/// speed policy row. Bookkeeping tables (schema version, counters,
/// alt-svc cache, integration markers, run ledger) do not count - a
/// store that was created by a first start and never used must read
/// as empty.
///
/// Read-only and side-effect free: the file is opened through
/// `ReadOnlyDatabase`, never created, never locked for writing and
/// never repaired. A missing or unreadable file - including one a
/// crashed writer left needing repair - counts as NO data; the one
/// caller (the startup heal in `crate::paths`) treats that as the
/// conservative answer for its direction and never deletes the file
/// either way.
pub(crate) fn db_has_user_data(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let Ok(db) = redb::ReadOnlyDatabase::open(path) else {
        return false;
    };
    let Ok(txn) = db.begin_read() else {
        return false;
    };
    fn any_row<K: redb::Key, V: redb::Value>(
        txn: &redb::ReadTransaction,
        table: TableDefinition<K, V>,
    ) -> bool {
        txn.open_table(table)
            .map(|table| table.len().map(|n| n > 0).unwrap_or(false))
            .unwrap_or(false)
    }
    let settings = txn
        .open_table(META)
        .map(|meta| {
            meta.get(SETTINGS_KEY)
                .map(|row| row.is_some())
                .unwrap_or(false)
        })
        .unwrap_or(false);
    settings
        || any_row(&txn, TASKS)
        || any_row(&txn, UI_PREFERENCES)
        || any_row(&txn, managed::QUEUES)
        || any_row(&txn, managed::QUEUE_MEMBERS)
        || any_row(&txn, managed::SPEED_POLICIES)
}

impl Store {
    /// Open (creating if needed) the database at `path`.
    pub fn open(path: impl AsRef<Path>) -> Result<Store> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| Error::io(parent.to_path_buf(), e))?;
        }
        let db = match db::Db::create(&path) {
            Ok(db) => db,
            Err(first) => {
                // A hard process abort (the pre-fix GUI overflowed its main
                // thread stack before the window opened) can leave the file
                // header half-written. Quarantine the unreadable file next to
                // itself and start fresh: a download manager that refuses to
                // launch is worse than one that launches with an empty list.
                let text = first.to_string().to_ascii_lowercase();
                let corrupt = text.contains("magic") || text.contains("not a redb database");
                if !corrupt {
                    return Err(map_db_error(&path, first));
                }
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let quarantined = path.with_file_name(format!("{name}.corrupt-{stamp}"));
                tracing::warn!(
                    path = %path.display(),
                    quarantined = %quarantined.display(),
                    error = %first,
                    "database header unreadable - moving the damaged file aside and starting fresh"
                );
                fs::rename(&path, &quarantined).map_err(|e| Error::io(path.clone(), e))?;
                db::Db::create(&path).map_err(|e| map_db_error(&path, e))?
            }
        };
        let store = Store {
            db,
            path,
            alt_svc_cache: Mutex::new(Default::default()),
            fail_saves: std::sync::atomic::AtomicU32::new(0),
            fail_settings_saves: std::sync::atomic::AtomicU32::new(0),
            fail_all_saves: std::sync::atomic::AtomicBool::new(false),
            save_observer: Mutex::new(SaveObserver::default()),
            fail_deletes: std::sync::atomic::AtomicU32::new(0),
        };
        store.migrate()?;
        store.load_alt_svc_cache()?;
        Ok(store)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// True once after the file was opened again because a write had failed.
    /// Records saved without a flush are gone then and need a new save.
    pub(crate) fn take_reopened(&self) -> bool {
        self.db.take_reopened()
    }

    /// Database file size in bytes.
    pub fn file_size(&self) -> u64 {
        fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0)
    }

    /// Reconcile durable local finalization intents before displaying task
    /// status. This performs no network requests and preserves ambiguous files.
    pub fn recover_finalizations(&self) -> Result<()> {
        crate::finalize::recover(self)
    }

    // ---------------------------------------------------------------- schema

    fn migrate(&self) -> Result<()> {
        let txn = self.db.begin_write().map_err(map_txn)?;
        // Make sure every table exists even when empty.
        drop(txn.open_table(TASKS).map_err(map_table)?);
        drop(txn.open_table(SEGMENTS).map_err(map_table)?);
        drop(txn.open_table(COUNTERS).map_err(map_table)?);
        drop(txn.open_table(ALT_SVC).map_err(map_table)?);
        // Created before the equal-version early return so an existing store
        // receives the marker table in the same transaction that records the
        // schema version.
        drop(txn.open_table(INTEGRATION_MARKERS).map_err(map_table)?);
        // Schema 4: the presentation-only layout table is created in the same
        // durable transaction that bumps the marker, so a v3 store upgrades
        // atomically. Failure leaves the old version and every record intact.
        drop(txn.open_table(UI_PREFERENCES).map_err(map_table)?);
        // Schema 5: these four tables are created in this same write
        // transaction, before the marker is read. A failure aborts the
        // transaction, so the marker and every existing row stay unchanged
        // and no partial B1 table set can commit. No directory, Main queue
        // or default policy row is inserted here. Absent rows mean the
        // feature is off.
        drop(txn.open_table(managed::QUEUES).map_err(map_table)?);
        drop(txn.open_table(managed::QUEUE_MEMBERS).map_err(map_table)?);
        drop(txn.open_table(managed::RUN_LEDGER).map_err(map_table)?);
        drop(txn.open_table(managed::SPEED_POLICIES).map_err(map_table)?);
        let existing: Option<u32> = {
            let meta = txn.open_table(META).map_err(map_table)?;
            // Bind first: a match-scrutinee temporary in tail position would
            // outlive `meta` (and with it the borrow of the guard).
            let found = meta.get(SCHEMA_KEY).map_err(map_table)?;
            match found {
                Some(guard) => {
                    let raw = guard.value();
                    Some(u32::from_le_bytes(raw.try_into().unwrap_or([0; 4])))
                }
                None => None,
            }
        };
        match existing {
            Some(v) if v > SCHEMA_VERSION => {
                drop(txn);
                return Err(Error::Storage(format!(
                    "database schema version {v} is newer than this build supports ({SCHEMA_VERSION}); \
                     refusing to open it to avoid data loss"
                )));
            }
            Some(v) if v == SCHEMA_VERSION => {
                txn.commit().map_err(map_commit)?;
                return Ok(());
            }
            _ => {}
        }
        {
            let mut meta = txn.open_table(META).map_err(map_table)?;
            meta.insert(SCHEMA_KEY, &SCHEMA_VERSION.to_le_bytes().to_vec()[..])
                .map_err(map_table)?;
        }
        txn.commit().map_err(map_commit)?;
        tracing::info!(version = SCHEMA_VERSION, "database schema initialised");
        Ok(())
    }

    // ---------------------------------------------------------------- ids

    /// Allocate the next task id (monotonic, never reused).
    pub fn next_task_id(&self) -> Result<u64> {
        let txn = self.db.begin_write().map_err(map_txn)?;
        let id = {
            let mut counters = txn.open_table(COUNTERS).map_err(map_table)?;
            let current = counters
                .get(TASK_ID_COUNTER)
                .map_err(map_table)?
                .map(|g| g.value())
                .unwrap_or(0);
            let next = current + 1;
            counters.insert(TASK_ID_COUNTER, &next).map_err(map_table)?;
            next
        };
        txn.commit().map_err(map_commit)?;
        Ok(id)
    }

    // ---------------------------------------------------------------- tasks

    /// Insert or update a task (durable).
    pub fn put_task(&self, record: &TaskRecord) -> Result<()> {
        self.save(&[record.clone()], &[], true)
    }

    /// Persist tasks and (optionally) their segment layouts in one transaction.
    ///
    /// `segments` entries whose vector is empty are left untouched, so callers
    /// can update just the records.
    /// Make the next `count` calls to [`Store::save`] fail as if the
    /// durable write had failed, without touching the database. Exists for
    /// failure-injection fixtures; never called by production code.
    pub fn fail_next_saves(&self, count: u32) {
        self.fail_saves
            .store(count, std::sync::atomic::Ordering::SeqCst);
    }

    /// Make the next `count` automatic record deletions fail. Tests only.
    pub fn fail_next_deletes(&self, count: u32) {
        self.fail_deletes
            .store(count, std::sync::atomic::Ordering::SeqCst);
    }

    /// Arm or clear phase-scoped save failure: while armed, every call
    /// to [`Store::save`] fails. Exists for failure-injection fixtures
    /// that exercise a whole phase of persistence failure; never called
    /// by production code. See the `fail_all_saves` field note for why
    /// this is a switch and not a count.
    pub fn set_save_failure(&self, on: bool) {
        self.fail_all_saves
            .store(on, std::sync::atomic::Ordering::SeqCst);
    }

    /// Arm a one-shot hook that runs inside the next [`Store::save`], before
    /// the database write. The hook is taken, so a retry of that save does
    /// not run it again. Production never calls this.
    pub fn arm_save_observer(&self, hook: std::sync::Arc<dyn Fn() + Send + Sync>) {
        self.observer_mut().hook = Some(hook);
    }

    fn observer_mut(&self) -> std::sync::MutexGuard<'_, SaveObserver> {
        match self.save_observer.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    pub fn save(
        &self,
        records: &[TaskRecord],
        segments: &[(u64, Vec<SegmentState>)],
        durable: bool,
    ) -> Result<()> {
        if self
            .fail_all_saves
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Err(Error::Storage("injected save failure (test fault)".into()));
        }
        let mut armed = self.fail_saves.load(std::sync::atomic::Ordering::SeqCst);
        while armed > 0 {
            match self.fail_saves.compare_exchange_weak(
                armed,
                armed - 1,
                std::sync::atomic::Ordering::SeqCst,
                std::sync::atomic::Ordering::SeqCst,
            ) {
                Ok(_) => {
                    return Err(Error::Storage("injected save failure (test fault)".into()));
                }
                Err(actual) => armed = actual,
            }
        }
        if records.is_empty() && segments.is_empty() {
            return Ok(());
        }
        let observer = self.observer_mut().hook.take();
        if let Some(observer) = observer {
            observer();
        }
        let mut txn = self.db.begin_write().map_err(map_txn)?;
        if !durable {
            // In-memory-only commit (redb: `None` never reaches the file on its
            // own). Only safe for interim updates that the periodic durable
            // progress flush will promote within ~1 s; a hard kill may lose
            // them, which is acceptable for these.
            let _ = txn.set_durability(Durability::None);
        }
        {
            let mut tasks = txn.open_table(TASKS).map_err(map_table)?;
            for record in records {
                // A completed task no longer needs its captured browser
                // context: the sealed blob is not written (D4.5, A29).
                let json = if record.state == crate::TaskState::Completed
                    && record.context_sealed.is_some()
                {
                    let mut wiped = record.clone();
                    wiped.context_sealed = None;
                    serde_json::to_vec(&wiped)?
                } else {
                    serde_json::to_vec(record)?
                };
                tasks.insert(record.id, &json[..]).map_err(map_table)?;
            }
        }
        if !segments.is_empty() {
            let mut table = txn.open_table(SEGMENTS).map_err(map_table)?;
            for (id, segs) in segments {
                let json = serde_json::to_vec(segs)?;
                table.insert(*id, &json[..]).map_err(map_table)?;
            }
        }
        txn.commit().map_err(map_commit)?;
        Ok(())
    }

    pub fn get_task(&self, id: u64) -> Result<Option<TaskRecord>> {
        let txn = self.db.begin_read().map_err(map_txn)?;
        let table = txn.open_table(TASKS).map_err(map_table)?;
        Ok(match table.get(id).map_err(map_table)? {
            Some(guard) => Some(serde_json::from_slice(guard.value())?),
            None => None,
        })
    }

    pub fn get_segments(&self, id: u64) -> Result<Vec<SegmentState>> {
        let txn = self.db.begin_read().map_err(map_txn)?;
        let table = txn.open_table(SEGMENTS).map_err(map_table)?;
        Ok(match table.get(id).map_err(map_table)? {
            Some(guard) => serde_json::from_slice(guard.value())?,
            None => Vec::new(),
        })
    }

    /// Every stored task, oldest first.
    pub fn list_tasks(&self) -> Result<Vec<StoredTask>> {
        let txn = self.db.begin_read().map_err(map_txn)?;
        let tasks = txn.open_table(TASKS).map_err(map_table)?;
        let segments = txn.open_table(SEGMENTS).map_err(map_table)?;
        let mut out = Vec::new();
        for entry in tasks.iter().map_err(map_table)? {
            let (key, value) = entry.map_err(map_table)?;
            let id = key.value();
            let record: TaskRecord = match serde_json::from_slice(value.value()) {
                Ok(r) => r,
                Err(e) => {
                    tracing::warn!(id, "skipping unreadable task record: {e}");
                    continue;
                }
            };
            let segs = match segments.get(id).map_err(map_table)? {
                Some(guard) => serde_json::from_slice(guard.value()).unwrap_or_default(),
                None => Vec::new(),
            };
            out.push(StoredTask {
                record,
                segments: segs,
            });
        }
        out.sort_by_key(|t| t.record.created_at);
        Ok(out)
    }

    pub fn delete_task(&self, id: u64) -> Result<()> {
        let txn = self.db.begin_write().map_err(map_txn)?;
        {
            let mut tasks = txn.open_table(TASKS).map_err(map_table)?;
            tasks.remove(id).map_err(map_table)?;
            let mut segments = txn.open_table(SEGMENTS).map_err(map_table)?;
            segments.remove(id).map_err(map_table)?;
        }
        // Membership, the file speed override and this task's intents leave
        // with the task row. A failure here aborts the whole delete.
        managed::purge_task(&txn, id)?;
        txn.commit().map_err(map_commit)?;
        Ok(())
    }

    /// Delete a task and, for a browser-integration task, insert its dedup marker
    /// in the same transaction. Conflicting tx/id evidence aborts without
    /// mutating anything: the marker is never silently overwritten.
    pub fn delete_task_with_integration_marker(&self, id: u64, integration_tx: Option<&str>) -> Result<()> {
        if self.fail_deletes.load(std::sync::atomic::Ordering::SeqCst) > 0 {
            self.fail_deletes
                .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            return Err(Error::Storage(
                "injected deletion failure (test fault)".into(),
            ));
        }
        let txn = self.db.begin_write().map_err(map_txn)?;
        if let Some(tx) = integration_tx {
            let mut markers = txn.open_table(INTEGRATION_MARKERS).map_err(map_table)?;
            let existing_id = markers
                .get(tx)
                .map_err(map_table)?
                .map(|guard| guard.value());
            if let Some(existing_id) = existing_id {
                if existing_id != id {
                    drop(markers);
                    drop(txn);
                    return Err(Error::Storage(format!(
                        "integration marker conflict for transaction {tx}: task {existing_id} is already recorded"
                    )));
                }
            }
            markers.insert(tx, id).map_err(map_table)?;
        }
        {
            let mut tasks = txn.open_table(TASKS).map_err(map_table)?;
            tasks.remove(id).map_err(map_table)?;
            let mut segments = txn.open_table(SEGMENTS).map_err(map_table)?;
            segments.remove(id).map_err(map_table)?;
        }
        // Same managed-row cleanup as `delete_task`, including the reaper,
        // which calls this path. A marker conflict returned above commits
        // nothing, so those rows stay.
        managed::purge_task(&txn, id)?;
        txn.commit().map_err(map_commit)?;
        Ok(())
    }

    /// Authoritative browser-integration lookup over live rows and durable removed
    /// markers. Returns `Err` on any store/table/decode/conflicting-marker
    /// failure so callers can retain association_pending and must not Add.
    pub fn integration_task_id(&self, tx: &str) -> Result<Option<u64>> {
        let txn = self.db.begin_read().map_err(map_txn)?;
        let marker = {
            let markers = txn.open_table(INTEGRATION_MARKERS).map_err(map_table)?;
            markers
                .get(tx)
                .map_err(map_table)?
                .map(|guard| guard.value())
        };
        let tasks = txn.open_table(TASKS).map_err(map_table)?;
        let mut live: Option<u64> = None;
        for entry in tasks.iter().map_err(map_table)? {
            let (_, value) = entry.map_err(map_table)?;
            let record: TaskRecord = serde_json::from_slice(value.value())?;
            if record.integration_tx.as_deref() == Some(tx) {
                if live.is_some_and(|previous| previous != record.id) {
                    return Err(Error::Storage(format!(
                        "conflicting live integration rows for transaction {tx}"
                    )));
                }
                live = Some(record.id);
            }
        }
        match (marker, live) {
            (Some(marker), Some(live)) if marker != live => Err(Error::Storage(format!(
                "conflicting integration evidence for transaction {tx}: marker {marker}, live {live}"
            ))),
            (Some(marker), _) => Ok(Some(marker)),
            (None, Some(live)) => Ok(Some(live)),
            (None, None) => Ok(None),
        }
    }

    // ------------------------------------------------------- managed queues

    /// Load the schema-5 queue, membership, run-ledger and speed-policy
    /// records. Empty tables are the disabled feature: no Main queue and no
    /// default policy row is invented here.
    pub fn load_managed(&self) -> Result<managed::ManagedSnapshot> {
        managed::load(self)
    }

    /// Replace queue, membership and speed-policy rows in one transaction.
    /// The run ledger is not touched. Invalid records are refused before any
    /// write.
    pub fn save_managed(&self, queues: &managed::ManagedQueues) -> Result<()> {
        managed::save(self, queues)
    }

    /// Replace queue records and, in the same transaction, journal intents
    /// and rewrite the listed task rows. Used when a gate change and its
    /// journal must commit together. The speed row is whatever `queues.speed`
    /// says (absent clears it).
    pub fn commit_managed(
        &self,
        queues: &managed::ManagedQueues,
        tasks: &[TaskRecord],
        intents: &[managed::IntentRecord],
    ) -> Result<()> {
        managed::commit(self, queues, tasks, intents)
    }

    /// Journal one intent at its exact revision and advance the high-water
    /// in the same transaction. A new revision must be Pending and exactly
    /// `high_water + 1`. An existing revision may only change state.
    pub fn journal_intent(&self, intent: &managed::IntentRecord) -> Result<()> {
        managed::journal_intent(self, intent)
    }

    /// When each queue runs by itself.
    pub fn load_schedules(
        &self,
    ) -> Result<std::collections::BTreeMap<u64, managed::ScheduleRecord>> {
        managed::load_schedules(self)
    }

    /// Replace one queue's plan. `None` removes it.
    pub fn save_schedule(
        &self,
        queue: u64,
        record: Option<&managed::ScheduleRecord>,
    ) -> Result<()> {
        managed::save_schedule(self, queue, record)
    }

    /// Remove acknowledged and aborted intent rows. The high-water key is left as it is.
    pub fn prune_acknowledged_intents(&self) -> Result<usize> {
        managed::prune_acknowledged(self)
    }

    /// Insert a paused task and its queue membership in one transaction.
    /// The id must already have been allocated; a crash can waste an id and
    /// cannot duplicate the task.
    pub fn add_managed(
        &self,
        record: &TaskRecord,
        segments: &[SegmentState],
        member: &managed::MemberRecord,
    ) -> Result<()> {
        managed::add_managed(self, record, segments, member)
    }

    /// Store-level startup coordinator shared by the Engine and CLI `list`.
    pub fn startup_reconcile(&self) -> Result<crate::cleanup::StartupReconcile> {
        crate::cleanup::startup_reconcile(self)
    }

    /// Rewrite the state of every task that was active when udm exited (or
    /// crashed) to `Paused`, so nothing resumes without the user asking.
    pub fn recover_interrupted(&self) -> Result<u32> {
        let mut changed = Vec::new();
        for stored in self.list_tasks()? {
            if stored.record.state.was_interrupted() {
                let mut record = stored.record;
                record.state = TaskState::Paused;
                record.error = Some(INTERRUPTED.to_string());
                changed.push(record);
            }
        }
        if !changed.is_empty() {
            self.save(&changed, &[], true)?;
        }
        Ok(changed.len() as u32)
    }

    // ---------------------------------------------------------------- settings

    pub fn load_settings(&self) -> Result<Option<Settings>> {
        let txn = self.db.begin_read().map_err(map_txn)?;
        let meta = txn.open_table(META).map_err(map_table)?;
        Ok(match meta.get(SETTINGS_KEY).map_err(map_table)? {
            Some(guard) => Some(Settings::from_json(guard.value())?),
            None => None,
        })
    }

    /// Make the next `count` calls to [`Store::save_settings`] fail before
    /// the database write. Exists so a caller that waits on the write can
    /// be shown the failure. Never called by production code.
    pub fn fail_next_settings_saves(&self, count: u32) {
        self.fail_settings_saves
            .store(count, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        let mut armed = self
            .fail_settings_saves
            .load(std::sync::atomic::Ordering::SeqCst);
        while armed > 0 {
            match self.fail_settings_saves.compare_exchange_weak(
                armed,
                armed - 1,
                std::sync::atomic::Ordering::SeqCst,
                std::sync::atomic::Ordering::SeqCst,
            ) {
                Ok(_) => {
                    return Err(Error::Storage(
                        "injected settings save failure (test fault)".into(),
                    ));
                }
                Err(actual) => armed = actual,
            }
        }
        let json = settings.to_json()?;
        let txn = self.db.begin_write().map_err(map_txn)?;
        {
            let mut meta = txn.open_table(META).map_err(map_table)?;
            meta.insert(SETTINGS_KEY, &json[..]).map_err(map_table)?;
        }
        txn.commit().map_err(map_commit)?;
        Ok(())
    }

    // -------------------------------------------------------- ui preferences

    /// Presentation-only column/sort layout (A3). `None` on a store that has
    /// never saved a layout (including one upgraded from schema 3), so the GUI
    /// falls back to its shipped default. Never read by transfer/admission/routing.
    pub fn load_ui_preferences(&self) -> Result<Option<UiPreferences>> {
        let txn = self.db.begin_read().map_err(map_txn)?;
        let table = txn.open_table(UI_PREFERENCES).map_err(map_table)?;
        Ok(match table.get(UI_PREFERENCES_KEY).map_err(map_table)? {
            Some(guard) => {
                Some(serde_json::from_slice(guard.value()).map_err(|e| {
                    Error::Storage(format!("ui_preferences record is corrupt: {e}"))
                })?)
            }
            None => None,
        })
    }

    /// Durably persist the column/sort layout in one transaction. Widths must
    /// be finite and positive; an invalid record is refused, never coerced to a
    /// permissive default. A failed commit leaves the previous layout intact.
    pub fn save_ui_preferences(&self, prefs: &UiPreferences) -> Result<()> {
        for col in &prefs.columns {
            if !col.width.is_finite() || col.width <= 0.0 {
                return Err(Error::Storage(format!(
                    "invalid width {} for column '{}'; refusing to save",
                    col.width, col.id
                )));
            }
        }
        let json = serde_json::to_vec(prefs)
            .map_err(|e| Error::Storage(format!("ui_preferences serialize: {e}")))?;
        let txn = self.db.begin_write().map_err(map_txn)?;
        {
            let mut table = txn.open_table(UI_PREFERENCES).map_err(map_table)?;
            table
                .insert(UI_PREFERENCES_KEY, &json[..])
                .map_err(map_table)?;
        }
        txn.commit().map_err(map_commit)?;
        Ok(())
    }

    /// A4 clipboard/drop intake opt-in, an additive key in `ui_preferences.v1`.
    /// `None` on a store that never saved it (including one upgraded from an
    /// older schema), so monitoring defaults off. Never read by transfer,
    /// admission or routing.
    pub fn load_intake_preferences(&self) -> Result<Option<IntakePreferences>> {
        let txn = self.db.begin_read().map_err(map_txn)?;
        let table = txn.open_table(UI_PREFERENCES).map_err(map_table)?;
        Ok(
            match table.get(INTAKE_PREFERENCES_KEY).map_err(map_table)? {
                Some(guard) => Some(serde_json::from_slice(guard.value()).map_err(|e| {
                    Error::Storage(format!("intake_preferences record is corrupt: {e}"))
                })?),
                None => None,
            },
        )
    }

    /// Durably persist the intake opt-in in one transaction. A failed commit
    /// leaves the previous record intact.
    pub fn save_intake_preferences(&self, prefs: &IntakePreferences) -> Result<()> {
        let json = serde_json::to_vec(prefs)
            .map_err(|e| Error::Storage(format!("intake_preferences serialize: {e}")))?;
        let txn = self.db.begin_write().map_err(map_txn)?;
        {
            let mut table = txn.open_table(UI_PREFERENCES).map_err(map_table)?;
            table
                .insert(INTAKE_PREFERENCES_KEY, &json[..])
                .map_err(map_table)?;
        }
        txn.commit().map_err(map_commit)?;
        Ok(())
    }

    // ---------------------------------------------------------------- alt-svc

    fn load_alt_svc_cache(&self) -> Result<()> {
        let txn = self.db.begin_read().map_err(map_txn)?;
        let table = txn.open_table(ALT_SVC).map_err(map_table)?;
        let mut map = self
            .alt_svc_cache
            .lock()
            .map_err(|_| Error::Storage("alt-svc cache lock poisoned".into()))?;
        map.clear();
        for entry in table.iter().map_err(map_table)? {
            let (key, value) = entry.map_err(map_table)?;
            if let Ok(e) = serde_json::from_slice::<AltSvcEntry>(value.value()) {
                map.insert(key.value().to_string(), e);
            }
        }
        Ok(())
    }

    /// Every cached HTTP/3 endpoint (used by the Settings view).
    pub fn alt_svc_all(&self) -> Result<Vec<AltSvcEntry>> {
        let map = self
            .alt_svc_cache
            .lock()
            .map_err(|_| Error::Storage("alt-svc cache lock poisoned".into()))?;
        let mut out: Vec<AltSvcEntry> = map.values().cloned().collect();
        out.sort_by(|a, b| a.origin.cmp(&b.origin));
        Ok(out)
    }

    /// Remove expired entries from cache and disk; returns how many were dropped.
    pub fn alt_svc_prune(&self, now_millis: i64, max_age_secs: u64) -> Result<usize> {
        let expired: Vec<String> = {
            let map = self
                .alt_svc_cache
                .lock()
                .map_err(|_| Error::Storage("alt-svc cache lock poisoned".into()))?;
            map.iter()
                .filter(|(_, e)| !e.is_valid(now_millis, max_age_secs))
                .map(|(k, _)| k.clone())
                .collect()
        };
        if expired.is_empty() {
            return Ok(0);
        }
        {
            let mut map = self
                .alt_svc_cache
                .lock()
                .map_err(|_| Error::Storage("alt-svc cache lock poisoned".into()))?;
            for key in &expired {
                map.remove(key);
            }
        }
        let txn = self.db.begin_write().map_err(map_txn)?;
        {
            let mut table = txn.open_table(ALT_SVC).map_err(map_table)?;
            for key in &expired {
                table.remove(key.as_str()).map_err(map_table)?;
            }
        }
        txn.commit().map_err(map_commit)?;
        Ok(expired.len())
    }

    // ---------------------------------------------------------------- stats

    pub fn stats(&self) -> Result<StoreStats> {
        let mut stats = StoreStats {
            db_bytes: self.file_size(),
            schema_version: SCHEMA_VERSION,
            ..Default::default()
        };
        let txn = self.db.begin_read().map_err(map_txn)?;
        let tasks = txn.open_table(TASKS).map_err(map_table)?;
        for entry in tasks.iter().map_err(map_table)? {
            let (_, value) = entry.map_err(map_table)?;
            if let Ok(record) = serde_json::from_slice::<TaskRecord>(value.value()) {
                stats.tasks += 1;
                match record.state {
                    TaskState::Completed => stats.completed += 1,
                    TaskState::Failed => stats.failed += 1,
                    s if s.is_active() || s == TaskState::Queued => stats.active += 1,
                    _ => {}
                }
            }
        }
        let segments = txn.open_table(SEGMENTS).map_err(map_table)?;
        for entry in segments.iter().map_err(map_table)? {
            let (_, value) = entry.map_err(map_table)?;
            if let Ok(segs) = serde_json::from_slice::<Vec<SegmentState>>(value.value()) {
                stats.bytes_on_disk += segs.iter().map(|s| s.done).sum::<u64>();
            }
        }
        stats.alt_svc_entries = self.alt_svc_all()?.len() as u64;
        Ok(stats)
    }
}

// ---------------------------------------------------------------------------
// AltSvcStore implementation (the net layer only knows the trait)
// ---------------------------------------------------------------------------

impl crate::net::AltSvcStore for Store {
    fn get(&self, origin: &str) -> Option<AltSvcEntry> {
        let map = self.alt_svc_cache.lock().ok()?;
        map.get(&origin.to_ascii_lowercase()).cloned()
    }

    fn put(&self, entry: AltSvcEntry) {
        let key = entry.origin.to_ascii_lowercase();
        if let Ok(mut map) = self.alt_svc_cache.lock() {
            map.insert(key.clone(), entry.clone());
        }
        let txn = match self.db.begin_write() {
            Ok(t) => t,
            Err(e) => {
                tracing::warn!("cannot persist alt-svc entry: {e}");
                return;
            }
        };
        let json = match serde_json::to_vec(&entry) {
            Ok(j) => j,
            Err(_) => return,
        };
        let result = {
            let mut table = match txn.open_table(ALT_SVC) {
                Ok(t) => t,
                Err(_) => return,
            };
            table.insert(key.as_str(), &json[..]).map(|_| ())
        };
        if result.is_err() || txn.commit().is_err() {
            tracing::debug!("alt-svc entry for {key} was not persisted");
        }
    }

    fn record_failure(&self, origin: &str) {
        let key = origin.to_ascii_lowercase();
        let mut entry = match self.get(&key) {
            Some(e) => e,
            None => return,
        };
        entry.record_failure();
        self.put(entry);
    }

    fn record_success(&self, origin: &str) {
        let key = origin.to_ascii_lowercase();
        if let Some(mut entry) = self.get(&key) {
            if entry.failures == 0 {
                return;
            }
            entry.failures = 0;
            self.put(entry);
        }
    }
}

// ---------------------------------------------------------------------------
// error mapping
// ---------------------------------------------------------------------------

fn map_db_error(path: &Path, e: impl std::fmt::Display) -> Error {
    let text = e.to_string();
    if text.to_ascii_lowercase().contains("lock") {
        Error::DatabaseLocked(dunce::simplified(path).to_path_buf())
    } else {
        Error::Storage(text)
    }
}

fn map_txn(e: impl std::fmt::Display) -> Error {
    Error::Storage(e.to_string())
}

fn map_table(e: impl std::fmt::Display) -> Error {
    Error::Storage(e.to_string())
}

fn map_commit(e: impl std::fmt::Display) -> Error {
    Error::Storage(e.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn v1_upgrade_preserves_tasks_and_future_schema_is_refused() {
        use super::*;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("schema.redb");
        let store = Store::open(&path).unwrap();
        let record = TaskRecord::new(
            1,
            "https://example.test/file",
            dir.path(),
            Some("file".into()),
        );
        store
            .save(
                &[record.clone()],
                &[(1, vec![SegmentState::new(0, 0, 7)])],
                true,
            )
            .unwrap();
        let transaction = store.db.begin_write().unwrap();
        {
            let mut meta = transaction.open_table(META).unwrap();
            meta.insert(SCHEMA_KEY, 1u32.to_le_bytes().as_slice())
                .unwrap();
        }
        transaction.commit().unwrap();
        drop(store);
        let upgraded = Store::open(&path).unwrap();
        assert_eq!(upgraded.get_task(1).unwrap().unwrap().url, record.url);
        assert_eq!(upgraded.get_segments(1).unwrap().len(), 1);
        let transaction = upgraded.db.begin_write().unwrap();
        {
            let mut meta = transaction.open_table(META).unwrap();
            assert_eq!(
                meta.get(SCHEMA_KEY).unwrap().unwrap().value(),
                &5u32.to_le_bytes()
            );
            meta.insert(SCHEMA_KEY, 6u32.to_le_bytes().as_slice())
                .unwrap();
        }
        transaction.commit().unwrap();
        drop(upgraded);
        assert!(
            matches!(Store::open(&path), Err(Error::Storage(message)) if message.contains("newer than this build"))
        );
    }

    use super::*;
    use crate::net::AltSvcStore;
    use crate::util;

    fn tmp_db() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("test.redb")).unwrap();
        (dir, store)
    }

    #[test]
    fn round_trips_tasks_and_segments() {
        let (_dir, store) = tmp_db();
        let id = store.next_task_id().unwrap();
        assert_eq!(id, 1);
        let mut record = TaskRecord::new(
            id,
            "https://x.example/f.bin",
            Path::new("/tmp"),
            Some("f.bin".into()),
        );
        record.total_size = Some(300);
        store.put_task(&record).unwrap();
        store
            .save(
                &[],
                &[(
                    id,
                    vec![
                        SegmentState::new(0, 0, 99),
                        SegmentState::new(1, 100, 199),
                        SegmentState::new(2, 200, 299),
                    ],
                )],
                true,
            )
            .unwrap();

        let loaded = store.get_task(id).unwrap().unwrap();
        assert_eq!(loaded.filename, "f.bin");
        assert_eq!(loaded.total_size, Some(300));
        assert_eq!(store.get_segments(id).unwrap().len(), 3);
        assert_eq!(store.list_tasks().unwrap().len(), 1);

        store.delete_task(id).unwrap();
        assert!(store.get_task(id).unwrap().is_none());
        assert!(store.get_segments(id).unwrap().is_empty());
    }

    #[test]
    fn ids_are_monotonic_across_reopens() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.redb");
        let first = {
            let s = Store::open(&path).unwrap();
            s.next_task_id().unwrap()
        };
        let second = {
            let s = Store::open(&path).unwrap();
            s.next_task_id().unwrap()
        };
        assert_eq!((first, second), (1, 2));
    }

    #[test]
    fn settings_round_trip() {
        let (_dir, store) = tmp_db();
        assert!(store.load_settings().unwrap().is_none());
        let mut s = Settings::default();
        s.segments_per_task = 4;
        store.save_settings(&s).unwrap();
        assert_eq!(store.load_settings().unwrap().unwrap().segments_per_task, 4);
    }

    #[test]
    fn interrupted_tasks_are_recovered_as_paused() {
        let (_dir, store) = tmp_db();
        let id = store.next_task_id().unwrap();
        let mut record = TaskRecord::new(id, "u", Path::new("/tmp"), Some("f".into()));
        record.state = TaskState::Downloading;
        store.put_task(&record).unwrap();
        assert_eq!(store.recover_interrupted().unwrap(), 1);
        assert_eq!(
            store.get_task(id).unwrap().unwrap().state,
            TaskState::Paused
        );
    }

    #[test]
    fn alt_svc_cache_persists_and_prunes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.redb");
        let now = util::now_millis();
        {
            let store = Store::open(&path).unwrap();
            store.put(AltSvcEntry {
                origin: "cdn.example:443".into(),
                host: "cdn.example".into(),
                port: 443,
                learned_at: now,
                max_age_secs: 3600,
                failures: 0,
            });
            assert!(store.get("cdn.example:443").is_some());
            assert_eq!(store.alt_svc_all().unwrap().len(), 1);
        }
        {
            let store = Store::open(&path).unwrap();
            // reloaded from disk
            assert!(store.get("cdn.example:443").is_some());
            // way in the future -> expired
            let pruned = store.alt_svc_prune(now + 3600 * 1000 + 10, 3600).unwrap();
            assert_eq!(pruned, 1);
            assert!(store.get("cdn.example:443").is_none());
        }
    }

    #[test]
    fn stats_are_reported() {
        let (_dir, store) = tmp_db();
        let id = store.next_task_id().unwrap();
        let mut record = TaskRecord::new(id, "u", Path::new("/tmp"), Some("f".into()));
        record.state = TaskState::Completed;
        store.put_task(&record).unwrap();
        store
            .save(
                &[],
                &[(
                    id,
                    vec![{
                        let mut s = SegmentState::new(0, 0, 99);
                        s.done = 42;
                        s
                    }],
                )],
                true,
            )
            .unwrap();
        let stats = store.stats().unwrap();
        assert_eq!(stats.tasks, 1);
        assert_eq!(stats.completed, 1);
        assert_eq!(stats.bytes_on_disk, 42);
        assert!(stats.db_bytes > 0);
    }

    #[test]
    fn integration_marker_and_deletion_are_atomic_and_survive_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("marker.redb");
        {
            let store = Store::open(&path).unwrap();
            let mut record = TaskRecord::new(
                1,
                "https://example.test/file",
                Path::new("."),
                Some("file.bin".into()),
            );
            record.integration_tx = Some("tx-atomic".into());
            store.put_task(&record).unwrap();
            store
                .delete_task_with_integration_marker(1, Some("tx-atomic"))
                .unwrap();
            assert!(store.get_task(1).unwrap().is_none());
            assert_eq!(store.integration_task_id("tx-atomic").unwrap(), Some(1));
        }
        let reopened = Store::open(&path).unwrap();
        assert_eq!(reopened.integration_task_id("tx-atomic").unwrap(), Some(1));
    }

    #[test]
    fn conflicting_integration_marker_aborts_without_mutating_anything() {
        let (_dir, store) = tmp_db();
        let mut first = TaskRecord::new(
            1,
            "https://example.test/a",
            Path::new("."),
            Some("a.bin".into()),
        );
        first.integration_tx = Some("tx-conflict".into());
        store.put_task(&first).unwrap();
        store
            .delete_task_with_integration_marker(1, Some("tx-conflict"))
            .unwrap();

        let mut second = TaskRecord::new(
            2,
            "https://example.test/b",
            Path::new("."),
            Some("b.bin".into()),
        );
        second.integration_tx = Some("tx-conflict".into());
        store.put_task(&second).unwrap();
        assert!(store
            .delete_task_with_integration_marker(2, Some("tx-conflict"))
            .is_err());
        assert!(store.get_task(2).unwrap().is_some());
        // The marker and the live row now disagree; the lookup fails closed
        // instead of picking either side.
        assert!(store.integration_task_id("tx-conflict").is_err());
    }

    #[test]
    fn corrupt_task_row_makes_the_integration_lookup_fail_closed() {
        let (_dir, store) = tmp_db();
        let txn = store.db.begin_write().unwrap();
        {
            let mut tasks = txn.open_table(TASKS).unwrap();
            tasks.insert(9u64, b"not-json".as_slice()).unwrap();
        }
        txn.commit().unwrap();
        assert!(store.integration_task_id("tx-any").is_err());
    }

    // ---------------------------------------------------------- A3 (schema 4)
    //
    // GA2 acceptance: the 3->4 upgrade adds the presentation-only
    // ui_preferences.v1 table and bumps the marker in one durable transaction,
    // leaving every task, segment, checkpoint, route, finalization and integration
    // record byte-identical. A strictly newer schema is refused cleanly.

    /// Raw key/value bytes of every durable table except the schema marker, so
    /// two snapshots compare equal iff the upgrade touched nothing but META's
    /// SCHEMA_KEY. Sorted for deterministic comparison.
    fn raw_snapshot(store: &Store) -> Vec<(&'static str, Vec<(Vec<u8>, Vec<u8>)>)> {
        let txn = store.db.begin_read().unwrap();
        let mut out: Vec<(&'static str, Vec<(Vec<u8>, Vec<u8>)>)> = Vec::new();
        {
            let t = txn.open_table(TASKS).unwrap();
            let mut rows: Vec<(Vec<u8>, Vec<u8>)> = t
                .iter()
                .unwrap()
                .map(|e| {
                    let (k, v) = e.unwrap();
                    (k.value().to_le_bytes().to_vec(), v.value().to_vec())
                })
                .collect();
            rows.sort();
            out.push(("tasks", rows));
        }
        {
            let t = txn.open_table(SEGMENTS).unwrap();
            let mut rows: Vec<(Vec<u8>, Vec<u8>)> = t
                .iter()
                .unwrap()
                .map(|e| {
                    let (k, v) = e.unwrap();
                    (k.value().to_le_bytes().to_vec(), v.value().to_vec())
                })
                .collect();
            rows.sort();
            out.push(("segments", rows));
        }
        {
            let t = txn.open_table(INTEGRATION_MARKERS).unwrap();
            let mut rows: Vec<(Vec<u8>, Vec<u8>)> = t
                .iter()
                .unwrap()
                .map(|e| {
                    let (k, v) = e.unwrap();
                    (
                        k.value().as_bytes().to_vec(),
                        v.value().to_le_bytes().to_vec(),
                    )
                })
                .collect();
            rows.sort();
            out.push(("integration_markers", rows));
        }
        {
            let t = txn.open_table(COUNTERS).unwrap();
            let mut rows: Vec<(Vec<u8>, Vec<u8>)> = t
                .iter()
                .unwrap()
                .map(|e| {
                    let (k, v) = e.unwrap();
                    (
                        k.value().as_bytes().to_vec(),
                        v.value().to_le_bytes().to_vec(),
                    )
                })
                .collect();
            rows.sort();
            out.push(("counters", rows));
        }
        {
            let t = txn.open_table(ALT_SVC).unwrap();
            let mut rows: Vec<(Vec<u8>, Vec<u8>)> = t
                .iter()
                .unwrap()
                .map(|e| {
                    let (k, v) = e.unwrap();
                    (k.value().as_bytes().to_vec(), v.value().to_vec())
                })
                .collect();
            rows.sort();
            out.push(("alt_svc", rows));
        }
        {
            let t = txn.open_table(META).unwrap();
            let mut rows: Vec<(Vec<u8>, Vec<u8>)> = t
                .iter()
                .unwrap()
                .filter_map(|e| {
                    let (k, v) = e.unwrap();
                    if k.value() == SCHEMA_KEY {
                        None
                    } else {
                        Some((k.value().as_bytes().to_vec(), v.value().to_vec()))
                    }
                })
                .collect();
            rows.sort();
            out.push(("meta", rows));
        }
        out
    }

    fn set_schema_marker(store: &Store, version: u32) {
        let txn = store.db.begin_write().unwrap();
        {
            let mut meta = txn.open_table(META).unwrap();
            meta.insert(SCHEMA_KEY, version.to_le_bytes().as_slice())
                .unwrap();
        }
        txn.commit().unwrap();
    }

    fn schema_marker(store: &Store) -> u32 {
        let txn = store.db.begin_read().unwrap();
        let meta = txn.open_table(META).unwrap();
        let raw = meta.get(SCHEMA_KEY).unwrap().unwrap();
        u32::from_le_bytes(raw.value().try_into().unwrap())
    }

    #[test]
    fn schema3_to_5_upgrade_preserves_every_record_byte_for_byte() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("upgrade.redb");
        let store = Store::open(&path).unwrap();

        // A real, loadable record carrying a locked route and a integration marker.
        let mut record = TaskRecord::new(
            1,
            "https://example.test/file.bin",
            dir.path(),
            Some("file.bin".into()),
        );
        record.total_size = Some(4096);
        record.state = TaskState::Completed;
        record.integration_tx = Some("tx-upgrade".into());
        record.route = RouteState::Locked {
            category_id: "video".into(),
            root: dir.path().display().to_string(),
        };
        store.put_task(&record).unwrap();
        store
            .save(&[], &[(1, vec![SegmentState::new(0, 0, 4095)])], true)
            .unwrap();
        store.save_settings(&Settings::default()).unwrap();

        // An opaque pre-existing row whose finalization / progress_checkpoint /
        // representation_bound fields are present. The upgrade must not rewrite
        // these bytes; we compare them raw rather than deserializing them.
        let opaque = serde_json::json!({
            "id": 2,
            "url": "https://example.test/opaque.bin",
            "final_url": "https://example.test/opaque.bin",
            "filename": "opaque.bin",
            "dest_dir": dir.path().display().to_string(),
            "state": "paused",
            "total_size": 99,
            "accept_ranges": true,
            "created_at": 1,
            "attempts": 0,
            "transport_pref": "auto",
            "note": "",
            "segments_planned": 1,
            "route": { "Locked": { "category_id": "video", "root": "/r" } },
            "finalization": { "version": 1, "phase": "Prepared", "length": 99 },
            "progress_checkpoint": { "version": 1, "snapshot": "abc" },
            "representation_bound": { "coverage": "full" },
            "integration_tx": "tx-opaque"
        });
        let txn = store.db.begin_write().unwrap();
        {
            let mut tasks = txn.open_table(TASKS).unwrap();
            tasks
                .insert(2u64, serde_json::to_vec(&opaque).unwrap().as_slice())
                .unwrap();
            let mut markers = txn.open_table(INTEGRATION_MARKERS).unwrap();
            markers.insert("tx-upgrade", 1u64).unwrap();
            markers.insert("tx-opaque", 2u64).unwrap();
            let mut alt = txn.open_table(ALT_SVC).unwrap();
            alt.insert("example.test:443", b"opaque-alt-svc".as_slice())
                .unwrap();
        }
        txn.commit().unwrap();

        // Simulate a pre-A3 (schema 3) store, then snapshot every durable byte.
        set_schema_marker(&store, 3);
        let before = raw_snapshot(&store);
        assert_eq!(schema_marker(&store), 3);
        drop(store);

        // Reopen triggers the 3->5 migration.
        let upgraded = Store::open(&path).unwrap();
        assert_eq!(schema_marker(&upgraded), 5);
        let after = raw_snapshot(&upgraded);
        assert_eq!(before, after, "upgrade must touch nothing but the marker");

        // The presentation-only table now exists and starts empty.
        assert_eq!(upgraded.load_ui_preferences().unwrap(), None);
        // Every named record class survives and still loads.
        assert_eq!(upgraded.get_task(1).unwrap().unwrap().url, record.url);
        assert_eq!(
            upgraded.get_task(1).unwrap().unwrap().route,
            RouteState::Locked {
                category_id: "video".into(),
                root: dir.path().display().to_string(),
            }
        );
        assert_eq!(upgraded.get_segments(1).unwrap().len(), 1);
        assert!(upgraded.load_settings().unwrap().is_some());
        // Integration markers and the opaque row are compared as raw bytes: the
        // opaque row intentionally carries a partial finalization stub, so it
        // is not deserialized here (integration_task_id scans every row). The
        // marker table and the opaque task bytes must be exactly as written.
        let txn = upgraded.db.begin_read().unwrap();
        let markers = txn.open_table(INTEGRATION_MARKERS).unwrap();
        assert_eq!(markers.get("tx-upgrade").unwrap().unwrap().value(), 1);
        assert_eq!(markers.get("tx-opaque").unwrap().unwrap().value(), 2);
        let tasks = txn.open_table(TASKS).unwrap();
        assert_eq!(
            tasks.get(2u64).unwrap().unwrap().value(),
            serde_json::to_vec(&opaque).unwrap().as_slice()
        );
    }

    #[test]
    fn newer_schema_is_refused_cleanly_and_leaves_data_intact() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("downgrade.redb");
        let store = Store::open(&path).unwrap();
        let record = TaskRecord::new(5, "https://example.test/x", dir.path(), Some("x".into()));
        store.put_task(&record).unwrap();
        let before = raw_snapshot(&store);
        // A future build's marker (6) is newer than this build supports (5).
        set_schema_marker(&store, 6);
        drop(store);

        let refused = Store::open(&path);
        assert!(
            matches!(refused, Err(Error::Storage(ref m)) if m.contains("newer than this build")),
            "expected clean newer-schema refusal, got {refused:?}"
        );
        // The refusal drops its write transaction without committing, so the
        // durable records are untouched. Reopen at the supported marker to read
        // them back and prove nothing was lost or coerced.
        let probe = Store::open(&path);
        assert!(probe.is_err());
        let txn = Database::open(&path).unwrap().begin_write().unwrap();
        {
            let mut meta = txn.open_table(META).unwrap();
            meta.insert(SCHEMA_KEY, 5u32.to_le_bytes().as_slice())
                .unwrap();
        }
        txn.commit().unwrap();
        let reopened = Store::open(&path).unwrap();
        assert_eq!(raw_snapshot(&reopened), before);
        assert_eq!(reopened.get_task(5).unwrap().unwrap().url, record.url);
    }
}
