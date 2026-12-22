#!/usr/bin/env python3
# Offline checks for the unified store submitter. No network, no real keys.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
import importlib.util
import json
import os
from pathlib import Path
import shutil
import sys
import tempfile
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parent))


def load_module(name, filename):
    path = Path(__file__).resolve().with_name(filename)
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


store_submit = load_module("store_submit", "store-submit.py")
store_api = load_module("store_api", "store_api.py")
packager = load_module("package_extension", "package-extension.py")
REPO = Path(__file__).resolve().parent.parent


class FakeClock:
    def __init__(self):
        self.now = 1000

    def time(self):
        return self.now

    def sleep(self, seconds):
        self.now += seconds


class FakeTransport:
    def __init__(self, ext_version):
        self.ext_version = ext_version
        self.log = []
        self.chrome_version = "0.0.1"
        self.edge_version = "0.0.1"
        self.amo_version = "0.0.1"
        self.chrome_pending = None
        self.chrome_auth_status = 200
        self.edge_status = None
        self.edge_exception = False
        self.never_finish = set()
        self.chrome_stage = "initial"
        self.edge_uploads = 0
        self.amo_uploads = 0
        self.amo_versions = None
        self.amo_validation_null = False
        self.amo_version_create_status = 201
        self.amo_preview_status = 201
        self.requests = []
        self.chrome_publish_state = "PENDING_REVIEW"
        self.chrome_submitted = "full"
        self.chrome_publish_probes = 0

    def chrome_submitted_status(self):
        shape = self.chrome_submitted
        if shape == "full":
            return {"state": "PENDING_REVIEW", "distributionChannels": [{"crxVersion": self.ext_version}]}
        if shape == "no-version":
            return {"state": "PENDING_REVIEW"}
        if shape == "other-version":
            return {"state": "PENDING_REVIEW", "distributionChannels": [{"crxVersion": "0.0.1"}]}
        if shape == "rejected":
            return {"state": "REJECTED", "distributionChannels": [{"crxVersion": self.ext_version}]}
        return {}

    def __call__(self, method, url, headers, data):
        self.log.append((method, url))
        self.requests.append((method, url, dict(headers or {}), data))
        if self.edge_exception and "api.addons.microsoftedge.microsoft.com" in url:
            raise ConnectionError("planted transport failure")
        if url == "https://oauth2.googleapis.com/token":
            if self.chrome_auth_status != 200:
                return self.chrome_auth_status, b"{}"
            return 200, json.dumps({"access_token": "fake-token"}).encode()
        if "chromewebstore.googleapis.com" in url and url.endswith(":fetchStatus"):
            if self.chrome_stage == "initial":
                published = {"distributionChannels": [{"crxVersion": self.chrome_version}]}
                submitted = {"distributionChannels": [{"crxVersion": self.chrome_pending}], "state": "PENDING_REVIEW"} if self.chrome_pending else {}
                return 200, json.dumps({"publishedItemRevisionStatus": published, "submittedItemRevisionStatus": submitted}).encode()
            if "chrome" in self.never_finish:
                return 200, json.dumps({"lastAsyncUploadState": "IN_PROGRESS", "submittedItemRevisionStatus": {}}).encode()
            if self.chrome_stage == "uploaded":
                return 200, json.dumps({"lastAsyncUploadState": "SUCCEEDED", "submittedItemRevisionStatus": {}}).encode()
            self.chrome_publish_probes += 1
            return 200, json.dumps({"submittedItemRevisionStatus": self.chrome_submitted_status()}).encode()
        if "chromewebstore.googleapis.com/upload" in url:
            self.chrome_stage = "uploaded"
            return 201, json.dumps({"uploadState": "IN_PROGRESS"}).encode()
        if "chromewebstore.googleapis.com" in url and url.endswith(":publish"):
            self.chrome_stage = "published"
            return 200, json.dumps({"state": self.chrome_publish_state}).encode() if self.chrome_publish_state else b"{}"
        if "api.addons.microsoftedge.microsoft.com" in url:
            if self.edge_status is not None:
                return self.edge_status, b"{}"
            if url.endswith("/operations/00000000-0000-0000-0000-000000000000"):
                return 404, b"{}"
            if url.endswith("/submissions/draft/package") and method == "POST":
                self.edge_uploads += 1
                return 202, json.dumps({"operationId": "upload-op"}).encode()
            if "/submissions/draft/package/operations/" in url:
                state = "InProgress" if "edge" in self.never_finish else "Succeeded"
                return 200, json.dumps({"status": state}).encode()
            if url.endswith("/submissions") and method == "POST":
                return 202, json.dumps({"operationId": "publish-op"}).encode()
            if "/submissions/operations/" in url:
                state = "InProgress" if "edge" in self.never_finish else "Succeeded"
                return 200, json.dumps({"status": state}).encode()
        if "getproductdetailsbycrxid" in url:
            return 200, json.dumps({"version": self.edge_version}).encode()
        if "addons.mozilla.org/api/v5/accounts/profile" in url:
            return 200, b"{}"
        if "/versions/?filter=all_with_unlisted" in url:
            versions = self.amo_versions if self.amo_versions is not None else [self.amo_version]
            return 200, json.dumps({"results": [{"version": v} for v in versions]}).encode()
        if url.endswith("/addons/upload/") and method == "POST":
            self.amo_uploads += 1
            return 201, json.dumps({"uuid": "upload-uuid"}).encode()
        if "/addons/upload/upload-uuid/" in url:
            processed = "amo" not in self.never_finish
            if self.amo_validation_null:
                return 200, json.dumps({"processed": True, "valid": False, "validation": None}).encode()
            return 200, json.dumps({"processed": processed, "valid": True}).encode()
        addon = f"/addons/addon/{store_api.DEFAULTS['AMO_ADDON_ID_OR_SLUG']}/"
        if url.endswith(addon):
            return 200, json.dumps({"previews": [{"id": 7}, {"id": 8}]}).encode()
        if addon + "previews/" in url:
            if self.amo_preview_status >= 300:
                return self.amo_preview_status, b"{}"
            return (204, b"") if method == "DELETE" else (201, json.dumps({"id": 100}).encode())
        if url.endswith(f"/addons/addon/{store_api.DEFAULTS['AMO_ADDON_ID_OR_SLUG']}/versions/") and method == "POST":
            if self.amo_version_create_status >= 300:
                return self.amo_version_create_status, b"{}"
            return self.amo_version_create_status, json.dumps({"id": 4242, "version": self.ext_version}).encode()
        if url.endswith(f"/addons/addon/{store_api.DEFAULTS['AMO_ADDON_ID_OR_SLUG']}/versions/4242/") and method == "PATCH":
            return 200, json.dumps({"id": 4242}).encode()
        return 404, b"{}"

    def upload_or_publish_calls(self):
        return [x for x in self.log if self.is_upload_or_publish(x[0], x[1])]

    @staticmethod
    def is_upload_or_publish(method, url):
        if method == "PATCH":
            return True
        if method != "POST":
            return False
        return (":upload" in url or ":publish" in url or url.endswith("/submissions/draft/package")
                or url.endswith("/submissions") or url.endswith("/addons/upload/") or "/versions/" in url and "addons.mozilla.org" in url)


