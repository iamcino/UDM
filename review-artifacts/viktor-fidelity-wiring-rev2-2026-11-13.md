# Viktor fidelity review — wiring-surface envelope rev.2

| | |
|---|---|
| Verdict | **REVISE. 1 remaining drift.** |
| Date | 2026-11-13 |
| Reviewer | Viktor. Same standing fallback as the round-1 note. The 2026-11-12 19:37 formation is unchanged. |
| Envelope | `wiring-envelope-rev2.md` (worktree root). Not edited. Nothing dispatched to Shen. |
| Round 1 | `review-artifacts/viktor-fidelity-wiring-draft-2026-11-13.md` at `0dbb4ab`. Verdict was REVISE, 8 drifts. |
| Authority | U2 design REV1 `review-artifacts/shen-u2-design-2026-11-09.md`, sections 2.1 through 2.5. |
| Code | `72d2869` (this branch adds only the round-1 note on top of it): `crates/core/src/update_fetch.rs`, `update_apply.rs`, `update_manifest.rs`, `update_records.rs`, `config.rs`, `paths.rs`, `lib.rs`; `crates/cli/src/main.rs`; `crates/gui/src/main.rs`, `crates/gui/src/state.rs`, `crates/gui/ui/views/settings.slint`. |
| Landing | This note only, on `viktor/wiring-review`. |

Rev.2's claim that all eight corrected wordings were adopted is true for seven of them, and the re-cut W1/W2 split is the split drift 8 required. Drift 3 was copied into item 2 and is still wrong at the `fetch` boundary: a manifest refusal, including an equal version, does not come back as `FetchError::Refused`.

## Drift by drift

### 1. Origins. CLOSED.

Item "Origins" and the fallback sentence in the zero-sockets bullet are the drift 1 wording. `update_fetch.rs` lines 1–6: the caller supplies exactly two HTTPS manifest URLs, no built-in origin, O2 order GitHub then GitLab. `Origin::new` (lines 73–80) stores one manifest URL and refuses any scheme other than `https`. `FetchSession::open` (lines 288–303) takes `[Origin; 2]` and no layout. Payload URLs are the signed `urls`; `archive_targets` (lines 844–878) strips the `sha256` query parameter before the request. HTTPS redirects are followed and a non-HTTPS redirect is refused (lines 790–798 and 802–807). `preferred` flips only in memory after a manifest success in that session (lines 480 and 493–496).

### 2. `open`, trust file, `FetchInput`. CLOSED.

W1 item 2 calls `FetchSession::open(origins)`, then `bind_trust_file` on `layout.updater_trust_file()`, then `fetch` with `FetchInput { installed_version: usagi::VERSION, now_unix, epoch_path, dest_dir, cancel }`. That is the signature: `open` at lines 288–303, `bind_trust_file` at lines 368–378, `FetchInput` at lines 90–101, `usagi::VERSION` at `lib.rs` line 94, `updater_trust_file` at `update_apply.rs` lines 307–309. `InstallLayout` has no epoch path. `EpochDoc` is only `last_seen_epoch` (`update_fetch.rs` lines 898–909). `dest_dir` is named as not the live install, and `open` is not passed the layout.

The drift 2 sentence about `set_recovery_key` is not repeated. It was conditional on a revocation case. This package's out-of-scope line still adds no accept call, and case 10 does not need one. `open` installs the compiled recovery identity itself (lines 296–301). Not a reopen.

### 3. Check outcomes. STILL OPEN.

The outcomes paragraph in W1 item 2 repeats the round-1 wording: match `FetchError::Refused(Refusal::VersionNotIncreasing)` and print already current; match any other `Refused` and print "Manifest refused"; match `Transient`, `HttpStatus`, and `OriginsExhausted` and print "Update check failed". That is not what `fetch` returns to its caller. See remaining drift 1.

### 4. Check stages, apply does not fetch. CLOSED.

