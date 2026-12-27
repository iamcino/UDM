//! Browser-integration coordinator (G5 slice 1).
//!
//! The server side of the frozen browser-integration IPC contract
//! (`review-artifacts/zed-ipc-integration-freeze-2026-11-08.md`, accepted
//! 2026-11-08). Adapter details deferred by the freeze are settled in
//! `review-artifacts/garen-g5-design-integration-2026-11-09.md`:
//!
//! * the wire discriminator is the `op` field of a versioned JSON object;
//! * the intent fingerprint is SHA-256 over a canonical JSON form built
//!   from the validated intent struct, never from raw request bytes;
//! * the commit/task association boundary is the `integration_tx` marker the
//!   engine writes in the same durable `put_task` that creates the task,
//!   which is the recovery evidence the freeze §5 requires.
//!
//! Invariants held here: transaction IDs are opaque strings; engine task
//! IDs stay `u64` (the wire sees them only as decimal-string `task_ref`);
//! the schema marker is upgraded independently of these additive integration
//! records; the lease is an injected configuration
//! parameter with no default (its production value is an open owner
//! decision, freeze §5); a lost commit surfaces as `recovery_required`
//! and nothing else — there is no `IntegrationPending` engine state and no
//! recovery UI in this slice.
//!
//! The coordinator owns no transport. Slice 2 brings the named pipe, the
//! pairing handshake that establishes the caller identity used here, and
//! the `UDM-host` bridge. Caller identity is therefore an input to every
//! operation, never a field of the request payload (freeze §6).
//!
//! Concurrency: every coordinator operation - including materialization and
//! the open-time recovery pass - runs under the coordinator's single lock,
//! and materialization is only ever invoked with that lock held. The marker
//! lookup-then-Add sequence therefore cannot interleave inside the one
//! coordinator a data instance is allowed to have (freeze: one coordinator
//! per user/data-directory instance), so at most one engine task is ever
//! created per transaction. The only writer of the marker is
//! [`EngineAdapter::add_integration_task`], called solely by the coordinator.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::engine::{AddRequest, Engine};
use crate::error::{Error, Result};
use crate::util;

/// The validated, immutable download intent bound to a transaction
/// (freeze §4). Wire v1 is GET-only in practice; wire v2 admits POST only
/// with a captured body hash (A21). Differences that survive validation are
/// material: they change the fingerprint and therefore conflict on replay
/// (freeze §3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntegrationIntent {
    pub url: String,
    pub method: String,
    pub filename_hint: Option<String>,
    pub size_hint: Option<u64>,
    /// The browser's own identity for its download (opaque to udm).
    pub browser_download_id: String,
    /// Destination intent as an absolute path, when the browser
    /// supplies one. Engine routing rules (G2) stay authoritative.
    pub dest_dir: Option<String>,
    /// The browser page that initiated the download. Carried as the HTTP
    /// Referer on probes and byte-range requests; absent on older wire peers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub referrer: Option<String>,
    /// SHA-256 of the captured POST body (A21), absent for GET and older
    /// wire peers. The body itself never enters this plaintext intent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_sha256: Option<String>,
    /// The browser saw a playlist here: take the stream, not the list.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub media: bool,
    /// The link that redirected the browser to `url`. Asked again when `url`
    /// has expired; not part of the fingerprint, because it names no other
    /// download.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_url: Option<String>,
}

impl IntegrationIntent {
    pub fn is_media(&self) -> bool {
        self.method.eq_ignore_ascii_case("GET")
            && (self.media || crate::media::is_playlist_url(&self.url))
    }
}

impl IntegrationIntent {
    /// Upper-case the method and check the intent is one this build can
    /// honour. Called by `prepare` before fingerprinting, so the
    /// fingerprint always covers the validated form.
    pub fn validate_and_normalize(&mut self) -> Result<()> {
        self.method = self.method.to_ascii_uppercase();
        if self.method != "GET" && self.method != "POST" {
            return Err(Error::Other(format!(
                "integration: unsupported method {:?} (GET and replayable POST only)",
                self.method
            )));
        }
        if self.method == "POST" {
            let valid_hash = self.body_sha256.as_deref().is_some_and(|hash| {
                hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())
            });
            if !valid_hash {
                return Err(Error::Other(
                    "integration: POST without a captured body hash is not-replayable".into(),
                ));
            }
        }
        if self.url.trim().is_empty() {
            return Err(Error::Other("integration: empty URL".into()));
        }
        // The engine's own URL validation: scheme and shape eligibility
        // are decided in exactly one place.
        crate::net::stack::validate(&self.url)?;
        if self.browser_download_id.trim().is_empty() {
            return Err(Error::Other(
                "integration: empty browser download identity".into(),
            ));
        }
        // A malformed or non-http referrer is a bad display hint, not a
        // reason to reject the browser handoff.
        self.referrer = self.referrer.take().and_then(|referrer| {
            crate::net::stack::validate(&referrer)
                .ok()
                .map(|_| referrer)
        });
        Ok(())
    }

    /// SHA-256 (hex) over the canonical JSON of this intent: keys in
    /// alphabetical order, no insignificant whitespace, strings
    /// JSON-escaped. Built from the struct, never from raw bytes, so
    /// equal fingerprints mean equal validated intents (freeze §3,
    /// design integration §2).
    pub fn fingerprint(&self) -> String {
        fn js(v: &str) -> String {
            serde_json::to_string(v).expect("string serialization cannot fail")
        }
        fn jo(v: &Option<String>) -> String {
            match v {
                Some(s) => js(s),
                None => "null".to_string(),
            }
        }
        let referrer = self
            .referrer
            .as_ref()
            .map(|referrer| format!(",\"referrer\":{}", js(referrer)))
            .unwrap_or_default();
        let body_sha256 = self
            .body_sha256
            .as_ref()
            .map(|hash| format!(",\"body_sha256\":{}", js(hash)))
            .unwrap_or_default();
        let canonical = format!(
            "{{\"browser_download_id\":{}{},\"dest_dir\":{},\"filename_hint\":{},\"method\":{}{},\"size_hint\":{},\"url\":{}}}",
            js(&self.browser_download_id),
            body_sha256,
            jo(&self.dest_dir),
            jo(&self.filename_hint),
            js(&self.method),
            referrer,
            self.size_hint
                .map(|n| n.to_string())
                .unwrap_or_else(|| "null".to_string()),
            js(&self.url),
        );
        let digest = Sha256::digest(canonical.as_bytes());
        hex::encode(digest)
    }
}

/// Destination, filename, and start mode chosen for a integration.
/// Bound once, on the first accepted commit, then reused for replay
/// and materialization. `filename` is stored only after the engine's
/// filename sanitizer has accepted it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserDecision {
    pub dest_dir: String,
    pub filename: String,
    pub start_paused: bool,
    /// What to take from a stream; `None` means the best quality.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<crate::media::MediaChoice>,
}

impl UserDecision {
    /// Reject an empty destination and normalize `filename` with
    /// [`crate::util::sanitize_filename`]. A filename that sanitizes
    /// to empty is a validation error. The normalized filename is what
    /// replay compares and what materialization uses.
    pub fn validate_and_normalize(&mut self) -> Result<()> {
        if self.dest_dir.trim().is_empty() {
            return Err(Error::Other(
                "integration: decision dest_dir is empty".into(),
            ));
        }
        let filename = util::sanitize_filename(&self.filename);
        if filename.is_empty() {
            return Err(Error::Other(
                "integration: decision filename sanitizes to empty".into(),
            ));
        }
        self.filename = filename;
        Ok(())
    }
}

/// Durable integration phase (freeze §3). These are not engine
/// [`crate::TaskState`] values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IntegrationState {
    Prepared,
    Committed,
    Aborted,
    Expired,
    /// Dialog Cancel (0.3.0): the integration was dropped before commit.
    /// Distinct from [`IntegrationState::Aborted`], which means the browser
    /// kept its own download. A durable tombstone, same as the others.
    Discarded,
}

/// What the coordinator durably knows about who owns the download on
/// the browser side (freeze §4). Never fabricated from a host exit or
/// a transport timeout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BrowserDisposition {
    /// Not yet established either way.
    Unresolved,
    /// The browser confirmed it cancelled its download for the integration.
    CancelledForIntegration,
    /// The browser confirmed it keeps its download (abort path).
    Retained,
}

/// The durable logical record of one transaction (freeze §4). A record
/// in a terminal state is the transaction's tombstone: it keeps the
/// key, caller, intent binding and outcome so replays are answered
/// forever, and task removal never resurrects the integration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntegrationRecord {
    /// Opaque transaction ID (never parsed, never an engine ID).
    pub tx: String,
    /// Authenticated caller identity established by the transport.
    pub caller: String,
    /// The accepted intent. `None` only on an abort tombstone written
    /// before any prepare: the absence is recorded explicitly so a
    /// delayed prepare for the same key is rejected (freeze §4).
    pub intent: Option<IntegrationIntent>,
    /// Fingerprint of the accepted intent; `None` exactly when
    /// `intent` is `None`.
    pub fingerprint: Option<String>,
    pub state: IntegrationState,
    pub created_at_ms: i64,
    /// Original lease deadline. Never extended by a retry or a
    /// coordinator restart (freeze §3/§5).
    pub expires_at_ms: Option<i64>,
    pub transition_at_ms: i64,
    pub disposition: BrowserDisposition,
    /// The one engine task associated with this integration, once
    /// materialized. Absence is not evidence that Add is safe to
    /// repeat; `association_pending` carries that distinction.
    pub engine_task_id: Option<u64>,
    /// The commitment is durable but the association write has not
    /// landed yet (or materialization has not succeeded). Recovery
    /// resolves it through the engine's `integration_tx` marker.
    pub association_pending: bool,
    /// Durable terminal/recovery note, sufficient for deterministic
    /// retries (freeze §4).
    pub outcome: Option<String>,
    /// Decision bound by the first accepted commit (0.3.0). Absent on
    /// pre-0.3.0 journals and on legacy commits that supplied none.
    #[serde(default)]
    pub decision: Option<UserDecision>,
    /// Last engine Add failure while the association is still pending.
    /// Cleared when materialization succeeds. Absent on older journals.
    #[serde(default)]
    pub materialize_error: Option<String>,
    /// A non-empty browser context existed when this record was prepared.
    /// The boolean is not secret; the context itself never enters the journal.
    #[serde(default)]
    pub context_expected: bool,
}

/// The reply vocabulary of the four operations (freeze §3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IntegrationStatus {
    Prepared,
    Committed,
    Aborted,
    Expired,
    /// The transaction was discarded before commit (0.3.0 dialog Cancel).
    Discarded,
    /// Wire v2 (0.7.0): UDM answered `take` and holds an offer that is
    /// not yet released. Reply-only: offers are never journaled.
    Offered,
    /// Wire v2 (0.7.0): the transaction was handed back to the browser
    /// (`return`). Reply-only; the journal keeps a `Discarded` tombstone.
    Returned,
    NotFound,
    Conflict,
    RecoveryRequired,
}

impl IntegrationStatus {
    fn of(state: IntegrationState) -> IntegrationStatus {
        match state {
            IntegrationState::Prepared => IntegrationStatus::Prepared,
            IntegrationState::Committed => IntegrationStatus::Committed,
            IntegrationState::Aborted => IntegrationStatus::Aborted,
            IntegrationState::Expired => IntegrationStatus::Expired,
            IntegrationState::Discarded => IntegrationStatus::Discarded,
        }
    }
}

/// One operation's answer. Every reply identifies the transaction and
/// the authoritative state (freeze §3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IntegrationReply {
    pub status: IntegrationStatus,
    pub tx: String,
    /// The authoritative integration state, when the transaction exists.
    pub state: Option<IntegrationState>,
    /// Engine task ID as a decimal string (freeze §2.2), once
    /// associated.
    pub task_ref: Option<String>,
    /// The original lease deadline, for `Prepared` transactions.
    pub expires_at_ms: Option<i64>,
    pub detail: Option<String>,
}

impl IntegrationReply {
    fn of_record(status: IntegrationStatus, rec: &IntegrationRecord) -> IntegrationReply {
        IntegrationReply {
            status,
            tx: rec.tx.clone(),
            state: Some(rec.state),
            task_ref: rec.engine_task_id.map(|id| id.to_string()),
            expires_at_ms: rec.expires_at_ms,
            detail: None,
        }
    }

    fn bare(status: IntegrationStatus, tx: &str) -> IntegrationReply {
        IntegrationReply {
            status,
            tx: tx.to_string(),
            state: None,
            task_ref: None,
            expires_at_ms: None,
            detail: None,
        }
    }

    fn with_detail(mut self, detail: impl Into<String>) -> IntegrationReply {
        self.detail = Some(detail.into());
        self
    }
}

