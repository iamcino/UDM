# Independent QA Review: UDM Unit U3 Fetch Layer (`shen/u2-implementation` / `viktor/u3-fetch`)

**Reviewer:** Darius, UDM Independent Windows QA & Review Seat  
**Date:** 2026-11-11  
**Target:** UDM Unit U3 (Fetch layer of the authenticated updater)  
**Implementer:** Viktor (fallback implementer after Shen LXC power loss, under standing rule 2026-11-11 00:28 / Cino order 2026-11-11 12:05)  
**Landed Head SHA:** `7d04f4c` (`7d04f4c811501613c77632d8fb4a3619b64f6e81`, landed by Garen on branch `shen/u2-implementation`)  
**Implementation Head SHA:** `b5afde4` (`b5afde45b37f4cbdfa8b17b2b0ceecf385c96041` on branch `viktor/u3-fetch`, verified byte-identical)  
**Base Commit SHA:** `3d4b097` (`3d4b097c02b378036ea2e33682a24559b19e2cb8`, U2 Unit U2 Manifest Model & Ed25519 Verification PASS)  
**Reviewer Worktree:** `C:\projects\UDM-u3gate` (on branch `darius/u2-u3-gate` at head `7d04f4c`)  
**Author Worktree:** `C:\projects\UDM-u3v` (at head `b5afde4`, read-only audit)  
**Governing Specifications & Normative Basis:**
- U2 Updater Design REV1: `review-artifacts/shen-u2-design-2026-11-09.md` (normative sections 2.1 and 2.5)
- Dispatch Envelope: `C:\projects\u3-envelope.md` (ticket `20261110T195138-d2319b`, confirmed by Viktor)
- Preceding Verdict: `darius-review-shen-u2-unit-u2-2026-11-10.md` (`3d4b097` PASS)

---

## 1. Executive Summary & Verdict

Independent Windows native QA review of Viktor's implementation of UDM Unit U3 (authenticated updater fetch layer) at landed commit `7d04f4c` on branch `shen/u2-implementation` (identical to implementation commit `b5afde4` on `viktor/u3-fetch`, base `3d4b097`).

All workspace gates and verification tests were executed sequentially on the dedicated Windows review worktree `C:\projects\UDM-u3gate` with strict command isolation. Independent probes were executed to evaluate edge-case handling across URL scheme enforcement, OS trust store isolation, and boundary conditions.

### Overall Package Verdict: **PASS**

Every requirement stipulated by dispatch envelope `C:\projects\u3-envelope.md` and REV1 sections 2.1 and 2.5 is fully satisfied in the code and substantiated by tests and probes. Staging, rename swap, and rollback remain strictly absent (Unit U4 scope). Zero background polling or beacon activity is introduced.

### Gate Summary Table

| Gate | Command / Target | Exit Code | Status | Summary |
|:---:|---|:---:|:---:|---|
| **Gate 1** | `cargo fmt --all -- --check` | `0` | **PASS** | Clean. Tree conforms strictly to rustfmt rules. |
| **Gate 2** | `cargo clippy --workspace --all-targets` | `0` | **PASS** | Clean. Zero warnings in `crates/core` or new fetch code. Pre-existing baseline Slint deprecations and tray single-match warning only. |
| **Gate 3** | `cargo test --workspace` | `0` | **PASS** | Clean. All 312+ tests pass across workspace; 20/20 tests pass in `update_fetch::tests`. |
| **Gate 4** | `cargo build --workspace` | `0` | **PASS** | Clean build producing native Windows PE x86-64 binaries for `usagi.lib`, `udm.exe`, `udm-cli.exe`, `udm-host.exe`. |
| **Gate 5** | Independent Probes (`scratch/u3_probe`) | `0` | **PASS** | Scheme enforcement, OS trust isolation, timeout constants, and trust root purity independently verified. |

---

## 2. Standard Workspace Quality Gates (Head `7d04f4c`)

All four standard cargo gates were executed sequentially in `C:\projects\UDM-u3gate`:

1. **Format Check:**
   - Command: `cargo fmt --all -- --check`
   - Exit Code: **0**
   - Output: Clean. No formatting diffs across workspace.

