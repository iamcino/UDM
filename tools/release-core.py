# Shared build/sign/package core for the UDM release scripts.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
from __future__ import annotations

import base64
import getpass
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import zipfile


# Long-running throughput tests the release test pass leaves to
# battery-nightly.yml. Must match the --skip list of the Linux test leg in
# .github/workflows/ci.yml (tools/test-release-github-build.py checks it).
RELEASE_TEST_SKIPS = (
    "unlimited_file_override_obeys_app_cap",
    "windowed_workloads_survive_full_attempt_exposure",
    "live_cap_edits_integrate_piecewise_rate",
    "queue_membership_and_pause_wake_budget_sleepers",
    "cancel_while_asleep_and_after_grant",
    "stalled_origin_fails_while_throttled_tasks_complete",
    "resume_and_retry_keep_hashes_under_cap",
    "zero_ready_workers_do_not_spin",
    "tiny_real_limit_progresses",
    "composed_caps_charge_each_scope_once",
    "real_segmented_measurement_battery",
)

def load_module(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


TOOLS = Path(__file__).resolve().parent
sidecar = load_module("release_sidecar", TOOLS / "release-sidecar.py")
changelog_tool = load_module("changelog_tool", TOOLS / "changelog-tool.py")
extension_change = load_module("extension_change", TOOLS / "extension_change.py")
sys.path.insert(0, str(TOOLS / "signing"))
try:
    import common as signing_common
finally:
    try:
        sys.path.remove(str(TOOLS / "signing"))
    except ValueError:
        pass

UDM_PRIVATE_DOCS = r"(?i)(^|/)(AGENTS?\.md|AGENT_START_HERE\.md|note_for_agents?\.md|dev-log\.md|PRIVATE_DOCS[^/]*)$|^review-artifacts/|(^|/)\.env(\.|$)|\.(pfx|p12|pem|key|redb)$|(^|/)\.signing/"


def step(text):
    print(f"\n== {text}")


def run_git(repo, *args, check=True):
    result = subprocess.run(["git", "-C", str(repo), *args], capture_output=True)
    if check and result.returncode != 0:
        detail = (result.stdout + result.stderr).decode("utf-8", errors="replace").strip()
        raise RuntimeError(f"git {' '.join(args)} failed with exit code {result.returncode}" + (f": {detail}" if detail else ""))
    return result


def git_text(repo, *args):
    result = run_git(repo, *args)
    return result.stdout.decode("utf-8", errors="replace").strip()


def quiet_git(repo, *args):
    return subprocess.run(["git", "-C", str(repo), *args], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode


def cert_thumbprint(path):
    raw = Path(path).read_bytes()
    if raw.startswith(b"-----BEGIN"):
        raw = base64.b64decode(b"".join(raw.splitlines()[1:-1]))
    return hashlib.sha1(raw).hexdigest().upper()


def get_udm_release_source(repo, ref, leak_hint="Release from the GitLab clone, after tools\\publish-gitlab-snapshot.py."):
    result = run_git(repo, "rev-parse", "--verify", f"{ref}^{{commit}}", check=False)
    commit = result.stdout.decode("utf-8", errors="replace").strip()
    if result.returncode != 0 or not commit:
        raise RuntimeError(f"Unknown ref {ref}")
    files = git_text(repo, "ls-tree", "-r", "--name-only", commit).splitlines()
    leak = [x for x in files if re.search(UDM_PRIVATE_DOCS, x)]
    if leak:
        raise RuntimeError(f"{ref} contains private documents ({leak[0]}, ...). {leak_hint}")
    cargo = git_text(repo, "show", f"{commit}:Cargo.toml")
    match = re.search(r'(?ms)^\[workspace\.package\].*?^version\s*=\s*"([^"]+)"', cargo)
    if not match:
        raise RuntimeError("No workspace version in Cargo.toml")
    version = match.group(1)
    return {"Commit": commit, "Version": version, "Tag": "v" + version}


def get_section(path, version):
    path = Path(path)
    if not path.is_file():
        return None
    section = []
    found = False
    pattern = re.compile(r"^## \[?v?" + re.escape(version) + r"\]?(\s|$)")
    for line in path.read_text(encoding="utf-8").splitlines():
        if line.startswith("## "):
            if found:
                break
            found = bool(pattern.match(line))
        elif found:
            section.append(line)
    if found:
        return "\n".join(section).strip()
    return None


def cert_in_user_store(thumbprint):
    store = signing_common.store_open()
    try:
        cert = signing_common.find_cert(store, thumbprint)
        if cert:
            signing_common.free_cert(cert)
            return True
        return False
    finally:
        signing_common.store_close(store)


def previous_release_base(repo, commit):
    result = run_git(repo, "describe", "--tags", "--abbrev=0", "--match", "v[0-9]*", commit + "^", check=False)
    base = result.stdout.decode("utf-8", errors="replace").strip()
    if result.returncode == 0 and base:
        return base
    return commit + "~1"


def invoke_udm_release_build(repo, ref, commit, version, work_name, out_dir, sigstore_identity,
                             notes_file=None, pfx_path=None, allow_unsigned=False, skip_tests=False, dry_run=False):
    repo = Path(repo).resolve()
    work = repo / "target" / work_name / ("src-" + commit[:8])
    step(f"Preparing a clean copy of {ref}")
    if work.exists():
        subprocess.run(["git", "-C", str(repo), "worktree", "remove", "--force", str(work)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        shutil.rmtree(work, ignore_errors=True)
    result = subprocess.run(["git", "-C", str(repo), "worktree", "add", "--detach", str(work), commit])
    if result.returncode != 0:
        raise RuntimeError(f"git worktree add failed with exit code {result.returncode}")

    try:
        # Notes before the long build.
        if notes_file:
            notes = Path(notes_file).read_text(encoding="utf-8").strip()
        else:
            if not get_section(work / "CHANGELOG.md", version):
                if not dry_run:
                    raise RuntimeError(f"No release notes: pass -NotesFile, or add a '## {version}' section to CHANGELOG.md.")
                notes = f"(dry run: no CHANGELOG.md section for {version})"
            else:
                base = previous_release_base(repo, commit)
                decision = extension_change.decide(work, base=base, head=commit)
                _vi_text, _en_text, combined = changelog_tool.compose_notes(work, version, decision)
                source = changelog_tool.read_source_sections(work, version)
                changelog_tool.check_notes(source, combined, decision)
                notes = combined.strip()

        # Signing key before the long build.
        env = os.environ.copy()
        env["CODESIGN_PROJECT_NAME"] = "UDM"
        cer = work / "docs" / "signing" / "UDM-codesign.cer"
        build_args = ["-NoSlintCompile"]
        thumb = None
        if allow_unsigned:
            print("UNSIGNED release (-AllowUnsigned): only with the owner's approval for this release")
        else:
            if not cer.is_file():
                raise RuntimeError(f"{ref} has no docs\\signing\\UDM-codesign.cer, so it cannot be signed. Publish a snapshot that has it.")
            thumb = cert_thumbprint(cer)
            build_args.append("-Sign")
            if cert_in_user_store(thumb):
                print(f"Signing with certificate {thumb} in CurrentUser\\My")
            else:
                local_pfx = repo / ".signing" / "UDM-codesign.pfx"
                if not pfx_path and local_pfx.is_file():
                    pfx_path = str(local_pfx)
                if not pfx_path:
                    raise RuntimeError(f"No signing key: certificate {thumb} is not in CurrentUser\\My and no PFX was given (-PfxPath). Pass -AllowUnsigned only with the owner's approval.")
                if not env.get("UDM_SIGN_PFX_PASSWORD"):
                    pw_file = Path(os.environ.get("LOCALAPPDATA", "")) / "UDM-signing" / "pfx-password.clixml"
                    if pw_file.is_file():
                        env["UDM_SIGN_PFX_PASSWORD"] = signing_common.read_password(pw_file)
                    else:
                        env["UDM_SIGN_PFX_PASSWORD"] = getpass.getpass("PFX password: ")
                pfx_path = str(Path(pfx_path).resolve(strict=True))
                build_args += ["-PfxPath", pfx_path]
                print(f"Signing with {pfx_path} (pinned {thumb})")

        if not shutil.which("makensis"):
            nsis = None
            for candidate in (Path(os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)")) / "NSIS", Path(os.environ.get("ProgramFiles", r"C:\Program Files")) / "NSIS"):
                if (candidate / "makensis.exe").is_file():
                    nsis = str(candidate)
                    break
            if not nsis:
                raise RuntimeError('NSIS 3 not found. Run "winget install NSIS.NSIS" and try again.')
            env["PATH"] = nsis + os.pathsep + env.get("PATH", "")
        if not skip_tests:
            step("Testing")
            # The b3 measurement battery runs for ~30 minutes on a Windows
            # runner and pushed the release job toward its timeout. CI skips
            # the same tests and battery-nightly.yml runs them every night.
            skips = [arg for name in RELEASE_TEST_SKIPS for arg in ("--skip", name)]
            result = subprocess.run(["cargo", "test", "--workspace", "--locked", "--no-default-features", "--", *skips], cwd=work, env=env)
            if result.returncode != 0:
                raise RuntimeError(f"cargo failed with exit code {result.returncode}")
        step("Building and packaging (packaging\\windows\\build.py)")
        try:
            result = subprocess.run([sys.executable, str(work / "packaging" / "windows" / "build.py"), *build_args], cwd=work, env=env)
            if result.returncode != 0:
                raise RuntimeError(f"build.py failed with exit code {result.returncode}")
        finally:
            env.pop("UDM_SIGN_PFX_PASSWORD", None)

        dist = work / "dist"
        setup = f"UDM-{version}-setup.exe"
        zip_names = sidecar.get_portable_zip_names(version)
        zip_name = zip_names["Primary"]
        ext_chrome = f"udm-extension-chrome-{version}.zip"
        ext_firefox = f"udm-extension-firefox-{version}.zip"
        for filename in (setup, zip_name, ext_chrome, ext_firefox):
            if not (dist / filename).is_file():
                raise RuntimeError(f"build.py did not produce {filename}")

        out = work / "release-out"
        out.mkdir(parents=True, exist_ok=True)
        for filename in (setup, zip_name, ext_chrome, ext_firefox):
            shutil.copyfile(dist / filename, out / filename)
        shutil.copyfile(work / "LICENSE", out / "LICENSE")
        if thumb:
            step("Checking signatures against the pinned certificate")
            verify = work / "tools" / "signing" / "verify.py"
            def verify_file(path, json_path=None):
                command = [sys.executable, str(verify), "-Path", str(path), "-ExpectedThumbprint", thumb, "-ProjectName", "UDM"]
                if json_path:
                    command += ["-JsonPath", str(json_path)]
                result = subprocess.run(command, cwd=work)
                if result.returncode != 0:
                    raise RuntimeError(f"verify.py failed for {path} with exit code {result.returncode}")
            verify_file(dist / "UDM.exe", out / "udm-signature.json")
            verify_file(dist / "UDM-cli.exe")
            verify_file(dist / "UDM-host.exe")
            verify_file(out / setup, out / f"udm-{version}-setup-signature.json")
            check = work / "zip-check"
            shutil.rmtree(check, ignore_errors=True)
            check.mkdir(parents=True)
            with zipfile.ZipFile(out / zip_name) as archive:
                archive.extractall(check)
            for exe in check.rglob("*.exe"):
                verify_file(exe)
            shutil.copyfile(cer, out / cer.name)

        alias_dir = out / "alias"
        alias_dir.mkdir(parents=True, exist_ok=True)
        alias_zip = zip_names["Alias"]
        shutil.copyfile(out / zip_name, alias_dir / alias_zip)
        alias_setup = "udm-setup.exe"
        shutil.copyfile(out / setup, alias_dir / alias_setup)
        lines = []
        for filename in (setup, zip_name, ext_chrome, ext_firefox):
            lines.append(f"{sidecar.sha256_file(out / filename)}  {filename}")
        lines.append(f"{sidecar.sha256_file(alias_dir / alias_zip)}  {alias_zip}")
        lines.append(f"{sidecar.sha256_file(alias_dir / alias_setup)}  {alias_setup}")
        (out / "SHA256SUMS.txt").write_text("\n".join(lines) + "\n", encoding="utf-8")
        for line in lines:
            print("  " + line)
        sidecar_path = sidecar.new_portable_sidecar(out / zip_name, out)
        sidecar_name = Path(sidecar_path).name
        print("  " + sidecar_name)
        alias_sidecar = sidecar.new_portable_sidecar(alias_dir / alias_zip, alias_dir)
        alias_sidecar_name = Path(alias_sidecar).name
        print("  " + alias_sidecar_name)

        sign_sums = load_module("sign_sums", TOOLS / "sign-sums.py")
        sums_signed = bool(sign_sums.sign_sha256_sums(out / "SHA256SUMS.txt"))

        notes += (
            f"\n\n---\n\nRun `{setup}` to install for all users on this machine (the default; Windows asks for administrator approval once). "
            f"To install for your own account only, run it with `/PERUSER` instead. Or unzip `{zip_name}` and run `UDM.exe` (portable: data stays next to the program). Windows 11 x64. "
            f"The browser extension is inside both packages (the extension folder) and also attached below on its own (`{ext_chrome}`, `{ext_firefox}`).\n\n"
        )
        if thumb:
            notes += f"Signed with the self-signed UDM code signing certificate, thumbprint `{thumb}` (`UDM-codesign.cer` in this release). Windows does not know this certificate, so SmartScreen may still warn the first time. "
        else:
            notes += "**This release is not code signed.** Windows SmartScreen may warn the first time. "
        notes += "Check the files against `SHA256SUMS.txt`."
        if sums_signed:
            notes += f" `SHA256SUMS.txt` itself is signed with Sigstore (keyless): verify with `cosign verify-blob --bundle SHA256SUMS.txt.sigstore.json {sigstore_identity} SHA256SUMS.txt`."
        notes += "\n"
        (out / "release-notes.md").write_text(notes, encoding="utf-8", newline="\n")

        out_dir = Path(out_dir)
        shutil.rmtree(out_dir, ignore_errors=True)
        out_dir.parent.mkdir(parents=True, exist_ok=True)
        shutil.move(str(out), str(out_dir))
        return {
            "OutDir": str(out_dir),
            "AliasDir": str(out_dir / "alias"),
            "Files": [p.name for p in out_dir.iterdir() if p.is_file() and p.name != "release-notes.md"],
            "AliasFiles": [p.name for p in (out_dir / "alias").iterdir() if p.is_file()],
            "Notes": notes,
            "Thumbprint": thumb,
            "SumsSigned": sums_signed,
            "SidecarName": sidecar_name,
            "AliasSidecarName": alias_sidecar_name,
        }
    finally:
        subprocess.run(["git", "-C", str(repo), "worktree", "remove", "--force", str(work)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
