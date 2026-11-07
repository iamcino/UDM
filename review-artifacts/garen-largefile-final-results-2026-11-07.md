# Large-file finalize campaign — final results (Garen close-out)

2026-11-07. Collector: Garen, under Zed's continuation handoff `736cff2`
(`review-artifacts/garen-largefile-continuation-handoff-2026-11-07.md`).
Branch: `codex/usagi-largefile-matrix` (PR #18), base main `c25931d`, driver `6fd08e4`.
Scope: the canonical 4 GiB / 16 GiB measurement matrix only — 5 samples per size,
run sequentially by the original job (execution session 46291). The job completed
all 10 samples on its own; **no Garen continuation run was needed** and no
duplicate or replacement samples exist.

- Canonical actor: packaged `usagi-finalize-test-actor.exe` from reviewed harness
  source `e5e1192`, SHA-256 `F7A4A495E0CC270C8C45BCCD672B25FC620E813BC19AB7EDDB22491322673FAC`.
- Single artifact root: `C:\projects\UDM\udm-artifacts\usagi-largefile-matrix\canonical-4g-16g`
  (`samples.json` + per-phase stdout/stderr + manifests/Stores retained there).
- A sample counts only with both RecoveryVerified events (pending + committed,
  idempotent) and `independent_sha256_pass = true`. All 10 qualify.
- Phase exit codes are identical for every sample: setup 0, run **86** (the
  deliberate crash cut at Renamed), pending recovery 0, committed recovery 0.
- Payload SHA-256: 4 GiB samples all `8b78c03699bab6a2f52cbeb36c63a2415046efb1a3169cdc3826b48f0aef14b2`;
  16 GiB samples all `1890916860ad2189d4ea0b83a06adf67297f55926f58aab4c91448267649b17c`.
- Passed payloads were reclaimed by the driver after their oracles passed
  (`payload_reclaimed = true` on all 10); manifests, Stores and logs remain.
  Sampled peak working set never exceeded ~8.8 MB in any phase.

## Results

### 4 GiB (4096 MiB, 4,294,967,296 bytes)

| Sample | Pre-finalize check (s) | Pending recovery (s) | Committed recovery (ms) |
|---:|---:|---:|---:|
| 1 | 4.176 | 3.581 | 1.027 |
| 2 | 4.777 | 4.485 | 1.001 |
| 3 | 4.460 | 2.965 | 0.878 |
| 4 | 4.566 | 4.190 | 1.095 |
| 5 | 4.824 | 4.068 | 0.562 |
| **min / median / max** | 4.176 / 4.566 / 4.824 | 2.965 / **4.068** / 4.485 | 0.562 / 1.001 / 1.095 |

### 16 GiB (16384 MiB, 17,179,869,184 bytes)

| Sample | Pre-finalize check (s) | Pending recovery (s) | Committed recovery (ms) |
|---:|---:|---:|---:|
| 1 | 14.652 | 16.583 | 1.001 |
| 2 | 20.274 | 18.286 | 1.412 |
| 3 | 12.250 | 8.856 | 0.448 |
| 4 | 8.122 | 8.341 | 1.263 |
| 5 | 8.374 | 8.582 | 0.459 |
| **min / median / max** | 8.122 / 12.250 / 20.274 | 8.341 / **8.856** / 18.286 | 0.448 / 1.001 / 1.412 |

## Honest observations (not PASS/FAIL claims)

- **Warm-up split in the 16 GiB series.** Samples 1–2 are markedly slower in both
  pre-finalize check (14.7 s, 20.3 s) and pending recovery (16.6 s, 18.3 s) than
  samples 3–5 (8.1–12.3 s; 8.3–8.9 s). The series was the first heavy disk work
  after the campaign started, so cold cache / first-touch effects are the likely
  explanation, but this run does not isolate the cause. The raw values are
  reported as measured; no samples were re-run or replaced.
- Pending recovery is dominated by the full BLAKE3/SHA-256 verification of the
  payload during adoption — it scales with file size, as designed. Committed
  history recovery stays at ~1 ms at both sizes (identity/length checks only).
- Per the handoff's terms: no p95/p99, no cold-cache claim, **no performance-budget
  PASS** is asserted by this table. It is measurement evidence, not a verdict.
- Simulation only, per Cino's standing decision: the garen-pc VM was never
  powered off; physical power-loss durability remains unverified.

## What remains open after this table

- Real-connection instrumentation and H2/H3 evidence (integrated plan) — open.
- Other approved matrix rows (supplied-checksum flow, cancel responsiveness,
  other conflict policies, pre-data-sync / during-commit cuts) — open.
- Darius independently reviews these final results; Cino merges PR #18.

## Close-out note

2026-11-07 ~22:40, after the campaign finished, the garen-pc scratch trees from
the G1/G2/PR-verification era (~77 GB) were removed with Cino's approval; the
canonical campaign root, manifests, Stores and logs above were not touched.
