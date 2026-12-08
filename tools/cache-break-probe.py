#!/usr/bin/env python3
"""Deliberate-break probe: warm caches must not swallow a compile error.

Pipeline-speed false-green guard (Darius delta gate 865bd1, P1).
The probe runs under the job's NORMAL cache wiring (persistent
CARGO_TARGET_DIR, sccache as RUSTC_WRAPPER, restored rust caches):

  1. baseline: cargo check on the unmodified tree must pass
     (otherwise the probe is inconclusive, exit 2);
  2. break: append a compile_error! line to a leaf source file;
  3. the same cargo check must now FAIL. If it passes, a cache
     served the pre-break artifact and the error was swallowed -
     a false green; the probe exits 1;
  4. the file is restored byte-for-byte (sha256 verified).

Exit 0 = the break was caught (the pipeline went red on the break
with warm caches). The failing cargo output is echoed so the
executed run's log shows the red-on-break evidence.
"""

import hashlib
import os
import subprocess
import sys

TARGET_FILE = "crates/core/src/lib.rs"
PACKAGE = "usagi"
BREAK_LINE = (
    '\ncompile_error!("cache-break probe: deliberate break - '
    'caches must not swallow this");\n'
)
CARGO_ARGS = [
    "check",
    "-p",
    PACKAGE,
    "--locked",
    "--no-default-features",
]


def run_check(label):
    print(f"--- probe: cargo {' '.join(CARGO_ARGS)} ({label})", flush=True)
    proc = subprocess.run(
        ["cargo", *CARGO_ARGS],
        capture_output=True,
        text=True,
    )
    tail = (proc.stderr or "")[-3000:]
    print(tail, flush=True)
    return proc.returncode, tail


def main():
    print(f"probe env: RUSTC_WRAPPER={os.environ.get('RUSTC_WRAPPER', '')!r}")
    print(f"probe env: CARGO_TARGET_DIR={os.environ.get('CARGO_TARGET_DIR', '')!r}")
    path = TARGET_FILE
    original = open(path, "rb").read()
    digest = hashlib.sha256(original).hexdigest()
    print(f"probe target: {path} sha256={digest}")

    code, _ = run_check("baseline, unmodified tree")
    if code != 0:
        print("PROBE INCONCLUSIVE: baseline check failed before the break")
        return 2

    try:
        with open(path, "ab") as fh:
            fh.write(BREAK_LINE.encode())
        code, tail = run_check("after deliberate break")
        if code == 0:
            print(
                "PROBE FAIL: FALSE GREEN - the deliberate compile error "
                "was swallowed by a cache; cargo check passed on a "
                "broken tree"
            )
            return 1
        if "cache-break probe" not in tail:
            print(
                "PROBE FAIL: the check failed but not on the probe's "
                "compile_error - the break did not reach the compiler"
            )
            return 1
        print(
            "PROBE PASS: deliberate break caught (red) with warm "
            "caches - the error was NOT swallowed"
        )
        return 0
    finally:
        with open(path, "wb") as fh:
            fh.write(original)
        restored = hashlib.sha256(open(path, "rb").read()).hexdigest()
        assert restored == digest, "probe failed to restore the target file"
        print(f"probe target restored, sha256={restored}")


if __name__ == "__main__":
    sys.exit(main())
