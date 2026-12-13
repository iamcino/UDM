#!/usr/bin/env python3
# Attach a VirusTotal report to an already published GitLab release.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
import ctypes
from ctypes import wintypes
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import urllib.error
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from pscli import parse_ps_args, exit_with_error

USAGE = "Usage: scan-gitlab.py [-Version <version>] [-Repo <dir>] [-Project <group/project>] [-GitLab <url>]"


def step(text):
    print(f"\n== {text}")


class Blob(ctypes.Structure):
    _fields_ = [("size", wintypes.DWORD), ("data", ctypes.c_void_p)]


def unprotect_clixml(path):
    node = ET.parse(path).getroot().find(".//{*}SS")
    if node is None or not node.text:
        raise RuntimeError("No DPAPI SecureString in token file")
    raw = bytes.fromhex(node.text)
    crypt32 = ctypes.WinDLL("crypt32", use_last_error=True)
    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    buf = ctypes.create_string_buffer(raw)
    source = Blob(len(raw), ctypes.cast(buf, ctypes.c_void_p))
    result = Blob()
    fn = crypt32.CryptUnprotectData
    fn.argtypes = [ctypes.POINTER(Blob), ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p, wintypes.DWORD, ctypes.POINTER(Blob)]
    fn.restype = wintypes.BOOL
    if not fn(ctypes.byref(source), None, None, None, None, 1, ctypes.byref(result)):
        raise ctypes.WinError(ctypes.get_last_error())
    try:
        return ctypes.string_at(result.data, result.size).decode("utf-16-le")
    finally:
        kernel32.LocalFree(ctypes.c_void_p(result.data))


def request_json(url, headers, method="GET", body=None, content_type=None):
    request_headers = dict(headers)
    data = body
    if isinstance(body, str):
        data = body.encode("utf-8")
    if content_type:
        request_headers["Content-Type"] = content_type
    req = urllib.request.Request(url, data=data, headers=request_headers, method=method)
    with urllib.request.urlopen(req) as response:
        raw = response.read()
    if not raw:
        return None
    return json.loads(raw.decode("utf-8"))


