//! # UDM-host: UDM's local browser bridge
//!
//! Bridges Chrome/Firefox Native Messaging to the running UDM integration
//! coordinator. It owns no download engine; it may start the desktop app
//! for a browser download (see `autostart`).
//!
//! What runs is decided by the invocation shape (see `launch`):
//!
//! * A browser launch — Chromium family: the `chrome-extension://<id>/`
//!   origin, optionally followed by `--parent-window=<handle>`; Firefox:
//!   the application-manifest path plus the add-on ID — runs the bridge:
//!   stdin/stdout carry length-prefixed JSON frames and stdout is
//!   reserved for framed replies. The calling browser and extension are
//!   taken from the launch arguments and validated against the
//!   registered allowed identity in that browser's generated host
//!   manifest (`<data>/integration/host-manifest-<browser>.json`). A launch
//!   whose identity is not registered is answered `unavailable`; it is
//!   never paired under another browser's identity.
//! * A bare launch (no arguments; developer harnesses and manual stdio
//!   testing) runs the bridge with the legacy caller sidecar
//!   `udm-host.caller` beside this executable.
//! * `--register <chrome|firefox> <extension-id>` and
//!   `--unregister <browser>` are the explicit per-user registry CLI.
//! * Any other shape is rejected: usage on stderr, exit status 2,
//!   stdout untouched.
//!
//! The bridge pairs once per native-messaging session under the
//! validated caller identity and reuses that pipe connection, reconnecting
//! on error (0.7.0, D2.1). Connection/pairing failure returns
//! `unavailable`; the host never invents a successful commitment or
//! guarantees browser ownership. For a browser download (`offer`,
//! `prepare`) with the coordinator unreachable, the host may start
//! `UDM.exe --minimized` and wait for the pipe (`autostart`, D2.2). Coarse diagnostics are appended to
//! `<data>/integration/host.log`.
//!
//! Registration writes an HKCU Native Messaging key, a host manifest,
//! the coordinator caller list and the `udm-host.caller` sidecar. The
//! sidecar records only the most recent registration; since P1 it is
//! not the bridge's identity source for browser launches (relying on
//! it was the multi-browser mislabelling defect). App and host must
//! resolve the same data root. The current packaging scripts omit this
//! binary; see `extension/README.md` for build, registration and
//! recovery limits.

mod launch;
use udm_host::{autostart, reg};

use launch::{classify, BrowserInvocation, Launch};
use serde_json::{json, Value};
use usagi::integration_pipe::{pipe_name, read_frame, write_frame, PipeClient};
use usagi::Paths;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match classify(&args) {
        Launch::Maintenance => std::process::exit(reg::run(&args)),
        Launch::Reject => {
            eprintln!("usage: UDM-host --register <chrome|firefox> <extension-id>");
            eprintln!("       UDM-host --unregister <chrome|firefox>");
            eprintln!("       UDM-host            (bridge mode, run by the browser)");
            std::process::exit(2);
        }
        Launch::Bridge(invocation) => bridge(invocation),
    }
}

/// Append one coarse diagnostic line to `<data>/integration/host.log`.
/// Op and outcome only - no URLs, no transaction contents, no payloads.
fn log(paths: &Paths, line: &str) {
    let dir = usagi::integration::data_dir(paths);
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let stamp = usagi::util::now_millis();
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("host.log"))
    {
        use std::io::Write;
        let _ = writeln!(f, "{stamp} {line}");
    }
}

/// This host's legacy caller identity, from the registration sidecar
/// next to the executable. Used only by bare launches; browser launches
/// validate their own invocation identity instead (see `launch`).
/// `None` means the host was never registered for a browser.
fn read_caller() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let sidecar = exe.with_file_name("udm-host.caller");
    let text = std::fs::read_to_string(sidecar).ok()?;
    let caller = text.trim().to_string();
    if caller.contains(':') && !caller.is_empty() {
        Some(caller)
    } else {
        None
    }
}

/// The transport-level answer when the coordinator cannot be reached. A
/// wire v2 request gets a v2-shaped reply (`v:2`, echoed `id`); v1 is
/// unchanged.
fn unavailable_for(req: &Value, detail: Option<&str>) -> Value {
    let op = req.get("op").and_then(Value::as_str).unwrap_or("");
    let tx = req.get("tx").and_then(Value::as_str).unwrap_or("");
    let v2 = req.get("v").and_then(Value::as_u64) == Some(2);
    let mut out = json!({"v": if v2 { 2 } else { 1 }, "op": op, "tx": tx, "status": "unavailable"});
    if v2 {
        if let Some(id) = req.get("id").and_then(Value::as_u64) {
            out["id"] = json!(id);
        }
    }
    if let Some(detail) = detail {
        out["detail"] = json!(detail);
    }
    out
}

