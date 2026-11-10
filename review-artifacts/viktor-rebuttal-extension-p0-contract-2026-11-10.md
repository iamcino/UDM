# Viktor rebuttal — extension P0 owner contract

| | |
|---|---|
| Verdict | **REVISE** |
| Date | 2026-11-10 |
| Reviewer | Viktor (reviewer seat) |
| Delivery | `garen/extension-p0-contract` @ `ce99f743e7ad7166f29e3248d4e9b63c823b0d22` (`ce99f74`) |
| Base checked | `60775eccd3f9b7e1d19d3d4e2f83a8f38041ea10` (`60775ec`) |
| Source | `C:\projects\UDM-ext` @ `2af3f4a35081efa39cc0e0a6619210ea6b6a733c` (`2af3f4a`), `review-artifacts/zed-extension-packaging-groundwork-2026-11-10.md`. Prior rebuttal of that groundwork: PASS at `f3208fc`. |
| Tree read | `C:\projects\UDM-extp0` at `ce99f74`. Diff `60775ec..ce99f74` is the contract and one cleanup-manifest line. |
| Standard | The seven groundwork recommendations Cino adopted wholesale on 2026-11-10, transcribed completely, with no silent addition and no dropped condition. |

## Verdict

**REVISE.** Decisions 3, 4, and 5 match the adopted recommendations. Entry blockers B1 and B2 match the groundwork. Account creation, store submission, and publication stay unauthorized. The rest of the transcription drifts: decision 1 adds an Edge Add-ons rejection and drops the CRX constraint, decision 2 adds personal custody the recommendation sentence does not assign, decision 6 drops the recursive-deletion limit, and decision 7 rewrites the unimplemented app updater as separately implemented. The secondary-defect scope labels and the phase-plan summary do not match Part B. The contract text was not edited. Nothing was merged.

## What holds

Decision 3 matches groundwork line 128. The question's matrix is Chrome, Edge, Chromium, and Firefox. The recommendation fixes validated invocation identity and does not promise shared-sidecar isolation. The contract's check against the registered allowed identity is the Part B P1 sentence, and resolving the single-sidecar conflict in P1 places that fix before packaging.

Decision 4 matches line 129: unchecked per-browser installer opt-in, plus manual repair, and a silent install does not opt in. The sentence "This is a proposed policy, not existing UI" is the pre-adoption label. The contract records the policy Cino adopted.

Decision 5 matches line 130: custom, shared, and portable roots only where a durable recorded binding exists, with no reliance on a transient environment inherited only by the registering shell.

B1 matches line 60. Real Chrome and Firefox launches pass arguments, `crates/host/src/main.rs` sends any arguments to registration, and the launch ends in usage/status 2. The contract header's "source-proven" is the groundwork's label for that inference. It is not a reproduced browser run.

B2 matches the mechanism on line 62. The single `udm-host.caller` sidecar is overwritten per registration, and the bridge does not read the browser origin or ID. The contract's "mislabelled" is that defect. The concrete case on line 62 is: registering Chrome, then Firefox, can forward Chrome traffic as Firefox.

The P0 review gate matches line 115: Garen, then Viktor, and no publication implied.

Account creation, store submission, and publication stay owner actions. Decision 2 says no account creation or store submission is authorized yet, and those steps return to the owner. The privacy section says the phase prepares and the owner publishes. P0 says no publication is implied. That satisfies the authorization check. A draft item to reserve or learn an ID is not authorized by either document.

The no-telemetry sentence matches the product invariant that UDM collects no telemetry, including on runtime downloads. The opt-in registration sentence matches decision 4 and the ban on silent portable registration. Decision 6 removes owned startup entries on uninstall. It does not approve writing or enabling the per-user Run value.

The header citation of Viktor's groundwork rebuttal as PASS at `f3208fc` is the rebuttal commit. The sequencing note that P1 waits until the transport S2 package lands is coordinator scheduling. It sits outside Part B. It does not change the P1 technical gate and does not authorize a store action.

## Findings

### 1. Decision 1 — Edge Add-ons added, CRX constraint dropped

The adopted recommendation, groundwork line 126, is: "CWS + AMO consumer route; deterministic development loading for immediate E2E. Self-hosted CRX is unsuitable for ordinary unmanaged Windows Chrome under current product constraints."

