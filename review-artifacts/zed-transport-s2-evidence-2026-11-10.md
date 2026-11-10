# Zed transport S2 evidence — 2026-11-10

Status: **READY for Darius independent review**. Private reviewer handoff; no standing Proof B or release claim.

## Authority and revisions

Sole writer Zed on garen-pc, worktree C:/projects/UDM-s2, branch zed/transport-s2. Owner Cino approved S2 via Garen. Base 60775eccd3f9b7e1d19d3d4e2f83a8f38041ea10; S1 merged after Darius PASS. Claim 6118d65. Confirmed design read verbatim with git show 6ce198c:review-artifacts/zed-transport-design-2026-11-10.md (the artifact is absent from this base); Viktor confirmation 3b41e2b. Source delivery 22cdb45. No merge, push, release, OS trust/proxy/network configuration change or installed-app replacement.

Commits: 6d512f2 engine/routes/proof; b39517e CLI/GUI; 0d9ca6a TLS-safe transport-failure fixture/headless rendering; 9bcfa96 unavailable-pool handling/compact VI states; 8ac95f5 H3-success then same-family fallback proof; 22cdb45 ordered migration, preserved original identity and final compatibility proof.

## Implemented contract

- The existing opt-in dual_stack_paths and S1 direct-origin eligibility remain. At most two paths, one per family, one in-flight range per path, one queue slot. No S3/S4 connection multiplication or S5 mux. No task limiter exists or is introduced. I5 EngineConnections remains Unavailable.
- Each task attempt builds two independent Http12 family clients. The v4 route freezes an eligible H3 pool plus Alt-Svc entry when available; the v6 route dispatches directly to Http12. A successful H3 probe/open never consumes the v6 allocation. H3 address admission is IPv4-only. An absent pool retains both Auto Http12 routes. Never-H3 omits H3; H3-only remains single-path and cannot fall back, including when globally disabled.
- H3Pool::request_at authenticates/dials the separate same-host alternate port while build_request receives the original logical spec. URI, authority and relative redirect join base stay logical on every hop. A redirect changing origin fails as RemoteChanged; a same-origin path redirect is checked against the exact bound by the worker. Alternate-host advertisements and cached foreign-host entries are rejected. No port stripping or arbitrary URL normalization.
- Alt-Svc entries are keyed by logical host and logical port; the advertised port is stored in the entry. An advertisement learned on the alternate port updates that logical-origin key. Active task routes retain their frozen entry despite cache updates. Ordinary transport failure may fall back to that family's Http12 client, with the normal strict pre-write representation checks; TLS crypto-alert failures remain TLS failures, including handshake waiters, and cannot trigger fallback.
- Both record.final_url and RepresentationBound.final_url store logical identity. The committed checkpoint fingerprint uses that same logical URL. The exact validator, coding, scope, status, interval and total checks remain; no matching ETag alone authorizes a different URL.
- Additive schema-2 logical_url_identity defaults false when absent; new records set true. For legacy rows, exact equality of both stored identities with the original URL permits keeping a proven checkpoint. Any divergence is ambiguous because the old scalar could have lost prior H3 history: discard as unbound using reset_progress(..., false), without guessing a port mapping or spending representation_restarts. Commit empty coverage before rewriting identity; fence metadata under record/segment locks. Preserve requested range count. A fresh logical bound is established before writes. Existing prepared-finalization recovery remains authoritative.
- No transport enum/schema-number change. The S1 additive Unknown / Single / Mixed protocol-set summary remains; Mixed always maps the legacy scalar to None, including probe/rebind commits. Existing record/old-reader decoding is covered by compatibility tests. Family snapshots are memory-only: generation, family, allocation epoch, active range count, observed protocol history, logical URL and actual endpoint. Active ranges include local tail flush, and are never sockets or sessions. History survives retirement but is cleared for the next run.
- CLI live/list output says Mixed. GUI localizes Mixed/Hỗn hợp and shows a line per family's protocol history and activity while snapshots exist; path health/rates/history are not persisted. Completed records loaded later retain the task transport summary, not fabricated live family history.

## Executable R1 and S2 acceptance

Final transport_s2 driver: **10 parents PASS; 102 scenario PASS outcomes**, captured on source 22cdb45 in proof-final.log (exit 0). Each deterministic matrix cell repeats three times. Seed 17, payload 262281 bytes, SHA-256 fb3d5a35c00c26e01976ea5a7b9bcab564b72c90ff2a36eda06a05f391152be1. Fixtures use genuine local IPv4/IPv6, TLS/H2 and QUIC/H3, in-memory CA trust only. Server barrier/event traces, actual response peers, disjoint interval union and complete bytes/hash are asserted. No WAN timing/speed claim.

