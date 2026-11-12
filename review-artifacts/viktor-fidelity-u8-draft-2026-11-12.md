# Viktor fidelity review — U8 verification-harness draft (not issued)

| | |
|---|---|
| Verdict | **U8 REVISE. 9 drifts.** |
| Date | 2026-11-12 |
| Reviewer | Viktor, one-off. The 2026-11-12 19:37 formation still routes envelope fidelity to Sona. Her opencode channel is down (every run dies at init with a read error). Cino granted this one envelope to Viktor in the UDM chat at 20:43 +07. The formation is unchanged. |
| Draft | `u8-envelope-draft.md` (worktree root). Not edited. Nothing dispatched to Shen. |
| Authority | U2 design REV1 `review-artifacts/shen-u2-design-2026-11-09.md`, section 4 (the harness), section 2.3 (journal steps and recovery), section 2.5 (payload and install layout). Code at `3eb822b`. |
| Landing | This note only, on `viktor/u8-review`. |

The comparison is statement by statement. A case the envelope tells Shen to prove has to be the case section 4 names, and it has to be reachable with the entry points that exist. A behaviour the unit tests already prove has to stay marked that way. House process that adds no design rule is not a drift.

## Fault injection, as asked

A test target under `crates/core/tests` can spawn a process and `Child::kill` works on Windows. It cannot stop that process at the named cuts.

`apply_staged` (`update_apply.rs` lines 921–922) calls `apply_staged_at(layout, None, None)`. The cut points live on `FailPoint` and `apply_staged_at`, both `pub(crate)` (lines 899–906 and 938). `journal_write` is private (line 455). An integration test is a different crate. It does not see those items, and `#[cfg(test)]` inside the library is not linked into it.

`apply_staged` writes `Step::Prepared`, renames, writes `Step::OldRenamed`, moves every file, writes `Step::NewStaged`, and returns. Nothing in that function waits. The journal file is opened and closed on each write (`Database` dropped at the end of `journal_write`), so another process can observe a step only in the gap before the next syscall. That gap is not a synchronization point. The draft’s own rule forbids sleeping to catch it. Polling `current_journal` therefore cannot deterministically hit Prepared, OldRenamed, the exe rename, the CLI move, or an asset move.

`recover_updater` is not `recover_updater()`. It is `recover_updater(layout: &InstallLayout, now_unix: i64) -> Result<RecoveryReport, ApplyError>` (lines 1211–1214). It reconciles the journal in the caller. It does not launch `udm.exe`.

`spawn_helper` (line 1080) is not this child. It spawns `udm-updater-helper.exe` from the install directory. No helper in this repo performs the swap. A missing helper returns `ApplyError::HelperMissing` (`helper_spawn_reports_a_missing_helper`).

Making `FailPoint` public, or adding a pause so an external kill can land, is a production change. U8 forbids that. The journal outcomes are already proven in-crate. They are cited under drift 9. They are not a new child-kill suite.

One child shape does work, and it only repeats an existing test: the child calls public `apply_staged` and exits, the parent calls `recover_updater(layout, now)`. The journal is already `Step::NewStaged`. Recovery returns `AwaitingFirstStart`. That is case 16, already proven by `kill_after_new_staged_awaits_the_first_start_receipt`.

## Lines that hold

