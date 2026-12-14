#!/usr/bin/env python3
# Mirrors a published UDM GitHub release onto GitLab.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
import getpass
import importlib.util
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time
import urllib.parse
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from pscli import parse_ps_args, exit_with_error
import release_mirror_core
from release_mirror_core import GitHubClient, GitLabClient, MirrorRefused, Rollback


def load_module(name, filename):
    path = Path(__file__).resolve().with_name(filename)
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


release_core = load_module("release_core", "release-core.py")
sidecar = release_core.sidecar
sign_sums = load_module("sign_sums", "sign-sums.py")
USAGE = "Usage: release-gitlab-mirror.py -Tag <tag> [-GitHubRepo <owner/repo>] [-Project <group/project>] [-GitLab <url>] [-WaitMinutes <n>] [-DryRun] [-CleanupScratch]"


def step(text, out=print):
    out(f"\n== {text}")


def run(command):
    result = subprocess.run(command)
    if result.returncode != 0:
        raise RuntimeError(f"{command[0]} failed with exit code {result.returncode}")


def wait_for_github_release(tag, github, wait_minutes, out):
    deadline = time.time() + wait_minutes * 60
    last_error = None
    while True:
        try:
            release = github.get_release(tag)
        except Exception as exc:
            release = None
            last_error = exc
        if release is not None:
            return release
        if time.time() >= deadline:
            detail = f": {last_error}" if last_error else ""
            raise MirrorRefused(f"GitHub release {tag} not found{detail}")
        out("not there yet, waiting a minute")
        time.sleep(60)


def download_assets(assets, out_dir, github, out):
    paths = {}
    for asset in assets:
        name = asset.get("name")
        if not name:
            raise MirrorRefused("an unnamed GitHub asset cannot be mirrored")
        target = out_dir / name
        data = None
        last_error = None
        for attempt in range(1, 6):
            try:
                data = github.download(asset["browser_download_url"])
                break
            except Exception as exc:
                last_error = exc
                if "HTTP 404" in str(exc):
                    raise MirrorRefused(f"{name} could not be downloaded from GitHub: HTTP 404") from None
                if attempt >= 5:
                    break
                time.sleep(30 * attempt)
        if data is None:
            raise MirrorRefused(f"{name} could not be downloaded from GitHub: {last_error}")
        target.write_bytes(data)
        paths[name] = str(target)
        out("  " + name)
    return paths


def print_digest_rows(rows, out):
    out(f"{'name'} | {'github sha256'} | {'local sha256'} | result")
    for name, github_hex, local_hex, mark in rows:
        out(f"{name} | {github_hex} | {local_hex} | {mark}")


