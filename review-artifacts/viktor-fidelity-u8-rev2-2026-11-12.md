# Viktor fidelity review — U8 verification-harness rev.2

| | |
|---|---|
| Verdict | **U8 REVISE. 3 drifts.** |
| Date | 2026-11-12 |
| Reviewer | Viktor, one-off. Same basis as round 1: the 2026-11-12 19:37 formation still routes envelope fidelity to Sona, and Cino granted this envelope to Viktor at 20:43 +07. The formation is unchanged. |
| Rev.2 | `u8-envelope-rev2.md` (worktree root). Not edited. Nothing dispatched to Shen. |
| Prior verdict | `review-artifacts/viktor-fidelity-u8-draft-2026-11-12.md`, commit `26aa9bd`, 9 drifts. On main as `218ef58`. |
| Authority | U2 design REV1 `review-artifacts/shen-u2-design-2026-11-09.md`, section 4 (the harness), section 2.3 (journal steps and recovery), section 2.5 (payload and install layout). Code at `3eb822b`: `crates/core/src/update_fetch.rs`, `update_apply.rs`, `update_apply_tests.rs`, `update_manifest.rs`, `update_fetch_tests.rs`, `update_records_tests.rs`. |
| Landing | This note only, on `viktor/u8-review`. |

Rev.2 puts the corrected wordings of drifts 1, 2, 4, 5, 7, and 8 into the required content. The seven cut outcomes are the right outcomes. The coverage-map marks are the required marks. Three alterations remain, and each one changes what Shen is allowed to claim or to skip.

## Particular checks

### 1. The TLS fixture and `with_tls` (drift 1) — held

The fixture section is the corrected wording. A local TLS server on 127.0.0.1, the same shape as the loopback rustls fixture in `update_fetch_tests.rs`. `FetchSession::with_tls` with exactly two `https://127.0.0.1` origins and a fresh test `TrustRoot`. `set_recovery_key` with the test recovery public key before any revocation. No `FetchSession::open`. No plain HTTP. The payload zip is `udm.exe`, `udm-cli.exe`, and `assets/`. The whole-archive SHA-256 is the `sha256` query parameter of each signed payload URL.

That is the code. `Origin::new` still refuses a non-HTTPS scheme (`update_fetch.rs` lines 75–80). `with_tls` (lines 309–314) takes the caller TLS config and trust root and leaves the system proxy off. `set_recovery_key` (lines 345–349) is the call that installs the test recovery key; `with_tls` leaves recovery empty. The line numbers that round 1 cited for the `sha256` check are not repeated. The check itself is.

### 2. In-crate fault injection, the signature, and the OS-kill finding (drift 2) — held

The fault section keeps the in-crate proof. It forbids a child-process kill under `crates/core/tests` and forbids widening `FailPoint`, `apply_staged_at`, or `journal_write`. The signature is `recover_updater(layout: &InstallLayout, now_unix: i64) -> Result<RecoveryReport, ApplyError>`, called in-process, and it does not launch a binary. That matches `update_apply.rs` lines 1211–1214. `FailPoint` and `apply_staged_at` are still `pub(crate)` (lines 899–906 and 938). `journal_write` is still private (line 455).

The deterministic OS kill is finding 2, not a test. The finding tells the READY report to name the visibility lines in `update_apply.rs` and forbids a production pause. The sentence about the one child that only reaches `Step::NewStaged` is not repeated. The ban on a child-process kill already covers that child, and case 16 names `kill_after_new_staged_awaits_the_first_start_receipt`.

### 3. The seven cuts (drift 3) — outcomes held, the assertion claim does not

The seven bullets match the required outcomes:

