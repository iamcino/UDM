# Usagi PR 2 follow-up verification plan

2026-11-07. Cino authorized merging PR 15 with this follow-up plan. Reviewed source is 29730af, implementation 5017e99 and test follow-up 16f60a1. Subsequent PR commits consolidate documents. The merged SHA must be recorded as the production baseline when this campaign starts.

**Status: PLANNED.** This document records test work, not new PASS results. Existing evidence is 117 core / 119 workspace tests and four child-process exits. Physical power loss, Windows namespace durability under power loss, and large-file hash/recovery latency remain open verification items after merge.

## Ownership and sequence

| Owner | Work and deliverable |
|---|---|
| Zed | Design and claim a test-harness change using the existing finalize hooks; provide exact checkpoint/cut controls, large-file inputs, event timestamps and expected file/hash manifest. Review anomalies and own engine corrections |
| Garen | Inventory available disk and VM-host controls, run latency and VM-loss cases on a disposable clone, preserve complete logs and hashes. Use the supplied harness without editing source while Zed owns it |
| Darius | Independently reproduce risky rename/recovery cases on Windows/NTFS, review the result matrix and classify PASS/FAIL/NOT RUN within the actual storage stack |
| Cino | Supply any needed VM-host control and approve a performance budget after baseline measurements. A real hardware power-cut campaign needs a dedicated test machine and a separate concrete execution decision |

Run the large-file pilot first, then deterministic process-cut replay, then disposable VM power-off cases. Follow with independent Darius checks. PR 3 work must retain these open items in its handoff. Multi-path activation remains gated by the complete engine safety acceptance matrix.

## Reproducible environment

Use an isolated copy of the merged tree and a dedicated UDM data/download directory on a disposable NTFS test disk. Record commit, executable SHA256, Rust/Cargo, Windows build, NTFS volume, hypervisor version, virtual disk format/controller, snapshots, host filesystem, storage device and observed cache/flush configuration. Record configuration read-only. Avoid changing Windows security, privacy, routing or disk-cache settings for the app.

Keep old destination data O and incoming data N different, with independently generated expected lengths and SHA256/BLAKE3 hashes. Retain the manifest and host-side logs outside the guest disk being crashed. Include no-existing-destination, Overwrite, UniqueSuffix and Fail cases. Keep each case's database, files and recovery report separate. Schema 2 test DBs stay separate from daily-use data.

Restore the clean clone for every power-off trial. Snapshot/restore must happen outside the interval being measured. Hash artifacts and inventory paths before launching recovery as well as after it, using an inspection copy when needed so inspection does not alter the test guest's cache state.

## Distinct failure models

| Model | What it exercises | Claim supported |
|---|---|---|
| Child process abrupt exit | Destructors and normal application shutdown are skipped | Process-exit recovery; existing four-cut evidence is available |
| VM forced power-off from hypervisor | Guest RAM is lost without guest shutdown; host storage/cache remains powered | Guest/VM-loss behavior on the recorded virtual storage stack |
| Physical storage/host power loss | Host/device caches and hardware flush behavior are included | Only the exact dedicated hardware/storage arrangement tested |

A guest reboot, graceful shutdown or stopping only the UDM process does not substitute for VM power-off. VM power-off does not prove physical device power-loss durability. Never hard-reset the working garen-pc instance holding ongoing work or credentials as part of this plan. Use its disposable test clone and external host controls.

## Required harness controls

Current hooks run inside tests. Zed must provide a separately identified test harness that exercises the same production finalize and Store paths with configurable payloads and cut points. Do not insert sleep-only races or silently instrument the shipping binary. Record both harness and production commits.

For each cut, signal the host through an already-established serial or streaming control channel and stop at the boundary until the host acts. Do not create and fsync a guest marker file to announce the cut, because that can change the storage ordering being tested. Record the host's observed signal and power-off command timing. A missed or late cut is an invalid trial, not a PASS.

Cuts need access to data-sync completion and durable Store commits as well as the existing Prepared/Renamed/MetadataSynced/BeforeCompletion boundaries. The harness is future test work and has not been implemented by this documentation change.

## Power-off and namespace matrix

