#!/usr/bin/env python3
"""Refuse workflow shapes that caused repeated/noisy CI red (2026-12-18).

Every workflow: concurrency group (stale runs superseded, not notified as
new failures), a timeout on every job (no 360-minute hangs), no
continue-on-error masking, and cargo legs job-capped (Linux exit 143 was
resource kill, not a test failure). Text checks only, no YAML dependency.
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def check(text: str, name: str) -> list[str]:
    errs = []
    if not re.search(r"^concurrency:", text, re.M):
        errs.append(f"{name}: missing concurrency group")
    if "continue-on-error: true" in text:
        errs.append(f"{name}: continue-on-error masks a gate")
    jobs = re.split(r"\njobs:\n", text, maxsplit=1)
    if len(jobs) == 2:
        blocks = re.split(r"\n(?=  [A-Za-z0-9_-]+:\n)", jobs[1])
        for b in blocks:
            m = re.match(r"\s*([A-Za-z0-9_-]+):", b)
            if m and "runs-on:" in b and "timeout-minutes:" not in b:
                errs.append(f"{name}: job {m.group(1)} has no timeout-minutes")
    if re.search(r"cargo (test|check|clippy|build)\b", text) and not (
        "CARGO_BUILD_JOBS" in text or re.search(r"cargo [^\n]*\s-j\s?\d", text)
    ):
        errs.append(f"{name}: cargo legs not job-capped (exit 143 class)")
    if name in ("release.yml", "store-submit.yml") and "cancel-in-progress: true" in text:
        errs.append(f"{name}: must never cancel in progress")
    if name == "ci.yml":
        for needle, why in (
            ("ready_for_review", "draft PRs need a ready_for_review rerun"),
            ("pull_request.draft != true", "expensive legs must skip draft PRs"),
            ("outputs.engine", "engine tests must gate on engine paths"),
            ("outputs.gui", "app tests must gate on app paths"),
            ("outputs.extension", "extension tests must gate on extension paths"),
            ("outputs.tooling", "tooling tests must gate on tooling paths"),
            ("outputs.update", "update journey must gate on update paths"),
            ("Automated update journey", "update-journey job must stay named"),
        ):
            if needle not in text:
                errs.append(f"ci.yml: missing {needle} ({why})")
    if name == "extension-store.yml":
        if "cino/zed-store-prep" in text:
            errs.append("extension-store.yml: stale branch push trigger")
        if "tools/junk-guard.py" in text or "test-extension-decoupling" in text:
            errs.append("extension-store.yml: duplicate step already covered by CI")
    return errs


def main() -> int:
    errs: list[str] = []
    for f in sorted((ROOT / ".github/workflows").glob("*.yml")):
        errs += check(f.read_text(encoding="utf-8"), f.name)
    for e in errs:
        print(f"WORKFLOW-GUARD FAIL {e}", file=sys.stderr)
    print(f"workflow-guard: {'FAIL' if errs else 'ok'}")
    return 1 if errs else 0


if __name__ == "__main__":
    raise SystemExit(main())