- After Prepared, no rename: `DiscardedPrepared`, journal cleared, old bytes untouched, notice `None`.
- Exe-rename gap: journal still `Prepared`, live exe already `udm.exe.old`, recovery restores the exe, `DiscardedPrepared`, and it does not complete forward.
- After OldRenamed, hashes good: `CompletedForward`, journal left at `NewStaged`, `.old` kept, not `Completed`.
- After OldRenamed, staged bytes corrupt: `RolledBack`, notice `Some(ROLLED_BACK_NOTICE)`, old bytes restored.
- After the new exe is in place, after the CLI move, and during asset moves, journal still `OldRenamed`: `CompletedForward`.
- After NewStaged, hashes good: `AwaitingFirstStart`, journal stays `NewStaged`, `.old` retained, no `Completed`, nothing reclaimed.
- After NewStaged, a live file corrupt: `RolledBack` with the notice.

Case 16 is one row, “before the first successful start” included. The assertion list that follows the bullets is the required list: file bytes, journal step or its absence, `RecoveryReport.outcome`, `RecoveryReport.notice`, and a new line in `updater-recovery.log`. The next sentence says those assertions describe the existing tests and that U8 adds no new fault-injection test. That sentence is drift 1 below. The outcomes themselves are not the drift.

### 4. Case 12 end state (drift 4) — held

The case 12 paragraph is the corrected wording. After `apply_staged` the journal is `Step::NewStaged` and the `.old` files are still there. `confirm_successful_start(layout)` returns `ConfirmOutcome::Confirmed { version }`, `current_journal` is `None`, the live bytes are the new build, and the `.old` siblings are gone. The call does not launch a process. A remaining `Step::Completed` row is not the assertion. `two_completed_swaps_never_hold_two_previous_builds` is the one-previous-build rule.

`confirm_successful_start` (`update_apply.rs` lines 1115–1141) writes `Step::Completed`, reclaims, then `journal_clear` at line 1138. `current_journal` is `None` afterwards. The receipt test asserts that at `update_apply_tests.rs` lines 380–388.

### 5. Dual-signature composition (drift 5) — held

The case 13 paragraph is the corrected wording. The harness generates the rotation record and passes the bytes to `accept_rotation_record` before cutover, with the 30-day lead and one release cycle. The fixture serves a manifest signed by both keys. A successor-only manifest is the after-window case, beside the dual-signature case. A client that first accepts the rotation at cutover does not trust the successor. There is no fetch of the rotation record.

`MIN_ROTATION_LEAD_SECS` is 30 days (`update_records.rs` line 31). `accept_rotation_record` takes bytes (`update_fetch.rs` lines 385–401). `fetch` does not download that record.

### 6. The epoch store on hash mismatch (drift 6) — the store sentence held, the assertion did not

The case 4 paragraph says a verified manifest stores `last_seen_epoch` before any payload byte, the partial is gone, nothing extracted remains, `stage` was not called, the epoch file already holds this manifest’s epoch, that store is not a defect, and the test must not assert that the epoch is unchanged. That half is the code: `store_epoch` runs at `update_fetch.rs` line 537, before `fetch_payload`. `WholeFileMismatch` discards the partial at lines 566–569. `MemberMismatch` deletes what it wrote and returns at lines 1225–1229. Neither path calls `stage`.

The assertion half is drift 2 below. “The mismatch refusal” is not the variant `fetch` returns, and “may assert” on case 1 is not the required check.

### 7. Case 10 is a finding (drift 7) — held

Finding 1 is the corrected wording. There is no checks-off switch and no production caller of `fetch`. The zero-hit engine test is forbidden. The switch is not added. The READY report says this, and the map marks the case FINDING. The map row says “Not a test.”

### 8. The twice-run gate (drift 8) — held

The gate paragraph is the corrected wording. The two counted runs are Windows runs on garen-pc, of the READY commit on `shen/u8-verification-harness`, before the Darius dispatch. The report quotes both command lines, both exit codes, and both pass counts, and the counts match. A Linux run is extra and is not that evidence. A workspace `cargo test` of main does not include the harness. The new fixture tests are not `cfg`-skipped on Windows. Shen’s tree cannot produce the run. Garen runs this commit, and the report says so.

