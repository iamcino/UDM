# Store API clients and credential loading for the unified extension submitter.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
import base64
import ctypes
import hashlib
import hmac
import json
import os
from pathlib import Path
import re
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid

CHROME_ENV = ("CWS_CLIENT_ID", "CWS_CLIENT_SECRET", "CWS_REFRESH_TOKEN", "CWS_PUBLISHER_ID", "CWS_EXTENSION_ID")
EDGE_ENV = ("EDGE_CLIENT_ID", "EDGE_API_KEY", "EDGE_PRODUCT_ID")
AMO_ENV = ("AMO_API_KEY", "AMO_API_SECRET", "AMO_ADDON_ID_OR_SLUG")

DEFAULTS = {
    "CWS_PUBLISHER_ID": "68316422-7b95-43ac-9a7d-a0325fe06f9e",
    "CWS_EXTENSION_ID": "alcngbbggbcbjkbhlmampinlcioihcmm",
    "EDGE_CRX_ID": "icddgiofbkoggmmpbjobhhlgkklhdneh",
    "AMO_ADDON_ID_OR_SLUG": "udm-integration@cino.pw",
}

KEY_SPECS = {
    "chrome": {
        "env": CHROME_ENV,
        "file": "chrome.json.dpapi",
        "fields": {"CWS_CLIENT_ID": "client_id", "CWS_CLIENT_SECRET": "client_secret", "CWS_REFRESH_TOKEN": "refresh_token", "CWS_PUBLISHER_ID": "publisher_id", "CWS_EXTENSION_ID": "item_id"},
    },
    "edge": {
        "env": EDGE_ENV,
        "file": "edge.json.dpapi",
        "fields": {"EDGE_CLIENT_ID": "client_id", "EDGE_API_KEY": "api_key", "EDGE_PRODUCT_ID": "product_guid"},
    },
    "amo": {
        "env": AMO_ENV,
        "file": "amo.json.dpapi",
        "fields": {"AMO_API_KEY": "issuer", "AMO_API_SECRET": "secret", "AMO_ADDON_ID_OR_SLUG": "addon_id"},
    },
}


class StoreRefused(RuntimeError):
    def __init__(self, cls, reason):
        super().__init__(reason)
        self.cls = cls
        self.reason = reason

    def status(self):
        return f"refused [{self.cls}] {self.reason}"


class PatchNotesRefused(StoreRefused):
    def __init__(self, reason):
        super().__init__("notes", f"patch notes refused: {reason}")


# Patch-notes plan rules ported from the orch gate tools/extension_patch_notes.py
# (owner rule 2026-12-15): extension version change -> EN+VI notes on the store
# listing, extension scope only, riding the same submit.
PLAN_STORES = ("chrome", "edge", "amo")
_PLAN_VERSION_RE = re.compile(r"^\d+(\.\d+){1,3}$")
_PLACEHOLDER_RE = re.compile(r"\b(todo|tbd|lorem ipsum|placeholder)\b", re.IGNORECASE)


def _plan_version(value, field):
    text = str(value or "").strip()
    if not _PLAN_VERSION_RE.match(text):
        raise PatchNotesRefused(f"{field} {text!r} is not a dotted numeric version")
    return text


def amo_release_notes(notes, ext_version):
    """AMO release_notes {"en-US", "vi"} for ext_version, or PatchNotesRefused."""
    if not isinstance(notes, dict) or not notes:
        raise PatchNotesRefused(f"extension {ext_version} has no patch notes; AMO submit carries EN+VI release notes "
                                "from the patch-notes plan (store-submit.py -PatchNotesPlan <plan.json>)")
    version = _plan_version(notes.get("version"), "patch_notes.version")
    if version != ext_version:
        raise PatchNotesRefused(f"patch notes are for {version} but the extension being submitted is {ext_version}")
    texts = {}
    for lang, locale in (("en", "en-US"), ("vi", "vi")):
        text = str(notes.get(lang) or "").strip()
        if len(text) < 10:
            raise PatchNotesRefused(f"patch_notes.{lang} is missing or too short; extension patch notes are required "
                                    "in English and Vietnamese on the store listing")
        if _PLACEHOLDER_RE.search(text):
            raise PatchNotesRefused(f"patch_notes.{lang} still contains a placeholder")
        texts[locale] = text
    return texts


