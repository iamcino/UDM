# Core GitLab mirror machinery: digest proof, idempotent planning, rollback, and API clients.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
from dataclasses import dataclass
import hashlib
import http.client
import json
import re
import time
import urllib.error
import urllib.parse
import urllib.request

SCRATCH_TAG_RE = re.compile(r"^v0\.0\.0-scratch-\d{8}(-[0-9a-z]+)?$")
RELEASE_TAG_RE = re.compile(r"^v\d+\.\d+\.\d+$")
DIGEST_RE = re.compile(r"^sha256:[0-9a-fA-F]{64}$")


class MirrorRefused(RuntimeError):
    pass


def profile_for_tag(tag):
    if SCRATCH_TAG_RE.fullmatch(tag):
        return "scratch"
    match = RELEASE_TAG_RE.fullmatch(tag)
    if match and tag[1:] != "0.0.0":
        return "release"
    raise MirrorRefused(f"{tag} is not a mirrorable release or scratch tag")


def github_digests(release):
    digests = {}
    for asset in release.get("assets", []):
        name = asset.get("name", "<unnamed>")
        digest = asset.get("digest")
        if not isinstance(digest, str) or not DIGEST_RE.fullmatch(digest):
            raise MirrorRefused(f"{name} has no usable GitHub sha256 digest")
        digests[name] = digest.split(":", 1)[1].lower()
    return digests


def sha256_bytes(data):
    return hashlib.sha256(data).hexdigest()


def sha256_file(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(65536), b""):
            digest.update(chunk)
    return digest.hexdigest()


def verify_local_against_digests(digests, paths):
    rows = []
    problems = []
    for name in sorted(digests):
        github_hex = digests[name].lower()
        if name not in paths:
            rows.append((name, github_hex, "", "MISSING"))
            problems.append(f"{name}: MISSING local file")
            continue
        local_hex = sha256_file(paths[name]).lower()
        mark = "OK" if local_hex == github_hex else "MISMATCH"
        rows.append((name, github_hex, local_hex, mark))
        if mark != "OK":
            problems.append(f"{name}: MISMATCH github {github_hex} local {local_hex}")
    if problems:
        raise MirrorRefused("GitHub digest verification failed: " + "; ".join(problems))
    return rows


@dataclass
class Plan:
    action: str
    upload: list


def plan_existing(expected, existing):
    if existing is None:
        return Plan("create", sorted(expected))
    missing = []
    for name in sorted(expected):
        if name not in existing:
            missing.append(name)
            continue
        expected_hex = expected[name]
        if expected_hex is not None and existing[name] != expected_hex:
            raise MirrorRefused(f"{name} differs on GitLab; the mirror never overwrites")
    if missing:
        return Plan("repair", missing)
    return Plan("noop", [])


class Rollback:
    def __init__(self):
        self.uploaded = []
        self.created_release_tag = None
        self.undone = False

    def record_upload(self, version, name, package_id=None, file_id=None):
        item = (version, name, package_id, file_id)
        for index, existing in enumerate(self.uploaded):
            if existing[0] == version and existing[1] == name:
                self.uploaded[index] = item
                return
        self.uploaded.append(item)

    def record_release(self, tag):
        self.created_release_tag = tag

    def has_work(self):
        return bool(self.uploaded or self.created_release_tag)

    def undo(self, gitlab):
        if self.undone:
            return []
        removed = []
        errors = []
        for version, name, package_id, file_id in reversed(self.uploaded):
            try:
                if package_id is None or file_id is None:
                    files = gitlab.package_files(version)
                    if name not in files:
                        raise RuntimeError(f"{name} is not visible in the package registry")
                    package_id, file_id, _ = files[name]
                gitlab.delete_package_file(package_id, file_id)
                removed.append(f"package file {name}")
            except Exception as exc:
                errors.append(f"package file {name}: {exc}")
        if self.created_release_tag:
            try:
                gitlab.delete_release(self.created_release_tag)
                removed.append(f"release {self.created_release_tag}")
            except Exception as exc:
                errors.append(f"release {self.created_release_tag}: {exc}")
        if not errors:
            self.undone = True
        if errors:
            raise RuntimeError("rollback incomplete: " + "; ".join(errors))
        return removed


# The host stumbled; the same question may be answered a moment later.
PASSING = {429, 500, 502, 503, 504}
PAUSES = (2, 5, 15, 40)