/// Durable storage for integration records. Implementations must make
/// `persist` durable (write + fsync + atomic replace) before returning:
/// the coordinator ACKs `prepare` and reports a successful `commit`
/// only after the corresponding persist has landed (freeze §3/§5).
pub trait IntegrationStore: Send {
    fn load(&mut self) -> Result<Vec<IntegrationRecord>>;
    fn persist(&mut self, records: &[IntegrationRecord]) -> Result<()>;
}

/// In-memory store for tests and transport prototyping. Not durable;
/// never used by the production coordinator.
#[derive(Debug)]
pub struct MemoryStore {
    records: Vec<IntegrationRecord>,
}

impl MemoryStore {
    pub fn new() -> Self {
        MemoryStore {
            records: Vec::new(),
        }
    }

    pub fn with_records(records: Vec<IntegrationRecord>) -> Self {
        MemoryStore { records }
    }
}

impl Default for MemoryStore {
    fn default() -> Self {
        Self::new()
    }
}

impl IntegrationStore for MemoryStore {
    fn load(&mut self) -> Result<Vec<IntegrationRecord>> {
        Ok(self.records.clone())
    }

    fn persist(&mut self, records: &[IntegrationRecord]) -> Result<()> {
        self.records = records.to_vec();
        Ok(())
    }
}

/// The production store: one JSON document holding every record,
/// replaced atomically on each transition (write the temp file, fsync
/// it, rename over the live file — the PR 2 finalize-journal
/// discipline). Records are few and small; a full rewrite per
/// transition is the honest cost of never journaling a partial state.
#[derive(Debug)]
pub struct FileStore {
    path: PathBuf,
}

impl FileStore {
    pub fn new(path: PathBuf) -> Self {
        FileStore { path }
    }

    /// `<data root>/integration/records.json`.
    pub fn journal_path(paths: &crate::Paths) -> PathBuf {
        data_dir(paths).join("records.json")
    }
}

impl IntegrationStore for FileStore {
    fn load(&mut self) -> Result<Vec<IntegrationRecord>> {
        match std::fs::read(&self.path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| {
                Error::Other(format!(
                    "integration: journal {} is unreadable: {e}",
                    self.path.display()
                ))
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(Error::io(self.path.clone(), e)),
        }
    }

    fn persist(&mut self, records: &[IntegrationRecord]) -> Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::io(dir.to_path_buf(), e))?;
        }
        let bytes = serde_json::to_vec(records)
            .map_err(|e| Error::Other(format!("integration: journal encode failed: {e}")))?;
        let mut tmp_os = self.path.clone().into_os_string();
        tmp_os.push(".tmp");
        let tmp = PathBuf::from(tmp_os);
        {
            use std::io::Write;
            let mut f = std::fs::File::create(&tmp).map_err(|e| Error::io(tmp.clone(), e))?;
            f.write_all(&bytes).map_err(|e| Error::io(tmp.clone(), e))?;
            f.sync_all().map_err(|e| Error::io(tmp.clone(), e))?;
        }
        std::fs::rename(&tmp, &self.path).map_err(|e| Error::io(self.path.clone(), e))?;
        // Best-effort directory fsync so the rename itself is durable.
        // Windows has no directory handle fsync; the file fsync above
        // plus the atomic rename is the platform contract there.
        #[cfg(unix)]
        if let Some(dir) = self.path.parent() {
            if let Ok(d) = std::fs::File::open(dir) {
                let _ = d.sync_all();
            }
        }
        Ok(())
    }
}

/// Time source, injected so expiry is testable without sleeping.
pub trait IntegrationClock: Send + Sync {
    fn now_ms(&self) -> i64;
}

/// Wall clock.
#[derive(Debug)]
pub struct SystemClock;

impl IntegrationClock for SystemClock {
    fn now_ms(&self) -> i64 {
        util::now_millis()
    }
}

/// The coordinator's one engine boundary. The commit protocol depends
/// on `find_integration_task` being truthful after a crash: it reads the
/// durable `integration_tx` marker, not an in-memory cache.
pub trait EnginePort: Send + Sync {
    /// Create the engine task for a committed integration, with the
    /// transaction marker written in the same durable store write
    /// that creates the task. A bound decision replaces the intent's
    /// destination and filename and sets whether the task starts paused.
    fn add_integration_task(
        &self,
        intent: &IntegrationIntent,
        tx: &str,
        decision: Option<&UserDecision>,
    ) -> Result<u64>;
    /// The task already carrying this transaction's marker, if any.
    fn find_integration_task(&self, tx: &str) -> Result<Option<u64>>;
    /// As [`EnginePort::add_integration_task`], with the captured browser
    /// context (0.7.0). The default drops the context, so test engines
    /// and older adapters keep working.
    fn add_integration_task_with_context(
        &self,
        intent: &IntegrationIntent,
        tx: &str,
        decision: Option<&UserDecision>,
        context: Option<&crate::request_context::RequestContext>,
    ) -> Result<u64> {
        let _ = context;
        self.add_integration_task(intent, tx, decision)
    }
}

/// [`EnginePort`] over the real [`Engine`].
pub struct EngineAdapter {
    engine: Arc<Engine>,
}

impl std::fmt::Debug for EngineAdapter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EngineAdapter").finish_non_exhaustive()
    }
}

impl EngineAdapter {
    pub fn new(engine: Arc<Engine>) -> Self {
        EngineAdapter { engine }
    }
}

impl EnginePort for EngineAdapter {
    fn add_integration_task(
        &self,
        intent: &IntegrationIntent,
        tx: &str,
        decision: Option<&UserDecision>,
    ) -> Result<u64> {
        let mut request = AddRequest::new(intent.url.clone());
        if let Some(decision) = decision {
            request = request
                .dest_dir(decision.dest_dir.clone())
                .filename(decision.filename.clone())
                .start_paused(decision.start_paused);
        } else {
            if let Some(name) = &intent.filename_hint {
                request = request.filename(name.clone());
            }
            if let Some(dir) = &intent.dest_dir {
                request = request.dest_dir(dir.clone());
            }
        }
        if let Some(referrer) = &intent.referrer {
            request = request.referer(referrer.clone());
        }
        if intent.is_media() {
            let choice = decision.and_then(|decision| decision.media.clone());
            request.media = Some(choice.unwrap_or_default());
        }
        request.original_url = intent.original_url.clone();
        request = request.integration_tx(tx.to_string());
        self.engine.add(request)
    }

    fn find_integration_task(&self, tx: &str) -> Result<Option<u64>> {
        self.engine.task_by_integration(tx)
    }

    fn add_integration_task_with_context(
        &self,
        intent: &IntegrationIntent,
        tx: &str,
        decision: Option<&UserDecision>,
        context: Option<&crate::request_context::RequestContext>,
    ) -> Result<u64> {
        let Some(context) = context else {
            return self.add_integration_task(intent, tx, decision);
        };
        let mut request = AddRequest::new(intent.url.clone());
        if let Some(decision) = decision {
            request = request
                .dest_dir(decision.dest_dir.clone())
                .filename(decision.filename.clone())
                .start_paused(decision.start_paused);
        } else {
            if let Some(name) = &intent.filename_hint {
                request = request.filename(name.clone());
            }
            if let Some(dir) = &intent.dest_dir {
                request = request.dest_dir(dir.clone());
            }
        }
        if let Some(referrer) = &intent.referrer {
            request = request.referer(referrer.clone());
        }
        if intent.is_media() {
            let choice = decision.and_then(|decision| decision.media.clone());
            request.media = Some(choice.unwrap_or_default());
        }
        request.original_url = intent.original_url.clone();
        request = request
            .integration_tx(tx.to_string())
            .context(context.clone());
        self.engine.add(request)
    }
}

/// Coordinator configuration. `lease` is required at this layer: the
/// freeze (§5) reserved its production value to the owner, who set it
/// to 60 s on 2026-11-09 - that default lives in `Settings`, and this
/// struct still takes the value explicitly. Deadlines are never
/// renewed implicitly.
#[derive(Debug)]
pub struct CoordinatorConfig {
    pub lease: Duration,
    /// Authenticated caller identities the transport may present
    /// (design integration §3). Anything else is refused before any
    /// record is read or written.
    pub allowed_callers: Vec<String>,
    /// When set, committing a `Prepared` record without a user decision
    /// is a conflict and mutates nothing. Off keeps the pre-0.3.0 commit
    /// path so a non-GUI caller still works.
    pub require_decision: bool,
}

impl std::fmt::Debug for Coordinator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Coordinator").finish_non_exhaustive()
    }
}

struct Inner {
    records: Vec<IntegrationRecord>,
    store: Box<dyn IntegrationStore>,
    /// Authenticated caller identities the transport may present
    /// (design integration section 3). Lives under this mutex so a
    /// running-session register/unregister can replace the list
    /// while the pipe is serving: pairing and check_caller read it
    /// from here, never from a stale snapshot.
    allowed_callers: Vec<String>,
    /// `(caller, tx)` keys that moved `Prepared` → `Expired` during
    /// this process. Seeded by the open-time reconciliation and
    /// extended by every later expiry. Records already expired in the
    /// journal at load are not inserted.
    expiry_notices: HashSet<(String, String)>,
    /// The extension version each paired caller last reported on the
    /// wire (`ext_version`). Session-only: a restart forgets it, so an
    /// extension that never reports reads as older than the reporting
    /// build once its journal row shows a past connection.
    ext_versions: HashMap<String, String>,
    /// Wire v2 offers (`take` answered, `release` not yet seen), keyed
    /// by `(caller, tx)`. Memory only, by design: an offer that is lost
    /// on restart or expires is dropped silently because the browser
    /// still owns its download (verdict before ownership, D4.2).
    offers: HashMap<(String, String), OfferedRecord>,
    /// The live capture rule set (D5). Seeded by the GUI from Settings;
    /// defaults until then.
    capture_rules: crate::capture_rules::CaptureRules,
    /// Persists a rule set changed by the coordinator itself (legacy
    /// exclusion migration, D5.4). Set by the GUI.
    rules_sink: Option<RulesSink>,
    /// Reads the current rule set from its owner (the GUI passes the
    /// engine's Settings), so a Settings save needs no push. When unset,
    /// `capture_rules` above is authoritative.
    rules_source: Option<RulesSource>,
    /// Reads the current appearance snapshot from its owner (the GUI passes
    /// the engine's Settings), so a Settings save needs no push.
    appearance_source: Option<AppearanceSource>,
    /// Gecko extension origins (`moz-extension://<uuid>`, per profile),
    /// learned from a v2 `hello` (D2.3). Chromium origins derive from
    /// the caller id and need no entry.
    gecko_origins: HashMap<String, String>,
    /// The loopback WebSocket endpoint handed out in v2 `hello` (D2.3):
    /// `(port, token)`. `None` while the endpoint is not serving.
    ws_bootstrap: Option<(u16, String)>,
    /// Captured browser contexts keyed by `(caller, tx)` (D4.5). Memory
    /// only: secrets never reach the journal; a restart loses them and
    /// the task commits without context (A28).
    contexts: HashMap<(String, String), crate::request_context::RequestContext>,
    /// Presentation requests made by `sent.html` through wire v2 `show`.
    /// Memory only and drained by the GUI tick; they carry no URL or
    /// request context, only the transaction key the caller already owns.
    show_requests: Vec<(String, String)>,
    /// Links chosen on a page, waiting for the GUI to show them. Memory
    /// only: nothing is a task before the person adds it.
    page_links: Vec<PageLink>,
}

/// One link chosen in the extension's list of a page's links.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct PageLink {
    pub url: String,
    /// What the browser would send as `Referer` for it.
    #[serde(default)]
    pub referrer: Option<String>,
}

/// The most links one `links` request brings.
pub const MAX_PAGE_LINKS: usize = 1000;

/// One live wire v2 offer. Never written to the journal, so a journal
/// read by an older build never meets an unknown state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfferedRecord {
    pub caller: String,
    pub tx: String,
    pub intent: IntegrationIntent,
    pub fingerprint: String,
    pub created_at_ms: i64,
    pub expires_at_ms: i64,
}

/// Persistence hook for coordinator-made capture rule changes.
pub type RulesSink = Box<dyn Fn(&crate::capture_rules::CaptureRules) + Send>;
/// Reader of the authoritative capture rule set.
pub type RulesSource = Box<dyn Fn() -> crate::capture_rules::CaptureRules + Send>;
/// Reader of the authoritative appearance snapshot.
pub type AppearanceSource = Box<dyn Fn() -> serde_json::Value + Send>;

/// Default offer lease (D4.2): how long a `take` waits for `release`.
pub const DEFAULT_OFFER_LEASE: Duration = Duration::from_secs(10);

/// Journal outcome written when a prepared record is handed back.
const RETURNED_OUTCOME: &str = "returned to the browser";

