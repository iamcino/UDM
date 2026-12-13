//! Browser-capture request context (0.7.0, Shen core units U2/U3).
//!
//! A captured download may need the browser's request context to replay:
//! the `Cookie` header, extra headers, the browser `User-Agent`, and for a
//! POST capture the request body. That context is credential material, so
//! the rules are strict:
//!
//! * U2: it is stored only sealed with Windows DPAPI
//!   (`CryptProtectData`, current-user scope, UI forbidden), one file per
//!   task under `<data>/capture/`. There is no plaintext fallback: on a
//!   platform without DPAPI, storing a context is an error, never a
//!   cleartext write. The file is deleted when the task completes and
//!   when the task is removed; a failed/canceled task keeps it so an
//!   explicit retry/resume can still replay.
//! * U3: a POST body replays at most [`MAX_POST_REPLAY_BYTES`] and exactly
//!   once. [`SingleShotPost::take`] consumes the body; a second take
//!   returns `None`, so no retry path can resend it automatically. A body
//!   over the cap is rejected at capture time, never truncated.
//!
//! `Debug` for [`CaptureContext`] is redacted by hand: cookie/header/body
//! values never reach logs or snapshots.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::net::stack::RequestSpec;
use crate::store::records::TaskState;

/// U3 cap: POST replay bodies larger than this are not captured.
pub const MAX_POST_REPLAY_BYTES: usize = 256 * 1024;

/// Headers the engine owns; a capture must not smuggle its own values for
/// them (range/resume correctness and hop-by-hop semantics depend on it).
const ENGINE_OWNED_HEADERS: &[&str] = &[
    "host",
    "content-length",
    "range",
    "if-range",
    "connection",
    "transfer-encoding",
    "accept-encoding",
];

/// The replayable request context of one captured download.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CaptureContext {
    /// `Cookie` header value from the browser, if any.
    pub cookie: Option<String>,
    /// Extra request headers (name, value), browser order preserved.
    pub headers: Vec<(String, String)>,
    /// Browser `User-Agent`, overriding the settings value for this task.
    pub user_agent: Option<String>,
    /// POST body to replay once. `None` means a plain GET capture.
    /// Serialised as hex so the sealed blob stays compact.
    #[serde(with = "hex_bytes_opt")]
    pub post_body: Option<Vec<u8>>,
    /// `Content-Type` of `post_body`, when the browser sent one.
    pub post_content_type: Option<String>,
}

impl std::fmt::Debug for CaptureContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Redacted: presence and sizes only, never values.
        f.debug_struct("CaptureContext")
            .field("cookie", &self.cookie.as_ref().map(|_| "<redacted>"))
            .field("headers", &self.headers.len())
            .field("user_agent", &self.user_agent.is_some())
            .field("post_body_bytes", &self.post_body.as_ref().map(Vec::len))
            .finish()
    }
}

impl CaptureContext {
    /// Reject anything that must never be stored or replayed. Called on
    /// capture, on load, and before applying to a request.
    pub fn validate(&self) -> Result<()> {
        if let Some(body) = &self.post_body {
            if body.len() > MAX_POST_REPLAY_BYTES {
                return Err(Error::Other(format!(
                    "captured POST body is {} bytes; replay cap is {MAX_POST_REPLAY_BYTES}",
                    body.len()
                )));
            }
        }
        if let Some(cookie) = &self.cookie {
            check_header_value("cookie", cookie)?;
        }
        if let Some(ua) = &self.user_agent {
            check_header_value("user-agent", ua)?;
        }
        if let Some(ct) = &self.post_content_type {
            check_header_value("content-type", ct)?;
        }
        for (name, value) in &self.headers {
            let lower = name.to_ascii_lowercase();
            if ENGINE_OWNED_HEADERS.contains(&lower.as_str()) {
                return Err(Error::Other(format!(
                    "captured header `{name}` is engine-owned and cannot be replayed"
                )));
            }
            if lower == "cookie" || lower == "user-agent" {
                return Err(Error::Other(format!(
                    "captured header `{name}` must use its dedicated field"
                )));
            }
            http::header::HeaderName::from_bytes(name.as_bytes())
                .map_err(|e| Error::Other(format!("bad captured header name `{name}`: {e}")))?;
            check_header_value(name, value)?;
        }
        Ok(())
    }

    /// True when there is nothing worth sealing.
    pub fn is_empty(&self) -> bool {
        self.cookie.is_none()
            && self.headers.is_empty()
            && self.user_agent.is_none()
            && self.post_body.is_none()
    }