The SHA `3eb822b` is not repeated inside that bullet. The header still names it as the code base, and the gate now requires the workspace `cargo test` on the same Windows run of the branch commit, so a run of main cannot stand in. The hard-rule bullet still says the suite passes twice and does not name an OS. The gate is the binding counted-run rule. The parenthetical about the patch relay says “landed branch” after the sentence that names `shen/u8-verification-harness`.

### 9. The coverage map (drift 9) — marks held, three notes did not

The mark column matches the required table on every row: HARNESS-NEW, HARNESS-NEW on the fixture, ALREADY PROVEN, ALREADY PROVEN for the discard, HARNESS-NEW for the refused fetch, FINDING, the case 13 split mark, and “ALREADY PROVEN as a hand-built cut”. Case 16 is one row. No section 4 case was dropped. FINDING on the map is only case 10. The OS-kill is finding 2, beside it, and it is not a new map row.

Rows 1, 2, 3, 5, 6, 7, 8, 11, 14, and 16 still carry the operative obligation. Case 1 is fetch then `stage` over the TLS fixture, and the epoch file is updated before the payload GET. Case 2 serves a one-byte change of a still-parseable signed body, expects `BadSignature`, and expects zero payload hits. Cases 5 through 8 still require the equal version and the lower one, epoch equal, lower, and 0, `valid_until <= now` including equality, and `issued_at` more than one day with exactly one day left to the predicate. Case 15’s “both the completes-forward and the rolls-back tests” identifies `kill_after_old_renamed_completes_forward_when_hashes_verify` and `kill_after_old_renamed_rolls_back_when_the_staged_candidate_is_corrupt`. The exe-rename row names `kill_between_exe_rename_and_journal_write_still_keeps_the_old_build`. The cuts list keeps that gap on journal `Prepared`, separate from “after the new exe is in place”.

Three notes are not the required cells. They are drift 3 below. Row 4’s missing epoch sentence is part of drift 2, not a fourth drift.

## Checked, and not a drift

- The opening summary says the missing proof is fetch, then `stage`, for the cases marked HARNESS-NEW. The map rows are the binding list. Rows 2 and 9 require a refused fetch and zero payload hits. Rows 5 through 8 are refused fetches. Row 13 is the dual-signed manifest after `accept_rotation_record`. Those rows do not gain a `stage` call from the summary.
- The extra workspace `cargo test` is a Windows run of the branch commit. It does not let main’s suite stand in for the harness.
- `stage` is still `stage(layout, payload, trust, now)` (`update_apply.rs` lines 502–507). The case 1 row does not restate the parameter list and does not name a different call.
- Case 14 still names `kill_after_prepared_discards_the_journal_and_keeps_the_old_build`. The prepared-record test is an additional citation, and the kill test is the case.
- The CLI-and-assets row names `kill_during_cli_move_and_during_asset_moves_complete_forward`. That test loops `AfterExeInPlace`, `AfterCliInPlace`, and `DuringAssets { moved: 1 }` and `{ moved: 2 }` (`update_apply_tests.rs` lines 291–297). The cuts list does not call the old-exe rename `AfterExeInPlace`.

## Drifts

### 1. The notice and recovery-log assertions are declared already present. Five of the seven cuts do not assert them.

> Assertions are on file bytes, the journal step or its absence, `RecoveryReport.outcome`, and `RecoveryReport.notice` (`Some(ROLLED_BACK_NOTICE)` only on `RolledBack`, otherwise `None`) — plus that `updater-recovery.log` gained a line for the call. These assertions describe the existing tests the map cites; U8 adds no new fault-injection test.

The first sentence is the required assertion list. The second sentence discharges it. `log_recovery` does append one line when a journal was present (`update_apply.rs` lines 1190–1202 and 1328–1336), and `notice` is `Some(ROLLED_BACK_NOTICE)` only for `RolledBack` (lines 1282–1286 and 1306–1314). The cited tests do not all observe that.

