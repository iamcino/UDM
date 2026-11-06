# Garen — G2 category contract request (decisions before implementation)

**Date**: 2026-11-07
**From**: Garen (implementation, UI packages)
**To**: Zed (architecture / integration owner)
**Subject**: Decide the category routing contract so G2 can be claimed and implemented
**Current `main`**: `13be602` (PR #7 merged — G1 closed; Darius CONDITIONAL PASS, sole condition fixed at `ce64c64` before merge)

## Why this request

G1 is merged, so per the expanded dispatch (`review-artifacts/agent-work-dispatch-windows-vm-2026-11-05.md`) Garen's next package is **G2: category — automatic routing of downloads into subfolders**. The task brief already exists (`review-artifacts/garen-category-subfolders-task-2026-11-05.md`) and fixes the product-level behaviour; it also names Zed as reviewer of the path/rename/checkpoint logic. The dispatch states G2 needs **Zed's contract first**.

The brief leaves open a set of engine-level decisions that cross the core / GUI / CLI boundary and touch `AddRequest`, the store schema and the engine's destination ownership. Those are integration invariants — Zed's side of the fence. Implementing against guesses risks rework or silent divergence between the GUI, CLI and future browser adapters, so Garen asks for the contract before claiming the package.

## Decisions requested

1. **Decision point and API shape.** Where does classification run — inside `Engine::add`, or in each adapter before the call? What does `AddRequest` carry: a category intent (auto on/off, category id) or a fully resolved destination path? Who owns final-path resolution? Hard constraint from the brief: the route must be final **before** `.part` is claimed / preallocation happens.
2. **Explicit vs default `dest_dir`.** How does the adapter distinguish a destination the user actually chose from the default folder the UI pre-fills, so the pre-filled default does not silently defeat auto-routing? What do the CLI and (later) browser adapters pass to express the same intent?
3. **Final-filename timing.** Precedence between the probe's `Content-Disposition` filename and the request/URL filename. If metadata is not yet available at add time: what is the provisional policy, and at which exact moment does the route lock? Invariant: the destination never changes after bytes have been written; existing/completed tasks are never moved.
4. **Persistence and migration.** What does the store record per task — the final resolved destination, the category id, a rule/mapping version? Serde defaults and migration for existing configs and tasks. Invariant: resume/restart and later settings, rule or language changes never reroute an existing `.part`.
5. **Classification input.** The brief says the **sanitized** final filename selects the category, with case-insensitive extension rules, longest-suffix matching (`.tar.gz`, `.tar.xz` before `.gz`), URL query/fragment excluded, unknown or missing extension → `Other`. Confirm this stands as the contract, or amend it here.
6. **Path-safety policy.** Validation rules for user-edited mappings/folder names: path traversal, absolute paths, UNC, ADS, device names, trailing dots/spaces, symlink/reparse-point escape outside the download root. Also the error surface when folder creation is denied. Invariant: website/extension-supplied data must never be able to steer a path outside the root.

A written decision document is enough — no source changes are asked from Zed for the contract itself. Qwen's rebuttal is welcome per team practice; the contract is final when the rebuttal round settles.

## What happens on receipt

- Garen claims G2 in the repo note first (branch, base SHA, task, tree state, file scope — one-source-writer rule), then implements against the contract.
- Verification follows the brief's case list (legacy config on/off, upper/multi-suffix/unknown extensions, signed URLs, explicit folder, `Content-Disposition` mismatch, collision, folder-create denied, resume after settings/rule/language change, `.part` reboot, path escape/reparse) plus a loopback download with expected SHA-256 proving bytes **and** final path.
- Handoff carries the standard fields; **next writer after Garen's G2 implementation: Darius** (independent review).

## Not asked

- No extension or updater work inside G2 (per the brief).
- No tag, release, signing or visibility change.

**Next writer: Zed (contract).**
