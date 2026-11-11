# Viktor fidelity review — U4 dispatch draft (not issued)

| | |
|---|---|
| Verdict | **U4 REVISE. 15 drifts.** |
| Date | 2026-11-11 |
| Reviewer | Viktor (reviewer seat). Draft not edited. Nothing dispatched. |
| Draft | `C:\projects\u4-envelope-draft.md` (outside the repo; still marked NOT YET ISSUED) |
| Authority read | U2 design REV1. There is no `docs/shen-u2-design-2026-11-09-REV1.md` in this tree. The REV1 text is `review-artifacts/shen-u2-design-2026-11-09.md`, revision commit `7607c74`. Normative sections for this unit: **2.3** (held staging, atomic swap, journal, recovery, retention), **2.5** (install and portable layout, `staging\`, `previous\`), **4** (explicit-apply positive case and the fault-injection cut points). The apply gate is also the lifecycle in **2.1** and the non-goal in **3**. Retention is closed in **5** by pointing back at 2.3. |

The comparison is rule by rule against those sections. A rule the design states has to appear with the same meaning. A rule the design does not state has to stay out. House milestones that match the confirmed U3 envelope are not design rules.

## Lines that hold

- Authority and base match the confirmed U3 envelope's frame: Cino order 2026-11-10 09:02, delegation annex since 2026-11-10 20:33, continue on the chain branch `shen/u2-implementation`, SHA left for the coordinator at issue. The branch name is the chain branch. It is not an assignment of the U4 seat. Drift 1 is the title's seat name only.
- The U3 handoff is the right input: verified extracted files go to a held staging area, and an unverified payload never reaches staging. That matches REV1 2.1 (a refusal is no staging) and 2.5 (each file verified after extraction and before staging). U3 already performs that check. U4 does not reopen it.
- "Rename, never overwrite-in-place" is the NTFS constraint in section 2.3 (a running `udm.exe` can be renamed and cannot be modified or deleted in place). The same sentence then replaces that protocol with a directory-level exchange. That replacement is drift 6.
- A durable journal record before any rename is Step::Prepared. It is the first write, not the whole journal. Drifts 9, 10, and 11 are the content, the later markers, and the store.
- "Old build intact or new build complete" matches the post-recovery end state in sections 2.3 and 4: a working install of one build or the other. "Never a mixture" does not match the mid-sequence state. That is drift 12.
- The cardinality "one previous build" is the section 2.3 retention subject. The trigger and the object of removal do not hold. That is drift 13.
- Milestones (claim, LXC fmt/clippy/workspace tests, patch relay, garen landing, Darius, U5 waits on the U4 verdict) are the same house frame as the confirmed U3 envelope. They add no design behavior.
- REV1 section 1.3 and the section 4 privacy/docs sentence stay unit U7, as the confirmed U3 envelope already assigned privacy defaults and idle behaviour. This draft is not charged for leaving them out.

## Drifts

### 1. Title hard-names the implementer

> DISPATCH DRAFT - U2 chain unit U4 (held staging, rename swap, rollback journal) for Shen.

The U4 seat is not assigned. The envelope must not name one. "For Shen" assigns Shen.

Corrected wording:

> DISPATCH DRAFT - U2 chain unit U4 (held staging, rename swap, rollback journal). The implementer seat is unassigned. The coordinator names the seat at issue. NOT YET ISSUED.

### 2. Apply gate dropped; "never executed" added

> Held staging: verified extracted files (the U3 handoff) are placed in a held staging area inside the install directory tree; nothing in staging is ever executed or treated as installed.

Section 2.3: a verified new build goes to a held staging area, never over the live install. Nothing is replaced until the user explicitly applies the update. There is no auto-install and no silent install. Section 3: no auto-install, no silent update, no forced update. Section 2.1 lifecycle: held staging, then explicit user apply, then the journaled swap. Section 4 positive case: a staged build is applied only on explicit user action.

"Nothing in staging is ever executed" is not a REV1 rule. The new build is launched after it has been renamed into place as `udm.exe`. The sentence as written allows a swap as soon as staging is filled.

Corrected wording:

> Held staging: verified extracted files (the U3 handoff) go to a held staging area, never over the live install. Nothing is replaced until the user explicitly applies the update. There is no auto-install, no silent install, and no forced update (REV1 sections 2.3, 2.1, and 3).

### 3. Per-user boundary dropped

Section 2.3: staging and rollback live per-user only. Same install scope as today: per-user install, no HKLM, no admin, no services, no scheduled tasks. The draft never says this.

Corrected wording:

> Staging and rollback are per-user only: per-user install, no HKLM, no admin, no services, no scheduled tasks (REV1 section 2.3).

### 4. One staged candidate dropped

Section 2.3: the staging area holds at most one staged candidate plus the one retained previous build. The draft's retention sentence is only about previous builds. The candidate cap is absent.

Corrected wording:

> The staging area holds at most one staged candidate plus the one retained previous build (REV1 section 2.3).

### 5. Section 2.5 layout dropped

"Inside the install directory tree" does not state the layout. Section 2.5: per-user installed mode is `%LOCALAPPDATA%\Programs\UDM` (`udm.exe`, `udm-cli.exe`, `assets\`, `staging\`, `previous\`, updater state file, `udm.redb` with the updater journal table). Portable mode uses the same layout relative to the executable directory (no registry, no HKLM, no per-user path assumptions). The section 2.3 swap protocol is identical in both modes; only the base directory differs.

Corrected wording:

> Layout (REV1 section 2.5): per-user installed mode is `%LOCALAPPDATA%\Programs\UDM` with `udm.exe`, `udm-cli.exe`, `assets\`, `staging\`, `previous\`, the updater state file, and `udm.redb` holding the updater journal table. Portable mode uses the same layout relative to the executable directory, with no registry, no HKLM, and no per-user path assumptions. The section 2.3 swap protocol is identical in both modes; only the base directory differs.

### 6. Directory-level exchange replaces per-file rename

> Atomic swap: installation is an NTFS rename swap - the staged build is renamed into place as a directory-level exchange; the running build is never overwritten file by file.

Section 2.3 states the opposite shape. There is no single instant at which all files switch. Atomicity is per-file rename plus journal ordering. Each file move is one NTFS rename. The journal lists every file with its expected SHA-256. A crash mid-sequence never leaves a partially written file. It leaves a detectable mix of whole old files and whole new files, which startup reconciliation resolves. "Never overwritten file by file" in this sentence forbids that protocol.

Corrected wording:

> Atomic swap (REV1 section 2.3): a running `udm.exe` is locked against modification and deletion and can be renamed while running. The swap uses rename, never overwrite-in-place. There is no directory-level exchange and no single instant at which all files switch. Each file move is one NTFS rename, atomic per file. The journal lists every file with its expected SHA-256. A crash mid-sequence leaves a detectable mix of whole old and whole new files, never a partially written file. Startup reconciliation resolves that mix.

### 7. Swap sequence dropped

Section 2.3 numbers the primary path, performed by the running process after the user explicitly applies the update. The draft has none of the eight steps.

Corrected wording:

> Swap sequence, after the explicit apply (REV1 section 2.3): (1) write the journal record Step::Prepared durably, before any rename; (2) rename the running `udm.exe` to `udm.exe.old`; (3) move the staged candidate to `udm.exe`; (4) move the staged `udm-cli.exe` onto `udm-cli.exe` by direct rename, because the CLI is not running; (5) move staged assets into place file by file; (6) record Step::NewStaged; (7) exit and relaunch the new `udm.exe`; (8) on first successful start the new build records Step::Completed, and the old `.old` files may be reclaimed.

Step::OldRenamed is not a ninth numbered step. The journal and recovery bullets still require that marker. Its write point is drift 10.

### 8. Trampoline helper dropped

Section 2.3: if the self-rename is refused (for example the file is locked by antivirus), the updater spawns the unprivileged helper `udm-updater-helper.exe`, shipped in the install directory. The helper waits for the main process to exit, performs the same rename sequence, relaunches the new build, and exits. It runs per-user, with no admin rights, no service, and no scheduled task. The draft has no fallback.

Corrected wording:

> Trampoline fallback (REV1 section 2.3): if the self-rename is refused, including a file locked by antivirus, the updater spawns the unprivileged helper `udm-updater-helper.exe` shipped in the install directory. The helper waits for the main process to exit, performs the same rename sequence, relaunches the new build, and exits. The helper runs per-user, with no admin rights, no service, and no scheduled task.

### 9. Journal fields invented

> every swap writes a durable journal entry BEFORE the swap (what was where, which version and epoch, the previous build location)

Section 2.3, Step::Prepared, records three things: the new build version, the per-file hashes, and the target paths. It is committed durably before any rename. It does not record an epoch, a previous-build location, or a what-was-where pair. `manifest_epoch` lives in the updater state file (section 2.1). It is not a swap-journal field.

Corrected wording:

> Step::Prepared records the new build version, the per-file SHA-256 hashes, and the target paths, and that record is committed durably before any rename (REV1 section 2.3). The swap journal does not record an epoch, a previous-build location, or a what-was-where pair.

### 10. Four phase markers collapsed into one pre-swap entry

The "BEFORE the swap" clause is Step::Prepared only. Section 2.3 holds one swap transaction with four markers. Prepared is committed before any rename. Step::OldRenamed means the running exe has been renamed to `.old` and the new exe is not yet in place (this marker sits between numbered steps 2 and 3; the numbered list does not give it its own token). Step::NewStaged means all new files have been moved into place (numbered step 6). Step::Completed means the new build has been verified started at least once (numbered step 8). Section 4 terminates the process after Prepared, after OldRenamed, and after NewStaged. One pre-swap entry cannot name those cut points.

Corrected wording:

> The journal is one swap transaction with four phase markers, written in this order (REV1 section 2.3): Step::Prepared, committed durably before any rename; Step::OldRenamed, once the running exe is renamed to `.old` and before the new exe is in place; Step::NewStaged, once all new files are in place; Step::Completed, once the new build has started successfully at least once. The Prepared write does not replace the three later writes.

### 11. Journal store dropped

Section 2.3: a dedicated table in `udm.redb`, the same store as the PR 2 journal, holding one swap transaction. The swap reuses the PR 2 finalize-journal pattern: a durable intent record committed before the operation, native rename on NTFS, a completion commit, and automatic startup recovery. "One swap transaction" is the shape of that record. It is not a refuse-or-serialize rule for a second apply. That invention is drift 15.

Corrected wording:

> The journal is a dedicated table in `udm.redb`, the same store as the PR 2 journal, holding one swap transaction (REV1 section 2.3). The swap reuses the PR 2 finalize-journal pattern: a durable intent record committed before the operation, native rename on NTFS, a completion commit, and automatic startup recovery reconciliation.

### 12. Recovery procedure replaced

> on any failure during or after the swap, including a crash or power loss mid-swap, startup recovery reads the journal and restores a consistent state - old build intact or new build complete, never a mixture.

The end state (old intact, or new complete) holds. The rest does not. Section 2.3 names `recover_updater()`, run at every startup before the UI launches, with a different action at each marker. "Any failure restores" drops forward completion. "Never a mixture" denies the detectable mix of whole files that section 2.3 says a crash leaves until reconciliation. Power loss and process kill between any two journal steps are in scope. The design says it names no cut point it cannot recover from.

Per-marker outcomes, same section:

- Prepared (no rename done): discard the journal and keep the old build.
- OldRenamed: move the staged candidate into place if all hashes verify; otherwise restore `.old` to `udm.exe`.
- NewStaged: re-verify the new files' hashes and either complete the swap, awaiting the first-successful-start receipt, or restore the `.old` files.
- Completed: reclaim the `.old` files.
- If the new build fails to start: the retained previous build is the rollback target, the failure is reported locally, and the next launch runs `recover_updater()` and restores it before the UI appears.
- Every reconciliation is logged locally. A rollback is surfaced as a user notice. Section 2.1 names that notice: "Update applied, new build failed to start, rolled back".

Corrected wording:

> `recover_updater()` runs at every startup before the UI launches and reconciles the journal (REV1 section 2.3). At Step::Prepared it discards the journal and keeps the old build. At Step::OldRenamed it moves the staged candidate into place if all hashes verify, otherwise it restores `.old` to `udm.exe`. At Step::NewStaged it re-verifies the new files' hashes and either completes the swap, awaiting the first-successful-start receipt, or restores the `.old` files. At Step::Completed it reclaims the `.old` files. Power loss or process termination between any two journal steps is recoverable: the journal names the interrupted step, files are whole, and recovery either completes the swap forward or restores the previous build. Every reconciliation is logged locally. A rollback is surfaced as a user notice, using the section 2.1 state "Update applied, new build failed to start, rolled back" when the new build fails to start. A crash may leave a mix of whole old and whole new files until this reconciliation runs. The end state is one working install, never a corrupted or half-swapped install.

### 13. Retention hedged

> Exactly one previous build is retained for rollback; older builds are removed only after the new build has completed its first successful start (or the journal equivalent the design states).

Section 2.3, and section 5 closing the open question by pointing at 2.3: exactly one previous build is retained, until the new build has started successfully at least once; only then may the old build be reclaimed. "Started successfully" means the new binary launches, reports its version, and reaches ready state (UI or CLI ready) without crashing. Only then is Step::Completed recorded. At Step::Completed, recovery reclaims the `.old` files. Section 4's positive case is the same: the new build starts, Step::Completed is recorded, the old build is reclaimed.

Three changes of meaning:

- "Or the journal equivalent the design states" offers a substitute trigger. Section 2.3 defines the trigger. There is no equivalent.
- "Older builds" are not the object. The one retained previous build is the object, and it is reclaimed at Step::Completed. The design does not keep that previous build after success and delete a still-older one.
- "Completed its first successful start" is not the definition above. Ready state, reported version, and no crash are required before Step::Completed.

The standing count of one is the cap during the unproven window (with drift 4's one staged candidate). It is not a previous build that survives Step::Completed.

Corrected wording:

> Retention (REV1 section 2.3, closed in section 5): exactly one previous build is retained, until the new build has started successfully at least once; only then is that previous build reclaimed. Started successfully means the new binary launches, reports its version, and reaches ready state (UI or CLI ready) without crashing. Only then is Step::Completed recorded. At Step::Completed the `.old` files are reclaimed. The previous build is not reclaimed before that, and it is not kept after that. No journal equivalent substitutes for this start.

### 14. Test list misses the named cut points and locks the wrong outcomes

> TESTS: fixture coverage for - swap completes and the journal records both sides; failure injected at each swap step restores the old build; crash simulation between journal write and swap, and after swap before commit, both recover consistently; the retained-previous count is exactly one after two successive swaps; ...

Section 4's fault injection: terminate after Step::Prepared, after Step::OldRenamed, and after Step::NewStaged. The next launch runs `recover_updater()` and ends with a working install, either the new build (swap completed forward, hashes verified) or the previous build (rollback, `.old` restored), with a local log entry and a user notice, and never a corrupted or half-swapped install. Named cases: kill during the `udm.exe` rename, kill during the `udm-cli.exe` move, kill during asset moves, kill before the first successful start.

"Restores the old build" at every step forbids the forward path section 4 requires and section 2.3 specifies (OldRenamed completes forward when hashes verify; NewStaged may await the first-successful-start receipt). "Both sides" is not the Prepared record (drift 9). "Before commit" is not a named cut. The two crash windows omit OldRenamed, the three in-move kills, NewStaged, and kill-before-first-start. "Exactly one after two successive swaps" keeps a previous build after success. Drift 13 reclaims it at Step::Completed. After two swaps that each recorded Step::Completed, those `.old` files are gone, and two previous builds are never held together.

Corrected wording:

> TESTS, from REV1 section 4 and the section 2.3 outcomes those cases reach: a staged build is applied only on an explicit user action, and no swap runs without it. When the new build starts, Step::Completed is recorded and the old build is reclaimed. The previous build is not reclaimed before that start. After two swaps that have each recorded Step::Completed, the `.old` files from both are reclaimed, and the fixture never holds two previous builds. Terminate after Step::Prepared, after Step::OldRenamed, and after Step::NewStaged. The next launch runs `recover_updater()` and ends with a working install: either the new build, swap completed forward with hashes verified, or the previous build, rollback with `.old` restored. Each of those runs leaves a local log entry and, on rollback, a user notice, and never a corrupted or half-swapped install. Named kills: during the `udm.exe` rename, during the `udm-cli.exe` move, during asset moves, and before the first successful start. Marker outcomes are not flattened: after Prepared the journal is discarded and the old build is kept; after OldRenamed the staged candidate moves into place only if all hashes verify, otherwise `.old` is restored to `udm.exe`; after NewStaged the hashes are re-verified and the swap either awaits the first-successful-start receipt or the `.old` files are restored. The success-path journal check is that Step::Prepared recorded the new build version, per-file SHA-256 hashes, and target paths before any rename, and that Step::Completed was recorded only after the defined successful start.

### 15. Second-swap rule invented

> a second swap while one is in flight is refused or serialized per the design.

REV1 does not say this. No section chooses refuse or serialize. The only nearby sentence is section 2.3's "holding one swap transaction", which is the journal shape already in drift 11. It does not say what a second apply does while a transaction is open. The "or" leaves the choice to the implementer and attributes it to the design.

Corrected wording:

> Delete the second-swap test. Do not write a refuse rule or a serialize rule. REV1 section 2.3 does not state one. The one-swap-transaction sentence stays the journal shape in drift 11 and is not a concurrency protocol.

## Clearance

U4 clears when the title names no seat, and the fifteen corrected wordings above replace the corresponding draft sentences. The draft's own holds stay: U3 handoff into held staging, unverified bytes never staged, rename rather than in-place overwrite, Prepared written before any rename, recovery ending in one intact build or the other, and the house milestone frame.

Filing note, not a drift: the draft header still waits on the unit U3 verdict. That verdict is already PASS, Darius `360c6fd`, landed `7d04f4c`. The corrected header in drift 1 does not keep that wait. The base SHA stays for the coordinator to name at issue.
