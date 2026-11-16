# UDM W2 Gate Verdict — DARIUS

- **Verdict:** **W2-GATE-PASS**
- **Subject:** branch `yumi/wiring-w2` at tip `ea779b7b6fc15b5cf90069cc1bbaa829a6c4ace7` (`iamcino/udm-private`)
- **Base:** `825b5b9` (`main`)
- **Worktree:** `C:\projects\UDM-w2gate` on branch `darius/w2-gate`
- **Reviewer:** Darius (independent QA; not the author)

## Per-check results

### 1. Provenance — PASS
- `git rev-parse HEAD` -> `ea779b7b6fc15b5cf90069cc1bbaa829a6c4ace7` (exit 0).
- `git merge-base --is-ancestor 825b5b9 HEAD` -> exit 0.
- `git log --oneline 825b5b9..HEAD`:
  - `ea779b7` fix(updater): W2 helper_fallback gate - observer waits on the helper log, not the journal DB
  - `1bfb2f2` feat(updater): wiring W2 item 8 - trampoline helper for refused swaps
  - `8287afd` test(updater): W2 item 7 relaunch and first-start receipt gates
  - `9553e17` feat(cli): wiring W2 item 6 - udm-cli update apply
  - `fdd2e3e` feat(gui): wiring W2 item 5 - manual update surface in the GUI
- `git diff --name-only 825b5b9..HEAD -- crates/core/src` -> empty (0 files changed under `crates/core/src`).

### 2. Workspace gates — PASS
- `cargo fmt --check` -> exit 0.
- `cargo build --workspace --locked` -> exit 0.
- `cargo test --workspace --locked --no-default-features` -> exit 0; 440 passed, 0 failed, 4 ignored.

### 3. Helper gate (`helper_fallback`) — PASS
- Run 1: `cargo test -p udm-updater-helper --test helper_fallback --locked --no-default-features` -> exit 0 (`helper fallback: ExeRenameRefused -> helper swapped and relaunched; receipt confirmed`).
- Run 2: `cargo test -p udm-updater-helper --test helper_fallback --locked --no-default-features` -> exit 0 (`helper fallback: ExeRenameRefused -> helper swapped and relaunched; receipt confirmed`).

### 4. Envelope semantics (source-verified) — PASS
- (a) Update-checks flag file is the only switch and lives on the install base: `crates/core/src/update_check.rs` (`checks_enabled` / `set_checks_enabled` via `flag_path(layout)`). `crates/gui/src/state.rs` (`set_update_checks`, `push_settings_to_ui`) and `crates/gui/ui/app.slint` / `settings.slint` bind the checkbox directly to the flag file, never through `Settings` or `engine.update_settings`.
- (b) CLI `update apply` never fetches: `crates/cli/src/main.rs` (`cmd_update_apply`) constructs no `FetchSession` and performs no network operations.
- (c) CLI never spawns the helper: `crates/cli/src/main.rs` (`cmd_update_apply`) handles `ApplyError::ExeRenameRefused` by printing to stderr and returning `ExitCode::from(1)`, with no `spawn_helper` call anywhere in `crates/cli/`.
- (d) Helper binary takes exactly one argument, the install base: `crates/helper/src/main.rs` matches `(args.next(), args.next())` against `(Some(base), None)` (exiting with code 2 otherwise); `crates/core/src/update_apply.rs` (`spawn_helper`) passes `.arg(layout.base())`.
- (e) Swap goes through `apply_staged_with_trust`: verified in `crates/cli/src/main.rs` (`cmd_update_apply`), `crates/gui/src/state.rs` (`apply_update`), and `crates/helper/src/main.rs` (`main`).
- (f) At GUI startup `recover_updater` runs before `EngineBuilder::new().paths(paths).build()` (`crates/gui/src/main.rs`), and `confirm_successful_start` runs after `state::setup` only when `confirm_first_start` is true (`current_journal(layout)` returned `Ok(Some(journal)) if journal.step == Step::NewStaged`).

### 5. Invariants — PASS
- `SCHEMA_VERSION` in `crates/core/src/store/mod.rs` remains `2`.
- No telemetry added (`no_telemetry` test passed in workspace test run).
- Only network surface for updates is `usagi::update_check::release_origins()` (the two manifest origins from W1), invoked only from `cmd_update_check` (`crates/cli/src/main.rs`) and `run_check_blocking` behind `on_update_check_clicked` (`crates/gui/src/state.rs`).
- No startup, scheduled, or polling update traffic exists in this branch.

### 6. Slint discipline — PASS
- `powershell -ExecutionPolicy Bypass -File packaging/regenerate-slint.ps1` -> exit 0.
- `git diff --ignore-cr-at-eol --stat crates/gui/src/slint_generated.rs` -> empty (no semantic diff; only CRLF vs LF line endings from Windows checkout, restored via `git checkout -- crates/gui/src/slint_generated.rs`).
- `git log --stat 825b5b9..HEAD -- crates/gui/ui/ crates/gui/src/slint_generated.rs` confirms `crates/gui/src/slint_generated.rs` was regenerated and committed together with `app.slint`, `views/about.slint`, and `views/settings.slint` in `fdd2e3e`.

### 7. Docs truthfulness — PASS
- `docs/PRIVACY.md` describes manual update checks only (`udm-cli update check` and GUI Check for Updates button, off by default via `update-checks-enabled` on the install base), explicit Apply (`udm-cli update apply` and GUI Apply Update button), and the per-user `udm-updater-helper.exe` trampoline, with no automatic-check, polling, or background timer claims.
- `crates/gui/ui/views/about.slint`, `crates/gui/ui/views/settings.slint`, and `crates/gui/src/i18n.rs` consistently state off-by-default manual checks and explicit Apply only.

### 8. Fix-commit scope — PASS
- `git show --stat ea779b7` -> only `crates/helper/tests/helper_fallback.rs` modified (`1 file changed, 37 insertions(+), 17 deletions(-)`).