def load_patch_notes_plan(path):
    path = Path(path)
    try:
        return json.loads(path.read_text(encoding="utf-8-sig"))
    except (OSError, ValueError) as exc:
        raise PatchNotesRefused(f"plan {path.name} is unreadable ({type(exc).__name__})") from None


def validate_patch_notes_plan(plan, ext_version, stores):
    """Orch gate rules plus: plan version == submitted version, run stores named in the plan."""
    if not isinstance(plan, dict) or not isinstance(plan.get("extension") or {}, dict):
        raise PatchNotesRefused("plan must be a JSON object with an extension object")
    ext = plan.get("extension") or {}
    version = _plan_version(ext.get("version"), "extension.version")
    if version != ext_version:
        raise PatchNotesRefused(f"plan extension.version {version} != extension version being submitted {ext_version}")
    previous = ext.get("previous_version")
    if previous is not None:
        previous = _plan_version(previous, "extension.previous_version")
    plan_stores = [str(x).strip().lower() for x in (plan.get("stores") or []) if str(x).strip()]
    unknown = [x for x in plan_stores if x not in PLAN_STORES]
    if unknown:
        raise PatchNotesRefused(f"unknown store(s) {unknown}; known stores are {list(PLAN_STORES)}")
    if not ext.get("changed") or previous == version:
        raise PatchNotesRefused(f"extension version {version} is unchanged; an unchanged extension is not resubmitted")
    missing = [x for x in stores if x not in plan_stores]
    if missing:
        raise PatchNotesRefused(f"store(s) {missing} are not named in the plan stores {plan_stores}")
    notes = plan.get("patch_notes") or {}
    amo_release_notes(notes, version)
    if str(notes.get("surface") or "").strip() != "store-listing":
        raise PatchNotesRefused("patch notes surface must be 'store-listing'")
    if str(notes.get("scope") or "").strip() != "extension":
        raise PatchNotesRefused("patch notes scope must be 'extension'; the app changelog does not substitute")
    if notes.get("includes_app_changelog"):
        raise PatchNotesRefused("patch notes must describe extension changes only, not carry the app changelog")
    if "amo" in plan_stores and plan.get("amo_pending_version") is not None:
        pending = _plan_version(plan.get("amo_pending_version"), "amo_pending_version")
        if pending != version and not plan.get("amo_supersede_pending"):
            raise PatchNotesRefused(f"AMO {pending} is still pending review; submitting {version} supersedes it. "
                                    "Declare amo_supersede_pending=true only when that supersede is intended")
    return notes


def urllib_transport(method, url, headers, data):
    request = urllib.request.Request(url, data=data, headers=dict(headers or {}), method=method)
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            return response.status, response.read(), dict(response.headers.items())
    except urllib.error.HTTPError as exc:
        return exc.code, exc.read(), dict(exc.headers.items()) if exc.headers else {}
    except (urllib.error.URLError, TimeoutError, OSError) as exc:
        raise StoreRefused("transport", f"transport error: {type(exc).__name__}") from None


def json_bytes(body):
    return json.loads(body.decode("utf-8")) if body else {}


