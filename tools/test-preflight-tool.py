#!/usr/bin/env python3
import importlib.util
import sys
from pathlib import Path

root = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("pp", root / "tools/pre-push.py")
pp = importlib.util.module_from_spec(spec)
sys.modules["pp"] = pp
spec.loader.exec_module(pp)

names = [l.name for l in pp.plan_legs(root, ["extension/popup.js"], jobs=2)]
assert "extension-node-tests" in names and "workflow-guard" in names, names
names = [l.name for l in pp.plan_legs(root, ["tools/workflow-guard.py"], jobs=2)]
assert "test-workflow-guard" in names, names
names = [l.name for l in pp.plan_legs(root, ["docs/x.md"], jobs=2)]
assert "changelog-current-section" in names and not any("cargo" in n for n in names), names
src = (root / "tools/pre-push.py").read_text(encoding="utf-8")
assert "collect all" in src and "--verify-receipt" in src and "dirty tree" in src
print("preflight-tool tests ok - 4 cases")
