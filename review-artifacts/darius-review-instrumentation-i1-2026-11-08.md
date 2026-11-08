# Darius Independent QA Review: Instrumentation Slice I1 (`4309f35`)

**Date**: 2026-11-08  
**Reviewer**: Darius (Windows Native QA & Review Gate — The Final Gatekeeper)  
**Authority**: Cino's accepted instrumentation design (`0b7fd74`) & morning owner decisions (`4e7b2fd`), relayed by Garen.  
**Target Under Review**: Branch `viktor/instrumentation-i1`, claim `1f1267d`, implementation `4309f35` (`test(core): add the dev-only rustls harness for instrumentation I1`), base `main` `4e7b2fd`.  
**Files Changed (Diff against `4e7b2fd`)**:
- `Cargo.lock` (+60 lines)
- `crates/core/Cargo.toml` (+4 lines)
- `crates/core/tests/common/dev_tls.rs` (+243 lines, new file)
- `crates/core/tests/common/mod.rs` (+5 lines, new file)
- `crates/core/tests/dev_tls_harness.rs` (+237 lines, new file)
- `note_for_agents.md` (+14 lines)  
Total: 6 files changed, 563 insertions(+), 0 deletions(-).  
**Environment**: Native Windows 11 Pro (`x86_64-pc-windows-msvc`, `rustc 1.99.1`, MSVC toolchain, Win32 API, NTFS).  
**Overall Verdict**: **ALL PASS (4/4 Gates PASS; Zero FAIL, Zero Open Findings)**.

---

## 1. Executive Summary & Verdict

Darius has conducted a comprehensive, independent Windows native QA review of Viktor's instrumentation slice I1 on branch `viktor/instrumentation-i1` (claim commit `1f1267d`, implementation commit `4309f35`, base `main` `4e7b2fd`).

Slice I1 establishes the dev-only TLS harness foundation mandated by Section 7 and Section 9 of the accepted instrumentation design (`0b7fd74`). It enables future test verification of H1/H2/H3 connection pooling and counting without ever polluting or weakening production TLS trust.

All 4 review gates have been evaluated on native Windows with 100% pass rates:
1. **Scope & Isolation**: Diff touches strictly the 6 expected files. Zero production `.rs` files were modified, and only `[dev-dependencies]` were added to `crates/core/Cargo.toml`.
2. **Security Invariant**: Test trust is strictly confined to the in-memory test process. The harness client completes the handshake and receives `HARNESS_MARKER`; production `Http12Client` immediately fails with `Error::Connect` due to certificate rejection. Neither `tls::client_config`, `Http12Client::new`, nor `H3Pool::new` contain any test CA references, and no code writes to OS or user trust stores.
3. **Release Binaries Audit**: Fresh release builds of `udm.exe` and `udm-cli.exe` were compiled and scanned at byte level. Zero `HarnessCa`, `rcgen`, `yasna`, or test harness strings exist in the release binaries.
4. **Suite Health**: Both `cargo test -p udm-core --locked --offline` (129 passed, 1 ignored) and `cargo test --workspace --locked --offline` (131 passed, 1 ignored) are fully green.

### Gate Scorecard

| Gate | Category | Requirement / Verification Target | Result | Evidence Summary |
|---|---|---|:---:|---|
| **A** | **Scope & Isolation** | Diff against `4e7b2fd` touches strictly `crates/core/tests/common/mod.rs`, `crates/core/tests/common/dev_tls.rs`, `crates/core/tests/dev_tls_harness.rs`, dev-dependencies in `crates/core/Cargo.toml`, `Cargo.lock`, and `note_for_agents.md`. No production `.rs` file changed; no production dependency added. | **PASS** | `git diff --stat 4e7b2fd..4309f35` touches exactly 6 files (+563, -0). `Cargo.toml` change is strictly under `[dev-dependencies]` (`rcgen` 0.13.2, `tokio-rustls` 0.26.6). Zero production source files altered. |
| **B** | **Security Invariant** | Test TLS trust lives ONLY in dev harness. Harness client completes request; production `Http12Client` fails handshake. `HarnessCa` absent from `tls::client_config`, `Http12Client::new`, `H3Pool::new`. No code writes to OS or user trust store. | **PASS** | `dev_tls_harness` executed: harness client receives `HARNESS_MARKER`, production `Http12Client` fails with `Error::Connect`. Direct check confirms certificate rejection on `use_rustls_tls` and `tls::client_config`. Full recursive scan of `crates/core/src` found 0 instances of `HarnessCa`. Zero disk, registry, or Win32 CryptoAPI trust modifications. |
| **C** | **Release Binaries Audit** | Fresh release build of `udm.exe` and `udm-cli.exe` contains zero harness CA material, zero rcgen artifacts, and zero test-trust strings. | **PASS** | Built via `cargo build --release --locked --offline`. Exhaustive binary byte scan of `udm.exe` (23,937,536 B, SHA-256 `D5352FF9...`) and `udm-cli.exe` (9,209,856 B, SHA-256 `EA702458...`) confirmed 0 occurrences of `HarnessCa`, `UDM dev harness CA`, `udm-harness-ok`, `rcgen`, `dev_tls`, `yasna`, and `deranged`. |
| **D** | **Suite Health** | `cargo test -p udm-core` and `cargo test --workspace`, both `--locked --offline`, must be green matching reported numbers (129+1 and 131+1). | **PASS** | `cargo test -p udm-core --locked --offline`: 129 passed, 0 failed, 1 ignored (`campaign_actor`), exit 0. `cargo test --workspace --locked --offline`: 131 passed, 0 failed, 1 ignored (`campaign_actor`), exit 0. |

