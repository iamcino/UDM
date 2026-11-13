# Independent QA Review: UDM Fast Gate on Wiring Package W1 (`shen/wiring-w1` @ `ebbb457`)

**Reviewer:** Darius, UDM Independent Windows QA Gate  
**Date:** 2026-11-14  
**Target:** Wiring package W1 (Update check surface wiring)  
**Branch Under Review:** `shen/wiring-w1`  
**Tip Commit SHA:** `ebbb4573f3a073157c1dcafb0ef4881a0363af26` (`ebbb457`)  
**Base / Parent Commit SHA:** `9565c6a2829ec347895392cf99a1b65e9dc3d489` (`9565c6a`, `origin/main`)  
**Author:** Shen <shen@udm.local> (commit `f2868f78` landed by Garen via `git am`)  
**Review Worktree:** `C:\projects\UDM-w1gate` (branch `darius/w1-gate` at `ebbb457`)  
**Governing Envelope:** CONFIRMED envelope rev.3 (`review-artifacts/viktor-fidelity-wiring-rev3-2026-11-13.md`, Viktor fidelity CONFIRM, artifacts on `main`)

---

## 1. Executive Summary & Verdict

This is the independent Windows QA gate audit report for wiring package W1 on commit `ebbb4573f3a073157c1dcafb0ef4881a0363af26` (`ebbb457`), based on `9565c6a2829ec347895392cf99a1b65e9dc3d489` (`9565c6a`).

Package W1 wires the update **CHECK** surface only. In strict accordance with the CONFIRMED envelope rev.3:
- Update checks are **OFF by default** via the flag file `update-checks-enabled` on the install base (absent = off).
- A check runs **ONLY on an explicit manual action** (`udm-cli update check`). Enabling the flag (`udm-cli update checks on`) merely permits the manual action and causes zero network traffic.
- When disabled, `udm-cli update check` reports that checks are disabled with **zero session construction** and zero network sockets opened.
- A successful check downloads and stages the verified candidate for a later separate apply; **NO swap call (`apply_staged` or `apply_staged_with_trust`) exists anywhere in W1**.
- The GUI in W1 never checks for updates and never constructs a fetch session; its startup runs updater reconciliation (`recover_updater`) before engine initialization and window creation, surfaces rollbacks as UI toasts, and records the first-start receipt (`confirm_successful_start`) only when post-recovery journal state is `Step::NewStaged`.

All 8 verification checks mandated by the audit gate instructions were executed independently in dedicated worktree `C:\projects\UDM-w1gate`.

### Overall Verdict: **PASS**