The contract adds: "Edge Add-ons is not a separate store route." Line 126 asks whether Edge Add-ons is a separate supported route. The recommendation does not answer that question. Line 91 leaves it open: "Edge Add-ons, if desired, is a separate owner-selected listing/ID." Decision 3 then commits Edge, the browser, to the simultaneous matrix. The added store rejection is a different decision, and it is not one Cino's adoption recorded.

The CRX clause drops "under current product constraints" and rewrites "unsuitable" as "is not a route." The constraint is line 83: ordinary unmanaged Windows Chrome cannot use self-hosted CRX without enterprise policy, and that policy is outside this package. The non-selection of CRX for this phase is the adopted recommendation. The constraint has to stay on that non-selection.

Chrome Web Store, listed Firefox AMO, and deterministic development loading for immediate E2E are the recommendation. "Developer" for "development" is the same decision.

### 2. Decision 2 — personal custody is not the recommendation sentence

Groundwork line 127 asks who owns the store accounts, the registration fee, publisher identity, signing-key custody, and approval of each extension publication, and whether a draft item may be created to reserve or learn its ID. The only answer-text on that line is: "No account creation/submission is authorized by this groundwork."

The contract adds that store accounts, registration fees, publisher identity, and signing-key custody "are the owner's personally." That assignment is not the adopted sentence. Owner approval of account, cost, and review is line 91, and explicit owner instruction before submit, sign, or publish is the P6 row. Those sentences stay in force. They do not say the custody is personal.

The contract's "not authorized yet," with the steps returned to the owner, keeps the non-authorization and extends it from the groundwork document to this phase. That extension is required. It is not the finding. The finding is the personal-custody sentence presented as the owner answer.

### 3. Decision 6 — recursive user-data deletion dropped

The adopted recommendation, line 131, is: "yes; this closes existing removal gaps without recursive user-data deletion."

The contract restates the question's yes: uninstall removes owned startup and native-host registry entries and generated registration assets; downloads, the engine DB, and the handoff recovery journal are retained; foreign or newer registrations are preserved. The recommendation's limit "without recursive user-data deletion" is absent. The named retain list does not carry that limit. Other user data is unprotected by the contract sentence.

### 4. Decision 7 — the app updater is unimplemented

The adopted recommendation, line 132, ends: "Store updater behavior must be disclosed independently of the unimplemented app updater."

The contract's other decision 7 sentences match: app and host ship from the same commit, wire v1 stays compatible across extension updates until an explicitly versioned migration, and old/new matrix tests are required. The parenthetical then calls that updater "separately implemented."

The groundwork word is "unimplemented." The product invariant is the same: user-enabled update checks are a requested future feature and are not implemented yet (`AGENTS.md` section 7). "Separately implemented" reverses that status. Disclosure of store updater behaviour, independent of the app updater, is the adopted requirement. The status word has to stay "unimplemented."

### 5. Secondary defects — the two blockers match; the scope labels do not

B1 and B2 are covered above. The "also recorded" sentence names three real defects and then assigns all three to P1/P2.

Unregister cleanup is a P2 defect. The groundwork's line 137 states it as incomplete cleanup, ignored failures, and missing ownership checks, plus partial success. The contract's P2 bullet keeps "ownership-aware" and "error-reporting." The recorded sentence itself says only "incomplete."

`extension/handoff.js` calling a nonexistent `fx.abort` is the line 138 defect, and line 138 continues: the catch calls `client.abort`, masks the typo, skips the intended outcome record, and post-cancel commit failures can be labelled kept-by-browser after erase. The P3 row (line 118) places "the `fx.abort` typo and post-cancel outcome/recovery reporting" in P3, before broad availability. The contract drops the kept-by-browser half and labels the typo P1/P2.

The host package version hardcoded at 0.1.0, while the build derives the workspace version, is line 139. That line also records extension versions hardcoded separately in `manifest*.json`. The P4 row (line 119) is the coordinated app/host/extension version inventory. Decision 7 is the compatibility policy. The contract drops the extension-manifest half and labels the host hardcode P1/P2.

### 6. Phase plan — the "unchanged" claim does not hold