| Driver / attribution | Scenarios | Assertions |
|---|---:|---|
| A1 + A7 + A8 mixed positive | 3 | Simultaneous H3/v4 and H2/v6 payloads and two active ranges; four disjoint ranges cover [0,total); both logical URL fields; H3 request authority is the logical TCP origin; Mixed scalar None; new alternate-port advertisement learned while both paths are active keys the logical origin and never migrates frozen workers; exact final hash. Completes A1 with the S1 Http12 pair. |
| R1 Never-H3 / H3-only / transport fallback | 9 | Both Http12 families with Never-H3; H3-only has no v6 payload assignment; unreachable QUIC falls back only to v4 Http12 and v6 remains present. |
| A6 relative redirect | 3 | Relative Location resolves against logical origin, every H3 hop still reaches frozen alternate endpoint, final stored logical URL/representation and complete bytes agree. |
| A6/A7 alternate authority, certificate, foreign host | 9 | Absolute Location to alternate-port authority is a real logical mismatch, spends one restart then fails; untrusted alternate certificate fails without Http12 payload and spends no representation restart; foreign-host advertisement is ignored without reducing it to an origin-host port. |
| A13 synthetic URL migration | 24 | Mixed and Never-H3 configurations, with no later mismatch or repeated URL/ETag/length mismatch. Old 4096-byte coverage/checkpoint discarded, first range starts at zero, both fresh URL fields logical, restart count remains zero immediately after migration. Real mismatch spends one; second fails with no completed destination. Success cases have exact full payload/hash. |
| R1 mixed negative headers, both paths | 36 | Changed/missing ETag, wrong total, conditional-range 200, coding, logical-path redirect. First rejected attempt publishes zero coverage. Real mismatches drain/restart within one budget; safe full-file restart or unaffected-v4 completion is allowed only with exact bytes/hash. Otherwise fail with no final destination. |
| A7 committed checkpoint | 3 | Both paths held after 16 KiB, successful sync and redb commit held before acknowledgment. Both URL fields and recomputed committed checkpoint fingerprint are logical. Release completes exact bytes. |
| R1 H3-only dead endpoint / disabled | 6 | No Http12 or v6 payload escape and no fabricated family snapshots. |
| R1 H3 success then same-family fallback | 3 | Hold v6 and H3 AfterBodyBeforeFlush, close QUIC, then require actual v4 Http12 payload; exactly two family histories; v4 retains H3/H2; zero representation restarts; exact final bytes. |
| Legacy exact-original compatibility | 6 | Mixed-eligible and Never-H3; a valid 4096-byte checkpoint whose two identities exactly equal original URL survives upgrade. One stored range resumes at byte 4096, logical provenance upgrades, exact final hash and zero representation restarts. |

Additional unit controls: logical-origin Alt-Svc key with explicit port and same-host/foreign-host advertisements; TLS waiter classification; absent-provenance serialization and ambiguous hidden-H3 detection; absent-H3-pool family selection. Existing S1 summary/old-reader compatibility and epoch/generation/durability tests remain.

## Standard and native gates

On source **22cdb4523f1e4452755792a7479d5948e78b1905**, pinned **Rust 1.99.1**, host **x86_64-pc-windows-msvc**; source tree clean during final gates:

| Gate | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS, exit 0 (`fmt-closure.log`) |
| `cargo clippy --workspace --all-targets --locked --offline` | PASS, exit 0; warnings retained in raw log (`clippy-closure.log`) |
| `cargo test --workspace --locked --offline` | PASS, exit 0; **286 passed / 0 failed / 3 ignored**, 23 result summaries (`workspace-closure.log`) |
| `cargo build --workspace --locked --offline` | PASS, exit 0; native Windows workspace (`native-build-closure.log`) |
| `cargo test -p usagi --test transport_s2 --locked --offline -- --nocapture` | PASS, exit 0; **10 parents / 102 scenario PASS records**, final clean source HEAD captured (`proof-final.log`) |
| `cargo test -p udm-gui s2_mixed_family_detail_headless_render --locked --offline -- --nocapture` | PASS, exit 0; 12 headless renders (`render-ready.log`) |
| Native `udm-cli.exe` dual-family checksum | PASS, exit 0; exact 262281 bytes and independent SHA-256 (`cli-e2e.log`, `cli-checksum.json`, server trace) |

The three declared ignores are the existing isolated finalize campaign actor, the S1 crash actor (exercised through its passing parent driver), and historical A12 option-b probe. The S1 suite contributes 14 passing parents and reruns its durability/crash/reclaim checks; S2 contributes 10 parents. The new absent-pool selector passes independently and in the full core suite. No ignored S2 acceptance case remains.

