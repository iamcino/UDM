# Garen — remaining verification rows (Viktor work-list item 2)

- **Date:** 2026-11-08 (overnight run, Cino's auto-approval order 01:42 +07)
- **Base:** `main` @ `6e22ea2` (PR #20 merge). Binaries built from the merged main
  on garen-pc in the isolated tree `C:\projects\verify-rows-main`:
  `cargo build --release --locked --offline` exit 0; core test build exit 0;
  campaign actor `udm_core-c17025618d070fa0.exe` (same cargo artifact id as the
  PR #17 campaign builds).
- **Scope:** the three remaining rows of the verification item — (A) supplied-checksum
  finalize at scale, (B) cancel during the large-file hash pass, (C) UniqueSuffix
  and Fail under crash cuts. Process-level simulation only; **not** a physical
  power-loss PASS. No production source was edited by Garen; the one custom
  harness is a scratch probe whose source is attached
  (`review-artifacts/garen-cancel-probe-2026-11-08.rs`).

## Row B — cancel during the large-file hash pass

### B-control (baseline, `udm-cli`, 4 GiB loopback)

A 4 GiB payload (zero file, SHA-256
`8479e43911dc45e89f934fe48d01297e16f51d17aa561d4d1c216b1ae0fcddca`) served by
the PR 1 loopback server was downloaded with `udm-cli get --no-wait` + `watch`,
2 segments, fresh data dir. Result: **completed**, final file SHA-256 matched
the served payload exactly. Timeline: the `.udm.part` file is preallocated at
full size and first visible at ~2.1 s; the rename to the final name happened at
~30.4 s; `list` showed `completed` at ~31.0 s.

### B1 — cross-process cancel (CLI surface): cannot be delivered

While `watch` ran the task, a second `udm-cli` process attempted
`cancel 1` **37 times** between 21.7 s and 46.9 s (spanning late transfer and
the whole finalize/hash window). **Every attempt failed** with:

```
udm-cli: the udm database is locked by another running instance (...\udm.redb)
```

`list` from a second process fails the same way while an instance is running.
The download completed normally. **Finding:** at the CLI surface a cancel
cannot be delivered to a running instance at all — the store is single-instance
locked — so the row's question is only meaningful in-process (GUI / engine API).

### B2 — in-process probe (`Engine::cancel` during the verify pass)

Scratch probe (source attached): in-process engine, 2 GiB loopback download,
1 segment, supplied `sha256` so a verify pass runs at finalize; the snapshot
was polled every ~2 ms; `verify_bps > 0` marks the verify phase. Cancel was
fired on the first verify signal (trial 3) or by a fallback 300 ms after
`received == total` (trials 1–2). Trials ran under concurrent agent load on
the VM, so absolute timings are load-affected; the state outcomes are the
evidence.

| Trial | transfer full | verify seen | cancel issued | terminal | cancel→terminal | final state |
|---|---|---|---|---|---|---|
| 1 | 2,823 ms | 6,895 ms | 3,125 ms (fallback) | 6,898 ms | 3,773 ms | Canceled |
| 2 | 3,496 ms | 10,915 ms | 3,798 ms (fallback) | 10,918 ms | 7,119 ms | Canceled |
| 3 | 22,730 ms | 22,734 ms | 22,734 ms (in verify) | 22,737 ms | **2 ms** | Canceled |

In all trials: state **Canceled**, **no final file**, partial retained,
`computed_hash` stayed `None` — the verify pass never completed under a
pending cancel.

**Conclusions.** A cancel issued *during* the hash/verify pass takes effect
essentially immediately (~2 ms) and safely prevents completion. A cancel
issued in the window between transfer-complete and verify-start is honored at
the verify stage boundary (3.8 s / 7.1 s under load in trials 1–2) — the
deferral window is *before* the pass (finalize preparation), not during it.

**Row B verdict: PASS** (in-process behavior correct and prompt during the
pass; cross-process CLI limitation documented as a design fact, B1).

## Row A — supplied-checksum finalize at scale (CLI surface)

Same 4 GiB payload, production `udm-cli get --hash sha256:<hex>`, fresh data
dir per trial:

- **A1 — correct supplied SHA-256:** `get` exit 0 in 44.3 s; task **completed**;
  final file 4,294,967,296 B; independent SHA-256 of the final file **matches**
  the supplied digest.
- **A2 — wrong supplied SHA-256** (first hex digit flipped): `get` exit 3 in
  43.1 s; task **failed** with `checksum mismatch (sha256): expected 0479e439…,
  computed 8479e439…`; **no final file** was produced — the destination holds
  only `payload.bin.udm.part` (4 GiB, retained and accounted as "4.00 GiB on
  disk").

**Row A verdict (CLI surface): PASS.** Actor-level supplied-hash trials under
crash cuts (SHA-256 / wrong-digest through the finalize journal) run under
Row C's harness gate below.

## Row C — UniqueSuffix and Fail under crash cuts (+ actor-level hash rows)

Harness: Viktor's test-only actor knobs (`b5ca299`, `UDM_CAMPAIGN_POLICY` /
`UDM_CAMPAIGN_HASH` in `finalize_campaign_tests.rs`), gated by Darius —
**ALL PASS, 5/5 gates** (`6effa0a`). Garen rebuilt the actor from that source
in the verify tree and drove it directly (the packaging runner rejects the
Fail row by design). All trials 1 GiB except the marked 4 GiB scale trial;
every trial is setup → cut (`process::exit(86)`) → double recovery, with
independent SHA-256 checks of the resulting files.

| Trial | Result | Evidence |
|---|---|---|
| UniqueSuffix × Prepared / Renamed / MetadataSynced / BeforeCompletion / CompletionRecorded | **PASS ×5** | run 86, recover 0; completed file is `payload (1).bin` with SHA-256 == manifest; the pre-existing 19-byte `payload.bin` is intact; part consumed |
| Fail × Prepared / Renamed | **PASS ×2** | run exits 0 with `FinalizeRejected` ("destination already exists"); old target and part untouched; no suffixed file created |
| Supplied SHA-256 × Prepared / Renamed | **PASS ×2** | run 86, recover 0; final file SHA-256 == supplied digest |
| Supplied SHA-256 at 4 GiB × Renamed | **PASS** | run 86, recover 0; final file SHA-256 == supplied digest |
| Wrong BLAKE3 × Prepared | **PASS** | run 86; recovery exits 101 — task state `Failed`, adoption refused; old target intact (rename never happened) |
| Wrong SHA-256 × Renamed | **PASS (safety property)** | run 86; recovery exits 101 — task state `Failed`, adoption refused. Nuance: the rename precedes this cut, so the final path already holds the new content (SHA-256 == manifest); recovery leaves the bytes untouched and fails the task rather than completing it — the digest gate guards adoption/completion, it cannot un-rename. This matches the PR 2 rule that ambiguous files are never deleted. (An early draft of this report's driver asserted the old target would survive a post-rename cut; that assertion was mis-specified and is corrected here with the trial directory as evidence.) |

One mechanism note: in the actor, `complete()` publishes without verifying
the supplied digest inline; the refusal surfaces when recovery evaluates a
**pending** intent. At the `CompletionRecorded` cut the intent is committed
and recovery does not re-hash (per Viktor's knob notes) — the negative rows
therefore use pending cuts. The production engine path verifies inline: the
CLI trial A2 above failed during `get` itself.

**Row C verdict: PASS** — 12 of 12 trials met the safety expectations
(the wrong-SHA-256/Renamed trial with the documented rename-ordering nuance).

## Overall

Rows A, B and C are **closed** by this report: supplied-checksum finalize at
scale (CLI + actor), cancel during the large-file hash pass (in-process
prompt; cross-process CLI delivery impossible by the single-instance store
lock), and UniqueSuffix/Fail under crash cuts. Remaining open in the wider
verification item: real-connection / H2 / H3 runtime evidence (awaits the
instrumentation implementation, slices I1–I5, design gated ALL PASS tonight)
and final GUI/locale QA. Still process-simulation only — no power-loss PASS
is claimed.

## Environment

garen-pc (Windows 11 Pro build 26300, Xeon E-2286M, 31.9 GB RAM). Loopback
server: the PR 1 threaded server (`C:\projects\serve_loopback.exe`, payload in
RAM, port 18099); its payload file was replaced by the 4 GiB zero file for
these trials (the original 128 KiB payload is backed up as
`payload-128k.bak` alongside it). Raw logs on the VM: `C:\projects\verify-rowb-control.log`,
`C:\projects\verify-rowb-cancel.log`, `C:\projects\verify-probe.log`,
`C:\projects\verify-rowa.log`; trial data under `C:\projects\verify-rows\`.
