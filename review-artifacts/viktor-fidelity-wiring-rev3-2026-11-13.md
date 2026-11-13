# Viktor fidelity review — wiring-surface envelope rev.3

| | |
|---|---|
| Verdict | **CONFIRM. 0 remaining drifts.** |
| Date | 2026-11-13 |
| Reviewer | Viktor. Same standing fallback as the round-1 note. The 2026-11-12 19:37 formation is unchanged. |
| Envelope | `wiring-envelope-rev3.md` (worktree root). Not edited. Nothing dispatched to Shen. |
| Round 2 | `review-artifacts/viktor-fidelity-wiring-rev2-2026-11-13.md` at `ec844ad`. Verdict was REVISE, 1 remaining drift (drift 3). |
| Round 1 | `review-artifacts/viktor-fidelity-wiring-draft-2026-11-13.md` at `0dbb4ab`. Verdict was REVISE, 8 drifts. |
| Authority | U2 design REV1 `review-artifacts/shen-u2-design-2026-11-09.md`, sections 2.1 through 2.5. |
| Code | `72d2869` (this branch adds only the fidelity notes on top of it): `crates/core/src/update_fetch.rs`, `update_apply.rs`, `update_manifest.rs`. |
| Landing | This note only, on `viktor/wiring-review`. |

Rev.3's claim holds. Against rev.2 the diff is the title, the revision-history sentence, and the outcomes paragraph of W1 item 2. That paragraph is the round-2 corrected wording. Drift 3 is closed. The other seven drifts stay closed because the sentences that closed them are unchanged.

## Drift 3. Check outcomes. CLOSED.

W1 item 2 no longer matches `FetchError::Refused` on the value `fetch` returns. It says `fetch_manifest` returns `Refused`, including `Refusal::VersionNotIncreasing` before any payload GET, and that `fetch` keeps only `Cancelled` and folds every other manifest error into `FetchError::OriginsExhausted` (`update_fetch.rs` lines 475–490). That is the public loop:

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

`fetch_manifest` returns `Refused` through `?` on `verify_governed` (`update_fetch.rs` lines 526–534), which is before `store_epoch` and before `fetch_payload`. `Refusal::VersionNotIncreasing` displays as `manifest version {manifest} does not exceed installed version {installed}` (`update_manifest.rs` lines 191–198). `FetchError::Refused` is `#[error(transparent)]` (`update_fetch.rs` lines 152–153), so the piece embedded in the exhausted string is that `Refusal` display. The inner `OriginsExhausted` string is `failures.join("; ")` with each piece `origin {index}: {err}` (line 487 and line 490). `preferred` starts at 0 (`update_fetch.rs` line 330) and flips only on a manifest `Ok`, which returns out of the loop. The check in item 2 calls `open` and then one `fetch`, so a fresh session that exhausts both origins produces `origin 0: {first}; origin 1: {second}`. The full `Display` prefixes that with `both update origins failed: ` (lines 211–212). Classifying the inner pieces, and not matching `Refused` on `fetch`, is what the paragraph says.

Already current only when both pieces are that version refusal, still with no payload request. `manifest_refusal_prevents_any_payload_request` (`update_fetch_tests.rs` lines 549–586) is the shape the paragraph names: both origins serve a refused manifest, `fetch` returns `OriginsExhausted`, and both payload URLs record 0 hits. A version refusal on one origin and any other failure on the other is "Update check failed", which is the mixed case the loop actually builds. Any other pair of manifest refusals is "Manifest refused". Transport, HTTP, and every non-refusal piece take the same failed notice. The paragraph says not to change `fetch`.