| Cut | Test | Notice | Log line |
|---|---|---|---|
| After Prepared | `kill_after_prepared_discards_the_journal_and_keeps_the_old_build` (lines 173–192) | `None` asserted | `discarded_prepared` asserted |
| Exe-rename gap | `kill_between_exe_rename_and_journal_write_still_keeps_the_old_build` (lines 195–229) | not asserted | not asserted |
| OldRenamed, hashes good | `kill_after_old_renamed_completes_forward_when_hashes_verify` (lines 232–265) | not asserted | not asserted |
| OldRenamed, staged corrupt | `kill_after_old_renamed_rolls_back_when_the_staged_candidate_is_corrupt` (lines 268–288) | `Some(ROLLED_BACK_NOTICE)` asserted | `rolled_back` asserted |
| New exe in place, CLI move, asset moves | `kill_during_cli_move_and_during_asset_moves_complete_forward` (lines 291–312) | not asserted | not asserted; journal step not asserted |
| NewStaged, hashes good | `kill_after_new_staged_awaits_the_first_start_receipt` (lines 315–335) | not asserted | not asserted |
| NewStaged, live file corrupt | `new_staged_with_a_corrupt_live_file_rolls_back_to_the_previous_build` (lines 338–358) | `Some(ROLLED_BACK_NOTICE)` asserted | not asserted |

An integration test under `crates/core/tests` cannot add these assertions. The cuts are `pub(crate)`. The assertions belong on the in-crate tests that already build the cuts. “U8 adds no new fault-injection test” is right about a child kill and wrong as a reason to leave these asserts off.

Corrected wording:

> Keep the seven cuts and the outcomes in this section. For each cut, assert file bytes, the journal step or its absence, `RecoveryReport.outcome`, and `RecoveryReport.notice` (`Some(ROLLED_BACK_NOTICE)` only on `RolledBack`, otherwise `None`). Assert that `updater-recovery.log` gained a line for that call. Do not write that the cited tests already make every one of those assertions. `kill_after_prepared_discards_the_journal_and_keeps_the_old_build` asserts notice `None` and a `discarded_prepared` log line. `kill_after_old_renamed_rolls_back_when_the_staged_candidate_is_corrupt` asserts the notice and a `rolled_back` log line. `new_staged_with_a_corrupt_live_file_rolls_back_to_the_previous_build` asserts the notice and does not read the log. `kill_between_exe_rename_and_journal_write_still_keeps_the_old_build`, `kill_after_old_renamed_completes_forward_when_hashes_verify`, `kill_during_cli_move_and_during_asset_moves_complete_forward`, and `kill_after_new_staged_awaits_the_first_start_receipt` assert neither notice nor the log line. The CLI-and-assets test also does not assert the journal step. Add the missing assertions in `crates/core/src/update_apply_tests.rs`. That file is test code. Adding the assertion does not change the scenario of the test, does not add a child-process kill, and does not widen `FailPoint`, `apply_staged_at`, or `journal_write`. Do not add them under `crates/core/tests`.

### 2. The mismatch epoch check is optional, attached to case 1, and the errors are called a refusal.

> On whole-file or member hash mismatch, `fetch` returns the mismatch refusal, the partial is gone, no extracted file is left behind, and `stage` was not called — and the epoch file already holds this manifest's epoch. That store is not a defect; do not assert the epoch is unchanged. The map states it; the harness composition in case 1 may assert that a later fetch of the same epoch is `Refusal::EpochNotIncreasing`.

`fetch` returns `FetchError::WholeFileMismatch` (`update_fetch.rs` line 569) or `FetchError::MemberMismatch` (line 1229). Those are not `Refusal` variants. `Refusal::EpochNotIncreasing` is what `accept_body` returns when the epoch is not strictly greater (`update_manifest.rs` lines 493–497), and `fetch` surfaces it as `FetchError::Refused` (`update_fetch.rs` line 153).

