#!/usr/bin/env python3
# Unified extension store submitter: dry run by default, real submit only behind -Submit.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
import contextlib
import importlib.util
import io
import json
import os
from pathlib import Path
import sys
import time
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from pscli import parse_ps_args, exit_with_error
import extension_change
import store_api
import store_listing

USAGE = "Usage: store-submit.py [-Base <ref>] [-Head <ref>] [-Files <a;b>] [-Stores chrome,edge,amo] [-Submit] [-PollMinutes 10] [-Out <dir>] [-PatchNotesPlan <plan.json>]"
STORES = ("chrome", "edge", "amo")
LISTING_FAILED = "page not fully updated"


def repo_root():
    return Path(__file__).resolve().parent.parent


def load_packager():
    path = Path(__file__).resolve().with_name("package-extension.py")
    spec = importlib.util.spec_from_file_location("package_extension", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def read_manifest_from_zip(path):
    try:
        with zipfile.ZipFile(path) as archive:
            return json.loads(archive.read("manifest.json").decode("utf-8-sig"))
    except (OSError, KeyError, ValueError, zipfile.BadZipFile) as exc:
        raise store_api.StoreRefused("package", f"{path.name} has no readable manifest.json at its root") from None


def validate_package(path, store, ext_version, amo_id):
    if not path.is_file():
        raise store_api.StoreRefused("package", f"package not found: {path.name}")
    manifest = read_manifest_from_zip(path)
    version = manifest.get("version")
    if version != ext_version:
        raise store_api.StoreRefused("package", f"{path.name} manifest version {version} != extension version {ext_version}")
    if store == "amo":
        gecko = ((manifest.get("browser_specific_settings") or {}).get("gecko") or {}).get("id")
        if gecko != amo_id:
            raise store_api.StoreRefused("package", f"{path.name} gecko id does not match the AMO add-on id")


def client_for(store, keys, transport, clock, sleep):
    if store == "chrome":
        return store_api.ChromeStore(keys, transport, clock, sleep)
    if store == "edge":
        return store_api.EdgeStore(keys, transport, clock, sleep)
    return store_api.AmoStore(keys, transport, clock, sleep)


def submit_one(store, ext_version, packages, submit, poll_minutes, transport, clock, sleep, env, escrow_dir, patch_notes=None, listing=None):
    try:
        if store == "amo":
            store_api.amo_release_notes(patch_notes, ext_version)
        validate_package(packages[store], store, ext_version, store_api.DEFAULTS["AMO_ADDON_ID_OR_SLUG"])
        keys = store_api.load_keys(store, env=env, escrow_dir=escrow_dir)
        client = client_for(store, keys, transport, clock, sleep)
        client.auth_check()
        current = client.current_version()
        store_version = current.get("version") or "0"
        if store == "chrome" and current.get("pending_version") == ext_version:
            return f"already-current (store has {ext_version}, pending review)"
        order = store_api.compare_versions(ext_version, store_version)
        if order == 0:
            return f"already-current (store has {store_version})"
        if order < 0:
            raise store_api.StoreRefused("package", f"stale: store has {store_version}, manifest {ext_version}")
        if not submit:
            return f"dry-run-ready (would submit {ext_version}, store has {store_version})"
        if store == "amo":
            state = client.submit(packages[store], packages["amo-source"], ext_version, poll_minutes, patch_notes=patch_notes)
            if listing is not None:
                try:
                    client.update_listing(listing)
                except store_api.StoreRefused as exc:
                    # The version is in; only the page still shows the old text.
                    return f"submitted ({ext_version}, {state}), {LISTING_FAILED}: {exc.reason}"
        else:
            state = client.submit(packages[store], ext_version, poll_minutes)
        return f"submitted ({ext_version}, {state})"
    except store_api.StoreRefused as exc:
        return exc.status()
    except Exception as exc:
        return store_api.StoreRefused("transport", f"unexpected {type(exc).__name__}").status()


def submit_all(root, base=None, head="HEAD", files=None, stores=STORES, submit=False, poll_minutes=10, out_dir=None, transport=None, clock=None, sleep=None, env=None, escrow_dir=None, packager=None, out=print, patch_notes_plan=None):
    root = Path(root)
    transport = transport or store_api.urllib_transport
    clock = clock or time.time
    sleep = sleep or time.sleep
    env = os.environ if env is None else env
    decision = extension_change.decide(root, base=base, head=head, files=files)
    out_dir = Path(out_dir) if out_dir else root / "target" / "store-submit" / decision.ext_version
    statuses = {}
    if not decision.extension_release:
        for store in stores:
            statuses[store] = "skipped - app-only release (0 submits)"
            out(f"{store}: {statuses[store]}")
        out("store-submit: 0 store submits")
        write_status(out_dir, statuses)
        return 0, statuses

    store_docs = root / "docs" / "store"
    default_plan = store_docs / "patch-notes" / f"{decision.ext_version}.json"
    if not patch_notes_plan and default_plan.is_file():
        patch_notes_plan = default_plan
    listing = store_listing.Listing(root) if (store_docs / "listing").is_dir() else None
    problems = listing.problems() if listing else []
    if problems:
        for store in stores:
            statuses[store] = store_api.StoreRefused("listing", "; ".join(problems)).status()
            out(f"{store}: {statuses[store]}")
        write_status(out_dir, statuses)
        return 1, statuses

    patch_notes = None
    if patch_notes_plan:
        try:
            plan = store_api.load_patch_notes_plan(patch_notes_plan)
            patch_notes = store_api.validate_patch_notes_plan(plan, decision.ext_version, stores)
        except store_api.StoreRefused as exc:
            for store in stores:
                statuses[store] = exc.status()
                out(f"{store}: {statuses[store]}")
            write_status(out_dir, statuses)
            return 1, statuses

    packager = packager or load_packager()
    packages = {}
    build_error = None
    try:
        with contextlib.redirect_stdout(io.StringIO()):
            packager.build(root, out_dir)
        chromium = out_dir / f"udm-extension-chromium-{decision.ext_version}.zip"
        firefox = out_dir / f"udm-extension-firefox-{decision.ext_version}.xpi"
        source = out_dir / f"udm-extension-firefox-source-{decision.ext_version}.zip"
        packages = {"chrome": chromium, "edge": chromium, "amo": firefox, "amo-source": source}
    except Exception as exc:
        build_error = str(exc)
    for store in stores:
        if build_error is not None:
            statuses[store] = store_api.StoreRefused("package", build_error).status()
        else:
            statuses[store] = submit_one(store, decision.ext_version, packages, submit, poll_minutes, transport, clock, sleep, env, escrow_dir, patch_notes, listing)
        out(f"{store}: {statuses[store]}")
    write_status(out_dir, statuses)
    return (1 if any(x.startswith("refused") or LISTING_FAILED in x for x in statuses.values()) else 0), statuses


def write_status(out_dir, statuses):
    out_dir.mkdir(parents=True, exist_ok=True)
    path = out_dir / "store-status.json"
    path.write_text(json.dumps(statuses, ensure_ascii=False, indent=2, sort_keys=True) + "\n", encoding="utf-8", newline="\n")


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        sys.stdout.reconfigure(encoding="utf-8")
    except Exception:
        pass
    try:
        args = parse_ps_args(argv, {"Base": "", "Head": "HEAD", "Files": "", "Stores": "chrome,edge,amo", "Submit": False, "PollMinutes": 10, "Out": "", "PatchNotesPlan": ""}, usage=USAGE)
        root = repo_root()
        files = [x for x in args["Files"].split(";") if x] if args["Files"] else None
        stores = [x.strip() for x in args["Stores"].split(",") if x.strip()]
        unknown = [x for x in stores if x not in STORES]
        if unknown:
            raise RuntimeError("unknown store(s): " + ", ".join(unknown))
        base = args["Base"] or extension_change.default_base(root)
        out_dir = Path(args["Out"]) if args["Out"] else None
        code, _statuses = submit_all(root, base=base, head=args["Head"], files=files, stores=stores, submit=args["Submit"], poll_minutes=args["PollMinutes"], out_dir=out_dir, patch_notes_plan=args["PatchNotesPlan"] or None)
        return code
    except SystemExit:
        raise
    except Exception as exc:
        return exit_with_error(exc)


if __name__ == "__main__":
    raise SystemExit(main())
