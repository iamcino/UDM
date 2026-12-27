//! Schema-5 managed-queue records.
//!
//! `queues.v1`, `queue_members.v1`, `run_ledger.v1` and `speed_policies.v1`
//! are created together by [`super::Store::migrate`]. This module does not
//! mint Main, enable the feature, or write a default policy: a missing row
//! means the feature is off. Queue-policy revisions and speed-policy
//! revisions are different numbers. Speed rows store no membership; the
//! engine projects `queue_members.v1` into the runtime budget.
//!
//! Numeric zero, unknown fields, dangling ids and a broken ordinal run are
//! refused. Nothing here rewrites them into Disabled or Inherit.

use std::collections::{BTreeMap, BTreeSet};
use std::num::{NonZeroU32, NonZeroU64};

use redb::{ReadableDatabase, ReadableTable, TableDefinition};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

use super::{Store, TaskRecord};

/// `u64 -> JSON`. Key 0 is the directory. Positive keys are queue ids.
pub(crate) const QUEUES: TableDefinition<u64, &[u8]> = TableDefinition::new("queues.v1");
/// `task id -> JSON`. The key is what makes a second queue for one task impossible.
pub(crate) const QUEUE_MEMBERS: TableDefinition<u64, &[u8]> =
    TableDefinition::new("queue_members.v1");
/// `u64 -> JSON`. Key 0 is the never-reused intent high-water.
pub(crate) const RUN_LEDGER: TableDefinition<u64, &[u8]> = TableDefinition::new("run_ledger.v1");
/// `"current" -> JSON`. Policy content only; no membership field.
pub(crate) const SPEED_POLICIES: TableDefinition<&str, &[u8]> =
    TableDefinition::new("speed_policies.v1");

/// `queue id -> JSON`. Made at the first saved plan, not by the migration: a
/// build without it ignores the table, so the schema version does not move.
pub(crate) const SCHEDULES: TableDefinition<u64, &[u8]> = TableDefinition::new("schedules.v1");

const SPEED_KEY: &str = "current";

/// Key 0 of `queues.v1`. `next_id` is the last id minted, matching
/// `QueueTable`: the next id is `next_id + 1`, so a crash cannot reuse one.
/// `policy_revision` is the queue-policy domain, not the speed revision.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QueueDirectory {
    pub enabled: bool,
    pub main: Option<u64>,
    pub next_id: u64,
    pub queue_order: Vec<u64>,
    pub policy_revision: u64,
}

/// One stable queue. Admission caps are not B3 byte-rate caps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QueueRecord {
    pub id: u64,
    pub name: String,
    pub cap: StoredQueueCap,
    pub admitting: bool,
}

/// A queue's concurrency cap. Zero is not a value of this enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoredQueueCap {
    Inherit,
    Capped(NonZeroU32),
}

/// Why a task is or is not eligible, independent of a user pause.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HoldProvenance {
    None,
    /// The coordinator paused this member. It is still in the queue.
    QueueStop,
    /// The queue was deleted with Hold. There is no current queue.
    AfterDelete,
}

/// Membership, ordinal and hold. `queue` and `ordinal` are null only for
/// [`HoldProvenance::AfterDelete`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MemberRecord {
    pub queue: Option<u64>,
    pub ordinal: Option<u32>,
    pub hold: HoldProvenance,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoredIntentKind {
    Start,
    Stop,
    Retry,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoredIntentState {
    Pending,
    Issued,
    Acknowledged,
    Aborted,
}

/// One intent. The table key is `revision`. `policy` is the queue-policy
/// revision, and `owned` is coordinator ownership.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IntentRecord {
    pub revision: u64,
    pub policy: u64,
    pub task: u64,
    pub queue: Option<u64>,
    pub kind: StoredIntentKind,
    pub state: StoredIntentState,
    pub owned: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct IntentHighWater {
    high_water: u64,
}

/// Tagged B3 cap. A JSON `0` does not deserialize.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoredCap {
    Disabled,
    Capped(NonZeroU64),
}

/// Tagged per-file limit. A JSON `0` does not deserialize.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoredFileLimit {
    Inherit,
    Unlimited,
    Capped(NonZeroU64),
}

/// The `speed_policies.v1` singleton. There is no membership field; an
/// unknown field, including `membership`, fails the decode.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpeedPolicyRecord {
    pub revision: u64,
    pub default_file: StoredCap,
    pub app: StoredCap,
    /// Stable queue id to aggregate cap.
    pub queue: BTreeMap<u64, StoredCap>,
    /// Task id to file override.
    pub file: BTreeMap<u64, StoredFileLimit>,
}

/// Everything schema 5 stores for managed queues, apart from the ledger.
/// `speed: None` means the singleton row is absent (or will be removed).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManagedQueues {
    pub directory: Option<QueueDirectory>,
    pub queues: BTreeMap<u64, QueueRecord>,
    pub members: BTreeMap<u64, MemberRecord>,
    pub speed: Option<SpeedPolicyRecord>,
}

/// Full managed picture restored at startup. Revisions are the stored
/// numbers; loading does not allocate a new one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManagedSnapshot {
    pub directory: Option<QueueDirectory>,
    pub queues: BTreeMap<u64, QueueRecord>,
    pub members: BTreeMap<u64, MemberRecord>,
    pub high_water: u64,
    pub intents: BTreeMap<u64, IntentRecord>,
    pub speed: Option<SpeedPolicyRecord>,
}

impl ManagedSnapshot {
    /// In-memory picture of a store that has no managed rows. Not written.
    pub fn disabled() -> Self {
        Self {
            directory: None,
            queues: BTreeMap::new(),
            members: BTreeMap::new(),
            high_water: 0,
            intents: BTreeMap::new(),
            speed: None,
        }
    }

    pub fn queues(&self) -> ManagedQueues {
        ManagedQueues {
            directory: self.directory.clone(),
            queues: self.queues.clone(),
            members: self.members.clone(),
            speed: self.speed.clone(),
        }
    }
}

/// When a queue runs by itself. Times are wall-clock text (`23:00`,
/// `2026-12-22T23:00`) in the computer's zone.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScheduleRecord {
    pub enabled: bool,
    /// 0 = Sunday .. 6 = Saturday. Empty means once, on `date`.
    pub days: Vec<u32>,
    pub date: Option<String>,
    pub start: String,
    pub stop: Option<String>,
    /// The start whose run is in progress.
    pub running: Option<String>,
    /// The last start, which must not start a second time.
    pub last_started: Option<String>,
}

struct RawManaged {
    queues: Vec<(u64, Vec<u8>)>,
    members: Vec<(u64, Vec<u8>)>,
    ledger: Vec<(u64, Vec<u8>)>,
    speed: Vec<(String, Vec<u8>)>,
    task_ids: BTreeSet<u64>,
}

struct Loaded {
    snap: ManagedSnapshot,
    task_ids: BTreeSet<u64>,
}

fn invalid(message: impl Into<String>) -> Error {
    Error::Storage(format!("managed record rejected: {}", message.into()))
}

fn parse<T: DeserializeOwned>(bytes: &[u8], what: &str) -> Result<T> {
    serde_json::from_slice(bytes).map_err(|error| {
        let text = error.to_string();
        let lower = text.to_ascii_lowercase();
        if lower.contains("nonzero") || lower.contains("invalid value: integer `0`") {
            Error::Storage(format!("managed {what}: invalid zero ({text})"))
        } else {
            Error::Storage(format!("managed {what}: {text}"))
        }
    })
}

macro_rules! collect_u64 {
    ($txn:expr, $def:expr) => {{
        let table = $txn.open_table($def).map_err(super::map_table)?;
        let mut rows = Vec::new();
        for entry in table.iter().map_err(super::map_table)? {
            let (key, value) = entry.map_err(super::map_table)?;
            rows.push((key.value(), value.value().to_vec()));
        }
        rows
    }};
}

macro_rules! collect_str {
    ($txn:expr, $def:expr) => {{
        let table = $txn.open_table($def).map_err(super::map_table)?;
        let mut rows = Vec::new();
        for entry in table.iter().map_err(super::map_table)? {
            let (key, value) = entry.map_err(super::map_table)?;
            rows.push((key.value().to_string(), value.value().to_vec()));
        }
        rows
    }};
}

macro_rules! collect_ids {
    ($txn:expr) => {{
        let table = $txn.open_table(super::TASKS).map_err(super::map_table)?;
        let mut ids = BTreeSet::new();
        for entry in table.iter().map_err(super::map_table)? {
            let (key, _) = entry.map_err(super::map_table)?;
            ids.insert(key.value());
        }
        ids
    }};
}

