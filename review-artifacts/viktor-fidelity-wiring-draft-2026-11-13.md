# Viktor fidelity review — wiring-surface dispatch draft

| | |
|---|---|
| Verdict | **REVISE. 8 drifts.** |
| Date | 2026-11-13 |
| Reviewer | Viktor. The 2026-11-12 19:37 formation still routes envelope fidelity to Sona. Her opencode channel is down (coordinator-verified 00:52–00:57 +07). Garen reassigned this review under the standing fallback. The formation is unchanged. |
| Draft | `wiring-envelope-draft.md` (worktree root). Not edited. Nothing dispatched to Shen. |
| Authority | U2 design REV1 `review-artifacts/shen-u2-design-2026-11-09.md`, sections 2.1 (error states and the fetch-then-stage lifecycle), 2.2 (trigger semantics), 2.3 (swap, startup recovery, trampoline), 2.4 and 2.5 (state location and layouts). O2 as the chain already states it: U7 corrected destinations paragraph (`review-artifacts/viktor-fidelity-u7-draft-2026-11-12.md`) and `docs/PRIVACY.md`. Case 10 as `review-artifacts/shen-u8-coverage-2026-11-12.md` row 10, which restates the U7 no-production-caller finding. |
| Code | `72d2869`: `crates/core/src/update_fetch.rs`, `update_apply.rs`, `update_manifest.rs`, `update_records.rs`, `config.rs`, `paths.rs`; `crates/cli/src/main.rs`; `crates/gui/src/main.rs`, `crates/gui/ui/views/settings.slint`. |
| Landing | This note only, on `viktor/wiring-review`. |

The binding rules on checks being off by default match section 2.2. The call shapes under them do not match the functions Shen would have to call, and the W1/W2 cut can merge a surface that still cannot be enabled or cannot finish a swap. No corrected wording below needs an engine change. Where the draft would push one, the public function already exists and the engine stays as it is.

## Checked, and not a drift

- Section 2.2 is copied into the binding rules in the right direction: checks off by default, a check only from the GUI control or `udm-cli update check`, no startup check, no timer, no polling, and enabling the flag does not itself open a socket. Those sentences are not the drifts. The drifts are the later steps that add other network triggers or store the flag where section 2.4 forbids it.
- Startup order can be honoured. `recover_updater` opens `InstallLayout::db_file()` (`update_apply.rs` lines 282–285), the install-base `udm.redb`. The engine opens `Paths::db_file`. Portable mode roots that file at `exe_dir/data` (`paths.rs` lines 69–71), and the installed data root is `%LOCALAPPDATA%\udm`. Neither is the install base. `crates/gui/src/main.rs` builds the engine at line 73 and creates the window at line 93, so the call fits before both. The module comment at `update_apply.rs` lines 25–27 is the order the draft repeats, and this `main` can keep it.
- A rollback notice is `RecoveryReport.notice == Some(ROLLED_BACK_NOTICE)` only for `RecoveryOutcome::RolledBack` (`update_apply.rs` lines 1282–1286 and 1306–1314). Surfacing that notice at first UI matches section 2.3. Other outcomes carry `notice: None`.
- `FetchSession::with_tls` is the test constructor (`update_fetch.rs` lines 309–314). `open` is the production constructor (lines 288–303) and it pins `TrustRoot::pinned()`. Item 4 of the draft is the right seam: tests do not call `open`, do not use the real pins, and do not use the real hosts. The O3 grep rule stays.
- `fetch` does not download rotation or revocation records. The draft's out-of-scope line on executing a rotation is right. Binding `updater-trust.json` so a record already on disk is enforced is drift 2, not a new accept call.
- The only update subcommand today is `UpdateCommand::Pin` (`crates/cli/src/main.rs` lines 234–238 and 584–610). It does not open a socket. U7's no-production-caller finding is still true at this head: nothing in `udm` or `udm-cli` calls `fetch`, `stage`, `apply_staged`, or `recover_updater`.
- The installer stays out of scope. "Ships the helper" must not become an Inno or NSIS edit. Drift 6 says where the binary has to be for `spawn_helper` to see it.