The contract heading says the phase plan is from the groundwork, unchanged. P0's review gate matches. The P0 change column on line 115 also requires pinned production and test IDs, account and key ownership, and a split between test identity and store identity. This contract pins the browser families in decision 3 and the consent and cleanup policies in decisions 4 and 6. It pins no production ID and no test ID, and it does not separate test identity from store identity.

P1 in the contract keeps the maintenance-flag split, validated invocation identity, parsing and rejection tests, identity-isolation tests, and stdio tests with browser argument shapes. It drops the P1 conditions on line 116: preserve framed stdout; preserve coordinator-only engine ownership; core IPC only if separately justified and approved; `cargo test -p udm-host`; core and workspace tests; a Windows release build; the no-DB-open audit.

P2 keeps transactional register, re-register, and unregister, ownership-aware and error-reporting, and the name of a disposable HKCU and filesystem test matrix. It drops the line 117 conditions: "or recoverable"; explicit Edge and Chromium support where the matrix is selected; ID validation; removal of stale caller IDs and generated registration files; preserve the journal; the data-root binding. The named matrix on line 117 is both browsers and order permutations, replacement IDs, rollback failure injection, idempotent unregister, foreign or newer installs preserved, Unicode and spaced paths, custom, portable, and legacy roots, app restart and reload, and null-lease controls. The contract reduces that list to the label.

P3 through P7 are replaced by one paragraph. That paragraph leads with packaging wiring under decisions 4–6. Part B's order is different. P3 is development E2E against unpacked Chrome and temporary Firefox before any installer coupling, including the `fx.abort` and post-cancel reporting fix, and it cannot close on a native-host stdin simulation. P4 is host build, sign, and package parity, with no test key, private key, caller file, or pairing file shipped as pre-registered state, and with no actual release. P5 is the opt-in install and removal work for decisions 4–6, and its gate includes no elevation, no HKLM, and no services. P6 applies production IDs and says submit, sign, and publish only with explicit owner instruction, under the release authority rules. P7 repeats A5 on the signed installed payload, with Garen review and a Viktor rebuttal, and release remains a separate owner approval through the GitLab snapshot tooling.

The contract paragraph also requires "per-browser registration matching the real extension IDs from the store listings" across P3–P7. P3's identity is a deterministic test key or a temporary Firefox id. Line 115 requires test identity and store identity to stay separate. A5 says a test ID is not production approval. Store-listing IDs belong to P6.

Decision 2 and the privacy section still withhold submission and publication, so this paragraph does not authorize those owner actions. The paragraph is still not Part B. The P6 owner-instruction sentence and the P7 GitLab release gate have to be in the phase plan a later package will cite.

### 7. Privacy points — telemetry and opt-in match; the registry bounds are absent

The no-telemetry point matches `AGENTS.md` section 5 and the runtime-download rule in section 7. The disclosed opt-in point matches the narrow exception for opt-in native-messaging registration and the ban on silent portable registration.

The privacy section does not state the rest of that exception, which binds every registration write in this phase: user-level HKCU only, no admin rights, no services, no HKLM, and no Windows configuration changes (`AGENTS.md` sections 5 and 7). The groundwork states the same limit at the end of line 56: "UDM must remain HKCU only." The P5 gate states "no elevation/HKLM/services." A privacy contract that is binding for P1–P7 has to carry those bounds. Finding 4 is the updater-status mismatch with the same section 7 invariant.

## Precision that does not change the verdict

Line 91's "Keep signed unlisted Firefox as an optional beta route" is not in the numbered recommendation on line 126. The contract's silence on signed unlisted Firefox matches the numbered recommendation Cino adopted. A new rejection of that route would be another unadopted decision.

"Listed Firefox AMO" is the listed option in the question. The recommendation's "AMO," set beside a separate unlisted option, is that listed route.

B2's wording "mislabelled" is the line 62 forwarding defect. The Chrome-then-Firefox case can be cited from the groundwork when a test is written. It does not need a contract amendment to stay true.

## Out of scope

No production code was changed. The contract text was not rewritten. No browser, installer, or build was run. This rebuttal does not select a distribution route, does not authorize account creation, submission, or publication, does not start P1, and does not merge.
