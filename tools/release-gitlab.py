#!/usr/bin/env python3
# Builds and publishes a UDM release on GitLab (cino-group/udm).
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
import getpass
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import urllib.error
import urllib.parse
import urllib.request

sys.path.insert(0, str(Path(__file__).resolve().parent))
from pscli import parse_ps_args, exit_with_error


def load_release_core():
    path = Path(__file__).resolve().with_name("release-core.py")
    spec = importlib.util.spec_from_file_location("release_core", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


release_core = load_release_core()
sidecar = release_core.sidecar

USAGE = "Usage: release-gitlab.py [-Repo <dir>] [-Ref <ref>] [-Project <group/project>] [-GitLab <url>] [-NotesFile <file>] [-PfxPath <file>] [-AllowUnsigned] [-SkipTests] [-Prerelease] [-DryRun]"


def step(text):
    print(f"\n== {text}")


def api_request(url, headers, method="GET", data=None, content_type=None, raw=False):
    request_headers = dict(headers)
    if content_type:
        request_headers["Content-Type"] = content_type
    req = urllib.request.Request(url, data=data, headers=request_headers, method=method)
    with urllib.request.urlopen(req) as response:
        body = response.read()
    if raw:
        return body
    return json.loads(body.decode("utf-8")) if body else None


def upload(url, headers, path):
    req = urllib.request.Request(url, data=Path(path).read_bytes(), headers=dict(headers), method="PUT")
    with urllib.request.urlopen(req) as response:
        response.read()


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        args = parse_ps_args(argv, {
            "Repo": str(Path(__file__).resolve().parent.parent), "Ref": "main",
            "Project": os.environ.get("CI_PROJECT_PATH", "cino-group/udm"),
            "GitLab": os.environ.get("CI_SERVER_URL", "https://gitlab.com"),
            "NotesFile": "", "PfxPath": "", "AllowUnsigned": False,
            "SkipTests": False, "Prerelease": False, "DryRun": False,
        }, usage=USAGE)
        repo = Path(args["Repo"]).resolve()
        project_id = urllib.parse.quote(args["Project"], safe="")
        api = f"{args['GitLab']}/api/v4/projects/{project_id}"
        notes_file = str(Path(args["NotesFile"]).resolve()) if args["NotesFile"] else None

        token = os.environ.get("GITLAB_TOKEN")
        token_file = Path(os.environ.get("LOCALAPPDATA", "")) / "UDM-release" / "gitlab-token.clixml"
        if not token and token_file.is_file():
            signing_common = release_core.signing_common
            token = signing_common.read_password(token_file)
        headers = {"PRIVATE-TOKEN": token} if token else {}
        if not token and os.environ.get("CI_JOB_TOKEN"):
            headers = {"JOB-TOKEN": os.environ["CI_JOB_TOKEN"]}
        elif not token and not args["DryRun"]:
            token = getpass.getpass("GitLab access token (scope: api): ")
            headers = {"PRIVATE-TOKEN": token}

        step(f"Checking {args['Ref']}")
        src = release_core.get_udm_release_source(repo, args["Ref"])
        commit = src["Commit"]
        if not os.environ.get("CI"):
            release_core.quiet_git(repo, "fetch", "--quiet", "origin", "main")
            code = release_core.quiet_git(repo, "merge-base", "--is-ancestor", commit, "origin/main")
            if code != 0 and not args["DryRun"]:
                raise RuntimeError(f"{commit} is not on GitLab main (origin/main). Push the snapshot first.")
        version = src["Version"]
        tag = src["Tag"]
        print(f"Version {version}, tag {tag}, commit {commit}")
        if os.environ.get("CI_COMMIT_TAG") and os.environ["CI_COMMIT_TAG"] != tag:
            raise RuntimeError(f"Tag {os.environ['CI_COMMIT_TAG']} does not match the Cargo.toml version {version}")
        if "-" in version and not args["Prerelease"]:
            raise RuntimeError(f"{version} is a pre-release. Pass -Prerelease if it really should become the latest GitLab release.")
        encoded_tag = urllib.parse.quote(tag, safe="")
        if not args["DryRun"]:
            exists = True
            try:
                api_request(f"{api}/releases/{encoded_tag}", headers)
            except Exception:
                exists = False
            if exists:
                raise RuntimeError(f"GitLab release {tag} already exists. Delete it first or raise the version.")

        keep = repo / "target" / "release-gitlab" / f"out-{version}"
        built = release_core.invoke_udm_release_build(
            repo, args["Ref"], commit, version, "release-gitlab", keep,
            "--certificate-oidc-issuer https://gitlab.com --certificate-identity-regexp '^https://gitlab.com/cino-group/udm//'",
            notes_file=notes_file, pfx_path=args["PfxPath"] or None,
            allow_unsigned=args["AllowUnsigned"], skip_tests=args["SkipTests"], dry_run=args["DryRun"],
        )
        out = Path(built["OutDir"])
        alias_dir = Path(built["AliasDir"])
        files = built["Files"]
        if "SHA256SUMS.txt" not in files:
            raise RuntimeError("release-core did not produce SHA256SUMS.txt")
        alias_files = built["AliasFiles"]
        notes = built["Notes"]
        sidecar_name = built["SidecarName"]
        alias_sidecar_name = built["AliasSidecarName"]
        setup = f"UDM-{version}-setup.exe"
        if args["DryRun"]:
            step("Dry run: nothing uploaded")
            for name in files + alias_files + ["release-notes.md"]:
                print("  " + name)
            print(f"Kept in {keep}")
            return 0

        step("Uploading to the GitLab package registry")
        stable = {setup: "UDM-setup.exe"}
        links = []
        for filename in files:
            url = f"{api}/packages/generic/udm/{version}/{urllib.parse.quote(filename)}"
            upload(url, headers, out / filename)
            print("  " + filename)
            path = stable.get(filename, filename)
            links.append({"name": filename, "url": url, "direct_asset_path": "/" + path, "link_type": "package" if filename in stable else "other"})
        for filename in alias_files:
            url = f"{api}/packages/generic/udm/{version}/{urllib.parse.quote(filename)}"
            upload(url, headers, alias_dir / filename)
            print("  " + filename)
            links.append({"name": filename, "url": url, "direct_asset_path": "/" + filename, "link_type": "package" if filename == "udm-setup.exe" else "other"})
        side_link = next((x for x in links if x["name"] == sidecar_name), None)
        if not side_link:
            raise RuntimeError("the sidecar was not added to the release")
        sidecar.test_versioned_sidecar_link(side_link, sidecar_name)
        alias_side_link = next((x for x in links if x["name"] == alias_sidecar_name), None)
        if not alias_side_link:
            raise RuntimeError("the lowercase alias sidecar was not added to the release")
        sidecar.test_versioned_sidecar_link(alias_side_link, alias_sidecar_name)

        step(f"Creating release {tag}")
        body = json.dumps({"name": f"UDM {version}", "tag_name": tag, "ref": commit, "description": notes, "assets": {"links": links}}, ensure_ascii=False).encode("utf-8")
        api_request(f"{api}/releases", headers, method="POST", data=body, content_type="application/json; charset=utf-8")

        step("Verifying the published notes")
        raw = api_request(f"{api}/releases/{encoded_tag}", headers, raw=True)
        stored = json.loads(raw.decode("utf-8")).get("description", "")
        if stored.rstrip() != notes.rstrip():
            raise RuntimeError("The stored GitLab release notes differ from the composed notes (encoding corruption in the publish chain).")
        print("Stored notes match the composed notes exactly.")
        print(f"Done: {args['GitLab']}/{args['Project']}/-/releases/{tag}")
        print(f"Latest installer: {args['GitLab']}/{args['Project']}/-/releases/permalink/latest/downloads/UDM-setup.exe")
        return 0
    except SystemExit:
        raise
    except Exception as exc:
        return exit_with_error(exc)


if __name__ == "__main__":
    raise SystemExit(main())