/// The single coordinator for one user/data-directory instance
/// (freeze §2.4). All operations serialize on one lock: commit vs
/// abort vs expiry has exactly one durable winner, returned to all
/// retries (freeze §3).
pub struct Coordinator {
    inner: Mutex<Inner>,
    engine: Arc<dyn EnginePort>,
    clock: Arc<dyn IntegrationClock>,
    lease_ms: i64,
    offer_lease_ms: i64,
    require_decision: bool,
}

impl Coordinator {
    /// Load the journal and reconcile any committed-but-unassociated
    /// records left by a crash (freeze §5) before serving.
    pub fn open(
        mut store: Box<dyn IntegrationStore>,
        engine: Arc<dyn EnginePort>,
        clock: Arc<dyn IntegrationClock>,
        config: CoordinatorConfig,
    ) -> Result<Coordinator> {
        let records = store.load()?;
        let coordinator = Coordinator {
            inner: Mutex::new(Inner {
                records,
                store,
                allowed_callers: config.allowed_callers,
                expiry_notices: HashSet::new(),
                ext_versions: HashMap::new(),
                offers: HashMap::new(),
                capture_rules: crate::capture_rules::CaptureRules::default(),
                rules_sink: None,
                rules_source: None,
                appearance_source: None,
                gecko_origins: HashMap::new(),
                ws_bootstrap: None,
                contexts: HashMap::new(),
                show_requests: Vec::new(),
                page_links: Vec::new(),
            }),
            engine,
            clock,
            lease_ms: i64::try_from(config.lease.as_millis()).unwrap_or(i64::MAX),
            offer_lease_ms: i64::try_from(DEFAULT_OFFER_LEASE.as_millis()).unwrap_or(i64::MAX),
            require_decision: config.require_decision,
        };
        coordinator.recover();
        // Expiry is reconciled here, not only on a later touch, so a
        // record that was still Prepared in the journal but is past
        // its deadline becomes a session notice before anyone asks.
        coordinator.reconcile_deadlines();
        Ok(coordinator)
    }

    fn check_caller(&self, caller: &str) -> Result<()> {
        let inner = self.inner.lock().expect("integration lock poisoned");
        if inner.allowed_callers.iter().any(|c| c == caller) {
            Ok(())
        } else {
            Err(Error::Other(format!(
                "integration: unapproved caller {caller:?}"
            )))
        }
    }

    fn check_tx(tx: &str) -> Result<()> {
        if tx.is_empty() || tx.len() > 128 || tx.chars().any(|c| c.is_control()) {
            return Err(Error::Other("integration: invalid transaction id".into()));
        }
        Ok(())
    }

    fn find(records: &[IntegrationRecord], caller: &str, tx: &str) -> Option<usize> {
        records
            .iter()
            .position(|r| r.caller == caller && r.tx == tx)
    }

    fn persist(inner: &mut Inner) -> Result<()> {
        inner.store.persist(&inner.records)
    }

    /// Materialize a `Prepared` record whose deadline has passed.
    /// Returns true when a transition was persisted. This is the only
    /// place a record becomes `Expired`, so the session notice set is
    /// updated here and nowhere else.
    fn reconcile_expiry(inner: &mut Inner, idx: usize, now: i64) -> Result<bool> {
        let due = inner.records[idx].state == IntegrationState::Prepared
            && inner.records[idx]
                .expires_at_ms
                .map(|expires| now >= expires)
                .unwrap_or(false);
        if !due {
            return Ok(false);
        }
        let notice = (
            inner.records[idx].caller.clone(),
            inner.records[idx].tx.clone(),
        );
        {
            let rec = &mut inner.records[idx];
            rec.state = IntegrationState::Expired;
            rec.transition_at_ms = now;
            rec.outcome = Some("lease expired before commit".to_string());
        }
        inner.contexts.remove(&notice);
        inner.expiry_notices.insert(notice);
        Self::persist(inner)?;
        Ok(true)
    }

    /// Walk every record and expire those past their deadline. Used at
    /// open, where a persist failure must not refuse to serve: the
    /// in-memory transition and its notice remain, and a later
    /// successful persist writes the journal.
    fn reconcile_deadlines(&self) {
        let now = self.clock.now_ms();
        let mut inner = self.inner.lock().expect("integration lock poisoned");
        let len = inner.records.len();
        for idx in 0..len {
            let _ = Self::reconcile_expiry(&mut inner, idx, now);
        }
    }

    /// Append a recorded Add failure to a recovery detail. The base
    /// sentence stays stable for callers that only match the prefix.
    fn detail_with_materialize_error(base: &str, rec: &IntegrationRecord) -> String {
        match rec.materialize_error.as_deref() {
            Some(err) if !err.is_empty() => format!("{base}: {err}"),
            _ => base.to_string(),
        }
    }

    /// Complete a durable commitment by establishing its one engine
    /// association. Marker first (a previous Add already landed),
    /// Add second (exactly once, only when no marker exists). A bound
    /// decision is applied on that Add. Returns true when the
    /// association is recorded. An Add failure is written onto the
    /// record as `materialize_error` and persisted; it is not an error
    /// of the commitment itself. Success clears that field.
    fn materialize(&self, inner: &mut Inner, idx: usize) -> bool {
        if inner.records[idx].engine_task_id.is_some() {
            inner.records[idx].association_pending = false;
            inner.records[idx].materialize_error = None;
            let _ = Self::persist(inner);
            return true;
        }
        let (tx, intent, decision) = {
            let rec = &inner.records[idx];
            (rec.tx.clone(), rec.intent.clone(), rec.decision.clone())
        };
        // Fail closed: a failed lookup keeps the association pending and never
        // reaches Add. Only a proven absence may materialize a new task.
        let found = match self.engine.find_integration_task(&tx) {
            Ok(found) => found,
            Err(error) => {
                let rec = &mut inner.records[idx];
                rec.materialize_error = Some(error.to_string());
                let _ = Self::persist(inner);
                return false;
            }
        };
        let added = match found {
            Some(id) => Some(Ok(id)),
            None => match intent {
                Some(intent) => {
                    let key = (inner.records[idx].caller.clone(), tx.clone());
                    let context = inner.contexts.get(&key).cloned();
                    Some(self.engine.add_integration_task_with_context(
                        &intent,
                        &tx,
                        decision.as_ref(),
                        context.as_ref(),
                    ))
                }
                None => None,
            },
        };
        match added {
            Some(Ok(id)) => {
                let key = (inner.records[idx].caller.clone(), tx.clone());
                inner.contexts.remove(&key);
                let rec = &mut inner.records[idx];
                rec.engine_task_id = Some(id);
                rec.association_pending = false;
                rec.materialize_error = None;
                // If this write fails the journal still says pending;
                // recovery re-finds the marker and rewrites it. The
                // association itself is already durable in the engine.
                let _ = Self::persist(inner);
                true
            }
            Some(Err(err)) => {
                let rec = &mut inner.records[idx];
                rec.materialize_error = Some(err.to_string());
                let _ = Self::persist(inner);
                false
            }
            None => false,
        }
    }

    /// Recovery pass: resolve every committed-but-unassociated record
    /// through the marker, or through exactly one Add when no marker
    /// exists. Runs at open; a record whose engine is unavailable
    /// stays pending and reports `recovery_required` on query.
    fn recover(&self) {
        let mut inner = self.inner.lock().expect("integration lock poisoned");
        for idx in 0..inner.records.len() {
            if inner.records[idx].state == IntegrationState::Committed
                && inner.records[idx].association_pending
            {
                self.materialize(&mut inner, idx);
            }
        }
    }

    /// Freeze §3 `prepare`: validate, fingerprint, durably record the
    /// intent, then ACK. A replay with identical intent returns the
    /// current state and the original deadline; a replay with a
    /// different intent conflicts without mutation, even after the
    /// transaction terminated.
    ///
    /// `browser_cancelled` is the extension's attestation that it
    /// already cancelled and erased the browser download. On creation
    /// it sets the disposition to `CancelledForIntegration`. On an
    /// identical-intent replay of a still-`Prepared` record whose
    /// disposition is still `Unresolved`, a true attestation upgrades
    /// that disposition and persists it. It does not renew the lease.
    pub fn prepare(
        &self,
        caller: &str,
        tx: &str,
        mut intent: IntegrationIntent,
        browser_cancelled: bool,
    ) -> Result<IntegrationReply> {
        self.check_caller(caller)?;
        Self::check_tx(tx)?;
        intent.validate_and_normalize()?;
        let fingerprint = intent.fingerprint();
        let now = self.clock.now_ms();
        let mut inner = self.inner.lock().expect("integration lock poisoned");
        if let Some(idx) = Self::find(&inner.records, caller, tx) {
            Self::reconcile_expiry(&mut inner, idx, now)?;
            let rec = &inner.records[idx];
            if rec.intent.is_none() {
                return Ok(
                    IntegrationReply::of_record(IntegrationStatus::Conflict, rec)
                        .with_detail("an abort tombstone already holds this key"),
                );
            }
            if rec.fingerprint.as_deref() != Some(fingerprint.as_str()) {
                return Ok(
                    IntegrationReply::of_record(IntegrationStatus::Conflict, rec)
                        .with_detail("same key, different intent"),
                );
            }
            // A late attestation can still be bound while the integration
            // is prepared and the disposition was never established.
            // Any other state keeps the disposition already recorded.
            if browser_cancelled
                && inner.records[idx].state == IntegrationState::Prepared
                && inner.records[idx].disposition == BrowserDisposition::Unresolved
            {
                inner.records[idx].disposition = BrowserDisposition::CancelledForIntegration;
                Self::persist(&mut inner)?;
            }
            let rec = &inner.records[idx];
            return Ok(IntegrationReply::of_record(
                IntegrationStatus::of(rec.state),
                rec,
            ));
        }
        if intent.method == "POST" {
            let key = (caller.to_string(), tx.to_string());
            let held = inner
                .contexts
                .get(&key)
                .and_then(|context| context.post.as_ref())
                .map(|post| post.sha256_hex());
            if held.as_deref() != intent.body_sha256.as_deref() {
                return Err(Error::Other(
                    "integration: POST without a held body is not-replayable".into(),
                ));
            }
        }
        let context_expected = inner
            .contexts
            .get(&(caller.to_string(), tx.to_string()))
            .is_some_and(|context| !context.is_empty());
        let expires_at_ms = now.saturating_add(self.lease_ms);
        let rec = IntegrationRecord {
            tx: tx.to_string(),
            caller: caller.to_string(),
            intent: Some(intent),
            fingerprint: Some(fingerprint),
            state: IntegrationState::Prepared,
            created_at_ms: now,
            expires_at_ms: Some(expires_at_ms),
            transition_at_ms: now,
            disposition: if browser_cancelled {
                BrowserDisposition::CancelledForIntegration
            } else {
                BrowserDisposition::Unresolved
            },
            engine_task_id: None,
            association_pending: false,
            outcome: None,
            decision: None,
            materialize_error: None,
            context_expected,
        };
        inner.records.push(rec);
        Self::persist(&mut inner)?;
        let rec = inner.records.last().expect("just pushed");
        Ok(IntegrationReply::of_record(
            IntegrationStatus::Prepared,
            rec,
        ))
    }