## Drifts

### 1. The origins paragraph states O2 backwards, and it states asset bases where O2 states manifest URLs.

> Origins: owner decision O2 (Cino, 2026-11-10 22:43) — BOTH public release hosts, GitLab `cino-group/udm` and GitHub `iamcino/udm` release assets. `FetchSession::open` is the production constructor (pinned trust); the two origins are those hosts' release-asset bases.

The hosts and the date are the decision. The order and the object are not. `update_fetch.rs` lines 1–6: the caller supplies exactly two HTTPS manifest URLs, there is no built-in origin and no third slot, and the O2 order is GitHub then GitLab. `Origin::new` stores one manifest URL and refuses any scheme other than `https` (lines 69–80). `open` takes `[Origin; 2]` and nothing else (lines 288–303). It does not accept a layout, and it does not contain those URLs.

Payload URLs are the `urls` inside the signed manifest. The `sha256` query parameter is stripped before the payload GET, and an HTTPS redirect is followed, so a release CDN is a host the fetch contacts (`update_fetch.rs` lines 16–27; the same paragraph in `docs/PRIVACY.md` lines 67–79). U7's corrected destinations wording is that paragraph, GitHub first. Calling the origins "release-asset bases" points `Origin::new` at a zip or a release page. `fetch` would then treat that URL as the manifest.

`fetch` tries `origins[0]`, and on a manifest failure tries `origins[1]` (lines 475–490). The binding-rules sentence "exactly … one manifest fetch" matches section 2.2's success path and drops that fallback. A second manifest GET after the first origin fails is the O2 order, not a second check and not a payload GET.

Corrected wording:

> Origins: owner decision O2 (Cino, 2026-11-10 22:43) — both public release hosts. The production caller passes two HTTPS manifest URLs to `FetchSession::open`, which takes `[Origin; 2]` and no layout and has no built-in origin. When the caller follows O2, those URLs are the GitHub (`iamcino/udm`) release manifest and the GitLab (`cino-group/udm`) release manifest, GitHub first. They are not release-asset bases and they are not compiled into `open`. A successful check is one manifest GET and then payload GETs only after that manifest verifies. If the first origin's manifest GET fails, `fetch` tries the second origin's manifest before it returns `FetchError::OriginsExhausted`. After one success on the other origin, that origin is tried first for the rest of that session, in memory only. Payload URLs are the HTTPS URLs in the signed manifest. The `sha256` query parameter is stripped before the payload request. HTTPS redirects are followed. A non-HTTPS manifest URL, payload URL, or redirect is refused.

### 2. `FetchSession::open` does not take the install layout, and a check that never binds the trust file ignores a revocation already on disk.

> If enabled: build the session via `FetchSession::open` with the two O2 origins and the install layout; run the fetch; …

`open(origins: [Origin; 2])` is the whole constructor (`update_fetch.rs` lines 288–303). The install layout is not a parameter. The epoch file is not on `InstallLayout`. `FetchInput` carries it (`update_fetch.rs` lines 90–101): `installed_version`, `now_unix: i64`, `epoch_path`, `dest_dir`, `cancel`. `load_epoch` reads a JSON document whose only field is `last_seen_epoch` (lines 897–909). A missing file means epoch 0.

`bind_trust_file` (lines 368–378) loads `InstallLayout::updater_trust_file()`, which is `updater-trust.json` on the install base (`update_apply.rs` lines 307–309). A missing file keeps the compiled pin. A caller that never binds the path verifies with the compiled pin only, so a revocation or rotation already stored there is not enforced. That call does not download a record and does not open a socket by itself.

`stage` is not part of this drift's call, but the fetch destination must not be the live install. `dest_dir` receives extracted files before any staging.

Corrected wording:

