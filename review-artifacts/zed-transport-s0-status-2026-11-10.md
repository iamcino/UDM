# Transport S0 status - 2026-11-10

Status: BLOCKED / NOT READY. The fixture and open-observation groundwork are
implemented; the full Proof A scenario drivers requested in the package are
not implemented. No full Proof A case is reported PASS.

Base: `1c04ec6`. Branch: `zed/transport-s0`. Worktree: `C:/projects/UDM-s0`.
Claim: `0ba13c5`. Formatting-only baseline normalization: `1bd4920`.
Implementation candidate: `ec7a5a8103a70fca1f2f2250d9dc61177e9f7795`.
Design: `6ce198c`, confirmed at `3b41e2b`; owner authorization is S0 only.

## Implemented evidence

- In-memory test CA, logical localhost identity, explicit A/AAAA test DNS
  answers to 127.0.0.1 and ::1 on the same logical TLS port. H2 negotiated on
  both; an independently authenticated H3 IPv4 endpoint uses a different port.
  No disabled TLS checks or OS trust/DNS/proxy changes.
- Fixed seed 17, 262281 bytes, SHA-256
  `fb3d5a35c00c26e01976ea5a7b9bcab564b72c90ff2a36eda06a05f391152be1`,
  strong ETag, identity coding, four disjoint intervals including a 65673-byte
  last interval. Preflight validates actual peers, protocol, headers and bytes.
- Request/connection identifiers, logical URI, family/ALPN, Range/If-Range,
  staged byte counts, manifest with binary/certificate/source-input hashes.
  Explicit header, 1024-byte and complete-body barriers establish overlapping
  fixture activity on distinct intervals. Kill controls close only the selected
  fixture listener and its accepted connections; the other family still serves
  the expected bytes. Both directions, all three stages, three repetitions.
- Actual engine barriers: before write, after flushed progress/before backing
  sync, after successful checkpoint preparation/before redb, and after redb
  commit/before returning the save acknowledgment. Payload must be nonzero;
  these do not count initial metadata saves. Stored checkpoint rows are read
  while held. All four barriers run three times through a real single-path
  engine download, followed by exact final-byte verification. Release waits
  have a 30-second deadline; cancellation/generation are checked before writing.
- Each real segment open enters bounded task-owned request evidence in front
  of NetStack selection. It records generation, segment/range, preference,
  peer-observed family, protocol, open-to-headers duration and terminal open
  outcome/category. A dropped open records cancellation. Completed evidence is
  a 64-entry ring with an explicit dropped count. These are request observations,
  not scheduler admission rows or connection counts. I5 remains Unavailable.

## Scope dependency and missing work

The design assigns family-filtered client allocation, two simultaneously pinned
engine paths and checkpoint-only joined-worker reclaim to S1. It assigns H3
logical/effective URL separation, frozen alternate routing/cache behavior and
synthetic URL migration to S2. Neither slice is approved. The present test file
therefore inventories the complete Proof A cases using visible NOT RUN tests
with reasons; it does not contain their deferred scenario drivers. In particular,
A7 alternate-host rejection and A8 logical-origin cache learning under a frozen
epoch are named, not implemented or passed. This is the material completion gap.
The fixture controls cannot substitute for the engine two-path proof.

| Case | Full case outcome | Reason |
| --- | --- | --- |
| A1 | NOT RUN | S1 two pinned engine paths and S2 mixed route |
| A2 | NOT RUN | S1 joined per-range family reclaim |
| A3 | NOT RUN | S1 cross-path validator mismatch; existing representation tests retained |
| A4 | NOT RUN | S1 cross-path range/body faults; existing range tests retained |
| A5 | NOT RUN | S1 multipath admission/header scope; existing coding tests retained |
| A6 | NOT RUN | S2 logical/effective H3 redirects |
| A7 | NOT RUN | S2 alternate-host rejection and authenticated logical H3 identity |
| A8 | NOT RUN | S2 logical-origin Alt-Svc cache key and frozen-route epoch |
| A9 | NOT RUN | S1 allocation epochs, durable reclaim and surviving sibling |
| A10 | NOT RUN | S1 multipath commit/reclaim crash controls |
| A11 | NOT RUN | S1 family pin, redirected resolution and eligibility policy |
| A12 | NOT RUN; probe only | Historical Http12-only option b; not an option-a pass case |
| A13 | NOT RUN | S2 synthetic H3 URL recovery migration required by the design |

