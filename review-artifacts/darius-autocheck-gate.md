# Darius Independent Gate — UDM Auto-Check Package

**Verdict: PASS**

- **Candidate:** branch `yumi/autocheck` at `79ef2bd019fd68b161c233f545f97a28231decfe`
- **Base:** `ee10c57a86b23803e4707b2c0af9b0c1f3bcdde2` (`main`)
- **Envelope:** `C:\projects\autocheck-envelope-rev3.md` (rev.3)
- **Gate worktree:** `C:\projects\UDM-acgate`, branch `darius/autocheck-gate`

---

## Per-Check Evidence

### 1. Provenance
- `git diff --stat ee10c57..79ef2bd` shows **14 files, 661+/148−**:
  - `README.md`, `README.vi.md`, `docs/PRIVACY.md`
  - `crates/cli/src/main.rs`
  - `crates/core/src/update_check.rs`, `crates/core/tests/w1_update_check_tests.rs`
  - `crates/gui/assets/tray/tray-32-update.png`
  - `crates/gui/src/{i18n,main,slint_generated,state,tray}.rs`
  - `crates/gui/ui/views/{about,settings}.slint`
- Nothing under `crates/core/src/` outside `update_check.rs` changed.
- `SCHEMA_VERSION` in `crates/core/src/store/mod.rs` remains `2`.
- No telemetry added; no automatic apply anywhere; historical files (`CHANGELOG*.md`, `review-artifacts/`) are not in the diff.

### 2. Independent Gates on Candidate Tree (`79ef2bd`)
Run sequentially (one cargo suite at a time) after stripping ReadOnly attributes:
- `cargo fmt --check`: **exit 0**
- `cargo build --workspace --locked`: **exit 0** (5m 22s)
- `cargo test --workspace --locked --no-default-features --no-fail-fast`: **exit 0**
  - **34 suites: 451 passed, 0 failed, 4 ignored**
  - Both `a9_s1_complete_unflushed_drain_without_redundant_reclaim` and `a10_s1_process_kill_recovery` passed in the full-suite run (`crates/core/tests/transport_s1.rs`: 14 passed, 0 failed, 1 ignored).
  - `crates/core/src/update_check.rs` unit tests, `w1_update_check_tests.rs` (6/6), `w2_update_apply_tests.rs` (5/5), and `udm-gui` `state::update_schedule_tests` (8/8, GUI suite 11/11) all passed.

### 3. Flag Semantics (`crates/core/src/update_check.rs`)
- `checks_enabled(layout)` (L81–86): reads `CHECKS_FLAG_FILE`; absent file (`Err(_)`) resolves `true` (ON); present file with `content.trim() == "off"` resolves `false` (OFF); any other content resolves `true` (ON).
- `set_checks_enabled(layout, false)` (L92–99): writes `b"off\n"` (never deletes). `set_checks_enabled(layout, true)` writes `b"on\n"`.
- `run_update_check` → `run_check` (L196–205): reads `checks_enabled(layout)` once at start; resolved OFF returns `CheckKind::Disabled` before `make_session()` is ever called.

### 4. Scheduler (`crates/gui/src/state.rs`)
- `poll_update_checks(&gui)` is invoked directly in the 150 ms `slint::Timer` callback (`REFRESH_MS`, L539–544) alongside `tray_poll`, `repaint_guard`, and `refresh` — not inside `tray_poll` and not gated on `g.tray`.
- `UpdateSchedule` (L103–167) holds one `clock_base: Instant` and `startup_pending: bool`. `clock_base` is rewritten only at:
  1. first ready evaluation (`!self.armed`: `clock_base = now`, `startup_pending = resolved_on`),
  2. any check start (`note_check_start`: `clock_base = now`, `startup_pending = false`) in both `start_update_check` and `start_automatic_check`,
  3. runtime OFF→ON flip (`!self.last_on && resolved_on`: `clock_base = now`, `startup_pending` unchanged).