fn collect_read(txn: &redb::ReadTransaction) -> Result<RawManaged> {
    Ok(RawManaged {
        queues: collect_u64!(txn, QUEUES),
        members: collect_u64!(txn, QUEUE_MEMBERS),
        ledger: collect_u64!(txn, RUN_LEDGER),
        speed: collect_str!(txn, SPEED_POLICIES),
        task_ids: collect_ids!(txn),
    })
}

fn collect_write(txn: &redb::WriteTransaction) -> Result<RawManaged> {
    Ok(RawManaged {
        queues: collect_u64!(txn, QUEUES),
        members: collect_u64!(txn, QUEUE_MEMBERS),
        ledger: collect_u64!(txn, RUN_LEDGER),
        speed: collect_str!(txn, SPEED_POLICIES),
        task_ids: collect_ids!(txn),
    })
}

fn decode(raw: RawManaged) -> Result<Loaded> {
    let mut directory = None;
    let mut queues = BTreeMap::new();
    for (id, bytes) in raw.queues {
        if id == 0 {
            if directory.is_some() {
                return Err(invalid("duplicate queue directory"));
            }
            directory = Some(parse::<QueueDirectory>(&bytes, "queues.v1 directory")?);
        } else {
            let record = parse::<QueueRecord>(&bytes, &format!("queues.v1 id {id}"))?;
            if record.id != id {
                return Err(invalid(format!(
                    "queue key {id} does not match record id {}",
                    record.id
                )));
            }
            queues.insert(id, record);
        }
    }

    let mut members = BTreeMap::new();
    for (task, bytes) in raw.members {
        let member = parse::<MemberRecord>(&bytes, &format!("queue_members.v1 task {task}"))?;
        members.insert(task, member);
    }

    let mut high_water = 0u64;
    let mut saw_high_water = false;
    let mut intents = BTreeMap::new();
    for (key, bytes) in raw.ledger {
        if key == 0 {
            let row = parse::<IntentHighWater>(&bytes, "run_ledger.v1 high-water")?;
            high_water = row.high_water;
            saw_high_water = true;
        } else {
            let intent = parse::<IntentRecord>(&bytes, &format!("run_ledger.v1 revision {key}"))?;
            if intent.revision != key {
                return Err(invalid(format!(
                    "run_ledger.v1 key {key} does not match revision {}",
                    intent.revision
                )));
            }
            intents.insert(key, intent);
        }
    }
    if !saw_high_water && !intents.is_empty() {
        return Err(invalid(
            "run_ledger.v1 has intents and no high-water; refusing to invent one",
        ));
    }

    let speed = match raw.speed.as_slice() {
        [] => None,
        [(key, bytes)] if key == SPEED_KEY => {
            Some(parse::<SpeedPolicyRecord>(bytes, "speed_policies.v1")?)
        }
        [(key, _)] => {
            return Err(invalid(format!("unexpected speed_policies.v1 key '{key}'")));
        }
        _ => {
            return Err(invalid(
                "speed_policies.v1 has more than the singleton 'current' row",
            ));
        }
    };

    let snap = ManagedSnapshot {
        directory,
        queues,
        members,
        high_water,
        intents,
        speed,
    };
    validate(&snap, &raw.task_ids)?;
    Ok(Loaded {
        snap,
        task_ids: raw.task_ids,
    })
}

fn validate(snap: &ManagedSnapshot, task_ids: &BTreeSet<u64>) -> Result<()> {
    validate_queues(&snap.directory, &snap.queues)?;
    validate_members(&snap.queues, &snap.members, task_ids)?;
    validate_speed(&snap.speed, &snap.queues, task_ids)?;
    validate_intents(snap, task_ids)?;
    Ok(())
}

fn validate_queues(
    directory: &Option<QueueDirectory>,
    queues: &BTreeMap<u64, QueueRecord>,
) -> Result<()> {
    let Some(directory) = directory else {
        if !queues.is_empty() {
            return Err(invalid("queue rows exist without a directory"));
        }
        return Ok(());
    };
    if !directory.enabled {
        if directory.main.is_some()
            || !directory.queue_order.is_empty()
            || directory.next_id != 0
            || directory.policy_revision != 0
            || !queues.is_empty()
        {
            return Err(invalid(
                "disabled queues must not carry Main, order, a policy revision, or rows",
            ));
        }
        return Ok(());
    }

    let main = directory
        .main
        .ok_or_else(|| invalid("enabled queues require Main"))?;
    if main == 0 || queues.keys().any(|id| *id == 0) {
        return Err(invalid("queue ids start at 1"));
    }
    let main_row = queues
        .get(&main)
        .ok_or_else(|| invalid(format!("dangling queue {main}")))?;
    if main_row.name != "Main" {
        return Err(invalid("the Main queue is missing"));
    }
    if queues.keys().any(|id| *id > directory.next_id) || directory.next_id == 0 {
        return Err(invalid("next_id is behind a minted queue id"));
    }
    if directory.queue_order.len() != queues.len()
        || directory.queue_order.iter().collect::<BTreeSet<_>>().len()
            != directory.queue_order.len()
        || directory
            .queue_order
            .iter()
            .any(|id| !queues.contains_key(id))
    {
        return Err(invalid("queue_order is not a permutation of the queue ids"));
    }

    let mut names = BTreeSet::new();
    for (id, queue) in queues {
        if queue.id != *id {
            return Err(invalid(format!("queue key {id} does not match its record")));
        }
        if queue.name.is_empty() || queue.name != queue.name.trim() {
            return Err(invalid(
                "a queue name must be non-empty and already trimmed",
            ));
        }
        if !names.insert(queue.name.as_str()) {
            return Err(invalid(format!("duplicate queue name {}", queue.name)));
        }
    }
    Ok(())
}

fn validate_members(
    queues: &BTreeMap<u64, QueueRecord>,
    members: &BTreeMap<u64, MemberRecord>,
    task_ids: &BTreeSet<u64>,
) -> Result<()> {
    let mut ordinals: BTreeMap<u64, BTreeMap<u32, u64>> = BTreeMap::new();
    for (task, member) in members {
        if *task == 0 || !task_ids.contains(task) {
            return Err(invalid(format!("dangling task {task} in queue_members.v1")));
        }
        match member.hold {
            HoldProvenance::AfterDelete => {
                if member.queue.is_some() || member.ordinal.is_some() {
                    return Err(invalid(format!(
                        "task {task} is held after delete and must not name a queue or ordinal"
                    )));
                }
            }
            HoldProvenance::None | HoldProvenance::QueueStop => {
                let queue = member.queue.ok_or_else(|| {
                    invalid(format!("task {task} is a member and names no queue"))
                })?;
                let ordinal = member.ordinal.ok_or_else(|| {
                    invalid(format!("task {task} is a member and names no ordinal"))
                })?;
                if !queues.contains_key(&queue) {
                    return Err(invalid(format!("dangling queue {queue} for task {task}")));
                }
                if ordinals
                    .entry(queue)
                    .or_default()
                    .insert(ordinal, *task)
                    .is_some()
                {
                    return Err(invalid(format!(
                        "duplicate ordinal {ordinal} in queue {queue}"
                    )));
                }
            }
        }
    }
    for (queue, ords) in &ordinals {
        let got: Vec<u32> = ords.keys().copied().collect();
        let expected: Vec<u32> = (0..ords.len() as u32).collect();
        if got != expected {
            return Err(invalid(format!("ordinal gap in queue {queue}")));
        }
    }
    Ok(())
}

fn validate_speed(
    speed: &Option<SpeedPolicyRecord>,
    queues: &BTreeMap<u64, QueueRecord>,
    task_ids: &BTreeSet<u64>,
) -> Result<()> {
    let Some(speed) = speed else {
        return Ok(());
    };
    for queue in speed.queue.keys() {
        if !queues.contains_key(queue) {
            return Err(invalid(format!(
                "dangling queue {queue} in speed_policies.v1"
            )));
        }
    }
    for task in speed.file.keys() {
        if !task_ids.contains(task) {
            return Err(invalid(format!(
                "dangling task {task} in speed_policies.v1"
            )));
        }
    }
    Ok(())
}

