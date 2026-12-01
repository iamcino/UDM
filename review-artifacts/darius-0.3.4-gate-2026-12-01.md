# Darius QA Gate Verdict — UDM 0.3.4 File-Gone Cleanup + Detail Popup Repaint

- **Date**: 2026-12-01
- **Worktree**: `C:\projects\UDM-034W`
- **Branch**: `garen/0.3.4-file-gone`
- **Gated tip**: `4c10146` (Sona `43b9c84` + WinHTTP timeout rider `354b7cd` + tray tooltip hyphen rider `4c10146`)
- **Spec**: `C:\projects\udm-filegone\spec.md` v3 (Zed round 3 CONFIRM)
- **Overall Verdict**: **PASS** (merge-ready, no blockers)

---

## 1. Unit Verdicts

| Unit | Verdict | Summary |
|---|---|---|
| **U1 — Classifier, ancestor walk, shared startup coordinator, pure validation** | **PASS** | Exact spec-v3 match in `artifact.rs`, `cleanup.rs`, `finalize.rs`, `store/mod.rs`. |
| **U2 — Live periodic check, process-wide probe bounds, revision fencing** | **PASS** | 4-worker `OnceLock` pool, 2 s deadline, 5 s cadence, distinct rounds, revision fencing in `artifact_probe.rs`, `engine/mod.rs`, `engine/task.rs`. |
| **U3 — Record-only reaping, fail-closed handoff marker, schema 3, logging** | **PASS** | Zero-I/O `release_partial_by_owner`, atomic `delete_task_with_handoff_marker`, fail-closed `handoff_task_id`, schema 3 fence, CLI `list` wired, success-only logging. |
| **U6 — Detail popup restore repaint** | **PASS** | Per-`LiveWindow` `RestorePulse` (3 pulses, odd parity, sampled incl. `TaskGone`), distinct `detail.slint` backgrounds, regenerated `slint_generated.rs`, rig-proven at restore+0.69s. |
| **Rider 1 — WinHTTP timeout alignment (`354b7cd`)** | **PASS** | `crates/core/src/updater.rs:1845` updated to `15_000, 20_000, 30_000, 30_000`. |
| **Rider 2 — Tray tooltip plain hyphen (`4c10146`)** | **PASS** | `crates/gui/src/tray.rs:138,204` updated to `"UDM - Universal Download Manager"`. |

---

## 2. Independent Test Suites at Tip `4c10146`

All suites run offline with `--no-fail-fast` (`CARGO_TARGET_DIR=C:\projects\udm-filegone\verify-target`):
- `cargo test -p usagi --offline --no-fail-fast`: **exit 0** — **388 passed, 0 failed, 4 ignored** across 22 test binaries (lib: 217 passed / 1 ignored; integration targets: 171 passed / 3 ignored). Known load-flake family (`watch_resumes_excludes_failed`, `cancel_does_not_clear_a_locked_route`, `a10_s1_process_kill_recovery`, `transport_s3::s3_a3_a4_a5_a6_reject_invalid_representation`): **0 failures**, no isolated rerun needed.
- `cargo test -p udm-gui --offline --no-fail-fast`: **exit 0** — **77 passed, 0 failed, 0 ignored**.
- `cargo test -p udm-gui --offline --no-default-features --no-fail-fast`: **exit 0** — **77 passed, 0 failed, 0 ignored**.

---

## 3. Code Audit Against Spec v3 (File / Line Evidence)