def download(url, headers, path):
    req = urllib.request.Request(url, headers=dict(headers))
    with urllib.request.urlopen(req) as response, open(path, "wb") as out:
        shutil.copyfileobj(response, out)


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        args = parse_ps_args(argv, {
            "Version": "",
            "Repo": str(Path(__file__).resolve().parents[2]),
            "Project": os.environ.get("CI_PROJECT_PATH", "cino-group/udm"),
            "GitLab": os.environ.get("CI_SERVER_URL", "https://gitlab.com"),
        }, usage=USAGE)
        if not os.environ.get("VT_API_KEY"):
            raise RuntimeError("VT_API_KEY is not set. Add it as a protected, masked CI/CD variable.")
        python = shutil.which("python")
        if not python:
            raise RuntimeError("Python 3 was not found on PATH. Install Python 3 on the runner machine.")
        project_id = urllib.parse.quote(args["Project"], safe="")
        api = f"{args['GitLab']}/api/v4/projects/{project_id}"
        token = os.environ.get("GITLAB_TOKEN")
        token_file = Path(os.environ.get("LOCALAPPDATA", "")) / "UDM-release" / "gitlab-token.clixml"
        if not token and token_file.is_file():
            token = unprotect_clixml(token_file)
        headers = {"PRIVATE-TOKEN": token} if token else {}
        if not token and os.environ.get("CI_JOB_TOKEN"):
            headers = {"JOB-TOKEN": os.environ["CI_JOB_TOKEN"]}
        elif not token:
            raise RuntimeError("No GitLab token: set GITLAB_TOKEN or run inside GitLab CI (job token).")
        version = args["Version"]
        repo = Path(args["Repo"]).resolve()
        if not version:
            cargo = (repo / "Cargo.toml").read_text(encoding="utf-8")
            match = re.search(r"(?ms)^\[workspace\.package\].*?^version\s*=\s*\"([^\"]+)\"", cargo)
            if not match:
                raise RuntimeError("No workspace version in Cargo.toml")
            version = match.group(1)
        tag = "v" + version
        if os.environ.get("CI_COMMIT_TAG") and os.environ["CI_COMMIT_TAG"] != tag:
            raise RuntimeError(f"Tag {os.environ['CI_COMMIT_TAG']} does not match version {version}")
        setup = f"udm-{version}-setup.exe"
        step(f"VirusTotal report for GitLab release {tag}")
        try:
            release = request_json(f"{api}/releases/{urllib.parse.quote(tag, safe='')}", headers)
        except Exception as exc:
            raise RuntimeError(f"GitLab release {tag} could not be read ({exc}). The scan stage only runs after a published release.") from None
        links = release.get("assets", {}).get("links", [])
        exe_link = next((x for x in links if x.get("name") == setup), None)
        sums_link = next((x for x in links if x.get("name") == "SHA256SUMS.txt"), None)
        if not exe_link or not sums_link:
            raise RuntimeError(f"Release {tag} lacks the {setup} or SHA256SUMS.txt asset link.")
        job_tag = os.environ.get("CI_JOB_ID", str(os.getpid()))
        work = Path(os.environ.get("TEMP", str(Path.cwd()))) / f"udm-vt-{job_tag}"
        dl = work / "dl"
        dl.mkdir(parents=True, exist_ok=True)
        try:
            download(exe_link["url"], headers, dl / setup)
            download(sums_link["url"], headers, dl / "SHA256SUMS.txt")
            step("Verifying the published installer against SHA256SUMS.txt")
            expected = None
            for line in (dl / "SHA256SUMS.txt").read_text(encoding="utf-8").splitlines():
                parts = line.strip().split(None, 1)
                if len(parts) == 2 and parts[1].strip("*") == setup:
                    expected = parts[0]
            if not expected:
                raise RuntimeError(f"SHA256SUMS.txt has no {setup} line.")
            actual = sha256(dl / setup)
            if actual.lower() != expected.lower():
                raise RuntimeError(f"{setup} hash {actual} does not match SHA256SUMS.txt {expected}")
            print(f"  {setup} OK ({actual.lower()})")
            step("Scanning with VirusTotal")
            os.environ.pop("UDM_SIGN_PFX_BASE64", None)
            os.environ.pop("UDM_SIGN_PFX_PASSWORD", None)
            env = os.environ.copy()
            env["RELEASE_TAG"] = tag
            scan = subprocess.run([python, str(repo / "tools" / "virustotal" / "scan.py")], cwd=work, env=env)
            if scan.returncode != 0:
                raise RuntimeError(f"scan.py failed with exit code {scan.returncode} (Python 3 must be a real install, not the Microsoft Store stub).")
            report = work / "vt.json"
            if not report.is_file():
                raise RuntimeError("scan.py produced no vt.json.")
            parsed = json.loads(report.read_text(encoding="utf-8"))
            if parsed.get("status") == "skipped":
                raise RuntimeError("scan.py reported status skipped; refusing to treat that as success.")
            step("Attaching the report to the release")
            name = f"virustotal-{tag}.json"
            named = work / name
            shutil.copyfile(report, named)
            package_url = f"{api}/packages/generic/udm/{version}/{urllib.parse.quote(name)}"
            try:
                request_json(package_url, headers, method="DELETE")
            except Exception:
                pass
            data = named.read_bytes()
            req = urllib.request.Request(package_url, data=data, headers=dict(headers), method="PUT")
            with urllib.request.urlopen(req) as response:
                response.read()
            links_now = request_json(f"{api}/releases/{urllib.parse.quote(tag, safe='')}/assets/links", headers)
            for link in links_now or []:
                if link.get("name") == name:
                    request_json(f"{api}/releases/{urllib.parse.quote(tag, safe='')}/assets/links/{link['id']}", headers, method="DELETE")
            link_body = json.dumps({"name": name, "url": package_url, "direct_asset_path": "/" + name, "link_type": "other"})
            request_json(f"{api}/releases/{urllib.parse.quote(tag, safe='')}/assets/links", headers, method="POST", body=link_body, content_type="application/json; charset=utf-8")
            print(f"Attached {name} to release {tag}")
            entry = (parsed.get("results") or {}).get(setup)
            if entry:
                print(f"VirusTotal: {entry.get('link')} ({entry.get('status')})")
        finally:
            shutil.rmtree(work, ignore_errors=True)
        return 0
    except SystemExit:
        raise
    except Exception as exc:
        return exit_with_error(exc)


if __name__ == "__main__":
    raise SystemExit(main())