    /// Apply cookie/headers/UA to a request spec. The POST body is NOT
    /// applied here: it goes through [`SingleShotPost`] so it can be sent
    /// exactly once, on the opening request only - never on segment/range
    /// requests and never on an automatic retry.
    pub fn apply_headers(&self, spec: &mut RequestSpec) {
        if let Some(cookie) = &self.cookie {
            spec.extra_headers
                .push(("cookie".to_string(), cookie.clone()));
        }
        for (name, value) in &self.headers {
            spec.extra_headers.push((name.clone(), value.clone()));
        }
        if let Some(ua) = &self.user_agent {
            spec.user_agent_override = Some(ua.clone());
        }
    }

    /// Take the POST replay plan, if this capture has a body.
    pub fn post_replay(&self) -> Option<SingleShotPost> {
        self.post_body.clone().map(|body| SingleShotPost {
            body: Some(body),
            content_type: self.post_content_type.clone(),
        })
    }
}

fn check_header_value(name: &str, value: &str) -> Result<()> {
    http::header::HeaderValue::from_str(value)
        .map(|_| ())
        .map_err(|e| Error::Other(format!("bad captured header value for `{name}`: {e}")))
}

/// U3: a POST body that can be taken exactly once. The first
/// [`SingleShotPost::take`] returns the body for the opening request;
/// every later take returns `None`. There is deliberately no reset: a
/// failed opening request is never auto-retried with the body, the task
/// fails and only an explicit user retry (a fresh capture load) may
/// replay it.
pub struct SingleShotPost {
    body: Option<Vec<u8>>,
    content_type: Option<String>,
}

impl std::fmt::Debug for SingleShotPost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Redacted like CaptureContext: the body is credential material
        // and must never reach logs or snapshots. Presence/size only.
        f.debug_struct("SingleShotPost")
            .field("body_bytes", &self.body.as_ref().map(Vec::len))
            .field("content_type", &self.content_type.is_some())
            .finish()
    }
}

impl SingleShotPost {
    pub fn take(&mut self) -> Option<(Vec<u8>, Option<String>)> {
        self.body
            .take()
            .map(|body| (body, self.content_type.clone()))
    }

    pub fn is_spent(&self) -> bool {
        self.body.is_none()
    }
}

/// Seals/unseals capture-context bytes at rest.
pub trait Sealer: Send + Sync {
    fn seal(&self, plain: &[u8]) -> Result<Vec<u8>>;
    fn unseal(&self, sealed: &[u8]) -> Result<Vec<u8>>;
}

/// Production sealer: Windows DPAPI, current-user scope. On other
/// platforms both directions fail closed - capture context is never
/// written in cleartext just because DPAPI is absent.
#[derive(Debug, Default)]
pub struct DpapiSealer;

#[cfg(windows)]
#[allow(unsafe_code)]
mod dpapi {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    use crate::error::{Error, Result};

    fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB {
            cbData: bytes.len() as u32,
            pbData: bytes.as_ptr() as *mut u8,
        }
    }

    fn take_blob(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        // SAFETY: `out` came from CryptProtectData/CryptUnprotectData;
        // pbData/cbData describe a LocalAlloc buffer we copy then free.
        unsafe {
            let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            LocalFree(out.pbData as _);
            bytes
        }
    }

    pub fn protect(plain: &[u8]) -> Result<Vec<u8>> {
        let input = blob(plain);
        let mut out = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: std::ptr::null_mut(),
        };
        // SAFETY: input borrows `plain` for the call; optional entropy,
        // reserved and prompt are null; UI is forbidden so no dialog can
        // appear from a background engine thread.
        let ok = unsafe {
            CryptProtectData(
                &input,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 {
            return Err(Error::Other(
                "DPAPI CryptProtectData failed; capture context not stored".into(),
            ));
        }
        Ok(take_blob(out))
    }

    pub fn unprotect(sealed: &[u8]) -> Result<Vec<u8>> {
        let input = blob(sealed);
        let mut out = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: std::ptr::null_mut(),
        };
        // SAFETY: same contract as `protect`.
        let ok = unsafe {
            CryptUnprotectData(
                &input,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 {
            return Err(Error::Other(
                "DPAPI CryptUnprotectData failed; capture context unreadable".into(),
            ));
        }
        Ok(take_blob(out))
    }
}

impl Sealer for DpapiSealer {
    fn seal(&self, plain: &[u8]) -> Result<Vec<u8>> {
        #[cfg(windows)]
        {
            dpapi::protect(plain)
        }
        #[cfg(not(windows))]
        {
            let _ = plain;
            Err(Error::Unsupported(
                "capture context storage requires Windows DPAPI".into(),
            ))
        }
    }

    fn unseal(&self, sealed: &[u8]) -> Result<Vec<u8>> {
        #[cfg(windows)]
        {
            dpapi::unprotect(sealed)
        }
        #[cfg(not(windows))]
        {
            let _ = sealed;
            Err(Error::Unsupported(
                "capture context storage requires Windows DPAPI".into(),
            ))
        }
    }
}

/// One sealed file per task: `<dir>/<task-id>.capture`.
#[derive(Debug)]
pub struct CaptureStore<S: Sealer = DpapiSealer> {
    dir: PathBuf,
    sealer: S,
}

impl CaptureStore<DpapiSealer> {
    pub fn new(data_root: &Path) -> Self {
        CaptureStore {
            dir: data_root.join("capture"),
            sealer: DpapiSealer,
        }
    }
}

impl<S: Sealer> CaptureStore<S> {
    pub fn with_sealer(dir: PathBuf, sealer: S) -> Self {
        CaptureStore { dir, sealer }
    }

    fn path(&self, task_id: u64) -> PathBuf {
        self.dir.join(format!("{task_id}.capture"))
    }

    /// Validate, seal and write the context for `task_id`. An empty
    /// context writes nothing (and clears any stale file).
    pub fn put(&self, task_id: u64, ctx: &CaptureContext) -> Result<()> {
        ctx.validate()?;
        if ctx.is_empty() {
            return self.delete(task_id);
        }
        let plain = serde_json::to_vec(ctx)
            .map_err(|e| Error::Other(format!("capture context serialise failed: {e}")))?;
        let sealed = self.sealer.seal(&plain)?;
        std::fs::create_dir_all(&self.dir).map_err(|e| Error::IoPath {
            path: self.dir.clone(),
            source: e,
        })?;
        let path = self.path(task_id);
        std::fs::write(&path, &sealed).map_err(|e| Error::IoPath { path, source: e })
    }

    /// Load and validate the context for `task_id`; `None` when absent.
    pub fn get(&self, task_id: u64) -> Result<Option<CaptureContext>> {
        let path = self.path(task_id);
        let sealed = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(Error::IoPath { path, source: e }),
        };
        let plain = self.sealer.unseal(&sealed)?;
        let ctx: CaptureContext = serde_json::from_slice(&plain)
            .map_err(|e| Error::Other(format!("capture context parse failed: {e}")))?;
        ctx.validate()?;
        Ok(Some(ctx))
    }

    /// Delete the sealed context. Absent is success: deletion is the
    /// desired end state on done/remove and must be idempotent.
    pub fn delete(&self, task_id: u64) -> Result<()> {
        let path = self.path(task_id);
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(Error::IoPath { path, source: e }),
        }
    }

    /// U2 lifecycle: completed deletes now; failed/canceled keep the
    /// context for an explicit retry/resume; removal always deletes
    /// (the engine calls [`CaptureStore::delete`] from its reap path).
    pub fn delete_on_state(&self, task_id: u64, state: TaskState) -> Result<()> {
        if state == TaskState::Completed {
            self.delete(task_id)
        } else {
            Ok(())
        }
    }
}

