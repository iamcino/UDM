# Usagi — initial simulated-failure harness and pilot

2026-11-07, Zed. Branch `codex/usagi-verification-harness`, source `e5e1192`,
stacked base `7bd54a8` on PR 16; original claim `5c94491`,
baseline main verified remotely as `b88b247d1a6fb0fe9ec9c5015db8348c4ecdc42c`.
This is an initial package in the [approved integrated plan](udm-usagi-integrated-implementation-plan-2026-11-07.md),
not completion of the whole plan. Cino subsequently accepted simulation on the
only available Garen-PC VM instead of forced VM-off. Do not power it off.

## Source scope

- `crates/core/src/finalize.rs`: only a `cfg(test)` module declaration.
- `crates/core/src/finalize_campaign_tests.rs`: opt-in ignored actor plus one
  automatic regression covering five abrupt-exit cuts and double recovery.
- Base commit `7bd54a8` on PR 16 separately restores blocking mode on accepted
  sockets in the controlled concurrency fixture; not part of the stacked diff.
- `packaging/verification/run-finalize-campaign.ps1`: Windows runner for the
  explicit test executable, isolated new trial directory, and streamed events.

No production finalize/transport/GUI behavior is changed in this package. No
dependency or TLS setting is added. Test control exists only in unit-test binaries.
Existing GUI labels from `13b4a9b` still need the later lifecycle/UI work.

## Phase 0 inventory / findings

| Boundary | Current location / finding |
|---|---|
| Task response processing | `engine/task.rs`, guard after `NetStack::open` before validate, ends after tail flush/abort; not true connection or pure network gauge |
| H1/H2 | `net/http12.rs`, shared reqwest client; connector layer exists at pinned version but sealed connection IO and pool/request association need a concrete integration design |
| H3 | `net/h3.rs`, origin map plus Quinn connection; map count excludes active-use semantics, try_lock failure can return zero; stable_id exists, local_ip may be None on clients |
| Progress persistence | `engine/mod.rs` prepare_checkpoint is used by staged/save/flush paths; data sync precedes Store checkpoint; generation/permit work remains separate PR 3 |
| Finalize | `finalize.rs` complete: Prepared commit, rename, sync_namespace, BeforeCompletion, durable Completed |
| Windows namespace | sync_namespace syncs final file; directory sync branch is Unix-only. Actor emits namespace_directory_sync=false on Windows, even at MetadataSynced |
| Recovery | production Store::recover_finalizations, identity/context/content checks and Committed history handling; actor runs recovery twice without any network client |

H1/H2 exact connection instrumentation, H2/H3 TLS fixtures and real global
connection metrics remain OPEN. Do not infer coverage of these from this actor.

## Harness lifecycle and supported cuts

`setup` requires an absolute directory that does not exist. It creates a new
schema-2 Store, synthetic task, repeated-N incoming file, distinct small old
target, and manifest with length/SHA256/BLAKE3. Existing paths are never reset
or deleted. Setup syncs its baseline files before the campaign begins.

`run` validates the baseline hashes, invokes the same production finalize
transaction and emits flushed `UDM_CAMPAIGN` JSON lines. `exit` calls
process::exit(86), skipping Rust destructors. `hold` parks at the chosen event
for external process kill; it does not terminate the VM or any other process.
No marker file is written/fsynced at a boundary.

Cuts: Prepared, Renamed, MetadataSynced, BeforeCompletion, CompletionRecorded.
The last event is emitted after production complete returns from the durable
completion save. It does not imply UI event publication or directory durability.

`recover` calls production recovery, checks Completed, exact length and SHA256,
captures identity, runs recovery a second time and compares complete TaskRecord
and identity; it also requires no remaining standard partial. SHA256 oracle
read is outside the reported first recovery duration.

Not covered yet: pre-data-sync progress cuts, during-commit interruption,
sync/ENOSPC injection in this actor, other conflict policies, cancellation of
hashing, GUI responsiveness, physical/VM loss. Setup already syncs the input,
so this actor cannot prove write-before-sync crash behavior.

## Commands for Garen / Darius

Build the exact candidate checkout:

```powershell
cargo test -p udm-core --release --lib --no-run --locked --offline
```

Use the executable path printed by cargo, never an arbitrary stale wildcard.
Example, with `$actor` set to that path and a fresh absolute `$trial`:

```powershell
packaging/verification/run-finalize-campaign.ps1 -Action setup -TestExe $actor -TrialRoot $trial -MiB 1
packaging/verification/run-finalize-campaign.ps1 -Action run -TestExe $actor -TrialRoot $trial -Cut Renamed -Mode exit
packaging/verification/run-finalize-campaign.ps1 -Action recover -TestExe $actor -TrialRoot $trial
```

Each cut/repetition needs a new directory; do not reuse a finalized trial. Runner
prints actor SHA256, accepts exit 86 only for explicit exit mode, and relays child
stdout/stderr. `hold` needs an external controller that observes held=true then
kills only that actor. Do not ask Cino to turn off Garen-PC for these tests.

