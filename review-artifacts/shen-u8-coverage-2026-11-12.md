# U8 coverage map — updater verification harness (design section 4)

Unit U8 of the U2 chain, envelope rev.3. Branch
`shen/u8-verification-harness`, code base `3eb822b` (U1–U7 merged).

Every section-4 case is marked ALREADY PROVEN (an existing test
discharges it; the file and test are named), HARNESS-NEW (a new test
in `crates/core/tests/u8_verification_harness.rs` serves the bytes
over the loopback TLS fixture), or FINDING (not a test; carried in
the READY report). No case is dropped; case 16 is one row.

The new fixture lives in `crates/core/tests/common/u8_fixture.rs`:
a TLS server pair on 127.0.0.1, sessions built with
`FetchSession::with_tls` (never `open`), fresh test keys only, and a
payload zip carrying `udm.exe`, `udm-cli.exe` and `assets/`, with the
whole-archive SHA-256 in the `sha256` query parameter of the signed
payload URL.

Surface note for the refusal rows: `FetchSession::fetch` aggregates
per-origin failures into `FetchError::OriginsExhausted`, embedding
each origin's refusal verbatim. The harness asserts that aggregated
shape (refusal named for both origins, zero payload hits where
required) and, over the same served bytes, the exact `Refusal`
variant from `Manifest::verify_governed` with the session's own
trust decision. The per-origin refusal is the variant named in each
row.