- U8 is test code and fixtures. A defect the harness finds is reported and not fixed here. No new crate, no workspace membership change, no rewrite of an existing test’s meaning. That matches the draft’s own rule and section 4’s harness, not a behaviour change.
- There is still no production caller of `FetchSession::fetch`, `stage`, `apply_staged`, or `recover_updater`. The harness call stands in for the user action. Inventing a GUI or a CLI check would be the later package in section 3.
- The four phase names in the code are `Step::Prepared`, `Step::OldRenamed`, `Step::NewStaged`, and `Step::Completed` (`update_apply.rs` lines 81–91). Prepared is before any rename. OldRenamed means the live exe is already `.old` and the new exe is not in place. NewStaged means every new file is in place. Completed is the first-start receipt.
- Case 9’s revocation path is the one U5 built. `FetchSession::accept_revocation_record` takes caller-supplied bytes (lines 408–419). `fetch` does not download a revocation. `revocation_is_signed_by_the_recovery_key_and_then_blocks_that_publisher` asserts `Refusal::RevokedKey`.
- Cases 2, 3, 5, 6, 7, and 8 name the right refusals: bad signature after the signed bytes change, unknown or non-verifying key, version not strictly greater, epoch not strictly greater (equal or lower, and epoch 0), `valid_until <= now`, and `issued_at` more than one day ahead. The predicates are in `accept_body` (`update_manifest.rs` lines 491–532) and the manifest tests named in drift 9.
- Case 11 is the staging rule. `stage` copies into `staging/` and does not rename live files (lines 495–507). `staging_holds_the_candidate_and_touches_nothing_live` proves it. Only `apply_staged` swaps.
- Section 4 lists “valid manifest accepted” twice, once under fixtures and once under positive tests. The draft’s case 1 is that case once. That is not double-counting.
- The privacy/docs sentence at the end of section 4 is U7, already merged at `a9ee02e`. Leaving it out of U8 is correct.
- The trampoline helper is section 2.3, not a section 4 case. The draft does not add it.
- TEST keys, no checked-in private key, and a grep that the O3 pin strings are absent from the harness sources, are the right custody rule. `FetchSession::with_tls` is how a test root is injected (`update_fetch.rs` lines 305–314). It does not put the publisher pin into the TLS roots.
- Loopback, no external call, and no wall-clock sleep used as a lockstep, stay. The conflict is drift 2: a kill timed by polling the journal needs the sleep the draft forbids, and is still a race.

## Drifts

### 1. The fixture is a plain HTTP server. The fetch client refuses that scheme, and `open` is the wrong constructor.

> Mock-server fixtures — a local test HTTP server serves signed manifests and payload archives
>
> Loopback only: the fixture server binds 127.0.0.1

Section 4 does say “local HTTP”. The landed client does not. `Origin::new` returns `FetchError::NotHttps` for any scheme other than `https` (`update_fetch.rs` lines 74–79). A server that speaks plain HTTP on 127.0.0.1 cannot be an origin. `FetchSession` holds exactly two origins (line 268).

`FetchSession::open` (lines 288–302) installs `TrustRoot::pinned()`, the compiled recovery pin, and `system_proxy: true`. That uses the O3 pins as trust and can send the manifest URL, nonce included, through the system proxy. The test constructor is `FetchSession::with_tls` (lines 309–314): caller TLS config, caller trust root, system proxy off. Recovery for a revocation is `set_recovery_key` with the test recovery public key (lines 345–349). `with_tls` leaves recovery empty until that call.

The archive section 2.5 requires, and the swap sorts on, is `udm.exe`, `udm-cli.exe`, and `assets/`. `apply_staged_at` debug-asserts that the first journal file is `udm.exe` (lines 1011–1012). `cargo test` runs that assert.

Corrected wording:

> Mock-server fixtures — a local TLS server on 127.0.0.1, the same shape as the loopback rustls fixture in `update_fetch_tests.rs`. The session is `FetchSession::with_tls` with exactly two `https://127.0.0.1` origins (two ports, or one server registered twice) and a fresh test `TrustRoot`. Call `set_recovery_key` with the test recovery public key before any revocation. Do not call `FetchSession::open`. Do not speak plain HTTP. The payload zip contains `udm.exe`, `udm-cli.exe`, and `assets/`, matching section 2.5. The whole-archive SHA-256 travels in the `sha256` query parameter of each signed payload URL, which is the field `fetch` checks (`update_fetch.rs` lines 17–20 and 566–569).

### 2. The child-kill method cannot be run, and `recover_updater()` is not the function that exists.

> Fault injection — a child process performs the apply; the harness terminates it at each named point and then invokes `recover_updater()` itself as the simulated next launch

Evidence is the section above. `crates/core/tests` can kill a child. It cannot aim that kill at Prepared, OldRenamed, the exe rename, the CLI move, or an asset move, because those cuts are `pub(crate)` and the public apply path does not pause. `recover_updater()` with an empty argument list does not compile. Promoting `FailPoint` or `apply_staged_at`, or inserting a production pause, breaks the no-production-change rule.

The in-crate tests already return `ApplyError::FaultInjected` at those cuts and then call `recover_updater(&layout, NOW)`. That is an in-process stand-in for a kill, not an OS process death. It is the proof that exists. U8 does not replace it with a racy child.

