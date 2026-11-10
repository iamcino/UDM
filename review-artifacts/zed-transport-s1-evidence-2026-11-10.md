# Zed transport S1 implementation evidence — 2026-11-10

Private review artifact. Branch `zed/transport-s1`, base `08b260719957f689d45fb6e48c836242fc2cf753`, claim `77ce640`. Zed is the sole source writer on garen-pc. Owner authorization is Cino through Garen, 2026-11-10. No merge or push.

## Contract and implementation

The confirmed design was absent from the base worktree; read the exact confirmed artifact using `git show 6ce198c:review-artifacts/zed-transport-design-2026-11-10.md` (confirmed blob `5edfc4f`, Viktor confirmation recorded at `3b41e2b`). This is the S1 Http12 staging subset of option (a), not S2 approval.

- `dual_stack_paths` is an additive settings opt-in, default false. CLI opt-in: `udm-cli settings dual_stack_paths=true use_system_proxy=false http3_enabled=false`. Explicit NoHttp3 tasks can also use S1 with H3 enabled globally. H3-eligible tasks retain existing behavior pending S2; Http3Only never receives a family Http12 route.
- Two independently built reqwest clients/connectors, one per family, held for a task attempt. The DNS resolver filters every hostname resolution; the unspecified family bind is an additional constraint, not evidence. Every admitted response, including each manually followed redirect and reused pool responses, requires actual `Response::remote_addr` of the requested family. Missing/wrong peers fail closed; mapped IPv6 is rejected. Host/SNI and TLS verification remain logical.
- Proxy-enabled settings are conservatively ineligible even if that particular origin might bypass a system proxy. Family-client construction rejects them, and production never switches proxy settings off. The negative proxy actor uses child-process-only proxy environment variables; it must make both CONNECT requests through the local rejecting proxy and make zero origin requests.
- Conditional one-byte probes on both families validate identity, range, coding, scope, strong validator and total before scheduler grants. Probe body bytes are separate evidence, never task coverage. Opens are serialized through headers per independently built family client, including cold ALPN negotiation. This bounds application opens, not sockets.
- One worker per admitted family, at most two paths, disjoint planner intervals, one task queue slot. Healthy workers take queued whole intervals only at range boundaries. There is no speculative split or duplicate-body race.
- Network failure joins the old worker, including final coverage updates and submitted file operations, then reads redb under the persistence mutex. Only the last committed checkpoint prefix/finished bit is reusable. Uncommitted flushed tails are overwritten. Epoch advances after join; worker writes and both coverage writers check it. A range has at most one cross-family fallback within an attempt; the existing bounded task retry budget remains.
- Allocation epoch is an additive default-zero segment field committed with coverage and bound. Zero is omitted in serialization to preserve old checkpoint fingerprints. Recovery rebuilds runtime leases from committed segment epochs. No schema-number bump or reinterpretation of an existing transport enum.
- `transport_summary` is an additive default-Unknown task-record/snapshot field: Unknown / Single(protocol) / Mixed(protocol set). Repeated observations are idempotent. Mixed sets the legacy scalar transport to None, never the last response. Existing scalar readers remain able to decode records; compatibility tests cover absent summary, mixed round-trip and old scalar decoding. GUI mixed labels belong to S2; legacy display can show unknown for Mixed.
- Storage failures cannot be classified as route death. Periodic checkpoint failures cancel/drain both S1 writers and publish failure; sync/store failure leaves the previous committed receipt authoritative. Cancellation/representation restart retains the existing generation/finalize ordering.
- I5 connection-total reporting is unchanged and remains Unavailable. No H3 source behavior, Alt-Svc routing identity or H3 cache fixes are included. No task speed limiter exists in the confirmed baseline: S1 does not introduce one. One aggregate task limit including probes/paths remains the constraint for any future limiter. Queue-slot and two-request tests verify current application bounds; no limiter or speed PASS is claimed.

## Proof A inventory

Final candidate runs and gate results are recorded below when complete. Initial successful runs are retained in ignored `udm-artifacts/transport-s1/`; they are not substitutes for final candidate validation.

| Case | S1 executable coverage | Outside S1 |
|---|---|---|
| A1 | Three Http12 dual-family repetitions; overlapping active requests; four disjoint intervals cover exact uneven payload; full-byte equality; no I5 total | Mixed H3-v4/Http12-v6: NOT RUN, S2 |
| A2 | Three repetitions x both failure directions x three route barriers; replacement family and exact committed-prefix offset asserted | H3 mixture: NOT RUN, S2 |
| A3 | Changed, weak and missing validator on later range response; bounded restart and exact bytes or safe failure; both family directions x three | H3 identity/migration: NOT RUN, S2 |
| A4 | Wrong total/interval, short/excess body, conditional range 200 and 416; failure or correctly revalidated recovery; both directions x three | H3 route identity: NOT RUN, S2 |
| A5 | Coding/Vary faults on later responses; absent/weak validator and disallowed Vary at binding prevent family admission; unsupported bound method unit negative | Mixed route: NOT RUN, S2 |
| A6 | NOT RUN | S2 logical/effective H3 redirect cases |
| A7 | NOT RUN | S2 Alt-Svc authenticated alternative/certificate/host cases |
| A8 | NOT RUN | S2 frozen alternative epoch/cache key cases |
| A9 | 18 route-loss barriers; 18 checkpoint barriers; six complete-unflushed drains; six GOAWAY+stream-reset cases; stale epoch worker/coverage negatives; survivor run and original allocation preserved; no representation restart | H3 session loss: NOT RUN, S2 |
| A10 | Six pause/cancel drains; six final sync/store faults; six periodic sync/store faults; 24 abrupt process exits/recoveries at before-sync, synced-uncommitted, committed-unacknowledged and reclaim cuts; exact durable prefixes and final bytes; stale lease/generation tests | H3 mixture: NOT RUN, S2. Real power loss: NOT RUN, separate durability campaign |
| A11 | IPv4-only origin, proxy-enabled ineligibility; actual rejecting proxy; missing/wrong/mapped peer admission predicates; both-family redirected hostname resolution; absent/weak validator | H3-only mixed outcomes: NOT RUN, S2; existing single-path H3 tests retained |
| A12 | NOT RUN; historical option (b), not a pass case | Not the countersigned option (a) |
| A13 | NOT RUN | S2 synthetic H3 URL migration and logical restart budget |