def sanitized_store_error(body):
    """Best-effort safe error detail from a store error body.

    Only known error-code/message fields survive, length-capped, with long
    opaque strings (token-shaped) redacted. Never returns raw body text.
    """
    try:
        data = json.loads(body.decode("utf-8")) if body else {}
    except (ValueError, UnicodeDecodeError, AttributeError):
        return ""
    if not isinstance(data, dict):
        return ""
    parts = []
    error = data.get("error")
    if isinstance(error, str) and error:
        parts.append(error)
        description = data.get("error_description")
        if isinstance(description, str) and description:
            parts.append(description)
    elif isinstance(error, dict):
        for field in ("status", "message"):
            value = error.get(field)
            if isinstance(value, str) and value:
                parts.append(value)
    if not parts:
        for field in ("errorCode", "message", "detail"):
            value = data.get(field)
            if isinstance(value, str) and value:
                parts.append(value)
                break
    detail = " - ".join(parts)
    detail = " ".join(
        "[redacted]" if len(word) >= 40 and all(c.isalnum() or c in "_-." for c in word) else word
        for word in detail.split()
    )
    return detail[:300]


def request(transport, method, url, headers=None, data=None, upload=False):
    try:
        result = transport(method, url, dict(headers or {}), data)
        status, body = result[0], result[1]
        response_headers = result[2] if len(result) > 2 else {}
    except StoreRefused:
        raise
    except Exception as exc:
        raise StoreRefused("transport", f"transport error: {type(exc).__name__}") from None
    if 200 <= status < 300 or method == "POST" and status == 202:
        data = json_bytes(body)
        location = next((v for k, v in (response_headers or {}).items()
                         if k.lower() == "location"), None)
        if location and isinstance(data, dict) and not data.get("location"):
            data = dict(data, location=location)
        return data, status, body
    detail = sanitized_store_error(body)
    suffix = f": {detail}" if detail else ""
    if status in (401, 403):
        raise StoreRefused("auth", f"HTTP {status} from store{suffix}")
    if status == 429:
        raise StoreRefused("quota", f"HTTP 429 from store{suffix}")
    if upload and status in (400, 422):
        raise StoreRefused("package", f"store rejected the package with HTTP {status}{suffix}")
    if status >= 500:
        raise StoreRefused("transport", f"HTTP {status} from store{suffix}")
    raise StoreRefused("transport", f"HTTP {status} from store{suffix}")


def compare_versions(left, right):
    def parts(value):
        return [int(x) for x in str(value).split(".")]
    a, b = parts(left), parts(right)
    width = max(len(a), len(b))
    a += [0] * (width - len(a))
    b += [0] * (width - len(b))
    return (a > b) - (a < b)


class _DATA_BLOB(ctypes.Structure):
    _fields_ = [("cbData", ctypes.c_ulong), ("pbData", ctypes.POINTER(ctypes.c_char))]


def _unprotect_dpapi(data):
    if os.name != "nt":
        raise RuntimeError("DPAPI escrow is unavailable on this OS")
    in_buffer = ctypes.create_string_buffer(data, len(data))
    in_blob = _DATA_BLOB(len(data), ctypes.cast(in_buffer, ctypes.POINTER(ctypes.c_char)))
    out_blob = _DATA_BLOB()
    if not ctypes.windll.crypt32.CryptUnprotectData(ctypes.byref(in_blob), None, None, None, None, 0, ctypes.byref(out_blob)):
        raise RuntimeError("CryptUnprotectData failed")
    try:
        return ctypes.string_at(out_blob.pbData, out_blob.cbData)
    finally:
        ctypes.windll.kernel32.LocalFree(out_blob.pbData)