Corrected wording:

> Fault injection stays the in-crate proof already on main. Do not add a child-process kill under `crates/core/tests`, and do not widen `FailPoint`, `apply_staged_at`, or `journal_write` to public. `recover_updater` is `recover_updater(layout: &InstallLayout, now_unix: i64) -> Result<RecoveryReport, ApplyError>`. The harness, or the existing test, calls it in-process. It does not launch a binary. A deterministic OS kill at the intermediate cuts is a finding: report it, name these visibility lines, and do not change production code to create the window. The one child that exits after public `apply_staged` only reaches `Step::NewStaged`, which `kill_after_new_staged_awaits_the_first_start_receipt` already covers.

### 3. One “either new or old” sentence flattens the cuts, drops the rollback notice, and case 17 counts four cuts as one, including a repeat of case 16.

> After each kill: recovery runs, and the install ends either fully on the new build (hashes verified) or fully restored to the previous build — never half-swapped; a local recovery log entry exists. Assertions are on file bytes and journal state, not on log text.
>
> 17. Kill during the `udm.exe` rename; during the `udm-cli.exe` move; during asset moves; before the first successful start.

Section 4, and the confirmed U4 wording, keep each marker’s outcome. “Not on log text” drops the local log entry section 4 requires, and it drops the user notice. The notice is not a GUI. It is `RecoveryReport.notice`: `Some` of `ROLLED_BACK_NOTICE` only for `RecoveryOutcome::RolledBack` (`update_apply.rs` lines 77 and 1282–1286, 1306–1314). Other outcomes set `notice: None`. `log_recovery` appends one line to `layout.recovery_log()` (`updater-recovery.log`) whenever a journal was present (lines 1190–1202 and 1328–1336).

The cuts do not share an end state:

- After Prepared, with no rename: `DiscardedPrepared`, journal cleared, old bytes untouched, notice `None`. `kill_after_prepared_discards_the_journal_and_keeps_the_old_build`.
- During the `udm.exe` rename: the journal is still `Prepared`, and the live exe is already `udm.exe.old`. There is no `FailPoint` in that gap. `kill_between_exe_rename_and_journal_write_still_keeps_the_old_build` hand-builds it through private `journal_write` (test lines 195–228). Recovery restores the exe and returns `DiscardedPrepared`. It does not complete forward.
- After OldRenamed, hashes good: `CompletedForward`, journal left at `NewStaged`, `.old` files kept. Not `Completed`. `kill_after_old_renamed_completes_forward_when_hashes_verify`.
- After OldRenamed, staged bytes corrupt: `RolledBack`, notice `Some(ROLLED_BACK_NOTICE)`, old bytes restored. `kill_after_old_renamed_rolls_back_when_the_staged_candidate_is_corrupt`.
- After the new exe is in place, after the CLI move, and during asset moves: the journal is still `OldRenamed`. Recovery completes forward. `kill_during_cli_move_and_during_asset_moves_complete_forward`, fail points `AfterExeInPlace`, `AfterCliInPlace`, and `DuringAssets { moved: 1 }` and `{ moved: 2 }`. “During the `udm.exe` rename” is the hand-built Prepared gap, not `AfterExeInPlace`.
- After NewStaged, hashes good: `AwaitingFirstStart`, journal stays `NewStaged`, `.old` retained. Recovery does not write `Completed` and does not reclaim. `kill_after_new_staged_awaits_the_first_start_receipt`.
- After NewStaged, a live file corrupt: `RolledBack` with the notice. `new_staged_with_a_corrupt_live_file_rolls_back_to_the_previous_build`.

“Before the first successful start” is the good NewStaged state. It is case 16 again. `confirm_successful_start` is a separate call. Nothing in the crate launches the new image and dies inside that launch.

Corrected wording:

> Keep seven cuts, each with the outcome above. Do not fold them into “new build or previous build”. Assert file bytes, the journal step or its absence, `RecoveryReport.outcome`, and `RecoveryReport.notice` (`Some(ROLLED_BACK_NOTICE)` only on `RolledBack`, otherwise `None`). Assert that `updater-recovery.log` gained a line for that call. Case 16 is the NewStaged cut, including “before the first successful start”. Do not number that cut again. The exe-rename cut is the Prepared-plus-exe-already-`.old` state. The CLI move and each asset move are their own cuts, journal still `OldRenamed`, recovery `CompletedForward`.

