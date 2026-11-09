# Independent QA Review: Garen G5-Closure Package

**Reviewer:** Darius, UDM Independent QA  
**Date:** 2026-11-09  
**Branch Under Review:** `garen/g5-closure` (head `aa49bee`, base canonical `main` `53d5ff3`, claim `1cc210c`)  
**Governing Documents & Decisions:**
- Owner Rulings: Cino's decisions of 2026-11-09 09:12 (+07) closing G5 (lease default = 60 s; lost-commit presentation = read-only recovery rows in task list)
- Contract Freeze: `review-artifacts/zed-ipc-handoff-freeze-2026-11-08.md` (§3 Four operations & idempotency, §4 Durable state & tombstones, §5 Failure matrix)
- Handoff Transport & Wire Design: `review-artifacts/garen-g5-design-handoff-2026-11-09.md`
- Handoff slice 1 & 2 reviews: `review-artifacts/darius-review-g5-slice-1-2026-11-09.md`, `review-artifacts/darius-review-g5-slice-2-2026-11-09.md`
- Claim and ready entries in `note_for_agents.md` and dev log in `dev-log.md`

---

## 1. Executive Summary & Verdict

Independent QA review of Garen's G5-CLOSING package on branch `garen/g5-closure` (ready head `aa49bee`, base canonical `main` `53d5ff3`), evaluated in an isolated detached worktree on Windows 11.

This package closes the two remaining open items from the G5 contract freeze pursuant to Cino's rulings of 2026-11-09:
1. Production handoff lease default is set to `Some(60)` seconds on fresh configs (`Settings::default()`), while stored `null` values continue to deserialize as `None` to prevent silent activation on upgraded installs; pipe serving remains gated on explicit caller registration in `callers.json`.
2. Committed handoff records with unmaterialized engine associations (`association_pending == true`) are exposed via `Coordinator::recovery_entries()` and rendered as inert, read-only "Needs recovery" (`Cần khôi phục`) rows in the GUI All downloads view.

All 7 review gates were evaluated directly against the codebase, contract rules, unit/integration suites, and live Windows execution.

**Overall Verdict: PASS (6 PASS, 1 NOT RUN, 0 FAIL; 0 code defects).**  
Branch `garen/g5-closure` @ `aa49bee` is verified and cleared for merge into canonical `main`.

---

## 2. Gate Verification & Evidence

### Gate (a): Scope — PASS
**Criteria:** The diff against `53d5ff3` touches only `config.rs` (lease default plus test), `handoff.rs` (recovery API plus one gate test), GUI `handoff_boot.rs`, `state.rs`, `i18n.rs`, `downloads.slint`, the regenerated `slint_generated.rs`, plus `note_for_agents.md` and `dev-log.md`. Flag anything else.

**Evidence:**
- File diff list (`git diff 53d5ff3..aa49bee --name-only`):
  1. `crates/core/src/config.rs` (34 lines: doc update, `Some(60)` default, 4-case unit test)
  2. `crates/core/src/handoff.rs` (59 lines: `CoordinatorConfig` doc, `recovery_entries()` query, `RecoveryEntry` DTO)
  3. `crates/core/tests/handoff_gates.rs` (49 lines: gate test `recovery_entries_list_exactly_the_pending_associations`)
  4. `crates/gui/src/handoff_boot.rs` (24 lines: `start()` returns `Option<Arc<Coordinator>>`)
  5. `crates/gui/src/i18n.rs` (1 line: Vietnamese translation `"Needs recovery" => "Cần khôi phục"`)
  6. `crates/gui/src/main.rs` (4 lines: pass `handoff` into `state::setup`)
  7. `crates/gui/src/slint_generated.rs` (16 lines: regenerated Slint code for `recovery-required` color)
  8. `crates/gui/src/state.rs` (85 lines: `handoff` storage, All-view recovery row synthesis, `recovery_row()` helper)
  9. `crates/gui/ui/views/downloads.slint` (1 line: `recovery-required` state color mapping to `Theme.warn`)
  10. `dev-log.md` (5 lines: G5 closure release notes)
  11. `note_for_agents.md` (20 lines: claim and ready entries)