> If checks are enabled, the caller builds two `Origin` values (drift 1) and calls `FetchSession::open(origins)`. It then calls `bind_trust_file` on `layout.updater_trust_file()`. It calls `fetch` with `FetchInput { installed_version: usagi::VERSION, now_unix, epoch_path, dest_dir, cancel }`. `epoch_path` is one file under the install base, shared by the CLI and the GUI, and it is not `updater-trust.json` and not the data-dir database. `dest_dir` is not the live install. `open` is not passed the layout. Tests of this function call `with_tls` instead of `open`, then `set_recovery_key` when the case needs a revocation, and they pass a test `TrustRoot`.

### 3. The check's three outcomes are not what `fetch` returns, and section 2.1's failure notices are not all "refused".

> report the outcome in plain terms — update available (version, size), already current, or refused (the refusal kind and reason).

`fetch` returns `Result<VerifiedPayload, FetchError>` (`update_fetch.rs` lines 472–473). `Ok` means the manifest verified and the payload was downloaded and hash-checked. There is no already-current success. An equal or lower version is `FetchError::Refused(Refusal::VersionNotIncreasing { .. })` (`update_manifest.rs` lines 191–199), and that return happens before any payload GET. A hash failure is `FetchError::WholeFileMismatch` or `FetchError::MemberMismatch`, not `Refused` (lines 166–180). A transport or HTTP failure that exhausts both origins is `FetchError::OriginsExhausted` (lines 210–212). Section 2.1 line 64 names four notices, not one: "Update check failed: \<reason\>", "Manifest refused: \<reason\>", "Payload hash mismatch: \<file\>", and the rollback sentence drift 7 already has a field for. Every one of those is a local log line as well as text the user can see.

Corrected wording:

> On `Ok(VerifiedPayload)` the payload is already on disk in `dest_dir`. Report the manifest version and each file's size from `VerifiedPayload.files`. That report is "update available" only after drift 4's `stage` has succeeded. An equal installed version is not a third engine result: it is `FetchError::Refused(Refusal::VersionNotIncreasing)`, printed as already current, and it is still a refusal, with no payload request. Any other `FetchError::Refused` is "Manifest refused: \<reason\>". `WholeFileMismatch` and `MemberMismatch` are "Payload hash mismatch: \<file\>" (the member path for `MemberMismatch`; the archive for `WholeFileMismatch`). `Transient`, `HttpStatus`, and `OriginsExhausted` are "Update check failed: \<reason\>". Each of those writes a local log line. None of them calls `stage` or `apply_staged_with_trust`.

### 4. Check-without-stage and apply-that-fetches invert sections 2.2 and 2.3.

> explicit apply of an already-staged candidate is NOT a thing — apply means: run the same check/fetch, then `stage`, then `apply_staged`, in one explicit user command …
>
> GUI Apply: fetch (if not already fetched in this session), `stage`, `apply_staged` …

Section 2.2 lines 79–81: the only network triggers are the GUI "Check for Updates" control and `udm-cli update check`, and only after checks are enabled. Section 2.1 line 59 and section 2.3 lines 85–89: a verified build is held in staging, and nothing in the live install changes until a later explicit apply. Apply is the swap, not a second fetch.

The draft's CLI apply is a network trigger the binding rules just forbade. The draft's check leaves the verified files in `dest_dir` and refuses to stage them, so the held candidate section 2.3 names does not exist for the command that is supposed to apply it. GUI apply then fetches again unless this process still has the bytes in memory. A restart between check and apply drops them. `stage` is the public function that writes the held candidate, and it does not open a socket (`update_apply.rs` lines 502–507).

Item 2 also never says apply consults the checks-enabled flag. As written, `udm-cli update apply` fetches while the flag is still at its default off. That is the beacon section 2.2 exists to forbid.

Corrected wording:

> `udm-cli update check` and the GUI "Check for Updates" control are the only calls that may construct a `FetchSession` or call `fetch`. Both consult the checks-enabled flag first (drift 8). With the flag off, both print that checks are disabled, exit 0, and do not call `open` or `fetch`. With the flag on, both run drift 2's fetch and, only on `Ok`, call `stage(layout, payload, &session.client_trust(), now_unix)`. `stage` writes the held candidate. It does not rename the live install. A refusal or a hash mismatch does not call `stage`.
>
> Apply is the explicit swap of that held candidate. It does not call `fetch` and it does not call `open`. If `staged_candidate` is `None`, apply reports that no update is staged and exits without a socket. The GUI Apply action and `udm-cli update apply` both call `apply_staged_with_trust` (drift 5) and then follow drift 6 and drift 7. There is no path that fetches from Apply.