### 4. Case 12 says the journal ends at its completed state. The receipt clears the journal and does not start a process.

> after apply and the first-successful-start receipt through the API the code actually exposes, the journal reaches its completed state and the previous build is reclaimed per the U4 rules.

`confirm_successful_start(&InstallLayout)` (lines 1115–1141) is that API. On `Step::NewStaged` it checks the live hashes, writes `Step::Completed`, reclaims `.old`, then `journal_clear`. The value it returns is `ConfirmOutcome::Confirmed { version }`. `current_journal` is `None` afterwards. `successful_start_records_completed_and_reclaims_the_old_build` asserts that (test lines 380–388). A second call returns `NothingPending`.

The function does not spawn `udm.exe`, does not read a version the process prints, and does not wait for a UI or CLI ready state. Section 2.3’s “launches, reports its version, and reaches ready state” has no caller. Asserting `step == Completed` after the call fails. Treating that clear as a defect would be a false finding.

Corrected wording:

> After `apply_staged`, the journal is `Step::NewStaged` and the `.old` files are still there. `confirm_successful_start(layout)` then returns `ConfirmOutcome::Confirmed { version }`, `current_journal` is `None`, the live bytes are the new build, and the `.old` siblings are gone. The call does not launch a process. Do not assert that a `Step::Completed` row remains. `two_completed_swaps_never_hold_two_previous_builds` is the one-previous-build rule.

### 5. Case 13 replaces the dual-signature manifest and sends the harness looking for a rotation download.

> a rotation announced under the old pin is accepted by a client trusting only the old pin, the new pin is recorded, and a later manifest signed by the successor verifies (U5 semantics, exercised end to end over the fixture server).

Section 4’s positive case is “dual-signature transition manifest accepted by an old-pin client that records the new pin.” Section 2.1: during the window the manifest carries two signatures. The new pin is recorded from a rotation record, not from the manifest. `FetchSession::accept_rotation_record` takes bytes (lines 385–401). Nothing in `fetch` downloads that record. A fixture the client is expected to GET a rotation from would need a new production downloader.

The landed window is not “record the pin, then any later successor signature works.” `MIN_ROTATION_LEAD_SECS` is 30 days (`update_records.rs` line 31). The record must be accepted strictly before cutover (`accept_rotation_record` docs, lines 383–384). `either_key_authorizes_during_the_dual_window_and_only_the_new_key_after_it` accepts old-only, successor-only, and both during the window, and only the successor after it. `a_client_that_first_sees_the_announcement_at_cutover_does_not_trust_the_new_key` is the closed failure. No fetch test calls `accept_rotation_record`.

Corrected wording:

> Dual-signature transition, U5 rules, not a successor-only shortcut. The harness generates the rotation record and passes the bytes to `accept_rotation_record` before cutover, with the 30-day lead and one release cycle the records tests use. The fixture serves a manifest signed by both the old key and the successor. A client whose trust started at the old pin verifies it and already has the successor recorded from that rotation call. A manifest signed only by the successor is the after-window case, included beside the dual-signature case, not instead of it. A client that first accepts the rotation at cutover does not trust the successor. Do not add a fetch of the rotation record.

### 6. Case 4 stops at “archive discarded, nothing staged” and hides the epoch write that already committed.

> Payload hash mismatch: archive discarded, nothing staged.

A manifest that verifies stores `last_seen_epoch` before any payload byte (`update_fetch.rs` lines 535–537). `WholeFileMismatch` then deletes `.u3-payload.partial` and returns (lines 566–569). Member mismatches delete what they wrote and discard the partial (`place_members` lines 1225–1229, `fetch_payload` lines 573–577). `fetch` never calls `stage`, so “nothing staged” is true of every fetch, including the success path. The staged tree appears only after `stage`.

`whole_file_hash_mismatch_discards` and `per_file_hash_or_size_mismatch_refuses_the_handoff` prove the discard. They do not assert the epoch. An author who expects the epoch to roll back will fail the test and, under the stop-and-report rule, file the designed U3 write as a defect.

Signature, version, epoch, expiry, skew, and revoked-key refusals happen inside `verify_governed`, before `store_epoch`. Those refusals do not advance the epoch. The hash mismatch is the case that does.