def verify_release_trust(tag, version, release, paths, out, github_repo):
    repo = Path(__file__).resolve().parent.parent
    verify = repo / "tools" / "signing" / "verify.py"
    thumb = release_core.cert_thumbprint(repo / "docs" / "signing" / "UDM-codesign.cer")
    gh_identity = sidecar.get_github_release_identity_regexp(github_repo, tag)
    setup_name = f"UDM-{version}-setup.exe"
    zip_names = sidecar.get_portable_zip_names(version)
    zip_name = zip_names["Primary"]
    sums_file = Path(paths["SHA256SUMS.txt"]) if "SHA256SUMS.txt" in paths else None
    if sums_file is None:
        raise RuntimeError("SHA256SUMS.txt is missing from the GitHub release")
    listed = []
    for line in sums_file.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        digest, name = line.split(None, 1)
        name = name.strip()
        if name not in paths:
            raise RuntimeError(f"{name} is listed in SHA256SUMS.txt but was not attached to the GitHub release")
        if sidecar.sha256_file(paths[name]).lower() != digest.lower():
            raise RuntimeError(f"{name} does not match SHA256SUMS.txt")
        listed.append(name)
        out(f"  {name} OK")
    for need in (setup_name, zip_name, "udm-setup.exe"):
        if need not in listed:
            raise RuntimeError(f"{need} is not listed in the GitHub SHA256SUMS.txt")
    if zip_name + ".sha256" not in paths:
        raise RuntimeError(f"the sidecar {zip_name}.sha256 is missing from the GitHub release")
    bundle_path = Path(paths.get("SHA256SUMS.txt.sigstore.json", str(sums_file) + ".sigstore.json"))
    if not bundle_path.is_file():
        raise RuntimeError("SHA256SUMS.txt.sigstore.json is missing from the GitHub release")
    cosign = os.environ.get("COSIGN_PATH") or shutil.which("cosign")
    if not cosign:
        raise RuntimeError("cosign is not available to verify the GitHub Sigstore bundle")
    result = subprocess.run([
        cosign, "verify-blob", "--bundle", str(bundle_path),
        "--certificate-oidc-issuer", "https://token.actions.githubusercontent.com",
        "--certificate-identity-regexp", gh_identity, str(sums_file),
    ])
    if result.returncode != 0:
        raise RuntimeError("Sigstore verification of the GitHub SHA256SUMS.txt failed")
    out("  SHA256SUMS.txt Sigstore signature OK (GitHub release workflow identity)")
    zip_path = paths[zip_name]
    sidecar.test_portable_sidecar(zip_path, paths[zip_name + ".sha256"], zip_name)
    out(f"  {zip_name}.sha256 OK")
    for target in (paths[setup_name], paths["udm-setup.exe"]):
        run([sys.executable, str(verify), "-Path", target, "-ExpectedThumbprint", thumb, "-ProjectName", "UDM"])
    check = repo / "target" / "release-gitlab-mirror" / f"{tag}-zip"
    shutil.rmtree(check, ignore_errors=True)
    check.mkdir(parents=True)
    with zipfile.ZipFile(zip_path) as archive:
        archive.extractall(check)
    exes = list(check.rglob("*.exe"))
    if not exes:
        raise RuntimeError("the portable zip carries no executables")
    for exe in exes:
        run([sys.executable, str(verify), "-Path", str(exe), "-ExpectedThumbprint", thumb, "-ProjectName", "UDM"])
    shutil.rmtree(check, ignore_errors=True)
    return setup_name, zip_name, zip_names["Alias"]


def compose_release_assets(paths, out_dir, version, zip_name, alias_zip_name, dry_run, out):
    alias_dir = out_dir / "alias"
    alias_dir.mkdir(exist_ok=True)
    sums_file = Path(paths["SHA256SUMS.txt"])
    zip_path = paths[zip_name]
    alias_zip = alias_dir / alias_zip_name
    shutil.copyfile(zip_path, alias_zip)
    alias_sidecar = sidecar.new_portable_sidecar(alias_zip, alias_dir)
    alias_sidecar_name = Path(alias_sidecar).name
    sidecar.test_portable_sidecar(alias_zip, alias_sidecar, alias_zip_name)
    original_bundle = Path(paths.get("SHA256SUMS.txt.sigstore.json", str(sums_file) + ".sigstore.json"))
    original_bundle.unlink(missing_ok=True)
    paths.pop("SHA256SUMS.txt.sigstore.json", None)
    lines = [x for x in sums_file.read_text(encoding="utf-8").splitlines() if x.strip()]
    lines.append(f"{sidecar.sha256_file(alias_zip)}  {alias_zip_name}")
    sums_file.write_text("\n".join(lines) + "\n", encoding="utf-8")
    paths[alias_zip_name] = str(alias_zip)
    paths[alias_sidecar_name] = alias_sidecar
    signed = False
    if not dry_run:
        signed = bool(sign_sums.sign_sha256_sums(sums_file))
        if os.environ.get("CI") and not signed:
            raise RuntimeError("the GitLab SHA256SUMS.txt could not be signed with Sigstore")
        if signed:
            paths["SHA256SUMS.txt.sigstore.json"] = str(sums_file) + ".sigstore.json"
    return signed, alias_sidecar_name


