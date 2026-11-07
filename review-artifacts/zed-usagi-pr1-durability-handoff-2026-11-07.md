# Usagi PR 1 durability handoff

Zed, 2026-11-07. Branch `codex/usagi-durability-pr1`, base `6a52c1573edde10b6dab911cd894b09a0c23d521`, claim commit `3961ba2`. Implementation commit `a9842e4c5ca22fab3af45ee3bc6611c865a711f8`. Owner transferred source from Garen after PR 11. Review against the engine safety implementation spec.

## Implemented

- Every engine progress-save path captures the record and segment snapshot, syncs its claimed partial backing using `File::sync_all`, then passes that exact snapshot to redb. Covers persist, staged persist, background flush and shutdown flush. Failure prevents that snapshot from being saved and retains dirty status for retry.
- A cloned standard file handle is retained from partial claim. Native Windows volume/file index or Unix device/inode binds the receipt to the backing. The current path is checked against that held identity before sync. Windows uses safe winapi-util 0.1.11, already present transitively in the lockfile, now a direct Windows-only core dependency. No new first-party unsafe code.
- Versioned progress_checkpoint metadata contains the backing identity and a structured fingerprint of task id, original/effective URL, destination/name, size, validators, content type, expected hash and exact segments. No received counter sampled after sync can enter that receipt.
- Sync the final tail before optional integrity verification and rename, including empty files. This closes the final-tail exception to progress sync ordering.
- Dirty flags are cleared before snapshot capture. Notifications arriving during I/O survive the save, and failed batches remain dirty.

## Legacy checkpoint read policy

At EngineBuilder startup, a non-completed task lacking a valid version-1 proof has segment done/finished reset to zero. Its task, destination, routing state and ownership reservation remain. The partial is retained and its owned ranges are re-fetched when the user resumes. No automatic network request is triggered. Completed history is retained.

A new proof is accepted only if its snapshot/context fingerprint, backing identity and covered file length match. Missing/replaced/truncated files and changed context invalidate progress. New valid checkpoints preserve resume offsets, as verified by existing range fixtures updated to seed a real synced proof. Raw Store inspection can still show legacy data until an engine save writes its new state. Raw Store::save remains a low-level API; callers persisting progress use TaskRecord::prepare_progress_checkpoint and save the exact record/segments atomically and durably.

## File scope

New core durability module, engine mod/task, record metadata, core manifest/lock, two existing integrity fixture seed helpers, dev-log and private handoff/notes/manifest. Six new tests reside alongside the primitive. Application binaries remain udm and udm-cli, package remains udm-core during this staged upgrade.

## Verification on this Windows checkout

- `cargo check -p udm-core` exit 0 after downloading the pinned safe Windows helper.
- `cargo test --workspace --locked --offline -- --test-threads=1` exit 0, **104/104 PASS**. Core lib 73, checksum e2e 1, G2 10, integrity boundaries 9, privacy 3, regressions 6, GUI locale 2.
- `cargo test -p udm-core --locked --offline` outside sandbox exit 0, **102/102 PASS** with default test threads. One run, not the 100-run flake campaign.
- New tests cover legacy reset without deleting data, data-sync success followed by Store reopen, injected sync failure, injected DB save failure after sync, later progress/context mismatch and replacement of backing while the old handle remains open. Faults are deterministic logical boundaries, not OS power-loss simulation.
- `cargo build --workspace --release --locked --offline` exit 0, native x86_64-pc-windows-msvc. Existing Slint viewport deprecation warnings remain.
- Actual CLI release loopback download exit 0, 131072 bytes. SHA-256 `feb1e4409d009e0ec502eaabe321f86b5197a881e9b765252ec8a75d6957596d` matches the served payload. Data and logs isolated under udm-artifacts/usagi-pr1-cli.
- `git diff --check` PASS before implementation commit.

## Candidate

Local folder `C:/projects/UDM/udm-artifacts/usagi-pr1-a9842e4`, archive `usagi-pr1-a9842e4-portable.zip`. Binary bytes were built from the implementation tree committed as a9842e4. Includes source/build metadata, licenses and portable marker.

| Artifact | Bytes | SHA-256 |
|---|---|---|
| udm.exe | 23895040 | 04ACF5F25E51FADE8F87876EAE25229FBE1239D81608BC5E4929713FD0D2A45F |
| udm-cli.exe | 9167360 | F0FAFC19AC8CAA22636B4A78D0E61FBA127DE30CD63413386909145ACE8BD988 |
| Portable ZIP | Local artifact | 4C4E1F1571CA947EED132598028DC61686313414A3273E6BE9697D91CEC304BF |

Local binaries/logs are not uploaded to GitHub. Garen can fetch the source branch and build this commit on garen-pc. Compare candidate hashes only for supplied identical artifacts, not across independent builds.

## Limits and review requests

- This receipt binds a backing identity; a separate runtime generation id, permit lifecycle and generation quarantine remain PR 3. No multi-path activation or new representation policy.
- Safe replacement, finalization journal, directory metadata durability and adoption after rename-before-completion remain PR 2. Existing overwrite delete-before-rename behavior is still a blocker for that package. This PR adds the data-sync prerequisite only.
- Identity does not detect arbitrary in-place mutation. Context is limited to the request model currently supported. No per-chunk content hashes or signed manifest verification added.
- Sync executes synchronously in the existing persistence path. Measure pause responsiveness and throughput on a slow disk and with multiple active jobs. One failed sync blocks the corresponding batch rather than persisting unsynced progress.
- Headless Xvfb GUI screenshot, native GUI visual QA, Linux Windows cross-build, physical power loss and the 100-run flake campaign are **NOT RUN** here. Native MSVC release build is the build evidence. No UI source changed.
- Darius should inspect every checkpoint call path and the legacy reset policy, then independently exercise resumed valid proofs, legacy partial retention, file replacement, sync/store failure boundaries and Windows pause/cancel/shutdown.

## Ownership and next steps

Zed retains source ownership for review corrections. Garen runs candidate builds/tests and collects VM logs without source edits. Darius reviews independently. Cino approves merge. Source implementation and handoff are ready for review; no merge performed.