### 5. A signed candidate cannot be applied with `apply_staged`. The function that can is already public.

> then `stage`, then `apply_staged`

`stage` copies the manifest's signature key ids onto the candidate (`update_apply.rs` lines 508–513 and 555–561). A verified manifest has signatures; an unsigned manifest never reaches `stage`. `apply_staged` calls `apply_staged_at` with no trust (lines 921–923). When `signature_key_ids` is non-empty and no trust was passed, `apply_staged_at` returns `ApplyError::TrustState("signed candidate requires an explicit trust check before apply")` and renames nothing (lines 944–949). The production call is `apply_staged_with_trust(layout, trust, now_unix)` (lines 930–936). `trust` is `session.client_trust()` after `bind_trust_file`, or the same state loaded in the helper (drift 6). `now_unix` is `i64` Unix seconds.

This is not an engine change. Do not widen `apply_staged` and do not make it skip the trust check.

Corrected wording:

> The swap call is `apply_staged_with_trust(layout, &trust, now_unix) -> Result<SwapJournal, ApplyError>`. `trust` is the session's `client_trust()` after `bind_trust_file`, or a `ClientTrust` bootstrapped from `TrustRoot::pinned()` and `load_into(layout.updater_trust_file())`. On success the returned journal's step is `Step::NewStaged`. `apply_staged` without trust is the wrong call for a candidate `stage` just wrote. Do not change `apply_staged`.

### 6. `apply_staged` does not fall back to `spawn_helper`. The helper contract in the module comment is the one that governs, and a second `apply_staged` against the Prepared journal fails.

> if the self-rename of the running exe is refused, `apply_staged` already falls back to `spawn_helper` — W2 ships the `udm-updater-helper.exe` binary it expects (per-user, no admin, waits for the main process to exit, performs the same rename sequence, relaunches, exits).

`apply_staged_at` returns `ApplyError::ExeRenameRefused` when the rename of the live `udm.exe` fails. The journal is already `Step::Prepared`, and no live file has been replaced (`update_apply.rs` lines 40–45 and 1008–1020). The function does not call `spawn_helper`. `spawn_helper(layout)` checks `layout.helper_path()` (`<install base>\udm-updater-helper.exe`) and spawns that binary with exactly one argument, `layout.base()` (lines 1076–1088). It does not pass a pid.

A second `apply_staged` or `apply_staged_with_trust` while that journal exists returns `ApplyError::SwapInFlight` (lines 964–966). `journal_clear` is private. The public way to drop a Prepared journal that renamed nothing is `recover_updater`, which clears it and returns `DiscardedPrepared` with `notice: None` (lines 1222–1240). The staged candidate is still on disk; that branch does not call `discard_staged`.

The process that calls `spawn_helper` has to be the process that holds the exe, because the helper is told only to wait for its parent. That process is the GUI. `udm-cli` spawning the helper and exiting does not release a lock held by a running `udm.exe`.

No resume API is required. Do not add one, and do not make `apply_staged` spawn the helper. The helper's `recover_updater` appends an `updater-recovery.log` line tagged `discarded_prepared`. That line is the public sequence, not a reason to change the engine.

Corrected wording:

