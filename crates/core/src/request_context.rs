//! Captured browser request context (0.7.0, design D4.5).
//!
//! What a browser sent with a download - extra headers, the cookie
//! string, its User-Agent - so UDM's re-request looks like the browser's
//! (G2). Referer travels in the existing `referer` field.
//!
//! Secrets policy:
//!
//! * never in the plaintext integration journal: the coordinator keeps a
//!   context in memory only, keyed by `(caller, tx)`; an app restart
//!   before commit loses it and the task starts without it (A28);
//! * in the task database only sealed with DPAPI, current-user scope
//!   (owner Q2), as `TaskRecord::context_sealed`; the store drops the
//!   sealed blob when a completed row is written (A29); a removed task's
//!   row is deleted with it;
//! * never logged.
//!
//! On non-Windows builds there is no DPAPI: [`RequestContext::seal`]
//! returns `None`, so nothing is persisted (UDM ships for Windows).

use serde::{Deserialize, Serialize};

/// Headers the browser may send that UDM never replays: hop-by-hop,
/// engine-owned, or carried in their own field (D4.4).
const DENY: &[&str] = &[
    "host",
    "content-length",
    "range",
    "if-range",
    "connection",
    "te",
    "trailer",
    "upgrade",
    "transfer-encoding",
    "keep-alive",
    "accept-encoding",
    "expect",
    "cookie",
    "referer",
    "user-agent",
];
const MAX_HEADERS: usize = 64;
const MAX_TOTAL_BYTES: usize = 64 * 1024;

/// One download's captured request context.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RequestContext {
    /// Filtered request headers, in browser order.
    pub headers: Vec<(String, String)>,
    /// The `Cookie` header value the browser sent.
    pub cookies: Option<String>,
    /// The browser's User-Agent; overrides the global one for this task.
    pub user_agent: Option<String>,
    /// A form-POST download's body (A21, owner Q3: at most 256 KiB,
    /// replayed on a single request with no retry and no range resume).
    pub post: Option<PostBody>,
}

/// Owner Q3: the largest POST body UDM replays.
pub const MAX_POST_BODY: usize = 256 * 1024;

/// A captured POST body, kept base64 so the sealed JSON stays compact.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PostBody {
    /// The request's `Content-Type` (form encoding or the raw type).
    pub content_type: Option<String>,
    pub body_b64: String,
}

impl PostBody {
    /// Decode the offer's `request.body` (D4.4):
    ///
    /// * `{"encoding":"form","data":"<JSON of {name:[values]}>"}` is
    ///   replayable only for `application/x-www-form-urlencoded` (a
    ///   multipart form's file parts never reach webRequest);
    /// * `{"encoding":"raw-base64","data":"<base64>"}` is replayed as is.
    ///
    /// `None` for anything else, an undecodable body, or one over
    /// [`MAX_POST_BODY`] (the offer is then not replayable).
    pub fn from_offer(body: &serde_json::Value, content_type: Option<&str>) -> Option<PostBody> {
        let encoding = body.get("encoding")?.as_str()?;
        let data = body.get("data")?.as_str()?;
        let content_type = content_type.map(str::trim).filter(|c| !c.is_empty());
        let bytes = match encoding {
            "form" => {
                let urlencoded = content_type.is_some_and(|c| {
                    c.to_ascii_lowercase()
                        .starts_with("application/x-www-form-urlencoded")
                });
                if !urlencoded {
                    return None;
                }
                let fields: serde_json::Map<String, serde_json::Value> =
                    serde_json::from_str(data).ok()?;
                let mut out = url::form_urlencoded::Serializer::new(String::new());
                for (name, values) in &fields {
                    for value in values.as_array()? {
                        out.append_pair(name, value.as_str()?);
                    }
                }
                out.finish().into_bytes()
            }
            "raw-base64" => base64_decode(data)?,
            _ => return None,
        };
        if bytes.len() > MAX_POST_BODY {
            return None;
        }
        Some(PostBody {
            content_type: content_type.map(str::to_string),
            body_b64: crate::capture_ws::base64(&bytes),
        })
    }

    pub fn bytes(&self) -> Vec<u8> {
        base64_decode(&self.body_b64).unwrap_or_default()
    }

    /// `body_sha256` of the intent (A21 compares the replayed body).
    pub fn sha256_hex(&self) -> String {
        use sha2::{Digest, Sha256};
        hex::encode(Sha256::digest(self.bytes()))
    }
}