- **Classifier & ancestor algorithm** (`crates/core/src/artifact.rs`):
  - Raw-error veto order before `ErrorKind`: `classify_error` (`L102-129`) maps Windows `15 | 53 | 67` (`INVALID_DRIVE`, `BAD_NETPATH`, `BAD_NET_NAME`) → `ErrorClass::Ambiguous`, `2 | 3 | 267` → `ErrorClass::Absence`, Unix `2 | 20` (`ENOENT`/`ENOTDIR`) → `Absence`.
  - Absolute/component-aware validation, no `..` collapse, no cwd fallback: `valid_absolute` (`L135-169`), `terminal_root` (`L173-194`, `C:\`, `/`, complete UNC `\\server\share\`), `components_after_root` (`L197-211`).
  - Component walk & redirect boundaries: `directory_route_accessible` (`L217-262`) inspects from `terminal_root` down using `nofollow` + `follow` on `NodeKind::Link`, stops on `NodeKind::File` obstruction (`Ok(false)` → `Gone`), never climbs past an ambiguous/failed redirect.
  - Dangling final symlink: `classify_dangling_link` (`L266-302`) resolves relative to link parent with bounded `budget = 8` and proves target-side accessibility.
  - Locked-root waypoint: `classify_artifact` (`L323-366`) checks `valid_absolute(root) && dest_dir.starts_with(root)` (`L337`), logs mismatch on stale non-ancestor root (`L338-344`), and does not stop above a missing plain locked root.
- **Settled-row pure validation** (`crates/core/src/finalize.rs`, `crates/core/src/cleanup.rs`):
  - `finalize::validate_pure` (`finalize.rs:288-310`) performs version/context/path/record-length checks only (no `prepare_category_dir`, no artifact I/O).
  - `finalize::recover` (`finalize.rs:317-327`) skips `Completed && intent.committed()` rows; `recover_record` (`L329-380`) preserves `prepare_category_dir` (`L347`) and `intent.matches` (`L350`) for Prepared/unresolved rows.
  - `cleanup::startup_reconcile_with_budget` (`cleanup.rs:57-154`, `STARTUP_PROBE_BUDGET = 2 s` at `L20`) separates settled Completed+Committed rows via `validate_pure`, runs `recover_record` on Prepared/unresolved, then probes all Completed candidates once under the 2 s total budget. Wired into both `EngineBuilder` (`engine/mod.rs:1412`) and CLI `list` (`crates/cli/src/main.rs:507`).
- **Probe bounds** (`crates/core/src/artifact_probe.rs`, `crates/core/src/engine/mod.rs`):
  - `SERVICE: OnceLock<Arc<Service>>` (`artifact_probe.rs:54`) spawns exactly 4 OS threads (`0..4` at `L65-73`), bounded `MAX_QUEUED = 4096` (`L52`), per-session `ProbeConsumer` (`L120-197`), workers never joined.
  - Live cadence `ARTIFACT_RECHECK_INTERVAL = 5 s` (`cleanup.rs:25`), `PROBE_JOB_DEADLINE = 2 s` (`engine/mod.rs:536`), `apply_probe_result` (`engine/mod.rs:2039-2068`) enforces single deadline, `dispatch_artifact_round` (`L2158-2228`) enforces `created` ≥5 s gate and `round_seq` distinct-round tracking (`record_gone` `L2097-2139`).
- **Revision fencing** (`crates/core/src/engine/mod.rs`, `crates/core/src/engine/task.rs`):
  - `TaskCell.artifact_revision` (`engine/mod.rs:298`, `bump_artifact_revision` `L406-408`) bumped on ownership open/release (`L682,700`), persist/route (`L1103,1128,1195`), pause/cancel/remove/move/resume (`L2423,2445,2468,2522,2607`), finalize (`L3343`, `task.rs:384`).
  - `observation_matches` (`L2072-2095`) checked on result application and immediately before scheduling `auto_removals`, plus re-checked in `reap_auto_removals` (`L2265-2275`).
- **Record-only reaping, marker, schema 3, logging** (`crates/core/src/engine/mod.rs`, `crates/core/src/store/mod.rs`, `crates/core/src/handoff.rs`):
  - `reap_auto_removals` (`engine/mod.rs:2230-2315`) respects `pending_removals`, deletes via `store.delete_task_with_handoff_marker`, calls `state.release_partial_by_owner(id)` (`L708-711`, zero artifact-path I/O), emits `TaskRemoved` + `QueueChanged`, logs Info only after durable commit (`L2295-2302`).
  - `SCHEMA_VERSION = 3` (`store/mod.rs:42`), `HANDOFF_MARKERS = "handoff_markers.v1"` (`L52`) created in `migrate` before equal-version return (`L210,232`), newer-schema refusal (`L225-230`).
  - `delete_task_with_handoff_marker` (`L438-472`) inserts marker and removes task+segments in one redb write transaction, aborts on conflict.
  - `handoff_task_id` (`L477-508`) checks markers + live rows, returns `Result<Option<u64>>`. `handoff.rs:669-677` retains `association_pending` and returns `false` on `Err`.
- **U6 restore repaint** (`crates/gui/src/detail_window.rs`, `crates/gui/ui/detail.slint`, `crates/gui/src/slint_generated.rs`):
  - `RestorePulse` (`detail_window.rs:61-86`) per `LiveWindow` (`L55`), sampled in `sample_repaint_pulses` (`L579-588`) from `paint_open` (`L502`) for all live open windows; arms 3 pulses on `was_minimized && !minimized`, never spends while minimized, toggles `repaint_pulse` (odd parity) + `request_redraw()`.
  - `detail.slint:21,34`: `in-out property <bool> repaint-pulse: false` bound to `Theme.bg.brighter(1.03) : Theme.bg`. `slint_generated.rs` regenerated and compiled in both GUI feature modes.

---

## 4. Interactive GUI Rig Verification (Deployed to `C:\projects\gui-e2e`)

Built `udm-gui`, `udm-host`, `udm-cli` from `4c10146` and deployed to `C:\projects\gui-e2e\`. Executed via `UDM034STEP` (interactive session) and CLI against `fast-server.py` (`127.0.0.1:8798`) and `drip-server.py` (`127.0.0.1:8799`, Chrome with `--load-extension=C:\projects\gui-e2e\extension\chrome`):

- **3a (Completed file deleted live)**: `a.bin` deleted while `udm.exe` running → disappeared from GUI (`af-after-live.png`: All Downloads `7 → 4`, Completed `6 → 3`) and store; `a.bin` stayed deleted (`a=False`); `keep.bin` unaffected (`keep=True`). **PASS**.
- **3b (Completed file moved live)**: `b.bin` moved to `moved_b.bin` while `udm.exe` running → disappeared from GUI and store. **PASS**.
- **3c (Whole download folder deleted live)**: `downloads\sub` (containing `c.bin`, parent `downloads` accessible) deleted while `udm.exe` running → `c.bin` disappeared and `sub` was **not** recreated (`sub_dir=False`). **PASS**.
- **3d (Completed file deleted while closed)**: `d.bin` deleted while `udm.exe` closed → on restart (`d-after-restart.png`, `udm.log`), `d.bin` removed at startup (`removed a Completed task whose file is gone id=3 filename=d.bin ... scope="startup"`), 0 Failed tasks. **PASS**.
- **3e (Paused task `.udm.part` deleted)**: `e.bin.udm.part` deleted while `udm.exe` running → `#7 e.bin` remained `Paused` (`udm-cli list` + `af-after-live.png` + `d-after-restart.png`). **PASS**.
- **3f (Completed file edited in place)**: `f.bin` appended from `65536` to `65542` bytes while `udm.exe` running → `#4 f.bin` remained `Completed` (`af-after-live.png`, `d-after-restart.png`, `udm-cli list`). **PASS**.
- **3g (U6 detail popup minimize ≥8 s / restore)**: `drip.bin` (`24.0 MiB` via Chrome handoff) minimized for `9.1 s` (`g-before-min.png`: `3.19 MiB`, `13%`, `253.5 KiB/s`, `1m 24s left`). At restore + `0.69 s` (`g-restored-05s.png`, no resize), frame was **fully painted** (heading, all labels, progress bar, all buttons) showing `5.81 MiB`, `24%`, `258.1 KiB/s`, `1m 12s left` (~2.62 MiB in 10.6 s ≈ 253 KiB/s matching drip server). Values kept advancing at +2.5 s (`6.38 MiB`, `27%`) and +5.5 s (`7.19 MiB`, `30%`, `256.6 KiB/s`, `1m 07s left`), matching main window (`g-main-55s.png`: `30%`, `7.19 MiB`, `255.2 KiB/s`, `1m 07s left`). **PASS**.
- **3h (Handoff dedup)**: `drip.bin` completed via Chrome handoff (`tx=2350a02c-beea-4503-a61a-a56fe032e110`, `task_id=1`), deleted `drip.bin`, observed live removal (`removed Completed task #1 (drip.bin): artifact gone ... scope=live`), `udm-cli list` showed `no tasks`. Inspected `udm.redb` via `Store::handoff_task_id("2350a02c-beea-4503-a61a-a56fe032e110")` → `Ok(Some(1))` (dedup marker present in `handoff_markers.v1`). Live coordinator re-delivery in `udm.exe` was not exercised cleanly because PowerShell's UTF-8 BOM rewrite on `records.json` prevented re-materialization; no-Add on re-delivery after deletion is covered by `usagi` tests (`handoff_gates` / `handoff::tests`). **PASS** (with exact scope noted).
- **3i (Schema 3 fence)**: Branch `udm-cli.exe --portable list` opened/created `schema3-test\udm.redb` (`exit 0`); shipped `0.3.3` `C:\projects\e2e-b2\udm-cli.exe --portable list` refused it (`exit 1`: `database schema version 3 is newer than this build supports (2); refusing to open it to avoid data loss`). **PASS**.