def env_keys():
    return {
        "CWS_CLIENT_ID": "SECRET_MARKER_CHROME_ID",
        "CWS_CLIENT_SECRET": "SECRET_MARKER_CHROME_SECRET",
        "CWS_REFRESH_TOKEN": "SECRET_MARKER_CHROME_REFRESH",
        "EDGE_CLIENT_ID": "SECRET_MARKER_EDGE_CLIENT",
        "EDGE_API_KEY": "SECRET_MARKER_EDGE_KEY",
        "EDGE_PRODUCT_ID": "SECRET_MARKER_EDGE_PRODUCT",
        "AMO_API_KEY": "SECRET_MARKER_AMO_KEY",
        "AMO_API_SECRET": "SECRET_MARKER_AMO_SECRET",
    }


def fixture_root(tmp):
    root = Path(tmp) / "repo"
    root.mkdir()
    shutil.copytree(REPO / "extension", root / "extension")
    (root / "Cargo.toml").write_text('[workspace.package]\nversion = "9.9.9"\n', encoding="utf-8")
    return root


def ext_version(root):
    return json.loads((root / "extension" / "manifest.json").read_text(encoding="utf-8-sig"))["version"]


def run_submit(root, transport, submit=False, files=None, env=None, poll_minutes=1, packager_override=None, escrow_dir=None, stores=None, plan="auto"):
    lines = []
    clock = FakeClock()
    out_dir = Path(root) / "out" / ("submit" if submit else "dry")
    if plan == "auto":
        plan = write_plan(root, good_plan(ext_version(Path(root))), "auto-plan.json")
    extra = {} if plan is None else {"patch_notes_plan": plan}
    code, statuses = store_submit.submit_all(
        root, files=files or ["extension/background.js"], submit=submit, poll_minutes=poll_minutes,
        stores=stores or store_submit.STORES,
        out_dir=out_dir, transport=transport, clock=clock.time, sleep=clock.sleep,
        env=env_keys() if env is None else env, escrow_dir=escrow_dir or Path(root) / "missing-escrow",
        packager=packager_override, out=lines.append, **extra)
    return code, statuses, lines, out_dir


NOTES_EN = "Footer links to GitHub and GitLab on the popup and options pages."
NOTES_VI = "Liên kết GitHub và GitLab ở chân trang popup và trang tùy chọn."


def good_plan(version, stores=("chrome", "edge", "amo")):
    return {"extension": {"version": version, "previous_version": "0.0.1", "changed": True},
            "stores": list(stores),
            "patch_notes": {"version": version, "surface": "store-listing", "scope": "extension",
                            "en": NOTES_EN, "vi": NOTES_VI},
            "amo_pending_version": None, "amo_supersede_pending": False}