def make_link(api_base, version, name, setup_name):
    url = f"{api_base}/packages/generic/udm/{version}/{urllib.parse.quote(name)}"
    stable = {setup_name: "UDM-setup.exe"} if setup_name else {}
    is_package = name in stable or name == "udm-setup.exe"
    direct = stable.get(name, name)
    return {
        "name": name,
        "url": url,
        "direct_asset_path": "/" + direct,
        "link_type": "package" if is_package else "other",
    }


def expected_gitlab_files(digests, profile, paths, zip_name, alias_zip_name, alias_sidecar_name):
    expected = dict(digests)
    if profile != "release":
        return expected
    expected["SHA256SUMS.txt"] = None
    expected.pop("SHA256SUMS.txt.sigstore.json", None)
    if "SHA256SUMS.txt.sigstore.json" in paths:
        expected["SHA256SUMS.txt.sigstore.json"] = None
    expected[alias_zip_name] = digests[zip_name]
    expected[alias_sidecar_name] = None
    return expected


def upload_and_release(tag, version, release, paths, plan, link_names, digests, composed_names, gitlab, notes, setup_name, out):
    rollback = Rollback()
    try:
        step("Uploading to the GitLab package registry", out)
        api_base = getattr(gitlab, "api_base", "https://gitlab.invalid")
        for name in plan.upload:
            if name not in paths:
                raise RuntimeError(f"{name} is planned for upload but was not composed locally")
            gitlab.upload(version, name, Path(paths[name]).read_bytes())
            rollback.record_upload(version, name)
            files_now = gitlab.package_files(version)
            if name not in files_now:
                raise RuntimeError(f"{name} did not appear in the GitLab package registry after upload")
            package_id, file_id, _ = files_now[name]
            rollback.record_upload(version, name, package_id, file_id)
            out("  " + name)
        links = [make_link(api_base, version, name, setup_name) for name in sorted(set(link_names))]
        if setup_name:
            for sidecar_link in [x for x in links if x["name"].endswith(".sha256")]:
                sidecar.test_versioned_sidecar_link(sidecar_link, sidecar_link["name"])
        if plan.action == "create":
            step(f"Creating GitLab release {tag}", out)
            gitlab.create_release(tag, release.get("name"), notes, links)
            rollback.record_release(tag)
            step("Verifying the published notes", out)
            stored_release = gitlab.get_release(tag) or {}
            stored = stored_release.get("description", "")
            if stored.rstrip() != notes.rstrip():
                raise RuntimeError("The stored GitLab release notes differ from the composed notes (encoding corruption in the publish chain).")
            out("Stored notes match the composed notes exactly.")
        else:
            for link in links:
                gitlab.add_release_link(tag, link)
        if plan.upload:
            step("Reading the uploaded files back from GitLab", out)
            out("name | github sha256 | gitlab sha256 | EQUAL/composed")
            problems = []
            for name in plan.upload:
                gitlab_hex = release_mirror_core.sha256_bytes(gitlab.download(version, name))
                if name in composed_names:
                    local_hex = release_mirror_core.sha256_file(paths[name])
                    github_hex = "composed"
                    mark = "composed"
                    wanted = local_hex
                else:
                    github_hex = digests[name]
                    mark = "EQUAL"
                    wanted = digests[name]
                out(f"{name} | {github_hex} | {gitlab_hex} | {mark}")
                if gitlab_hex != wanted:
                    problems.append(f"{name}: read-back {gitlab_hex} differs from expected {wanted}")
            if problems:
                raise RuntimeError("GitLab read-back verification failed: " + "; ".join(problems))
    except Exception:
        if plan.action == "create" and not rollback.created_release_tag:
            try:
                if gitlab.get_release(tag) is not None:
                    rollback.record_release(tag)
            except Exception:
                pass
        if rollback.has_work():
            try:
                removed = rollback.undo(gitlab)
            except Exception as rollback_error:
                out(f"rollback incomplete: {rollback_error}")
                raise
            for item in removed:
                out(f"rollback removed {item}")
        raise