mod hex_bytes_opt {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(value: &Option<Vec<u8>>, s: S) -> Result<S::Ok, S::Error> {
        match value {
            Some(bytes) => s.serialize_some(&hex::encode(bytes)),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Vec<u8>>, D::Error> {
        let text = Option::<String>::deserialize(d)?;
        match text {
            Some(text) => hex::decode(&text)
                .map(Some)
                .map_err(serde::de::Error::custom),
            None => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Test-only sealer: reverses bytes with a marker so tests can prove
    /// the file on disk is not the plaintext JSON. Never production.
    #[derive(Debug)]
    struct ReverseSealer;

    impl Sealer for ReverseSealer {
        fn seal(&self, plain: &[u8]) -> Result<Vec<u8>> {
            let mut out = b"SEALED:".to_vec();
            out.extend(plain.iter().rev());
            Ok(out)
        }
        fn unseal(&self, sealed: &[u8]) -> Result<Vec<u8>> {
            let body = sealed
                .strip_prefix(b"SEALED:")
                .ok_or_else(|| Error::Other("bad test seal".into()))?;
            Ok(body.iter().rev().copied().collect())
        }
    }

    fn ctx() -> CaptureContext {
        CaptureContext {
            cookie: Some("session=abc123".into()),
            headers: vec![("referer".into(), "https://example.com/page".into())],
            user_agent: Some("Browser/1.0".into()),
            post_body: Some(b"a=1&b=2".to_vec()),
            post_content_type: Some("application/x-www-form-urlencoded".into()),
        }
    }

    fn store() -> (tempfile::TempDir, CaptureStore<ReverseSealer>) {
        let dir = tempfile::tempdir().unwrap();
        let store = CaptureStore::with_sealer(dir.path().join("capture"), ReverseSealer);
        (dir, store)
    }

    #[test]
    fn store_round_trip_and_no_plaintext_on_disk() {
        let (_dir, store) = store();
        store.put(7, &ctx()).unwrap();
        let raw = std::fs::read(store.path(7)).unwrap();
        assert!(
            !raw.windows(6).any(|w| w == b"abc123"),
            "cookie value must not sit in cleartext on disk"
        );
        assert_eq!(store.get(7).unwrap(), Some(ctx()));
        assert_eq!(store.get(8).unwrap(), None);
    }

    #[test]
    fn delete_on_completed_and_remove_but_not_failed() {
        let (_dir, store) = store();
        store.put(1, &ctx()).unwrap();
        store.delete_on_state(1, TaskState::Failed).unwrap();
        assert!(store.get(1).unwrap().is_some(), "failed keeps context");
        store.delete_on_state(1, TaskState::Canceled).unwrap();
        assert!(store.get(1).unwrap().is_some(), "canceled keeps context");
        store.delete_on_state(1, TaskState::Completed).unwrap();
        assert_eq!(store.get(1).unwrap(), None, "completed deletes");
        // Removal path: delete is idempotent.
        store.put(2, &ctx()).unwrap();
        store.delete(2).unwrap();
        store.delete(2).unwrap();
        assert_eq!(store.get(2).unwrap(), None);
    }

    #[test]
    fn empty_context_writes_nothing() {
        let (_dir, store) = store();
        store.put(3, &CaptureContext::default()).unwrap();
        assert!(!store.path(3).exists());
    }

    #[test]
    fn post_body_cap_is_exact_and_never_truncated() {
        let mut at_cap = ctx();
        at_cap.post_body = Some(vec![b'x'; MAX_POST_REPLAY_BYTES]);
        at_cap.validate().unwrap();
        let mut over = ctx();
        over.post_body = Some(vec![b'x'; MAX_POST_REPLAY_BYTES + 1]);
        assert!(over.validate().is_err());
        let (_dir, store) = store();
        assert!(store.put(4, &over).is_err());
        assert!(!store.path(4).exists(), "over-cap body stores nothing");
    }

    #[test]
    fn post_replay_is_single_shot_no_auto_retry() {
        let mut replay = ctx().post_replay().unwrap();
        let (body, ct) = replay.take().unwrap();
        assert_eq!(body, b"a=1&b=2");
        assert_eq!(ct.as_deref(), Some("application/x-www-form-urlencoded"));
        assert!(replay.is_spent());
        assert_eq!(replay.take(), None, "second take must not resend");
        assert_eq!(replay.take(), None);
    }

    #[test]
    fn engine_owned_and_dedicated_headers_rejected() {
        for name in ["range", "Host", "content-length", "cookie", "User-Agent"] {
            let mut bad = ctx();
            bad.headers = vec![(name.into(), "x".into())];
            assert!(bad.validate().is_err(), "{name} must be rejected");
        }
        let mut bad_value = ctx();
        bad_value.cookie = Some("a=b\r\nInjected: 1".into());
        assert!(bad_value.validate().is_err());
    }

    #[test]
    fn apply_headers_sets_cookie_headers_and_ua_override_not_body() {
        let mut spec = RequestSpec::get("https://example.com/f.bin");
        ctx().apply_headers(&mut spec);
        assert_eq!(spec.user_agent_override.as_deref(), Some("Browser/1.0"));
        assert!(spec
            .extra_headers
            .contains(&("cookie".into(), "session=abc123".into())));
        assert!(spec
            .extra_headers
            .contains(&("referer".into(), "https://example.com/page".into())));
        assert_eq!(spec.body, None, "body only via SingleShotPost");
    }

    #[test]
    fn debug_is_redacted() {
        let text = format!("{:?}", ctx());
        assert!(!text.contains("abc123"));
        assert!(!text.contains("a=1"));
        let replay = ctx().post_replay().unwrap();
        let text = format!("{replay:?}");
        assert!(
            !text.contains("a=1"),
            "SingleShotPost Debug leaks body: {text}"
        );
        assert!(text.contains("body_bytes"));
    }

    #[cfg(not(windows))]
    #[test]
    fn dpapi_sealer_fails_closed_off_windows() {
        assert!(DpapiSealer.seal(b"x").is_err());
        assert!(DpapiSealer.unseal(b"x").is_err());
    }
}