def load_keys(store, env=None, escrow_dir=None):
    env = os.environ if env is None else env
    spec = KEY_SPECS[store]
    escrow_dir = Path(escrow_dir) if escrow_dir else Path(env.get("UDM_STORE_ESCROW_DIR", str(Path.home() / ".store-keys")))
    escrow_path = escrow_dir / spec["file"]
    needs_escrow = any(not env.get(env_name) for env_name in spec["env"])
    escrow = {}
    escrow_error = None
    if needs_escrow:
        try:
            raw = escrow_path.read_bytes()
        except FileNotFoundError:
            escrow_error = "not found"
        except PermissionError:
            escrow_error = "access denied"
        except OSError as exc:
            escrow_error = f"unreadable ({type(exc).__name__})"
        else:
            try:
                plain = _unprotect_dpapi(raw)
            except Exception:
                escrow_error = "CryptUnprotectData failed (DPAPI is bound to the user that sealed it)"
            else:
                try:
                    escrow = json.loads(plain.decode("utf-8"))
                except ValueError:
                    escrow_error = "not valid JSON"
    values = {}
    missing = []
    for env_name in spec["env"]:
        value = env.get(env_name)
        if not value:
            value = escrow.get(spec["fields"][env_name])
        if not value:
            value = DEFAULTS.get(env_name)
        if value:
            values[env_name] = value
        else:
            missing.append(env_name)
    if missing:
        detail = f"missing key(s): {', '.join(missing)}; escrow {escrow_path}: {escrow_error or 'loaded'}"
        raise StoreRefused("auth", detail)
    if store == "edge":
        values["EDGE_CRX_ID"] = env.get("EDGE_CRX_ID") or DEFAULTS["EDGE_CRX_ID"]
    return values


def poll(poll_minutes, clock, sleep, probe, timeout_state):
    deadline = clock() + poll_minutes * 60
    last = "unknown"
    while True:
        done, state, value = probe()
        last = state or last
        if done:
            return value
        if clock() >= deadline:
            raise StoreRefused("review", f"status poll timed out after {poll_minutes} min (last state {last})")
        sleep(min(15, max(1, deadline - clock())))


def find_values(value, key):
    found = []
    if isinstance(value, dict):
        for name, child in value.items():
            if name == key:
                found.append(child)
            found.extend(find_values(child, key))
    elif isinstance(value, list):
        for child in value:
            found.extend(find_values(child, key))
    return found


CHROME_ACCEPTED_STATES = ("PENDING_REVIEW", "STAGED", "PUBLISHED", "PUBLISHED_TO_TESTERS")