2. **Clippy Static Analysis:**
   - Command: `cargo clippy --workspace --all-targets`
   - Exit Code: **0**
   - Output: Finished in 3m 34s with 0 errors. Only pre-existing baseline warnings were emitted:
     - Deprecated Slint viewport properties in `crates\gui\ui\views\downloads.slint` (`viewport-width`, `viewport-height`, `viewport-x`).
     - Single-match warning in `crates\gui\src\tray.rs:188`.
     - Zero warnings in `crates/core/src/update_fetch.rs` or `crates/core/src/update_fetch_tests.rs`.

3. **Workspace Test Suite:**
   - Command: `cargo test --workspace`
   - Exit Code: **0**
   - Output: All tests passed across all crates (`usagi`, `udm-host`, `udm-gui`, `udm-cli`, integration suites).
   - Targeted suite `cargo test -p usagi update_fetch`: **20 passed, 0 failed, 0 ignored** in 0.15s.

4. **Workspace Build:**
   - Command: `cargo build --workspace`
   - Exit Code: **0**
   - Output: Clean native Windows compilation completed in 34.50s.

---

## 3. Normative Envelope Rules & Invariants Audit

Each rule defined in the dispatch envelope (`C:\projects\u3-envelope.md`) and REV1 sections 2.1 & 2.5 was audited against the implementation in `crates/core/src/update_fetch.rs` and its test suite `update_fetch_tests.rs`:

### Rule 1: Release Origins Configuration & Absence of Defaults
- **Requirement:** Origins are exactly the two release hosts as configuration; no other default and no third origin.
- **Verdict:** **PASS**
- **Evidence:**
  - `Origin::new(manifest_url: Url)` validates scheme and constructs an `Origin`. Non-HTTPS schemes are rejected with `FetchError::NotHttps` (`crates/core/src/update_fetch.rs:62-79`).
  - `FetchSession::open` and `FetchSession::build` accept `origins: [Origin; 2]`, statically fixing the origin count to exactly two via the type system (`crates/core/src/update_fetch.rs:258, 270, 292`).
  - No default, hardcoded GitHub/GitLab URL, or fallback origin exists in the codebase (`git grep "github.com"` in `crates/core/src` returned 0 occurrences).
  - Independent probe confirmed `http://`, `ftp://`, and `file:///` URLs are strictly refused by `Origin::new`.

### Rule 2: Origin Order, Session Memory & Per-Attempt Fallback
- **Requirement:** GitHub first, GitLab fallback, remember the working host for the session; fallback applies per attempt (a refused manifest at one origin still tries the other).
- **Verdict:** **PASS**
- **Evidence:**
  - `FetchSession` maintains `preferred: Mutex<usize>` initialized to 0 (`crates/core/src/update_fetch.rs:301`).
  - `origin_order()` returns `[preferred, 1 - preferred]` (`crates/core/src/update_fetch.rs:330-334`).
  - In `FetchSession::fetch`, the loop iterates over `order`. If origin 0 encounters a transport failure or manifest refusal, the error is recorded and the loop proceeds to origin 1 (`crates/core/src/update_fetch.rs:312-327`).
  - When a manifest is verified successfully on origin `index`, `*self.preferred.lock() = index` is committed durably for the session. Subsequent calls in the same session attempt the working origin first (`crates/core/src/update_fetch.rs:317`).
  - Verified by tests:
    - `fallback_after_transport_failure_and_remembers_the_working_host` (`update_fetch_tests.rs:590-623`): Transport failure on origin 0 retries twice, falls back to origin 1, succeeds, and a second fetch starts immediately on origin 1 without contacting origin 0.
    - `fallback_after_refused_manifest` (`update_fetch_tests.rs:625-663`): Refused manifest on origin 0 cleanly falls back to origin 1 without requesting payload from origin 0.