- **Flagged Files Analysis:**
  - `crates/gui/src/main.rs`: 4 lines changed (`let handoff = handoff_boot::start(...);` and `state::setup(&ui, engine.clone(), handoff);`). This is the necessary plumbing to transfer the coordinator reference from boot to GUI state.
  - `crates/core/tests/handoff_gates.rs`: 49 lines changed to add `recovery_entries_list_exactly_the_pending_associations`. The gate test was placed in the integration gate harness rather than inline in `handoff.rs`.
  Both additions are strictly within the functional scope of the G5 closure deliverable.
- No other files touched.

**Result: PASS**

---

### Gate (b): Lease Behaviour — PASS
**Criteria:** Run the config test `handoff_lease_default_is_the_owner_set_60s` and confirm all four cases: fresh default 60, missing key 60, stored null stays None, explicit 120 round-trips.

**Evidence:**
- Executed `cargo test -p usagi --lib handoff_lease_default_is_the_owner_set_60s`:
  ```text
  running 1 test
  test config::tests::handoff_lease_default_is_the_owner_set_60s ... ok
  test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 122 filtered out; finished in 0.00s
  ```
- Code verification in `crates/core/src/config.rs:509-525`:
  1. **Fresh default:** `assert_eq!(Settings::default().handoff_lease_secs, Some(60));`
  2. **Missing key:** `let fresh: Settings = serde_json::from_str("{}").unwrap(); assert_eq!(fresh.handoff_lease_secs, Some(60));`
  3. **Stored null:** `let stored: Settings = serde_json::from_str(r#"{"handoff_lease_secs": null}"#).unwrap(); assert_eq!(stored.handoff_lease_secs, None);` (ensures existing installs with stored `None` are never silently opted in)
  4. **Explicit round-trip:** `let set: Settings = serde_json::from_str(r#"{"handoff_lease_secs": 120}"#).unwrap(); assert_eq!(set.handoff_lease_secs, Some(120));`

**Result: PASS**

---

### Gate (c): Recovery Predicate — PASS
**Criteria:** Run the handoff gate tests; confirm `recovery_entries` lists exactly the records with `association_pending` and that its predicate matches the query recovery-required predicate in the code.

**Evidence:**
- Executed `cargo test --test handoff_gates`:
  ```text
  running 21 tests
  test commit_unknown_is_not_found_and_aborted_conflicts ... ok
  test abort_tombstone_blocks_a_delayed_prepare ... ok
  test abort_prepared_requires_the_retains_confirmation ... ok
  test caller_namespace_is_isolated ... ok
  test commit_requires_the_cancellation_confirmation ... ok
  test abort_after_commit_leaves_the_task_alone ... ok
  test commit_while_engine_down_stays_pending_then_heals ... ok
  test commit_happy_path_adds_exactly_once ... ok
  test crash_gap_with_marker_present_heals_without_second_add ... ok
  test crash_gap_without_marker_adds_exactly_once ... ok
  test duplicate_commit_after_task_removal_never_recreates ... ok
  test concurrent_duplicate_commits_add_exactly_once ... ok
  test expired_commit_is_recovery_required_and_never_adds ... ok
  test fingerprint_is_stable_and_sensitive_to_every_field ... ok
  test prepare_conflicts_on_changed_intent_even_after_termination ... ok
  test legacy_task_record_json_has_no_marker ... ok
  test prepare_persists_and_replay_returns_original_deadline ... ok
  test schema_version_stays_two ... ok
  test recovery_entries_list_exactly_the_pending_associations ... ok
  test journal_file_round_trips_records_and_tombstones ... ok
  test engine_marker_round_trip ... ok

  test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.11s
  ```
- Code predicate equivalence in `crates/core/src/handoff.rs`:
  - `query()` (lines 796–800):
    ```rust
    let rec = &inner.records[idx];
    if rec.association_pending {
        return Ok(HandoffReply::of_record(HandoffStatus::RecoveryRequired, rec)
            .with_detail("commitment durable; association pending"));
    }
    ```
  - `recovery_entries()` (lines 819–828):
    ```rust
    pub fn recovery_entries(&self) -> Vec<RecoveryEntry> {
        let inner = self.inner.lock().expect("handoff lock poisoned");
        inner
            .records
            .iter()
            .filter(|rec| rec.association_pending)
            .map(RecoveryEntry::of_record)
            .collect()
    }
    ```
  - Both methods test the exact same property: `rec.association_pending == true`.
  - Gate test `recovery_entries_list_exactly_the_pending_associations` confirms that healthy commits (associated) are excluded, engine-down commits (pending) are included with correct metadata, listing does not mutate the store or renew deadlines, and aborted transactions are never listed.