Corrected wording:

> Payload hash mismatch, whole archive or one member: `fetch` returns `WholeFileMismatch` or `MemberMismatch`, the partial is gone, no extracted file is left behind, and `stage` was not called. The epoch file already holds this manifest’s epoch, because acceptance stored it before the payload GET. That store is not a defect. Do not assert that the epoch is unchanged. Assert that a later fetch of the same epoch is `Refusal::EpochNotIncreasing`.

### 7. Case 10 replaces “checks off” with a test that cannot fail.

> No-fetch means zero sockets: a full engine run that never invokes the update flow makes zero connections to the fixture server (the fixture counts its own hits; the count must be 0).

Section 4 says “check-off means zero sockets (no outbound connection during a full engine run with checks off).” Section 2.2’s check switch, the GUI “Check for Updates” control, and `udm-cli update check` were not built. No production caller constructs a `FetchSession`. The running `udm` and `udm-cli` binaries are not given the fixture’s URL, so a hit count of 0 does not show that a disabled check stayed quiet. It shows that nothing knew the address. Wiring a check switch, or pointing the engine at the fixture, is a production change.

Corrected wording:

> Case 10 is a finding, not a harness test. There is no checks-off switch and no production caller of `fetch`. Do not write a test that starts the engine against a fixture it was never configured to call and treats a zero hit count as proof. Do not add the switch. The READY report says this in those words, and the coverage map marks the case FINDING.

### 8. The counted runs are not pinned to a Windows run of this harness. A Linux green, or a Windows run of main, can stand in for it.