No WAN measurement, Proof B benefit claim, connection census, public release or independent-review acceptance is asserted.

## Validation state

**Verdict: S1 PASS; READY for independent review.** Production commit `7ce297f`; strengthened negative-proof commit / final source candidate `2c620675dac87a24cb0634c3bbab872f7bfc778e`. Final documentation commit contains no source changes. Four implementation chunks and four standard gates complete. This is not a full standing Proof A PASS: the S2/historical exclusions in the table remain explicitly NOT RUN.

| Standard gate on final source | Result | Local evidence |
|---|---|---|
| `cargo fmt --all -- --check` | PASS, exit 0 | `fmt-final.log` |
| `cargo clippy --workspace --all-targets --locked --offline` | PASS, exit 0 | `clippy-final3.log` |
| `cargo test --workspace --locked --offline` | PASS, exit 0; 272 passed, 0 failed, 8 ignored across 22 result summaries | `workspace-final2.log` |
| `cargo build --workspace --locked --offline` on native Windows/MSVC | PASS, exit 0 | `native-build-final.log` |

Pinned compiler: `rustc 1.99.1 (58cf8f9c3 2026-10-13)`. Clippy emits existing warnings and shared-fixture fields unused by the S1 test binary; exit 0 is not a zero-warning claim. Eight ignored workspace entries are six named S2/historical Proof A entries plus two isolated actor entry points; the S1 actor actually runs through its parent in 24 abrupt-exit attempts. No ignored scenario is labeled PASS.

Final captured `cargo test -p usagi --test transport_s1 --locked --offline -- --nocapture` also exits 0: **14 parent tests passed**, one isolated actor ignored at top level. `proof-final2.log` records the final source hashes, test-binary SHA-256, TLS fixture manifests, actual peer/protocol observations, allocation/commit traces, crash checkpoint rows and recovered rows. `proof-counts.json` counts 177 scenario outcomes: A1 3; route reclaim 18; bad responses 66; checkpoint boundaries 18; complete-unflushed 6; GOAWAY/reset 6; pause/cancel 6; final storage faults 6; periodic storage faults 6; process exits 24; ineligibility 6; actual proxy 3; unbound admission 9. Queue-slot and private worker/coverage/compatibility unit assertions are additional. The negative matrix asserts zero original coverage for rejected headers and no original-range completion for malformed bodies; a final correct hash alone cannot satisfy it.

Native CLI E2E: `udm-cli` settings opt-in followed by a four-range HTTP/1.1 download from local dual-stack listeners. Server trace proves one-byte conditional probes on both families, then two disjoint ranges per family with If-Range. CLI exits 0 with its expected SHA-256 check and the independent file hash matches `fb3d5a35c00c26e01976ea5a7b9bcab564b72c90ff2a36eda06a05f391152be1`, 262281 bytes. This complements the TLS/H2 engine suite; it is not a WAN or speed measurement.

Refreshed local deliverables: `C:/projects/UDM-s1/udm-artifacts/transport-s1/`. `binaries/` contains native debug `udm.exe`, `udm-cli.exe`, `udm-host.exe`, all verified PE x86-64; the desktop binary contains the product brand marker. `binaries.json`, `gates.json` and `evidence-hashes.json` record hashes/results. These outputs are deliberately ignored, machine-local artifacts, not committed or presumed available to a cloud reviewer. Reproduce using the commands above.

| Binary | SHA-256 |
|---|---|
| `udm.exe` | `c82b271bac6594fa5198c1b330f6ff030ea64f65ccda0c48441991ebaa59c5cc` |
| `udm-cli.exe` | `74fe910e25b70797ed172c7ddcc8e3f15bd9d9f314bf7922e1c2ab331c6223e5` |
| `udm-host.exe` | `930bd054d3e3a26f4657f9d0bba4dd32b950e923ae89b60e5f17b46be0c82a98` |

No GUI code/layout changed. GUI visual/Xvfb QA and Linux Windows cross-build are NOT RUN; the requested native Windows workspace build is PASS. No installed application was replaced. No speed limiter exists, so the limiter gate is the confirmed absent-limiter disposition, not an exercised throughput limit. Two requests/one queue slot are tested separately. I5 stays Unavailable. Independent review, S2, WAN/Proof B, releases, merges and pushes remain outside this READY.

Integration correction: the first workspace run found a real ENOSPC regression in the new outer drain, which retried a failed buffered flush and stored 34 bytes. Fixed by discarding volatile BufWriter bytes and awaiting only submitted underlying Tokio File operations. The unchanged `chain_enospc_keeps_prior_coverage` passes after the fix; both final workspace runs and the final proof run pass. The earlier failing log is retained, not counted as a PASS.

Initial harness failures were retained rather than relabeled: A1 initially sampled client response admission before it caught up with server headers; checkpoint driver initially raced asynchronous settings rebuilding its test root and stopped below the sanitized 16KiB buffer threshold; the first fault driver incorrectly demanded failure even after valid same-representation fallback. Corrected rendezvous/assertions are based on actual client/DB evidence. The first crash actor was terminated after its failed rendezvous left it waiting; no such attempt is counted as a pass.