> On `ApplyError::ExeRenameRefused` the journal is `Step::Prepared` and the live files are unchanged. `apply_staged` does not spawn anything. The GUI, which is the running `udm.exe`, calls `spawn_helper(layout)` and then exits. `spawn_helper` runs `<install base>\udm-updater-helper.exe` with one argument, the install base. If the helper file is missing it returns `ApplyError::HelperMissing`; the GUI reports that and does not exit as if the swap had been handed off.
>
> The helper runs per-user, with no admin, no service, and no scheduled task. It waits until its parent has exited. It loads trust with `TrustRoot::pinned()`, `ClientTrust::bootstrap`, and `load_into(layout.updater_trust_file())`. It calls `recover_updater(layout, now_unix)` to drop the Prepared journal, then `apply_staged_with_trust(layout, &trust, now_unix)`, then starts the new `udm.exe`, then exits. It does not call `fetch`. It does not call `apply_staged` while the Prepared journal is still there.
>
> `udm-cli update apply` does not call `spawn_helper`. If it receives `ExeRenameRefused`, it prints that error and leaves the Prepared journal for the next GUI start, which runs `recover_updater` and keeps the old build. The staged candidate remains for a later apply from the GUI once the lock is gone.
>
> This package builds `udm-updater-helper.exe` and the scratch-layout test copies it to `layout.helper_path()` before the fallback runs. It does not edit the installer. Until the installer package copies the helper, an installed layout that lacks the file gets `HelperMissing` and says so.

### 7. The receipt is `confirm_successful_start` after the new `udm.exe` is running. A sentence that says "on the next start" is not step 7, and the journal test is after `recover_updater`, not before it.