### Rule 3: Publisher Key Verification & Durable Epoch Ordering Proof
- **Requirement:** Manifest fetched and FULLY verified with publisher key only; durable `last_seen_epoch` write happens BEFORE any payload byte — proven from code and tests, not comments.
- **Verdict:** **PASS**
- **Evidence:**
  - **Verification:** `Manifest::verify` checks Ed25519 signature against `TrustRoot::pinned()` (publisher key only; recovery key is not a trust root for regular manifests), canonical JSON, semantic version monotonicity, epoch strictly greater than stored epoch, and freshness window (`crates/core/src/update_manifest.rs:96-105`, `crates/core/src/update_fetch.rs:351-358`).
  - **Code Proof of Ordering:**
    1. `fetch_manifest` executes `store_epoch(input.epoch_path, verified.epoch())?` on line 361 immediately following `manifest.verify(...)`.
    2. `store_epoch` writes `last_seen_epoch` JSON to a `.tmp` file, calls `file.sync_all()` to ensure durability on NTFS, and then executes `fs::rename(&tmp, path)` for atomic replacement (`crates/core/src/update_fetch.rs:736-755`).
    3. `fetch_manifest` returns `Ok(verified)`. Only then does `FetchSession::fetch` call `self.fetch_payload(verified, &input).await` on line 318.
    4. Payload target resolution (`archive_targets`) and `download_archive` are located strictly inside `fetch_payload`. No payload network socket can be opened before `store_epoch` returns cleanly.
    5. If manifest verification fails (`manifest.verify` returns `Err`), line 361 is never reached, `store_epoch` is never called, and `fetch_payload` is never reached.
  - **Test Proof of Ordering:**
    - Test `epoch_is_durable_before_the_first_payload_byte` (`update_fetch_tests.rs:665-700`): Loopback server intercepts the request for `/payload.zip` and immediately reads `epoch.json` from the client's tempdir before sending any response; it asserts `load_epoch` already returns `Some(7)`.
    - Test `manifest_refusal_prevents_any_payload_request` (`update_fetch_tests.rs:548-587`): Refused manifest results in zero requests to `/payload` on both origins (`counts == 0`).

### Rule 4: Interactive Manifest Nonce Cache-Busting
- **Requirement:** Interactive manifest GETs append a random nonce query parameter; payload GETs do not.
- **Verdict:** **PASS**
- **Evidence:**
  - `fetch_manifest` calls `get_buffered(&url, None, true, input.cancel)` with `interactive_nonce: true` (`crates/core/src/update_fetch.rs:342`).
  - `draw_nonce()` samples 16 bytes (32 hex characters) from `ring::rand::SystemRandom` (`crates/core/src/update_fetch.rs:642-648`).
  - `with_nonce` purges any preexisting `nonce` query parameter and appends `nonce=<32-hex>` (`crates/core/src/update_fetch.rs:650-666`).
  - Payload requests omit nonces, and `archive_targets` strips the signed `sha256` parameter before download (`crates/core/src/update_fetch.rs:684-709`).
  - Verified by test `interactive_manifest_get_carries_a_nonce` (`update_fetch_tests.rs:701-733`): Verifies nonce is exactly 32 lowercase hex characters and that `/payload` requests contain neither `nonce` nor `sha256`.

### Rule 5: HTTPS Only, rustls + OS Trust Store, 30s Timeout, Redirect Enforcement
- **Requirement:** HTTPS only, rustls plus OS trust store, 30 seconds per request; HTTPS redirects followed, non-HTTPS redirect refused.
- **Verdict:** **PASS**
- **Evidence:**
  - `REQUEST_TIMEOUT` is defined as `Duration::from_secs(30)` (`crates/core/src/update_fetch.rs:45`).
  - `build_client` configures `reqwest::Client` with `.https_only(true)`, `.timeout(REQUEST_TIMEOUT)`, `.use_preconfigured_tls(tls)` and custom redirect policy `https_redirect_policy()` (`crates/core/src/update_fetch.rs:600-612`).
  - `https_redirect_policy()` checks `attempt.url().scheme() != "https"`; if true, it calls `attempt.error("refusing redirect to a non-HTTPS URL")`. Valid HTTPS redirects call `attempt.follow()` up to 10 hops (`crates/core/src/update_fetch.rs:614-624`).
  - Verified by tests:
    - `non_https_redirect_is_refused` (`update_fetch_tests.rs:1186-1219`): Plain HTTP redirect target is refused; listener receives 0 connections.
    - `https_redirect_to_the_asset_host_is_followed` (`update_fetch_tests.rs:1221-1247`): HTTPS redirect to release asset host is cleanly followed.

### Rule 6: TLS Transport Isolation & Trust Root Non-Consultation Test
- **Requirement:** TLS protects transport only; update trust is the publisher pin, never the certificate; pin must never be installed as a TLS trust root; test proves pin is never consulted as a trust root.
- **Verdict:** **PASS**
- **Evidence:**
  - `os_trust_config()` invokes `crate::net::tls::client_config`, which builds a rustls `RootCertStore` strictly from native OS root certificates (`crates/core/src/net/tls.rs:58-70`). The publisher pin is completely absent from TLS root configuration.
  - Test `pin_is_never_consulted_as_a_tls_trust_root` (`update_fetch_tests.rs:1078-1113`):
    - Sets up a TLS endpoint presenting a server certificate chained to a custom CA whose common name is the publisher public key hex (`update_pin::publisher_public_key_hex()`).
    - Connects using `os_trust_config()` and `TrustRoot::pinned()`.
    - `run_fetch` fails during TLS handshake; server log records 0 completed requests.
    - An independent TLS connector trusting that CA connects successfully to the same endpoint, proving the failure was solely due to the pin not acting as a TLS trust root.