class ChromeStore:
    def __init__(self, keys, transport, clock=time.time, sleep=time.sleep):
        self.keys = keys
        self.transport = transport
        self.clock = clock
        self.sleep = sleep
        self.token = None
        self.publisher = keys["CWS_PUBLISHER_ID"]
        self.item = keys["CWS_EXTENSION_ID"]

    def auth_check(self):
        payload = urllib.parse.urlencode({
            "client_id": self.keys["CWS_CLIENT_ID"],
            "client_secret": self.keys["CWS_CLIENT_SECRET"],
            "refresh_token": self.keys["CWS_REFRESH_TOKEN"],
            "grant_type": "refresh_token",
        }).encode("ascii")
        data, _status, _body = request(self.transport, "POST", "https://oauth2.googleapis.com/token", {"Content-Type": "application/x-www-form-urlencoded"}, payload)
        self.token = data.get("access_token")
        if not self.token:
            raise StoreRefused("auth", "Chrome token response carried no access token")

    def _headers(self):
        return {"Authorization": "Bearer " + self.token} if self.token else {}

    def fetch_status(self):
        url = f"https://chromewebstore.googleapis.com/v2/publishers/{self.publisher}/items/{self.item}:fetchStatus"
        data, _status, _body = request(self.transport, "GET", url, self._headers())
        return data

    def current_version(self):
        data = self.fetch_status()
        versions = [x for x in find_values(data.get("publishedItemRevisionStatus"), "crxVersion") if isinstance(x, str)]
        versions.sort(key=lambda x: [int(p) for p in x.split(".")])
        current = versions[-1] if versions else "0"
        submitted = data.get("submittedItemRevisionStatus") or {}
        pending_versions = [x for x in find_values(submitted, "crxVersion") if isinstance(x, str)]
        return {"version": current, "pending_version": pending_versions[-1] if pending_versions else None, "raw": data}

    def submit(self, package, ext_version, poll_minutes):
        url = f"https://chromewebstore.googleapis.com/upload/v2/publishers/{self.publisher}/items/{self.item}:upload"
        headers = dict(self._headers(), **{"Content-Type": "application/zip"})
        data, _status, _body = request(self.transport, "POST", url, headers, package.read_bytes(), upload=True)
        state = data.get("uploadState") or data.get("state") or "IN_PROGRESS"
        if state in ("FAILED", "FAILURE"):
            raise StoreRefused("package", "Chrome upload failed")
        if state == "IN_PROGRESS":
            def probe_upload():
                current = self.fetch_status()
                upload_state = current.get("lastAsyncUploadState") or current.get("uploadState") or "IN_PROGRESS"
                if upload_state in ("FAILED", "FAILURE"):
                    raise StoreRefused("package", "Chrome upload failed")
                return upload_state in ("SUCCEEDED", "SUCCESS"), upload_state, upload_state
            poll(poll_minutes, self.clock, self.sleep, probe_upload, "IN_PROGRESS")
        publish_url = f"https://chromewebstore.googleapis.com/v2/publishers/{self.publisher}/items/{self.item}:publish"
        published, _status, _body = request(self.transport, "POST", publish_url, dict(self._headers(), **{"Content-Type": "application/json"}), b"{}")
        publish_state = str((published or {}).get("state") or "").upper()
        if "REJECT" in publish_state:
            raise StoreRefused("review", f"Chrome submission was rejected (publish state {publish_state})")
        acknowledged = publish_state in CHROME_ACCEPTED_STATES
        def probe_publish():
            current = self.fetch_status()
            submitted = current.get("submittedItemRevisionStatus") or {}
            versions = [x for x in find_values(submitted, "crxVersion") if isinstance(x, str)]
            state = str(submitted.get("state") or submitted.get("status") or "").upper()
            if "REJECT" in state:
                raise StoreRefused("review", "Chrome submission was rejected")
            published_versions = [x for x in find_values(current.get("publishedItemRevisionStatus"), "crxVersion") if isinstance(x, str)]
            # Our publish call was acknowledged and the store shows an accepted
            # submitted revision with no other version listed: that is ours.
            done = (ext_version in versions or ext_version in published_versions
                    or acknowledged and state in CHROME_ACCEPTED_STATES and not versions)
            label = (state or "unset") + (f" at {','.join(versions)}" if versions else "")
            value = state or ("PUBLISHED" if ext_version in published_versions else publish_state)
            return done, label, value
        state = poll(poll_minutes, self.clock, self.sleep, probe_publish, "PENDING_REVIEW")
        return state