No Proof B, WAN speed measurement, route-policy change, S1-S5 implementation,
I5 repair, merge, push, tag or release. The benefit gate remains the approved
20 percent plus exact Mann-Whitney p under 0.05 on equal-concurrency arms;
serial is baseline only, and Qwen rebuttal remains required for Proof B.

## Verification

Final results are appended below after completion. Initial clippy runs failed
while the barrier API and stored-row inspection were being developed; neither
is presented as a passing gate. Full workspace formatting normalizes existing
unformatted baseline files in a separate commit so cargo fmt can pass.

Raw evidence and native build products live under ignored
`udm-artifacts/transport-s0/`; there is no publication or installer refresh.
GUI screenshots/Xvfb and Linux-to-Windows cross-build: NOT RUN, Windows host,
no UI or Windows-integration change. Native Windows build is recorded separately.

## VPS survey 20261110T022018-efaafc

No VPS is needed for S0: purpose is deterministic loopback correctness work,
with local IPv4/IPv6 and TLS/H2/H3. No remote spec, public network allocation or
permanent seat VPS requested. A future Proof B origin would need a separately
approved dual-stack TLS origin and confirmed capacity; this is not a VPS request
or measurement start. Sent to Garen together with the claim, receipt
`20261110T053059-13a685`.

## Files

Behavior/fixture files: `crates/core/src/engine/mod.rs`,
`crates/core/src/engine/task.rs`, `crates/core/src/engine/proof.rs`,
`crates/core/src/net/mod.rs`, `crates/core/src/net/stack.rs`,
`crates/core/src/net/h3.rs`, `crates/core/src/net/lane.rs`,
`crates/core/tests/common/transport_fixture.rs`,
`crates/core/tests/transport_proof_a.rs`.
Existing private journal/handoff files: `dev-log.md`, `note_for_agents.md`.
This report is registered in `PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`.
Formatting-only baseline file list is exactly `git show --name-only 1bd4920`.

### Final verification at implementation ec7a5a8

All commands run in `C:/projects/UDM-s0`; build target directory is
`C:/projects/UDM-s0-target` (external, not committed).

| Command | Exit | Result |
| --- | --- | --- |
| `cargo fmt --all --check` | 0 | Workspace formatted |
| `cargo clippy --workspace --all-targets --locked --offline --target-dir C:/projects/UDM-s0-target` | 0 | Existing workspace warnings remain; no warnings in new proof/fixture/lane files |
| `cargo test --workspace --locked --offline --target-dir C:/projects/UDM-s0-target` | 0 | 251 passed, 0 failed, 14 ignored |
| `cargo test -p usagi --test transport_proof_a --locked --offline --target-dir C:/projects/UDM-s0-target -- --nocapture` | 0 | 3 S0 control tests passed, 13 named NOT RUN cases, 12.41 s; traces/manifests saved |
| `cargo build --workspace --locked --offline --target-dir C:/projects/UDM-s0-target` | 0 | Native Windows debug GUI, CLI and host built |
| Native `udm-cli get` loopback download with `--segments 1 --transport no-h3 --hash sha256:fb3d5a35c00c26e01976ea5a7b9bcab564b72c90ff2a36eda06a05f391152be1` | 0 | 262281 exact bytes, checksum verified independently by Get-FileHash |
| `git diff --check` | 0 | No whitespace errors |

The 14 ignored tests comprise the 13 inventory entries above and the existing
`finalize::campaign_tests::campaign_actor`: NOT RUN because that subprocess
actor requires an explicit isolated trial root/action and is not a standalone
normal-suite test. No skipped case is treated as proof. Full A-case outcomes
remain exactly the table above: zero full Proof A PASS cases.

Artifacts refreshed: `workspace-test.log`, `clippy.log`, `proof-a.log`,
`windows-native-build.log`, `cli-checksum.log`, `hashes.txt`, debug GUI/CLI/host
executables and the exact proof test executable. These are local ignored debug
outputs, not signed/release deliverables. The CLI fixture process was terminated
after its verified download; no local fixture listener was intentionally left
running. Temporary early build logs outside the worktree are not deliverables.

Disposition: leave the branch committed, no READY declaration. The existing
S0-only start does not authorize implementing S1/S2 to clear these cases.
Scope disposition is pending; no additional slice start is inferred. Darius
remains the implementation gate after a complete READY, which is not issued.