### Rule 7: Retry Semantics (Transient at most 2, 4xx never, 5xx once)
- **Requirement:** Retry: transient errors at most twice (backoff 1s then 3s), HTTP 4xx never, HTTP 5xx once.
- **Verdict:** **PASS**
- **Evidence:**
  - Constants: `TRANSIENT_RETRIES = 2`, `TRANSIENT_BACKOFF = [Duration::from_secs(1), Duration::from_secs(3)]`, `SERVER_RETRIES = 1` (`crates/core/src/update_fetch.rs:48-54`).
  - In `get_buffered` and `download_archive`:
    - Transient transport errors retry at most twice with backoff sequence 1s, then 3s (`crates/core/src/update_fetch.rs:444-453, 500-506, 558-566`).
    - HTTP 4xx errors immediately return `FetchError::HttpStatus` without retry (`crates/core/src/update_fetch.rs:468-473, 544-549`).
    - HTTP 5xx errors retry once with 1s backoff (`TRANSIENT_BACKOFF[0]`), then return `FetchError::HttpStatus` (`crates/core/src/update_fetch.rs:457-467, 533-543`).
  - Verified by tests:
    - `transient_retries_twice_with_backoff` (`update_fetch_tests.rs:744-779`): 2 dropped requests retry with pauses `[1s, 3s]`; 3rd request succeeds.
    - `http_4xx_is_not_retried` (`update_fetch_tests.rs:781-803`): 404 returns immediately with 0 pauses recorded.
    - `http_5xx_is_retried_once` (`update_fetch_tests.rs:805-836`): 503 retries once, second request succeeds.

### Rule 8: Cancellation Discipline
- **Requirement:** Cancellation aborts and discards partial bytes.
- **Verdict:** **PASS**
- **Evidence:**
  - `CancellationToken` checked cooperatively at function entries and within body chunk streaming via `tokio::select!` (`crates/core/src/update_fetch.rs:247-251, 825-830, 852-857`).
  - When cancelled, `discard_partial(&partial)` invokes `fs::remove_file` to remove `.u3-payload.partial` immediately (`crates/core/src/update_fetch.rs:321, 381, 404, 497, 761`).
  - Verified by test `cancellation_discards_the_partial` (`update_fetch_tests.rs:1114-1184`): Token cancellation during body streaming aborts transfer and confirms `.u3-payload.partial` does not exist on disk.

### Rule 9: Payload Range Resume & Whole-File SHA-256 Check
- **Requirement:** Range resume requires HTTP 206 with matching range, else restart from byte 0; whole-file SHA-256 from verified manifest before anything else, mismatch discards.
- **Verdict:** **PASS**
- **Evidence:**
  - If `.u3-payload.partial` exists on disk with length `offset > 0`, request sends `Range: bytes={offset}-` (`crates/core/src/update_fetch.rs:424-433, 584-590`).
  - On HTTP 206, `content_range_matches` validates `bytes {start}-{end}/{total}` with `start == offset`. If range is mismatched, partial file is truncated, `force_full = true`, and download restarts from byte 0 (`crates/core/src/update_fetch.rs:474-493, 781-798`).
  - On HTTP 200 (server ignored Range), `replace = true` truncates file and writes from byte 0 (`crates/core/src/update_fetch.rs:494, 815-819`).
  - `sha256_file(&partial)` computes SHA-256 of completed archive. If `actual != expected_hash`, `discard_partial(&partial)` removes the file and returns `FetchError::WholeFileMismatch` before any zip extraction is attempted (`crates/core/src/update_fetch.rs:390-394`).
  - Verified by tests:
    - `range_206_completes_a_partial` (`update_fetch_tests.rs:838-863`): 4-byte partial resumes with `Range: bytes=4-` on HTTP 206.
    - `range_ignored_restarts_from_byte_zero` (`update_fetch_tests.rs:865-910`): Partial file truncated and rewritten when server answers 200.
    - `whole_file_hash_mismatch_discards` (`update_fetch_tests.rs:912-939`): Mismatched archive hash discards partial file and aborts before extraction.