/// Standard base64 (padding optional); `None` on any invalid symbol.
fn base64_decode(text: &str) -> Option<Vec<u8>> {
    fn val(c: u8) -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    }
    let trimmed = text.trim().trim_end_matches('=');
    let mut out = Vec::with_capacity(trimmed.len() * 3 / 4);
    let mut acc = 0u32;
    let mut bits = 0u32;
    for c in trimmed.bytes() {
        acc = (acc << 6) | val(c)?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 256
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

fn valid_value(value: &str) -> bool {
    value.len() <= 16 * 1024 && !value.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0)
}

fn denied(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    DENY.contains(&lower.as_str()) || lower.starts_with("proxy-")
}

impl RequestContext {
    /// Build a context from an offer, applying the server-side deny-list
    /// (defence in depth) and the user's `send_context` switch: when it is
    /// off, cookies and `Authorization` are dropped. `None` when nothing
    /// usable remains.
    pub fn from_offer(
        headers: &[(String, String)],
        cookies: Option<&str>,
        user_agent: Option<&str>,
        send_context: bool,
    ) -> Option<RequestContext> {
        let mut total = 0usize;
        let mut kept = Vec::new();
        for (name, value) in headers.iter().take(MAX_HEADERS) {
            let name = name.trim();
            let value = value.trim();
            if !valid_name(name) || !valid_value(value) || denied(name) {
                continue;
            }
            if !send_context && name.eq_ignore_ascii_case("authorization") {
                continue;
            }
            total += name.len() + value.len();
            if total > MAX_TOTAL_BYTES {
                break;
            }
            kept.push((name.to_string(), value.to_string()));
        }
        let cookies = cookies
            .map(str::trim)
            .filter(|c| send_context && !c.is_empty() && valid_value(c))
            .map(str::to_string);
        let user_agent = user_agent
            .map(str::trim)
            .filter(|ua| !ua.is_empty() && valid_value(ua))
            .map(str::to_string);
        let ctx = RequestContext {
            headers: kept,
            cookies,
            user_agent,
            post: None,
        };
        (!ctx.is_empty()).then_some(ctx)
    }

    pub fn is_empty(&self) -> bool {
        self.headers.is_empty()
            && self.cookies.is_none()
            && self.user_agent.is_none()
            && self.post.is_none()
    }

    /// The headers to put on every request of the task.
    pub fn header_list(&self) -> Vec<(String, String)> {
        let mut out = self.headers.clone();
        if let Some(cookies) = &self.cookies {
            out.push(("Cookie".to_string(), cookies.clone()));
        }
        if let Some(ua) = &self.user_agent {
            out.push(("User-Agent".to_string(), ua.clone()));
        }
        out
    }

    /// DPAPI-sealed form for the task database (`dpapi1:<hex>`).
    pub fn seal(&self) -> Option<String> {
        let plain = serde_json::to_vec(self).ok()?;
        let sealed = dpapi::protect(&plain)?;
        Some(format!("dpapi1:{}", hex::encode(sealed)))
    }

    /// Inverse of [`RequestContext::seal`]; `None` for anything this user
    /// cannot unseal.
    pub fn unseal(sealed: &str) -> Option<RequestContext> {
        let bytes = hex::decode(sealed.strip_prefix("dpapi1:")?).ok()?;
        let plain = dpapi::unprotect(&bytes)?;
        serde_json::from_slice(&plain).ok()
    }
}

/// Seal a password for the current Windows user. `None` where that is not
/// possible: the caller must refuse to store it.
pub fn seal_text(text: &str) -> Option<String> {
    let sealed = dpapi::protect(text.as_bytes())?;
    Some(format!("dpapi1:{}", hex::encode(sealed)))
}

/// Inverse of [`seal_text`]; `None` for another user's or a damaged blob.
pub fn unseal_text(sealed: &str) -> Option<String> {
    let bytes = hex::decode(sealed.strip_prefix("dpapi1:")?).ok()?;
    String::from_utf8(dpapi::unprotect(&bytes)?).ok()
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod dpapi {
    use windows_sys::Win32::Foundation::{LocalFree, HLOCAL};
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    fn run(input: &[u8], protect: bool) -> Option<Vec<u8>> {
        let input_blob = CRYPT_INTEGER_BLOB {
            cbData: u32::try_from(input.len()).ok()?,
            pbData: input.as_ptr() as *mut u8,
        };
        let mut out = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: std::ptr::null_mut(),
        };
        // SAFETY: the input blob borrows `input` for the call; the output
        // blob is allocated by the API, copied, then freed with LocalFree.
        let ok = unsafe {
            if protect {
                CryptProtectData(
                    &input_blob,
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut out,
                )
            } else {
                CryptUnprotectData(
                    &input_blob,
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut out,
                )
            }
        };
        if ok == 0 || out.pbData.is_null() {
            return None;
        }
        let bytes = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
        unsafe {
            LocalFree(out.pbData as HLOCAL);
        }
        Some(bytes)
    }

    pub fn protect(plain: &[u8]) -> Option<Vec<u8>> {
        run(plain, true)
    }

    pub fn unprotect(sealed: &[u8]) -> Option<Vec<u8>> {
        run(sealed, false)
    }
}