> After a successful swap when the GUI is not the caller, the command reports that the swap completes on the next start (the receipt is the startup path's job, item 3).
>
> … call `recover_updater(layout, now)`. … If the journal sits at `Step::NewStaged` (a swap completed and this start is the new build's first), then once the UI has reached ready state, call `confirm_successful_start(layout)` exactly once.

Section 2.3 steps 7 and 8: the process that applied the update exits and relaunches the new `udm.exe`; on first successful start that build records `Step::Completed` and the `.old` files may be reclaimed. `confirm_successful_start(layout)` is that record (`update_apply.rs` lines 1108–1141). It takes no version argument. It re-checks every live file against the journal, writes `Step::Completed`, reclaims the `.old` siblings, and clears the journal. It returns `ConfirmOutcome::Confirmed { version }` or `NothingPending`. Called at `Prepared` or `OldRenamed` it returns `ApplyError::UnexpectedStep`.

`recover_updater(layout, now_unix: i64)` is the startup call (lines 1211–1214). `now` in the draft is that `i64`, Unix seconds, not a `SystemTime`. After it returns:

- `AwaitingFirstStart` leaves the journal at `NewStaged`.
- `CompletedForward` moves an `OldRenamed` journal to `NewStaged` (lines 1262–1278). That start still owes the receipt. The parenthetical "this start is the new build's first" does not skip it.
- `RolledBack` clears the journal and sets the notice. Do not confirm.
- `DiscardedPrepared`, `Reclaimed`, and `NoJournal` leave nothing to confirm.

A step read taken before `recover_updater` is the wrong predicate. A corrupt `NewStaged` rolls back inside `recover_updater` (lines 1290–1314) and the journal is gone afterwards.

The CLI sentence replaces the relaunch with a promise about a later manual start. If that start is `udm-cli`, the draft never runs `recover_updater` or `confirm_successful_start` there, so a CLI swap stays at `NewStaged` with the `.old` files kept until someone happens to open the GUI. Design step 7 relaunches `udm.exe` so the receipt runs in that process.

Corrected wording:

> `udm.exe` calls `recover_updater(layout, now_unix)` before `EngineBuilder::build` and before the window is created. `now_unix` is `i64` Unix seconds. If `notice` is `Some`, the first UI shows that string. After `recover_updater`, if `current_journal` is `Some` and its step is `Step::NewStaged` (the outcomes `AwaitingFirstStart` and `CompletedForward`), then once the UI has reached ready state the same process calls `confirm_successful_start(layout)` once. It does not call `confirm_successful_start` for any other outcome, and it does not decide from a journal read taken before `recover_updater`.
>
> The GUI, after `apply_staged_with_trust` returns `NewStaged`, exits and starts the new `udm.exe`. That process is the receipt. `udm-cli update apply`, after the same success, starts the new `udm.exe` and does not treat a printed "next start" sentence as the receipt. The receipt function is `confirm_successful_start` in that relaunched process, not a message.

### 8. The checks-enabled flag is described once as install-directory state and once as an ordinary settings control, and the W1/W2 cut plus the case 10 test leave that flag unmeasurable.

Two problems, one flag.

The binding rule puts the flag in "the per-user updater state under the INSTALL directory … not in the download schema." Section 2.4 lines 106–108 allow updater state under the install directory and forbid it in the download schema. The settings UI does the opposite of that file. `settings.slint` lines 1–4: Save pushes the form into the engine, which persists it in the redb file. That struct is `Settings` (`config.rs` lines 92–97), `serde(deny_unknown_fields)`, stored in the data-dir settings table. Its comment says there is deliberately no field for update opt-ins. Item 5, "placed per the existing settings UI conventions," is that pipeline (`state.rs` `save_settings`, which calls `engine.update_settings`). A `Settings` field would be an engine change and a download-schema write. Section 2.4 forbids the write. The epoch document cannot take the flag either: `EpochDoc` is only `last_seen_epoch`, and a rewrite of that file drops the epoch.

The split then makes the flag unreachable. W1 reads it. W2 is the only writer, and W2 is a later merge unit ("Darius after each unit", merge on PASS). W1 on main is a check command that stays on the default off forever, and, until drift 4 is applied, an apply command that never reads the flag. Case 10 was a finding because there was nothing to switch off and no surface whose silence could be measured (`shen-u8-coverage-2026-11-12.md` row 10; U7 round 1: no caller in `udm` or `udm-cli`). Item 8 proposes "a full app/CLI run against a fixture the build is configured to call, zero connections," with the fixture counting hits.

That observation does not close the finding.

- A full run that never invokes the check records zero fixture hits with the flag on or off. U8's corrected wording already forbade a zero hit count on a fixture the run was not actually going to call.
- `udm.exe` startup is not zero sockets. `docs/PRIVACY.md` lines 36–46: initializing the engine can create a local QUIC endpoint. An OS socket count on a full app run fails, or passes, for a reason that is not the updater.
- `FetchSession::open` has no origin override. Pointing the production constructor at the loopback fixture would be a new configuration channel. The test seam that exists is `with_tls` (draft item 4). A fixture hit counter on a binary that calls `open` with the real manifests does not move when the checks-off branch is broken in the direction of `open`.
- The house GUI test path cannot click the control. The observable GUI proof is the same factored function the control calls.

Corrected wording:

> The checks-enabled flag is a file on the install base, distinct from `updater-trust.json`, from the epoch file, and from the data-dir `udm.redb`. Default is absent or off. The settings page may show a checkbox, but Save does not write it through `Settings` or `engine.update_settings`. Do not add a field to `Settings`. The CLI and the GUI read and write that same file. The unit that adds `udm-cli update check` also adds a local command that writes the file and opens no socket, so W1 is not a check that nothing in W1 can enable.
>
> Do not merge a unit that calls `apply_staged_with_trust` unless that same unit contains the GUI or CLI relaunch (drift 7) and the helper (drift 6). W1 may merge without W2 only if W1 does not swap: check, stage, the flag file, the local flag command, and the `udm.exe` startup calls. W2 is the unit that adds the control, the Apply action, the helper binary, and the relaunch. A W1 that swaps, or a W1 whose check cannot be turned on, does not merge alone.
>
> Case 10 stops being a finding only as this test. Invoke the factored check with the flag off and with the flag on. Off: the function prints that checks are disabled, returns without error, a counter in front of `open` / `with_tls` stays 0, and the U8 loopback fixture records 0 hits. On: the same function runs `FetchSession::with_tls` against that fixture (two `https://127.0.0.1` origins, a test `TrustRoot`, no `open`, no real pin string in the test source) and the fixture records the manifest hit. Also assert that `udm.exe` startup calls `recover_updater` and does not call the session factory. Do not assert that the process has zero sockets. Do not add an origin override to `open`. The enabled run is what makes the zero meaningful; a startup that never checks is not the measurement.

## Verdict

**REVISE. 8 drifts.** The draft does not go to Shen until these eight corrected wordings replace the sentences they cite. This note does not dispatch it.
