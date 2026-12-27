//! The single wire parser for browser integration (0.7.0, design D3).
//!
//! Every transport - the named pipe today, the loopback WebSocket later -
//! does its own framing and pairing and then hands each request object
//! to [`dispatch`]. Nothing else interprets request fields, so the same
//! bytes produce the same reply on every transport (A12).
//!
//! Version routing (D4.1):
//!
//! * `v:1` - the frozen wire v1 contract, byte-for-byte as in 0.6.x
//!   (`hello`, `discovery`, `prepare`, `commit`, `abort`, `query`,
//!   `discard`, `retry_materialize`). An old extension against this
//!   build keeps today's behaviour (A1).
//! * `v:2` - every v1 op, plus `offer`, `release` and `return`. Replies
//!   carry `v:2` and echo the client-chosen integer `id`. Unknown fields
//!   are ignored (A13); an unknown `op` is `conflict/unknown op` as in v1.
//! * anything else - the v1 `conflict/unsupported wire version` reply.
//!
//! Verdict before ownership (D4.2): `offer` answers `take` or `leave`.
//! Only `take` creates state, and only in memory (an offered record);
//! `release` - sent after the extension cancelled its browser copy -
//! turns it into the ordinary prepared journal record. An offer whose
//! lease passes without `release` is dropped silently (A14).
//!
//! Redaction: this module never logs request contents (URL, cookies,
//! headers, body).

use serde::Deserialize;
use serde_json::{json, Value};

use crate::capture_rules::{decide, OfferView, Verdict};
use crate::integration::{
    Coordinator, IntegrationIntent, IntegrationReply, IntegrationStatus, PageLink, UserDecision,
};

/// Wire v1 (0.2.0 .. 0.6.x).
pub const WIRE_V1: u64 = 1;
/// Wire v2 (0.7.0): v1 ops plus the offer flow.
pub const WIRE_V2: u64 = 2;

/// Capabilities a v2 `hello` advertises. The extension uses `offer` only
/// when the server lists it; otherwise it runs the v1 flow (A2).
pub const V2_CAPS: &[&str] = &["offer", "release", "return", "show", "media", "links"];

/// Turn one wire request into one wire reply against the coordinator.
/// `caller` is the identity the transport established at pairing; a
/// request payload never carries it. Validation failures never mutate:
/// they answer `conflict` with a coarse detail.
pub fn dispatch(coordinator: &Coordinator, caller: &str, req: &Value) -> Value {
    match req.get("v").and_then(Value::as_u64) {
        Some(WIRE_V1) => dispatch_v1(coordinator, caller, req, WIRE_V1),
        Some(WIRE_V2) => dispatch_v2(coordinator, caller, req),
        _ => conflict_reply(req, WIRE_V1, "unsupported wire version"),
    }
}

fn op_of(req: &Value) -> &str {
    req.get("op").and_then(Value::as_str).unwrap_or("")
}

