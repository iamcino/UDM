#!/usr/bin/env python3
# Feed-outage drill for tools/ensure-nsis.py (build_reliability class E8). No network: the
# "feed" is a dead local endpoint, and the good download is a file:// URL to the pinned zip.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time
import uuid

sys.path.insert(0, str(Path(__file__).resolve().parent))
from pscli import parse_ps_args

USAGE = "Usage: test-ensure-nsis.py -NsisZip <path to the pinned nsis-3.13.zip>"


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        args = parse_ps_args(argv, {"NsisZip": ""}, mandatory=("NsisZip",), usage=USAGE)
        script = Path(__file__).resolve().with_name("ensure-nsis.py")
        nsis_zip = Path(args["NsisZip"]).resolve(strict=True)
        dead_url = "http://127.0.0.1:9/nsis-3.13.zip"
        good_url = nsis_zip.as_uri()
        root = Path(tempfile.gettempdir()) / ("udm-ensure-nsis-test-" + uuid.uuid4().hex)
        failures = 0
        last_cache = None

        def invoke_case(name, url, seed, expect_ok, expect_text):
            nonlocal failures, last_cache
            case = root / name
            cache = case / "cache"
            cache.mkdir(parents=True, exist_ok=True)
            if seed:
                seed(cache)
            start = time.monotonic()
            env = os.environ.copy()
            for var in ("GITHUB_PATH", "GITHUB_OUTPUT", "GITHUB_ACTIONS"):
                env.pop(var, None)
            result = subprocess.run([
                sys.executable, str(script), "-CacheDir", str(cache), "-InstallDir", str(case / "nsis"),
                "-Url", url, "-SkipPreinstalled", "-DownloadAttempts", "2",
            ], capture_output=True, env=env)
            out = (result.stdout + result.stderr).decode("utf-8", errors="replace")
            elapsed = time.monotonic() - start
            ok = result.returncode == 0
            problems = []
            if ok != expect_ok:
                problems.append(f"exit code {result.returncode}, expected {'0' if expect_ok else 'non-zero'}")
            for text in expect_text:
                if text not in out:
                    problems.append(f"output lacks '{text}'")
            if not expect_ok and elapsed > 60:
                problems.append(f"took {int(elapsed)}s to fail, expected fail-fast")
            last_cache = cache
            if problems:
                failures += 1
                print(f"FAIL {name} : {'; '.join(problems)}")
                for line in out.strip().splitlines():
                    print("    | " + line)
            else:
                selected = ""
                for line in out.splitlines():
                    if "NSIS source:" in line or "not available" in line:
                        selected = line.strip()
                        break
                print(f"PASS {name} ({elapsed:.1f}s): {selected}")

        root.mkdir(parents=True, exist_ok=True)
        try:
            invoke_case("outage-cold-cache", dead_url, None, False, [
                "NSIS 3 toolchain (makensis", "build was not started", "preinstalled: skipped",
                "cache: miss", f"pinned download: {dead_url} failed",
            ])
            invoke_case("outage-warm-cache", dead_url, lambda c: shutil.copyfile(nsis_zip, c / "nsis-3.13.zip"), True, [
                "NSIS source: cache", "SHA256", "makensis v3.13",
            ])
            invoke_case("outage-tampered-cache", dead_url, lambda c: (c / "nsis-3.13.zip").write_bytes(bytes((1, 2, 3))), False, [
                "does not match the pinned SHA256", "pinned download:",
            ])
            if (last_cache / "nsis-3.13.zip").exists():
                failures += 1
                print("FAIL outage-tampered-cache: tampered zip left in the cache")
            invoke_case("download-cold-cache", good_url, None, True, ["NSIS source: download", "makensis v3.13"])
            if not (last_cache / "nsis-3.13.zip").exists():
                failures += 1
                print("FAIL download-cold-cache: download not kept in the cache")
            bad = root / "wrong.zip"
            bad.write_bytes(bytes((80, 75, 5, 6)))
            invoke_case("download-wrong-digest", bad.as_uri(), None, False, ["checksum mismatch", "build was not started"])
            if (last_cache / "nsis-3.13.zip").exists():
                failures += 1
                print("FAIL download-wrong-digest: unverified zip left in the cache")
        finally:
            shutil.rmtree(root, ignore_errors=True)
        if failures:
            raise RuntimeError(f"ensure-nsis drill: {failures} failure(s)")
        print("ensure-nsis drill: all cases passed")
        return 0
    except SystemExit:
        raise
    except Exception as exc:
        print(str(exc), file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