def write_plan(root, plan, name="plan.json"):
    path = Path(root) / name
    path.write_text(json.dumps(plan, ensure_ascii=False), encoding="utf-8")
    return path


def amo_client(transport, clock):
    keys = {"AMO_API_KEY": "SECRET_MARKER_AMO_KEY", "AMO_API_SECRET": "SECRET_MARKER_AMO_SECRET",
            "AMO_ADDON_ID_OR_SLUG": store_api.DEFAULTS["AMO_ADDON_ID_OR_SLUG"]}
    return store_api.AmoStore(keys, transport, clock.time, clock.sleep)


def chrome_client(transport, clock):
    keys = {"CWS_CLIENT_ID": "c", "CWS_CLIENT_SECRET": "s", "CWS_REFRESH_TOKEN": "r",
            "CWS_PUBLISHER_ID": store_api.DEFAULTS["CWS_PUBLISHER_ID"], "CWS_EXTENSION_ID": store_api.DEFAULTS["CWS_EXTENSION_ID"]}
    return store_api.ChromeStore(keys, transport, clock.time, clock.sleep)


def fake_packages(tmp):
    xpi = Path(tmp) / "udm-extension-firefox-1.2.3.xpi"
    source = Path(tmp) / "udm-extension-firefox-source-1.2.3.zip"
    chromium = Path(tmp) / "udm-extension-chromium-1.2.3.zip"
    for path in (xpi, source, chromium):
        path.write_bytes(b"PK fake " + path.name.encode())
    return xpi, source, chromium


def assert_true(condition, message):
    if not condition:
        raise RuntimeError(message)


def case_app_only():
    with tempfile.TemporaryDirectory() as tmp:
        root = fixture_root(tmp)
        transport = FakeTransport(ext_version(root))
        class ExplodingEnv:
            def get(self, name):
                raise AssertionError("keys were loaded")
        lines = []
        clock = FakeClock()
        code, statuses = store_submit.submit_all(root, files=["crates/core/src/lib.rs"], out_dir=root / "out", transport=transport, clock=clock.time, sleep=clock.sleep, env=ExplodingEnv(), escrow_dir=root / "none", out=lines.append)
        assert_true(code == 0, "app-only did not exit 0")
        assert_true(len([x for x in lines if x.endswith("skipped - app-only release (0 submits)")]) == 3, "app-only did not print 3 skipped lines")
        assert_true("store-submit: 0 store submits" in lines, "app-only summary missing")
        assert_true(not transport.log, "app-only made network calls")


def case_dry_run_ready():
    with tempfile.TemporaryDirectory() as tmp:
        root = fixture_root(tmp)
        transport = FakeTransport(ext_version(root))
        code, statuses, lines, out_dir = run_submit(root, transport)
        assert_true(code == 0, f"dry run failed: {lines}")
        assert_true(all(statuses[s].startswith("dry-run-ready") for s in ("chrome", "edge", "amo")), f"not all dry-run-ready: {statuses}")
        assert_true(not transport.upload_or_publish_calls(), "dry run hit upload/publish")
        version = ext_version(root)
        chromium = out_dir / f"udm-extension-chromium-{version}.zip"
        with zipfile.ZipFile(chromium) as archive:
            manifest = json.loads(archive.read("manifest.json").decode("utf-8-sig"))
        assert_true(manifest.get("version") == version, "chromium zip manifest version != extension version")
        xpi = out_dir / f"udm-extension-firefox-{version}.xpi"
        with zipfile.ZipFile(xpi) as archive:
            fx_manifest = json.loads(archive.read("manifest.json").decode("utf-8-sig"))
        gecko = ((fx_manifest.get("browser_specific_settings") or {}).get("gecko") or {}).get("id")
        assert_true(gecko == store_api.DEFAULTS["AMO_ADDON_ID_OR_SLUG"], "xpi gecko id != AMO add-on id default")


def case_version_compare():
    with tempfile.TemporaryDirectory() as tmp:
        root = fixture_root(tmp)
        ext = ext_version(root)
        transport = FakeTransport(ext)
        transport.chrome_version = ext
        code, statuses, lines, _out = run_submit(root, transport)
        assert_true(statuses["chrome"].startswith("already-current"), "equal Chrome version was not already-current")
        transport = FakeTransport(ext)
        transport.edge_version = "999.0.0"
        code, statuses, lines, _out = run_submit(root, transport)
        assert_true(code == 1 and "stale: store has 999.0.0" in statuses["edge"] and statuses["edge"].startswith("refused [package]"), "higher Edge version was not stale-refused")
        transport = FakeTransport(ext)
        transport.chrome_pending = ext
        code, statuses, lines, _out = run_submit(root, transport)
        assert_true("already-current" in statuses["chrome"] and "pending review" in statuses["chrome"], "pending Chrome submission was not already-current")
        transport = FakeTransport(ext)
        transport.amo_versions = ["0.0.1", "999.0.0"]
        code, statuses, lines, _out = run_submit(root, transport)
        assert_true(code == 1 and statuses["amo"].startswith("refused [package]") and "stale: store has 999.0.0" in statuses["amo"], f"oldest-first AMO versions were not numeric-max compared: {statuses['amo']}")


