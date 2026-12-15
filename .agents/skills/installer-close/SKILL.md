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