def mirror(tag, github, gitlab, workdir, wait_minutes, dry_run, out=print):
    try:
        profile = release_mirror_core.profile_for_tag(tag)
        version = tag[1:]
        step(f"Reading GitHub release {tag}", out)
        release = wait_for_github_release(tag, github, wait_minutes, out)
        if release.get("draft"):
            raise MirrorRefused(f"GitHub release {tag} is a draft: mirror only a published release")
        if profile == "scratch" and not release.get("prerelease"):
            raise MirrorRefused(f"scratch tag {tag} requires a GitHub prerelease; refusing a published full release")
        assets = release.get("assets", [])
        out(f"{release.get('name')}, {len(assets)} files")
        workdir = Path(workdir)
        shutil.rmtree(workdir, ignore_errors=True)
        workdir.mkdir(parents=True, exist_ok=True)
        paths = download_assets(assets, workdir, github, out)
        step("Verifying GitHub asset digests", out)
        digests = release_mirror_core.github_digests(release)
        rows = release_mirror_core.verify_local_against_digests(digests, paths)
        print_digest_rows(rows, out)

        setup_name = None
        zip_name = None
        alias_zip_name = None
        alias_sidecar_name = None
        signed = False
        composed_names = set()
        if profile == "release":
            step("Checking the files", out)
            github_repo = getattr(github, "repo", "iamcino/udm")
            setup_name, zip_name, alias_zip_name = verify_release_trust(tag, version, release, paths, out, github_repo)
            step("Composing the GitLab asset set", out)
            signed, alias_sidecar_name = compose_release_assets(paths, workdir, version, zip_name, alias_zip_name, dry_run, out)
            composed_names = {"SHA256SUMS.txt", alias_zip_name, alias_sidecar_name, "SHA256SUMS.txt.sigstore.json"}
        else:
            step("Scratch profile: uploading the GitHub asset set as-is", out)

        notes = f"{release.get('body','')}\n\nThe same files are published on GitHub: https://github.com/{getattr(github, 'repo', 'iamcino/udm')}/releases/tag/{tag}"
        if signed:
            project = getattr(gitlab, "project", "cino-group/udm")
            notes += f"\n\nOn GitLab, `SHA256SUMS.txt` also lists `{alias_zip_name}` and is signed under the GitLab job identity: `cosign verify-blob --bundle SHA256SUMS.txt.sigstore.json --certificate-oidc-issuer https://gitlab.com --certificate-identity-regexp '^https://gitlab.com/{project}//' SHA256SUMS.txt`."
        notes += "\n"
        if dry_run:
            step("Dry run: nothing uploaded", out)
            for name in sorted(paths):
                out("  " + name)
            out(f"Kept in {workdir}")
            return 0

        expected = expected_gitlab_files(digests, profile, paths, zip_name, alias_zip_name, alias_sidecar_name)
        existing_release = gitlab.get_release(tag)
        missing_links = []
        if existing_release is None:
            existing = None
        else:
            existing = {name: values[2] for name, values in gitlab.package_files(version).items()}
            existing_links = (existing_release.get("assets") or {}).get("links") or []
            existing_link_names = {link.get("name") for link in existing_links}
            missing_links = sorted(set(expected) - existing_link_names)
        plan = release_mirror_core.plan_existing(expected, existing)
        if plan.action == "noop" and missing_links:
            plan = release_mirror_core.Plan("repair", [])
        if plan.action == "noop":
            out(f"already mirrored, verified: {len(expected)} files equal")
            return 0
        link_names = plan.upload if plan.action == "create" else missing_links
        if plan.action == "repair":
            out(f"repairing mirror: {len(plan.upload)} missing file(s), {len(link_names)} missing link(s)")
        upload_and_release(tag, version, release, paths, plan, link_names, digests, composed_names, gitlab, notes, setup_name, out)
        if plan.action == "repair" and link_names:
            out(f"added {len(link_names)} missing release link(s)")
        gitlab_url = getattr(gitlab, "web_url", None)
        project = getattr(gitlab, "project", "cino-group/udm")
        if gitlab_url:
            out(f"Done: {gitlab_url}/{project}/-/releases/{tag}")
            out(f"Latest installer: {gitlab_url}/{project}/-/releases/permalink/latest/downloads/UDM-setup.exe")
        return 0
    except SystemExit:
        raise
    except Exception as exc:
        out(str(exc))
        return 1