def case_escrow_unreadable():
    with tempfile.TemporaryDirectory() as tmp:
        root = fixture_root(tmp)
        escrow = Path(root) / "escrow"
        escrow.mkdir()
        (escrow / "chrome.json.dpapi").mkdir()
        env = env_keys()
        for key in ("CWS_CLIENT_ID", "CWS_CLIENT_SECRET", "CWS_REFRESH_TOKEN"):
            env.pop(key)
        transport = FakeTransport(ext_version(root))
        code, statuses, lines, _out = run_submit(root, transport, env=env, escrow_dir=escrow)
        status = statuses["chrome"]
        assert_true(status.startswith("refused [auth]"), f"unreadable escrow was not auth-refused: {status}")
        assert_true("CWS_CLIENT_ID" in status, "missing env key name was not named")
        assert_true("not found" not in status, f"directory escrow was misreported as not found: {status}")
        assert_true("access denied" in status or "unreadable" in status, f"no access denied/unreadable reason: {status}")


def case_env_complete_escrow_untouched():
    with tempfile.TemporaryDirectory() as tmp:
        root = fixture_root(tmp)
        escrow = Path(root) / "escrow"
        escrow.mkdir()
        (escrow / "chrome.json.dpapi").mkdir()
        env = env_keys()
        env["CWS_PUBLISHER_ID"] = "SECRET_MARKER_PUBLISHER"
        env["CWS_EXTENSION_ID"] = "SECRET_MARKER_ITEM"
        transport = FakeTransport(ext_version(root))
        code, statuses, lines, _out = run_submit(root, transport, env=env, escrow_dir=escrow)
        assert_true(statuses["chrome"].startswith("dry-run-ready"), f"env-complete chrome was not dry-run-ready: {statuses['chrome']}")


def case_amo_validation_null():
    with tempfile.TemporaryDirectory() as tmp:
        root = fixture_root(tmp)
        transport = FakeTransport(ext_version(root))
        transport.amo_validation_null = True
        code, statuses, lines, _out = run_submit(root, transport, submit=True)
        assert_true(code == 1 and statuses["amo"].startswith("refused [package]"), f"validation null was not package-refused: {statuses.get('amo')}")


def case_amo_version_create_rejected():
    with tempfile.TemporaryDirectory() as tmp:
        root = fixture_root(tmp)
        transport = FakeTransport(ext_version(root))
        transport.amo_version_create_status = 400
        code, statuses, lines, _out = run_submit(root, transport, submit=True)
        assert_true(code == 1 and statuses["amo"].startswith("refused [package]"), f"AMO version-create 400 was not package-refused: {statuses.get('amo')}")


def case_chrome_auth_failure():
    with tempfile.TemporaryDirectory() as tmp:
        root = fixture_root(tmp)
        transport = FakeTransport(ext_version(root))
        transport.chrome_auth_status = 401
        code, statuses, lines, _out = run_submit(root, transport)
        assert_true(code == 1, "Chrome auth failure did not exit 1")
        assert_true(statuses["chrome"].startswith("refused [auth]"), "Chrome was not auth-refused")
        assert_true(statuses["edge"].startswith("dry-run-ready") and statuses["amo"].startswith("dry-run-ready"), "other stores did not continue")
        assert_true(len(lines) == 3, f"expected exactly three status lines: {lines}")


def case_edge_quota_and_transport():
    with tempfile.TemporaryDirectory() as tmp:
        root = fixture_root(tmp)
        transport = FakeTransport(ext_version(root))
        transport.edge_status = 429
        code, statuses, lines, _out = run_submit(root, transport)
        assert_true(statuses["edge"].startswith("refused [quota]"), "Edge 429 was not quota-refused")
        transport = FakeTransport(ext_version(root))
        transport.edge_exception = True
        code, statuses, lines, _out = run_submit(root, transport)
        assert_true(statuses["edge"].startswith("refused [transport]"), "Edge transport exception was not transport-refused")


