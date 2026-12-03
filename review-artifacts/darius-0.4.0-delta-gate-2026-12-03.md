# Darius Delta Re-Gate Verdict — UDM 0.4.0 A5 Fix (Brief 5)

- **Date**: 2026-12-03
- **Seat**: Darius (independent QA gate)
- **Worktree**: `C:\projects\UDM-040W`
- **Branch / Tip**: `garen/0.4.0-idm-parity` at `354dae3` (fix commit `f4615cb`, base `ef79375`)
- **Verdict**: **PASS**

## Per-Item Gate Results

| Item | Result | Evidence |
|---|---|---|
| 1. Gateway claim | **PASS** | Claim posted (`20261203T042959-197ae5`), verified via `gw show`; progress posted (`20261203T043416-551a00`), verified via `gw show`. |
| 2. Delta diff & GA audit | **PASS** | `git diff --stat ef79375..354dae3` touches only `crates/gui/src/quick_add.rs`, `crates/gui/ui/quickadd.slint`, `crates/gui/src/slint_generated.rs`, `dev-log.md`, and `note_for_agents.md` (`f4615cb..354dae3` is journals only). Only `duplicate_review_survives_the_live_event_loop` added; no existing test modified. GA3 (`start_paused` / `handoff_tx`) and GA4 (zero network before Start) intact; `SCHEMA_VERSION = 4`; `Cargo.toml` version `0.3.4`; zero `crates/core` or `.github/workflows` edits. |
| 3. Pre-fix vs tip regression proof | **PASS** | At tip `354dae3`, `duplicate_review_survives_the_live_event_loop` passes (`1 passed; 0 failed`, 0.78s). With `quickadd.slint` checked out at `ef79375` and the 3 value-comparison echo guards in `quick_add.rs` reverted to `ef79375` while keeping the test, it fails (`0 passed; 1 failed`, 0.36s: `panicked at crates\gui\src\quick_add.rs:1226:13: leg 0: review must stay open across the live poll`). Tree restored clean via `git checkout HEAD`. |
| 4. Full suites at tip | **PASS** | `usagi`: 406 passed, 0 failed, 4 ignored (exit 0). `udm-gui` default: 196 passed, 0 failed, 0 ignored (exit 0). `udm-gui --no-default-features`: 196 passed, 0 failed, 0 ignored (exit 0). Extension node suites (`ELECTRON_RUN_AS_NODE=1`): 74 passed, 0 failed (16+8+26+11+3+10, exit 0). |
| 5. Visual review | **PASS** | Acceptance PNGs (`acc-30-review-later5s.png`, `acc-33-review-start5s.png`, `acc-34-after-add-another.png`, `acc-49-clip-review5s.png`) and `a5fix-render\a5-review-open.png` confirm the duplicate review block is visible without scrolling, text is legible, and `Later` / `Start Download` are dimmed while review is open. |
| 6. Symptom 4 disposition | **PASS (Accepted)** | Code audit confirms Yumi's §5 analysis: `Engine::add` (`crates/core/src/engine/mod.rs:1763`) calls `store.put_task` -> `save(..., true)` (`crates/core/src/store/mod.rs:285-287`) before returning, so committed Paused tasks cannot be lost by the GUI echo loop; `paths.rs:34,37,235` resolves `UDM_DATA_DIR`/`UDM_PORTABLE` per process; `main.rs:80-83,229-234` logs `PANIC` and truncates `udm.log` > 8 MiB on relaunch. Rig-side forensics (`udm.redb` / preserved `udm.log`) are **NOT RUN** on this seat; Symptom 4 is not reproducible on the fixed build (`f4615cb` live acceptance passed all 3 legs). |
| 7. Verdict & reporting | **PASS** | Committed to `review-artifacts/darius-0.4.0-delta-gate-2026-12-03.md`; `C:\projects\udm-idm\darius-delta-report.txt` written; final post verified via `gw show`. |
| 8. Repo hygiene | **PASS** | No merge, no push, no version bump, no workflow edits. |