W1 item 2 calls `stage` only on `Ok(VerifiedPayload)`, and only a successful `stage` is "update available". A fetch refusal or a hash mismatch does not call `stage`. W2 item 6: apply does not call `fetch` or `open`; `staged_candidate` of `None` reports that nothing is staged and exits without a socket. `stage` (`update_apply.rs` lines 495–507) copies into the held staging area and does not rename the live install. `staged_candidate` (lines 788–796) is that held candidate. The GUI check is the same factored function (item 5), so Apply is not a second network trigger. This matches section 2.2 lines 79–81 and section 2.3 lines 85–86.

What `stage` itself returns on `Err` is part of remaining drift 1, because the outcomes paragraph never names that notice. The call shape in drift 4 is the one that landed.

### 5. `apply_staged_with_trust`. CLOSED.

W2 item 6 names `apply_staged_with_trust(layout, &trust, now_unix) -> Result<SwapJournal, ApplyError>`, the trust sources, `Step::NewStaged` on success, and "do not change `apply_staged`". `apply_staged` passes no trust (`update_apply.rs` lines 921–923). A signed candidate then hits `ApplyError::TrustState` (lines 944–949). `apply_staged_with_trust` (lines 930–936) is the public call. On the success path the journal is written at `Step::NewStaged` and that value is returned (lines 1060–1073). `client_trust()` is lines 423–427 of `update_fetch.rs`.

`ClientTrust::bootstrap` takes an `Ed25519Identity`, not a `TrustRoot` (`update_records.rs` lines 577–586). `load_into` is lines 917–950. The adapter the session already uses is `Ed25519Identity::from_pinning(trust.public_key, &trust.pin)` (`update_fetch.rs` lines 324–327) from `TrustRoot::pinned()` (`update_manifest.rs` lines 102–107). The envelope names those pieces. It does not tell anyone to pass a `TrustRoot` into `bootstrap`. Not a new drift.

### 6. Helper contract. CLOSED.

W2 item 8 matches the drift 6 wording. `apply_staged_at` writes `Step::Prepared` before the rename and returns `ApplyError::ExeRenameRefused` without spawning (`update_apply.rs` lines 996–1020). `spawn_helper` (lines 1080–1088) runs `layout.helper_path()` (`<install base>\udm-updater-helper.exe`) with one argument, `layout.base()`, and returns `ApplyError::HelperMissing` when the file is absent. A second apply while the journal exists is `ApplyError::SwapInFlight` (lines 964–966). `recover_updater` on `Prepared` clears the journal, does not call `discard_staged`, and sets `notice: None` (lines 1222–1240). The helper sequence in the envelope is recover, then `apply_staged_with_trust`, then start `udm.exe`. The CLI does not call `spawn_helper`. The package builds the helper and does not edit the installer.

### 7. Receipt. CLOSED.

W1 item 3 and W2 item 7 match the drift 7 wording. `recover_updater(layout, now_unix: i64)` is lines 1211–1214. `notice` is `Some(ROLLED_BACK_NOTICE)` only for `RecoveryOutcome::RolledBack` (lines 77 and 1282–1314). The notice string is the section 2.1 rollback sentence. After return, `AwaitingFirstStart` leaves the journal at `NewStaged` (lines 1290–1305) and `CompletedForward` writes `NewStaged` (lines 1262–1278). `DiscardedPrepared`, `RolledBack`, `Reclaimed`, and `NoJournal` leave no journal to confirm. `current_journal` is public (lines 434–450), so the post-recovery read is a real call. `confirm_successful_start(layout)` takes no version (lines 1115–1141). `crates/gui/src/main.rs` builds the engine at line 73 and the window at line 93, so the call still fits before both. The GUI and `udm-cli update apply` both start the new `udm.exe` after `NewStaged`. A printed "next start" sentence is not the receipt.

### 8. Flag file, merge discipline, case 10. CLOSED. The re-cut split holds.