/// Bridge state for one native-messaging session (D2.1): the paired pipe
/// connection is reused across requests and re-established on error.
#[derive(Default)]
struct Session {
    client: Option<PipeClient>,
    last_start: Option<std::time::Instant>,
}

/// The production endpoint is the deterministic per-user pipe. The
/// process-level host tests inject an isolated name because the pipe is
/// discovery, not a credential, and a developer machine may already run UDM.
fn host_pipe_name() -> Option<String> {
    std::env::var("UDM_HOST_PIPE_NAME")
        .ok()
        .filter(|name| name.starts_with(r"\\.\pipe"))
        .or_else(|| pipe_name().ok())
}

/// Connect and pair once. `None` on any failure.
fn connect_paired(paths: &Paths, caller: &str) -> Option<PipeClient> {
    let secret =
        std::fs::read_to_string(usagi::integration::data_dir(paths).join("pairing.key")).ok()?;
    let name = host_pipe_name()?;
    let mut client = PipeClient::connect(&name).ok()?;
    match client.pair(secret.trim(), caller) {
        Ok(true) => Some(client),
        _ => None,
    }
}

/// Forward one browser request to the coordinator and return its reply,
/// or the transport-level `unavailable` answer. The caller identity is
/// resolved per request: a browser launch's validated invocation
/// identity, or the legacy sidecar for a bare launch. The paired pipe is
/// kept for the session; when the coordinator is unreachable and the
/// request is a browser download, the app may be started (D2.2).
fn handle(req: &Value, invocation: &Option<BrowserInvocation>, session: &mut Session) -> Value {
    let op = req.get("op").and_then(Value::as_str).unwrap_or("");
    let paths = match Paths::discover() {
        Ok(p) => p,
        Err(_) => return unavailable_for(req, None),
    };
    let caller = match invocation {
        Some(inv) => match launch::registered_caller(&paths.root, inv) {
            Some(c) => c,
            None => {
                log(
                    &paths,
                    "launch identity not registered for this browser; answering unavailable",
                );
                return unavailable_for(req, None);
            }
        },
        None => match read_caller() {
            Some(c) => c,
            None => {
                log(&paths, "no registration sidecar; answering unavailable");
                return unavailable_for(req, None);
            }
        },
    };
    // Reuse the session's connection; one reconnect on a broken pipe.
    if let Some(client) = session.client.as_mut() {
        match client.request(req) {
            Ok(resp) => return resp,
            Err(_) => {
                log(&paths, "pipe session broken; reconnecting");
                session.client = None;
            }
        }
    }
    let integration_dir = usagi::integration::data_dir(&paths);
    if !integration_dir.join("pairing.key").is_file() {
        log(
            &paths,
            "no pairing key (coordinator not running); unavailable",
        );
    }
    usagi::integration::migrate_data_dir(&paths);
    let mut client = connect_paired(&paths, &caller);
    let mut started = false;
    if client.is_none() {
        let now = std::time::Instant::now();
        let allowed = autostart::browser_may_start(&integration_dir);
        if autostart::should_start(op, allowed, session.last_start, now) {
            if let Some(exe) = autostart::app_exe() {
                session.last_start = Some(now);
                match autostart::spawn_app(&exe) {
                    Ok(()) => {
                        started = true;
                        log(&paths, "coordinator unreachable; started the app minimized");
                        let deadline = now + autostart::start_wait();
                        let mut attempt = 0;
                        while client.is_none() && std::time::Instant::now() < deadline {
                            std::thread::sleep(autostart::backoff(attempt));
                            attempt += 1;
                            client = connect_paired(&paths, &caller);
                        }
                    }
                    Err(_) => log(&paths, "app start failed"),
                }
            }
        }
    }
    let Some(mut client) = client else {
        log(&paths, "pipe connect or pairing failed; unavailable");
        // After a start that never served, the integration is off (no
        // lease or no registration in the app): the extension leaves.
        return unavailable_for(req, started.then_some("integration-off"));
    };
    match client.request(req) {
        Ok(resp) => {
            session.client = Some(client);
            resp
        }
        Err(_) => {
            log(&paths, "pipe request failed; unavailable");
            unavailable_for(req, None)
        }
    }
}

fn bridge(invocation: Option<BrowserInvocation>) {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut input = stdin.lock();
    let mut output = stdout.lock();
    let mut session = Session::default();
    loop {
        let req = match read_frame(&mut input) {
            Ok(Some(v)) => v,
            _ => return,
        };
        let resp = handle(&req, &invocation, &mut session);
        if write_frame(&mut output, &resp).is_err() {
            return;
        }
    }
}