#[cfg(not(windows))]
mod dpapi {
    pub fn protect(_plain: &[u8]) -> Option<Vec<u8>> {
        None
    }

    pub fn unprotect(_sealed: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(n: &str, v: &str) -> (String, String) {
        (n.to_string(), v.to_string())
    }

    #[test]
    fn deny_list_and_send_context_switch() {
        let headers = vec![
            h("Accept", "*/*"),
            h("Authorization", "Bearer s3cret"),
            h("Host", "evil"),
            h("Range", "bytes=0-"),
            h("Proxy-Authorization", "x"),
            h("Cookie", "dup=1"),
            h("X-Bad", "a\r\nInjected: 1"),
            h("bad name", "v"),
            h("X-Token", "t"),
        ];
        let on =
            RequestContext::from_offer(&headers, Some("a=1; b=2"), Some("UA/1"), true).unwrap();
        assert_eq!(
            on.headers,
            vec![
                h("Accept", "*/*"),
                h("Authorization", "Bearer s3cret"),
                h("X-Token", "t")
            ]
        );
        assert_eq!(on.cookies.as_deref(), Some("a=1; b=2"));
        let off = RequestContext::from_offer(&headers, Some("a=1"), Some("UA/1"), false).unwrap();
        assert_eq!(off.headers, vec![h("Accept", "*/*"), h("X-Token", "t")]);
        assert_eq!(off.cookies, None);
        assert_eq!(off.user_agent.as_deref(), Some("UA/1"));
        assert!(RequestContext::from_offer(&[], None, None, true).is_none());
    }

    #[test]
    fn post_body_form_raw_and_cap() {
        use serde_json::json;
        let form = json!({"encoding": "form", "data": "{\"q\":[\"a b\"],\"id\":[\"7\",\"8\"]}"});
        let body = PostBody::from_offer(&form, Some("application/x-www-form-urlencoded")).unwrap();
        let text = String::from_utf8(body.bytes()).unwrap();
        assert!(
            text.contains("q=a+b") && text.contains("id=7&id=8"),
            "{text}"
        );
        // A multipart form lost its file parts: not replayable.
        assert!(PostBody::from_offer(&form, Some("multipart/form-data; boundary=x")).is_none());
        let raw = json!({"encoding": "raw-base64", "data": "aGVsbG8gd29ybGQ="});
        let body = PostBody::from_offer(&raw, Some("application/json")).unwrap();
        assert_eq!(body.bytes(), b"hello world");
        assert_eq!(
            body.sha256_hex(),
            "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9"
        );
        assert!(
            PostBody::from_offer(&json!({"encoding": "raw-base64", "data": "!!"}), None).is_none()
        );
        let big = crate::capture_ws::base64(&vec![0u8; MAX_POST_BODY + 1]);
        assert!(
            PostBody::from_offer(&json!({"encoding": "raw-base64", "data": big}), None).is_none()
        );
        let edge = crate::capture_ws::base64(&vec![1u8; MAX_POST_BODY]);
        let body =
            PostBody::from_offer(&json!({"encoding": "raw-base64", "data": edge}), None).unwrap();
        assert_eq!(body.bytes().len(), MAX_POST_BODY);
    }

    #[cfg(windows)]
    #[test]
    fn dpapi_round_trip_is_not_plaintext() {
        let ctx = RequestContext {
            headers: vec![h("Authorization", "Bearer s3cret")],
            cookies: Some("session=abc123".into()),
            user_agent: None,
            post: None,
        };
        let sealed = ctx.seal().unwrap();
        assert!(sealed.starts_with("dpapi1:"));
        assert!(!sealed.contains("abc123") && !sealed.contains("s3cret"));
        assert!(!sealed.contains(&hex::encode("abc123")));
        assert_eq!(RequestContext::unseal(&sealed), Some(ctx));
        assert_eq!(RequestContext::unseal("dpapi1:00ff"), None);
        assert_eq!(RequestContext::unseal("plain"), None);
    }
}