The flag bullet is the drift 8 file: install base, not `updater-trust.json`, not the epoch file, not the data-dir `udm.redb`, default absent or off, no `Settings` field, Save does not write it. `Settings` (`config.rs` lines 92–98) is `deny_unknown_fields` and its comment refuses an update opt-in. `settings.slint` lines 1–4 push Save through the engine into redb. `save_settings` calls `engine.update_settings` (`crates/gui/src/state.rs` lines 1598–1631). W2 item 5 binds the checkbox to the flag file, not to that form. W1 item 1 adds `udm-cli update checks on|off` in the same unit as `udm-cli update check`, and that command opens no socket.

The hard rule is the merge sentence: do not merge a unit that calls `apply_staged_with_trust` unless that same unit contains the relaunch (item 7) and the helper (item 8). W1's header and items 1–3 are only the flag file, the local flag command, check, stage, and the `udm.exe` startup calls (`recover_updater` and `confirm_successful_start`). There is no swap call in W1. W2 items 5–8 are the control, both Apply entry points, `apply_staged_with_trust`, the GUI and CLI relaunch, and the helper. CLI apply sits in W2, so a merged W1 cannot swap. W1 can merge alone under that rule. W2 cannot merge as a swap without the relaunch and the helper, because those three are one unit.

Case 10 in W1 item 4 is the required test: factored check, flag off and flag on, counter in front of `open` / `with_tls`, U8 loopback fixture hit counts, `with_tls` plus a test `TrustRoot` and `https://127.0.0.1`, no `open`, no real pin string, startup calls `recover_updater` and not the session factory, no zero-socket assertion on the process, no origin override on `open`. The dropped tail "a startup that never checks is not the measurement" is already enforced by those sentences.

No new drift against sections 2.1–2.5 or the landed API turned up outside drift 3. Checks stay off by default and enabling the flag is not itself a check (section 2.2). The journal store stays the install-base `udm.redb` from `InstallLayout`, which is not `Paths::db_file` (`paths.rs` lines 69–71 versus section 2.5). `SCHEMA_VERSION` stays 2. The installer stays out of scope. `fetch` still does not download rotation or revocation records.

## Remaining drifts

### 1. The outcomes paragraph still matches `FetchError::Refused` on the value `fetch` returns. `fetch` does not return it.

W1 item 2:

> An equal installed version is `FetchError::Refused(Refusal::VersionNotIncreasing)`, printed as already current; it is still a refusal and no payload request was made. Any other `FetchError::Refused` is "Manifest refused: \<reason\>". `WholeFileMismatch` and `MemberMismatch` are "Payload hash mismatch: \<file\>" (the member path for `MemberMismatch`; the archive for `WholeFileMismatch`). `Transient`, `HttpStatus`, and `OriginsExhausted` are "Update check failed: \<reason\>". A refusal or a hash mismatch does not call `stage`.

`Refusal::VersionNotIncreasing` is real (`update_manifest.rs` lines 191–199), and `fetch_manifest` returns it as `FetchError::Refused` through `?` (`update_fetch.rs` lines 526–534). `FetchError::Refused` is `#[error(transparent)]` (lines 152–153), so its `Display` is the `Refusal` text. The public loop does not pass that value out:

```475:490:crates/core/src/update_fetch.rs
        let order = self.origin_order();
        let mut failures = Vec::new();
        for index in order {
            match self.fetch_manifest(index, &input).await {
                Ok(verified) => {
                    *self.preferred.lock().unwrap_or_else(|p| p.into_inner()) = index;
                    return self.fetch_payload(verified, &input).await;
                }
                Err(FetchError::Cancelled) => {
                    discard_partial(&partial_path(input.dest_dir));
                    return Err(FetchError::Cancelled);
                }
                Err(err) => failures.push(format!("origin {index}: {err}")),
            }
        }
        Err(FetchError::OriginsExhausted(failures.join("; ")))
```