The required wording says to assert that a later fetch of the same epoch is `Refusal::EpochNotIncreasing`. Rev.2 says case 1 may assert it. Case 1 is the success path. `epoch_is_durable_before_the_first_payload_byte` already reads the epoch on that path (`update_fetch_tests.rs` lines 665–698). `whole_file_hash_mismatch_discards` and `per_file_hash_or_size_mismatch_refuses_the_handoff` (lines 913–970) never read the epoch file. The check that the mismatch path stored the epoch is the one the wording required, and “may” leaves it out.

Map row 4 says the map carries the drift-6 sentence and then names only the two discard tests. The sentence is not in the row. “The map states it” points at a row that does not state it.

Corrected wording:

> Payload hash mismatch, whole archive or one member: `fetch` returns `FetchError::WholeFileMismatch` or `FetchError::MemberMismatch`. The partial is gone, no extracted file is left behind, and `stage` was not called. The epoch file already holds this manifest’s epoch, because acceptance stored it before the payload GET. That store is not a defect. Do not assert that the epoch is unchanged. On this mismatch path, assert that a later fetch of the same epoch returns `FetchError::Refused(Refusal::EpochNotIncreasing { .. })`. The assertion is required. Case 1 does not stand in for it. Coverage-map row 4 carries this sentence, including both `FetchError` variants and the epoch store, along with `whole_file_hash_mismatch_discards` and `per_file_hash_or_size_mismatch_refuses_the_handoff`.

### 3. Three map notes no longer name the proof the required table fixed.

The marks on these rows are unchanged. The notes are not.

Case 9:

> Pass bytes to `accept_revocation_record`, then fetch; expect refusal and zero payload hits. No revocation URL.

The required note expects `Refusal::RevokedKey`. The predicate test asserts that variant (`update_records_tests.rs` lines 450–456). “Refusal” is any failure. A fetch that fails for another reason satisfies the note. `accepting_a_revocation_drops_the_publisher_before_any_fetch` (`update_fetch_tests.rs` lines 1250–1276) never serves a manifest. The required note said that test does not discharge the row. Rev.2 does not.

Case 12:

> With drift-4 end state (below).

The end state is in the case 12 paragraph, and that paragraph names `two_completed_swaps_never_hold_two_previous_builds`. It does not name `successful_start_records_completed_and_reclaims_the_old_build`. That name appears nowhere in Rev.2. That test is the receipt proof (`update_apply_tests.rs` lines 361–388). An ALREADY PROVEN row names the test.

Case 13:

> Per drift 5 (below).

The drift 5 behavior is in the case 13 paragraph, and the mark is still “Predicate ALREADY PROVEN; fixture composition HARNESS-NEW”. The three predicate tests are not named anywhere in Rev.2: `rotation_record_verifies_and_is_adopted_before_cutover`, `either_key_authorizes_during_the_dual_window_and_only_the_new_key_after_it`, and `a_client_that_first_sees_the_announcement_at_cutover_does_not_trust_the_new_key` (`update_records_tests.rs` lines 131, 300, and 223). Without those names the predicate half of the mark has no fixed citation.

Corrected wording:

> Case 9’s note: pass bytes to `accept_revocation_record`, then fetch. Expect `FetchError::Refused(Refusal::RevokedKey { .. })` and zero payload hits. No revocation URL. `accepting_a_revocation_drops_the_publisher_before_any_fetch` does not serve a manifest and does not discharge this row.
>
> Case 12’s note names `successful_start_records_completed_and_reclaims_the_old_build` and `two_completed_swaps_never_hold_two_previous_builds`, with the case 12 end state.
>
> Case 13’s note names `rotation_record_verifies_and_is_adopted_before_cutover`, `either_key_authorizes_during_the_dual_window_and_only_the_new_key_after_it`, and `a_client_that_first_sees_the_announcement_at_cutover_does_not_trust_the_new_key`. The new piece remains the drift 5 fetch of the dual-signed manifest after `accept_rotation_record`.

## Verdict

**U8 REVISE. 3 drifts.** Rev.2 is not dispatchable until the assertion sentence, the mismatch epoch check, and those three map notes are the corrected wordings above.