    /// Freeze §3 `commit`, amended in 0.3.0: the commitment is persisted
    /// (and fsynced by the store) before the engine is touched and
    /// before success is reported. A supplied [`UserDecision`] is
    /// validated and bound in that same write. Materialization then
    /// follows the marker protocol in the design integration §4, so a crash
    /// anywhere in this operation converges to exactly one associated
    /// task.
    ///
    /// Replay of a `Committed` record with an identical decision, or
    /// with no decision, returns the existing outcome. A supplied
    /// decision that differs from the bound one (including supplying
    /// one when none was bound) conflicts and mutates nothing.
    pub fn commit(
        &self,
        caller: &str,
        tx: &str,
        browser_cancelled: bool,
        decision: Option<UserDecision>,
    ) -> Result<IntegrationReply> {
        self.check_caller(caller)?;
        Self::check_tx(tx)?;
        let now = self.clock.now_ms();
        let mut inner = self.inner.lock().expect("integration lock poisoned");
        let idx = match Self::find(&inner.records, caller, tx) {
            Some(idx) => idx,
            None => return Ok(IntegrationReply::bare(IntegrationStatus::NotFound, tx)),
        };
        Self::reconcile_expiry(&mut inner, idx, now)?;
        match inner.records[idx].state {
            IntegrationState::Aborted => {
                let rec = &inner.records[idx];
                Ok(
                    IntegrationReply::of_record(IntegrationStatus::Conflict, rec)
                        .with_detail("commit against an aborted integration"),
                )
            }
            IntegrationState::Discarded => {
                let rec = &inner.records[idx];
                Ok(
                    IntegrationReply::of_record(IntegrationStatus::Conflict, rec)
                        .with_detail("commit against a discarded integration"),
                )
            }
            IntegrationState::Expired => {
                let rec = &inner.records[idx];
                Ok(
                    IntegrationReply::of_record(IntegrationStatus::RecoveryRequired, rec)
                        .with_detail(Self::detail_with_materialize_error(
                            "lease expired before commit; no automatic start",
                            rec,
                        )),
                )
            }
            IntegrationState::Committed => {
                if let Some(mut supplied) = decision {
                    let matches = supplied.validate_and_normalize().is_ok()
                        && inner.records[idx].decision.as_ref() == Some(&supplied);
                    if !matches {
                        let rec = &inner.records[idx];
                        return Ok(
                            IntegrationReply::of_record(IntegrationStatus::Conflict, rec)
                                .with_detail(
                                    "commit replay decision differs from the bound decision",
                                ),
                        );
                    }
                }
                if inner.records[idx].association_pending {
                    self.materialize(&mut inner, idx);
                }
                let rec = &inner.records[idx];
                if rec.association_pending {
                    Ok(
                        IntegrationReply::of_record(IntegrationStatus::RecoveryRequired, rec)
                            .with_detail(Self::detail_with_materialize_error(
                                "commitment durable; association pending",
                                rec,
                            )),
                    )
                } else {
                    Ok(IntegrationReply::of_record(
                        IntegrationStatus::Committed,
                        rec,
                    ))
                }
            }
            IntegrationState::Prepared => {
                // Dialog mode does not treat the commit flag as proof.
                // The disposition has to have been attested at prepare.
                if self.require_decision
                    && inner.records[idx].disposition != BrowserDisposition::CancelledForIntegration
                {
                    let rec = &inner.records[idx];
                    return Ok(
                        IntegrationReply::of_record(IntegrationStatus::Conflict, rec).with_detail(
                            "commit requires a prepare-time browser-cancelled attestation",
                        ),
                    );
                }
                if !browser_cancelled {
                    let rec = &inner.records[idx];
                    return Ok(
                        IntegrationReply::of_record(IntegrationStatus::Conflict, rec)
                            .with_detail("commit requires the browser-cancelled confirmation"),
                    );
                }
                let bound = match decision {
                    Some(mut decision) => {
                        if let Err(err) = decision.validate_and_normalize() {
                            let rec = &inner.records[idx];
                            return Ok(IntegrationReply::of_record(
                                IntegrationStatus::Conflict,
                                rec,
                            )
                            .with_detail(err.to_string()));
                        }
                        Some(decision)
                    }
                    None if self.require_decision => {
                        let rec = &inner.records[idx];
                        return Ok(
                            IntegrationReply::of_record(IntegrationStatus::Conflict, rec)
                                .with_detail("commit requires a user decision"),
                        );
                    }
                    None => None,
                };
                {
                    let rec = &mut inner.records[idx];
                    rec.state = IntegrationState::Committed;
                    rec.disposition = BrowserDisposition::CancelledForIntegration;
                    rec.decision = bound;
                    rec.association_pending = true;
                    rec.transition_at_ms = now;
                    rec.outcome = Some("commitment recorded".to_string());
                }
                // The durable commitment. If this write fails nothing
                // was promised and the engine has not been touched.
                Self::persist(&mut inner)?;
                self.materialize(&mut inner, idx);
                let rec = &inner.records[idx];
                if rec.association_pending {
                    Ok(
                        IntegrationReply::of_record(IntegrationStatus::RecoveryRequired, rec)
                            .with_detail(Self::detail_with_materialize_error(
                                "commitment durable; association pending",
                                rec,
                            )),
                    )
                } else {
                    Ok(IntegrationReply::of_record(
                        IntegrationStatus::Committed,
                        rec,
                    ))
                }
            }
        }
    }

    /// Freeze §3 `abort`: effective only before commitment, and only
    /// with the explicit browser-retains-download confirmation —
    /// anything weaker retains the recovery intent. Aborting an
    /// unknown key writes the tombstone that blocks a delayed
    /// `prepare` from resurrecting the transaction.
    pub fn abort(&self, caller: &str, tx: &str, browser_retains: bool) -> Result<IntegrationReply> {
        self.check_caller(caller)?;
        Self::check_tx(tx)?;
        let now = self.clock.now_ms();
        let mut inner = self.inner.lock().expect("integration lock poisoned");
        let idx = match Self::find(&inner.records, caller, tx) {
            Some(idx) => idx,
            None => {
                let rec = IntegrationRecord {
                    tx: tx.to_string(),
                    caller: caller.to_string(),
                    intent: None,
                    fingerprint: None,
                    state: IntegrationState::Aborted,
                    created_at_ms: now,
                    expires_at_ms: None,
                    transition_at_ms: now,
                    disposition: if browser_retains {
                        BrowserDisposition::Retained
                    } else {
                        BrowserDisposition::Unresolved
                    },
                    engine_task_id: None,
                    association_pending: false,
                    outcome: Some("aborted before prepare".to_string()),
                    decision: None,
                    materialize_error: None,
                    context_expected: false,
                };
                inner.contexts.remove(&(caller.to_string(), tx.to_string()));
                inner.records.push(rec);
                Self::persist(&mut inner)?;
                let rec = inner.records.last().expect("just pushed");
                return Ok(IntegrationReply::of_record(IntegrationStatus::Aborted, rec));
            }
        };
        Self::reconcile_expiry(&mut inner, idx, now)?;
        match inner.records[idx].state {
            IntegrationState::Committed => {
                let rec = &inner.records[idx];
                Ok(
                    IntegrationReply::of_record(IntegrationStatus::Committed, rec)
                        .with_detail("abort after commit has no effect on the task"),
                )
            }
            IntegrationState::Aborted => {
                let rec = &inner.records[idx];
                Ok(IntegrationReply::of_record(IntegrationStatus::Aborted, rec))
            }
            IntegrationState::Discarded => {
                let rec = &inner.records[idx];
                Ok(IntegrationReply::of_record(
                    IntegrationStatus::Discarded,
                    rec,
                ))
            }
            IntegrationState::Prepared | IntegrationState::Expired => {
                if !browser_retains {
                    let rec = &inner.records[idx];
                    return Ok(
                        IntegrationReply::of_record(IntegrationStatus::of(rec.state), rec)
                            .with_detail(
                                "recovery intent retained: abort requires the \
                         browser-retains-download confirmation",
                            ),
                    );
                }
                inner.contexts.remove(&(caller.to_string(), tx.to_string()));
                {
                    let rec = &mut inner.records[idx];
                    rec.state = IntegrationState::Aborted;
                    rec.disposition = BrowserDisposition::Retained;
                    rec.transition_at_ms = now;
                    rec.outcome = Some("browser retained the download".to_string());
                }
                Self::persist(&mut inner)?;
                let rec = &inner.records[idx];
                Ok(IntegrationReply::of_record(IntegrationStatus::Aborted, rec))
            }
        }
    }

    /// Dialog Cancel (0.3.0): drop a still-prepared integration. The
    /// transition is persisted with the same commitment write as
    /// `commit` before success is reported. Only `Prepared` (after
    /// expiry reconciliation) may discard. A replay of `Discarded`
    /// returns the recorded outcome. `Committed` conflicts with no
    /// mutation. `Aborted` and `Expired` answer that state.
    /// `abort` stays the browser-retains path and is not used here.
    pub fn discard(&self, caller: &str, tx: &str) -> Result<IntegrationReply> {
        self.check_caller(caller)?;
        Self::check_tx(tx)?;
        let now = self.clock.now_ms();
        let mut inner = self.inner.lock().expect("integration lock poisoned");
        let idx = match Self::find(&inner.records, caller, tx) {
            Some(idx) => idx,
            None => return Ok(IntegrationReply::bare(IntegrationStatus::NotFound, tx)),
        };
        Self::reconcile_expiry(&mut inner, idx, now)?;
        match inner.records[idx].state {
            IntegrationState::Prepared => {
                inner.contexts.remove(&(caller.to_string(), tx.to_string()));
                {
                    let rec = &mut inner.records[idx];
                    rec.state = IntegrationState::Discarded;
                    rec.transition_at_ms = now;
                    rec.outcome = Some("discarded before commit".to_string());
                }
                Self::persist(&mut inner)?;
                let rec = &inner.records[idx];
                Ok(IntegrationReply::of_record(
                    IntegrationStatus::Discarded,
                    rec,
                ))
            }
            IntegrationState::Discarded => {
                let rec = &inner.records[idx];
                Ok(IntegrationReply::of_record(
                    IntegrationStatus::Discarded,
                    rec,
                ))
            }
            IntegrationState::Committed => {
                let rec = &inner.records[idx];
                Ok(
                    IntegrationReply::of_record(IntegrationStatus::Conflict, rec)
                        .with_detail("discard against a committed integration"),
                )
            }
            IntegrationState::Aborted | IntegrationState::Expired => {
                let rec = &inner.records[idx];
                Ok(IntegrationReply::of_record(
                    IntegrationStatus::of(rec.state),
                    rec,
                ))
            }
        }
    }

    /// Freeze §3 `query`: read-only. Never creates, starts, or renews;
    /// expiry is materialized before the read so the answer is the
    /// authoritative current state, not a cached one.
    pub fn query(&self, caller: &str, tx: &str) -> Result<IntegrationReply> {
        self.check_caller(caller)?;
        Self::check_tx(tx)?;
        let now = self.clock.now_ms();
        let mut inner = self.inner.lock().expect("integration lock poisoned");
        let idx = match Self::find(&inner.records, caller, tx) {
            Some(idx) => idx,
            None => return Ok(IntegrationReply::bare(IntegrationStatus::NotFound, tx)),
        };
        Self::reconcile_expiry(&mut inner, idx, now)?;
        let rec = &inner.records[idx];
        if rec.association_pending {
            return Ok(
                IntegrationReply::of_record(IntegrationStatus::RecoveryRequired, rec).with_detail(
                    Self::detail_with_materialize_error(
                        "commitment durable; association pending",
                        rec,
                    ),
                ),
            );
        }
        let status = if rec.state == IntegrationState::Discarded
            && rec.outcome.as_deref() == Some(RETURNED_OUTCOME)
        {
            // `returned` is reply-only even though the durable tombstone is
            // Discarded. Outcome polling must distinguish it from Discard:
            // returned re-issues in the browser, Discard never does (A26/A27).
            IntegrationStatus::Returned
        } else {
            IntegrationStatus::of(rec.state)
        };
        Ok(IntegrationReply::of_record(status, rec))
    }

    /// Re-run materialization for a committed integration whose engine
    /// association has not landed. Answers like `query`: `Committed`
    /// with `task_ref` once the association is recorded, or
    /// `RecoveryRequired` carrying the recorded Add error while it is
    /// still pending. Any other state is reported as it stands. This
    /// does not renew a lease.
    pub fn retry_materialize(&self, caller: &str, tx: &str) -> Result<IntegrationReply> {
        self.check_caller(caller)?;
        Self::check_tx(tx)?;
        let now = self.clock.now_ms();
        let mut inner = self.inner.lock().expect("integration lock poisoned");
        let idx = match Self::find(&inner.records, caller, tx) {
            Some(idx) => idx,
            None => return Ok(IntegrationReply::bare(IntegrationStatus::NotFound, tx)),
        };
        Self::reconcile_expiry(&mut inner, idx, now)?;
        if inner.records[idx].state == IntegrationState::Committed
            && inner.records[idx].association_pending
        {
            self.materialize(&mut inner, idx);
        }
        let rec = &inner.records[idx];
        if rec.association_pending {
            return Ok(
                IntegrationReply::of_record(IntegrationStatus::RecoveryRequired, rec).with_detail(
                    Self::detail_with_materialize_error(
                        "commitment durable; association pending",
                        rec,
                    ),
                ),
            );
        }
        Ok(IntegrationReply::of_record(
            IntegrationStatus::of(rec.state),
            rec,
        ))
    }

    /// Live prepared integrations for `caller`, plus records that expired
    /// during this coordinator's lifetime (including the open-time
    /// pass). Records that were already expired in the journal at load
    /// are not notices. Read-only for the caller: deadlines are
    /// reconciled, never renewed. Order is preparation time, then
    /// caller, then transaction id.
    pub fn discovery(&self, caller: &str) -> Result<Vec<DiscoveryEntry>> {
        self.check_caller(caller)?;
        let now = self.clock.now_ms();
        let mut inner = self.inner.lock().expect("integration lock poisoned");
        let len = inner.records.len();
        for idx in 0..len {
            Self::reconcile_expiry(&mut inner, idx, now)?;
        }
        let mut entries = Vec::new();
        for rec in &inner.records {
            if rec.caller != caller {
                continue;
            }
            let noticed = inner
                .expiry_notices
                .contains(&(rec.caller.clone(), rec.tx.clone()));
            let expired_notice = noticed && rec.state == IntegrationState::Expired;
            if rec.state != IntegrationState::Prepared && !expired_notice {
                continue;
            }
            entries.push(DiscoveryEntry {
                caller: rec.caller.clone(),
                tx: rec.tx.clone(),
                intent: rec.intent.clone(),
                created_at_ms: rec.created_at_ms,
                expires_at_ms: rec.expires_at_ms,
                expired: expired_notice,
                context_expected: rec.context_expected,
            });
        }
        entries.sort_by(|a, b| {
            a.created_at_ms
                .cmp(&b.created_at_ms)
                .then(a.caller.cmp(&b.caller))
                .then(a.tx.cmp(&b.tx))
        });
        Ok(entries)
    }
}

