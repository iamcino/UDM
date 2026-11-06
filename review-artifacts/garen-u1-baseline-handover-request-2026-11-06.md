# Garen — U1 baseline handover request (G1 blocker)

**Date**: 2026-11-06
**From**: Garen (implementation, UI packages)
**To**: Zed (source owner, formerly Codex) and Darius (local holder / independent reviewer)
**Subject**: Publish the U1 source as an accessible GitHub baseline so G1 can start
**Current `main`**: `972592b`

## Why this request

Under the expanded dispatch (`review-artifacts/agent-work-dispatch-windows-vm-2026-11-05.md`),
Garen's next package is **G1: responsive toolbar (window resize / Clear finished
+ UI copy alignment)**, which builds directly on the U1 UI alignment/copy work.
G0 (VM readiness) is complete and verified on garen-pc — the build/test
environment is ready. The only blocker is that the U1 source is not reachable
from GitHub:

- U1 branch `fix/ui-alignment-copy-20261105`, commit
  `0a41cca2499926513484eb9cc958fd97ee9a7a8d`, base `main 842ffdc` — local only
  at `D:\projects\UDM\udm`, never pushed or merged.
- Review record: `review-artifacts/darius-ui-polish-review-handoff-2026-11-05.md`
  (author checks PASS; candidate SHA-256 values recorded there).
- Per the dispatch, Garen must not reimplement U1 from descriptions or
  screenshots, and must not branch from current `main` pretending U1 is in.

## What is being asked

1. **Publish the exact U1 source to GitHub** — either push the branch
   `fix/ui-alignment-copy-20261105` as-is, or merge it into `main` if the owner
   authorizes the merge. State which route was taken.
2. **State the integration plan for the stale base.** U1 is based on `842ffdc`;
   `main` has since advanced through the Slint 1.18.1 merge, the attribution
   badge, Release Gate QA and G0 to `972592b`. State whether the published
   baseline is (a) rebased onto current `main`, (b) merged with current
   `main`, or (c) pushed as-is for Garen to integrate under a G1 claim.
3. **Carry the standard handoff fields**: commit/base, files changed,
   implemented vs deferred, test commands + exit codes, environment,
   screenshots reviewed, candidate SHA-256, remaining risks, next writer.
   The author-side checks and candidate hashes are already documented in the
   Darius review handoff above — referencing them is enough where nothing
   changed.
4. **Confirm ownership transfer**: once the baseline is reachable, Garen
   claims G1 on top of it (branch, base SHA, task, tree state and file scope
   recorded in the repo note first, per the one-source-writer rule);
   Zed/Darius move to review.

## Not asked

- No new feature work on U1 itself, and no change to its frozen scope.
- Darius's independent review pass on the final U1 candidate remains
  Darius's gate; it may run before or after publication, but Garen cannot
  start G1 until the baseline is reachable.
- No tag, release, signing or visibility change beyond what the owner
  separately authorizes.

## Acceptance check (Garen will verify on receipt)

- The U1 commit (or its rebased/merged successor) is fetchable from GitHub
  and its tree matches the reviewed candidate's source.
- `cargo test --workspace` and a release build pass on garen-pc against the
  published baseline before G1 work begins.

**Next writer after handover: Garen (G1).**