fn tx_of(req: &Value) -> String {
    req.get("tx")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn conflict_reply(req: &Value, v: u64, detail: &str) -> Value {
    json!({"v": v, "op": op_of(req), "tx": tx_of(req), "status": "conflict", "detail": detail})
}

fn status_value(status: IntegrationStatus) -> Value {
    serde_json::to_value(status).unwrap_or(Value::Null)
}

/// Render a coordinator reply in the wire shape shared by v1 and v2.
pub(crate) fn render_reply(v: u64, op: &str, reply: &IntegrationReply) -> Value {
    let mut out = json!({
        "v": v,
        "op": op,
        "tx": reply.tx,
        "status": status_value(reply.status),
    });
    if let Some(state) = &reply.state {
        out["state"] = serde_json::to_value(state).unwrap_or(Value::Null);
    }
    if let Some(task_ref) = &reply.task_ref {
        out["task_ref"] = json!(task_ref);
    }
    if let Some(expires_at) = reply.expires_at_ms {
        out["expires_at"] = json!(expires_at);
    }
    if let Some(detail) = &reply.detail {
        out["detail"] = json!(detail);
    }
    out
}

fn note_ext_version(coordinator: &Coordinator, caller: &str, req: &Value) {
    // The reporting extension stamps its manifest version on every request
    // (0.5.2+). Recording it is presentation state for the Settings browser
    // row; the shipped 0.5.1 extension sends no such field and stays silent.
    if let Some(version) = req.get("ext_version").and_then(Value::as_str) {
        if !version.is_empty() && version.len() <= 64 {
            coordinator.note_ext_version(caller, version);
        }
    }
}

/// The wire v1 operations. `v` is the version stamped on the reply, so
/// v2 reuses this unchanged for every op the two versions share.
fn dispatch_v1(coordinator: &Coordinator, caller: &str, req: &Value, v: u64) -> Value {
    let op = op_of(req);
    let tx = tx_of(req);
    let conflict = |detail: &str| conflict_reply(req, v, detail);
    note_ext_version(coordinator, caller, req);
    if op == "hello" {
        return json!({"v": v, "op": "hello", "status": "ok"});
    }
    let bool_field = |name: &str| -> bool {
        req.get("confirm")
            .and_then(|c| c.get(name))
            .and_then(Value::as_bool)
            .unwrap_or(false)
    };
    // Prepare's attestation is a top-level boolean, with the confirm
    // object accepted as the same default-false fallback commit uses.
    let attested = |name: &str| -> bool {
        if let Some(value) = req.get(name).and_then(Value::as_bool) {
            return value;
        }
        bool_field(name)
    };
    if op == "discovery" {
        return match coordinator.discovery(caller) {
            Ok(entries) => {
                let entries: Vec<Value> = entries
                    .into_iter()
                    .map(|entry| {
                        json!({
                            "caller": entry.caller,
                            "tx": entry.tx,
                            "intent": entry.intent,
                            "created_at_ms": entry.created_at_ms,
                            "expires_at_ms": entry.expires_at_ms,
                            "expired": entry.expired,
                        })
                    })
                    .collect();
                json!({
                    "v": v,
                    "op": "discovery",
                    "status": "ok",
                    "entries": entries,
                })
            }
            Err(_) => conflict("request rejected"),
        };
    }
    let result = match op {
        "prepare" => {
            let intent = req
                .get("intent")
                .cloned()
                .and_then(|v| serde_json::from_value::<IntegrationIntent>(v).ok());
            match intent {
                Some(intent) => {
                    coordinator.prepare(caller, &tx, intent, attested("browser_cancelled"))
                }
                None => return conflict("invalid intent"),
            }
        }
        "commit" => {
            let decision = match req.get("decision") {
                None | Some(Value::Null) => None,
                Some(value) => match serde_json::from_value::<UserDecision>(value.clone()) {
                    Ok(decision) => Some(decision),
                    Err(_) => return conflict("invalid decision"),
                },
            };
            coordinator.commit(caller, &tx, bool_field("browser_cancelled"), decision)
        }
        "abort" => coordinator.abort(caller, &tx, bool_field("browser_retains")),
        "query" => coordinator.query(caller, &tx),
        "discard" => coordinator.discard(caller, &tx),
        "retry_materialize" => coordinator.retry_materialize(caller, &tx),
        _ => return conflict("unknown op"),
    };
    match result {
        Ok(reply) => render_reply(v, op, &reply),
        // Invalid transaction id or a caller race: reject without mutation
        // and without leaking internals.
        Err(_) => conflict("request rejected"),
    }
}

/// The wire v2 envelope: validate and echo `id`, add the v2 ops, route
/// the rest to the shared v1 handlers.
fn dispatch_v2(coordinator: &Coordinator, caller: &str, req: &Value) -> Value {
    let id = match req.get("id") {
        None | Some(Value::Null) => None,
        Some(value) => match value.as_u64() {
            Some(id) => Some(id),
            None => return conflict_reply(req, WIRE_V2, "invalid id"),
        },
    };
    let mut out = match op_of(req) {
        "hello" => {
            note_ext_version(coordinator, caller, req);
            // D5.4: legacy extension exclusions, merged once.
            if let Some(legacy) = req.get("legacy_exclusions").and_then(Value::as_array) {
                let legacy: Vec<String> = legacy
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect();
                coordinator.merge_legacy_exclusions(caller, &legacy);
            }
            if let Some(origin) = req.get("ext_origin").and_then(Value::as_str) {
                coordinator.note_gecko_origin(caller, origin);
            }
            // D5.3: the rule snapshot the extension prefilters with.
            let rules = serde_json::to_value(coordinator.capture_rules()).unwrap_or(Value::Null);
            let mut out = json!({"v": WIRE_V2, "op": "hello", "status": "ok", "caps": V2_CAPS, "rules": rules});
            if let Some(appearance) = coordinator.appearance() {
                out["appearance"] = appearance;
            }
            // D2.3: the WebSocket bootstrap, for a paired caller only.
            if let Some((port, token)) = coordinator.ws_bootstrap() {
                if coordinator.caller_allowed(caller) {
                    out["ws"] = json!({
                        "port": port,
                        "subprotocol": crate::capture_ws::SUBPROTOCOL,
                        "token": token,
                        // The pair frame must name this exact caller; the
                        // extension cannot derive the registered form.
                        "caller": caller,
                        "expires_at": Value::Null,
                    });
                }
            }
            out
        }
        "offer" => dispatch_offer(coordinator, caller, req),
        "links" => dispatch_links(coordinator, caller, req),
        // D2 limits: the extension's 20 s keepalive (MV3 worker lifetime
        // is extended by WS traffic it sends, not by protocol pings).
        "ping" => json!({"v": WIRE_V2, "op": "ping", "status": "ok"}),
        "release" => {
            let tx = tx_of(req);
            let cancelled = req
                .get("browser_cancelled")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            match coordinator.release(caller, &tx, cancelled) {
                Ok(reply) => render_reply(WIRE_V2, "release", &reply),
                Err(_) => conflict_reply(req, WIRE_V2, "request rejected"),
            }
        }
        "return" => {
            let tx = tx_of(req);
            match coordinator.return_to_browser(caller, &tx) {
                Ok(reply) => render_reply(WIRE_V2, "return", &reply),
                Err(_) => conflict_reply(req, WIRE_V2, "request rejected"),
            }
        }
        "show" => {
            let tx = tx_of(req);
            match coordinator.request_show(caller, &tx) {
                Ok(reply) => render_reply(WIRE_V2, "show", &reply),
                Err(_) => conflict_reply(req, WIRE_V2, "request rejected"),
            }
        }
        "query" => {
            // A live offer is not in the journal; report it as offered.
            let tx = tx_of(req);
            match coordinator.live_offer(caller, &tx) {
                Some(offer) if coordinator.caller_allowed(caller) => {
                    json!({
                        "v": WIRE_V2,
                        "op": "query",
                        "tx": tx,
                        "status": status_value(IntegrationStatus::Offered),
                        "expires_at": offer.expires_at_ms,
                    })
                }
                _ => {
                    let mut out = dispatch_v1(coordinator, caller, req, WIRE_V2);
                    if out.get("status").and_then(Value::as_str) != Some("conflict") {
                        out["context_held"] = json!(coordinator.context_held(caller, &tx));
                    }
                    out
                }
            }
        }
        _ => dispatch_v1(coordinator, caller, req, WIRE_V2),
    };
    if let Some(id) = id {
        out["id"] = json!(id);
    }
    out
}

/// `offer` body (D4.4). Every field but `request.url` is optional and
/// unknown fields are ignored (A13).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Offer {
    pub source: OfferSource,
    pub request: OfferRequest,
    pub response: OfferResponse,
    pub hints: OfferHints,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct OfferSource {
    pub engine: Option<String>,
    pub ext_version: Option<String>,
    pub tab_id: Option<i64>,
    pub frame_id: Option<i64>,
    pub request_id: Option<String>,
    pub download_id: Option<String>,
    pub trigger: Option<String>,
    pub hold: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct OfferBody {
    pub encoding: Option<String>,
    pub data: Option<String>,
    pub sha256: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct OfferRequest {
    pub url: String,
    pub final_url: Option<String>,
    pub method: Option<String>,
    pub referrer: Option<String>,
    pub user_agent: Option<String>,
    pub headers: Vec<(String, String)>,
    pub cookies: Option<String>,
    pub body: Option<OfferBody>,
    pub body_truncated: bool,
    pub redirects: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct OfferResponse {
    pub status: Option<u16>,
    pub content_type: Option<String>,
    pub content_length: Option<u64>,
    pub disposition_filename: Option<String>,
    pub accept_ranges: Option<bool>,
    pub headers: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct OfferHints {
    pub filename: Option<String>,
    pub size: Option<u64>,
    /// `url` is a playlist, whatever its ending says.
    pub media: bool,
}

impl Offer {
    /// Parse an `offer` request object. `None` when the shape is not an
    /// offer at all (missing or non-string `request.url`, wrong types).
    pub fn parse(req: &Value) -> Option<Offer> {
        let offer: Offer = serde_json::from_value(req.clone()).ok()?;
        if offer.request.url.trim().is_empty() {
            return None;
        }
        Some(offer)
    }

    /// The URL UDM would fetch: the post-redirect URL when known.
    pub fn effective_url(&self) -> &str {
        self.request
            .final_url
            .as_deref()
            .filter(|u| !u.trim().is_empty())
            .unwrap_or(&self.request.url)
    }

    /// Upper-cased observed method; empty when absent (unknown is not
    /// GET - the rules verdict leaves such offers to the browser).
    pub fn method(&self) -> String {
        self.request
            .method
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_ascii_uppercase()
    }

    /// The integration intent this offer becomes on `take`. The browser
    /// identity falls back from the download id to the request id to the
    /// transaction id, so it is never empty.
    pub fn intent(&self, tx: &str) -> IntegrationIntent {
        let browser_download_id = self
            .source
            .download_id
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                self.source
                    .request_id
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .map(|id| format!("request:{id}"))
            })
            .unwrap_or_else(|| format!("tx:{tx}"));
        IntegrationIntent {
            // A POST body belongs to the original request URL. When the
            // browser was redirected (form POST -> 302 -> GET-only file
            // host, field case 2026-12-16), replaying POST against
            // `final_url` earns HTTP 405; replaying at the original URL
            // lets the engine follow the redirect and convert to GET on
            // 301/302/303 exactly as the browser did. GET captures keep
            // the post-redirect URL.
            url: if self.method() == "POST" {
                self.request.url.clone()
            } else {
                self.effective_url().to_string()
            },
            method: self.method(),
            filename_hint: self
                .hints
                .filename
                .clone()
                .or_else(|| self.response.disposition_filename.clone())
                .filter(|s| !s.trim().is_empty()),
            size_hint: self.hints.size.or(self.response.content_length),
            browser_download_id,
            dest_dir: None,
            referrer: self
                .request
                .referrer
                .clone()
                .filter(|s| !s.trim().is_empty()),
            body_sha256: None,
            media: self.hints.media,
            original_url: Some(self.request.url.clone())
                .filter(|url| self.method() == "GET" && url != self.effective_url()),
        }
    }

    /// Decode the captured POST body, using the request's Content-Type.
    /// `None` covers absent, undecodable, multipart and over-cap bodies.
    pub fn post_body(&self) -> Option<crate::request_context::PostBody> {
        let body = self.request.body.as_ref()?;
        let content_type = self
            .request
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
            .map(|(_, value)| value.as_str());
        let value = json!({
            "encoding": body.encoding,
            "data": body.data,
        });
        crate::request_context::PostBody::from_offer(&value, content_type)
    }
}

impl Offer {
    /// The decision view of this offer (D5). The JS prefilter builds the
    /// same view, so both run the shared vectors.
    pub fn view(&self) -> OfferView {
        let filename = self.hints.filename.clone().filter(|s| !s.trim().is_empty());
        OfferView {
            url: self.effective_url().to_string(),
            method: self.method(),
            body_truncated: self.request.body_truncated,
            body_replayable: self.post_body().is_some(),
            content_length: self.response.content_length.or(self.hints.size),
            content_type: self.response.content_type.clone(),
            disposition_filename: self.response.disposition_filename.clone(),
            filename,
            trigger: self.source.trigger.clone(),
        }
    }
}

fn verdict_reply(tx: &str, verdict: &Verdict, expires_at: Option<i64>) -> Value {
    let mut out = json!({
        "v": WIRE_V2,
        "op": "offer",
        "tx": tx,
        "status": "verdict",
        "verdict": if verdict.take { "take" } else { "leave" },
        "rule": verdict.rule,
        "reason": verdict.reason,
    });
    if let Some(expires_at) = expires_at {
        out["expires_at"] = json!(expires_at);
    }
    out
}

/// Links chosen on a page: `{"links":[{"url","referrer"}]}`. The answer says
/// they are on their way to the Add page, not that anything downloads.
fn dispatch_links(coordinator: &Coordinator, caller: &str, req: &Value) -> Value {
    if !coordinator.caller_allowed(caller) {
        return conflict_reply(req, WIRE_V2, "request rejected");
    }
    let links = req
        .get("links")
        .and_then(|links| Vec::<PageLink>::deserialize(links).ok())
        .and_then(|links| coordinator.offer_page_links(links));
    match links {
        Some(count) => json!({"v": WIRE_V2, "op": "links", "status": "ok", "count": count}),
        None => conflict_reply(req, WIRE_V2, "invalid links"),
    }
}

fn dispatch_offer(coordinator: &Coordinator, caller: &str, req: &Value) -> Value {
    let tx = tx_of(req);
    if !coordinator.caller_allowed(caller) {
        return conflict_reply(req, WIRE_V2, "request rejected");
    }
    let offer = match Offer::parse(req) {
        Some(offer) => offer,
        None => return conflict_reply(req, WIRE_V2, "invalid offer"),
    };
    let rules = coordinator.capture_rules();
    let verdict = decide(&offer.view(), &rules);
    if !verdict.take {
        return verdict_reply(&tx, &verdict, None);
    }
    let mut context = crate::request_context::RequestContext::from_offer(
        &offer.request.headers,
        offer.request.cookies.as_deref(),
        offer.request.user_agent.as_deref(),
        rules.send_context,
    )
    .unwrap_or_default();
    let mut intent = offer.intent(&tx);
    if offer.method() == "POST" {
        if let Some(post) = offer.post_body() {
            intent.body_sha256 = Some(post.sha256_hex());
            context.post = Some(post);
        }
    }
    let context = (!context.is_empty()).then_some(context);
    match coordinator.offer_with_context(caller, &tx, intent, context) {
        Ok(reply) if reply.status == IntegrationStatus::Offered => {
            verdict_reply(&tx, &verdict, reply.expires_at_ms)
        }
        Ok(reply) => render_reply(WIRE_V2, "offer", &reply),
        // The intent failed UDM's own validation (URL shape, empty id):
        // the browser keeps the download.
        Err(_) => verdict_reply(
            &tx,
            &Verdict {
                take: false,
                rule: "invalid".into(),
                reason: "invalid".into(),
            },
            None,
        ),
    }
}