/// Wire v2 offer lifecycle (0.7.0, D4.2): `offer` (verdict `take`) holds
/// an in-memory [`OfferedRecord`]; `release` turns it into the ordinary
/// `Prepared` journal record through [`Coordinator::prepare`], after
/// which the v1 lifecycle applies unchanged; `return` hands an offered
/// or prepared transaction back to the browser.
impl Coordinator {
    /// Replace the offer lease (default [`DEFAULT_OFFER_LEASE`]).
    pub fn with_offer_lease(mut self, lease: Duration) -> Coordinator {
        self.offer_lease_ms = i64::try_from(lease.as_millis()).unwrap_or(i64::MAX);
        self
    }

    /// Drop every offer whose lease has passed. Silent by design: no
    /// journal write, no expiry notice, no recovery entry (A14).
    fn sweep_offers(inner: &mut Inner, now: i64) {
        let expired: Vec<(String, String)> = inner
            .offers
            .iter()
            .filter(|(_, offer)| now >= offer.expires_at_ms)
            .map(|(key, _)| key.clone())
            .collect();
        for key in expired {
            inner.offers.remove(&key);
            inner.contexts.remove(&key);
        }
    }

    fn offer_reply(status: IntegrationStatus, offer: &OfferedRecord) -> IntegrationReply {
        IntegrationReply {
            status,
            tx: offer.tx.clone(),
            state: None,
            task_ref: None,
            expires_at_ms: Some(offer.expires_at_ms),
            detail: None,
        }
    }

    /// Record a `take` verdict for `tx`. The intent is validated and
    /// fingerprinted exactly as `prepare` does. An identical replay of a
    /// live offer returns the same deadline (never renewed); a different
    /// intent for a live offer, or any tx already in the journal,
    /// conflicts without mutation.
    pub fn offer(
        &self,
        caller: &str,
        tx: &str,
        intent: IntegrationIntent,
    ) -> Result<IntegrationReply> {
        self.offer_with_context(caller, tx, intent, None)
    }

    /// [`Coordinator::offer`] holding the captured browser context in
    /// memory for the transaction (D4.5).
    pub fn offer_with_context(
        &self,
        caller: &str,
        tx: &str,
        mut intent: IntegrationIntent,
        context: Option<crate::request_context::RequestContext>,
    ) -> Result<IntegrationReply> {
        self.check_caller(caller)?;
        Self::check_tx(tx)?;
        intent.validate_and_normalize()?;
        if intent.method == "POST" {
            let held = context
                .as_ref()
                .and_then(|context| context.post.as_ref())
                .map(|post| post.sha256_hex());
            if held.as_deref() != intent.body_sha256.as_deref() {
                return Err(Error::Other(
                    "integration: POST without a held body is not-replayable".into(),
                ));
            }
        }
        let fingerprint = intent.fingerprint();
        let now = self.clock.now_ms();
        let mut inner = self.inner.lock().expect("integration lock poisoned");
        Self::sweep_offers(&mut inner, now);
        if let Some(idx) = Self::find(&inner.records, caller, tx) {
            let rec = &inner.records[idx];
            return Ok(
                IntegrationReply::of_record(IntegrationStatus::Conflict, rec)
                    .with_detail("offer for a transaction that already exists"),
            );
        }
        let key = (caller.to_string(), tx.to_string());
        if let Some(existing) = inner.offers.get(&key) {
            if existing.fingerprint == fingerprint {
                return Ok(Self::offer_reply(IntegrationStatus::Offered, existing));
            }
            return Ok(Self::offer_reply(IntegrationStatus::Conflict, existing)
                .with_detail("same key, different intent"));
        }
        let offer = OfferedRecord {
            caller: caller.to_string(),
            tx: tx.to_string(),
            intent,
            fingerprint,
            created_at_ms: now,
            expires_at_ms: now.saturating_add(self.offer_lease_ms),
        };
        let reply = Self::offer_reply(IntegrationStatus::Offered, &offer);
        if let Some(context) = context.filter(|c| !c.is_empty()) {
            inner.contexts.insert(key.clone(), context);
        }
        inner.offers.insert(key, offer);
        Ok(reply)
    }

    /// The extension cancelled its browser copy after `take`: move the
    /// live offer into the journal as `Prepared` with the browser-cancelled
    /// attestation, starting the ordinary integration lease. Without the
    /// attestation nothing changes. With no live offer, an existing
    /// journal record answers as `query` would (idempotent replay);
    /// otherwise `expired` - the caller still holds the request context
    /// and must give the download back to the browser.
    pub fn release(
        &self,
        caller: &str,
        tx: &str,
        browser_cancelled: bool,
    ) -> Result<IntegrationReply> {
        self.check_caller(caller)?;
        Self::check_tx(tx)?;
        let now = self.clock.now_ms();
        let offer = {
            let mut inner = self.inner.lock().expect("integration lock poisoned");
            Self::sweep_offers(&mut inner, now);
            let key = (caller.to_string(), tx.to_string());
            match inner.offers.get(&key) {
                Some(offer) if !browser_cancelled => {
                    return Ok(Self::offer_reply(IntegrationStatus::Conflict, offer)
                        .with_detail("release requires the browser-cancelled confirmation"));
                }
                Some(_) => inner.offers.remove(&key).expect("present"),
                None => {
                    drop(inner);
                    let reply = self.query(caller, tx)?;
                    if reply.status == IntegrationStatus::NotFound {
                        return Ok(IntegrationReply::bare(IntegrationStatus::Expired, tx)
                            .with_detail("no live offer; the browser keeps the download"));
                    }
                    return Ok(reply);
                }
            }
        };
        self.prepare(caller, tx, offer.intent, true)
    }

    /// Hand a transaction back to the browser (`sent.html` "Download in
    /// browser instead", D4.2). A live offer is dropped; a `Prepared`
    /// record becomes a `Discarded` tombstone whose outcome records the
    /// return, so replays keep answering `returned`. A committed record
    /// conflicts without mutation; other terminal states answer as they
    /// stand.
    pub fn return_to_browser(&self, caller: &str, tx: &str) -> Result<IntegrationReply> {
        self.check_caller(caller)?;
        Self::check_tx(tx)?;
        let now = self.clock.now_ms();
        let mut inner = self.inner.lock().expect("integration lock poisoned");
        Self::sweep_offers(&mut inner, now);
        inner.contexts.remove(&(caller.to_string(), tx.to_string()));
        if let Some(offer) = inner.offers.remove(&(caller.to_string(), tx.to_string())) {
            let mut reply = Self::offer_reply(IntegrationStatus::Returned, &offer);
            reply.expires_at_ms = None;
            return Ok(reply);
        }
        let idx = match Self::find(&inner.records, caller, tx) {
            Some(idx) => idx,
            None => return Ok(IntegrationReply::bare(IntegrationStatus::NotFound, tx)),
        };
        Self::reconcile_expiry(&mut inner, idx, now)?;
        match inner.records[idx].state {
            IntegrationState::Prepared => {
                {
                    let rec = &mut inner.records[idx];
                    rec.state = IntegrationState::Discarded;
                    rec.transition_at_ms = now;
                    rec.outcome = Some(RETURNED_OUTCOME.to_string());
                }
                Self::persist(&mut inner)?;
                let rec = &inner.records[idx];
                Ok(IntegrationReply::of_record(
                    IntegrationStatus::Returned,
                    rec,
                ))
            }
            IntegrationState::Discarded
                if inner.records[idx].outcome.as_deref() == Some(RETURNED_OUTCOME) =>
            {
                let rec = &inner.records[idx];
                Ok(IntegrationReply::of_record(
                    IntegrationStatus::Returned,
                    rec,
                ))
            }
            IntegrationState::Committed => {
                let rec = &inner.records[idx];
                Ok(
                    IntegrationReply::of_record(IntegrationStatus::Conflict, rec)
                        .with_detail("return against a committed integration"),
                )
            }
            state => {
                let rec = &inner.records[idx];
                Ok(IntegrationReply::of_record(
                    IntegrationStatus::of(state),
                    rec,
                ))
            }
        }
    }

    /// Replace the live capture rule set (Settings save, startup).
    pub fn set_capture_rules(&self, rules: crate::capture_rules::CaptureRules) {
        let mut inner = self.inner.lock().expect("integration lock poisoned");
        inner.capture_rules = rules;
    }

    /// The live capture rule set.
    pub fn capture_rules(&self) -> crate::capture_rules::CaptureRules {
        let inner = self.inner.lock().expect("integration lock poisoned");
        Self::current_rules(&inner)
    }

    fn current_rules(inner: &Inner) -> crate::capture_rules::CaptureRules {
        match &inner.rules_source {
            Some(source) => source(),
            None => inner.capture_rules.clone(),
        }
    }

    /// Read rules from their owner on every use (the GUI: Settings).
    pub fn set_rules_source(&self, source: RulesSource) {
        let mut inner = self.inner.lock().expect("integration lock poisoned");
        inner.rules_source = Some(source);
    }

    /// Read appearance from its owner on every use (the GUI: Settings).
    pub fn set_appearance_source(&self, source: AppearanceSource) {
        let mut inner = self.inner.lock().expect("integration lock poisoned");
        inner.appearance_source = Some(source);
    }

    /// The current appearance snapshot, when an owner is installed.
    pub fn appearance(&self) -> Option<serde_json::Value> {
        let inner = self.inner.lock().expect("integration lock poisoned");
        inner.appearance_source.as_ref().map(|source| source())
    }

    /// Install the persistence hook for coordinator-made rule changes.
    pub fn set_rules_sink(&self, sink: RulesSink) {
        let mut inner = self.inner.lock().expect("integration lock poisoned");
        inner.rules_sink = Some(sink);
    }

    /// D5.4: merge an extension's legacy exclusions once (set union, only
    /// while the user never edited the rules in UDM). Persists through the
    /// sink when the set changed. Returns whether it changed.
    pub fn merge_legacy_exclusions(&self, caller: &str, legacy: &[String]) -> bool {
        if !self.caller_allowed(caller) {
            return false;
        }
        let mut inner = self.inner.lock().expect("integration lock poisoned");
        let mut rules = Self::current_rules(&inner);
        let changed = crate::capture_rules::merge_legacy_exclusions(&mut rules, legacy);
        if changed {
            if let Some(sink) = &inner.rules_sink {
                sink(&rules);
            }
            inner.capture_rules = rules;
        }
        changed
    }

    /// Ask the GUI to surface UDM for a transaction (`sent.html` Show in
    /// UDM). The answer is the authoritative query result; only a live or
    /// committed transaction queues a presentation request.
    pub fn request_show(&self, caller: &str, tx: &str) -> Result<IntegrationReply> {
        let reply = self.query(caller, tx)?;
        if matches!(
            reply.status,
            IntegrationStatus::Prepared
                | IntegrationStatus::Committed
                | IntegrationStatus::RecoveryRequired
        ) {
            let mut inner = self.inner.lock().expect("integration lock poisoned");
            let key = (caller.to_string(), tx.to_string());
            if !inner.show_requests.contains(&key) {
                inner.show_requests.push(key);
            }
        }
        Ok(reply)
    }

    /// Drain pending `show` presentation requests. The GUI owns presentation;
    /// the coordinator only carries the request across the wire boundary.
    pub fn take_show_requests(&self) -> Vec<(String, String)> {
        let mut inner = self.inner.lock().expect("integration lock poisoned");
        std::mem::take(&mut inner.show_requests)
    }

    /// Take the links chosen on a page. They wait for the GUI, which lists
    /// them for the person to add; `None` when a link is not a web address
    /// or there are none or too many. Links not yet shown are replaced.
    pub fn offer_page_links(&self, links: Vec<PageLink>) -> Option<usize> {
        let web = |text: &str| {
            text.len() <= 8192
                && !text.chars().any(char::is_control)
                && url::Url::parse(text).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
        };
        let fine = (1..=MAX_PAGE_LINKS).contains(&links.len())
            && links
                .iter()
                .all(|link| web(&link.url) && link.referrer.as_deref().is_none_or(web));
        if !fine {
            return None;
        }
        let count = links.len();
        let mut inner = self.inner.lock().expect("integration lock poisoned");
        inner.page_links = links;
        Some(count)
    }

    /// Drain the links of [`Coordinator::offer_page_links`].
    pub fn take_page_links(&self) -> Vec<PageLink> {
        let mut inner = self.inner.lock().expect("integration lock poisoned");
        std::mem::take(&mut inner.page_links)
    }

