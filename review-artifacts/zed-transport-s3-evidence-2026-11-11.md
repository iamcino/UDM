# Zed transport S3 evidence - 2026-11-11

Private candidate handoff. Branch `zed/transport-s3`, clean base `d9a0963`, claim `be39924`, implementation `8cbfe83`, proof `32d281d`, strengthened receipts/manifests `dfefafb` (final gated source). Owner conditional start and exact envelope supplied in the active dispatch; Viktor fidelity confirmation gateway `20261110T194448-961009`. Governing design is `git show 6ce198c:review-artifacts/zed-transport-design-2026-11-10.md`, confirmed at `3b41e2b`. No merge/release/installed-app replacement is authorized here.

## Implemented boundary and budget

Explicit hidden `NetStack::install_h2_experiment(Family)` is a local-proof adapter. No setting, CLI flag or application path enables it. Product defaults and S1/S2 routing remain unchanged. It independently BUILDS two reqwest H2-only pools on one immutable family. Metadata HEAD/range probing uses pool one, and payload allocation reuses the same two clients; cloning an already independently built pool for ownership does not create session multiplicity. Both route slots have the same family and aggregate to ONE PathSnapshot. Strict H2 response-version admission accompanies the family resolver, actual peer check, TLS verification and H2-only ALPN offering. H1 observations are separate controls.

Budget is separate from path cap: ONE experimental family path, TWO range slots, ONE active range per pool, serialized request entry through headers per pool, sequential conditional admission probes, and ONE experimental payload transfer per engine at a time. Existing queue/per-origin task limits still apply. Task metadata probes can run while another task holds the experiment transfer lease; the lease limits experimental payload transfers, not a process-wide socket/request census. No new cross-engine/global N1 policy or product multi-session default is introduced. Two sessions are not two paths. The product cap stays at most two paths / one per family; no third slot or family is allocated.

The adapter freezes its family/client configuration at explicit installation in an isolated engine, after installing test trust. Proxy/H3-enabled settings and H3-only task policy fail closed; later proxy/H3 enabling also rejects experimental work. A second installation, including a family change, is rejected. Test trust never touches the OS store. I5 stays `EngineConnections::Unavailable`.

The existing scheduler owns disjoint planner intervals. The failed worker joins before allocation epoch advances; reclaim takes only the committed durability checkpoint under the existing persistence lock. Healthy sibling run generation remains unchanged. No new reclaim state machine, logical/effective URL normalization, H3 routing or persisted schema was added. Storage errors on admitted experimental transfers retain the S1 fail-closed behavior even with retries configured; the strengthened storage test sets max_retries=2 and requires Failed without another run generation or route repair.

## Structural session proof and scenario ledger

Final evidence capture and gate results are recorded below after validation. The S3 suite repeats every matrix cell three times on independently fixed IPv4 and IPv6 runs. Each run uses one logical TLS hostname, exact 262281-byte seeded payload, strong ETag, four disjoint planner intervals `[0,65569]`, `[65570,131139]`, `[131140,196709]`, `[196710,262280]`, identity coding and fixture CA. The manifest separately labels fixture control ranges and these engine planner ranges. The structural test requires exactly TWO server accepts on the selected family and ZERO on the other family, H2 ALPN on both, distinct accept IDs and peer ports, two disjoint held bodies at all three barriers, active_requests=2 and exactly ONE path with active_ranges=2. Metadata reuses pool one. This proves controlled-origin H2 session overlap, never a production engine connection census or a speed benefit.

| Proof A / control | Executed S3 attribution | Scenario outcomes |
|---|---|---:|
| A1 / section 3 structural proof | Two genuine H2 sessions on one fixed family/path; exact final bytes/SHA-256, disjoint interval union and stored finished coverage; logical bound retained | 6 |
| A2/A9 | Same-family session-to-sibling reclaim in both session-loss directions at headers, 1024 bytes and complete-body-before-END_STREAM barriers; joined-before-reclaim; epoch 1 and committed-prefix offset; generation unchanged | 36 |
| A3 | Per-victim changed/weak/missing validator, no rejected-header coverage, bounded representation restart | 36 |
| A4 | Per-victim changed total, wrong interval, short/excess body, 200 and 416; no false completion | 72 |
| A5 | Per-victim coding and disallowed Vary; no rejected-header coverage | 24 |
| A6 | Per-victim real relative redirect changes logical path, exact logical identity check retained | 12 |
| A7/A8 | NOT RUN in the S3 adapter: H3 excluded; existing S2 matrix rerun separately by workspace gate | - |
| A9 checkpoint cuts | After-write/before-sync, synced/uncommitted, committed/unacknowledged; both victim sessions, checkpoint evidence equals reclaim prefix, no task-wide generation restart | 36 |
| A9 complete/unflushed | Lose session after validated EOF but before local flush; no redundant reclaim of that completed body | 12 |
| A9 GOAWAY/reset | Target exactly one session once; sibling connection carries its range, reclaimed range and queued work without being replaced | 12 |
| A10 pause/cancel | Both bodies held, drain to zero; paused task resumes to exact hash | 12 |
| A10 storage | Sync/redb faults with retries enabled fail closed; no route repair or new run | 12 |
| A10 process exit | 24 actual exit-code-86 actors at four cuts, both fixed families, three repetitions; inspect redb after death and before engine startup; every recovered interval, prefix and completion bit matches the committed receipt; resumed exact hash | 24 |
| A11 | Proxy exclusion / immutable family, missing or weak validator / Vary bound, wrong offered family | 20 |
| A12 | NOT RUN: historical option (b), not a pass case under adopted option (a) | - |
| A13 | NOT RUN in S3 adapter: synthetic H3 identity migration belongs to S2; existing S2 regression matrix rerun by workspace gate | - |
| Separate H1 control | Ordinary client negotiates H1; strict experimental client fails incompatible TLS and grants no range; never counted as an H2 session | 1 |
| Budget | Second experimental task can prepare metadata but has zero payload workers/allocations while first holds the two-slot lease; both finish after release | 1 |