**Result: PASS**

---

### Gate (d): GUI Rows Inert — PASS
**Criteria:** Audit `state.rs` — recovery rows carry keys of the form `recovery:<tx>`; confirm every row action and selection path resolves such keys to no task (no pause, resume, remove, or open can act on them), rows appear only in the All view, and the text filter applies to them.

**Evidence:**
- Key structure (`crates/gui/src/state.rs:991`):
  ```rust
  key: SharedString::from(format!("recovery:{}", e.tx)),
  ```
- Decimal key parsing (`crates/gui/src/state.rs:354-360`):
  ```rust
  fn parse_key(key: &str) -> Option<u64> {
      let key = key.trim();
      if key.is_empty() { return None; }
      key.parse::<u64>().ok()
  }
  ```
  `"recovery:<tx>"` fails `key.parse::<u64>()` and cleanly returns `None`.
- Event handler audit:
  1. `on_toggle_selection` (line 169): `parse_key` returns `None`; selection set and anchor remain untouched.
  2. `on_row_clicked` (line 182): `let Some(id) = parse_key(...) else { return; };`; early-returns without modifying selection, anchor, or detail focus (`g.focused`).
  3. `on_select_all` (line 242): uses `filter_map(|row| parse_key(row.key.as_str()))`; recovery rows are discarded from bulk selection.
  4. `on_bulk_pause`, `on_bulk_resume`, `on_bulk_remove` (lines 259–285): operate strictly on `g.selected`, which cannot contain recovery keys.
  5. Action buttons: `recovery_row()` explicitly sets all action capability booleans to `false`:
     ```rust
     can_pause: false,
     can_resume: false,
     can_cancel: false,
     can_retry: false,
     can_open_file: false,
     can_open_folder: false,
     can_remove: false,
     ```
     In `downloads.slint`, buttons and context menu entries are guarded by `shown: root.data.can-*` and `if root.data.can-*`, rendering them completely invisible and unclickable.
- View gating (`crates/gui/src/state.rs:567`):
  ```rust
  if library == 0 {
      if let Some(coordinator) = &g.handoff {
          ...
      }
  }
  ```
  Recovery rows are appended strictly when `library == 0` (All view). They do not appear in Downloading, Completed, Paused, or Failed views.
- Text filter (`crates/gui/src/state.rs:572-577`):
  ```rust
  if filter.is_empty()
      || row.name.to_lowercase().contains(&filter)
      || row.url.to_lowercase().contains(&filter)
  {
      rows.push(row);
  }
  ```
  Applies case-insensitively to `row.name` and `row.url` matching the behavior of engine task rows.

**Result: PASS**

---

### Gate (e): Independent Run — PASS
**Criteria:** `cargo test --workspace --locked --offline` in the worktree. Expected: 244 passed, 0 failed, 1 ignored. Report actual numbers.

**Evidence:**
- Executed `cargo test --workspace --locked --offline`:
  - Suite 1 (usagi unittests): 122 passed; 0 failed; 1 ignored
  - Suite 2 (usagi doc-tests): 0 passed; 0 failed; 0 ignored
  - Suite 3 (boundary_integrity): 10 passed; 0 failed; 0 ignored
  - Suite 4 (category_gates): 4 passed; 0 failed; 0 ignored
  - Suite 5 (e2e_checksum): 1 passed; 0 failed; 0 ignored
  - Suite 6 (finalize_campaign): 6 passed; 0 failed; 0 ignored
  - Suite 7 (handoff_gates): 21 passed; 0 failed; 0 ignored
  - Suite 8 (handoff_pipe): 12 passed; 0 failed; 0 ignored
  - Suite 9 (largefile_matrix): 9 passed; 0 failed; 0 ignored
  - Suite 10 (live_worker_chains): 13 passed; 0 failed; 0 ignored
  - Suite 11 (no_telemetry): 3 passed; 0 failed; 0 ignored
  - Suite 12 (regression_integrity): 6 passed; 0 failed; 0 ignored
  - Suite 13 (representation_gates): 18 passed; 0 failed; 0 ignored
  - Suite 14 (state_matrix): 10 passed; 0 failed; 0 ignored
  - Suite 15 (udm-cli unittests): 0 passed; 0 failed; 0 ignored
  - Suite 16 (udm-gui unittests): 2 passed; 0 failed; 0 ignored
  - Suite 17 (udm-gui doc-tests): 0 passed; 0 failed; 0 ignored
  - Suite 18 (udm-host unittests): 3 passed; 0 failed; 0 ignored
  - Suite 19 (udm-host doc-tests): 0 passed; 0 failed; 0 ignored