    /// Whether a captured browser context is held for `(caller, tx)`
    /// (v2 `query` `context_held`, D4.2).
    pub fn context_held(&self, caller: &str, tx: &str) -> bool {
        let inner = self.inner.lock().expect("integration lock poisoned");
        inner
            .contexts
            .contains_key(&(caller.to_string(), tx.to_string()))
    }

    /// Record the WebSocket endpoint `hello` hands to paired callers.
    pub fn set_ws_bootstrap(&self, port: u16, token: String) {
        let mut inner = self.inner.lock().expect("integration lock poisoned");
        inner.ws_bootstrap = Some((port, token));
    }

    /// The WebSocket endpoint, when serving.
    pub fn ws_bootstrap(&self) -> Option<(u16, String)> {
        let inner = self.inner.lock().expect("integration lock poisoned");
        inner.ws_bootstrap.clone()
    }

    /// Record a Gecko caller's per-profile extension origin (from its v2
    /// `hello`). Only Gecko (`gecko:`/`firefox:`) callers on the allow-list, and only a
    /// `moz-extension://` origin, are recorded.
    pub fn note_gecko_origin(&self, caller: &str, origin: &str) {
        let origin = origin.trim().trim_end_matches('/');
        let well_formed = origin
            .strip_prefix("moz-extension://")
            .map(|id| {
                !id.is_empty()
                    && id.len() <= 64
                    && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
            .unwrap_or(false);
        let gecko = caller.starts_with("gecko:") || caller.starts_with("firefox:");
        if !gecko || !well_formed || !self.caller_allowed(caller) {
            return;
        }
        let mut inner = self.inner.lock().expect("integration lock poisoned");
        inner
            .gecko_origins
            .insert(caller.to_string(), origin.to_string());
    }

    /// The allowed caller that owns a browser origin (WebSocket Origin
    /// check, D1), if any.
    pub fn caller_for_origin(&self, origin: &str) -> Option<String> {
        let origin = origin.trim().trim_end_matches('/');
        let inner = self.inner.lock().expect("integration lock poisoned");
        for caller in &inner.allowed_callers {
            if crate::capture_ws::chromium_origin(caller).as_deref() == Some(origin) {
                return Some(caller.clone());
            }
            if inner.gecko_origins.get(caller).map(String::as_str) == Some(origin) {
                return Some(caller.clone());
            }
        }
        None
    }

    /// The live offer for `(caller, tx)`, if any (read-only; sweeps
    /// expired offers first).
    pub fn live_offer(&self, caller: &str, tx: &str) -> Option<OfferedRecord> {
        let now = self.clock.now_ms();
        let mut inner = self.inner.lock().expect("integration lock poisoned");
        Self::sweep_offers(&mut inner, now);
        inner
            .offers
            .get(&(caller.to_string(), tx.to_string()))
            .cloned()
    }
}

/// One row of [`Coordinator::discovery`]. Not an engine task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoveryEntry {
    pub caller: String,
    pub tx: String,
    pub intent: Option<IntegrationIntent>,
    pub created_at_ms: i64,
    pub expires_at_ms: Option<i64>,
    pub expired: bool,
    /// Whether this prepared record had browser context when it was written.
    pub context_expected: bool,
}

impl Coordinator {
    /// Whether `caller` is on this coordinator's allow-list. The pipe
    /// transport checks this during the pairing handshake; a request
    /// payload never carries a caller (freeze section 6).
    pub fn caller_allowed(&self, caller: &str) -> bool {
        let inner = self.inner.lock().expect("integration lock poisoned");
        inner.allowed_callers.iter().any(|c| c == caller)
    }

    /// The one admitted-caller source of truth: durable callers.json
    /// entries plus boot-derived store callers for registered
    /// families, exactly the set pipe admission serves. GUI discovery
    /// iterates THIS list, never read_callers alone - a derived store
    /// caller prepares over the pipe, so discovery over only the
    /// durable list never surfaces its transaction (REGHEAL-DISCOVERY,
    /// 0.6.3 journey d795af).
    pub fn admitted_callers(&self) -> Vec<String> {
        let inner = self.inner.lock().expect("integration lock poisoned");
        inner.allowed_callers.clone()
    }

    /// Replace the allow-list on a live coordinator (browser
    /// integration item 1): after a register/unregister while the
    /// pipe is serving, the GUI hands the freshly derived admitted
    /// list here (durable callers.json plus derived store callers,
    /// derive_allowed_callers); pairing on the next connection
    /// refuses any caller no longer listed. A coordinator restart
    /// re-derives the same set from the durable file.
    pub fn set_allowed_callers(&self, callers: Vec<String>) {
        let mut inner = self.inner.lock().expect("integration lock poisoned");
        inner.allowed_callers = callers;
    }

    /// Record the extension version a paired caller reported on the wire.
    /// Presentation state only: no record, journal write, or task effect.
    pub fn note_ext_version(&self, caller: &str, version: &str) {
        tracing::debug!(caller, version, "integration: extension version reported");
        let mut inner = self.inner.lock().expect("integration lock poisoned");
        inner
            .ext_versions
            .insert(caller.to_string(), version.to_string());
    }

    /// The last version this caller reported this session, if any. An
    /// extension that paired but never reported (the shipped 0.5.1 build)
    /// has no entry.
    pub fn reported_ext_version(&self, caller: &str) -> Option<String> {
        let inner = self.inner.lock().expect("integration lock poisoned");
        inner.ext_versions.get(caller).cloned()
    }

    /// The transactions a user must be shown as needing recovery: the
    /// durable commitment exists but its engine association has not
    /// landed — exactly the set `query` answers `recovery_required`
    /// for (any record with `association_pending` set). Owner decision
    /// 2026-11-09: the GUI renders these as read-only rows in the task
    /// list. Presentation only; this never mutates a record, never
    /// starts a task, and never renews a deadline.
    pub fn recovery_entries(&self) -> Vec<RecoveryEntry> {
        let inner = self.inner.lock().expect("integration lock poisoned");
        inner
            .records
            .iter()
            .filter(|rec| rec.association_pending)
            .map(RecoveryEntry::of_record)
            .collect()
    }
}

/// One recovery-row presentation record (see
/// [`Coordinator::recovery_entries`]). A flattened, read-only view of a
/// integration record — deliberately NOT an engine task: it carries no
/// task state and no engine ID, because association has not landed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecoveryEntry {
    pub tx: String,
    pub caller: String,
    pub url: Option<String>,
    pub filename_hint: Option<String>,
    pub size_hint: Option<u64>,
    /// When the record last transitioned (the durable commitment time
    /// for a lost commit), epoch milliseconds.
    pub committed_at_ms: i64,
    pub outcome: Option<String>,
}

impl RecoveryEntry {
    fn of_record(rec: &IntegrationRecord) -> RecoveryEntry {
        RecoveryEntry {
            tx: rec.tx.clone(),
            caller: rec.caller.clone(),
            url: rec.intent.as_ref().map(|i| i.url.clone()),
            filename_hint: rec.intent.as_ref().and_then(|i| i.filename_hint.clone()),
            size_hint: rec.intent.as_ref().and_then(|i| i.size_hint),
            committed_at_ms: rec.transition_at_ms,
            outcome: rec.outcome.clone(),
        }
    }
}

/// Generate a fresh 256-bit pairing secret (hex, 64 chars). Entropy comes
/// from the OS-seeded `RandomState` keys (std draws them from the OS RNG),
/// stretched through SHA-256 with the current time and process id. The
/// coordinator side writes the secret into the pairing file at startup and
/// replaces it on every start; the host re-reads the file per connection,
/// so a coordinator restart heals without re-registration.
pub fn generate_pairing_secret() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut material = String::new();
    for _ in 0..4 {
        let state = RandomState::new();
        let mut h1 = state.build_hasher();
        h1.write_u64(util::now_millis() as u64);
        let a = h1.finish();
        let mut h2 = state.build_hasher();
        h2.write_u32(std::process::id());
        let b = h2.finish();
        material.push_str(&format!("{a:016x}{b:016x}"));
    }
    let digest = Sha256::digest(material.as_bytes());
    let mut out = String::with_capacity(64);
    for byte in digest.iter() {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// The live data directory name (rename U3). The legacy name stays
/// readable for one migration window (plan M1).
pub const DATA_DIR_NAME: &str = "integration";
pub const LEGACY_DATA_DIR_NAME: &str = "handoff";

/// Published Chromium store extension IDs entitled to launch the host
/// beside the registered (sideload/dev) id: the Chrome Web Store item
/// first, then the Edge Add-ons item.
pub const CHROMIUM_STORE_EXTENSION_IDS: &[&str] = &[
    "alcngbbggbcbjkbhlmampinlcioihcmm", // Chrome Web Store
    "icddgiofbkoggmmpbjobhhlgkklhdneh", // Edge Add-ons
];

/// The Chromium `allowed_origins` list for one registration: the
/// registered (sideload/dev) id first, then every store id, deduplicated,
/// each formatted `chrome-extension://<id>/`. Registering a store id
/// itself therefore yields no duplicate entry.
pub fn chromium_allowed_origins(ext_id: &str) -> Vec<String> {
    let mut origins = vec![format!("chrome-extension://{ext_id}/")];
    for store_id in CHROMIUM_STORE_EXTENSION_IDS {
        let origin = format!("chrome-extension://{store_id}/");
        if !origins.contains(&origin) {
            origins.push(origin);
        }
    }
    origins
}

/// Resolve the data directory: the renamed directory when it exists,
/// else the legacy directory when only it exists (the read fallback
/// for the run in which the rename could not happen), else the new
/// directory (fresh install). Never creates anything, so the fallback
/// can never bring a second live directory into being.
pub fn data_dir(paths: &crate::Paths) -> std::path::PathBuf {
    data_dir_for_root(&paths.root)
}

/// `data_dir` for callers holding a bare data root (the host's
/// launch classification).
pub fn data_dir_for_root(root: &std::path::Path) -> std::path::PathBuf {
    let renamed = root.join(DATA_DIR_NAME);
    if renamed.exists() {
        return renamed;
    }
    let legacy = root.join(LEGACY_DATA_DIR_NAME);
    if legacy.exists() {
        return legacy;
    }
    renamed
}

/// M1: on the first run of the renamed build, move the legacy data
/// directory to its new name in one same-volume rename (pairing.key
/// and the manifests move with it, byte-identical). A failed rename is
/// not fatal: `data_dir` keeps reading the legacy directory for that
/// run and the next start retries. Idempotent; a no-op once the new
/// directory exists.
pub fn migrate_data_dir(paths: &crate::Paths) {
    let renamed = paths.root.join(DATA_DIR_NAME);
    let legacy = paths.root.join(LEGACY_DATA_DIR_NAME);
    if !renamed.exists() && legacy.exists() {
        let _ = std::fs::rename(&legacy, &renamed);
    }
}

/// Read the registered caller list (`<data>/integration/callers.json`, written
/// by `UDM-host --register`) - the coordinator's allow-list source. A
/// missing or malformed file means no callers.
pub fn read_callers(paths: &crate::Paths) -> Vec<String> {
    let path = data_dir(paths).join("callers.json");
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Vec::new();
    };
    value
        .get("callers")
        .and_then(serde_json::Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Newest journal `created_at_ms` for any caller of one browser
/// (browser integration item 2, tier 3): the status light reads the
/// journal file directly, with no coordinator dependency and no
/// host-process probe. `None` means no journal row for the browser
/// (tier 2 when the registry key exists). A missing or malformed
/// journal is also `None`, never an error.
pub fn last_connection_ms(paths: &crate::Paths, browser: &str) -> Option<i64> {
    let mut store = FileStore::new(FileStore::journal_path(paths));
    let records = store.load().ok()?;
    let prefix = format!("{browser}:");
    records
        .iter()
        .filter(|r| r.caller.starts_with(&prefix))
        .map(|r| r.created_at_ms)
        .max()
}

/// The bundled Firefox extension version, derived from the manifest the
/// packaging ships at `<exe_dir>/extension/firefox/manifest.json` (the
/// Firefox manifest staged AS manifest.json). Single source: the shipped
/// manifest itself, never a second hardcoded copy. `None` when the bundle
/// is missing or unreadable (a dev tree without a staged extension).
pub fn bundled_extension_version(exe_dir: &std::path::Path) -> Option<String> {
    let manifest = exe_dir
        .join("extension")
        .join("firefox")
        .join("manifest.json");
    let text = std::fs::read_to_string(manifest).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    value
        .get("version")
        .and_then(serde_json::Value::as_str)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
}

/// The ready-to-install Firefox zip the packaging stages at the extension
/// root of the install tree (`extension/udm-extension-firefox-<version>.zip`,
/// the same file the about:debugging temporary-add-on route loads).
pub fn bundled_firefox_zip(exe_dir: &std::path::Path, version: &str) -> PathBuf {
    exe_dir
        .join("extension")
        .join(format!("udm-extension-firefox-{version}.zip"))
}

/// Repoint one browser host manifest at the sibling `UDM-host.exe`
/// (browser integration item 3, portable relocation repair): set the
/// manifest's `path` field to `exe_path` and write it back. The
/// caller then repoints the HKCU key value at the manifest path.
/// Fails when the manifest is missing or malformed, so the caller
/// leaves the key alone and marks the row registration-broken.
pub fn repoint_manifest(
    paths: &crate::Paths,
    browser: &str,
    exe_path: &std::path::Path,
) -> Result<std::path::PathBuf> {
    let manifest_path = data_dir(paths).join(format!("host-manifest-{browser}.json"));
    let text =
        std::fs::read_to_string(&manifest_path).map_err(|e| Error::io(manifest_path.clone(), e))?;
    let mut value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| Error::Other(format!("integration: manifest unreadable: {e}")))?;
    value["path"] = serde_json::Value::String(exe_path.to_string_lossy().to_string());
    let out = serde_json::to_string_pretty(&value)
        .map_err(|e| Error::Other(format!("integration: manifest encode failed: {e}")))?;
    std::fs::write(&manifest_path, out).map_err(|e| Error::io(manifest_path.clone(), e))?;
    Ok(manifest_path)
}

/// Write a fresh host manifest for one browser. Used when startup
/// repair cannot repoint the file at the current data root (missing,
/// unreadable, or the wrong shape) and the extension id is known.
/// Same JSON the host writes at `--register`: Chrome gates on
/// `allowed_origins`, every other browser on `allowed_extensions`.
/// Creates the integration directory.
pub fn write_host_manifest(
    paths: &crate::Paths,
    browser: &str,
    host_name: &str,
    exe_path: &std::path::Path,
    ext_id: &str,
) -> Result<std::path::PathBuf> {
    let manifest_path = data_dir(paths).join(format!("host-manifest-{browser}.json"));
    let mut value = serde_json::json!({
        "name": host_name,
        "description": "UDM browser integration host",
        "path": exe_path.to_string_lossy(),
        "type": "stdio",
    });
    if browser == "chrome" {
        value["allowed_origins"] = serde_json::json!(chromium_allowed_origins(ext_id));
    } else {
        value["allowed_extensions"] = serde_json::json!([ext_id]);
    }
    if let Some(dir) = manifest_path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| Error::io(dir.to_path_buf(), e))?;
    }
    let out = serde_json::to_string_pretty(&value)
        .map_err(|e| Error::Other(format!("integration: manifest encode failed: {e}")))?;
    std::fs::write(&manifest_path, out).map_err(|e| Error::io(manifest_path.clone(), e))?;
    Ok(manifest_path)
}