Total: 316 counted scenario outcomes in 11 parent tests; one ignored child actor is invoked 24 times by its parent, not an unexecuted proof. Existing workspace stale-allocation test `engine::representation_tests::s1_stale_allocation_refuses_file_and_both_coverage_writes` checks rejection of old-epoch file and both coverage updates in the shared worker code. Shared S1/S2 tests supply their original scope; S3 does not relabel their family or mixed-route proofs as new S3 outcomes.

NOT RUN / scope limits: the entire standing Proof A matrix is not newly claimed PASS by S3. Additional A6 scheme/host/explicit-port/query variants, opaque resolver tunnels, actual power-loss/VM-kill, OS disk faults and exhaustive concurrent-task/setting-edit campaigns were not newly run in the adapter; these remain existing shared-contract evidence or follow-up verification, not fabricated results. S4 multi-QUIC and S5 full mux are later slices. All WAN/benefit campaigns, comparative throughput and owner-line measurements are NOT RUN. No IPv6 disable or OS/network modification occurred. Equal-concurrency benefit discipline remains binding for any later comparative campaign; this report has no comparative performance numbers.

## Validation and local artifacts

Final gated source: `dfefafb` on Rust/cargo 1.99.1, `x86_64-pc-windows-msvc`. All final commands used `CARGO_INCREMENTAL=0`; dependency commands used `--locked --offline`.

| Gate | Command | Exit / evidence |
|---|---|---|
| Format | `cargo fmt --all -- --check` | 0 |
| Clippy | `cargo clippy --workspace --all-targets --locked --offline` | 0; baseline warnings remain, no new warning in transport_s3.rs |
| Workspace tests | `cargo test --workspace --locked --offline` | 0; 312 passed, 0 failed, 4 attributed ignores across 25 summaries |
| Native Windows build | `cargo build --workspace --locked --offline` | 0; native x64 Windows MSVC |
| Captured S3 proof | `cargo test -p usagi --test transport_s3 --locked --offline -- --nocapture` | 0; 11 parents, 316 scenario PASS records, six accept-ID pairs, 24 actual exit-86/recovery runs |
| CLI checksum regression | Isolated native udm-cli, loopback H1, dual-family settings, expected SHA-256 | 0; 262281 bytes, SHA-256 `fb3d5a35c00c26e01976ea5a7b9bcab564b72c90ff2a36eda06a05f391152be1`; server confirms conditional probes and disjoint payload ranges on v4/v6 |
| Headless visual regression | Existing Slint software-render test in workspace run | PASS; 12 EN/VI dark/light PNGs at 800/1040/1600 widths; four representative images actually inspected, transport details visible |
| Deliverables | Debug udm.exe / udm-cli.exe / udm-host.exe | Refreshed; MZ/PE signature and x64 machine verified, SHA-256/size inventory saved |

Four ignores: pre-existing finalize campaign actor (NOT RUN outside its isolated campaign), historical A12 option-(b) probe (NOT RUN), S1 crash child (invoked by its existing parent), S3 crash child (invoked 24 times by its parent). Workspace output confirms the shared stale-allocation/coverage-write rejection test passes. The native Windows build is the Windows-host verification; Linux Xvfb and GNU cross-build are NOT RUN on this Windows host. Native interactive GUI and release packaging/signing are NOT RUN; no GUI source changed.

Local ignored evidence root: `udm-artifacts/transport-s3/`. It contains `gated-source.txt`, `toolchain.log`, four final gate logs/exit files, `workspace-counts.json`, `proof-run-manifest.json` (written before the final capture), `proof-final.log`/`.exit`, `proof-counts.json`, per-case fixture manifests and event/commit traces in the proof log, `cli-*` logs/checksum/server trace, `renders/` (12 PNGs), `binaries/` and `binaries.json`. The CLI helper server was stopped after the checksum check. Logs and binaries are local artifacts, not committed or claimed uploaded.

Gateway boundary receipts: claim `20261110T195325-0ae66e`, unit 1 `20261110T195435-04d410`, unit 2 `20261110T195633-93f0ea`, unit 3 `20261110T200253-0c406e`, unit 4 `20261110T202257-27bfea`. Unit 5 and READY identify the final docs head after this record is committed.

Earlier captures `proof-initial.log` through `proof-tenth.log` and the pre-refinement workspace gates are retained as failed/intermediate evidence, never counted as final-candidate gates. Harness corrections included actual planner offsets rather than fixture sample offsets, full-range lengths rather than 65536 assumptions, awaiting server connection-close acknowledgment before barrier release, and reading authoritative redb after actual process death. At a reclaim cut the periodic saver can commit after diagnostic cut.json is captured but before exit; diagnostic JSON is not the recovery authority. A failed iterator cleanup compile and an accidentally removed local binding were corrected before final validation. Expected stream resets during negative/cancel tests are handled by the fixture rather than panicking a detached server task.

## Handoff

READY for Darius independent review, which remains PENDING and is routed by Garen. Recommended review: audit the explicit-only adapter and independent builds; rerun the four gates and transport_s3 capture; inspect both fixed-family accept-ID pairs, per-range post-death receipts, storage-failure retry refusal, and budget control. Merge waits Cino. No release, push, tag, public cleanup or installed-app replacement by Zed.