| Cut | Required observations after restart |
|---|---|
| Data written, before data sync | Old destination remains intact. Uncheckpointed incoming coverage is not trusted |
| Data sync done, before durable prepare | Old destination remains intact. No transaction is inferred from a filename alone |
| Prepared commit acknowledged, before rename | Journal is present. Matching source/context/hash can finish locally; original target remains until publication |
| Rename applied, before namespace sync | Reconcile actual source/final identities against intent. Never adopt unrelated or hash-mismatching data |
| Namespace sync returned, before completion commit | Reconcile the Prepared intent and verify the adopted bytes; record any loss of an acknowledged namespace operation |
| During completion commit | Recover either a valid Prepared transaction or a valid Committed record. No invented intermediate progress |
| Completion commit acknowledged, before UI event | Report Completed only for the matching final artifact. Missing/replaced artifacts must be surfaced |

For the four established finalize cuts, start with five disposable VM trials per cut. Add the other cuts when the harness exposes them. This is an initial sample, not a reliability-rate guarantee. Expand repetitions for any anomaly and preserve failed trials before restoring the clone. Repeat selected before/after-rename cases on another NTFS volume or virtual-disk configuration when available. Mark unavailable environments NOT RUN.

Apply three separate oracles to each trial.

1. **Safety** — no Completed with wrong length/hash/context, no deletion of unrelated files, old target intact before publication or when native rename fails, and ambiguous files retained.
2. **Durability/recoverability** — determine whether data and namespace operations acknowledged as durable survived. Missing acknowledged data is a recovery/durability failure even if the app safely reports Failed. Do not count safe error reporting as successful durable recovery.
3. **Idempotence** — recover twice with no network. Stable file identities, hashes, resolved paths and task status must not change or create duplicate outputs on the second pass.

If Windows loses a namespace operation, report its exact cut, journal state and source/final evidence to Zed. Any stronger implementation, such as a backup transaction or platform-specific durability primitive, needs a focused design and source claim before correction. Preserve the observation as a blocker to a corresponding stronger durability claim.

## Large-file hash and recovery latency

Use a local controlled server so WAN variance does not dominate. Pilot at 1 GiB, then 4 GiB and 16 GiB when free space permits. Record skipped sizes and available space. Run datasets sequentially so the disk budget includes the old target, incoming file, retained trial artifacts and database. Keep expected hashes independent of the measured invocation.

| Scenario | Measurement |
|---|---|
| No supplied checksum | BLAKE3 recovery-evidence pass duration, bytes read, effective MiB/s, CPU, peak working set and finalization time |
| Supplied SHA256 with verification enabled | Verification duration and finalize duration; verify the intent reuses the verified digest |
| Supplied BLAKE3 with verification enabled | Verification and finalize duration on the same storage environment |
| Prepared after rename, completion absent | Startup recovery hash duration, time until task state is available, disk/CPU/memory, and absence of network re-download |
| Valid Committed history | Startup scan latency, confirming that normal history validation does not perform a full-file recovery hash |
| Cancellation during hashing | Time from cancel request to acknowledged terminal state, with no partial finalize or false completion |

For each scenario/size, collect at least five runs. Label the first and repeated passes separately. Use a fresh VM state or a file larger than available RAM when practical to investigate cache effects, but do not claim a genuinely cold device cache from those steps alone. Avoid global cache-clearing tools or system policy changes. Record observable disk-read bytes and cache assumptions.

Capture a timeline for transfer end, data sync, verification start/end, Prepared commit, rename, completion commit and state/event publication. For pending recovery, also capture process start and recovery start/end. Measure user-visible delay separately from hash throughput. Collect raw samples, median, min/max and range of cancellation delays. Five samples are insufficient for a stable p95/p99 claim.

No numeric latency budget is approved yet. After the 1 GiB pilot, Zed proposes a budget based on measured storage throughput and UI responsiveness for Cino to approve before assigning a performance PASS. Correctness failures, hangs and unexpected network re-download are failures regardless of that budget. Keep functional PASS and performance measurements separate.

## Report and closure

Each report includes commit/base, harness version, binary hashes, environment, exact commands, complete exit codes, case/cut id, repetition count, original/recovered file identities and hashes, DB phase, raw timing/IO samples, status and preserved artifact location. Local paths alone are not an accessible handoff; commit the Markdown report to the private repository and register it in the cleanup manifest. Raw logs/disks stay in controlled artifact storage.

Garen submits measurements and VM-loss observations. Darius independently reviews at least the before/after-rename and completion-commit cases plus one large-file pending recovery. Zed records the disposition of every open item and any required fix. Cino decides acceptance of the resulting claims. Until then, the merge carries the documented verification limits from PR 2.
