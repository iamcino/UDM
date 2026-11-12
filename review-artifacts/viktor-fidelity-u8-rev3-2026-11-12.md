# Viktor fidelity review — U8 verification-harness rev.3

| | |
|---|---|
| Verdict | **U8 CONFIRM. 0 drifts.** |
| Date | 2026-11-12 |
| Reviewer | Viktor, one-off. Same basis as rounds 1 and 2: the 2026-11-12 19:37 formation still routes envelope fidelity to Sona, and Cino granted this envelope to Viktor at 20:43 +07. The formation is unchanged. |
| Rev.3 | `u8-envelope-rev3.md` (worktree root). Not edited. Nothing dispatched to Shen. |
| Prior verdict | `review-artifacts/viktor-fidelity-u8-rev2-2026-11-12.md`, commit `048aa70`, 3 drifts. On main as `bcda052`. |
| Authority | U2 design REV1 `review-artifacts/shen-u2-design-2026-11-09.md`, section 4 (the harness), section 2.3 (journal steps and recovery), section 2.5 (payload and install layout). Code at `3eb822b`: `crates/core/src/update_fetch.rs`, `update_apply.rs`, `update_apply_tests.rs`, `update_manifest.rs`, `update_fetch_tests.rs`, `update_records_tests.rs`. |
| Landing | This note only, on `viktor/u8-review`. |

Rev.3 puts the three round-2 corrected wordings into the required content. The diff against Rev.2 is those three sites, the base pointer, and one “where it lives” bullet that makes the assertion file executable. No other section moved. Nothing new lets Shen skip an assertion, discharge a row with the wrong test, or widen production code.

## Particular checks

### 1. Fault-injection assertions (round-2 drift 1) — held

The seven cut outcomes are the Rev.2 outcomes, unchanged. The sentence that discharged them is gone. In its place the section requires, for each cut, file bytes, the journal step or its absence, `RecoveryReport.outcome`, `RecoveryReport.notice` (`Some(ROLLED_BACK_NOTICE)` only on `RolledBack`, otherwise `None`), and a new line in `updater-recovery.log`.

It states that the cited tests do not already make every one of those assertions, and it names the split that the code still has:

- `kill_after_prepared_discards_the_journal_and_keeps_the_old_build` asserts notice `None` and a `discarded_prepared` log line (`update_apply_tests.rs` lines 186 and 191).
- `kill_after_old_renamed_rolls_back_when_the_staged_candidate_is_corrupt` asserts the notice and a `rolled_back` log line (lines 282 and 287).
- `new_staged_with_a_corrupt_live_file_rolls_back_to_the_previous_build` asserts the notice and does not read the log (line 352; no `recovery_log` read).
- `kill_between_exe_rename_and_journal_write_still_keeps_the_old_build`, `kill_after_old_renamed_completes_forward_when_hashes_verify`, `kill_during_cli_move_and_during_asset_moves_complete_forward`, and `kill_after_new_staged_awaits_the_first_start_receipt` assert neither notice nor the log line.
- The CLI-and-assets test also does not assert the journal step (lines 291–312).

The missing assertions are added in `crates/core/src/update_apply_tests.rs`. That file is the `#[cfg(test)]` module included from `update_apply.rs` line 1342. Adding the assertion does not change the scenario, does not add a child-process kill, and does not widen `FailPoint`, `apply_staged_at`, or `journal_write`. They are not added under `crates/core/tests`. `log_recovery` still appends one line whenever a journal was present (`update_apply.rs` lines 1328–1336), and every one of the seven cuts has a journal, so the log assertion is reachable without a production change.

### 2. Mismatch path and row 4 (round-2 drift 2) — held

The case-4 bullet is the corrected wording. `fetch` returns `FetchError::WholeFileMismatch` or `FetchError::MemberMismatch`. The partial is gone, no extracted file is left behind, and `stage` was not called. The epoch file already holds this manifest’s epoch because acceptance stored it before the payload GET. That store is not a defect. Do not assert that the epoch is unchanged. On this mismatch path, a later fetch of the same epoch returns `FetchError::Refused(Refusal::EpochNotIncreasing { .. })`. The assertion is required. Case 1 does not stand in for it.