def case_submit_happy():
    with tempfile.TemporaryDirectory() as tmp:
        root = fixture_root(tmp)
        transport = FakeTransport(ext_version(root))
        code, statuses, lines, _out = run_submit(root, transport, submit=True)
        assert_true(code == 0, f"submit failed: {lines}")
        assert_true(all(statuses[s].startswith("submitted") for s in statuses), f"not all submitted: {statuses}")
        chrome = [x for x in transport.log if "googleapis.com" in x[1]]
        assert_true("oauth2.googleapis.com/token" in chrome[0][1] and ":fetchStatus" in chrome[1][1], "Chrome did not auth then read version")
        assert_true(":upload" in chrome[2][1] and ":fetchStatus" in chrome[3][1] and ":publish" in chrome[4][1] and ":fetchStatus" in chrome[5][1], f"Chrome call order wrong: {chrome}")
        edge = [x for x in transport.log if "microsoftedge" in x[1]]
        assert_true("operations/00000000" in edge[0][1] and "getproductdetails" in edge[1][1] and edge[2][1].endswith("/draft/package") and "/draft/package/operations/" in edge[3][1] and edge[4][1].endswith("/submissions") and "/submissions/operations/" in edge[5][1], f"Edge call order wrong: {edge}")
        amo = [x for x in transport.log if "addons.mozilla.org" in x[1]]
        assert_true("accounts/profile" in amo[0][1] and "versions/?filter" in amo[1][1] and amo[2][1].endswith("/addons/upload/") and "/addons/upload/upload-uuid/" in amo[3][1] and "/versions/" in amo[4][1], f"AMO call order wrong: {amo}")


def case_submit_timeout():
    with tempfile.TemporaryDirectory() as tmp:
        root = fixture_root(tmp)
        transport = FakeTransport(ext_version(root))
        transport.never_finish.add("edge")
        real_time = __import__("time")
        real_sleeps = []
        original_sleep = real_time.sleep
        real_time.sleep = real_sleeps.append
        try:
            code, statuses, lines, _out = run_submit(root, transport, submit=True, poll_minutes=1)
        finally:
            real_time.sleep = original_sleep
        assert_true(code == 1 and statuses["edge"].startswith("refused [review]") and "timed out after 1 min" in statuses["edge"], f"Edge did not time out as review: {statuses}")
        assert_true(not real_sleeps, f"fake clock did not prevent real sleeping: {real_sleeps}")


def case_missing_keys_no_secret_leak():
    with tempfile.TemporaryDirectory() as tmp:
        root = fixture_root(tmp)
        env = env_keys()
        for key in ("CWS_CLIENT_ID", "CWS_CLIENT_SECRET", "CWS_REFRESH_TOKEN"):
            env.pop(key)
        transport = FakeTransport(ext_version(root))
        code, statuses, lines, out_dir = run_submit(root, transport, env=env)
        text = "\n".join(lines) + (out_dir / "store-status.json").read_text(encoding="utf-8")
        assert_true(statuses["chrome"].startswith("refused [auth]"), "missing Chrome keys were not auth-refused")
        assert_true("CWS_CLIENT_ID" in text and "CWS_CLIENT_SECRET" in text and "CWS_REFRESH_TOKEN" in text, "missing env key names were not named")
        assert_true("SECRET_MARKER" not in text, "a secret marker leaked into output or JSON")


def case_no_submit_never_uploads():
    with tempfile.TemporaryDirectory() as tmp:
        root = fixture_root(tmp)
        transport = FakeTransport(ext_version(root))
        code, statuses, lines, _out = run_submit(root, transport, submit=False)
        assert_true(code == 0, "dry run failed")
        assert_true(not transport.upload_or_publish_calls(), f"dry run called upload/publish: {transport.upload_or_publish_calls()}")


def corrupt_amo_packager(real):
    class Wrapper:
        @staticmethod
        def build(root, out):
            result = real.build(root, out)
            version = ext_version(root)
            xpi = Path(out) / f"udm-extension-firefox-{version}.xpi"
            with zipfile.ZipFile(xpi) as archive:
                files = {name: archive.read(name) for name in archive.namelist()}
            manifest = json.loads(files["manifest.json"].decode("utf-8"))
            manifest["version"] = "0.0.1"
            files["manifest.json"] = json.dumps(manifest).encode("utf-8")
            with zipfile.ZipFile(xpi, "w") as archive:
                for name, data in files.items():
                    archive.writestr(name, data)
            return result
    return Wrapper


def case_package_validation():
    with tempfile.TemporaryDirectory() as tmp:
        root = fixture_root(tmp)
        transport = FakeTransport(ext_version(root))
        code, statuses, lines, _out = run_submit(root, transport, packager_override=corrupt_amo_packager(packager))
        assert_true(code == 1, "bad package did not exit 1")
        assert_true(statuses["amo"].startswith("refused [package]") and "manifest version" in statuses["amo"], f"AMO package was not refused: {statuses}")
        assert_true(statuses["chrome"].startswith("dry-run-ready") and statuses["edge"].startswith("dry-run-ready"), "package refusal stopped the other stores")


def case_workflow_stores_input():
    workflow = (REPO / ".github" / "workflows" / "store-submit.yml").read_text(encoding="utf-8")
    assert_true("stores:" in workflow, "workflow has no stores input")
    assert_true("default: chrome,edge" in workflow, "stores default is not the safe chrome,edge")
    assert_true('-Stores "$STORES_INPUT"' in workflow, "workflow does not pass -Stores")
    assert_true("chrome|edge|amo" in workflow, "workflow does not validate store names")


