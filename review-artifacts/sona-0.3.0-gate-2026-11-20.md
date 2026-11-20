# Sona substitute QA gate — UDM 0.3.0 categories sidebar + handoff dialog

- Date: 2026-11-20
- Gate: Sona, substitute independent QA gate (Darius quota-blocked until ~2026-11-25).
  Assigned by Cino 2026-11-20 09:09. I did not author this package.
- Object: worktree `C:\projects\UDM-030`, branch `garen/0.3.0-categories-dialog`,
  tip `a802e8a`, base `6ca3013` (0.2.4).
- Contract: `C:\projects\udm-categories-dialog\spec.md` v3.
- Author reports are claims; every count below was re-run on this machine.
- No merge, no version bump, no push were performed.
- Gateway reports: claim `20261120T032005-b9ec2d`, units 1-5
  `20261120T040222-04b06a`, units 6-7 `20261120T040330-1250e3`; mirrored as
  `reports/sona-gate-1.md`..`sona-gate-3.md` beside the task.

## Verdict summary

| Unit | Verdict | One-line basis |
| --- | --- | --- |
| 1 Core handoff | **PASS** | Code + 10 dialog tests + 24 gate tests + isolated pipe test; decision/discard/attestation/discovery/retry all present. |
| 2 Extension | **PASS** | 20/20 handoff + 14/14 load; durable pre-effect stages, waiting loop, no blind reissue, same-tx resume. README is stale (minor). |
| 3 GUI sidebar | **PASS** | classify() one-pass counts, AND filters, Finished/Unfinished, expired notices with (caller, tx) dismiss; GUI 31/0 both modes. |
| 4 GUI dialog | **FAIL** | All transitions work live, but two unit-4 defects: dialog language mismatch, and quick-add save failure cannot be surfaced (spec 3.6). |
| 5 Boot | **PASS** | `require_decision: true`; lease floored to 600 s; test. |
| 6 Finding 1 fix | **PASS** | Regression test fails on the pre-fix policy and passes now; live A close -> B presented in the same session. |
| 7 Finding 2 | **PASS** | Download/Add/Cancel actuated at the real button rects; journal + engine + disk all match. Physical input failure is a rig artifact. |

**Overall: FAIL — not approved for merge/release until the two unit-4 items
are fixed or the owner explicitly accepts them.** The engine, extension, sidebar
and live commit paths are sound; this is a narrow, actionable verdict, not a
rejection of the architecture.

## Independent suite evidence at a802e8a

