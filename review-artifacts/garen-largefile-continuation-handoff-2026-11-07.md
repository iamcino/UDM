# Garen handoff — remaining large-file campaign

2026-11-07. Cino requests handoff while Zed waits for token recovery.
Branch codex/usagi-largefile-matrix; driver 6fd08e4; PR 18. Main c25931d.

Observed: 6 completed samples, all content/recovery oracles PASS:
- 4 GiB: 5/5 complete.
- 16 GiB: 1/5 complete. Sample 2 START emitted; execution session 46291 still running at handoff.
This is not full matrix PASS. Do not launch competing disk/build workloads.

Canonical actor SHA256 F7A4A495E0CC270C8C45BCCD672B25FC620E813BC19AB7EDDB22491322673FAC.
Live root: C:\projects\UDM\udm-artifacts\usagi-largefile-matrix\canonical-4g-16g
Read samples.json and per-phase stdout/stderr. Existing job runs remaining samples automatically. Let it finish if alive. Do not run the driver against the existing root: it deliberately refuses existing directories.

Garen now owns campaign execution/log collection; no source edits or new merge. Zed retains source corrections; Darius independently reviews final results; Cino merges.

If the original job has exited, inspect its last trial and logs first. Count completed rows only when pending/Committed recovery events and independent SHA256 passed. Preserve incomplete/failed trials. Then run only the missing count in a NEW artifact root, for example if still exactly one 16 GiB sample completed:

```powershell
packaging/verification/run-largefile-matrix.ps1 -TestExe C:\projects\UDM\udm-artifacts\verification-harness-e5e1192\usagi-finalize-test-actor.exe -ArtifactRoot C:\projects\UDM\udm-artifacts\usagi-largefile-matrix\garen-16g-remainder -SizesMiB 16384 -Samples 4 -ReclaimPassedPayload
```

Recount before using that command: the original job may have completed more rows since this snapshot. Record original and continuation roots/sample IDs separately; do not overwrite or double-count. Retained payload removal is intentional after PASS; manifests/Stores/logs remain. Failed trials must not be reclaimed.

Deliver final table for 5 samples per size: raw timings, min/median/max, CPU/sampled working set, hashes, exit codes, source/actor hashes and cleanup records. No p95/p99, cold-cache or performance-budget PASS. Current pending recovery samples (microseconds): 4 GiB 3581080,4485376,2964633,4190277,4068112; 16 GiB first 16583170. Committed recovery remains a separate measurement; full actor wall time includes additional SHA256 oracle work.

Simulation only: do not power off Garen-PC. Real H2/H3 connection instrumentation and other approved matrix rows remain open; completing these ten samples does not close the whole engine plan.
