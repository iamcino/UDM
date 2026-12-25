#!/usr/bin/env python3
# Offline checks for the release notes comparison. No network, no publish.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
import importlib.util
from pathlib import Path
import sys


def load_build():
    path = Path(__file__).resolve().with_name("release-github-build.py")
    spec = importlib.util.spec_from_file_location("release_github_build", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def main():
    build = load_build()
    failures = []

    def check(name, stored, composed, expected):
        got = build.notes_match(stored, composed)
        state = "PASS" if got == expected else "FAIL"
        print(f"{state}: {name} (expected {expected}, got {got})")
        if got != expected:
            failures.append(name)

    lf = "UDM 0.6.1\n\n- First bullet.\n- Second bullet.\n"
    crlf = lf.replace("\n", "\r\n")

    # The v0.6.1 false-red: CRLF-stored body, identical content -> PASS.
    check("crlf stored vs lf composed, identical content", crlf, lf, True)
    # Symmetric: LF-stored body vs CRLF composed text -> PASS.
    check("lf stored vs crlf composed, identical content", lf, crlf, True)
    # Trailing blank lines only -> PASS (the historical rstrip behavior).
    check("trailing newlines differ only", lf + "\n\n", lf, True)
    # A real content difference must still FAIL.
    check("one character differs", crlf, lf.replace("First", "F1rst"), False)
    check("a bullet is missing", crlf, lf + "- Third bullet.\n", False)
    check("empty stored body", "", lf, False)

    # CI and the release skip the same tests (the b3 measurement battery, run
    # nightly by battery-nightly.yml): CI has no list of its own.
    root = Path(__file__).resolve().parent.parent
    spec = importlib.util.spec_from_file_location("release_core", root / "tools" / "release-core.py")
    core = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(core)
    ci = (root / ".github" / "workflows" / "ci.yml").read_text(encoding="utf-8")
    runner = (root / "tools" / "ci-path-filter.py").read_text(encoding="utf-8")
    own = [name for name in core.RELEASE_TEST_SKIPS if name in ci + runner]
    same = "RELEASE_TEST_SKIPS" in runner and not own and len(core.RELEASE_TEST_SKIPS) > 0
    print(f"{'PASS' if same else 'FAIL'}: CI reads the release test skips ({len(core.RELEASE_TEST_SKIPS)} tests)")
    if not same:
        failures.append("release test skips match ci.yml")

    if failures:
        print(f"FAILED: {len(failures)} case(s): {', '.join(failures)}")
        return 1
    print("All release notes comparison checks passed.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