def case_sanitized_google_error():
    secret_like = "SECRET_MARKER_" + "A" * 48
    body = json.dumps({"error": "invalid_client",
                       "error_description": f"Client authentication failed {secret_like}"}).encode()
    def transport(method, url, headers, data):
        return 400, body
    try:
        store_api.request(transport, "POST", "https://oauth2.googleapis.com/token", {}, b"")
        raise RuntimeError("400 did not refuse")
    except store_api.StoreRefused as exc:
        status = exc.status()
    assert_true("HTTP 400" in status and "invalid_client" in status, f"sanitized error missing: {status}")
    assert_true("SECRET_MARKER" not in status, f"secret-shaped string leaked: {status}")
    nested = json.dumps({"error": {"status": "INVALID_ARGUMENT", "message": "bad item"}}).encode()
    detail = store_api.sanitized_store_error(nested)
    assert_true(detail == "INVALID_ARGUMENT - bad item", f"nested error shape wrong: {detail}")
    assert_true(store_api.sanitized_store_error(b"not json") == "", "non-JSON body must yield no detail")


def case_stores_subset_never_touches_amo():
    with tempfile.TemporaryDirectory() as tmp:
        root = fixture_root(tmp)
        transport = FakeTransport(ext_version(root))
        code, statuses, lines, _out = run_submit(root, transport, submit=True, stores=["chrome", "edge"])
        assert_true(code == 0, f"chrome,edge submit failed: {lines}")
        assert_true(sorted(statuses) == ["chrome", "edge"], f"amo leaked into statuses: {statuses}")
        assert_true(not any("addons.mozilla.org" in url for _m, url in transport.log),
                    f"amo endpoint touched: {transport.log}")


def case_edge_operation_id_from_location_header():
    def transport(method, url, headers, data):
        return 202, b"", {"Location": "https://api.addons.microsoftedge.microsoft.com/v1/products/p/submissions/operations/op-123"}
    data, status, _body = store_api.request(transport, "POST", "https://example.invalid/submissions", {}, b"{}")
    assert_true(status == 202, "202 not accepted")
    edge = store_api.EdgeStore({"EDGE_API_KEY": "k", "EDGE_CLIENT_ID": "c", "EDGE_PRODUCT_ID": "p", "EDGE_CRX_ID": "x"},
                               transport)
    assert_true(edge._operation(data, _body) == "op-123",
                f"operation id not read from Location header: {data}")


def expect_refused(action, cls):
    try:
        action()
    except store_api.StoreRefused as exc:
        assert_true(exc.cls == cls, f"expected refused [{cls}], got {exc.status()}")
        return exc
    raise RuntimeError(f"expected refused [{cls}], call succeeded")


def case_amo_release_notes_payload():
    with tempfile.TemporaryDirectory() as tmp:
        xpi, source, _chromium = fake_packages(tmp)
        transport = FakeTransport("1.2.3")
        notes = good_plan("1.2.3")["patch_notes"]
        state = amo_client(transport, FakeClock()).submit(xpi, source, "1.2.3", 1, patch_notes=notes)
        creates = [r for r in transport.requests if r[0] == "POST" and r[1].endswith("/versions/")]
        assert_true(len(creates) == 1, f"expected one AMO version-create: {transport.log}")
        _method, _url, headers, data = creates[0]
        assert_true(headers.get("Content-Type") == "application/json", f"version-create is not JSON: {headers.get('Content-Type')}")
        payload = json.loads(data.decode("utf-8"))
        assert_true(payload == {"upload": "upload-uuid", "release_notes": {"en-US": NOTES_EN, "vi": NOTES_VI}},
                    f"version-create payload wrong: {payload}")
        patches = [r for r in transport.requests if r[0] == "PATCH"]
        assert_true(len(patches) == 1 and patches[0][1].endswith("/versions/4242/"), f"source PATCH missing: {transport.log}")
        assert_true(b'name="source"' in patches[0][3] and source.name.encode() in patches[0][3], "source archive not in PATCH body")
        assert_true(state == "listed", f"AMO submit state wrong: {state}")


def case_amo_notes_refused_before_upload():
    base = good_plan("1.2.3")["patch_notes"]
    variants = [
        ("missing", None),
        ("empty en", dict(base, en="")),
        ("placeholder vi", dict(base, vi="TODO viết ghi chú phát hành")),
        ("wrong version", dict(base, version="1.2.2")),
    ]
    with tempfile.TemporaryDirectory() as tmp:
        xpi, source, _chromium = fake_packages(tmp)
        for name, notes in variants:
            transport = FakeTransport("1.2.3")
            client = amo_client(transport, FakeClock())
            exc = expect_refused(lambda: client.submit(xpi, source, "1.2.3", 1, patch_notes=notes), "notes")
            assert_true(isinstance(exc, store_api.PatchNotesRefused), f"{name}: not the named PatchNotesRefused error")
            assert_true(transport.requests == [], f"{name}: HTTP requests made before refusal: {transport.log}")