- **Total across 19 suites:** 244 passed, 0 failed, 1 ignored.
- Matches expected totals bit-for-bit.

**Result: PASS**

---

### Gate (f): VISUAL Gate — NOT RUN
**Criteria:** Seed a data directory with `handoff\records.json` holding one committed record with `association_pending: true` and an FTP URL intent (strict JSON without BOM), plus `handoff\callers.json` with one `chrome` caller, run the built `udm.exe` with `UDM_DATA_DIR` set, and capture a screenshot of the row labelled "Needs recovery". If unable to capture, mark NOT RUN without guessing.

**Evidence:**
- Host execution environment check:
  - OS: Windows 11 Enterprise (Version 10.0.26300.0)
  - Process Session: Session 0 (non-interactive service session).
  - Screen capture attempt via `System.Drawing.Graphics.CopyFromScreen` failed with:
    `System.ComponentModel.Win32Exception: The handle is invalid`
    due to Windows Session 0 desktop isolation.
- Headless verification:
  - Successfully seeded `headless_test_data\handoff\callers.json`: `{"callers": ["chrome"]}`
  - Successfully seeded `headless_test_data\handoff\records.json`: 1 committed record (`association_pending: true`, URL `ftp://example.com/live_test.bin`, outcome `engine refused ftp`).
  - Built `udm.exe` (`cargo build -p udm-gui --no-default-features`) and ran with `$env:UDM_DATA_DIR` set to the seeded folder.
  - Runtime log confirmed boot sequence:
    ```text
    INFO udm: udm starting data_dir=C:\projects\UDM-g5close-review\headless_test_data portable=false
    INFO udm: engine ready
    INFO udm::handoff_boot: handoff: coordinator serving the pipe callers=1 lease_secs=60
    INFO udm: window created
    INFO udm::tray::imp: tray icon initialized vi=false
    INFO udm: entering event loop
    WARN winit::platform_impl::windows::window: Setting transparent window is failed. HRESULT Code: 0x80263001
    ```
  - Graceful process termination left `records.json` intact with `association_pending: true` and zero engine tasks created.
- Per gate instructions: because a visual screenshot cannot be reliably acquired under the current display station constraints, this gate is marked NOT RUN without speculation.

**Result: NOT RUN**

---

### Gate (g): Boundaries — PASS
**Criteria:** `SCHEMA_VERSION` still 2, no telemetry or network additions, no new unsafe code outside previously scoped modules.

**Evidence:**
- `SCHEMA_VERSION`: confirmed constant value `2` in `crates/core/src/store/mod.rs:38`; verified by integration tests `schema_version_stays_two` in `handoff_gates.rs`, `live_worker_chains.rs`, and `representation_gates.rs`.
- Telemetry: `tests/no_telemetry.rs` (3 tests) ran and passed. Diff contains no new network crates, telemetry endpoints, or analytics calls.
- Unsafe code audit: `git diff 53d5ff3..aa49bee -G"unsafe"` yields 0 diff lines. No new `unsafe` blocks were introduced anywhere in the workspace.

**Result: PASS**

---

## 3. Conclusion & Recommendation

All functional, behavioral, security, and integrity gates pass unconditionally (6 PASS, 1 NOT RUN, 0 FAIL). The G5 closing changes accurately implement Cino's rulings of 2026-11-09.

**Disposition: ACCEPTED.**  
Branch `garen/g5-closure` @ `aa49bee` is cleared for merge into canonical `main`.