---

## 2. In-Depth Gate Verification & Evidence

### 2.1. Gate A: Scope and Dependency Isolation (PASS)

- **Diff Audit against `4e7b2fd`**:
  `git diff --stat 4e7b2fd..4309f35` confirms:
  ```text
   Cargo.lock                           |  60 +++++++++
   crates/core/Cargo.toml               |   4 +
   crates/core/tests/common/dev_tls.rs  | 243 +++++++++++++++++++++++++++++++++++
   crates/core/tests/common/mod.rs      |   5 +
   crates/core/tests/dev_tls_harness.rs | 237 ++++++++++++++++++++++++++++++++++
   note_for_agents.md                   |  14 ++
   6 files changed, 563 insertions(+)
  ```
  Zero files in `crates/core/src/`, `crates/cli/src/`, or `crates/gui/src/` were touched.

- **Dependency Invariant**:
  In `crates/core/Cargo.toml`:
  ```toml
  [dev-dependencies]
  tempfile = { workspace = true }
  # I1 dev harness only. These crates are not linked into `udm` or `udm-cli`.
  # `ring` matches the process crypto provider; aws-lc-rs stays out.
  rcgen = { version = "0.13.2", default-features = false, features = ["ring"] }
  tokio-rustls = { version = "0.26.6", default-features = false, features = ["ring", "tls12"] }
  ```
  - Both additions are strictly under `[dev-dependencies]`.
  - Feature selection is minimal (`default-features = false`, `ring` provider). No aws-lc-rs or NASM/CMake tooling introduced.
  - In `Cargo.lock`, the additions (`rcgen 0.13.2`, `tokio-rustls 0.26.6`, and transient dependencies `deranged`, `num-conv`, `powerfmt`, `time`, `time-core`, `yasna`) are pulled solely by dev-dependencies.

### 2.2. Gate B: Security Invariant — Dev-Only TLS Trust (PASS)

- **Test Suite Execution**:
  Executed `cargo test --test dev_tls_harness -- --nocapture`:
  ```text
  running 2 tests
  test harness_ca_type_is_absent_from_production_builders ... ok
  test production_client_rejects_harness_ca_and_harness_client_accepts_it ... ok

  test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
  ```

- **Handshake Divergence Verified**:
  - `HarnessCa` generates an ephemeral ECDSA P-256 keypair and self-signed CA in memory via `rcgen`.
  - A server certificate with SAN `127.0.0.1` is signed by this CA.
  - Loopback listener binds `127.0.0.1:0` with `TlsAcceptor` using this server cert.
  - Harness client configured with `ca.client_config()` successfully connects, sends `GET /harness`, and receives HTTP 200 containing `HARNESS_MARKER` (`udm-harness-ok`).
  - Production `Http12Client::new(&NetSettings::from_settings(&settings))` attempts connection to `https://127.0.0.1:<port>/harness` and immediately fails with `udm_core::Error::Connect`.
  - Underlying rustls rejection validated: `rustls_platform_failure` confirms `UnknownIssuer` / certificate invalid.
  - OS-root builder `udm_core::net::tls::client_config` directly tested against loopback server: confirms certificate rejection.