def case_chrome_pending_review_is_success():
    with tempfile.TemporaryDirectory() as tmp:
        _xpi, _source, chromium = fake_packages(tmp)
        for shape in ("no-version", "full"):
            transport = FakeTransport("1.2.3")
            transport.chrome_submitted = shape
            clock = FakeClock()
            started = clock.now
            state = chrome_client(transport, clock).submit(chromium, "1.2.3", 10)
            assert_true(state == "PENDING_REVIEW", f"{shape}: state {state}")
            assert_true(transport.chrome_publish_probes == 1, f"{shape}: {transport.chrome_publish_probes} publish probes, expected 1")
            assert_true(clock.now - started < 60, f"{shape}: burned {clock.now - started}s of fake poll time")


def case_chrome_negatives_stay_failure():
    with tempfile.TemporaryDirectory() as tmp:
        _xpi, _source, chromium = fake_packages(tmp)
        def run(shape, publish_state="PENDING_REVIEW"):
            transport = FakeTransport("1.2.3")
            transport.chrome_submitted = shape
            transport.chrome_publish_state = publish_state
            exc = expect_refused(lambda: chrome_client(transport, FakeClock()).submit(chromium, "1.2.3", 10), "review")
            return exc.reason, transport.chrome_publish_probes
        reason, _probes = run("empty")
        assert_true("timed out after 10 min" in reason, f"empty submitted did not time out: {reason}")
        assert_true("last state PENDING_REVIEW" not in reason and "unset" in reason, f"timeout reason invents a state: {reason}")
        reason, _probes = run("other-version")
        assert_true("timed out after 10 min" in reason, f"other-version revision was accepted: {reason}")
        reason, _probes = run("no-version", publish_state=None)
        assert_true("timed out after 10 min" in reason, f"unacknowledged publish was accepted: {reason}")
        reason, probes = run("rejected")
        assert_true("rejected" in reason and probes == 1, f"rejected state not prompt failure: {reason} after {probes} probes")
        reason, probes = run("empty", publish_state="REJECTED")
        assert_true("rejected" in reason and probes == 0, f"rejected publish response not prompt failure: {reason} after {probes} probes")


def case_patch_notes_plan_validation():
    with tempfile.TemporaryDirectory() as tmp:
        root = fixture_root(tmp)
        ext = ext_version(root)
        transport = FakeTransport(ext)
        code, statuses, lines, _out = run_submit(root, transport, plan=write_plan(root, good_plan(ext)))
        assert_true(code == 0 and all(statuses[s].startswith("dry-run-ready") for s in statuses), f"good plan not accepted: {statuses}")
        bad = good_plan(ext)
        bad["patch_notes"]["en"] = "TODO: write the patch notes"
        wrong = good_plan(ext)
        wrong["extension"]["version"] = wrong["patch_notes"]["version"] = "0.0.2"
        narrow = good_plan(ext, stores=("chrome", "edge"))
        for label, plan, submit in (("placeholder", bad, False), ("placeholder submit", bad, True),
                                    ("wrong version", wrong, False), ("store outside plan", narrow, False)):
            transport = FakeTransport(ext)
            code, statuses, lines, _out = run_submit(root, transport, submit=submit, plan=write_plan(root, plan, "bad.json"))
            assert_true(code == 1 and all(statuses[s].startswith("refused [notes]") for s in statuses), f"{label}: plan not refused: {statuses}")
            assert_true(not transport.log, f"{label}: network touched before plan refusal: {transport.log}")
        transport = FakeTransport(ext)
        code, statuses, lines, _out = run_submit(root, transport, plan=None)
        assert_true(code == 1 and statuses["amo"].startswith("refused [notes]"), f"amo without plan not refused: {statuses}")
        assert_true(statuses["chrome"].startswith("dry-run-ready") and statuses["edge"].startswith("dry-run-ready"), f"chrome/edge blocked by missing plan: {statuses}")
        assert_true(not any("addons.mozilla.org" in url for _m, url in transport.log), f"amo touched without plan: {transport.log}")


def case_workflow_patch_notes_plan_input():
    workflow = (REPO / ".github" / "workflows" / "store-submit.yml").read_text(encoding="utf-8")
    assert_true("patch_notes_plan:" in workflow, "workflow has no patch_notes_plan input")
    assert_true("PATCH_NOTES_PLAN_INPUT: ${{ inputs.patch_notes_plan }}" in workflow, "plan input not passed via env")
    assert_true('-PatchNotesPlan "$PATCH_NOTES_PLAN_INPUT"' in workflow, "workflow does not pass -PatchNotesPlan")
    assert_true("-PatchNotesPlan" in store_submit.USAGE, "store-submit.py usage does not document -PatchNotesPlan")


