---
name: native-host-scope
description: Change UDM install-scope detection or Windows Native Messaging registration and verify the privilege boundary.
---

Defect class (0.6.0 field report, 2026-12-09): GUI inferred installed
mode from a portable boolean while the host selected a global HKLM marker
and tried writing it from an unelevated GUI child.

Use the same per-copy scope resolver for About, status and registration.
The installer records scope beside the executable; legacy ARP fallback
must match InstallLocation to this executable, in both registry views.
Portable takes precedence. A per-user data directory proves no install scope.

Before any HKLM write-capable open, require an elevated token and this
copy's machine-install record. Only an explicit toggle may request runas.
The elevated child receives a validated family and extension ID, never an
arbitrary file path or registry key. Machine manifests belong in the
protected install directory; caller metadata belongs to the original user.
Do not write user metadata from an over-the-shoulder administrator account.

Verify the shipped all-users build unelevated before editing. Exercise the
actual toggle and host child after the fix, Chromium and Gecko handshake,
both hive views, portable/per-user isolation with an unrelated HKLM install,
direct unelevated helper refusal before writes, cancelled elevation, and
install/upgrade/uninstall. Independent host-registration gate remains required.

First-registration draft class: the two-second status poll overwrote the
Chromium ID field from saved settings. Preserve the editable draft during
status polling; reload it only on explicit settings/toggle transitions.
Regression: browser_status_poll_preserves_the_extension_id_draft.

Installer coupling: uninstall must use --unregister-local for user metadata;
its existing elevated sweep owns HKLM removal after the ARP key is deleted.
Remove superseded HKCU registration after machine registration succeeds,
since browser discovery prefers the user key over the machine key.