fn validate_intents(snap: &ManagedSnapshot, task_ids: &BTreeSet<u64>) -> Result<()> {
    let mut max = 0u64;
    for (key, intent) in &snap.intents {
        if *key == 0 || intent.revision != *key {
            return Err(invalid(
                "run_ledger.v1 key does not match the intent revision",
            ));
        }
        max = max.max(intent.revision);
        if !task_ids.contains(&intent.task) {
            return Err(invalid(format!(
                "dangling task {} in run_ledger.v1",
                intent.task
            )));
        }
        if let Some(queue) = intent.queue {
            if !snap.queues.contains_key(&queue) {
                return Err(invalid(format!("dangling queue {queue} in run_ledger.v1")));
            }
        }
    }
    if snap.high_water < max {
        return Err(invalid(
            "intent high-water is behind a stored revision and would reuse one",
        ));
    }
    Ok(())
}

fn transition(from: StoredIntentState, to: StoredIntentState) -> bool {
    matches!(
        (from, to),
        (
            StoredIntentState::Pending,
            StoredIntentState::Issued | StoredIntentState::Aborted
        ) | (
            StoredIntentState::Issued,
            StoredIntentState::Acknowledged | StoredIntentState::Aborted
        )
    )
}

fn apply_intent(snap: &mut ManagedSnapshot, intent: &IntentRecord) -> Result<()> {
    if intent.revision == 0 {
        return Err(invalid("intent revision 0 is reserved for the high-water"));
    }
    match snap.intents.get(&intent.revision) {
        Some(existing) => {
            if existing.task != intent.task
                || existing.queue != intent.queue
                || existing.kind != intent.kind
                || existing.policy != intent.policy
                || existing.owned != intent.owned
            {
                return Err(invalid(format!(
                    "intent {} would reuse a revision for a different operation",
                    intent.revision
                )));
            }
            if !transition(existing.state, intent.state) {
                return Err(invalid(format!(
                    "intent {} cannot move from {:?} to {:?}",
                    intent.revision, existing.state, intent.state
                )));
            }
        }
        None => {
            let Some(next) = snap.high_water.checked_add(1) else {
                return Err(invalid("intent high-water cannot advance"));
            };
            if intent.revision != next {
                return Err(invalid(format!(
                    "intent revision {} is not the next high-water {next}",
                    intent.revision
                )));
            }
            if intent.state != StoredIntentState::Pending {
                return Err(invalid(
                    "a new intent must be journaled Pending before it is issued",
                ));
            }
            snap.high_water = intent.revision;
        }
    }
    snap.intents.insert(intent.revision, intent.clone());
    Ok(())
}

fn json_bytes<T: Serialize>(value: &T, what: &str) -> Result<Vec<u8>> {
    serde_json::to_vec(value).map_err(|error| Error::Storage(format!("managed {what}: {error}")))
}

fn replace_u64(
    txn: &redb::WriteTransaction,
    definition: TableDefinition<u64, &[u8]>,
    rows: &[(u64, Vec<u8>)],
) -> Result<()> {
    let mut table = txn.open_table(definition).map_err(super::map_table)?;
    let existing: Vec<u64> = {
        let mut keys = Vec::new();
        for entry in table.iter().map_err(super::map_table)? {
            let (key, _) = entry.map_err(super::map_table)?;
            keys.push(key.value());
        }
        keys
    };
    for key in existing {
        table.remove(key).map_err(super::map_table)?;
    }
    for (key, value) in rows {
        table
            .insert(*key, value.as_slice())
            .map_err(super::map_table)?;
    }
    Ok(())
}

fn write_queues(txn: &redb::WriteTransaction, queues: &ManagedQueues) -> Result<()> {
    let mut rows = Vec::new();
    if let Some(directory) = &queues.directory {
        rows.push((0u64, json_bytes(directory, "queues.v1 directory")?));
    }
    for (id, record) in &queues.queues {
        rows.push((*id, json_bytes(record, "queues.v1")?));
    }
    replace_u64(txn, QUEUES, &rows)?;

    let member_rows: Vec<(u64, Vec<u8>)> = queues
        .members
        .iter()
        .map(|(task, member)| json_bytes(member, "queue_members.v1").map(|bytes| (*task, bytes)))
        .collect::<Result<Vec<_>>>()?;
    replace_u64(txn, QUEUE_MEMBERS, &member_rows)?;

    let mut speed = txn.open_table(SPEED_POLICIES).map_err(super::map_table)?;
    let existing: Vec<String> = {
        let mut keys = Vec::new();
        for entry in speed.iter().map_err(super::map_table)? {
            let (key, _) = entry.map_err(super::map_table)?;
            keys.push(key.value().to_string());
        }
        keys
    };
    for key in existing {
        speed.remove(key.as_str()).map_err(super::map_table)?;
    }
    if let Some(policy) = &queues.speed {
        let bytes = json_bytes(policy, "speed_policies.v1")?;
        speed
            .insert(SPEED_KEY, bytes.as_slice())
            .map_err(super::map_table)?;
    }
    Ok(())
}

fn write_tasks(txn: &redb::WriteTransaction, tasks: &[TaskRecord]) -> Result<()> {
    if tasks.is_empty() {
        return Ok(());
    }
    let mut table = txn.open_table(super::TASKS).map_err(super::map_table)?;
    for record in tasks {
        let bytes = json_bytes(record, "tasks.v1")?;
        table
            .insert(record.id, bytes.as_slice())
            .map_err(super::map_table)?;
    }
    Ok(())
}

fn write_intents(
    txn: &redb::WriteTransaction,
    snap: &ManagedSnapshot,
    intents: &[IntentRecord],
) -> Result<()> {
    let mut table = txn.open_table(RUN_LEDGER).map_err(super::map_table)?;
    let high = json_bytes(
        &IntentHighWater {
            high_water: snap.high_water,
        },
        "run_ledger.v1 high-water",
    )?;
    table
        .insert(0u64, high.as_slice())
        .map_err(super::map_table)?;
    for intent in intents {
        let stored = snap
            .intents
            .get(&intent.revision)
            .ok_or_else(|| invalid(format!("intent {} was not applied", intent.revision)))?;
        let bytes = json_bytes(stored, "run_ledger.v1")?;
        table
            .insert(intent.revision, bytes.as_slice())
            .map_err(super::map_table)?;
    }
    Ok(())
}

pub fn load(store: &Store) -> Result<ManagedSnapshot> {
    let txn = store.db.begin_read().map_err(super::map_txn)?;
    Ok(decode(collect_read(&txn)?)?.snap)
}

pub fn save(store: &Store, queues: &ManagedQueues) -> Result<()> {
    commit(store, queues, &[], &[])
}

pub fn commit(
    store: &Store,
    queues: &ManagedQueues,
    tasks: &[TaskRecord],
    intents: &[IntentRecord],
) -> Result<()> {
    let txn = store.db.begin_write().map_err(super::map_txn)?;
    let mut loaded = decode(collect_write(&txn)?)?;
    loaded.snap.directory = queues.directory.clone();
    loaded.snap.queues = queues.queues.clone();
    loaded.snap.members = queues.members.clone();
    loaded.snap.speed = queues.speed.clone();
    for task in tasks {
        if !loaded.task_ids.contains(&task.id) {
            return Err(invalid(format!(
                "task {} does not exist; managed intake uses add_managed",
                task.id
            )));
        }
    }
    for intent in intents {
        apply_intent(&mut loaded.snap, intent)?;
    }
    validate(&loaded.snap, &loaded.task_ids)?;
    write_queues(&txn, queues)?;
    write_tasks(&txn, tasks)?;
    if !intents.is_empty() {
        write_intents(&txn, &loaded.snap, intents)?;
    }
    txn.commit().map_err(super::map_commit)?;
    Ok(())
}

pub fn journal_intent(store: &Store, intent: &IntentRecord) -> Result<()> {
    let txn = store.db.begin_write().map_err(super::map_txn)?;
    let mut loaded = decode(collect_write(&txn)?)?;
    apply_intent(&mut loaded.snap, intent)?;
    validate(&loaded.snap, &loaded.task_ids)?;
    write_intents(&txn, &loaded.snap, std::slice::from_ref(intent))?;
    txn.commit().map_err(super::map_commit)?;
    Ok(())
}

pub fn prune_acknowledged(store: &Store) -> Result<usize> {
    let txn = store.db.begin_write().map_err(super::map_txn)?;
    let loaded = decode(collect_write(&txn)?)?;
    let doomed: Vec<u64> = loaded
        .snap
        .intents
        .iter()
        .filter(|(_, intent)| {
            // An aborted row is as finished as an acknowledged one. Left
            // behind, it would keep naming its queue and block the delete.
            matches!(
                intent.state,
                StoredIntentState::Acknowledged | StoredIntentState::Aborted
            )
        })
        .map(|(revision, _)| *revision)
        .collect();
    {
        let mut table = txn.open_table(RUN_LEDGER).map_err(super::map_table)?;
        for revision in &doomed {
            table.remove(*revision).map_err(super::map_table)?;
        }
    }
    txn.commit().map_err(super::map_commit)?;
    Ok(doomed.len())
}