def case_amo_page_follows_the_listing():
    with tempfile.TemporaryDirectory() as tmp:
        root = fixture_root(tmp)
        shutil.copytree(REPO / "docs" / "store", root / "docs" / "store")
        ext = ext_version(root)
        transport = FakeTransport(ext)
        code, statuses, _lines, _out = run_submit(root, transport, submit=True, stores=["amo"], plan=None)
        assert_true(code == 0 and statuses["amo"] == f"submitted ({ext}, listed)", f"notes named after the version not used: {statuses}")
        edits = [r for r in transport.requests if r[0] == "PATCH" and r[1].endswith(f"{store_api.DEFAULTS['AMO_ADDON_ID_OR_SLUG']}/")]
        page = json.loads(edits[0][3].decode("utf-8"))
        assert_true(sorted(page) == ["description", "summary"] and sorted(page["description"]) == ["en-US", "vi"], f"page edit wrong: {sorted(page)}")
        assert_true("download bar" not in page["description"]["en-US"] and "{" not in page["description"]["en-US"], "Firefox text carries Chromium lines or a blank field")
        previews = [(method, url.rsplit("previews/", 1)[1]) for method, url in transport.log if "previews/" in url]
        pictures = len(store_submit.store_listing.Listing(root).info["pictures"])
        assert_true(previews == [("POST", ""), ("PATCH", "100/")] * pictures + [("DELETE", "7/"), ("DELETE", "8/")], f"picture order wrong: {previews}")
        transport = FakeTransport(ext)
        transport.amo_preview_status = 400
        code, statuses, _lines, _out = run_submit(root, transport, submit=True, stores=["amo"], plan=None)
        assert_true(code == 1 and statuses["amo"].startswith("submitted") and "page not fully updated" in statuses["amo"], f"half-updated page hidden: {statuses}")
        assert_true(not any(method == "DELETE" for method, _url in transport.log), "old pictures deleted without new ones")


def case_incomplete_listing_is_refused():
    with tempfile.TemporaryDirectory() as tmp:
        root = fixture_root(tmp)
        shutil.copytree(REPO / "docs" / "store", root / "docs" / "store")
        for name in ("manifest.json", "manifest.firefox.json"):
            path = root / "extension" / name
            path.write_text(json.dumps(dict(json.loads(path.read_text(encoding="utf-8")), version="99.0.0")), encoding="utf-8")
        listing = store_submit.store_listing.Listing(root)
        assert_true("notes for 99.0.0" in listing.problems()[0], f"missing notes not named: {listing.problems()}")
        write_plan(root / "docs" / "store" / "patch-notes", good_plan("99.0.0"), "99.0.0.json")
        found = " | ".join(listing.problems())
        for part in ("news.js", "reviewed for", "pictures were made for"):
            assert_true(part in found, f"{part} not reported: {found}")
        transport = FakeTransport("99.0.0")
        code, statuses, _lines, _out = run_submit(root, transport, submit=True)
        assert_true(code == 1 and all(x.startswith("refused [listing]") for x in statuses.values()), f"incomplete listing submitted: {statuses}")
        assert_true(not transport.log, f"network touched: {transport.log}")


def main():
    cases = [
        ("app-only zero network", case_app_only),
        ("dry run ready", case_dry_run_ready),
        ("version compare", case_version_compare),
        ("escrow unreadable not not-found", case_escrow_unreadable),
        ("env complete escrow untouched", case_env_complete_escrow_untouched),
        ("amo validation null no crash", case_amo_validation_null),
        ("amo version-create 400 refused", case_amo_version_create_rejected),
        ("chrome auth failure isolated", case_chrome_auth_failure),
        ("edge quota and transport", case_edge_quota_and_transport),
        ("submit happy path", case_submit_happy),
        ("submit bounded timeout", case_submit_timeout),
        ("missing keys no secret leak", case_missing_keys_no_secret_leak),
        ("dry run never uploads", case_no_submit_never_uploads),
        ("package validation isolated", case_package_validation),
        ("workflow stores input safe default", case_workflow_stores_input),
        ("sanitized google error surfaced", case_sanitized_google_error),
        ("stores subset never touches amo", case_stores_subset_never_touches_amo),
        ("edge operation id from location header", case_edge_operation_id_from_location_header),
        ("T1 amo release_notes payload", case_amo_release_notes_payload),
        ("T2 amo notes refused before upload", case_amo_notes_refused_before_upload),
        ("T3 chrome pending review is success", case_chrome_pending_review_is_success),
        ("T4 chrome negatives stay failure", case_chrome_negatives_stay_failure),
        ("T5 patch notes plan validation", case_patch_notes_plan_validation),
        ("AMO page follows the listing", case_amo_page_follows_the_listing),
        ("incomplete listing refused", case_incomplete_listing_is_refused),
        ("T5 workflow patch notes plan input", case_workflow_patch_notes_plan_input),
    ]
    passed = 0
    for name, case in cases:
        try:
            case()
            passed += 1
            print(f"ok - {name}")
        except Exception as exc:
            print(f"FAIL - {name}: {exc}")
    print(f"test-store-submit: {passed}/{len(cases)} passed")
    return 1 if passed != len(cases) else 0


if __name__ == "__main__":
    raise SystemExit(main())