> The U8 test target green, run twice, exact counts both runs.
>
> Full workspace `cargo test` green on a Windows run (Garen's, on the landed branch), exact counts.
>
> A Linux-only green is not sufficient evidence. The READY report must include a Windows run of the harness — Garen runs it on the landed branch on garen-pc before the Darius dispatch if the author's tree cannot.

The hard rule says the right thing and the gates do not enforce it. The twice-run sentence names no OS. “Landed branch” is also what this repo calls main after a merge. Main `3eb822b` does not contain the harness. A Linux double-run of the new target, plus Garen’s workspace test of main, satisfies those two bullets and never runs the new tests on Windows.

U4’s Windows failure was not a missing kill API. Staging copies and the finish sync met `PermissionDenied` from a scanner and from `FlushFileBuffers` on a read-only handle (`update_apply.rs` lines 564–588). Linux takes the first attempt. A Linux pass of a harness that calls `stage` does not show that. The journal unit tests are already on main and are not a substitute for the new composition on garen-pc.

Corrected wording:

> The two counted runs of the U8 target are Windows runs on garen-pc, of the READY commit on `shen/u8-verification-harness`, before the Darius dispatch. The READY report quotes both command lines, both exit codes, and both pass counts. Those counts match. A Linux run is extra and is not that evidence. A workspace `cargo test` of main `3eb822b` does not include the harness. Do not `cfg`-skip the new fixture tests on Windows. Shen’s tree cannot produce this run; Garen runs this commit. The report says so.

### 9. “ALREADY PROVEN” is undefined, so a verifier-only test can discharge a fixture-server case, and the kill paragraph forces new tests of cuts that are already proven.

The map rule (draft lines 18–20) is the right shape and the wrong standard. Section 4 puts the refusal cases on the mock server. `Manifest::verify` never opens a socket. The fault paragraph (drift 2) tells Shen to build child kills for cuts the apply tests already finish.

Required map, at READY, every row one of ALREADY PROVEN, HARNESS-NEW, or FINDING:

| Section 4 case | Mark | Where it already is, and what U8 still owes |
|---|---|---|
| 1. Valid manifest, then held staging | HARNESS-NEW | Fetch success is covered (for example `https_redirect_to_the_asset_host_is_followed`). `stage_adapter_accepts_a_verified_payload_and_refuses_a_set_mismatch` stages an in-memory payload. Nothing does fetch then `stage` over the TLS fixture. `fetch` writes `dest_dir` and returns `VerifiedPayload`. `stage(layout, payload, trust, now)` is the separate call that fills `staging/`. On this path the epoch file is updated before the payload GET. |
| 2. Tampered manifest | HARNESS-NEW on the fixture | Predicate: `tampered_after_signing_is_bad_signature` (a field changed after signing, not a served byte). Serve a one-byte change of a still-parseable signed body. Expect `BadSignature` and zero payload hits. A byte that breaks JSON is `Malformed`, which is also a refusal; the case that proves the signature is the one that still parses. |
| 3. Wrong key | ALREADY PROVEN | `manifest_refusal_prevents_any_payload_request` (served, zero payload hits) and `wrong_key_is_refused`. |
| 4. Payload hash mismatch | ALREADY PROVEN for the discard; say the epoch in the map | `whole_file_hash_mismatch_discards`, `per_file_hash_or_size_mismatch_refuses_the_handoff`. Drift 6 is the epoch sentence the map has to carry. |
| 5. Downgrade | HARNESS-NEW on the fixture | Predicate: `version_must_increase_and_meet_minimum`. The code refuses `manifest_version <= installed` (`update_manifest.rs` lines 501–505), so the served case includes an equal version and a lower one. |
| 6. Epoch replay | HARNESS-NEW on the fixture | Predicate: `epoch_must_strictly_increase` (equal, lower, and epoch 0). `epoch_is_durable_before_the_first_payload_byte` is the success-path store, not the refusal. |
| 7. Expired `valid_until` | HARNESS-NEW on the fixture | Predicate: `freshness_window_enforced`. `valid_until <= now` is expired, including equality. |
| 8. `issued_at` more than 1 day ahead | HARNESS-NEW on the fixture | Same predicate test. `boundary_values_accepted` allows exactly one day. The served case is more than one day. |
| 9. Revoked key | HARNESS-NEW for the refused fetch | Predicate: `revocation_is_signed_by_the_recovery_key_and_then_blocks_that_publisher` (`Refusal::RevokedKey`). `accepting_a_revocation_drops_the_publisher_before_any_fetch` does not serve a manifest. Pass bytes to `accept_revocation_record`, then fetch. Zero payload hits. No revocation URL. |
| 10. Checks off, zero sockets | FINDING | Drift 7. |
| 11. Staging does not swap | ALREADY PROVEN | `staging_holds_the_candidate_and_touches_nothing_live`. The fetch-then-stage composition is case 1, not a second swap test. |
| 12. Receipt and reclaim | ALREADY PROVEN | `successful_start_records_completed_and_reclaims_the_old_build` and `two_completed_swaps_never_hold_two_previous_builds`, with drift 4’s end state. |
| 13. Dual-signature transition | Predicate ALREADY PROVEN; fixture composition HARNESS-NEW | `rotation_record_verifies_and_is_adopted_before_cutover`, `either_key_authorizes_during_the_dual_window_and_only_the_new_key_after_it`, `a_client_that_first_sees_the_announcement_at_cutover_does_not_trust_the_new_key`. The new piece is drift 5’s fetch of the dual-signed manifest after `accept_rotation_record`. |
| 14. After Prepared | ALREADY PROVEN | `kill_after_prepared_discards_the_journal_and_keeps_the_old_build`. Also `prepared_record_carries_version_hashes_and_targets_before_any_rename`. |
| 15. After OldRenamed | ALREADY PROVEN | Both `kill_after_old_renamed_completes_forward_when_hashes_verify` and `kill_after_old_renamed_rolls_back_when_the_staged_candidate_is_corrupt`. |
| 16. After NewStaged, which is also “before the first successful start” | ALREADY PROVEN | `kill_after_new_staged_awaits_the_first_start_receipt` and `new_staged_with_a_corrupt_live_file_rolls_back_to_the_previous_build`. One row, not two. |
| During the `udm.exe` rename | ALREADY PROVEN as a hand-built cut, not a process kill | `kill_between_exe_rename_and_journal_write_still_keeps_the_old_build`. |
| During the `udm-cli.exe` move, and during asset moves | ALREADY PROVEN | `kill_during_cli_move_and_during_asset_moves_complete_forward`. Four fail points, three of them the CLI and the assets; `AfterExeInPlace` is the new exe already moved, not the old-exe rename. |

A row marked ALREADY PROVEN names the file and the test. A fixture row marked HARNESS-NEW names the new test that serves the bytes. FINDING is only case 10, plus the OS-kill sentence in drift 2. No other section 4 case is dropped, and case 16 is not counted twice.