CLI settings: `dual_stack_paths=true use_system_proxy=false http3_enabled=false min_segment_bytes=65536 segments_per_task=4`; `get http://localhost:<fixture-port>/proof.bin --dir <isolated-output> --out proof-cli.bin --hash sha256:fb3d5a35c00c26e01976ea5a7b9bcab564b72c90ff2a36eda06a05f391152be1 --quiet`. Server trace proves one-byte If-Range probes on both families, then disjoint ranges 0-65569 / 131140-196709 on v4 and 65570-131139 / 196710-262280 on v6. Both CLI verification and an independent file hash match. This CLI check uses local H1; the actual engine fixture above supplies the TLS/H2/H3 mixed matrix. It does not claim a native CLI H3 mixture or WAN performance. The helper server was stopped after validation.

Local ignored deliverables refreshed in `C:/projects/UDM-s2/udm-artifacts/transport-s2/`: binaries/, binaries.json, gates.json, workspace-counts.json, evidence-hashes.json, raw passing and failing logs, CLI trace/checksum, and renders/. All three binaries are verified PE x86-64 with their expected brand/name markers; the CLI checksum uses the same copied binary hash. These are native debug author artifacts, not a signed release or installed update.

| Binary | SHA-256 |
|---|---|
| `udm.exe` | `12dec16861923a4470bd3108f70653b1519f979bb200fff2274d04a98322a83f` |
| `udm-cli.exe` | `f0c5a0462a543733fb73626f5955e240c23789d90d18840fc09f0106824550ca` |
| `udm-host.exe` | `dde56ab9bf65ec3ff3d394ea2e5605d6be08f9ef262ab10211c014026cef5642` |


## Visual evidence

Windows headless Slint MinimalSoftwareWindow using the real AppWindow and row/detail bindings: 800x640, 1040x720, 1600x900; English/Vietnamese; dark/light. All 12 PNGs actually inspected. Both family/protocol/state lines and compact Mixed label are visible, including minimum width. Palette contrast is asserted, and retired/fallback label history is checked. Model snapshots are controlled render data, not a claim of live native interaction or connection counts. No .slint change, so no generated-source regeneration needed. Local renders and logs in ignored udm-artifacts/transport-s2/renders.

Linux Xvfb/cross-build and native interactive GUI QA: NOT RUN on this Windows seat. Windows headless software rendering and native Windows workspace build are the applicable author checks; Darius independent review remains pending.

## Proof ledger and limits

A1: S1 Http12 and S2 mixed covered. A6/A7/A8/A13: named S2 cases covered by the executable matrix. A2-A5/A9-A11: S1 Http12 suite rerun in the workspace gate; do not label their entire mixed-transport variants PASS. The named S2 negative header/policy/same-family fallback controls cover only their stated assertions. Exhaustive H3 cross-family reclaim/crash/storage/session-loss/mapped-peer/proxy matrices beyond these controls: NOT RUN, S2 mixed extensions, not claimed by this bounded acceptance report. Real power loss: NOT RUN, separate durability campaign. A12 remains one explicitly ignored historical option-b probe, not a pass case. Full standing Proof A beyond these slice-attributed cases and Proof B/WAN benefit/Cloudflare campaigns remain NOT RUN; no performance gate is claimed. S3/S4/S5 not started; I5 stays Unavailable.

The shared fixture's manifest source_base=08b2607 is inherited S1 fixture lineage, not this S2 branch base. Use this artifact's 60775ec base plus each manifest's source_head, source-file hashes and binary hash for S2 provenance. Raw evidence is ignored/local; it is not presumed available to a remote reviewer. Reproduce with the committed fixture/tests and commands above.

## Retained failed attempts

No failed attempt is counted as PASS. Initial A13 rendezvous exposed reset reducing the planned layout to one range; migration preserves requested count. Header-negative assertions were corrected to allow only correctly revalidated restart completion, with a zero-coverage assertion for the rejected attempt. A direct learning probe gained its required If-Range. The first render harness did not apply-native-theme and produced identical palettes; corrected harness asserts contrast. The old h3_failure_then_h1 fixture used untrusted certificate failure as its fallback trigger, contrary to the newly required safety contract; it now injects silent UDP transport loss and retains fallback/I5 assertions. The new unavailable-pool unit initially used proxy-enabled defaults and correctly failed eligibility; fixture corrected. One overlapping workspace rebuild caused Windows LNK1104 against a running test executable; remaining gates were serialized. Initial and diagnostic logs are retained under udm-artifacts/transport-s2.

## Handoff

All approved S2 acceptance work and author gates are complete. READY is limited to this bounded S2 package; Darius independent gates remain pending. Source ownership may be handed back to Garen for review dispatch. No merge or push was performed. Final documentation commit contains this report, dev-log/notes update and cleanup-manifest registration; gateway READY names its exact HEAD.

To regenerate the render evidence on Windows, set `UDM_S2_RENDER_DIR` to an isolated output directory before the filtered GUI test above. The render test uses controlled model snapshots and does not open a native interactive window or modify registry/startup settings.
