# SUP2240 fix round 1

Claim: `20261207T154507-c44f06`. Rebased from candidate `42dd1a3` onto
`f89f224622e3a92c2f4799982d3e4a46a0898533`; initial rebased tip `efd5242`.
Merge-tree remained clean (`c77f11c101fdb7475c16ee1686c236545916612f`).

The three isolated failures in Darius's verdict remain binding. Passing an
unchanged rerun cannot discharge them. No production source, assertion, or
deadline has been relaxed in this round.

## Mechanism findings and changes awaiting validation

* A3/A4/A5: the test's joined-victim assertion presupposes family admission.
  The fresh rebased baseline failed earlier at its terminal rendezvous after
  950.76 seconds of test time. Its snapshot has zero admission probe bytes,
  no allocation records, and unpinned IPv6 payload opens. Thus the failure
  is upstream of the joined-victim check. The admission reason is not in the
  old snapshot. The revised failure dump includes queued engine log events,
  and the original joined-victim assertion now prints task/evidence/fixture
  state. Its correctness requirement is unchanged.
* A2/A9: the gate dump likewise shows all four payload ranges on IPv6,
  held at stage 1 while the test waits for both families. The fixture timeout
  then constructs its panic while holding evidence mutex guards
  (`common/transport_fixture.rs`, original line 104), poisoning those locks;
  cleanup at original line 442 and dump at original line 677 mask the first
  failure. Snapshot clones now drop the guards before the panic. The
  triggering admission failure is still under investigation.
* Shared measurement pressure: `Fixture::manifest` (original lines 571-609)
  spawns git, reads fourteen sources, and allocates/reads/hashes the entire
  test executable on every fault/stage. A3 calls this after adding a task
  and before resuming it (original `transport_s1.rs:279-287`). The baseline
  failed task has created_at=1796659636685 and started_at=1796659987947,
  a 351.262-second setup/manifest/dispatch gap. That gap alone cannot assign
  all delay to hashing, but repeated executable allocation and I/O is
  unnecessary measurement load. Invariant evidence is now captured once per
  process; binary hashing streams through a 64 KiB buffer. Per-fixture
  addresses, certificate, and controls remain per-fixture.
* S2: the test constructs the custom H3 pool on the test runtime
  (`transport_s2.rs`, original lines 48-60), while the engine polls requests
  on its own runtime. The existing `Engine::install_h3_client_config`
  (`engine/mod.rs:1735-1758`) explicitly documents that ownership requirement.
  The fixture now uses that existing API, retaining the engine's configured
  connect timeout. The 90-second terminal guard is unchanged. The gate's
  stalled range-zero open still needs positive isolated and loaded proof;
  runtime ownership is a concrete defect, not yet proof of its whole cause.

## Baseline evidence

Task-directory files `sup2240-baseline.json` and
`sup2240-baseline-transport_s1-a3_a4_a5_s1_reject_bad_family_responses.log`
record the failed exact sequential run (exit 101). The partial A2 log was
preserved when the diagnostic runner was deliberately stopped to apply the
measurement changes; it has no final tally. Baseline S2 was not started.
These artifacts are not acceptance evidence.

The required next evidence is all three exact isolated sequential tests,
then full transport_s1/s2/s3 binaries with default test threads under
parallel load. No acceptance claim is made in this document.