## Verification completed by Zed

- Workspace default-thread `cargo test --workspace --locked --offline`: exit 0,
  **122 passed, 1 ignored**. Core unit 90 passed + 1 ignored, integration 30,
  GUI locale 2. The ignored test is the explicitly invoked campaign actor.
- Core default-thread `cargo test -p udm-core --locked --offline`: exit 0,
  **120 passed, 1 ignored**.
- Five release invocations of `campaign_process_cuts_recover_twice`: exit 0,
  **25/25 cut cases**, each with double recovery/hash/identity oracle.
- Hold-mode Prepared event was observed live, only that actor process was
  killed externally, then recovery/hash/idempotence passed.
- PowerShell runner setup → Renamed exit 86 → recover: PASS with visible event
  relay. Initial runner version did not surface inherited stdout reliably on
  Windows; explicit redirection/line relay fixed this before hold validation.
- The baseline rerun initially failed the H1 activity fixture with WouldBlock
  in accepted-socket reads (6 responses active). This is recorded, not dismissed
  as sandbox failure. Explicit blocking mode was added; targeted fixture then
  passed **100/100** direct invocations and the workspace/core reruns. This
  establishes observed stability; it does not prove all possible races absent.
- `git diff --check`: PASS. No new GUI source change, so no new GUI visual PASS
  is claimed by this package. Earlier EN/H1 evidence remains scoped to 13b4a9b.

Pre-formatting release actor used for the 25-case campaign and initial pilot:
`udm_core-c17025618d070fa0.exe`, SHA256
`C0EE0435DF09E91CBFA9BC45D99BA1F0C8C766CF6824B3285A6653D799CABC3A`.
MSVC release test build exit 0. Formatting changed source line locations before
the final source commit; the initial actor is identified separately from the
final candidate, not misrepresented as that exact binary.

Final actor rebuilt from `e5e1192`, packaged under
`udm-artifacts/verification-harness-e5e1192` with runner and licenses:

- Actor SHA256 `F7A4A495E0CC270C8C45BCCD672B25FC620E813BC19AB7EDDB22491322673FAC`.
- ZIP SHA256 `EB5C1CFB111DEF88AB289E56E6B7EF4EAB741AF0CA92CE559DE04C55274C0BE4`.
- Packaged actor's five-cut regression rerun: 5/5 PASS, double recovery each.
- `cargo build --workspace --release --locked --offline`: exit 0. Shipping
  GUI SHA256 `B534A398997E68AAAF4E78BDF6FA83E46C2ED0E4A8B03676B7F096209203DB3F`;
  CLI SHA256 `D11AEEC258DCF4ABB440D33BED15F347A0DF0EA2E639FD4A5A4AE0225C4BB603`.
- Neither production binary contains UDM_CAMPAIGN marker/control strings; the
  source module is cfg(test). Native Windows build used, Linux cross-build NOT RUN.
- Final release CLI loopback: exit 0, 131072 bytes, SHA256
  `feb1e4409d009e0ec502eaabe321f86b5197a881e9b765252ec8a75d6957596d` matches.

## Preliminary 1 GiB pilot (five independent trial directories)

Repeated-N input, BLAKE3 evidence, cut after rename, then production Prepared
recovery. Old target is a small synthetic file, not a second 1 GiB dataset.
File is freshly written/hashed and likely cached. These are release actor
timings, not production GUI latency, cold-device measurements or approved
performance PASS. CPU/working-set/disk-read counters are not collected yet.

| Sample | Pre-finalize hash/check interval (s) | First recovery (s) |
|---|---:|---:|
| 1 | 1.094735 | 0.764791 |
| 2 | 0.930533 | 1.046620 |
| 3 | 0.953231 | 1.034201 |
| 4 | 0.674627 | 0.691979 |
| 5 | 0.608174 | 0.631218 |

Median intervals: 0.930533 s / 0.764791 s. First column includes old-target
check and source BLAKE3 reading; not a separately instrumented production
verification stage. All five content oracles/double recoveries PASS.
1 GiB SHA256: `434f9f3c3febb9018eb01248eefec4604a50d14005ee86c9dcf84eed715524db`.

Raw logs/manifests/data remain local under `udm-artifacts/verification-campaign/`;
five 1 GiB payloads retained, not committed. Markdown summary is transferable;
reviewers must reproduce or obtain raw artifacts before claiming independent
verification. 4/16 GiB scenarios, supplied SHA256 flow, cancel responsiveness,
Committed history timing and budget approval remain pending.

## Handoff / closure

Zed retains source for corrections and subsequent phases. Garen reproduces the
actor and fixture campaign, Darius reviews test-only isolation, process-cut
oracles and Windows semantics independently. Cino decides merge. Simulated
failure scope is accepted, but full item is **NOT CLOSED**: real connection
instrumentation, H2/H3 evidence, final GUI/locale QA, broader injection/latency
matrix and independent review remain open. No multi-path activation implied.
