#!/usr/bin/env python3
# Builds, signs, packages and publishes a UDM release on GitHub's hosted runner.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
import importlib.util
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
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

USAGE = "Usage: release-github-build.py [-Repo <dir>] [-Ref <ref>] [-Tag <tag>] [-NotesFile <file>] [-PfxPath <file>] [-MainRef <remote/branch>] [-DistDir <dir>] [-GitHubRepo <owner/repo>] [-AllowUnsigned] [-SkipTests] [-DryRun] [-Publish]"


def step(text):
    print(f"\n== {text}")


def run(command, cwd=None):
    result = subprocess.run(command, cwd=cwd)
    if result.returncode != 0:
        raise RuntimeError(f"{command[0]} failed with exit code {result.returncode}")
    return result


def notes_match(stored, composed):
    """Compare release notes ignoring line-ending form only.

    The composed notes are written with LF endings, but a host may store
    or return the body in CRLF form (the v0.6.1 publish hit exactly that:
    GitHub stored the CRLF form of an otherwise identical body and the
    raw comparison failed the run after the release was already live).
    Any content difference still fails the check.
    """
    def normalize(value):
        return value.replace("\r\n", "\n").rstrip()
    return normalize(stored) == normalize(composed)


def gh_release_exists(tag, repo):
    return subprocess.run(["gh", "release", "view", tag, "--repo", repo], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        args = parse_ps_args(argv, {
            "Repo": str(Path(__file__).resolve().parent.parent), "Ref": "", "Tag": "",
            "NotesFile": "", "PfxPath": "", "MainRef": "origin/main", "DistDir": "",
            "GitHubRepo": os.environ.get("GITHUB_REPOSITORY", "iamcino/udm"),
            "AllowUnsigned": False, "SkipTests": False, "DryRun": False, "Publish": False,
        }, usage=USAGE)
        repo = Path(args["Repo"]).resolve()
        dist_dir = Path(args["DistDir"]) if args["DistDir"] else repo / "dist"
        notes_file = str(Path(args["NotesFile"]).resolve()) if args["NotesFile"] else None
        ref = args["Ref"]
        tag = args["Tag"]
        identity_regexp = "^https://github\\.com/" + re.escape(args["GitHubRepo"]) + "/\\.github/workflows/release\\.yml@"
        identity_flags = "--certificate-oidc-issuer https://token.actions.githubusercontent.com --certificate-identity-regexp '" + identity_regexp + "'"

        if args["Publish"]:
            if not tag:
                raise RuntimeError("-Publish needs -Tag")
            if args["DryRun"]:
                raise RuntimeError("-Publish and -DryRun exclude each other")
            if args["AllowUnsigned"]:
                raise RuntimeError("-Publish never publishes unsigned files")
            if ref and ref != tag:
                raise RuntimeError(f"-Publish publishes the tag; -Ref {ref} differs from -Tag {tag}")
            ref = tag
        if not ref:
            raise RuntimeError("Pass -Ref (the release tag, or a main commit with -DryRun)")
        if not tag:
            probe = subprocess.run(["git", "-C", str(repo), "rev-parse", "--verify", "--quiet", f"refs/tags/{ref}"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            if probe.returncode == 0:
                tag = ref
        if not tag and not args["DryRun"]:
            raise RuntimeError(f"{ref} is not a tag: only a tag can be built for release (use -DryRun for an untagged main commit)")

        step(f"Checking {ref}")
        src = release_core.get_udm_release_source(repo, ref, leak_hint="A public release tree must not carry them.")
        commit = src["Commit"]
        version = src["Version"]
        try:
            main_remote, main_branch = args["MainRef"].split("/", 1)
        except ValueError:
            raise RuntimeError(f"-MainRef must be <remote>/<branch>, got {args['MainRef']}") from None
        if tag:
            if not re.fullmatch(r"v\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?", tag):
                raise RuntimeError(f"{tag} is not a release tag (v<major>.<minor>.<patch>)")
            tag_commit_result = subprocess.run(["git", "-C", str(repo), "rev-parse", "--verify", "--quiet", f"refs/tags/{tag}^{{commit}}"], capture_output=True)
            tag_commit = tag_commit_result.stdout.decode().strip()
            if tag_commit_result.returncode != 0 or not tag_commit:
                raise RuntimeError(f"Tag {tag} does not exist in {repo}")
            if tag_commit != commit:
                raise RuntimeError(f"-Ref {ref} ({commit}) is not the commit of tag {tag} ({tag_commit})")
            remote = subprocess.run(["git", "-C", str(repo), "ls-remote", "--tags", main_remote, f"refs/tags/{tag}", f"refs/tags/{tag}^{{}}"], capture_output=True)
            lines = remote.stdout.decode("utf-8", errors="replace").splitlines()
            if remote.returncode != 0 or not lines:
                raise RuntimeError(f"Tag {tag} was not found on {main_remote}")
            peeled = next((x for x in lines if x.endswith("^{}")), lines[0])
            remote_commit = peeled.split()[0]
            if remote_commit != commit:
                raise RuntimeError(f"Local tag {tag} ({commit}) differs from {main_remote}'s tag {tag} ({remote_commit}): refresh the local tag first")
            if tag != "v" + version:
                raise RuntimeError(f"Tag {tag} does not match the Cargo.toml workspace version {version}")
        release_core.quiet_git(repo, "fetch", "--quiet", main_remote, main_branch)
        if release_core.quiet_git(repo, "merge-base", "--is-ancestor", commit, args["MainRef"]) != 0:
            raise RuntimeError(f"{commit} is not reachable from {args['MainRef']}: a release is built only from main")
        label = f"tag {tag}" if tag else "UNTAGGED dry run (not publishable)"
        print(f"Version {version}, {label}, commit {commit} (on {args['MainRef']})")

        if not args["Publish"]:
            built = release_core.invoke_udm_release_build(
                repo, ref, commit, version, "release-github", dist_dir, identity_flags,
                notes_file=notes_file, pfx_path=args["PfxPath"] or None,
                allow_unsigned=args["AllowUnsigned"], skip_tests=args["SkipTests"], dry_run=args["DryRun"],
            )
            info = {
                "tag": tag, "commit": commit, "version": version,
                "signed": bool(built["Thumbprint"]), "thumbprint": built["Thumbprint"],
                "sumsSigned": built["SumsSigned"], "dryRun": bool(args["DryRun"]),
            }
            (dist_dir / "release-build.json").write_text(json.dumps(info) + "\n", encoding="utf-8")
            step("Dry run: nothing published" if args["DryRun"] else f"Built; publish with -Publish -Tag {tag}")
            for name in built["Files"] + ["alias\\" + x for x in built["AliasFiles"]] + ["release-notes.md"]:
                print("  " + name)
            print(f"In {dist_dir}")
            return 0

        # Verify dist before publishing.
        step(f"Verifying {dist_dir} for {tag}")
        info_path = dist_dir / "release-build.json"
        if not info_path.is_file():
            raise RuntimeError(f"{info_path} is missing: build with this script first")
        info = json.loads(info_path.read_text(encoding="utf-8"))
        if info.get("dryRun"):
            raise RuntimeError("dist was built with -DryRun; build it again for release")
        if info.get("commit") != commit or info.get("version") != version:
            raise RuntimeError(f"dist was built from {info.get('commit')} ({info.get('version')}), not {tag} ({commit})")
        alias_dir = dist_dir / "alias"
        setup_name = f"UDM-{version}-setup.exe"
        zip_names = sidecar.get_portable_zip_names(version)
        zip_name = zip_names["Primary"]
        alias_zip_name = zip_names["Alias"]

        def dist_dir_for(name):
            return alias_dir if name in (alias_zip_name, "udm-setup.exe") else dist_dir

        def dist_path(name, directory=None):
            return sidecar.resolve_dist_file(directory or dist_dir_for(name), name)

        sums_file = dist_dir / "SHA256SUMS.txt"
        if not sums_file.is_file():
            raise RuntimeError("SHA256SUMS.txt is missing from dist")
        listed = []
        for line in sums_file.read_text(encoding="utf-8").splitlines():
            if not line.strip():
                continue
            digest, name = line.split(None, 1)
            path = dist_path(name.strip())
            if not path:
                raise RuntimeError(f"{name.strip()} is listed in SHA256SUMS.txt but is not in dist")
            if sidecar.sha256_file(path).lower() != digest.lower():
                raise RuntimeError(f"{name.strip()} does not match SHA256SUMS.txt")
            listed.append(name.strip())
            print(f"  {name.strip()} OK")
        for need in (setup_name, zip_name, alias_zip_name, "udm-setup.exe"):
            if need not in listed:
                raise RuntimeError(f"{need} is not listed in SHA256SUMS.txt")
        bundle_path = Path(str(sums_file) + ".sigstore.json")
        if not bundle_path.is_file():
            raise RuntimeError("SHA256SUMS.txt.sigstore.json is missing: the hosted build must sign the listing")
        cosign = os.environ.get("COSIGN_PATH") or shutil.which("cosign")
        if not cosign:
            raise RuntimeError("cosign is not available to verify the Sigstore bundle")
        run([cosign, "verify-blob", "--bundle", str(bundle_path), "--certificate-oidc-issuer", "https://token.actions.githubusercontent.com", "--certificate-identity-regexp", identity_regexp, str(sums_file)])
        print("  SHA256SUMS.txt Sigstore signature OK")
        for z, zdir in ((zip_name, dist_dir), (alias_zip_name, alias_dir)):
            sidecar_name = z + ".sha256"
            sidecar_path = sidecar.resolve_dist_file(zdir, sidecar_name)
            if not sidecar_path:
                raise RuntimeError(f"the sidecar {sidecar_name} is missing from dist")
            sidecar.test_portable_sidecar(sidecar.resolve_dist_file(zdir, z), sidecar_path, z)
            sidecar.test_versioned_sidecar_link({"direct_asset_path": "/" + sidecar_name}, z + ".sha256")
            print(f"  {sidecar_name} OK")

        os.environ["CODESIGN_PROJECT_NAME"] = "UDM"
        verify = repo / "tools" / "signing" / "verify.py"
        thumb = release_core.cert_thumbprint(repo / "docs" / "signing" / "UDM-codesign.cer")
        def verify_file(path):
            run([sys.executable, str(verify), "-Path", str(path), "-ExpectedThumbprint", thumb, "-ProjectName", "UDM"])
        verify_file(dist_path(setup_name, dist_dir))
        verify_file(dist_path("udm-setup.exe", alias_dir))
        check = repo / "target" / "release-github" / f"{tag}-zip"
        shutil.rmtree(check, ignore_errors=True)
        check.mkdir(parents=True, exist_ok=True)
        with zipfile.ZipFile(dist_path(zip_name, dist_dir)) as archive:
            archive.extractall(check)
        exes = list(check.rglob("*.exe"))
        if not exes:
            raise RuntimeError("the portable zip carries no executables")
        for exe in exes:
            verify_file(exe)
        shutil.rmtree(check, ignore_errors=True)

        if gh_release_exists(tag, args["GitHubRepo"]):
            raise RuntimeError(f"GitHub release {tag} already exists in {args['GitHubRepo']}.")

        step(f"Creating GitHub release {tag}")
        stage = repo / "target" / "release-github" / f"publish-{tag}"
        shutil.rmtree(stage, ignore_errors=True)
        stage.mkdir(parents=True, exist_ok=True)
        skip = {"release-notes.md", "release-build.json", "SHA256SUMS.txt.sigstore.json", alias_zip_name, alias_zip_name + ".sha256"}
        for file in list(dist_dir.iterdir()) + list(alias_dir.iterdir()):
            if file.is_file() and file.name not in skip:
                shutil.copyfile(file, stage / file.name)
        upload_names = [p.name for p in stage.iterdir() if p.is_file()]
        kept = []
        for line in sums_file.read_text(encoding="utf-8").splitlines():
            parts = line.split(None, 1)
            if len(parts) < 2 or parts[1].strip() in upload_names:
                kept.append(line)
        stage_sums = stage / "SHA256SUMS.txt"
        stage_sums.write_text("\n".join(kept) + "\n", encoding="utf-8")
        if not sign_sums.sign_sha256_sums(stage_sums):
            raise RuntimeError("the GitHub SHA256SUMS.txt could not be signed with Sigstore")
        files = [str(p) for p in stage.iterdir() if p.is_file()]
        notes_path = dist_dir / "release-notes.md"
        text = notes_path.read_text(encoding="utf-8")
        command = ["gh", "release", "create", tag, *files, "--repo", args["GitHubRepo"], "--verify-tag", "--title", f"UDM {version}", "--notes-file", str(notes_path)]
        if "-" in version:
            command.append("--prerelease")
        run(command)

        step("Verifying the published notes")
        gh_token = os.environ.get("GH_TOKEN")
        if not gh_token:
            token_result = subprocess.run(["gh", "auth", "token"], capture_output=True)
            gh_token = token_result.stdout.decode("utf-8", errors="replace").strip()
        req = urllib.request.Request(
            f"https://api.github.com/repos/{args['GitHubRepo']}/releases/tags/{urllib.parse.quote(tag, safe='')}",
            headers={"Authorization": "Bearer " + gh_token, "Accept": "application/vnd.github+json", "User-Agent": "udm-release-build"},
        )
        with urllib.request.urlopen(req) as response:
            gh_body = json.loads(response.read().decode("utf-8")).get("body", "")
        if not notes_match(gh_body, text):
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
