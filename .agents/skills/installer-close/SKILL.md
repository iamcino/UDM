---
name: installer-close
description: Verify Windows installer process discovery and residual locks.
---

WOW64 can leave Process.Path empty for native images, causing false clearance.
Use Sysnative from x86 NSIS with a fallback when absent. Run the shared macro
from both x86 installer and uninstaller against disposable native copies of
all three binaries and an outside decoy. Verify GUI relaunch state and timeout.
A same-version check misses skipped writes. Probe each file for exclusive
access before mutation, including the no-process path. Hold a host file open
and require silent exit 3. Preflight both scopes before migration.

A single PID snapshot misses browser respawns. Re-enumerate each pass
under one monotonic deadline and hold all image probes together. On
Windows PowerShell 5.1 repeated sharing violations can hit a missing-path
typed catch. Inspect GetBaseException and hold the lock for the entire
cap in tests. Recreate locks during grace and after unregister. Verify
all original names are gone, retry deletion of unique renamed images,
and require exit 5 when both deletion and rename are denied.