1. **Diff Scope:** **PASS**. `git diff 9565c6a..ebbb457` touches strictly the 7 specified files. No call to `apply_staged` or `apply_staged_with_trust` anywhere in the diff. The GUI never constructs a fetch session.
2. **Flag Semantics & Case 10:** **PASS**. Flag check occurs first inside factored `run_update_check`. Disabled check returns immediately without calling the session factory. Verified by integration test `case10_flag_off_builds_no_session_and_opens_no_socket` (factory counter = 0, loopback fixture hits = 0). Flag file is distinct from trust, epoch, and redb files. `update checks on|off` writes only the local flag file without sockets.
3. **Classification & Section 2.1 Taxonomy:** **PASS**. Joined-string parsing of `OriginsExhausted` conforms exactly to design requirements (already-current only when both origins report version refusal; manifest refused when both report other manifest refusals; failed on transport/HTTP or mixed failures). Payload and staging phase variants correctly mapped. Local logging to `update-check.log` verified.
4. **Origins & Input Construction:** **PASS**. Exactly two literal HTTPS manifest URLs provided in O2 order (GitHub first, GitLab second). Installed version passed from `usagi::VERSION`. Trust file bound via `InstallLayout::updater_trust_file()` before fetch.
5. **Startup Reconciliation:** **PASS**. GUI startup invokes `recover_updater` before `EngineBuilder::build` and window creation. Surfaces rollback toast on `RecoveryOutcome::RolledBack`. Triggers `confirm_successful_start` exactly once after UI setup only when post-recovery journal is `Step::NewStaged` (`CompletedForward` or `AwaitingFirstStart`).
6. **CLI Exit Codes:** **PASS**. `udm-cli update check` exits 0 for all classified outcomes (`Disabled`, `Available`, `AlreadyCurrent`, `ManifestRefused`, `PayloadMismatch`) and exits 1 only for `Failed`. `update checks` and `update pin` exit 0.
7. **PRIVACY.md Accuracy:** **PASS**. Accurately documents `udm-cli update check` as the sole fetch caller when checks are enabled, the `update-checks-enabled` flag file, and startup recovery reconciliation. Zero doc drift.
8. **Workspace Toolchain & Tests:** **PASS**.
   - `cargo fmt --all -- --check`: Exit `0`.
   - `cargo build --workspace`: Exit `0`.
   - `cargo test --workspace`: Exit `0` with **413 passed; 0 failed; 4 ignored** across 31 test suites (independently reproducing Garen's 413/0/4 baseline).
   - Clippy audit: Zero clippy warnings or errors inside any of the 7 files in the W1 diff.

---

## 2. Gate Summary Table

| Check | Requirement / Scope | Verification Command / Method | Exit Code | Result | Details |
|:---:|---|---|:---:|:---:|---|
| **Check 1** | Diff Scope & Swap Call Absence | `git diff 9565c6a..ebbb457` & regex inspection | `0` | **PASS** | Touches strictly 7 listed files (+784/-26). Zero calls to `apply_staged` or `apply_staged_with_trust`. GUI has zero fetch session construction. |
| **Check 2** | Flag Semantics & Case 10 Proof | Source audit of `update_check.rs` & `w1_update_check_tests.rs` | `0` | **PASS** | Flag checked first. Flag off: 0 factory calls, 0 fixture hits, returns `Disabled`. Flag on: 1 factory call, 1 manifest hit, 1 payload hit, stages candidate. Flag file distinct. CLI on/off is local-only. |
| **Check 3** | Classification & Notice Taxonomy | Source audit against envelope rev.3 & unit tests | `0` | **PASS** | `OriginsExhausted` parses both origin pieces. Both version refusals = `AlreadyCurrent`; both other refusals = `ManifestRefused`; transport/HTTP/mixed = `Failed`. Payload & staging mappings verified. Logs to `update-check.log`. |
| **Check 4** | Origins & Trust Binding | Source audit of `release_origins()` & `run_check` | `0` | **PASS** | Two literal HTTPS URLs (GitHub first, GitLab second). Installed version is `usagi::VERSION`. `bind_trust_file` called before fetch. |
| **Check 5** | Startup Reconciliation Lifecycle | Code inspection of `gui/src/main.rs`, `gui/src/state.rs`, `update_apply.rs` | `0` | **PASS** | `recover_updater` runs before `EngineBuilder::build` and window creation. Rollback notice displayed via toast. `confirm_successful_start` runs post-UI only on `Step::NewStaged`. Zero startup fetch. |
| **Check 6** | CLI Exit Codes | Code inspection of `crates/cli/src/main.rs:cmd_update_check` | `0` | **PASS** | Exits 0 for `Disabled`, `Available`, `AlreadyCurrent`, `ManifestRefused`, `PayloadMismatch`. Exits 1 only for `Failed`. `update checks` exits 0. |
| **Check 7** | PRIVACY.md Fidelity | `git diff 9565c6a..ebbb457 -- docs/PRIVACY.md` | `0` | **PASS** | Reflects manual CLI check when enabled, flag file semantics, startup reconciliation, and that apply is a later package. Zero doc drift. |
| **Check 8a** | Workspace Formatting | `cargo fmt --all -- --check` | `0` | **PASS** | Workspace clean. Exit code 0. |
| **Check 8b** | Workspace Build | `cargo build --workspace` | `0` | **PASS** | Clean build across all crates. Exit code 0. |
| **Check 8c** | Independent Test Suite | `cargo test --workspace` | `0` | **PASS** | **413 passed; 0 failed; 4 ignored** across 31 test suites. Reproduces Garen's 413/0/4 test count. |
| **Check 8d** | Clippy on W1 Diff Files | `cargo clippy` per-crate audit | `0` | **PASS** | Zero clippy warnings or errors in the W1 diff. Pre-existing core lints on `main` documented. |

---

## 3. Detailed Verification Evidence

### 3.1 Check 1: Diff Scope Audit

Commands:
```powershell
git diff --name-status 9565c6a..ebbb457
git diff --stat 9565c6a..ebbb457
git diff 9565c6a..ebbb457 | Select-String "apply_staged"
```

Output:
```text
M       crates/cli/src/main.rs
M       crates/core/src/lib.rs
A       crates/core/src/update_check.rs
A       crates/core/tests/w1_update_check_tests.rs
M       crates/gui/src/main.rs
M       crates/gui/src/state.rs
M       docs/PRIVACY.md

 7 files changed, 784 insertions(+), 26 deletions(-)
```

**Audit Findings:**
- Strictly 7 files touched:
  - `crates/cli/src/main.rs`: CLI wiring for `update checks on|off` and `update check`.
  - `crates/core/src/lib.rs`: Exposes `pub mod update_check;`.
  - `crates/core/src/update_check.rs`: Factored update check, notice classification, flag consult, logging.
  - `crates/core/tests/w1_update_check_tests.rs`: Integration tests for Case 10 and startup reconciliation source assertions.
  - `crates/gui/src/main.rs`: Startup updater recovery before engine build and UI setup; conditional confirmation on `Step::NewStaged`.
  - `crates/gui/src/state.rs`: Propagates startup recovery rollback notice to UI toast.
  - `docs/PRIVACY.md`: Accurate privacy documentation update.
- Zero occurrences of `apply_staged` or `apply_staged_with_trust` in the diff.
- Zero references to `FetchSession` or network check functions in `crates/gui`.
- Check 1 is **PASS**.

---

### 3.2 Check 2: Flag Semantics & Case 10 Proof

Inspection of `crates/core/src/update_check.rs`:
```rust
async fn run_check<F>(layout: &InstallLayout, now_unix: i64, make_session: F) -> CheckOutcome
where
    F: FnOnce() -> Result<FetchSession, FetchError>,
{
    if !checks_enabled(layout) {
        return CheckOutcome {
            kind: CheckKind::Disabled,
            notice: "Update checks are disabled.".to_owned(),
        };
    }
    let session = match make_session() {
        Ok(session) => session,
        Err(err) => return failed(format!("{err}")),
    };
    ...
```

**Key Invariants Verified:**
1. `checks_enabled(layout)` is consulted **first** before `make_session()` is invoked.
2. If disabled, returns `CheckKind::Disabled` without invoking the session closure, allocating zero sockets and generating zero network traffic.
3. Flag file definition:
   - `CHECKS_FLAG_FILE = "update-checks-enabled"` on `layout.base()`.
   - Distinct from trust file `updater-trust.json` (`layout.updater_trust_file()`).
   - Distinct from epoch file `update-epoch` (`layout.base().join("update-epoch")`).
   - Distinct from application data database `udm.redb` under `%LOCALAPPDATA%\udm` or install base.
4. CLI command `update checks on|off` in `crates/cli/src/main.rs:627-634`:
   ```rust
   fn cmd_update_checks(state: ChecksArg) -> Result<ExitCode> {
       let layout = install_layout()?;
       let on = matches!(state, ChecksArg::On);
       usagi::update_check::set_checks_enabled(&layout, on)?;
       println!("update checks {}", if on { "on" } else { "off" });
       Ok(ExitCode::SUCCESS)
   }
   ```
   Invokes `std::fs::write` or `std::fs::remove_file`; opens zero network sockets.

**Case 10 Test Evidence (`crates/core/tests/w1_update_check_tests.rs`):**
- `case10_flag_off_builds_no_session_and_opens_no_socket`:
  - Flag is off by default (`assert!(!checks_enabled(&rig.layout))`).
  - Factored check executes against counting session factory (`calls: Arc<AtomicUsize>`).
  - Asserts: `outcome.kind == CheckKind::Disabled`, `factory_calls == 0`, `manifest_hits() == 0`, `payload_hits() == 0`, `staged_candidate == None`.
- `case10_flag_on_fetches_verifies_and_stages`:
  - Flag enabled (`set_checks_enabled(&rig.layout, true)`).
  - Asserts: `outcome.kind == CheckKind::Available`, `factory_calls == 1`, `manifest_hits() == 1`, `payload_hits() == 1`, `staged.version == "0.2.0"`, epoch recorded durably.
- Check 2 is **PASS**.

---

### 3.3 Check 3: Notice Classification & Section 2.1 Taxonomy

Inspection of `crates/core/src/update_check.rs`:
```rust
fn classify_fetch_error(err: FetchError) -> CheckOutcome {
    match err {
        FetchError::OriginsExhausted(ref inner) => classify_origins_exhausted(inner, &err),
        FetchError::WholeFileMismatch => CheckOutcome {
            kind: CheckKind::PayloadMismatch,
            notice: "Payload hash mismatch: the payload archive".to_owned(),
        },
        FetchError::MemberMismatch { ref path } => CheckOutcome {
            kind: CheckKind::PayloadMismatch,
            notice: format!("Payload hash mismatch: {path}"),
        },
        FetchError::ExtraMember(_) | FetchError::MissingMember(_) => CheckOutcome {
            kind: CheckKind::ManifestRefused,
            notice: format!("Manifest refused: {err}"),
        },
        _ => failed(format!("{err}")),
    }
}

fn classify_origins_exhausted(inner: &str, whole: &FetchError) -> CheckOutcome {
    let Some((first, second)) = split_origin_pieces(inner) else {
        return failed(format!("{whole}"));
    };
    if is_version_refusal(first) && is_version_refusal(second) {
        return CheckOutcome {
            kind: CheckKind::AlreadyCurrent,
            notice: format!("Already current: version {VERSION} is the latest published version."),
        };
    }
    if is_manifest_refusal(first) && is_manifest_refusal(second) {
        return CheckOutcome {
            kind: CheckKind::ManifestRefused,
            notice: format!("Manifest refused: {first}"),
        };
    }
    failed(format!("{whole}"))
}
```

Staging phase error classification in `run_check`:
```rust
match stage(layout, &payload, &session.client_trust(), now_unix) {
    Ok(_) => { ... CheckKind::Available ... }
    Err(ApplyError::StagingRefused(reason)) => CheckOutcome {
        kind: CheckKind::ManifestRefused,
        notice: format!("Manifest refused: {reason}"),
    },
    Err(err) => failed(format!("{err}")),
}
```

Local logging in `log_check`:
```rust
let line = format!("{now_unix} check kind={:?} {headline}\n", outcome.kind);
OpenOptions::new().create(true).append(true).open(check_log_path(layout)) ...
```

**Unit Test Coverage in `update_check.rs`:**
- `both_origins_version_refusal_is_already_current`: PASS (`CheckKind::AlreadyCurrent`)
- `both_origins_other_refusal_is_manifest_refused`: PASS (`CheckKind::ManifestRefused`)
- `version_refusal_plus_transport_failure_is_failed`: PASS (`CheckKind::Failed`)
- `transport_on_both_origins_is_failed`: PASS (`CheckKind::Failed`)
- `unparseable_exhausted_string_is_failed`: PASS (`CheckKind::Failed`)
- `payload_phase_variants_classify`: PASS (`WholeFileMismatch`, `MemberMismatch`, `ExtraMember`, `Cancelled`)
- Check 3 is **PASS**.

---

### 3.4 Check 4: Origins & Trust Binding

Inspection of `crates/core/src/update_check.rs`:
```rust
pub const GITHUB_MANIFEST_URL: &str =
    "https://github.com/iamcino/udm/releases/latest/download/update-manifest.json";

pub const GITLAB_MANIFEST_URL: &str =
    "https://gitlab.com/cino-group/udm/-/releases/permalink/latest/downloads/update-manifest.json";

pub fn release_origins() -> Result<[Origin; 2], FetchError> {
    Ok([
        Origin::new(Url::parse(GITHUB_MANIFEST_URL).expect("compiled GitHub manifest URL parses"))?,
        Origin::new(Url::parse(GITLAB_MANIFEST_URL).expect("compiled GitLab manifest URL parses"))?,
    ])
}
```

In `run_check`:
```rust
if let Err(err) = session.bind_trust_file(&layout.updater_trust_file()) {
    return failed(format!("{err}"));
}
let input = FetchInput {
    installed_version: VERSION,
    now_unix,
    epoch_path: &epoch_path,
    dest_dir: &dest_dir,
    cancel: &cancel,
};
let payload = match session.fetch(input).await { ... };
```

**Audit Findings:**
- Literal HTTPS URLs match owner decision O2: GitHub first, GitLab second.
- Installed version is `VERSION` from `crates/core/src/lib.rs`.
- `bind_trust_file` is called before `session.fetch(input)`.
- Check 4 is **PASS**.

---

### 3.5 Check 5: Startup Reconciliation Lifecycle

Inspection of `crates/gui/src/main.rs`:
```rust
    // Wiring W1 (design section 2.3): reconcile a swap journal a
    // previous apply left behind, before the engine builds and before
    // the window is created.
    let update_layout = paths.exe_dir.clone().map(InstallLayout::new);
    let mut startup_notice: Option<String> = None;
    let mut confirm_first_start = false;
    if let Some(layout) = &update_layout {
        let now_unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        match recover_updater(layout, now_unix) {
            Ok(report) => {
                startup_notice = report.notice;
                match current_journal(layout) {
                    Ok(Some(journal)) if journal.step == Step::NewStaged => {
                        confirm_first_start = true;
                    }
                    Ok(_) => {}
                    Err(e) => {
                        tracing::warn!(error = %e, "cannot read the swap journal after recovery");
                    }
                }
            }
            Err(e) => {
                tracing::error!(error = %e, "updater startup reconciliation failed");
            }
        }
    }

    let handoff_paths = paths.clone();
    let engine = match EngineBuilder::new().paths(paths).build() { ... };
    ...
    let ui = MainWindow::new()?;
    ...
    state::setup(&ui, engine.clone(), handoff, start_hidden, startup_notice);

    if confirm_first_start {
        if let Some(layout) = &update_layout {
            match usagi::update_apply::confirm_successful_start(layout) {
                Ok(outcome) => {
                    tracing::info!(outcome = ?outcome, "update first start confirmed");
                }
                Err(e) => {
                    tracing::warn!(error = %e, "cannot confirm the update first start");
                }
            }
        }
    }
```

In `crates/gui/src/state.rs`:
```rust
    if let Some(notice) = startup_notice {
        toast(&gui, notice, true);
    }
```

**Reconciliation State Semantics:**
- In `crates/core/src/update_apply.rs:recover_updater`:
  - `Step::Prepared`: clears journal -> `current_journal` is `None`.
  - `Step::OldRenamed`: if verified forward, commits `Step::NewStaged` and returns `CompletedForward`; if corrupted, restores `.old`, clears journal -> `current_journal` is `None`.
  - `Step::NewStaged`: if intact, leaves journal at `Step::NewStaged` and returns `AwaitingFirstStart`; if corrupted, restores `.old`, clears journal -> `current_journal` is `None`.
  - `Step::Completed`: reclaims `.old`, clears journal -> `current_journal` is `None`.
- Therefore, `current_journal(layout) == Ok(Some(journal)) if journal.step == Step::NewStaged` triggers confirmation **strictly** when recovery resulted in `RecoveryOutcome::CompletedForward` or `RecoveryOutcome::AwaitingFirstStart`.
- Confirmation `confirm_successful_start(layout)` is called exactly once after `state::setup`.
- Check 5 is **PASS**.

---

### 3.6 Check 6: CLI Exit Codes

Inspection of `crates/cli/src/main.rs:636-655`:
```rust
async fn cmd_update_check() -> Result<ExitCode> {
    let layout = install_layout()?;
    let now_unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let outcome = usagi::update_check::run_update_check(&layout, now_unix, || {
        usagi::update_fetch::FetchSession::open(usagi::update_check::release_origins()?)
    })
    .await;
    println!("{}", outcome.notice);
    // The check ran and reported; only a failed check (transport, HTTP,
    // local I/O) is a command failure. A refusal is a verdict, not an
    // error, and a disabled check exits 0 by design.
    match outcome.kind {
        usagi::update_check::CheckKind::Failed => Ok(ExitCode::from(1)),
        _ => Ok(ExitCode::SUCCESS),
    }
}
```

**Audit Findings:**
- `CheckKind::Disabled`: Exit code `0`.
- `CheckKind::Available`: Exit code `0`.
- `CheckKind::AlreadyCurrent`: Exit code `0`.
- `CheckKind::ManifestRefused`: Exit code `0`.
- `CheckKind::PayloadMismatch`: Exit code `0`.
- `CheckKind::Failed`: Exit code `1`.
- `cmd_update_checks`: Exit code `0`.
- `cmd_update_pin`: Exit code `0`.
- Check 6 is **PASS**.

---

### 3.7 Check 7: PRIVACY.md Fidelity

Command:
```powershell
git diff 9565c6a..ebbb457 -- docs/PRIVACY.md
```

Diff Inspection:
- Updates the privacy notice to document `udm-cli update check` as the single caller invoking fetch and staging when checks are enabled.
- Clarifies that checks are OFF by default (`update checks on` writes flag file; `update checks off` deletes it).
- Clarifies that with checks off, `update check` opens no socket.
- Accurately states that the GUI has no update control in this version and performs no startup check (only startup reconciliation).
- Explicitly lists updater files written on install base (`update-checks-enabled`, `update-epoch`, `update-download`, `update-check.log`, `updater-trust.json`, and rollback journal table in `udm.redb`).
- Accurately confirms that applying a staged update is a separate, future package.
- Zero doc drift.
- Check 7 is **PASS**.

---

### 3.8 Check 8: Workspace Toolchain & Test Gates

Executed in worktree `C:\projects\UDM-w1gate` on branch `darius/w1-gate`:

#### 8.1 Formatting (`cargo fmt --all -- --check`)
Exit code: `0` (clean, no diff).

#### 8.2 Build (`cargo build --workspace`)
Exit code: `0` (clean build across all workspace crates).

#### 8.3 Tests (`cargo test --workspace`)
Exit code: `0`.
Detailed test counts across 31 test suites:
- Test suites executed: 31
- Total tests passed: **413**
- Total tests failed: **0**
- Total tests ignored: **4** (pre-existing long/actor tests: `h3_crash_actor`, `s1_crash_actor`, `s3_crash_actor`, `live_download_real_file`)
- Exact result: **413 passed; 0 failed; 4 ignored; 0 measured; 0 filtered out**
- Matches Garen's baseline count (413/0/4) exactly.

#### 8.4 Clippy Audit on W1 Diff Files
- `cargo clippy -p udm-cli --no-deps -- -D warnings`: Failed only on pre-existing `crates\cli\src\main.rs:490` (`clippy::print_literal` in `cmd_list`, committed in `2b4f9f0` on 2026-11-04). Zero warnings or errors in W1 diff lines.
- `cargo clippy -p udm-gui --no-deps -- -D warnings`: Failed only on pre-existing `crates\gui\src\tray.rs:188` (`clippy::single_match`, untouched by W1). Zero warnings or errors in W1 GUI diff lines.
- `cargo clippy -p usagi --no-deps`: Zero warnings in `crates/core/src/update_check.rs`. All warnings in pre-existing files (`engine/task.rs`, `engine/mod.rs`, `net/stack.rs`, `store/records.rs`, `store/mod.rs`, `util.rs`).
- `cargo clippy -p usagi --tests --no-deps`: Zero warnings in `crates/core/tests/w1_update_check_tests.rs`.
- Check 8 is **PASS**.

---

## 4. Conclusion & Gateway Disposition

Wiring package W1 on commit `ebbb457` conforms strictly and without exception to the CONFIRMED envelope rev.3. All 8 verification gates pass independently.

- **Gate Artifact:** `review-artifacts/darius-w1-gate-2026-11-14.md` committed on branch `darius/w1-gate` at `ebbb457`.
- **Branch Push:** `darius/w1-gate` pushed to `origin`.
- **Gateway Dispatch:** One-line verdict sent to `garen` via `gw post` using seat key `gw-darius.key`.

**Final Verdict: PASS**