/// REGHEAL (0.6.3): canonicalize one recorded caller to its family
/// token (`chrome:` -> `chromium:`, `firefox:` -> `gecko:`); anything
/// else passes through unchanged. Mirrors the host write side.
pub fn canonical_caller(caller: &str) -> String {
    if let Some(id) = caller.strip_prefix("chrome:") {
        format!("chromium:{id}")
    } else if let Some(id) = caller.strip_prefix("firefox:") {
        format!("gecko:{id}")
    } else {
        caller.to_string()
    }
}

/// REGHEAL Fix 3 / amendment A1+A3: derive coordinator admission from
/// the recorded callers PLUS the published store ids of every family
/// with a recorded caller. Runtime derivation only: `callers.json`
/// stays byte-identical on disk (A3 pick at CP0). Returns
/// `(admitted, added)` where `added` names the derived store callers
/// not present in the recorded list (amendment A4 log line). A family
/// with no recorded caller admits nothing; an unrelated extension id
/// is never derived.
pub fn derive_allowed_callers(recorded: &[String]) -> (Vec<String>, Vec<String>) {
    let mut admitted: Vec<String> = Vec::new();
    for caller in recorded {
        let caller = canonical_caller(caller);
        if !admitted.contains(&caller) {
            admitted.push(caller);
        }
    }
    let mut added: Vec<String> = Vec::new();
    if admitted.iter().any(|c| c.starts_with("chromium:")) {
        for store_id in CHROMIUM_STORE_EXTENSION_IDS {
            let caller = format!("chromium:{store_id}");
            if !admitted.contains(&caller) {
                admitted.push(caller.clone());
                added.push(caller);
            }
        }
    }
    (admitted, added)
}

/// REGHEAL Fix 1: the one manifest path a registration scope points
/// its registry entries at. Machine scope: the install directory
/// (`<install>/integration/host-manifest-<family>.json`, written by
/// the elevated machine operation). User/portable scope: the per-user
/// data directory. One scope, one manifest path, derived from the
/// same scope discovery the registry write uses.
pub fn scope_manifest_path(
    machine_scope: bool,
    install_dir: &std::path::Path,
    paths: &crate::Paths,
    family: &str,
) -> PathBuf {
    if machine_scope {
        install_dir
            .join(DATA_DIR_NAME)
            .join(format!("host-manifest-{family}.json"))
    } else {
        data_dir(paths).join(format!("host-manifest-{family}.json"))
    }
}

/// The expected host manifest for one family: the JSON registration
/// writes, recomputed from the running install (REGHEAL Fix 2).
/// Chromium pins `allowed_origins` (registered id plus published
/// store ids); Gecko pins `allowed_extensions`.
pub fn expected_host_manifest(
    family: &str,
    host_name: &str,
    exe_path: &std::path::Path,
    ext_id: &str,
) -> serde_json::Value {
    let mut value = serde_json::json!({
        "name": host_name,
        "description": "UDM browser integration host",
        "path": exe_path.to_string_lossy(),
        "type": "stdio",
    });
    if family == "chromium" {
        value["allowed_origins"] = serde_json::json!(chromium_allowed_origins(ext_id));
    } else {
        value["allowed_extensions"] = serde_json::json!([ext_id]);
    }
    value
}

/// Outcome of one boot re-assert (REGHEAL Fix 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ManifestReassert {
    /// File already carried the expected manifest; not rewritten
    /// (mtime unchanged).
    Unchanged,
    /// File was missing, unreadable, or stale; rewritten.
    Rewritten,
}

/// REGHEAL Fix 2: compare the manifest at `path` (the registry-pointed
/// path for the active scope) with `expected`; rewrite it on any
/// mismatch so an upgrade self-heals existing registrations. The
/// caller logs one line when this returns `Rewritten`.
///
/// Admission is additive. A re-assert heals the `path` and refreshes the
/// registered/store origins, but it must never drop an origin the file
/// already admits: `expected` is built from the FIRST recorded Chromium
/// caller only, so a second admitted caller (a freshly loaded unpacked
/// extension whose id changes per build) would be erased on every app
/// start. UDM-host then refuses the very browser that triggered a cold
/// start ("launch identity not registered for this browser") and the
/// browser download - POST method and body included - never reaches the
/// coordinator. Widening the manifest grant alone never admits an
/// unrecorded caller to a transaction: the coordinator still enforces
/// `callers.json`.
pub fn reassert_manifest_at(
    path: &std::path::Path,
    expected: &serde_json::Value,
) -> Result<ManifestReassert> {
    let current: Option<serde_json::Value> = std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
    let merged = merge_admitted_origins(current.as_ref(), expected);
    if current.as_ref() == Some(&merged) {
        return Ok(ManifestReassert::Unchanged);
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| Error::io(dir.to_path_buf(), e))?;
    }
    let out = serde_json::to_string_pretty(&merged)
        .map_err(|e| Error::Other(format!("integration: manifest encode failed: {e}")))?;
    std::fs::write(path, out).map_err(|e| Error::io(path.to_path_buf(), e))?;
    Ok(ManifestReassert::Rewritten)
}