def cleanup_scratch(tag, gitlab, out=print):
    try:
        if release_mirror_core.profile_for_tag(tag) != "scratch":
            raise MirrorRefused(f"CleanupScratch is only valid for scratch tags, not {tag}")
        version = tag[1:]
        if gitlab.get_release(tag) is not None:
            gitlab.delete_release(tag)
            out(f"deleted scratch release {tag}")
        files = gitlab.package_files(version)
        for name, (package_id, file_id, _sha) in sorted(files.items()):
            gitlab.delete_package_file(package_id, file_id)
            out(f"deleted scratch package file {name}")
        if gitlab.get_release(tag) is not None:
            raise RuntimeError(f"scratch release {tag} still exists after cleanup")
        remaining = gitlab.package_files(version)
        if remaining:
            raise RuntimeError(f"scratch package files remain after cleanup: {', '.join(sorted(remaining))}")
        out("scratch cleanup proof: release 404, package files 0")
        return 0
    except SystemExit:
        raise
    except Exception as exc:
        out(str(exc))
        return 1


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        args = parse_ps_args(argv, {"Tag": "", "GitHubRepo": "iamcino/udm", "Project": os.environ.get("CI_PROJECT_PATH", "cino-group/udm"), "GitLab": os.environ.get("CI_SERVER_URL", "https://gitlab.com"), "WaitMinutes": 0, "DryRun": False, "CleanupScratch": False}, mandatory=("Tag",), usage=USAGE)
        tag = args["Tag"]
        profile = release_mirror_core.profile_for_tag(tag)
        if args["CleanupScratch"] and profile != "scratch":
            raise MirrorRefused(f"CleanupScratch is only valid for scratch tags, not {tag}")
        if os.environ.get("CI_COMMIT_TAG") and os.environ["CI_COMMIT_TAG"] != tag:
            raise RuntimeError(f"pipeline tag {os.environ['CI_COMMIT_TAG']} differs from -Tag {tag}")
        repo = Path(__file__).resolve().parent.parent
        api = f"{args['GitLab']}/api/v4/projects/{urllib.parse.quote(args['Project'], safe='')}"
        os.environ["CODESIGN_PROJECT_NAME"] = "UDM"
        token = os.environ.get("GITLAB_TOKEN")
        token_file = Path(os.environ.get("LOCALAPPDATA", "")) / "UDM-release" / "gitlab-token.clixml"
        if not token and token_file.is_file():
            token = release_core.signing_common.read_password(token_file)
        headers = {"PRIVATE-TOKEN": token} if token else {}
        if not token and os.environ.get("CI_JOB_TOKEN"):
            headers = {"JOB-TOKEN": os.environ["CI_JOB_TOKEN"]}
        elif not token and not args["DryRun"]:
            token = getpass.getpass("GitLab access token (scope: api): ")
            headers = {"PRIVATE-TOKEN": token}
        gh_headers = {}
        if os.environ.get("GITHUB_TOKEN"):
            gh_headers["Authorization"] = "Bearer " + os.environ["GITHUB_TOKEN"]
        github = GitHubClient(None, args["GitHubRepo"], gh_headers)
        gitlab = GitLabClient(None, api, headers)
        gitlab.project = args["Project"]
        gitlab.web_url = args["GitLab"]
        if args["CleanupScratch"]:
            return cleanup_scratch(tag, gitlab)
        out = repo / "target" / "release-gitlab-mirror" / tag
        return mirror(tag, github, gitlab, out, args["WaitMinutes"], args["DryRun"])
    except SystemExit:
        raise
    except Exception as exc:
        return exit_with_error(exc)


if __name__ == "__main__":
    raise SystemExit(main())