- **Absence of Test Trust in Production Paths**:
  - Confirmed `HarnessCa` is completely absent from:
    - `crates/core/src/net/tls.rs` (`pub fn client_config`)
    - `crates/core/src/net/http12.rs` (`pub fn new`)
    - `crates/core/src/net/h3.rs` (`pub fn new`)
  - Full tree audit: `git grep -i "HarnessCa" crates/` returned matches exclusively in `crates/core/tests/common/dev_tls.rs` and `crates/core/tests/dev_tls_harness.rs`.
  - Prohibited API audit: Dev harness contains zero references to `accept_invalid_certs`, `update_settings`, `CertAddEncodedCertificateToStore`, `certutil`, or any Win32 CryptoAPI functions.
  - Ephemeral lifetime: All keys and certificates live only in test heap allocations and are dropped with process termination. Zero disk writes, zero registry touches.

### 2.3. Gate C: Release Binaries Audit (PASS)

- **Compilation**:
  Executed `cargo build --release --locked --offline` from branch `viktor/instrumentation-i1`:
  - Finished in 2m 29s with exit code 0.
  - Target binaries:
    - `target/release/udm.exe`: 23,937,536 bytes (SHA-256 `D5352FF9D9FA34C5910CBD3E47D5C7B7BB2B1AFA47B643550996C60A8872A04E`)
    - `target/release/udm-cli.exe`: 9,209,856 bytes (SHA-256 `EA70245811FD2A92E3D395A6AFEF949B249BFA049CA93FFE4310D8F4C17DC409`)

- **Binary String & Symbol Scan**:
  Automated byte scan executed across ASCII, UTF-8, and UTF-16 representations of both release binaries:
  ```text
  Scanning udm.exe (23937536 bytes)...
    [PASS] HarnessCa absent in udm.exe
    [PASS] UDM dev harness CA absent in udm.exe
    [PASS] udm-harness-ok absent in udm.exe
    [PASS] rcgen absent in udm.exe
    [PASS] dev_tls absent in udm.exe
    [PASS] yasna absent in udm.exe
    [PASS] deranged absent in udm.exe
  Scanning udm-cli.exe (9209856 bytes)...
    [PASS] HarnessCa absent in udm-cli.exe
    [PASS] UDM dev harness CA absent in udm-cli.exe
    [PASS] udm-harness-ok absent in udm-cli.exe
    [PASS] rcgen absent in udm-cli.exe
    [PASS] dev_tls absent in udm-cli.exe
    [PASS] yasna absent in udm-cli.exe
    [PASS] deranged absent in udm-cli.exe

  ALL SCAN CHECKS PASSED: Zero test harness strings or rcgen artifacts found in release binaries.
  ```

### 2.4. Gate D: Suite Health (PASS)

- **Core Test Suite**:
  `cargo test -p udm-core --locked --offline`:
  - `src/lib.rs` (unittests): 93 passed, 0 failed, 1 ignored (`campaign_actor`)
  - `tests/dev_tls_harness.rs`: 2 passed, 0 failed
  - `tests/e2e_checksum.rs`: 2 passed, 0 failed
  - `tests/g2_category_routing.rs`: 10 passed, 0 failed
  - `tests/generation_fencing.rs`: 4 passed, 0 failed
  - `tests/integrity_boundaries.rs`: 9 passed, 0 failed
  - `tests/no_telemetry.rs`: 3 passed, 0 failed
  - `tests/regression_integrity.rs`: 6 passed, 0 failed
  - Doc-tests: 0
  - **Total**: 129 passed, 0 failed, 1 ignored. Exit code 0.

- **Workspace Test Suite**:
  `cargo test --workspace --locked --offline`:
  - `udm_cli`: 0 tests
  - `udm_core`: 129 passed, 0 failed, 1 ignored
  - `udm` (GUI unittests): 2 passed, 0 failed
  - Doc-tests: 0
  - **Total**: 131 passed, 0 failed, 1 ignored. Exit code 0.

---

## 3. Conclusion & Handoff

Instrumentation slice I1 (`4309f35`) cleanly satisfies all functional, architectural, and security invariants established in the accepted instrumentation design (`0b7fd74`).

- Test trust is fully isolated in dev test memory.
- Production builders and trust paths are completely untouched.
- Release binaries contain zero test CA or rcgen traces.
- All test suites pass `--locked --offline`.

**Verdict**: **ALL PASS**. Slice I1 is ready for merge into `main`. Viktor may proceed to slice I2 (H3 single-flight, `stable_id` insertion, internal H3 gauge).
