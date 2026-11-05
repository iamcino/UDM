# Handoff: Phase 4 Release Gate QA — one pass for Darius

**Date**: 2026-11-05
**From**: Garen (implementation, GitHub-side)
**To**: Darius (Windows Native QA & Reviewer)
**Requested by**: Cino (owner)
**Baseline**: `main` @ `cb63ca4` — Phase 3 Slint 1.18.1 merged (PR #5, `e1fff50`), Slint attribution badge merged (PR #6, `cb63ca4`), all `garen/*` branches deleted; the repo has only `main`.

## Request

Run exactly **one** Release Gate QA pass on `main` @ `cb63ca4`, on real Windows 11. This is the final packaging verification before the owner decides on the `v0.1.0` tag, the GitHub Release, and the Private → Public switch. Those owner steps are **not** part of this pass.

## Checklist

1. **Baseline**: pull `main` @ `cb63ca4`, confirm a clean working tree and that the workspace version is `0.1.0`.
2. **Package**: run `packaging/windows/build.ps1` end to end. Record whether it completes without manual fixes; if it fails, stop and report the failure verbatim — that is gate evidence, not a redesign task.
3. **Artifacts**: confirm both outputs exist and record exact file names, sizes, and SHA-256 hashes:
   - `udm-0.1.0-setup.exe`
   - `udm-0.1.0-portable.zip`
4. **Signature**: report the Authenticode signature status of the installer and of the packaged `udm.exe` exactly as observed (signed / unsigned / invalid). Do not sign anything in this pass.
5. **Installer smoke test** (clean Windows state): install from `udm-0.1.0-setup.exe`, launch UDM, and verify:
   - the app starts and shows version `0.1.0`;
   - main views render correctly in EN and VI (including the downloads view columns fixed in Phase 3);
   - the system tray icon appears, with working Show/Hide and Exit;
   - one small real download (local/loopback file is fine) completes;
   - the app exits cleanly.
6. **Portable smoke test**: extract `udm-0.1.0-portable.zip` into a fresh folder, launch from there, repeat the launch + views + tray checks, and confirm no admin rights are requested at any point.
7. **Packaged-binary spot check**: on the packaged `udm.exe`, re-confirm the PE facts from Phase 3 C8 (8 MB stack reserve, Common-Controls 6.0, `asInvoker`).

## Report — one consolidated pass, on GitHub only

Commit and push a single report so Garen can pick it up from the remote (local-only notes are invisible to Garen):

- `review-artifacts/darius-release-gate-qa-2026-11-05.md` — PASS/FAIL per checklist item, artifact hashes and sizes, signature status, and any defect found, with screenshots where visual.
- A summary entry at the end of `note_for_agents.md`.
- Register the report file in `PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`.

## Out of scope for this pass

- No tag, no GitHub Release, no visibility change.
- No private-docs cleanup (that waits for the owner's external-backup confirmation).
- No code changes beyond what a packaging failure forces; if a fix is needed, report it first and let the owner decide.