/// `expected` widened with every `allowed_origins` / `allowed_extensions`
/// entry the current manifest already carries. Entries are deduplicated
/// and the expected order is kept first, so a healthy file stays
/// byte-identical (`Unchanged`).
fn merge_admitted_origins(
    current: Option<&serde_json::Value>,
    expected: &serde_json::Value,
) -> serde_json::Value {
    let mut merged = expected.clone();
    let Some(current) = current else {
        return merged;
    };
    for key in ["allowed_origins", "allowed_extensions"] {
        let Some(expected_list) = expected.get(key).and_then(serde_json::Value::as_array) else {
            continue;
        };
        let Some(current_list) = current.get(key).and_then(serde_json::Value::as_array) else {
            continue;
        };
        let mut list = expected_list.clone();
        for origin in current_list {
            if !list.iter().any(|existing| existing == origin) {
                list.push(origin.clone());
            }
        }
        merged[key] = serde_json::Value::Array(list);
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_paths(tag: &str) -> (crate::Paths, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!(
            "udm-m1-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let paths = crate::Paths {
            root: root.clone(),
            db_file: root.join("udm.redb"),
            log_file: root.join("udm.log"),
            temp_dir: root.join("tmp"),
            default_download_dir: root.clone(),
            portable: true,
            exe_dir: None,
        };
        (paths, root)
    }

    fn chromium_manifest_with(registered: &str, extra: &[&str]) -> serde_json::Value {
        let mut value = expected_host_manifest(
            "chromium",
            "pw.cino.udm.integration.chrome",
            std::path::Path::new(r"C:\udm\UDM-host.exe"),
            registered,
        );
        let list = value["allowed_origins"].as_array_mut().expect("origins");
        for id in extra {
            list.push(serde_json::json!(format!("chrome-extension://{id}/")));
        }
        value
    }

    /// Capture rig leg c regression: the boot re-assert must not shrink the
    /// host manifest to the first recorded caller. A second admitted caller
    /// (a freshly loaded unpacked extension) survives, so UDM-host does not
    /// refuse the browser that triggered a cold start. RED on 9acdf6b
    /// (re-assert replaced the file and dropped the extra origin).
    #[test]
    fn boot_reassert_preserves_every_admitted_origin() {
        let (_paths, root) = temp_paths("reassert-union");
        let path = root.join("host-manifest-chromium.json");
        let registered = "pfhnimnalnikoinjpjnejeniidnlpica";
        let extra = "jimdbdhcokkfcpbbmgmcjogpagkgmnln";
        std::fs::create_dir_all(&root).unwrap();
        let existing = chromium_manifest_with(registered, &[extra]);
        std::fs::write(&path, serde_json::to_string_pretty(&existing).unwrap()).unwrap();

        // Boot re-assert recomputes from the first caller only.
        let expected = chromium_manifest_with(registered, &[]);
        let outcome = reassert_manifest_at(&path, &expected).unwrap();

        let after: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let origins: Vec<&str> = after["allowed_origins"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v.as_str())
            .collect();
        assert!(
            origins.contains(&format!("chrome-extension://{extra}/").as_str()),
            "boot re-assert dropped an admitted origin: {origins:?}"
        );
        assert!(origins.contains(&format!("chrome-extension://{registered}/").as_str()));
        assert_eq!(
            outcome,
            ManifestReassert::Unchanged,
            "a manifest that already admits the expected callers must not be rewritten"
        );
    }

    /// The additive rule must not weaken the heal it exists for: a wrong
    /// path or a stale list still rewrites, keeping the admitted origins.
    #[test]
    fn boot_reassert_still_heals_path_while_keeping_admission() {
        let (_paths, root) = temp_paths("reassert-heal");
        let path = root.join("host-manifest-chromium.json");
        let registered = "pfhnimnalnikoinjpjnejeniidnlpica";
        let extra = "jimdbdhcokkfcpbbmgmcjogpagkgmnln";
        std::fs::create_dir_all(&root).unwrap();
        let mut stale = chromium_manifest_with(registered, &[extra]);
        stale["path"] = serde_json::json!(r"C:\old\UDM-host.exe");
        std::fs::write(&path, serde_json::to_string_pretty(&stale).unwrap()).unwrap();

        let expected = chromium_manifest_with(registered, &[]);
        let outcome = reassert_manifest_at(&path, &expected).unwrap();

        let after: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(outcome, ManifestReassert::Rewritten);
        assert_eq!(after["path"], expected["path"], "the stale path is healed");
        let origins: Vec<&str> = after["allowed_origins"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v.as_str())
            .collect();
        assert!(
            origins.contains(&format!("chrome-extension://{extra}/").as_str()),
            "healing the path must not drop an admitted origin: {origins:?}"
        );
    }

    #[test]
    fn m1_migration_moves_legacy_dir_with_key_byte_identical() {
        // The U3 acceptance fixture: a legacy data dir holding a
        // pairing.key is renamed atomically on first run; the key
        // survives byte-identical and the legacy dir is gone.
        let (paths, root) = temp_paths("move");
        let legacy = root.join(LEGACY_DATA_DIR_NAME);
        std::fs::create_dir_all(&legacy).unwrap();
        let key_bytes = b"pairing-secret-bytes-0123456789";
        std::fs::write(legacy.join("pairing.key"), key_bytes).unwrap();
        std::fs::write(legacy.join("callers.json"), br#"{"callers": []}"#).unwrap();

        migrate_data_dir(&paths);

        let renamed = root.join(DATA_DIR_NAME);
        assert!(renamed.is_dir(), "the renamed directory must exist");
        assert!(!legacy.exists(), "the legacy directory must be gone");
        assert_eq!(
            std::fs::read(renamed.join("pairing.key")).unwrap(),
            key_bytes,
            "pairing.key must survive the rename byte-identical"
        );
        assert_eq!(data_dir(&paths), renamed);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn m1_fallback_reads_legacy_and_never_creates_a_second_dir() {
        // Rename impossible or not yet run: data_dir resolves to the
        // legacy directory for reads, and resolving alone must not
        // create the new directory (never two live dirs, never a new
        // key written into the legacy dir by the fallback itself).
        let (paths, root) = temp_paths("fallback");
        let legacy = root.join(LEGACY_DATA_DIR_NAME);
        std::fs::create_dir_all(&legacy).unwrap();
        assert_eq!(data_dir(&paths), legacy);
        assert!(!root.join(DATA_DIR_NAME).exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn m1_migration_is_a_noop_once_the_new_dir_exists() {
        let (paths, root) = temp_paths("noop");
        std::fs::create_dir_all(root.join(DATA_DIR_NAME)).unwrap();
        std::fs::create_dir_all(root.join(LEGACY_DATA_DIR_NAME)).unwrap();
        migrate_data_dir(&paths);
        assert_eq!(data_dir(&paths), root.join(DATA_DIR_NAME));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn m1_fresh_install_resolves_to_the_new_dir() {
        let (paths, root) = temp_paths("fresh");
        std::fs::create_dir_all(&root).unwrap();
        assert_eq!(data_dir(&paths), root.join(DATA_DIR_NAME));
        let _ = std::fs::remove_dir_all(&root);
    }

    // REGHEAL (0.6.3) acceptance tests. Amendment A1 admission cases,
    // Fix 4 manifest negative cases, A2 two-gate behavior in one test.

    const EDGE_STORE_CALLER: &str = "chromium:icddgiofbkoggmmpbjobhhlgkklhdneh";
    const CHROME_STORE_CALLER: &str = "chromium:alcngbbggbcbjkbhlmampinlcioihcmm";
    const SIDELOAD: &str = "chromium:sideloadid";
    const GECKO: &str = "gecko:udm-integration@cino.pw";

    #[test]
    fn regheal_a1_store_callers_admitted_from_recorded_family() {
        let recorded = vec![SIDELOAD.to_string(), GECKO.to_string()];
        let (admitted, added) = derive_allowed_callers(&recorded);
        assert!(admitted.iter().any(|c| c == EDGE_STORE_CALLER));
        assert!(admitted.iter().any(|c| c == CHROME_STORE_CALLER));
        assert!(admitted.iter().any(|c| c == SIDELOAD));
        assert_eq!(added, vec![CHROME_STORE_CALLER, EDGE_STORE_CALLER]);
    }

    #[test]
    fn regheal_a1_unrelated_chromium_id_refused() {
        let recorded = vec![SIDELOAD.to_string(), GECKO.to_string()];
        let (admitted, _) = derive_allowed_callers(&recorded);
        assert!(!admitted.iter().any(|c| c == "chromium:zzzzunrelatedzzzz"));
    }

    #[test]
    fn regheal_a1_gecko_only_admits_no_chromium_store_id() {
        let (admitted, added) = derive_allowed_callers(&[GECKO.to_string()]);
        assert_eq!(admitted, vec![GECKO]);
        assert!(added.is_empty());
    }

    #[test]
    fn regheal_a1_empty_recorded_admits_nothing() {
        let (admitted, added) = derive_allowed_callers(&[]);
        assert!(admitted.is_empty());
        assert!(added.is_empty());
    }

    fn regheal_expected(ext_id: &str) -> serde_json::Value {
        expected_host_manifest(
            "chromium",
            "pw.cino.udm.integration.chrome",
            std::path::Path::new(r"C:\Soft\UDM\UDM-host.exe"),
            ext_id,
        )
    }

    fn write_stale_manifest(path: &std::path::Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            path,
            serde_json::json!({
                "name": "pw.cino.udm.integration.chrome",
                "description": "UDM browser integration host",
                "path": r"C:\Soft\UDM\UDM-host.exe",
                "type": "stdio",
                "allowed_origins": ["chrome-extension://sideloadid/"]
            })
            .to_string(),
        )
        .unwrap();
    }

    #[test]
    fn regheal_fix4_stale_install_dir_manifest_rewritten_full_origins() {
        let (paths, root) = temp_paths("regheal-stale");
        let install = root.join("install");
        let manifest = scope_manifest_path(true, &install, &paths, "chromium");
        assert_eq!(
            manifest,
            install
                .join("integration")
                .join("host-manifest-chromium.json")
        );
        write_stale_manifest(&manifest);
        let outcome = reassert_manifest_at(&manifest, &regheal_expected("sideloadid")).unwrap();
        assert_eq!(outcome, ManifestReassert::Rewritten);
        let text = std::fs::read_to_string(&manifest).unwrap();
        assert!(text.contains("chrome-extension://icddgiofbkoggmmpbjobhhlgkklhdneh/"));
        assert!(text.contains("chrome-extension://alcngbbggbcbjkbhlmampinlcioihcmm/"));
        assert!(text.contains("chrome-extension://sideloadid/"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn regheal_fix4_registry_pointed_install_dir_is_the_corrected_file() {
        // Per-user manifest already correct, registry (machine scope)
        // pointing at the install dir: the install-dir file is the one
        // corrected, the per-user file is left alone.
        let (paths, root) = temp_paths("regheal-scope");
        let install = root.join("install");
        let pointed = scope_manifest_path(true, &install, &paths, "chromium");
        let per_user = scope_manifest_path(false, &install, &paths, "chromium");
        write_stale_manifest(&pointed);
        std::fs::create_dir_all(per_user.parent().unwrap()).unwrap();
        std::fs::write(
            &per_user,
            serde_json::to_string_pretty(&regheal_expected("sideloadid")).unwrap(),
        )
        .unwrap();
        let per_user_before = std::fs::read(&per_user).unwrap();
        let outcome = reassert_manifest_at(&pointed, &regheal_expected("sideloadid")).unwrap();
        assert_eq!(outcome, ManifestReassert::Rewritten);
        assert!(std::fs::read_to_string(&pointed)
            .unwrap()
            .contains("icddgiofbkoggmmpbjobhhlgkklhdneh"));
        assert_eq!(std::fs::read(&per_user).unwrap(), per_user_before);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn regheal_fix4_correct_manifest_not_rewritten_mtime_unchanged() {
        let (paths, root) = temp_paths("regheal-current");
        let install = root.join("install");
        let manifest = scope_manifest_path(true, &install, &paths, "chromium");
        std::fs::create_dir_all(manifest.parent().unwrap()).unwrap();
        std::fs::write(
            &manifest,
            serde_json::to_string_pretty(&regheal_expected("sideloadid")).unwrap(),
        )
        .unwrap();
        let mtime_before = std::fs::metadata(&manifest).unwrap().modified().unwrap();
        let outcome = reassert_manifest_at(&manifest, &regheal_expected("sideloadid")).unwrap();
        assert_eq!(outcome, ManifestReassert::Unchanged);
        assert_eq!(
            std::fs::metadata(&manifest).unwrap().modified().unwrap(),
            mtime_before
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    struct ReghealPort;
    impl EnginePort for ReghealPort {
        fn add_integration_task(
            &self,
            _intent: &IntegrationIntent,
            _marker: &str,
            _decision: Option<&UserDecision>,
        ) -> Result<u64> {
            Ok(1)
        }
        fn find_integration_task(&self, _tx: &str) -> Result<Option<u64>> {
            Ok(None)
        }
    }

    #[test]
    fn regheal_discovery_derived_store_caller_discovered_by_gui_path() {
        // GUI discovery path: iterate the caller source the GUI uses and
        // collect coordinator.discovery per caller. A derived-admitted
        // Edge store caller (not in callers.json) prepared a record;
        // the GUI path must return it. Unknown caller stays refused.
        let recorded = vec![SIDELOAD.to_string(), GECKO.to_string()];
        let (admitted, _) = derive_allowed_callers(&recorded);
        let coordinator = Coordinator::open(
            Box::new(MemoryStore::new()),
            std::sync::Arc::new(ReghealPort),
            std::sync::Arc::new(SystemClock),
            CoordinatorConfig {
                lease: std::time::Duration::from_secs(600),
                allowed_callers: admitted,
                require_decision: true,
            },
        )
        .unwrap();
        let intent = IntegrationIntent {
            url: "https://example.com/f.zip".to_string(),
            method: "GET".to_string(),
            filename_hint: Some("f.zip".to_string()),
            size_hint: None,
            browser_download_id: "1".to_string(),
            dest_dir: None,
            referrer: None,
            body_sha256: None,
            original_url: None,
            media: false,
        };
        coordinator
            .prepare(EDGE_STORE_CALLER, "tx-discovery", intent.clone(), false)
            .unwrap();
        coordinator
            .prepare(SIDELOAD, "tx-durable", intent.clone(), false)
            .unwrap();
        assert!(coordinator
            .prepare("chromium:zzzzunrelatedzzzz", "tx-unknown", intent, false)
            .is_err());
        let mut found = Vec::new();
        for caller in &coordinator.admitted_callers() {
            found.extend(coordinator.discovery(caller).unwrap());
        }
        let txs: Vec<&str> = found.iter().map(|e| e.tx.as_str()).collect();
        assert!(
            txs.contains(&"tx-durable"),
            "durable caller discovered: {txs:?}"
        );
        assert!(
            txs.contains(&"tx-discovery"),
            "derived store caller discovered by GUI path: {txs:?}"
        );
        assert!(!txs.contains(&"tx-unknown"));
    }

    #[test]
    fn regheal_a2_two_gate_boot_heals_manifest_and_admits_edge_store() {
        // Cino's exact field state: machine-scope registry pointing at
        // a stale install-dir manifest AND stale callers.json
        // (sideload + gecko only). After integration boot both legs
        // must hold in this one test (amendment A2).
        let (paths, root) = temp_paths("regheal-two-gate");
        let install = root.join("install");
        let pointed = scope_manifest_path(true, &install, &paths, "chromium");
        write_stale_manifest(&pointed);
        let callers_file = data_dir(&paths).join("callers.json");
        std::fs::create_dir_all(callers_file.parent().unwrap()).unwrap();
        let callers_bytes = br#"{"schema_version":2,"callers":["chromium:sideloadid","gecko:udm-integration@cino.pw"]}"#;
        std::fs::write(&callers_file, callers_bytes).unwrap();

        // Boot: manifest re-assert at the registry-pointed path.
        let recorded = read_callers(&paths);
        let outcome = reassert_manifest_at(&pointed, &regheal_expected("sideloadid")).unwrap();
        assert_eq!(outcome, ManifestReassert::Rewritten);
        // (a) registry-pointed manifest carries the full origin set.
        let text = std::fs::read_to_string(&pointed).unwrap();
        assert!(text.contains("chrome-extension://icddgiofbkoggmmpbjobhhlgkklhdneh/"));

        // Boot: runtime-derived admission (A3: file byte-identical).
        let (admitted, added) = derive_allowed_callers(&recorded);
        assert_eq!(added, vec![CHROME_STORE_CALLER, EDGE_STORE_CALLER]);
        assert_eq!(std::fs::read(&callers_file).unwrap(), callers_bytes);

        // (b) simulated pipe admission for the Edge store caller.
        let coordinator = Coordinator::open(
            Box::new(MemoryStore::new()),
            std::sync::Arc::new(ReghealPort),
            std::sync::Arc::new(SystemClock),
            CoordinatorConfig {
                lease: std::time::Duration::from_secs(600),
                allowed_callers: admitted,
                require_decision: true,
            },
        )
        .unwrap();
        let intent = IntegrationIntent {
            url: "https://example.com/f.zip".to_string(),
            method: "GET".to_string(),
            filename_hint: Some("f.zip".to_string()),
            size_hint: None,
            browser_download_id: "1".to_string(),
            dest_dir: None,
            referrer: None,
            body_sha256: None,
            original_url: None,
            media: false,
        };
        let reply = coordinator
            .prepare(EDGE_STORE_CALLER, "tx-regheal", intent.clone(), false)
            .expect("Edge store caller admitted after boot derivation");
        assert_eq!(reply.status, IntegrationStatus::Prepared);
        // Negative leg: an unrelated id is still refused.
        assert!(coordinator
            .prepare("chromium:zzzzunrelatedzzzz", "tx-regheal-2", intent, false)
            .is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