After one manifest verifies, line 481 returns `fetch_payload`'s error as itself. `WholeFileMismatch` is a unit variant and carries no path (`update_fetch.rs` lines 166–168). `MemberMismatch` carries `path` (lines 175–180). `ExtraMember` and `MissingMember` carry the path (lines 169–174). `place_members` returns those four (`update_fetch.rs` lines 1211–1229). Section 2.5 line 114: a file missing from the manifest, or a manifest file missing from the archive, is a refusal, so "Manifest refused" for `ExtraMember` and `MissingMember` is the design bucket, and "Payload hash mismatch" stays on the two hash variants. The direct variants the paragraph names as "Update check failed" are the ones `fetch_payload` and its callees return: `Cancelled`, `HttpStatus`, `Transient`, `RedirectRefused`, `NotHttps`, `NoPayloadUrl`, `ArchiveHashMissing`, `ArchiveHashMalformed`, `ArchiveHashDisagree`, `BadZip`, `UnsafePath`, and `Io`. `ensure_running` and `create_dir_all` can also return `Cancelled` and `Io` before the origin loop (lines 473–474); those are the same two variants and the same notice. None of those error returns is told to call `stage` or `apply_staged_with_trust`.

On `Ok(VerifiedPayload)` the paragraph calls `stage(layout, payload, &session.client_trust(), now_unix)` and reports "update available" only after `Ok`. `stage` copies into the held staging area and does not touch the live install (`update_apply.rs` lines 495–507). `allows_staging` is consulted before any copy and a refusal becomes `ApplyError::StagingRefused` (lines 514–522), whose `Display` is the `StagingRefusal` text plus `; the installed build is unchanged` (lines 236–239). That is "Manifest refused: \<reason\>" and there is nothing held to apply. Any other `stage` error is "Update check failed", and the paragraph says not to apply on a `stage` error. Section 2.1 line 64's four notices are the buckets these sentences use, and each notice is required to write a local log line.

## Spot-check. Drifts 1, 2, 4, 5, 6, 7, and 8 stay closed.

`git diff --no-index wiring-envelope-rev2.md wiring-envelope-rev3.md` changes three places: the title (`REV.2` to `REV.3`), the revision-history sentence, and the outcomes paragraph above. The history sentence records round 2 and states that rev.3 changes only that paragraph. It does not change a call, a flag, a test, or a merge rule.

- Drift 1. The Origins bullet and the zero-sockets fallback sentence are byte-for-byte the rev.2 text.
- Drift 2. The `open` / `bind_trust_file` / `FetchInput` sentences in item 2, above the outcomes paragraph, are unchanged. The `set_recovery_key` sentence is still absent.
- Drift 4. Item 2 still stages only on `Ok(VerifiedPayload)`, and only a successful `stage` is "update available". The new outcomes text says a `stage` error is not applied, and that none of the fetch error returns calls `stage`. W2 item 6 is unchanged: apply does not call `fetch` or `open`.
- Drift 5. W2 item 6 still names `apply_staged_with_trust(layout, &trust, now_unix)`, the trust sources, `Step::NewStaged`, and "do not change `apply_staged`".
- Drift 6. W2 item 8 is unchanged, including `ExeRenameRefused`, `spawn_helper`, `HelperMissing`, the helper sequence, and the CLI leaving the Prepared journal.
- Drift 7. W1 item 3 and W2 item 7 are unchanged: `recover_updater` before the engine and the window, `confirm_successful_start` only for a post-recovery `NewStaged` journal, and both Apply entry points start the new `udm.exe`.
- Drift 8. The flag bullet, W1 items 1 and 4, the W1/W2 headers, and the merge-discipline hard rule are unchanged. W1 still has no swap call. Case 10 is still the factored check, flag off and flag on, with no zero-socket assertion on the process and no origin override on `open`.

No new drift against sections 2.1–2.5 or the landed API turned up in the outcomes paragraph or in the two non-outcome edits.

## Verdict

**CONFIRM. 0 remaining drifts.** Drift 3 is closed: item 2 classifies the string inside `FetchError::OriginsExhausted` and does not match `FetchError::Refused` on the value `fetch` returns. Drifts 1, 2, 4, 5, 6, 7, and 8 stay closed. This note does not dispatch the envelope.