| Section 4 case | Mark | Evidence |
|---|---|---|
| 1. Valid manifest, then held staging | HARNESS-NEW | `case01_valid_manifest_fetch_then_stage` — fetch over the fixture composed with `stage`; the epoch file holds epoch 7 when the payload GET is served; staged bytes match the payload, live bytes remain the old build, no journal exists. |
| 2. Tampered manifest | HARNESS-NEW on the fixture | `case02_tampered_manifest_is_bad_signature` — one-byte change to a still-parseable signed body; `Refusal::BadSignature` on both origins and zero payload hits. Predicate already proven in-crate: `tampered_after_signing_is_bad_signature` (`crates/core/src/update_manifest.rs` tests). |
| 3. Wrong key | ALREADY PROVEN | `manifest_refusal_prevents_any_payload_request` (`crates/core/src/update_fetch_tests.rs`); `wrong_key_is_refused` (`crates/core/src/update_manifest.rs` tests). |
| 4. Payload hash mismatch | ALREADY PROVEN for the discard; HARNESS-NEW for the epoch assertion on the mismatch path | Discard: `whole_file_hash_mismatch_discards`, `per_file_hash_or_size_mismatch_refuses_the_handoff` (`crates/core/src/update_fetch_tests.rs`). Epoch assertion: `case04_whole_file_mismatch_keeps_epoch_and_replay_is_refused`, `case04_member_mismatch_keeps_epoch_and_replay_is_refused`. Full sentence: `fetch` returns `FetchError::WholeFileMismatch` or `FetchError::MemberMismatch`; the partial is gone, no extracted file is left behind, `stage` was not called; the epoch file already holds this manifest's epoch because acceptance stored it before the payload GET (that store is not a defect); on this mismatch path the harness asserts that a later fetch of the same epoch returns the replay refusal (`Refusal::EpochNotIncreasing`, aggregated by `fetch` as `OriginsExhausted`). |
| 5. Downgrade | HARNESS-NEW on the fixture | `case05_downgrade_equal_and_lower_versions_refused` — served equal version (0.1.5) and lower version (0.1.0) against installed 0.1.5; both `Refusal::VersionNotIncreasing`, zero payload hits. |
| 6. Epoch replay | HARNESS-NEW on the fixture | `case06_epoch_replay_equal_lower_and_zero_refused` — epochs 6 (equal), 5 (lower) and 0 against stored epoch 6; all `Refusal::EpochNotIncreasing`, zero payload hits. |
| 7. Expired `valid_until` | HARNESS-NEW on the fixture | `case07_expired_valid_until_including_equality_refused` — `valid_until == now` and `valid_until == now - 1`; both `Refusal::Expired`. |
| 8. `issued_at` more than 1 day ahead | HARNESS-NEW on the fixture | `case08_issued_at_more_than_one_day_ahead_refused` — served case is two days ahead (`Refusal::IssuedTooFarAhead`); exactly one day ahead is accepted by the predicate, shown by a successful fetch in the same test. |
| 9. Revoked key | HARNESS-NEW for the refused fetch | `case09_revoked_key_fetch_refused` — revocation bytes passed to `accept_revocation_record` first (recovery key installed via `set_recovery_key`); fetch refused with `Refusal::RevokedKey` on both origins and zero payload hits. No revocation URL. |
| 10. Checks off, zero sockets | FINDING | No checks-off switch exists and no production caller invokes `fetch`; there is nothing to switch off and no surface whose silence could be measured. Not a harness test; the READY report carries this as finding 1. |
| 11. Staging does not swap | ALREADY PROVEN | `staging_holds_the_candidate_and_touches_nothing_live` (`crates/core/src/update_apply_tests.rs`). The fetch-then-stage composition is case 1, not a second swap test. |
| 12. Receipt and reclaim | ALREADY PROVEN | `successful_start_records_completed_and_reclaims_the_old_build`, `two_completed_swaps_never_hold_two_previous_builds` (`crates/core/src/update_apply_tests.rs`). End state: after `apply_staged` the journal is `Step::NewStaged` with `.old` files present; `confirm_successful_start` returns `ConfirmOutcome::Confirmed`, the journal is gone afterwards, live bytes are the new build, `.old` siblings are reclaimed; no `Step::Completed` row remains. |
| 13. Dual-signature transition | Predicate ALREADY PROVEN; fixture composition HARNESS-NEW | Predicates (`crates/core/src/update_records.rs` tests): `rotation_record_verifies_and_is_adopted_before_cutover`, `either_key_authorizes_during_the_dual_window_and_only_the_new_key_after_it`, `a_client_that_first_sees_the_announcement_at_cutover_does_not_trust_the_new_key`. Composition: `case13_dual_signed_manifest_fetch_after_rotation` — rotation bytes adopted via `accept_rotation_record` before cutover (30-day lead, announced epoch 6 → cutover epoch 7); the fixture serves a dual-signed manifest inside the window, verified with both signer pins; a successor-only manifest is served after the window beside it; a client first accepting the record at cutover is refused. No fetch of the rotation record. |
| 14. Kill after Prepared | ALREADY PROVEN | `kill_after_prepared_discards_the_journal_and_keeps_the_old_build` (`crates/core/src/update_apply_tests.rs`) — outcome `DiscardedPrepared`, notice `None`, journal cleared, `discarded_prepared` log line. |
| 15. Kill after OldRenamed | ALREADY PROVEN | `kill_after_old_renamed_completes_forward_when_hashes_verify` (`CompletedForward`, journal left at `NewStaged`, `.old` kept) and `kill_after_old_renamed_rolls_back_when_the_staged_candidate_is_corrupt` (`RolledBack`, `Some(ROLLED_BACK_NOTICE)`), both in `crates/core/src/update_apply_tests.rs`. Notice and recovery-log assertions completed by U8 where they were missing. |
| 16. Kill after NewStaged (= before the first successful start) | ALREADY PROVEN | One row: `kill_after_new_staged_awaits_the_first_start_receipt` (`AwaitingFirstStart`, journal stays `NewStaged`, `.old` retained, nothing reclaimed) and `new_staged_with_a_corrupt_live_file_rolls_back_to_the_previous_build` (`RolledBack` with the notice), both in `crates/core/src/update_apply_tests.rs`. Notice and recovery-log assertions completed by U8 where they were missing. |
| Kill during the `udm.exe` rename | ALREADY PROVEN as a hand-built cut | `kill_between_exe_rename_and_journal_write_still_keeps_the_old_build` (`crates/core/src/update_apply_tests.rs`) — journal still `Prepared`, live exe already `udm.exe.old`; recovery restores the exe, `DiscardedPrepared`, does not complete forward. Notice and recovery-log assertions added by U8. |
| Kill during the `udm-cli.exe` move / asset moves | ALREADY PROVEN | `kill_during_cli_move_and_during_asset_moves_complete_forward` (`crates/core/src/update_apply_tests.rs`) — journal still `OldRenamed` at the cut; `CompletedForward`. Notice, journal-step and recovery-log assertions added by U8. |
| Deterministic OS-process kill at the intermediate cuts | FINDING | The cut points are `pub(crate)` (`FailPoint` at `crates/core/src/update_apply.rs:899`, `apply_staged_at`, and the private `journal_write` at `crates/core/src/update_apply.rs:455`); the public apply path does not pause, and a deterministic OS kill cannot be timed to an intermediate cut without widening that visibility or adding a production pause — both forbidden in U8. The in-crate fault-injection proof above stands as the evidence. Carried in the READY report as finding 2. |

Assertion completion (envelope, fault-injection section): the
seven cuts keep their own outcomes. U8 adds the missing assertions
in `crates/core/src/update_apply_tests.rs` only — `RecoveryReport.notice`
(`Some(ROLLED_BACK_NOTICE)` only on `RolledBack`, otherwise `None`),
the `updater-recovery.log` line each recovery call appends
(`discarded_prepared`, `completed_forward`, `awaiting_first_start`,
`rolled_back`), and the journal step for the CLI/asset-move cut.
Adding an assertion does not change any test's scenario.
