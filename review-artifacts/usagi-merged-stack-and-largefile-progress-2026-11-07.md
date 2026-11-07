# Integrated stack and canonical large-file campaign

2026-11-07, Zed. **Campaign status: RUNNING; not a final matrix PASS.**

## Integration completed

Cino explicitly requested merge and continuation after identifying that Darius
V1.3 covers only the accepted-socket fixture, not an independent review of the
counter change `13b4a9b`. That limitation remains disclosed. Zed inspected the
counter/planner diff and reran the counter branch workspace, 121/121 PASS.

- PR 16 merged first: `cfb10c5e0ea774056976d31a25d52849501ac56c`.
- PR 17 retargeted from the stacked branch to main, then merged:
  `c25931dcb0e1dcb1f4e5e342bcd0104b99c20b98`.
- Integration conflicts were only append-only private Markdown. Both histories,
  cleanup entries and Darius report at `43a0208` were retained.
- `git diff a7749c8 c25931d -- crates packaging` is empty. Canonical reviewed
  harness source remains `e5e1192`; no prototype source was substituted.
- Darius's ALL PASS is accepted within V1.1–V1.6 of the original report,
  [review](darius-review-usagi-verification-harness-2026-11-07.md). It is not
  extended into H2/H3 connections, full latency or actual power-loss evidence.

## Post-merge checks

On the integrated source, before running the large-file campaign:

- `cargo test --workspace --locked --offline`, default threads, exit 0:
  **122 passed + 1 intentionally ignored campaign actor**.
- `cargo build --workspace --release --locked --offline`, native MSVC, exit 0.
- Release CLI loopback, exit 0, 131072 bytes, expected/actual SHA256
  `feb1e4409d009e0ec502eaabe321f86b5197a881e9b765252ec8a75d6957596d`.
- No new GUI source changes/visual claims. Linux cross-build NOT RUN.

| Production binary | Bytes | SHA256 |
|---|---:|---|
| udm.exe | 23930368 | 5C48D4627608747904482DDD43381A0260F373B04409F870AECF2B77397A461B |
| udm-cli.exe | 9202176 | 69E62EBF04ECFF28A7B7133AAB8695913A1F4A38B4FBF51DB15BFFB2F35FCD10 |

Raw post-merge logs and binary inventory:
`udm-artifacts/usagi-largefile-matrix/postmerge-*.log`,
`postmerge-binaries.json`, `environment-inventory.json`.

## Next package and reproducible command

Zed holds source on `codex/usagi-largefile-matrix`, base `c25931d`, claim
`d2d74f8`. Driver implementation `6fd08e4` adds only
`packaging/verification/run-largefile-matrix.ps1` and the engineering log.
It does not modify Rust, dependencies, product TLS or transport behavior.

Actor: packaged `usagi-finalize-test-actor.exe` from reviewed `e5e1192`, SHA256
`F7A4A495E0CC270C8C45BCCD672B25FC620E813BC19AB7EDDB22491322673FAC`.

```powershell
packaging/verification/run-largefile-matrix.ps1 `
  -TestExe <absolute-path-to-canonical-test-actor> `
  -ArtifactRoot <fresh-absolute-artifact-directory> `
  -SizesMiB 4096,16384 -Samples 5 -ReclaimPassedPayload
```

Driver smoke with 1 MiB / one sample: PASS, including process metrics, marker
parsing even with libtest prefix, expected exit 86, independent SHA256 and
contained cleanup. Large campaign started after the release build and CLI
smoke ended, avoiding deliberate build/benchmark contention.

Current local root:
`C:\projects\UDM\udm-artifacts\usagi-largefile-matrix\canonical-4g-16g`.
Execution session 46291 at launch. Continue observing that job; do not start a
second full campaign or competing disk/build workload on the same VM.

## Measurement contract

Each fresh trial runs canonical setup, abrupt exit after Renamed, pending
recovery, a separate Committed recovery invocation, and independent PowerShell
SHA256/length verification. Each recovery actor itself checks identity and
full-record idempotence on a second recovery. No VM power-off occurs.

Saved evidence includes manifest, Store, stdout/stderr per invocation, exit
codes, event timelines, CPU time and sampled peak working set, `samples.json`
and `environment.json`. CPU/working set cover an entire actor invocation,
including its oracle work; they are not phase-specific. Samples can miss short
peaks. File/disk read counters, ETW and CPU sampling of the independent PowerShell
hash are not collected by this driver.

`pre_finalize_check_us` includes baseline-target check plus source BLAKE3 read.
`pending_recovery_us` measures the first production recover call after Store
open. `committed_recovery_us` measures that call on an already Committed record.
Both exclude the actor's subsequent SHA256 oracle read. Invocation wall times
include those oracle reads; do not present wall time as production recovery
latency or user-visible GUI startup. No supplied-SHA256/cancel scenario is added
by repeating this BLAKE3-evidence actor at larger sizes.

The payload is repeated N bytes, old target is small synthetic content. Windows
11 Pro 10.0.26300, NTFS, visible RAM 33485228 KiB, 8 logical CPUs reported as
Intel Xeon E-2286M. Files were freshly written/read; cache is uncontrolled,
not a cold-device test. Host/device cache and physical storage properties are
not established. Five samples do not support p95/p99 or a reliability rate.

## Observed progress, not final results

First 4 GiB sample completed with independent SHA256 and cleanup:

| Metric | Observed |
|---|---:|
| Pre-finalize check | 4.175615 s |
| Pending recovery | 3.581080 s |
| Committed recovery | 1.027 ms |
| Pending actor sampled peak working set | approximately 8.39 MiB |

This row is one sample, not a median or final performance acceptance. Consult
live samples.json for later completed samples; the final report must require
all 10 expected samples, exact sizes, exit/oracle checks and no missing events.

## Resource policy and retained artifacts

About 47.5 GiB free before campaign. Trials are sequential, with a 2 GiB minimum
margin above incoming size. To avoid retaining roughly 100 GiB of successful
test payloads, `-ReclaimPassedPayload` deletes only each newly generated
payload.bin after exact length, canonical recovery and independent SHA256 pass.
It validates the resolved path is within this fresh campaign root and refuses
a reparse-point payload. No recursive deletion or daily-use downloads occur.

Manifest, Store, hashes, raw logs and samples are retained. After intentional
payload cleanup the retained Store references a removed artifact: do not treat
later reopen of that cleaned trial as a spontaneous durability failure. Failed
or incomplete trials are not reclaimed. Physical artifacts can be retained by
omitting the switch on a volume with sufficient room.

## Handoff and remaining gates

Zed owns driver/source corrections and final result disposition. Garen can
inspect retained logs or reproduce the driver separately after the active job;
Darius reviews the driver, cleanup/oracle semantics and final sample table
independently. Cino decides merge of this new package; PR 16/17 merge consent
does not silently merge later source changes.

Still open: final 4/16 GiB matrix results, performance-budget decision, supplied
checksum/cancel/UI responsiveness scenarios, additional progress/commit fault
injections, and real connection/H2/H3 instrumentation with isolated trust
fixtures. Simulation acceptance remains the owner-approved power-failure scope;
no claim of actual VM/host power-loss durability or multi-path readiness.
