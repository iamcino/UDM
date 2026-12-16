#!/usr/bin/env python3
# Publishes a UDM GitLab release on GitHub (iamcino/udm) with exactly the same files.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time
import urllib.parse
import urllib.request
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from pscli import parse_ps_args, exit_with_error


def load_module(name, filename):
    path = Path(__file__).resolve().with_name(filename)
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


release_core = load_module("release_core", "release-core.py")
sidecar = release_core.sidecar
sign_sums = load_module("sign_sums", "sign-sums.py")

USAGE = "Usage: release-github.py -Tag <tag> [-GitLabProject <group/project>] [-GitLab <url>] [-GitHubRepo <owner/repo>] [-WaitMinutes <n>]"


def step(text):
    print(f"\n== {text}")


def read_json(url, headers=None):
    req = urllib.request.Request(url, headers=dict(headers or {}))
    with urllib.request.urlopen(req) as response:
        return json.loads(response.read().decode("utf-8"))


def download(url, path, headers=None):
    req = urllib.request.Request(url, headers=dict(headers or {}))
    with urllib.request.urlopen(req) as response, open(path, "wb") as out:
        shutil.copyfileobj(response, out)


def run(command):
    result = subprocess.run(command)
    if result.returncode != 0:
        raise RuntimeError(f"{command[0]} failed with exit code {result.returncode}")


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        args = parse_ps_args(argv, {
            "Tag": "", "GitLabProject": "cino-group/udm", "GitLab": "https://gitlab.com",
            "GitHubRepo": os.environ.get("GITHUB_REPOSITORY", "iamcino/udm"), "WaitMinutes": 0,
        }, mandatory=("Tag",), usage=USAGE)
        tag = args["Tag"]
        repo = Path(__file__).resolve().parent.parent
        api = f"{args['GitLab']}/api/v4/projects/{urllib.parse.quote(args['GitLabProject'], safe='')}"
        os.environ["CODESIGN_PROJECT_NAME"] = "UDM"
        verify = repo / "tools" / "signing" / "verify.py"
        thumb = release_core.cert_thumbprint(repo / "docs" / "signing" / "UDM-codesign.cer")

        step(f"Reading GitLab release {tag}")
        deadline = time.time() + args["WaitMinutes"] * 60
        encoded_tag = urllib.parse.quote(tag, safe="")
        while True:
            try:
                release = read_json(f"{api}/releases/{encoded_tag}")
                break
            except Exception as exc:
                if time.time() >= deadline:
                    raise RuntimeError(f"GitLab release {tag} not found: {exc}") from None
                print("not there yet, waiting a minute")
                time.sleep(60)
        links = release.get("assets", {}).get("links", [])
        print(f"{release.get('name')}, {len(links)} files")
        if subprocess.run(["gh", "release", "view", tag, "--repo", args["GitHubRepo"]], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0:
            raise RuntimeError(f"GitHub release {tag} already exists in {args['GitHubRepo']}.")

        out = repo / "target" / "release-github" / tag
        shutil.rmtree(out, ignore_errors=True)
        out.mkdir(parents=True, exist_ok=True)
        paths = {}
        seen = {}
        alias_dir = out / "alias"
        for link in links:
            key = link["name"].lower()
            directory = out
            if key in seen and seen[key] != link["name"]:
                alias_dir.mkdir(parents=True, exist_ok=True)
                directory = alias_dir
            seen[key] = link["name"]
            file = directory / link["name"]
            for attempt in range(1, 6):
                try:
                    download(link["url"], file)
                    break
                except Exception:
                    if attempt >= 5:
                        raise
                    time.sleep(30 * attempt)
            paths[link["name"]] = str(file)
            print("  " + link["name"])

        step("Checking the files")
        sums_file = out / "SHA256SUMS.txt"
        if not sums_file.is_file():
            raise RuntimeError("SHA256SUMS.txt is missing from the GitLab release")
        for line in sums_file.read_text(encoding="utf-8").splitlines():
            if not line.strip():
                continue
            digest, name = line.split(None, 1)
            name = name.strip()
            if name not in paths:
                raise RuntimeError(f"{name} is listed in SHA256SUMS.txt but was not attached to the GitLab release")
            if sidecar.sha256_file(paths[name]).lower() != digest.lower():
                raise RuntimeError(f"{name} does not match SHA256SUMS.txt")
            print(f"  {name} OK")
        bundle_path = out / "SHA256SUMS.txt.sigstore.json"
        if bundle_path.is_file():
            cosign = os.environ.get("COSIGN_PATH") or shutil.which("cosign")
            if not cosign:
                raise RuntimeError("the GitLab release is Sigstore-signed but cosign is not available to verify it")
            # The mirrored listing keeps its GitHub-workflow signature; a
            # directly built GitLab release carries the GitLab job identity.
            # Accept exactly those two pinned identities, nothing else.
            identities = [
                ("https://token.actions.githubusercontent.com",
                 sidecar.get_github_release_identity_regexp(args["GitHubRepo"], tag)),
                ("https://gitlab.com", r"^https://gitlab\.com/cino-group/udm//"),
            ]
            verified = False
            for issuer, identity in identities:
                result = subprocess.run([cosign, "verify-blob", "--bundle", str(bundle_path), "--certificate-oidc-issuer", issuer, "--certificate-identity-regexp", identity, str(sums_file)])
                if result.returncode == 0:
                    verified = True
                    break
            if not verified:
                raise RuntimeError("Sigstore verification of the GitLab SHA256SUMS.txt failed")
            print("  SHA256SUMS.txt Sigstore signature OK")
        else:
            print("  no Sigstore bundle on the GitLab release (pre-D1 release)")
        setup = next((p for p in paths.values() if Path(p).name.lower().startswith("udm-") and "-setup.exe" in Path(p).name.lower()), None)
        zips = [p for p in paths.values() if "-portable.zip" in Path(p).name.lower() and Path(p).name.lower().startswith("udm-")]
        if not setup or not zips:
            raise RuntimeError("the installer or the portable zip is missing")
        zip_path = next((p for p in zips if Path(p).name.startswith("UDM-")), None)
        alias_zip = next((p for p in zips if Path(p).name.startswith("udm-")), None)
        alias_zip_name = Path(alias_zip).name if alias_zip else ""
        if not zip_path or not alias_zip:
            raise RuntimeError("the release must carry the UDM-<v>-portable.zip primary and the lowercase udm-<v>-portable.zip alias")
        for z in (zip_path, alias_zip):
            zip_name = Path(z).name
            sidecar_name = zip_name + ".sha256"
            if sidecar_name not in paths:
                raise RuntimeError(f"the sidecar {sidecar_name} is missing from the GitLab release")
            sidecar.test_portable_sidecar(z, paths[sidecar_name], zip_name)
            side_link = next((x for x in links if x.get("name") == sidecar_name), None)
            if not side_link:
                raise RuntimeError(f"the GitLab release has no {sidecar_name} link")
            sidecar.test_versioned_sidecar_link(side_link, sidecar_name)
            print(f"  {sidecar_name} OK")
        run([sys.executable, str(verify), "-Path", setup, "-ExpectedThumbprint", thumb, "-ProjectName", "UDM"])
        check = repo / "target" / "release-github" / f"{tag}-zip"
        shutil.rmtree(check, ignore_errors=True)
        check.mkdir(parents=True, exist_ok=True)
        with zipfile.ZipFile(zip_path) as archive:
            archive.extractall(check)
        for exe in check.rglob("*.exe"):
            run([sys.executable, str(verify), "-Path", str(exe), "-ExpectedThumbprint", thumb, "-ProjectName", "UDM"])
        shutil.rmtree(check, ignore_errors=True)

        step(f"Creating GitHub release {tag}")
        notes = repo / "target" / "release-github" / f"{tag}-notes.md"
        text = f"{release.get('description', '')}\n\nThe same files are published on GitLab: {args['GitLab']}/{args['GitLabProject']}/-/releases/{tag}\n"
        notes.write_text(text, encoding="utf-8")
        files = [p for p in paths.values() if Path(p).name != alias_zip_name and Path(p).name != alias_zip_name + ".sha256"]
        sums_path = next((p for p in files if Path(p).name == "SHA256SUMS.txt"), None)
        if sums_path:
            upload_names = [Path(p).name for p in files]
            kept = []
            for line in Path(sums_path).read_text(encoding="utf-8").splitlines():
                parts = line.split(None, 1)
                if len(parts) < 2 or parts[1].strip() in upload_names:
                    kept.append(line)
            Path(sums_path).write_text("\n".join(kept) + "\n", encoding="utf-8")
            files = [p for p in files if Path(p).name != "SHA256SUMS.txt.sigstore.json"]
            if sign_sums.sign_sha256_sums(sums_path):
                files.append(str(sums_path) + ".sigstore.json")
        run(["gh", "release", "create", tag, *files, "--repo", args["GitHubRepo"], "--verify-tag", "--title", release.get("name", tag), "--notes-file", str(notes)])

        step("Verifying the published notes")
        gh_token = os.environ.get("GH_TOKEN")
        if not gh_token:
            token_result = subprocess.run(["gh", "auth", "token"], capture_output=True)
            gh_token = token_result.stdout.decode("utf-8", errors="replace").strip()
        gh = read_json(
            f"https://api.github.com/repos/{args['GitHubRepo']}/releases/tags/{encoded_tag}",
            {"Authorization": "Bearer " + gh_token, "Accept": "application/vnd.github+json", "User-Agent": "udm-release-mirror"},
        )
        if gh.get("body", "").rstrip() != text.rstrip():
            raise RuntimeError("The stored GitHub release notes differ from the composed notes (encoding corruption in the publish chain).")
        print("Stored notes match the composed notes exactly.")
        print(f"Done: https://github.com/{args['GitHubRepo']}/releases/tag/{tag}")
        return 0
    except SystemExit:
        raise
    except Exception as exc:
        return exit_with_error(exc)


if __name__ == "__main__":
    raise SystemExit(main())