- `cargo test -p usagi --offline --no-fail-fast`: **331 passed / 0 failed /
  4 ignored** (the same per-target shape as the author's stage-5 report).
  - A first full run failed only `handoff_pipe::pipe_pairs_dispatches_and_isolates_callers`
    because a stale live rig (`gui-e2e\udm.exe` pid 14396 + `udm-host.exe`
    pid 32068) held the per-user handoff pipe. After stopping the rig the
    isolated test passed (1/0) and the full re-run was 331/0/4.
- `cargo test -p udm-gui --offline --no-fail-fast`: **31 passed / 0 failed**.
- `cargo test -p udm-gui --offline --no-default-features --no-fail-fast`:
  **31 passed / 0 failed**.
- `cargo build --offline -p udm-gui -p udm-host -p udm-cli`: exit 0 at tip; the
  three rig executables were refreshed from this build.
- Extension: node v24.22.1, `handoff.test.js` **20 passed**, 
  `background-load.test.js` **14 passed**.
- Named flakes:
  - `state_matrix::watch_resumes_excludes_failed`: passed in two full-suite
    runs and alone at tip; also passes alone on pristine base `6ca3013`.
  - `g2_category_routing::cancel_does_not_clear_a_locked_route`: same result.
  - I could **not reproduce** either failure; nothing supports a branch
    regression. The load-sensitive classification is plausible but not
    independently confirmed under a failing load.

## Unit 1 — core handoff: PASS

Checked in `crates/core/src/handoff.rs` and exercised by
`crates/core/tests/handoff_dialog.rs` (10/10) and `handoff_gates.rs` (24/24):

- Durable `Discarded` terminal state; replay discard returns the recorded
  outcome; discard on Committed conflicts; abort remains the browser-retains
  path. `discard_from_prepared_replays_and_conflicts_on_commit`.
- Decision binds on the first accepted commit in the same durable write and
  survives a journal reload; identical replay returns the existing outcome,
  a different decision conflicts without mutation; the legacy no-decision
  journal still commits the old way.
  `decision_binds_on_commit_and_survives_a_journal_reload`,
  `differing_decision_replay_does_not_mutate_while_pending`,
  `legacy_journal_without_new_fields_commits_the_old_way`.
- Prepare-time attestation is required when `require_decision` is on; a bare
  commit is refused and the record stays Prepared.
  `require_decision_requires_prepare_attestation_and_legacy_does_not`,
  `require_decision_rejects_a_bare_commit_and_accepts_a_decided_one`.
- Discovery returns live Prepared rows plus rows that became Expired during
  this coordinator's lifetime (including the open-time pass), ordered by
  `(created_at_ms, caller, tx)`; already-expired journal rows are not notices.
  `discovery_lists_live_and_newly_expired_in_order`,
  `discovery_entry_order_key_is_stable_for_equal_timestamps`.
- `materialize_error` is recorded on a failed Add and returned by query/retry;
  `retry_materialize` clears it on success and never adds twice.
  `materialize_error_is_reported_and_cleared_by_retry`.

## Unit 2 — extension: PASS (minor docs finding)

Read `extension/handoff.js` and `extension/background.js`; re-ran the Node
tests (20/20 and 14/14).

- The pending record is persisted before `fx.cancel`; stages are
  recorded -> cancelled -> prepared -> terminal, with the terminal outcome
  durable before the pending record is cleared.
- The waiting loop queries the same tx and resolves on committed/aborted/
  discarded/expired; recovery-required keeps polling and never reissues.
- A lost prepare reply triggers a query before any reissue; a not-found answer
  is the only path that re-prepares; conflict is never reissued.
- Restart at prepared resumes by query with the same tx; restart at cancelled
  re-prepares the same tx without cancelling again.

Minor: `extension/README.md` still documents the old pause -> prepare ->
commit sequence and says the extension requests commit. The code is correct;
the README is stale. Non-blocking.

Live note: on a fresh Chrome profile the very first prepare can be lost to the
extension-startup race (Garen's fix8 note and my first unit-6 attempt). After a
warm-up the A close -> B presentation worked. This is a rig/startup artifact,
not a unit-2 behavior failure.

## Unit 3 — GUI sidebar: PASS

Read `crates/gui/src/state.rs` (`pass_task_list`, `CategoryCache`,
`publish_category_nav`, `collect_expired_notices`) and the Slint sidebar; the
`category_view_tests` module covers the behavior.

- One walk per refresh classifies each filename at most once (cache keyed by
  filename + rules fingerprint), tallies every badge, and applies status AND
  category AND search to the visible rows. Counts are global (search does not
  narrow them).
- Empty/unknown names and `classify() == None` land in the virtual `other`
  bucket; Finished is exactly Completed; Unfinished is `state != Completed`
  and includes Failed.
- Expired notices are shown only in All on both axes, are not counted and have
  no task actions; dismissal is in-memory for the session and keyed
  `(caller, tx)`.
- Own screenshot `C:\projects\e2e-030\shots\sona-main.png` (English main
  window) shows the CATEGORIES group; the nav scrolls because the group is
  taller than its band. GUI tests assert the counts and the one-pass bound.

## Unit 4 — GUI dialog: FAIL

Functional evidence first; the failures are listed after it.

Verified live in session 2 (posted WM mouse messages at the real button
rectangles; see Unit 7) and by the `handoff_dialog` unit tests:

- Separate top-level `HandoffWindow`, not a child of the main window.
- Discovery queue ordered `(prep time, caller, tx)` and de-duplicated
  `(caller, tx)`; a later live copy replaces an expired one.
- Authoritative `query` + `transition_gate` before every submit/discard; a
  timer or cached row is never enough.
- Download -> commit running (`start_paused=false`), Add -> commit paused
  (`start_paused=true`), Cancel/close -> discard; an expired row locks submit
  and closing then only dismisses.
- Cancel note is present and truthful: "The browser download has been handed
  to UDM. Cancel discards this file." (Slint line 111).
- Use Category + effective-set dropdown + quick-add; size line with
  browser/probe provenance; save-to + Browse + MRU cap 8; filename with
  sanitized preview; countdown; decision construction rules (category until a
  manual pick/override; Use Category off -> explicit root; filename edits
  recompute until a pick sticks). Unit tests cover each rule.

### Finding 4-A (blocking, unit 4): dialog renders in the wrong language

Own evidence: `shots/sona-main.png` is English ("LIBRARY", "CATEGORIES",
"All Downloads", ...), while `shots/sona-unit6b-B.png` and the other dialog
shots are Vietnamese ("Tải từ trình duyệt", "Dùng danh mục", "Hủy", "Thêm",
"Tải xuống") and the countdown inside the same dialog is the English
"Time left 9:58". This is exactly Garen's observation (b), reproduced.

Root cause in the branch: `HandoffWindow.apply-appearance` is the only writer
of `Lang.english` for the window (`crates/gui/ui/handoff.slint:67-71`), and
`paint()` calls `invoke_apply_appearance()` only when language/theme/accent
differs from the new window's defaults (`handoff_dialog.rs:881-889`). On the
first show with an English main window (index 0) the defaults match, so the
call is skipped and `Lang.english` stays at its false default; static labels
use `I18n.tr` -> Vietnamese. Dynamic text such as the countdown is built in
Rust with `tr(g, ...)` (`handoff_dialog.rs:858-862, 957-962`), which uses the
main window's translator -> English. The mixed-language dialog is a
deterministic first-show bug for English users.

### Finding 4-B (blocking, unit 4): quick-add save failure is still swallowed

Spec §3.6 says "lỗi lưu phải hiện, không giả thành công" (a save failure must
be shown, not faked as success). The author disclosed that
`Engine::update_settings` returns Ok when the write is queued and a later disk
failure is only logged inside the engine; `save_quick_add` therefore cannot
surface it and then treats the rule as added (`handoff_dialog.rs:1011-1045`).
Validation conflicts are correctly shown and persist nothing. Since the spec
is explicit and the engine API is under this package's control, I cannot
certify unit 4 as fully compliant. This is a narrow failure path, but it is a
real spec deviation.

### Observation (a): not a defect

The Use Category checkbox is off while a category is inferred in the
screenshots. Spec §3.6 says the checkbox default is the `auto_categorize`
setting, and §1 says that setting defaults off. No §3.3 text requires the box
to start on when `classify` returns a category. The dropdown previewing the
inferred category while the box is off is informational, and the decision
routes to the explicit root while it is off. This observation is compliant.

### Environment observation (not a branch failure)

The RDP session is 1024x768 at 175% (DPI 168). The dialog measures 759x1184
physical (client 735x1120, client origin 276,316) and the main window
1844x1184; both exceed the screen. The dialog's minimum height is 520 logical
(910 physical), so it cannot be shrunk to fit this display. This is a
workspace/DPI condition (the main window has the same problem) and predates
this feature; I record it as a UI caveat, not as the cause of Finding 2. On a
normal-size display the dialog has all fields and buttons.

## Unit 5 — boot: PASS

`crates/gui/src/handoff_boot.rs` sets `require_decision: true` and passes
`coordinator_lease_secs(configured) = max(configured, 600)` to the coordinator
without rewriting the setting. `dialog_lease_floors_at_ten_minutes` passes.

## Unit 6 — Finding 1 fix: PASS

- Code: `close_request_hides_window(completed, successor_open) = completed &&
  !successor_open`; the close callback returns `KeepWindowShown` when `abandon`
  already left a successor open (`handoff_dialog.rs:136-138, 584-592`).
- Regression test: I temporarily reverted the helper to the pre-fix
  `close_completed` policy, ran
  `closing_the_window_without_a_decision_presents_the_next_record`, and it
  failed with "window close hid the successor while open stayed set"; after
  `git checkout` restored a802e8a it passed 1/0. The working tree was left
  clean.
- Live replay (session 2, `sona-unit6b.log`): report.pdf dialog A presented;
  WM_CLOSE sent; journal A `discarded`; dialog closed; movie.mp4 dialog B then
  presented in the **same** udm pid 33912 and the same hwnd 6031940.
  `shots/sona-unit6b-B.png` shows movie.mp4 with "Time left 9:58".
  Garen's fix8.log/screenshots agree.

## Unit 7 — Finding 2 adjudication: PASS (rig artifact)

The session has no usable input desktop: `GetCursorPos` and `SetCursorPos`
both return false (`sona-desktop.log`), so physical `mouse_event`/`SetCursorPos`
cannot land a click. That is the rig limitation Garen hit. In addition, at
175% DPI the dialog's action row is below the 768 px screen.

To adjudicate the product separately from the input rig, I located the real
button rectangles from a captured window and posted `WM_LBUTTONDOWN/UP` with
client coordinates to them. All three actions committed:

| Action | Journal | Engine | On disk |
| --- | --- | --- | --- |
| Download | `committed`, tx `a8f5688b…`, decision dest `C:\Users\Garen\Downloads`, file `movie.mp4`, `start_paused=false` | task 1 **completed**, 3.81 MiB | `movie (1).mp4`, 4,000,011 bytes (suffix from an earlier non-extension download) |
| Add | `committed`, tx `89660577…`, decision `start_paused=true` | task 2 **paused**, 0 B | no final file; target path reserved |
| Cancel | `discarded`, tx `8fb336f5…`, no task | none | no new file |

Evidence: `sona-click1.log`, `sona-click2.log`,
`sona-engine-tasks-unit7.txt`, `sona-records-unit7.json`, and the screenshots.
A close on a valid lease also discarded A (WM_CLOSE live). Escape routes to
the same `dismiss` -> `request_close` path; it was not separately actuated, but
the path is shared with the live-verified close/Cancel.

Conclusion: Finding 2 is a **rig artifact**, not a product defect. The dialog
handlers commit when the actual button area receives the event. Unit 4 still
fails on 4-A/4-B above, not on Finding 2.

## Commands used (key)

```
cargo test -p usagi --offline --no-fail-fast
cargo test -p udm-gui --offline --no-fail-fast
cargo test -p udm-gui --offline --no-default-features --no-fail-fast
cargo build --offline -p udm-gui -p udm-host -p udm-cli
node extension\tests\handoff.test.js
node extension\tests\background-load.test.js
cargo test -p usagi --offline --test handoff_pipe -- --nocapture
cargo test -p usagi --offline --test state_matrix watch_resumes_excludes_failed
cargo test -p usagi --offline --test g2_category_routing cancel_does_not_clear_a_locked_route
```

Live-fire artifacts: `C:\projects\e2e-030\sona-probe.log`,
`sona-desktop.log`, `sona-click1.log`, `sona-click2.log`, `sona-unit6b.log`,
`sona-engine-tasks-unit7.txt`, `sona-records-unit7.json`, and
`C:\projects\e2e-030\shots\sona-*.png`.

## Required before this can be a PASS

1. Make the handoff window apply its language on first show (or initialize
   `Lang.english` from `language-index`) so static and dynamic strings match
   the main window; add a test.
2. Surface quick-add persistence failures, or obtain an explicit owner
   acceptance of the §3.6 deviation with a follow-up commitment.
3. Optional: refresh `extension/README.md` to the cancel-first/waiting-loop
   flow.

No merge, no version bump, no push. This verdict is committed only on
`garen/0.3.0-categories-dialog`.
