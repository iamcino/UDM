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
CI_GOOD = (
    GOOD
    + "# ready_for_review pull_request.draft != true outputs.engine outputs.gui "
    "outputs.extension outputs.tooling outputs.update Automated update journey\n"
)
assert wg.check(CI_GOOD, "ci.yml") == []
for bad, needle in [
    (CI_GOOD.replace("outputs.engine", "outputs.non_docs"), "engine paths"),
    (CI_GOOD.replace("outputs.gui", "outputs.non_docs"), "app paths"),
    (CI_GOOD.replace("pull_request.draft != true", "true"), "draft"),
    (CI_GOOD.replace("outputs.update", "outputs.tooling"), "update paths"),
    (CI_GOOD.replace("Automated update journey", "update job"), "update-journey job"),
]:
    errs = wg.check(bad, "ci.yml")
    assert any(needle in e for e in errs), (needle, errs)
assert any("stale branch" in e for e in wg.check(GOOD + "# cino/zed-store-prep\n", "extension-store.yml"))
assert any("never cancel" in e for e in wg.check(GOOD, "release.yml"))
print("workflow-guard tests ok - 12 cases")
