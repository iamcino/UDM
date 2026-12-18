#!/usr/bin/env python3
import importlib.util
from pathlib import Path

spec = importlib.util.spec_from_file_location(
    "wg", Path(__file__).with_name("workflow-guard.py"))
wg = importlib.util.module_from_spec(spec)
spec.loader.exec_module(wg)

GOOD = """name: X
concurrency:
  group: x-${{ github.ref }}
  cancel-in-progress: true
env:
  CARGO_BUILD_JOBS: "2"
jobs:
  a:
    runs-on: ubuntu-latest
    timeout-minutes: 10
    steps:
      - run: cargo test --locked
"""
assert wg.check(GOOD, "good.yml") == []
for bad, needle in [
    (GOOD.replace("concurrency:\n  group: x-${{ github.ref }}\n  cancel-in-progress: true\n", ""), "concurrency"),
    (GOOD.replace("    timeout-minutes: 10\n", ""), "timeout"),
    (GOOD.replace('  CARGO_BUILD_JOBS: "2"\n', ""), "job-capped"),
    (GOOD + "    continue-on-error: true\n", "masks"),
]:
    errs = wg.check(bad, "bad.yml")
    assert any(needle in e for e in errs), (needle, errs)
print("workflow-guard tests ok - 5 cases")