pub fn add_managed(
    store: &Store,
    record: &TaskRecord,
    segments: &[super::records::SegmentState],
    member: &MemberRecord,
) -> Result<()> {
    if record.id == 0 {
        return Err(invalid("task ids start at 1"));
    }
    if record.state != super::records::TaskState::Paused {
        return Err(invalid(
            "managed intake requires the task to be created start_paused",
        ));
    }
    if member.hold != HoldProvenance::None {
        return Err(invalid("managed intake does not create a held member"));
    }
    let txn = store.db.begin_write().map_err(super::map_txn)?;
    let mut loaded = decode(collect_write(&txn)?)?;
    if loaded.task_ids.contains(&record.id) || loaded.snap.members.contains_key(&record.id) {
        return Err(invalid(format!(
            "task {} already exists; refusing a duplicate managed add",
            record.id
        )));
    }
    let queue = member
        .queue
        .ok_or_else(|| invalid("managed intake requires a queue"))?;
    if !loaded.snap.queues.contains_key(&queue) {
        return Err(invalid(format!("dangling queue {queue}")));
    }
    let next_ordinal = loaded
        .snap
        .members
        .values()
        .filter(|existing| existing.queue == Some(queue))
        .count() as u32;
    if member.ordinal != Some(next_ordinal) {
        return Err(invalid(format!(
            "ordinal gap in queue {queue}: intake must append at {next_ordinal}"
        )));
    }
    loaded.task_ids.insert(record.id);
    loaded.snap.members.insert(record.id, member.clone());
    validate(&loaded.snap, &loaded.task_ids)?;

    {
        let mut tasks = txn.open_table(super::TASKS).map_err(super::map_table)?;
        let bytes = json_bytes(record, "tasks.v1")?;
        tasks
            .insert(record.id, bytes.as_slice())
            .map_err(super::map_table)?;
    }
    if !segments.is_empty() {
        let mut table = txn.open_table(super::SEGMENTS).map_err(super::map_table)?;
        let bytes = json_bytes(&segments, "segments.v1")?;
        table
            .insert(record.id, bytes.as_slice())
            .map_err(super::map_table)?;
    }
    {
        let mut members = txn.open_table(QUEUE_MEMBERS).map_err(super::map_table)?;
        let bytes = json_bytes(member, "queue_members.v1")?;
        members
            .insert(record.id, bytes.as_slice())
            .map_err(super::map_table)?;
    }
    txn.commit().map_err(super::map_commit)?;
    Ok(())
}

/// Stored plans. A row that does not parse is left out rather than failing
/// the start of the app.
pub fn load_schedules(store: &Store) -> Result<BTreeMap<u64, ScheduleRecord>> {
    let txn = store.db.begin_read().map_err(super::map_txn)?;
    let table = match txn.open_table(SCHEDULES) {
        Ok(table) => table,
        Err(redb::TableError::TableDoesNotExist(_)) => return Ok(BTreeMap::new()),
        Err(error) => return Err(super::map_table(error)),
    };
    let mut out = BTreeMap::new();
    for entry in table.iter().map_err(super::map_table)? {
        let (key, value) = entry.map_err(super::map_table)?;
        match serde_json::from_slice(value.value()) {
            Ok(record) => {
                out.insert(key.value(), record);
            }
            Err(error) => tracing::warn!("schedules.v1 row {}: {error}", key.value()),
        }
    }
    Ok(out)
}

/// Replace one queue's plan, or remove it.
pub fn save_schedule(store: &Store, queue: u64, record: Option<&ScheduleRecord>) -> Result<()> {
    if record.is_none() && !load_schedules(store)?.contains_key(&queue) {
        return Ok(());
    }
    let txn = store.db.begin_write().map_err(super::map_txn)?;
    {
        let mut table = txn.open_table(SCHEDULES).map_err(super::map_table)?;
        match record {
            Some(record) => {
                let bytes = json_bytes(record, "schedules.v1")?;
                table
                    .insert(queue, bytes.as_slice())
                    .map_err(super::map_table)?;
            }
            None => {
                table.remove(queue).map_err(super::map_table)?;
            }
        }
    }
    txn.commit().map_err(super::map_commit)?;
    Ok(())
}