- `update_check_due` (L116–124): `resolved_on && !running && (startup_pending || now.duration_since(clock_base) >= CHECK_INTERVAL)` with `CHECK_INTERVAL = 6h`.
- `start_automatic_check` (L1938–1970) never clears `update_available` or `update_result`, and non-`Available` completions leave them untouched.
- `start_update_check` (L1820–1853) retains W2 manual behaviour (clears `update_available` and `update_result` at start; sets both on completion).
- `update_schedule_tests` (L2470–2595) includes and passes both rev.3 traces by name: `rev3_trace_i_off_then_on_after_six_hours` and `rev3_trace_ii_off_then_on_before_six_hours`.

### 5. Tray Badge (`crates/gui/src/tray.rs`, `crates/gui/src/state.rs`, asset)
- `Tray::set_update_badge(&mut self, on: bool)` exists on both the `#[cfg(windows)]` impl (L231–240) and the `#[cfg(not(windows))]` stub (L320).
- `refresh_update_badge` computes `held_candidate(g)` (`usagi::update_apply::staged_candidate(layout).ok().flatten().is_some()`) and is called at launch (L234), on every check completion (`was_running && !running` in `poll_update_checks`, L1917–1919), and after apply (L2052). `ui.set_update_available(held)` receives the same launch initialisation (L232–233).
- `crates/gui/assets/tray/tray-32-update.png` exists, is a valid 32×32 PNG, and differs from `tray-32.png` (`SHA256`: `5D07CD3485BA206129B5207D01884425203A9752229C3DC992327E72AA3ADBEB` vs `6FDCD3CA62D8F933F83F9A67DB127345E14F6B8AF25EEC5E23EDAF519CB9B87C`).

### 6. Docs and Copy
- `README.md`, `README.vi.md` (Updates section, feature table, FAQ, Known limits), and `docs/PRIVACY.md` consistently state the new policy: checks ON by default, startup + 6-hour checks while running, signed manifest fetched from the two release hosts, apply always manual, how to turn checks off, and that turning off stops new checks from starting.
- `crates/cli/src/main.rs` help text states the resolved semantics, and `cmd_update_checks` prints the resolved state (verified live in scratch portable layout: `update checks off (resolved: off)` / `update checks on (resolved: on)`).
- Live-set grep (`README.md`, `README.vi.md`, `docs/PRIVACY.md`, `crates/gui/src`, `crates/cli/src`, `crates/gui/ui`):
  - English patterns (`no automatic`, `never checks`, `manual-only`, `off is the default`, `removes the flag`, `permits a later manual check`): **0 hits**.
  - Vietnamese patterns (`không tự động`, `không bao giờ kiểm tra`, `chỉ thủ công`, `mặc định tắt`, `xóa cờ`, `xoá cờ`, `xóa tệp cờ`, `cho phép kiểm tra thủ công`): **0 hits** on update-check copy (only `README.vi.md:46` `Tệp gọn gàng` / category routing `"Mặc định tắt."`).

### 7. Launch Smoke — OFF Arm
- Layout: `C:\projects\darius-ac-smoke\offfile` with `udm.exe` (candidate debug build), `udm.portable`, and `update-checks-enabled` containing `off\n`; `UDM_DATA_DIR`/`UDM_PORTABLE`/`UDM_LOG`/`QUGET_DATA_DIR` unset.
- Launched `PID=7376` at `03:11:32.993`; `entering event loop` observed in `data\logs\udm.log` at `03:11:41.431`.
- After a 60 s window (`03:12:41.453`): `PROC_ALIVE=True`, `CHECK_LOG_EXISTS=False`, **`LINES=0`** in `update-check.log`. Process terminated cleanly.

### 8. Slint
- `crates/gui/ui/views/{about,settings}.slint` changes are committed in `6abcaf0` together with regenerated `crates/gui/src/slint_generated.rs`.
- `git diff ee10c57..79ef2bd -- crates/gui/src/slint_generated.rs` changes only the two translated string literals; zero local paths present.