class EdgeStore:
    base = "https://api.addons.microsoftedge.microsoft.com/v1"

    def __init__(self, keys, transport, clock=time.time, sleep=time.sleep):
        self.keys = keys
        self.transport = transport
        self.clock = clock
        self.sleep = sleep
        self.product = keys["EDGE_PRODUCT_ID"]

    def _headers(self):
        return {"Authorization": "ApiKey " + self.keys["EDGE_API_KEY"], "X-ClientID": self.keys["EDGE_CLIENT_ID"]}

    def auth_check(self):
        url = f"{self.base}/products/{self.product}/submissions/operations/00000000-0000-0000-0000-000000000000"
        try:
            status = self.transport("GET", url, self._headers(), None)[0]
        except Exception as exc:
            raise StoreRefused("transport", f"transport error: {type(exc).__name__}") from None
        if status == 404:
            return
        if status in (401, 403):
            raise StoreRefused("auth", f"HTTP {status} from store")
        if status == 429:
            raise StoreRefused("quota", "HTTP 429 from store")
        if status >= 500:
            raise StoreRefused("transport", f"HTTP {status} from store")
        if not (200 <= status < 300):
            raise StoreRefused("transport", f"HTTP {status} from store")

    def current_version(self):
        url = "https://microsoftedge.microsoft.com/addons/getproductdetailsbycrxid/" + self.keys["EDGE_CRX_ID"]
        data, _status, _body = request(self.transport, "GET", url, {})
        return {"version": str(data.get("version") or "0"), "pending_version": None, "raw": data}

    def _operation(self, data, body):
        for key in ("operationId", "operation_id", "id", "location", "Location"):
            if isinstance(data, dict) and data.get(key):
                return str(data[key]).rstrip("/").split("/")[-1]
        text = body.decode("utf-8", "replace") if isinstance(body, bytes) else str(body)
        if "/" in text:
            return text.strip().strip('"').rstrip("/").split("/")[-1]
        raise StoreRefused("transport", "Edge operation id missing from the 202 response")

    def _poll_operation(self, url, poll_minutes, failure_class):
        def probe():
            data, _status, _body = request(self.transport, "GET", url, self._headers())
            state = str(data.get("status") or data.get("state") or "InProgress")
            if state.lower() == "failed":
                message = data.get("message") or data.get("error") or "store operation failed"
                raise StoreRefused(failure_class, str(message))
            return state == "Succeeded", state, state
        return poll(poll_minutes, self.clock, self.sleep, probe, "InProgress")

    def submit(self, package, ext_version, poll_minutes):
        upload_url = f"{self.base}/products/{self.product}/submissions/draft/package"
        data, _status, body = request(self.transport, "POST", upload_url, dict(self._headers(), **{"Content-Type": "application/zip"}), package.read_bytes(), upload=True)
        op = self._operation(data, body)
        self._poll_operation(f"{self.base}/products/{self.product}/submissions/draft/package/operations/{op}", poll_minutes, "package")
        publish_url = f"{self.base}/products/{self.product}/submissions"
        payload = json.dumps({"notes": f"UDM extension {ext_version}"}).encode("utf-8")
        data, _status, body = request(self.transport, "POST", publish_url, dict(self._headers(), **{"Content-Type": "application/json"}), payload)
        op = self._operation(data, body)
        return self._poll_operation(f"{self.base}/products/{self.product}/submissions/operations/{op}", poll_minutes, "review")


def amo_jwt(key, secret, now=None):
    now = int(time.time() if now is None else now)
    header = base64.urlsafe_b64encode(json.dumps({"alg": "HS256", "typ": "JWT"}, separators=(",", ":")).encode("ascii")).rstrip(b"=").decode("ascii")
    payload = base64.urlsafe_b64encode(json.dumps({"iss": key, "jti": uuid.uuid4().hex, "iat": now, "exp": now + 240}, separators=(",", ":")).encode("ascii")).rstrip(b"=").decode("ascii")
    signing = f"{header}.{payload}".encode("ascii")
    signature = base64.urlsafe_b64encode(hmac.new(secret.encode("utf-8"), signing, hashlib.sha256).digest()).rstrip(b"=").decode("ascii")
    return f"{header}.{payload}.{signature}"


def multipart(fields, files):
    boundary = "----udm-store-" + uuid.uuid4().hex
    body = bytearray()
    for name, value in fields.items():
        body += f"--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n".encode("utf-8")
    for name, (filename, data, content_type) in files.items():
        body += f"--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n".encode("utf-8")
        body += data + b"\r\n"
    body += f"--{boundary}--\r\n".encode("utf-8")
    return bytes(body), f"multipart/form-data; boundary={boundary}"