Every manifest failure except `Cancelled` is folded into `OriginsExhausted`. That includes an equal version, a bad signature, epoch replay, HTTP, and transport. `manifest_refusal_prevents_any_payload_request` (`update_fetch_tests.rs` lines 549–586) is the witness: both origins serve a refused manifest, `fetch` returns `OriginsExhausted`, and neither payload URL is hit. An implementer who matches `Refused` on `fetch`'s result will never take the "already current" or "Manifest refused" branch. Both origins current becomes "Update check failed: both update origins failed: …", which is the wrong section 2.1 notice for a refusal.

The same paragraph is also short of the errors `fetch` can return directly, once a manifest has verified and `fetch_payload` runs, and short of `stage`'s own `Err`. Section 2.1 line 64 requires a local log line and one of the four notices for every refusal or failure. `WholeFileMismatch` carries no path (lines 166–168). `ExtraMember` and `MissingMember` (lines 169–174) are the section 2.5 archive-membership refusals, not `Refused` and not `MemberMismatch`. `stage` consults trust before any copy and returns `ApplyError::StagingRefused` for a revoked or untrusted signer (`update_apply.rs` lines 514–522). The hard rule still stands: do not change `fetch` so that `Refused` escapes.

Corrected wording, replacing the outcomes sentences in W1 item 2 from "on `Ok(VerifiedPayload)`" through "A refusal or a hash mismatch does not call `stage`":

> On `Ok(VerifiedPayload)` the payload is already on disk in `dest_dir`. Call `stage(layout, payload, &session.client_trust(), now_unix)`. Report the manifest version and each file's size from `VerifiedPayload.files`, and report "update available", only after `stage` returns `Ok`. `stage` writes the held candidate and does not rename the live install. If `stage` returns `ApplyError::StagingRefused`, the notice is "Manifest refused: \<reason\>" and there is nothing to apply. Any other error from `stage` is "Update check failed: \<reason\>". Do not apply on a `stage` error.
>
> Do not match `FetchError::Refused` on the value `fetch` returns. `fetch_manifest` returns `Refused`, including `Refusal::VersionNotIncreasing` before any payload GET, but `fetch` keeps only `Cancelled` and folds every other manifest error into `FetchError::OriginsExhausted` (`update_fetch.rs` lines 475–490). The `OriginsExhausted` string is `origin 0: {first}; origin 1: {second}`. `Refused` is `transparent`, so a refusal's text is the `Refusal` display. Classify that string, and do not change `fetch`: already current only when both origin pieces are the version refusal (`manifest version … does not exceed installed version …`); it is still a refusal and no payload request was made. "Manifest refused: \<reason\>" when both pieces are some other manifest refusal. "Update check failed: \<reason\>" when either piece is transport, HTTP, or anything that is not a manifest refusal, including a version refusal on one origin and a different failure on the other. `manifest_refusal_prevents_any_payload_request` is the shape: a two-origin manifest refusal is `OriginsExhausted`, and the payload URLs record 0 hits.
>
> After one manifest has verified, `fetch_payload` returns its own errors directly. `WholeFileMismatch` and `MemberMismatch` are "Payload hash mismatch: \<file\>" (the member path for `MemberMismatch`; the archive for `WholeFileMismatch`, which carries no path). `ExtraMember` and `MissingMember` are the section 2.5 archive-membership refusals: "Manifest refused: \<reason\>", with that path. `Cancelled`, `HttpStatus`, `Transient`, `RedirectRefused`, `NotHttps`, `NoPayloadUrl`, `ArchiveHashMissing`, `ArchiveHashMalformed`, `ArchiveHashDisagree`, `BadZip`, `UnsafePath`, and `Io` are "Update check failed: \<reason\>". Each of these notices writes a local log line. None of the error returns calls `stage` or `apply_staged_with_trust`.

## Verdict

**REVISE. 1 remaining drift.** Drifts 1, 2, 4, 5, 6, 7, and 8 are closed, and the W1/W2 cut meets the drift 8 merge rule. Drift 3 is not closed: item 2 still classifies `fetch` as if it returned `FetchError::Refused`. This note does not dispatch the envelope.