/// Drop membership, the file override and this task's intents inside the
/// caller's delete transaction. Ordinals of the vacated queue are closed
/// up so the remaining run stays contiguous. The high-water is not rewritten.
pub(super) fn purge_task(txn: &redb::WriteTransaction, id: u64) -> Result<()> {
    let member_rows: Vec<(u64, Vec<u8>)> = collect_u64!(txn, QUEUE_MEMBERS);
    let mut members = BTreeMap::new();
    for (task, bytes) in member_rows {
        let member = parse::<MemberRecord>(&bytes, &format!("queue_members.v1 task {task}"))?;
        members.insert(task, member);
    }
    let mut ordinal_updates: Vec<(u64, MemberRecord)> = Vec::new();
    if let Some(member) = members.remove(&id) {
        if let (Some(queue), Some(ordinal)) = (member.queue, member.ordinal) {
            for (task, other) in members.iter_mut() {
                if other.queue == Some(queue) && other.ordinal.is_some_and(|value| value > ordinal)
                {
                    other.ordinal = Some(other.ordinal.unwrap() - 1);
                    ordinal_updates.push((*task, other.clone()));
                }
            }
        }
    }

    let speed_rows: Vec<(String, Vec<u8>)> = collect_str!(txn, SPEED_POLICIES);
    let mut speed_update = None;
    for (key, bytes) in speed_rows {
        if key != SPEED_KEY {
            return Err(invalid(format!("unexpected speed_policies.v1 key '{key}'")));
        }
        let mut policy = parse::<SpeedPolicyRecord>(&bytes, "speed_policies.v1")?;
        if policy.file.remove(&id).is_some() {
            speed_update = Some(policy);
        }
    }

    let ledger_rows: Vec<(u64, Vec<u8>)> = collect_u64!(txn, RUN_LEDGER);
    let mut drop_revisions = Vec::new();
    for (key, bytes) in ledger_rows {
        if key == 0 {
            // Touch the high-water only to reject a corrupt row. Do not rewrite it.
            parse::<IntentHighWater>(&bytes, "run_ledger.v1 high-water")?;
            continue;
        }
        let intent = parse::<IntentRecord>(&bytes, &format!("run_ledger.v1 revision {key}"))?;
        if intent.task == id {
            drop_revisions.push(key);
        }
    }

    {
        let mut table = txn.open_table(QUEUE_MEMBERS).map_err(super::map_table)?;
        table.remove(id).map_err(super::map_table)?;
        for (task, member) in &ordinal_updates {
            let bytes = json_bytes(member, "queue_members.v1")?;
            table
                .insert(*task, bytes.as_slice())
                .map_err(super::map_table)?;
        }
    }
    if let Some(policy) = &speed_update {
        let mut table = txn.open_table(SPEED_POLICIES).map_err(super::map_table)?;
        let bytes = json_bytes(policy, "speed_policies.v1")?;
        table
            .insert(SPEED_KEY, bytes.as_slice())
            .map_err(super::map_table)?;
    }
    {
        let mut table = txn.open_table(RUN_LEDGER).map_err(super::map_table)?;
        for revision in drop_revisions {
            table.remove(revision).map_err(super::map_table)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::num::{NonZeroU32, NonZeroU64};

    use redb::{Database, ReadableDatabase, ReadableTable, TableDefinition};
    use serde_json::json;

    use super::super::records::{
        ColumnLayout, IntakePreferences, SegmentState, SortLayout, TaskState, UiPreferences,
    };
    use super::super::{
        Settings, Store, TaskRecord, ALT_SVC, COUNTERS, INTAKE_PREFERENCES_KEY,
        INTEGRATION_MARKERS, META, SCHEMA_KEY, SCHEMA_VERSION, SEGMENTS, SETTINGS_KEY, TASKS,
        TASK_ID_COUNTER, UI_PREFERENCES, UI_PREFERENCES_KEY,
    };
    use super::*;
    use crate::error::Error;

    fn temp_store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("udm.redb")).unwrap();
        (dir, store)
    }

    fn task(id: u64, root: &std::path::Path) -> TaskRecord {
        let mut record = TaskRecord::new(
            id,
            &format!("https://example.test/{id}.bin"),
            root,
            Some(format!("{id}.bin")),
        );
        record.state = TaskState::Paused;
        record
    }

    fn main_directory() -> QueueDirectory {
        QueueDirectory {
            enabled: true,
            main: Some(1),
            next_id: 2,
            queue_order: vec![1, 2],
            policy_revision: 4,
        }
    }

    fn sample_queues() -> ManagedQueues {
        let mut queues = BTreeMap::new();
        queues.insert(
            1,
            QueueRecord {
                id: 1,
                name: "Main".into(),
                cap: StoredQueueCap::Inherit,
                admitting: true,
            },
        );
        queues.insert(
            2,
            QueueRecord {
                id: 2,
                name: "Batch".into(),
                cap: StoredQueueCap::Capped(NonZeroU32::new(2).unwrap()),
                admitting: false,
            },
        );
        let mut members = BTreeMap::new();
        members.insert(
            1,
            MemberRecord {
                queue: Some(1),
                ordinal: Some(0),
                hold: HoldProvenance::None,
            },
        );
        members.insert(
            2,
            MemberRecord {
                queue: Some(1),
                ordinal: Some(1),
                hold: HoldProvenance::QueueStop,
            },
        );
        members.insert(
            3,
            MemberRecord {
                queue: None,
                ordinal: None,
                hold: HoldProvenance::AfterDelete,
            },
        );
        let mut speed_queues = BTreeMap::new();
        speed_queues.insert(2, StoredCap::Capped(NonZeroU64::new(8192).unwrap()));
        let mut files = BTreeMap::new();
        files.insert(1, StoredFileLimit::Unlimited);
        files.insert(2, StoredFileLimit::Inherit);
        ManagedQueues {
            directory: Some(main_directory()),
            queues,
            members,
            speed: Some(SpeedPolicyRecord {
                revision: 7,
                default_file: StoredCap::Capped(NonZeroU64::new(4096).unwrap()),
                app: StoredCap::Disabled,
                queue: speed_queues,
                file: files,
            }),
        }
    }

    fn plant_tasks(store: &Store, root: &std::path::Path) {
        for id in 1..=3 {
            store.put_task(&task(id, root)).unwrap();
        }
    }

    fn marker(store: &Store) -> u32 {
        let txn = store.db.begin_read().unwrap();
        let meta = txn.open_table(META).unwrap();
        let raw = meta.get(SCHEMA_KEY).unwrap().unwrap();
        u32::from_le_bytes(raw.value().try_into().unwrap())
    }

    fn set_marker(store: &Store, version: u32) {
        let txn = store.db.begin_write().unwrap();
        {
            let mut meta = txn.open_table(META).unwrap();
            meta.insert(SCHEMA_KEY, version.to_le_bytes().as_slice())
                .unwrap();
        }
        txn.commit().unwrap();
    }

    fn u64_len(store: &Store, definition: TableDefinition<u64, &[u8]>) -> usize {
        let txn = store.db.begin_read().unwrap();
        let table = txn.open_table(definition).unwrap();
        table.iter().unwrap().count()
    }

    fn str_len(store: &Store, definition: TableDefinition<&str, &[u8]>) -> usize {
        let txn = store.db.begin_read().unwrap();
        let table = txn.open_table(definition).unwrap();
        table.iter().unwrap().count()
    }

    fn raw_old(txn: redb::ReadTransaction) -> Vec<(&'static str, Vec<(Vec<u8>, Vec<u8>)>)> {
        let mut out = Vec::new();
        {
            let table = txn.open_table(TASKS).unwrap();
            let mut rows: Vec<_> = table
                .iter()
                .unwrap()
                .map(|entry| {
                    let (key, value) = entry.unwrap();
                    (key.value().to_le_bytes().to_vec(), value.value().to_vec())
                })
                .collect();
            rows.sort();
            out.push(("tasks", rows));
        }
        {
            let table = txn.open_table(SEGMENTS).unwrap();
            let mut rows: Vec<_> = table
                .iter()
                .unwrap()
                .map(|entry| {
                    let (key, value) = entry.unwrap();
                    (key.value().to_le_bytes().to_vec(), value.value().to_vec())
                })
                .collect();
            rows.sort();
            out.push(("segments", rows));
        }
        {
            let table = txn.open_table(INTEGRATION_MARKERS).unwrap();
            let mut rows: Vec<_> = table
                .iter()
                .unwrap()
                .map(|entry| {
                    let (key, value) = entry.unwrap();
                    (
                        key.value().as_bytes().to_vec(),
                        value.value().to_le_bytes().to_vec(),
                    )
                })
                .collect();
            rows.sort();
            out.push(("integration", rows));
        }
        {
            let table = txn.open_table(COUNTERS).unwrap();
            let mut rows: Vec<_> = table
                .iter()
                .unwrap()
                .map(|entry| {
                    let (key, value) = entry.unwrap();
                    (
                        key.value().as_bytes().to_vec(),
                        value.value().to_le_bytes().to_vec(),
                    )
                })
                .collect();
            rows.sort();
            out.push(("counters", rows));
        }
        {
            let table = txn.open_table(ALT_SVC).unwrap();
            let mut rows: Vec<_> = table
                .iter()
                .unwrap()
                .map(|entry| {
                    let (key, value) = entry.unwrap();
                    (key.value().as_bytes().to_vec(), value.value().to_vec())
                })
                .collect();
            rows.sort();
            out.push(("alt_svc", rows));
        }
        {
            let table = txn.open_table(META).unwrap();
            let mut rows: Vec<_> = table
                .iter()
                .unwrap()
                .filter_map(|entry| {
                    let (key, value) = entry.unwrap();
                    if key.value() == SCHEMA_KEY {
                        None
                    } else {
                        Some((key.value().as_bytes().to_vec(), value.value().to_vec()))
                    }
                })
                .collect();
            rows.sort();
            out.push(("meta", rows));
        }
        {
            let table = txn.open_table(UI_PREFERENCES).unwrap();
            let mut rows: Vec<_> = table
                .iter()
                .unwrap()
                .map(|entry| {
                    let (key, value) = entry.unwrap();
                    (key.value().as_bytes().to_vec(), value.value().to_vec())
                })
                .collect();
            rows.sort();
            out.push(("ui_preferences", rows));
        }
        out
    }

    fn read_marker(db: &Database) -> u32 {
        let txn = db.begin_read().unwrap();
        let meta = txn.open_table(META).unwrap();
        let raw = meta.get(SCHEMA_KEY).unwrap().unwrap();
        u32::from_le_bytes(raw.value().try_into().unwrap())
    }

    fn layout() -> UiPreferences {
        UiPreferences {
            columns: vec![ColumnLayout {
                id: "name".into(),
                visible: true,
                width: 120.0,
                fixed: true,
            }],
            sort: Some(SortLayout {
                column: "name".into(),
                descending: false,
            }),
        }
    }

    /// A database whose marker is 4 and whose tables are exactly the schema-4
    /// set. It has never contained the four schema-5 tables.
    fn write_v4(path: &std::path::Path) -> Vec<(&'static str, Vec<(Vec<u8>, Vec<u8>)>)> {
        let db = Database::create(path).unwrap();
        let prefs = layout();
        let intake = IntakePreferences {
            clipboard_monitor: true,
        };
        let opaque = json!({
            "id": 2,
            "url": "https://example.test/opaque.bin",
            "final_url": "https://example.test/opaque.bin",
            "filename": "opaque.bin",
            "dest_dir": path.parent().unwrap().display().to_string(),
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
        let record = TaskRecord::new(
            1,
            "https://example.test/file.bin",
            path.parent().unwrap(),
            Some("file.bin".into()),
        );
        let txn = db.begin_write().unwrap();
        {
            let mut tasks = txn.open_table(TASKS).unwrap();
            tasks
                .insert(1u64, serde_json::to_vec(&record).unwrap().as_slice())
                .unwrap();
            tasks
                .insert(2u64, serde_json::to_vec(&opaque).unwrap().as_slice())
                .unwrap();
            let mut segments = txn.open_table(SEGMENTS).unwrap();
            segments
                .insert(
                    1u64,
                    serde_json::to_vec(&vec![SegmentState::new(0, 0, 99)])
                        .unwrap()
                        .as_slice(),
                )
                .unwrap();
            let mut counters = txn.open_table(COUNTERS).unwrap();
            counters.insert(TASK_ID_COUNTER, 2u64).unwrap();
            let mut markers = txn.open_table(INTEGRATION_MARKERS).unwrap();
            markers.insert("tx-opaque", 2u64).unwrap();
            let mut alt = txn.open_table(ALT_SVC).unwrap();
            alt.insert("example.test:443", b"opaque-alt-svc".as_slice())
                .unwrap();
            let mut meta = txn.open_table(META).unwrap();
            meta.insert(
                SETTINGS_KEY,
                Settings::default().to_json().unwrap().as_slice(),
            )
            .unwrap();
            meta.insert(SCHEMA_KEY, 4u32.to_le_bytes().as_slice())
                .unwrap();
            let mut ui = txn.open_table(UI_PREFERENCES).unwrap();
            ui.insert(
                UI_PREFERENCES_KEY,
                serde_json::to_vec(&prefs).unwrap().as_slice(),
            )
            .unwrap();
            ui.insert(
                INTAKE_PREFERENCES_KEY,
                serde_json::to_vec(&intake).unwrap().as_slice(),
            )
            .unwrap();
        }
        txn.commit().unwrap();
        let snapshot = raw_old(db.begin_read().unwrap());
        assert_eq!(read_marker(&db), 4);
        drop(db);
        snapshot
    }

    fn table_missing_u64(db: &Database, definition: TableDefinition<u64, &[u8]>) -> bool {
        let txn = db.begin_read().unwrap();
        txn.open_table(definition).is_err()
    }

    #[test]
    fn fresh_schema_5_is_empty_and_reopen_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("udm.redb");
        let store = Store::open(&path).unwrap();
        assert_eq!(SCHEMA_VERSION, 5);
        assert_eq!(marker(&store), 5);
        assert_eq!(u64_len(&store, QUEUES), 0);
        assert_eq!(u64_len(&store, QUEUE_MEMBERS), 0);
        assert_eq!(u64_len(&store, RUN_LEDGER), 0);
        assert_eq!(str_len(&store, SPEED_POLICIES), 0);
        assert_eq!(store.load_managed().unwrap(), ManagedSnapshot::disabled());
        drop(store);

        let store = Store::open(&path).unwrap();
        assert_eq!(marker(&store), 5);
        assert_eq!(store.load_managed().unwrap(), ManagedSnapshot::disabled());
        drop(store);

        // An equal-version open recreates a missing table and still writes
        // no directory, Main or default policy.
        {
            let db = Database::open(&path).unwrap();
            let txn = db.begin_write().unwrap();
            assert!(txn.delete_table(QUEUES).unwrap());
            txn.commit().unwrap();
        }
        let store = Store::open(&path).unwrap();
        assert_eq!(marker(&store), 5);
        assert_eq!(u64_len(&store, QUEUES), 0);
        assert_eq!(store.load_managed().unwrap(), ManagedSnapshot::disabled());
    }

    #[test]
    fn schema4_without_the_new_tables_upgrades_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("udm.redb");
        let before = write_v4(&path);
        let store = Store::open(&path).unwrap();
        assert_eq!(marker(&store), 5);
        assert_eq!(raw_old(store.db.begin_read().unwrap()), before);
        assert_eq!(u64_len(&store, QUEUES), 0);
        assert_eq!(u64_len(&store, QUEUE_MEMBERS), 0);
        assert_eq!(u64_len(&store, RUN_LEDGER), 0);
        assert_eq!(str_len(&store, SPEED_POLICIES), 0);
        assert_eq!(store.load_managed().unwrap(), ManagedSnapshot::disabled());
        assert_eq!(store.load_ui_preferences().unwrap(), Some(layout()));
        assert_eq!(
            store.load_intake_preferences().unwrap(),
            Some(IntakePreferences {
                clipboard_monitor: true
            })
        );
        assert_eq!(
            store.get_task(1).unwrap().unwrap().url,
            "https://example.test/file.bin"
        );
        assert!(store.load_settings().unwrap().is_some());
        drop(store);

        let store = Store::open(&path).unwrap();
        assert_eq!(raw_old(store.db.begin_read().unwrap()), before);
        assert_eq!(store.load_managed().unwrap(), ManagedSnapshot::disabled());
    }

    fn assert_wrong_type_aborts(definition_name: &str, plant: fn(&redb::WriteTransaction)) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("udm.redb");
        let before = write_v4(&path);
        {
            let db = Database::open(&path).unwrap();
            let txn = db.begin_write().unwrap();
            plant(&txn);
            txn.commit().unwrap();
        }
        let opened = Store::open(&path);
        assert!(
            opened.is_err(),
            "{definition_name}: open should fail, got {opened:?}"
        );
        let db = Database::open(&path).unwrap();
        assert_eq!(read_marker(&db), 4, "{definition_name}: marker moved");
        assert_eq!(raw_old(db.begin_read().unwrap()), before, "{definition_name}: old bytes changed");
    }

    #[test]
    fn wrong_type_queues_aborts_the_migration() {
        assert_wrong_type_aborts("queues.v1", |txn| {
            let mut table = txn
                .open_table(TableDefinition::<u64, u64>::new("queues.v1"))
                .unwrap();
            table.insert(1u64, &1u64).unwrap();
        });
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("udm.redb");
        write_v4(&path);
        {
            let db = Database::open(&path).unwrap();
            let txn = db.begin_write().unwrap();
            {
                let mut table = txn
                    .open_table(TableDefinition::<u64, u64>::new("queues.v1"))
                    .unwrap();
                table.insert(1u64, &1u64).unwrap();
            }
            txn.commit().unwrap();
            drop(db);
        }
        assert!(Store::open(&path).is_err());
        let db = Database::open(&path).unwrap();
        assert!(table_missing_u64(
            &db,
            TableDefinition::new("queue_members.v1")
        ));
        assert!(table_missing_u64(
            &db,
            TableDefinition::new("run_ledger.v1")
        ));
        let txn = db.begin_read().unwrap();
        assert!(txn
            .open_table(TableDefinition::<&str, &[u8]>::new("speed_policies.v1"))
            .is_err());
    }

    #[test]
    fn wrong_type_members_aborts_the_migration() {
        assert_wrong_type_aborts("queue_members.v1", |txn| {
            let mut table = txn
                .open_table(TableDefinition::<&str, &[u8]>::new("queue_members.v1"))
                .unwrap();
            table.insert("1", b"nope".as_slice()).unwrap();
        });
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("udm.redb");
        write_v4(&path);
        {
            let db = Database::open(&path).unwrap();
            let txn = db.begin_write().unwrap();
            txn.open_table(TableDefinition::<&str, &[u8]>::new("queue_members.v1"))
                .unwrap();
            txn.commit().unwrap();
        }
        assert!(Store::open(&path).is_err());
        let db = Database::open(&path).unwrap();
        assert!(table_missing_u64(&db, TableDefinition::new("queues.v1")));
        assert!(table_missing_u64(
            &db,
            TableDefinition::new("run_ledger.v1")
        ));
        let txn = db.begin_read().unwrap();
        assert!(txn
            .open_table(TableDefinition::<&str, &[u8]>::new("speed_policies.v1"))
            .is_err());
    }

    #[test]
    fn wrong_type_ledger_aborts_the_migration() {
        assert_wrong_type_aborts("run_ledger.v1", |txn| {
            let mut table = txn
                .open_table(TableDefinition::<u64, u64>::new("run_ledger.v1"))
                .unwrap();
            table.insert(0u64, &1u64).unwrap();
        });
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("udm.redb");
        write_v4(&path);
        {
            let db = Database::open(&path).unwrap();
            let txn = db.begin_write().unwrap();
            txn.open_table(TableDefinition::<u64, u64>::new("run_ledger.v1"))
                .unwrap();
            txn.commit().unwrap();
        }
        assert!(Store::open(&path).is_err());
        let db = Database::open(&path).unwrap();
        assert!(table_missing_u64(&db, TableDefinition::new("queues.v1")));
        assert!(table_missing_u64(
            &db,
            TableDefinition::new("queue_members.v1")
        ));
        let txn = db.begin_read().unwrap();
        assert!(txn
            .open_table(TableDefinition::<&str, &[u8]>::new("speed_policies.v1"))
            .is_err());
    }

    #[test]
    fn wrong_type_speed_aborts_the_migration() {
        assert_wrong_type_aborts("speed_policies.v1", |txn| {
            let mut table = txn
                .open_table(TableDefinition::<u64, &[u8]>::new("speed_policies.v1"))
                .unwrap();
            table.insert(1u64, b"nope".as_slice()).unwrap();
        });
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("udm.redb");
        write_v4(&path);
        {
            let db = Database::open(&path).unwrap();
            let txn = db.begin_write().unwrap();
            txn.open_table(TableDefinition::<u64, &[u8]>::new("speed_policies.v1"))
                .unwrap();
            txn.commit().unwrap();
        }
        assert!(Store::open(&path).is_err());
        let db = Database::open(&path).unwrap();
        assert!(table_missing_u64(&db, TableDefinition::new("queues.v1")));
        assert!(table_missing_u64(
            &db,
            TableDefinition::new("queue_members.v1")
        ));
        assert!(table_missing_u64(
            &db,
            TableDefinition::new("run_ledger.v1")
        ));
    }

    #[test]
    fn schema6_is_refused_before_feature_records_are_read() {
        let (dir, store) = temp_store();
        let path = dir.path().join("udm.redb");
        let record = task(1, dir.path());
        store.put_task(&record).unwrap();
        store.save_ui_preferences(&layout()).unwrap();
        {
            let txn = store.db.begin_write().unwrap();
            {
                let mut queues = txn.open_table(QUEUES).unwrap();
                queues.insert(1u64, b"{".as_slice()).unwrap();
            }
            txn.commit().unwrap();
        }
        let before_tasks = {
            let txn = store.db.begin_read().unwrap();
            let tasks = txn.open_table(TASKS).unwrap();
            tasks.get(1u64).unwrap().unwrap().value().to_vec()
        };
        let corrupt = {
            let txn = store.db.begin_read().unwrap();
            let queues = txn.open_table(QUEUES).unwrap();
            queues.get(1u64).unwrap().unwrap().value().to_vec()
        };
        set_marker(&store, 6);
        drop(store);

        let refused = Store::open(&path);
        match refused {
            Err(Error::Storage(message)) => {
                assert!(
                    message.contains("newer than this build"),
                    "feature records were read before the marker: {message}"
                );
                assert!(
                    !message.contains("managed"),
                    "corrupt queue json was parsed: {message}"
                );
            }
            other => panic!("expected a schema refusal, got {other:?}"),
        }
        let db = Database::open(&path).unwrap();
        assert_eq!(read_marker(&db), 6);
        let txn = db.begin_read().unwrap();
        assert_eq!(
            txn.open_table(TASKS)
                .unwrap()
                .get(1u64)
                .unwrap()
                .unwrap()
                .value(),
            before_tasks.as_slice()
        );
        assert_eq!(
            txn.open_table(QUEUES)
                .unwrap()
                .get(1u64)
                .unwrap()
                .unwrap()
                .value(),
            corrupt.as_slice()
        );
        drop(txn);
        drop(db);

        {
            let db = Database::open(&path).unwrap();
            let txn = db.begin_write().unwrap();
            {
                let mut meta = txn.open_table(META).unwrap();
                meta.insert(SCHEMA_KEY, 5u32.to_le_bytes().as_slice())
                    .unwrap();
            }
            txn.commit().unwrap();
        }
        let store = Store::open(&path).unwrap();
        assert_eq!(store.get_task(1).unwrap().unwrap().url, record.url);
        assert_eq!(store.load_ui_preferences().unwrap(), Some(layout()));
        let managed = store.load_managed();
        assert!(
            managed.is_err(),
            "corrupt feature json must still fail closed, got {managed:?}"
        );
    }

    #[test]
    fn tagged_states_round_trip_and_invalid_values_fail_closed() {
        let (dir, store) = temp_store();
        plant_tasks(&store, dir.path());
        let queues = sample_queues();
        store.save_managed(&queues).unwrap();
        let loaded = store.load_managed().unwrap();
        assert_eq!(loaded.queues(), queues);
        assert_eq!(loaded.high_water, 0);
        assert!(loaded.intents.is_empty());
        let raw_speed = {
            let txn = store.db.begin_read().unwrap();
            let table = txn.open_table(SPEED_POLICIES).unwrap();
            let bytes = table.get(SPEED_KEY).unwrap().unwrap().value().to_vec();
            String::from_utf8(bytes).unwrap()
        };
        assert!(raw_speed.contains("\"disabled\""));
        assert!(raw_speed.contains("{\"capped\":4096}"));
        assert!(raw_speed.contains("\"unlimited\""));
        assert!(!raw_speed.contains("membership"));

        // A refused save writes nothing on top of the good rows.
        let mut broken = queues.clone();
        broken.members.insert(
            1,
            MemberRecord {
                queue: Some(99),
                ordinal: Some(0),
                hold: HoldProvenance::None,
            },
        );
        assert!(store
            .save_managed(&broken)
            .unwrap_err()
            .to_string()
            .contains("dangling queue"));
        assert_eq!(store.load_managed().unwrap().queues(), queues);

        let mut gapped = queues.clone();
        gapped.members.get_mut(&2).unwrap().ordinal = Some(2);
        assert!(store
            .save_managed(&gapped)
            .unwrap_err()
            .to_string()
            .contains("ordinal gap"));
        assert_eq!(store.load_managed().unwrap().queues(), queues);

        {
            let txn = store.db.begin_write().unwrap();
            {
                let mut speed = txn.open_table(SPEED_POLICIES).unwrap();
                let mut value = serde_json::to_value(queues.speed.as_ref().unwrap()).unwrap();
                value
                    .as_object_mut()
                    .unwrap()
                    .insert("membership".into(), json!({}));
                speed
                    .insert(SPEED_KEY, serde_json::to_vec(&value).unwrap().as_slice())
                    .unwrap();
            }
            txn.commit().unwrap();
        }
        let unknown = store.load_managed().unwrap_err().to_string();
        assert!(
            unknown.contains("unknown field"),
            "membership was accepted: {unknown}"
        );

        let zero_bytes =
            br#"{"revision":7,"default_file":{"capped":0},"app":"disabled","queue":{},"file":{}}"#;
        {
            let txn = store.db.begin_write().unwrap();
            {
                let mut speed = txn.open_table(SPEED_POLICIES).unwrap();
                speed.insert(SPEED_KEY, zero_bytes.as_slice()).unwrap();
            }
            txn.commit().unwrap();
        }
        let zero = store.load_managed().unwrap_err().to_string();
        assert!(zero.contains("invalid zero"), "zero was coerced: {zero}");
        {
            let txn = store.db.begin_read().unwrap();
            let speed = txn.open_table(SPEED_POLICIES).unwrap();
            assert_eq!(
                speed.get(SPEED_KEY).unwrap().unwrap().value(),
                zero_bytes.as_slice(),
                "invalid zero was rewritten"
            );
        }
    }

    #[test]
    fn high_water_survives_prune_and_reopen() {
        let (dir, store) = temp_store();
        plant_tasks(&store, dir.path());
        let queues = sample_queues();
        store.save_managed(&queues).unwrap();
        let first = IntentRecord {
            revision: 1,
            policy: 4,
            task: 1,
            queue: Some(1),
            kind: StoredIntentKind::Start,
            state: StoredIntentState::Pending,
            owned: true,
        };
        let mut second = first.clone();
        second.revision = 2;
        second.task = 2;
        second.kind = StoredIntentKind::Stop;
        store.journal_intent(&first).unwrap();
        store.journal_intent(&second).unwrap();
        let mut issued = first.clone();
        issued.state = StoredIntentState::Issued;
        store.journal_intent(&issued).unwrap();
        let mut acked = issued.clone();
        acked.state = StoredIntentState::Acknowledged;
        store.journal_intent(&acked).unwrap();

        let gap = IntentRecord {
            revision: 4,
            ..second.clone()
        };
        assert!(store.journal_intent(&gap).is_err());
        let mut reused = first.clone();
        reused.task = 3;
        reused.state = StoredIntentState::Issued;
        assert!(store.journal_intent(&reused).is_err());

        let high_before = {
            let txn = store.db.begin_read().unwrap();
            let ledger = txn.open_table(RUN_LEDGER).unwrap();
            ledger.get(0u64).unwrap().unwrap().value().to_vec()
        };
        assert_eq!(store.prune_acknowledged_intents().unwrap(), 1);
        let loaded = store.load_managed().unwrap();
        assert_eq!(loaded.high_water, 2);
        assert!(loaded.intents.get(&1).is_none());
        assert_eq!(
            loaded.intents.get(&2).unwrap().state,
            StoredIntentState::Pending
        );
        {
            let txn = store.db.begin_read().unwrap();
            let ledger = txn.open_table(RUN_LEDGER).unwrap();
            assert_eq!(
                ledger.get(0u64).unwrap().unwrap().value(),
                high_before.as_slice(),
                "prune rewrote the high-water"
            );
        }
        drop(store);
        let store = Store::open(dir.path().join("udm.redb")).unwrap();
        let loaded = store.load_managed().unwrap();
        assert_eq!(loaded.high_water, 2);
        assert!(loaded.intents.get(&1).is_none());
        assert!(loaded.intents.contains_key(&2));

        let mut aborted = second.clone();
        aborted.state = StoredIntentState::Aborted;
        store.journal_intent(&aborted).unwrap();
        assert_eq!(store.prune_acknowledged_intents().unwrap(), 1);
        assert!(store.load_managed().unwrap().intents.is_empty());
    }

    #[test]
    fn add_managed_is_atomic_and_requires_a_paused_task() {
        let (dir, store) = temp_store();
        let mut queues = sample_queues();
        queues.members.clear();
        queues.speed.as_mut().unwrap().file.clear();
        store.save_managed(&queues).unwrap();

        // The id is allocated before the insert. A refused insert wastes it
        // and must not leave a task or a member.
        let wasted = store.next_task_id().unwrap();
        assert_eq!(wasted, 1);
        let member = MemberRecord {
            queue: Some(2),
            ordinal: Some(0),
            hold: HoldProvenance::None,
        };
        let mut queued = task(wasted, dir.path());
        queued.state = TaskState::Queued;
        assert!(store
            .add_managed(&queued, &[], &member)
            .unwrap_err()
            .to_string()
            .contains("start_paused"));
        assert!(store.get_task(wasted).unwrap().is_none());

        let mut paused = task(wasted, dir.path());
        paused.state = TaskState::Paused;
        let bad_ordinal = MemberRecord {
            ordinal: Some(5),
            ..member.clone()
        };
        assert!(store
            .add_managed(&paused, &[SegmentState::new(0, 0, 3)], &bad_ordinal)
            .unwrap_err()
            .to_string()
            .contains("ordinal gap"));
        assert!(store.get_task(wasted).unwrap().is_none());
        assert!(store.get_segments(wasted).unwrap().is_empty());

        let created = store.next_task_id().unwrap();
        assert_eq!(created, 2, "the refused insert must not roll the id back");
        let mut record = task(created, dir.path());
        record.state = TaskState::Paused;
        store
            .add_managed(&record, &[SegmentState::new(0, 0, 3)], &member)
            .unwrap();
        assert_eq!(
            store.get_task(created).unwrap().unwrap().state,
            TaskState::Paused
        );
        assert_eq!(store.get_segments(created).unwrap().len(), 1);
        let loaded = store.load_managed().unwrap();
        assert_eq!(loaded.members.get(&created), Some(&member));
        assert!(
            !loaded.members.contains_key(&wasted),
            "a refused add left a membership row"
        );
        assert!(store
            .add_managed(&record, &[], &member)
            .unwrap_err()
            .to_string()
            .contains("already exists"));
        assert_eq!(
            store.load_managed().unwrap().members.get(&created),
            Some(&member)
        );
    }

    #[test]
    fn both_deletion_paths_drop_managed_rows() {
        let (dir, store) = temp_store();
        plant_tasks(&store, dir.path());
        // A fourth task is the integration victim. put_task does not bump the
        // counter; give it an explicit id.
        let mut integration = task(4, dir.path());
        integration.integration_tx = Some("tx-reaper".into());
        store.put_task(&integration).unwrap();
        let mut queues = sample_queues();
        queues.members.insert(
            4,
            MemberRecord {
                queue: Some(1),
                ordinal: Some(2),
                hold: HoldProvenance::None,
            },
        );
        queues
            .speed
            .as_mut()
            .unwrap()
            .file
            .insert(1, StoredFileLimit::Unlimited);
        queues
            .speed
            .as_mut()
            .unwrap()
            .file
            .insert(4, StoredFileLimit::Capped(NonZeroU64::new(1024).unwrap()));
        store.save_managed(&queues).unwrap();
        store
            .journal_intent(&IntentRecord {
                revision: 1,
                policy: 4,
                task: 1,
                queue: Some(1),
                kind: StoredIntentKind::Start,
                state: StoredIntentState::Pending,
                owned: true,
            })
            .unwrap();
        store
            .journal_intent(&IntentRecord {
                revision: 2,
                policy: 4,
                task: 4,
                queue: Some(1),
                kind: StoredIntentKind::Start,
                state: StoredIntentState::Pending,
                owned: true,
            })
            .unwrap();
        let high = {
            let txn = store.db.begin_read().unwrap();
            let ledger = txn.open_table(RUN_LEDGER).unwrap();
            ledger.get(0u64).unwrap().unwrap().value().to_vec()
        };

        store.delete_task(1).unwrap();
        let loaded = store.load_managed().unwrap();
        assert!(!loaded.members.contains_key(&1));
        assert!(loaded.intents.get(&1).is_none());
        assert!(loaded.intents.contains_key(&2));
        assert_eq!(loaded.high_water, 2);
        assert_eq!(
            loaded.members.get(&2).unwrap().ordinal,
            Some(0),
            "the vacated ordinal was not closed up"
        );
        assert_eq!(loaded.members.get(&4).unwrap().ordinal, Some(1));
        assert!(!loaded.speed.unwrap().file.contains_key(&1));
        {
            let txn = store.db.begin_read().unwrap();
            let ledger = txn.open_table(RUN_LEDGER).unwrap();
            assert_eq!(ledger.get(0u64).unwrap().unwrap().value(), high.as_slice());
        }

        store
            .delete_task_with_integration_marker(4, Some("tx-reaper"))
            .unwrap();
        let loaded = store.load_managed().unwrap();
        assert!(!loaded.members.contains_key(&4));
        assert!(loaded.intents.get(&2).is_none());
        assert_eq!(loaded.high_water, 2);
        assert!(!loaded.speed.unwrap().file.contains_key(&4));
        assert_eq!(store.integration_task_id("tx-reaper").unwrap(), Some(4));
        assert!(store.get_task(4).unwrap().is_none());

        // A conflicting marker aborts before any managed row moves.
        let mut other = task(5, dir.path());
        other.integration_tx = Some("tx-reaper".into());
        store.put_task(&other).unwrap();
        let mut with_other = store.load_managed().unwrap().queues();
        with_other.members.insert(
            5,
            MemberRecord {
                queue: Some(1),
                ordinal: Some(1),
                hold: HoldProvenance::None,
            },
        );
        store.save_managed(&with_other).unwrap();
        assert!(store
            .delete_task_with_integration_marker(5, Some("tx-reaper"))
            .is_err());
        assert!(store.get_task(5).unwrap().is_some());
        assert!(store.load_managed().unwrap().members.contains_key(&5));
    }

    #[test]
    fn closed_admission_and_its_stop_journal_commit_together() {
        let (dir, store) = temp_store();
        plant_tasks(&store, dir.path());
        let mut queued = store.get_task(2).unwrap().unwrap();
        queued.state = TaskState::Queued;
        store.put_task(&queued).unwrap();
        let queues = sample_queues();
        store.save_managed(&queues).unwrap();
        let mut closed = queues.clone();
        closed.queues.get_mut(&1).unwrap().admitting = false;
        let illegal = IntentRecord {
            revision: 9,
            policy: 4,
            task: 1,
            queue: Some(1),
            kind: StoredIntentKind::Stop,
            state: StoredIntentState::Pending,
            owned: true,
        };
        assert!(store.commit_managed(&closed, &[], &[illegal]).is_err());
        assert!(store.load_managed().unwrap().queues().queues[&1].admitting);

        let stop = IntentRecord {
            revision: 1,
            policy: 4,
            task: 2,
            queue: Some(1),
            kind: StoredIntentKind::Stop,
            state: StoredIntentState::Pending,
            owned: true,
        };
        store.commit_managed(&closed, &[], &[stop.clone()]).unwrap();
        let loaded = store.load_managed().unwrap();
        assert!(!loaded.queues[&1].admitting);
        assert_eq!(loaded.intents.get(&1), Some(&stop));
        assert_eq!(loaded.high_water, 1);
        // Closing the gate journals the stop and does not itself pause.
        assert_eq!(store.get_task(2).unwrap().unwrap().state, TaskState::Queued);
    }
}
