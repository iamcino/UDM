# Zed CI fixes - 2026-11-11

Task: gateway `20261111T113810-95c65c`, from garen; owner assigned both fixes in active user session. Worktree `C:/projects/UDM-cifix`, branch `zed/ci-fixes`, base `68841a9`. Claim is first commit `fe0b884`. Investigation read in full: `C:/projects/viktor-ci-investigation.md` (169 lines, both runs).

## Changes

- `c03033d`: fixture pairs IPv4/IPv6 loopback TCP listeners in up to 32 attempts. IPv6 AddrInUse releases the IPv4 listener, yields, and chooses another ephemeral port. IPv4 failure, unexpected IPv6 error, or retry exhaustion fails explicitly. Missing IPv6 loopback (AddrNotAvailable or address-family unsupported) prints SKIP and returns None; all S0/S1/S2/S3 fixture callers explicitly return from their test in that case. The port-collision path no longer says NOT RUN.
- `2dad7e8`: `body_read_pending` is sticky from the first body poll through response destruction. Returned DATA or errors cannot clear it. Abort after a body poll avoids h3-quinn stop_sending; response stream Drop remains responsible for the receive half. Header-only abort still uses H3_NO_ERROR. No production catch_unwind.
- Deterministic regression coverage complements the existing real-QUIC test `abort_or_drop_during_pending_chunk_read_does_not_panic`. A same-named unit test in `buffered_read_regression` uses a default-generic H3Response with a RecvStream double, exercising the actual production chunk/abort/drop methods and real h3 frame parsing. It supplies HEADERS plus DATA in one transport chunk, then Pending. It asserts chunk returns X while the half remains parked, then aborts/drops without another chunk poll and checks in-use release plus no explicit stop. Header-only abort checks that exactly one stop occurs. The real-QUIC integration test and panic-hook assertions remain, with its misleading returned-read comment corrected.

## Deterministic before/after proof

Command: `cargo test -p usagi --lib buffered_read_regression -- --nocapture`.

- Before sticky fix (test double and generic response already added, original clearing behavior retained): exit **101**, 0 passed / 1 failed. Panic: `stop_sending with parked receive half`. Log `regression-before.log`.
- After sticky fix: exit **0**, 1 passed / 0 failed. Log `regression-after.log`.

## Gate and repetition results

All required gates completed once, in order, with no failure/retry:

| Command | Exit | Result |
| --- | --- | --- |
| cargo fmt --check | 0 | clean |
| cargo clippy --workspace --all-targets | 0 | warnings retained in log; no unrelated lint cleanup |
| cargo build --workspace | 0 | native Windows debug binaries |
| cargo test --workspace | 0 | 313 passed, 0 failed, 4 ignored; 25 summaries; zero fixture skips |

The workspace test includes all usagi tests, including the new deterministic regression and the real-QUIC H3 suite. The four ignores are campaign_actor, a12_probe_not_pass_case, s1_crash_actor, s3_crash_actor; the process actors are driven by their parent tests, while the historical A12 probe is explicitly not a PASS case.

Dedicated repetitions, all run consecutively with no failed invocation or rerun:

| Test filter / binary | Invocations | Exits | Scenario records / tests |
| --- | --- | --- | --- |
| transport_s3 s3_a3_a4_a5_a6_reject_invalid_representation | 5 passed / 0 failed | 0, 0, 0, 0, 0 | 144 each; 720 total |
| transport_s2 r1_s2_mixed_representation_negatives_both_paths | 3 passed / 0 failed | 0, 0, 0 | 36 each; 108 total |
| h3_instrumentation (entire binary) | 1 passed / 0 failed | 0 | 12 passed / 0 failed / 0 ignored |

Exact repetition commands are in repetitions.json; all use cargo test -p usagi --test BINARY FILTER -- --nocapture. No IPv6 skips in any invocation. No remaining flake observed on this machine. The deliberate pre-fix regression failure above is not counted as a fixed-tree flake. Full workspace gates ran on production source 2dad7e8; the subsequent integration-test change only corrects a comment pointing to the companion unit test. Final docs and that comment are included in READY head.

## Environment, evidence and limits

Native Windows, pinned Rust 1.99.1, x86_64-pc-windows-msvc. Build cache reused at `C:/projects/UDM-s3/target` through CARGO_TARGET_DIR; Cargo built the source in UDM-cifix (paths in logs). No source or branch changes in UDM-s3 or shen/u2-implementation. No dependency changes.

Local ignored evidence: `udm-artifacts/ci-fixes/`. Gate logs and exit files; before/after regression logs; per-run repetition logs and `repetitions.json`; toolchain; native debug binaries with hashes; isolated CLI harness/checksum/server trace; headless screenshots. These artifacts are local, not included in the source push.

CLI end-to-end: exit **0**, 262281 bytes, SHA-256 `fb3d5a35c00c26e01976ea5a7b9bcab564b72c90ff2a36eda06a05f391152be1`. Isolated data/download directories and loopback H1 server; built CLI --hash verification and separate Get-FileHash agree. Helper server stopped. This is a CLI regression, not an H3 or WAN claim.

Linux CI reproduction, Linux Xvfb and GNU Windows cross-build: **NOT RUN** on this Windows session. Native Windows workspace build is the build gate. No claim that Windows repetitions reproduce Linux ephemeral-port pressure; retry code plus deterministic buffered-read proof address the reported root causes. No merge, release, public push, installed-app replacement, registry or Windows configuration change. Garen coordinates independent review; merge remains the owner's decision.

Headless visual check: cargo test -p udm-gui s2_mixed_family_detail_headless_render -- --nocapture exited 0 (1 passed). Generated 12 software-rendered screenshots (EN/VI, dark/light, 800/1040/1600 widths); actually inspected mixed-en-0-800.png and mixed-vi-1-800.png. Both family/protocol lines are visible and readable at minimum width. GUI source unchanged. Final cargo fmt --check and git diff --check are clean.

Gateway accepted milestone receipts: CLAIMED 20261111T114106-856712; FIX1 DONE 20261111T114220-980704; FIX2 DONE 20261111T114404-dc1ac8; GATES 20261111T115646-257203. READY follows the final commit and private-branch synchronization.