That is the code. `store_epoch` runs at `update_fetch.rs` line 537, before `fetch_payload`. `WholeFileMismatch` returns at line 569. `MemberMismatch` returns at line 1229. `Refusal` converts to `FetchError::Refused` (line 153). `accept_body` returns `Refusal::EpochNotIncreasing` when the epoch is not strictly greater (`update_manifest.rs` lines 493–497). `whole_file_hash_mismatch_discards` and `per_file_hash_or_size_mismatch_refuses_the_handoff` (`update_fetch_tests.rs` lines 913–970) still do not read the epoch file.

Coverage-map row 4 carries that sentence: both `FetchError` variants, the discard, the epoch store, and the later-fetch assertion `FetchError::Refused(Refusal::EpochNotIncreasing { .. })` on this mismatch path, along with those two tests. The mark keeps the discard as ALREADY PROVEN and marks the epoch assertion HARNESS-NEW on the mismatch path. “May” and “the mismatch refusal” are gone. Case 1 is not the place the assertion is allowed to live.

### 3. Map rows 9, 12, and 13 (round-2 drift 3) — held

The marks on these rows are unchanged.

Case 9’s note passes bytes to `accept_revocation_record`, then fetches, and expects `FetchError::Refused(Refusal::RevokedKey { .. })` and zero payload hits. No revocation URL. `accepting_a_revocation_drops_the_publisher_before_any_fetch` does not serve a manifest and does not discharge the row. `verify_governed` returns `Refusal::RevokedKey` (`update_manifest.rs` lines 442–445). The named fetch test stops before any manifest (`update_fetch_tests.rs` lines 1250–1276). The predicate test asserts the variant (`update_records_tests.rs` lines 450–456) and is not offered as the row.

Case 12’s note names `successful_start_records_completed_and_reclaims_the_old_build` and `two_completed_swaps_never_hold_two_previous_builds`, with the case 12 end state. The end-state paragraph is the Rev.2 paragraph, unchanged. The receipt test asserts `Step::NewStaged` and the `.old` files after `apply_staged`, then `ConfirmOutcome::Confirmed`, `current_journal` `None`, the live bytes, and the `.old` siblings gone (`update_apply_tests.rs` lines 361–388).

Case 13’s note names `rotation_record_verifies_and_is_adopted_before_cutover`, `either_key_authorizes_during_the_dual_window_and_only_the_new_key_after_it`, and `a_client_that_first_sees_the_announcement_at_cutover_does_not_trust_the_new_key`. The new piece remains the drift-5 fetch of the dual-signed manifest after `accept_rotation_record`. The case-13 paragraph is the Rev.2 paragraph, unchanged. The mark is still “Predicate ALREADY PROVEN; fixture composition HARNESS-NEW”.

## Checked, and not a drift

- The base line now says private main `bcda052`, code base `3eb822b`, and that `218ef58` and `bcda052` add only the two fidelity artifacts. `git diff --stat 3eb822b bcda052` is those two files. The harness still stands on the same code.
- “Where it lives” now lists assertion additions in `crates/core/src/update_apply_tests.rs`, in-crate test code, per the fault-injection section, without changing the scenario. The following bullet still forbids a change to any existing test’s meaning, a new crate, and a workspace membership change. The new bullet does not authorize edits outside that file.
- Row 4’s mark half “HARNESS-NEW for the epoch assertion on the mismatch path” is the required assertion, not a second staging case. The row says `stage` was not called. The opening summary’s “then `stage`” does not attach to that half. The same rule already kept `stage` off rows 2, 5 through 8, 9, and 13.
- “Do not assert that the epoch is unchanged” and “Case 1 does not stand in for it” sit in the case-4 bullet. The row places the later-fetch assertion on the mismatch path and names the `Refused` variant. The assertion is not optional, and case 1 is not a substitute.
- `kill_between_exe_rename_and_journal_write_still_keeps_the_old_build` also does not assert the journal after recovery (lines 221–228). The envelope does not claim that it does. “For each cut, assert the journal step or its absence” still covers that cut. The CLI-and-assets callout is the extra gap the corrected wording named.
- The fixture, the `recover_updater` signature, the seven outcomes, findings 1 and 2, the hard rules, the Windows twice-run gate, and map rows 1–3, 5–8, 10, 11, and 14–16 are unchanged from Rev.2.

## Verdict

**U8 CONFIRM. 0 drifts.** Rev.3 is the dispatchable wording of the three round-2 corrections. This note does not dispatch it.