class AmoStore:
    base = "https://addons.mozilla.org/api/v5"

    def __init__(self, keys, transport, clock=time.time, sleep=time.sleep):
        self.keys = keys
        self.transport = transport
        self.clock = clock
        self.sleep = sleep
        self.addon = keys["AMO_ADDON_ID_OR_SLUG"]

    def _headers(self):
        token = amo_jwt(self.keys["AMO_API_KEY"], self.keys["AMO_API_SECRET"], self.clock())
        return {"Authorization": "JWT " + token}

    def auth_check(self):
        request(self.transport, "GET", self.base + "/accounts/profile/", self._headers())

    def current_version(self):
        url = f"{self.base}/addons/addon/{self.addon}/versions/?filter=all_with_unlisted"
        data, _status, _body = request(self.transport, "GET", url, self._headers())
        results = data.get("results") or []
        best = "0"
        for entry in results:
            if not isinstance(entry, dict):
                continue
            version = entry.get("version")
            try:
                [int(part) for part in str(version).split(".")]
            except (TypeError, ValueError):
                continue
            if compare_versions(str(version), best) > 0:
                best = str(version)
        return {"version": best, "pending_version": None, "raw": data}

    def submit(self, package, source_package, ext_version, poll_minutes, patch_notes=None):
        release_notes = amo_release_notes(patch_notes, ext_version)
        body, content_type = multipart({"channel": "listed"}, {"upload": (package.name, package.read_bytes(), "application/zip")})
        data, _status, _body = request(self.transport, "POST", self.base + "/addons/upload/", dict(self._headers(), **{"Content-Type": content_type}), body, upload=True)
        upload_uuid = data.get("uuid")
        if not upload_uuid:
            raise StoreRefused("transport", "AMO upload response carried no uuid")
        def probe():
            url = f"{self.base}/addons/upload/{upload_uuid}/"
            current, _status, _body = request(self.transport, "GET", url, self._headers())
            state = "processed" if current.get("processed") else "processing"
            if current.get("processed") and current.get("valid") is False:
                messages = (current.get("validation") or {}).get("messages") or current.get("validation_messages") or ["validation failed"]
                first = messages[0] if isinstance(messages, list) else messages
                raise StoreRefused("package", str(first))
            return bool(current.get("processed")), state, state
        poll(poll_minutes, self.clock, self.sleep, probe, "processing")
        # AMO v5 cannot take release_notes (an object) in the multipart source
        # request, so the version is created as JSON with the notes, and the
        # source archive is attached by PATCH on the new version (web-ext shape).
        url = f"{self.base}/addons/addon/{self.addon}/versions/"
        payload = json.dumps({"upload": upload_uuid, "release_notes": release_notes}).encode("utf-8")
        created, _status, _body = request(self.transport, "POST", url, dict(self._headers(), **{"Content-Type": "application/json"}), payload, upload=True)
        version_id = created.get("id") if isinstance(created, dict) else None
        if not version_id:
            raise StoreRefused("transport", "AMO version-create response carried no version id; source was not attached")
        files = {"source": (source_package.name, source_package.read_bytes(), "application/zip")}
        body, content_type = multipart({}, files)
        request(self.transport, "PATCH", f"{url}{version_id}/", dict(self._headers(), **{"Content-Type": content_type}), body, upload=True)
        return "listed"

    def update_listing(self, listing):
        """Bring the add-on page's text and pictures to `listing` (store_listing.Listing)."""
        url = f"{self.base}/addons/addon/{self.addon}/"

        def send(method, target, body=None):
            headers = self._headers()
            data = None
            if body is not None:
                headers["Content-Type"] = "application/json"
                data = json.dumps(body).encode("utf-8")
            return request(self.transport, method, target, headers, data, upload=True)[0]

        def both(texts):
            return {"en-US": texts["en"], "vi": texts["vi"]}

        old = send("GET", url).get("previews") or []
        send("PATCH", url, {
            "summary": both(listing.info["summary"]),
            "description": both({lang: listing.description(lang, chromium=False) for lang in ("en", "vi")}),
        })
        # One picture set serves every language, so it is the English one with
        # translated captions. The old set goes only once the new one is up.
        for position, item in enumerate(listing.info["pictures"]):
            image = listing.picture("en", item["name"])
            body, content_type = multipart({"position": str(position)}, {"image": (image.name, image.read_bytes(), "image/png")})
            headers = dict(self._headers(), **{"Content-Type": content_type})
            created, _status, _body = request(self.transport, "POST", url + "previews/", headers, body, upload=True)
            if not created.get("id"):
                raise StoreRefused("transport", "AMO preview response carried no id")
            send("PATCH", f"{url}previews/{created['id']}/", {"caption": both(item)})
        for preview in old:
            send("DELETE", f"{url}previews/{preview['id']}/")