def urllib_transport(method, url, headers, data, sleep=time.sleep):
    """One request. A GET changes nothing, so it is asked again when the host stumbles;
    one error 500 between two uploads undid the whole 0.15.1 mirror."""
    request = urllib.request.Request(url, data=data, headers=dict(headers or {}), method=method)
    for pause in (*(PAUSES if method == "GET" else ()), None):
        try:
            with urllib.request.urlopen(request) as response:
                return response.status, response.read()
        except urllib.error.HTTPError as exc:
            if pause is None or exc.code not in PASSING:
                return exc.code, exc.read()
            reason = f"HTTP {exc.code}"
        except (urllib.error.URLError, ConnectionError, http.client.IncompleteRead) as exc:
            if pause is None:
                raise
            reason = str(exc)
        print(f"{method} {url}: {reason}, again in {pause} s", flush=True)
        sleep(pause)


def _check_status(method, url, status, body):
    if status < 200 or status >= 300:
        raise RuntimeError(f"{method} {url} failed with HTTP {status}")
    return body


def _json_body(body):
    return json.loads(body.decode("utf-8")) if body else None


class GitHubClient:
    def __init__(self, transport, repo, headers=None):
        self.repo = repo
        self.transport = transport or urllib_transport
        self.headers = dict(headers or {})

    def get_release(self, tag):
        headers = {"Accept": "application/vnd.github+json", "User-Agent": "udm-release-mirror"}
        headers.update(self.headers)
        url = f"https://api.github.com/repos/{self.repo}/releases/tags/{urllib.parse.quote(tag, safe='')}"
        status, body = self.transport("GET", url, headers, None)
        if status == 404:
            return None
        return _json_body(_check_status("GET", url, status, body))

    def download(self, url):
        status, body = self.transport("GET", url, {"User-Agent": "udm-release-mirror"}, None)
        return _check_status("GET", url, status, body)


class GitLabClient:
    def __init__(self, transport, api_base, headers):
        self.api_base = api_base.rstrip("/")
        self.headers = dict(headers or {})
        self.transport = transport or urllib_transport

    def _request(self, method, path, data=None, json_data=None):
        url = self.api_base + path
        headers = dict(self.headers)
        payload = data
        if json_data is not None:
            payload = json.dumps(json_data, ensure_ascii=False).encode("utf-8")
            headers["Content-Type"] = "application/json; charset=utf-8"
        status, body = self.transport(method, url, headers, payload)
        return url, status, body

    def _json(self, method, path, data=None, json_data=None):
        url, status, body = self._request(method, path, data=data, json_data=json_data)
        return _json_body(_check_status(method, url, status, body))

    def get_release(self, tag):
        path = "/releases/" + urllib.parse.quote(tag, safe="")
        url, status, body = self._request("GET", path)
        if status == 404:
            return None
        return _json_body(_check_status("GET", url, status, body))

    def package_files(self, version):
        query = urllib.parse.urlencode({"package_type": "generic", "package_name": "udm", "package_version": version})
        packages = self._json("GET", "/packages?" + query) or []
        result = {}
        for package in sorted(packages, key=lambda item: item.get("id", 0)):
            package_id = package.get("id")
            files = self._json("GET", f"/packages/{package_id}/package_files") or []
            for item in sorted(files, key=lambda entry: entry.get("id", 0)):
                name = item.get("file_name")
                if name:
                    result[name] = (package_id, item.get("id"), (item.get("file_sha256") or "").lower() or None)
        return result

    def upload(self, version, name, data):
        path = "/packages/generic/udm/{}/{}".format(
            urllib.parse.quote(str(version), safe=""),
            urllib.parse.quote(name, safe=""),
        )
        url, status, body = self._request("PUT", path, data=data)
        _check_status("PUT", url, status, body)

    def download(self, version, name):
        path = "/packages/generic/udm/{}/{}".format(
            urllib.parse.quote(str(version), safe=""),
            urllib.parse.quote(name, safe=""),
        )
        url, status, body = self._request("GET", path)
        return _check_status("GET", url, status, body)

    def delete_package_file(self, package_id, file_id):
        path = f"/packages/{package_id}/package_files/{file_id}"
        url, status, body = self._request("DELETE", path)
        _check_status("DELETE", url, status, body)

    def create_release(self, tag, name, description, links):
        payload = {"name": name, "tag_name": tag, "description": description, "assets": {"links": links}}
        return self._json("POST", "/releases", json_data=payload)

    def add_release_link(self, tag, link):
        path = "/releases/" + urllib.parse.quote(tag, safe="") + "/assets/links"
        return self._json("POST", path, json_data=link)

    def delete_release(self, tag):
        path = "/releases/" + urllib.parse.quote(tag, safe="")
        url, status, body = self._request("DELETE", path)
        _check_status("DELETE", url, status, body)
