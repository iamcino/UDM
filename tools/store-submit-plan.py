#!/usr/bin/env python3
# Decides whether a release triggers store submits: only an extension
# change does, never an app-only change.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
#
# The extension keeps its own release version (extension/manifest.json),
# decoupled from the app version (workspace Cargo.toml). An app-only
# release produces zero store submits; an extension change produces one
# separate extension release plan (all three stores) keyed by the
# extension version, never by the app version. Real submits stay manual
# per store behind -Submit in tools/store-submit.py (dry run default);
# this tool only prints the plan and never touches the network or keys.
#
# Usage: store-submit-plan.py [-Base <ref>] [-Head <ref>]
#                             [-Files <a;b;...>] [-Root <dir>]
#   -Files overrides git (explicit changed-path list, ;-separated).
#   Otherwise the changed paths come from: git diff --name-only Base Head
#   (defaults: Base HEAD~1, Head HEAD) run under -Root (default: repo root).
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from pscli import parse_ps_args, exit_with_error
import extension_change

USAGE = ("Usage: store-submit-plan.py [-Base <ref>] [-Head <ref>] "
         "[-Files <a;b;...>] [-Root <dir>]")

STORES = ("chrome-store", "edge-store", "amo-store")


def repo_root():
    return Path(__file__).resolve().parent.parent


def package_name(store, ext_version):
    if store == "amo-store":
        return f"udm-extension-firefox-{ext_version}.xpi"
    return f"udm-extension-chromium-{ext_version}.zip"


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        sys.stdout.reconfigure(encoding="utf-8")
    except Exception:
        pass
    try:
        args = parse_ps_args(argv, {"Base": "HEAD~1", "Head": "HEAD",
                                    "Files": "", "Root": ""}, usage=USAGE)
        root = Path(args["Root"]) if args["Root"] else repo_root()
        files = [p for p in args["Files"].split(";") if p] if args["Files"] else None
        decision = extension_change.decide(root, base=args["Base"], head=args["Head"], files=files)
        print(f"store-submit-plan: app {decision.app_version}, extension {decision.ext_version} "
              f"(versions are independent)")
        print(f"store-submit-plan: {len(decision.changed)} changed file(s), "
              f"{len(decision.ext_changed)} under extension/")
        if not decision.extension_release:
            print("store-submit-plan: app-only release -> 0 store submits")
            print("store-submit-plan: leave the extension version out of "
                  "the release notes")
            return 0
        print(f"store-submit-plan: extension release {decision.ext_version} -> "
              f"{len(STORES)} store submit(s), one per store, at the "
              f"extension version (never the app version)")
        for store in STORES:
            print(f"store-submit-plan: {store} would submit "
                  f"{package_name(store, decision.ext_version)} at extension "
                  f"version {decision.ext_version}")
        return 0
    except SystemExit:
        raise
    except Exception as exc:
        return exit_with_error(exc)


if __name__ == "__main__":
    raise SystemExit(main())