### Rule 10: Per-File Verification & Exact Set Bidirectional Matching
- **Requirement:** After extraction, EVERY file verified against manifest entries (path, SHA-256, size); extracted set must match manifest exactly (archive file missing from manifest refuses, manifest path missing from archive refuses).
- **Verdict:** **PASS**
- **Evidence:**
  - `place_members` verifies:
    1. Bidirectional set equivalence: `from_zip.keys()` matches `from_manifest.keys()`. Archive member not in manifest returns `FetchError::ExtraMember`; manifest path not in archive returns `FetchError::MissingMember` (`crates/core/src/update_fetch.rs:1035-1044`).
    2. Per-file hash and size check: each file's SHA-256 and byte length are computed and compared to manifest entries. On mismatch, all written files are purged and `FetchError::MemberMismatch` is returned (`crates/core/src/update_fetch.rs:1046-1054`).
    3. Path traversal defense: `safe_relative` rejects empty paths, leading slashes, backslashes, and parent-directory components (`..`) (`crates/core/src/update_fetch.rs:1080-1095`).
    4. Successful writes call `file.sync_all()` for durable NTFS write before adding to `VerifiedFile` list.
  - Verified by tests:
    - `per_file_hash_or_size_mismatch_refuses_the_handoff` (`update_fetch_tests.rs:941-972`)
    - `per_file_size_mismatch_refuses_the_handoff` (`update_fetch_tests.rs:974-1003`)
    - `extracted_file_missing_from_the_manifest_refuses_the_handoff` (`update_fetch_tests.rs:1005-1041`)
    - `manifest_path_missing_from_the_archive_refuses_the_handoff` (`update_fetch_tests.rs:1043-1076`)

### Rule 11: Scope Boundary: Staging, Swap and Rollback Exclusion (Unit U4)
- **Requirement:** Staging, swap and rollback are Unit U4 and must be absent from this unit.
- **Verdict:** **PASS**
- **Evidence:**
  - Code inspection confirms `update_fetch.rs` produces only `VerifiedPayload` containing extracted `VerifiedFile` entries in `dest_dir`.
  - Zero journal entries, redb transactions, executable self-rename (`udm.exe` -> `udm.exe.old`), trampoline invocations (`udm-updater-helper.exe`), or rollback logic are implemented.
  - Doc comments explicitly delineate boundary: *"Staging, swap, and rollback are unit U4 and are not implemented here"* (`crates/core/src/update_fetch.rs:18-19`).

### Rule 12: Zero Polling & Background Activity
- **Requirement:** No polling or background behaviour.
- **Verdict:** **PASS**
- **Evidence:**
  - `FetchSession` exposes only passive asynchronous methods (`fetch`, `open`, `with_tls`).
  - No background tokio tasks, threads, timers, or cron schedules are created.
  - Zero sockets are opened until `FetchSession::fetch` is explicitly invoked by caller.

---

## 4. Independent Verification Probes (`scratch/u3_probe`)

Darius executed an independent verification probe binary compiled against `crates/core` to independently probe type boundaries and invariants:

| Probe ID | Target Invariant | Probed Condition | Expected Outcome | Actual Result |
|:---:|---|---|---|:---:|
| **P1** | URL Scheme Rejection | `http://`, `ftp://`, `file:///` to `Origin::new` | `Err(FetchError::NotHttps)` | **PASS** |
| **P2** | Budget & Timeout Constants | `REQUEST_TIMEOUT`, `TRANSIENT_RETRIES`, `SERVER_RETRIES`, `TRANSIENT_BACKOFF` | `30s`, `2`, `1`, `[1s, 3s]` | **PASS** |
| **P3** | OS Trust Store ClientConfig | `os_trust_config()` | Native roots loaded; ALPN h2/http1.1 | **PASS** |
| **P4** | Pin Module Purity | `TrustRoot::pinned()` | Equals compiled publisher key and pin | **PASS** |

---

## 5. Review Conclusion & Next Steps

UDM Unit U3 (Fetch Layer) is **ACCEPTED with verdict PASS**.

- Worktree `C:\projects\UDM-u3gate` is confirmed clean at head `7d04f4c811501613c77632d8fb4a3619b64f6e81`.
- Review artifact committed to branch `main` in `C:\projects\UDM`.
- Next sequence: Garen gateway relay to Cino. Unit U4 (staging, atomic swap, and rollback) may proceed upon owner authorization.
