#!/usr/bin/env python3
# Offline checks for the automatic GitLab mirror. No network, no publish.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
import hashlib
import importlib.util
from pathlib import Path
import shutil
import sys
import tempfile
import uuid

sys.path.insert(0, str(Path(__file__).resolve().parent))
import release_mirror_core


def load_mirror():
    path = Path(__file__).resolve().with_name("release-gitlab-mirror.py")
    spec = importlib.util.spec_from_file_location("release_gitlab_mirror", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def fixture_files():
    files = {
        "alpha.bin": b"alpha fixture bytes\n",
        "beta.bin": b"beta fixture bytes\x00\x01\n",
        "gamma.txt": "gamma fixture text\n".encode("utf-8"),
    }
    sums = "".join(f"{sha256(data)}  {name}\n" for name, data in sorted(files.items()))
    files["SHA256SUMS.txt"] = sums.encode("utf-8")
    return files


def make_release(files, prerelease=True, draft=False):
    assets = []
    for name in sorted(files):
        assets.append({
            "name": name,
            "browser_download_url": "github-file://" + name,
            "digest": "sha256:" + sha256(files[name]),
        })
    return {
        "name": "scratch fixture",
        "body": "scratch notes",
        "draft": draft,
        "prerelease": prerelease,
        "assets": assets,
    }


class FakeGitHub:
    def __init__(self, release, files):
        self.release = release
        self.files = dict(files)
        self.repo = "owner/repo"

    def get_release(self, tag):
        return self.release

    def download(self, url):
        name = url.removeprefix("github-file://")
        if name not in self.files:
            raise RuntimeError(f"GET {url} failed with HTTP 404")
        return self.files[name]


class FakeGitLab:
    def __init__(self):
        self.api_base = "fake-gitlab/api"
        self.project = "group/project"
        self.web_url = "fake-gitlab"
        self.releases = {}
        self.files = {}
        self.uploads = []
        self.create_calls = 0
        self.added_links = []
        self.deleted_files = []
        self.deleted_releases = []
        self.corrupt_downloads = set()
        self.next_package_id = 100
        self.next_file_id = 1000

    def get_release(self, tag):
        return self.releases.get(tag)

    def _version_files(self, version):
        return self.files.setdefault(version, {})

    def package_files(self, version):
        return {
            name: (item["package_id"], item["file_id"], sha256(item["data"]))
            for name, item in sorted(self.files.get(version, {}).items())
        }

    def upload(self, version, name, data):
        version_files = self._version_files(version)
        if not version_files:
            self.next_package_id += 1
            package_id = self.next_package_id
        else:
            package_id = next(iter(version_files.values()))["package_id"]
        self.next_file_id += 1
        version_files[name] = {"package_id": package_id, "file_id": self.next_file_id, "data": bytes(data)}
        self.uploads.append((version, name))

    def download(self, version, name):
        data = self.files[version][name]["data"]
        if name in self.corrupt_downloads:
            return data + b"corrupted"
        return data

    def delete_package_file(self, package_id, file_id):
        for version_files in self.files.values():
            for name, item in list(version_files.items()):
                if item["package_id"] == package_id and item["file_id"] == file_id:
                    del version_files[name]
                    self.deleted_files.append(name)
                    return
        raise RuntimeError(f"package file {package_id}/{file_id} not found")

    def create_release(self, tag, name, description, links):
        self.create_calls += 1
        self.releases[tag] = {"name": name, "description": description, "assets": {"links": list(links)}}

    def add_release_link(self, tag, link):
        self.added_links.append(link)
        self.releases[tag]["assets"]["links"].append(dict(link))

    def delete_release(self, tag):
        if tag not in self.releases:
            raise RuntimeError(f"release {tag} not found")
        del self.releases[tag]
        self.deleted_releases.append(tag)


def expect_failure(fn, fragment, message):
    try:
        fn()
    except Exception as exc:
        if fragment in str(exc):
            return
    raise RuntimeError(message)


def assert_true(condition, message):
    if not condition:
        raise RuntimeError(message)


def make_scratch(mirror, files=None, prerelease=True, draft=False):
    files = fixture_files() if files is None else dict(files)
    release = make_release(files, prerelease=prerelease, draft=draft)
    github = FakeGitHub(release, files)
    gitlab = FakeGitLab()
    tag = "v0.0.0-scratch-20261214"
    root = Path(tempfile.gettempdir()) / ("udm-mirror-test-" + uuid.uuid4().hex)
    lines = []
    return mirror, tag, release, github, gitlab, root, lines


def run_scratch(mirror, tag, github, gitlab, root, lines):
    try:
        code = mirror.mirror(tag, github, gitlab, root, 0, False, out=lines.append)
    finally:
        shutil.rmtree(root, ignore_errors=True)
    return code


def case_scratch_happy(mirror):
    _, tag, _release, github, gitlab, root, lines = make_scratch(mirror)
    code = run_scratch(mirror, tag, github, gitlab, root, lines)
    assert_true(code == 0, f"scratch happy path exited {code}: {lines}")
    assert_true(gitlab.create_calls == 1, "scratch happy path did not create exactly one release")
    assert_true(len(gitlab.uploads) == 4, f"scratch happy path uploaded {len(gitlab.uploads)} files, not 4")
    equal_rows = [line for line in lines if line.endswith("| EQUAL")]
    assert_true(len(equal_rows) == 4, f"read-back table did not have 4 EQUAL rows: {equal_rows}")


def case_hash_mismatch(mirror):
    _, tag, release, github, gitlab, root, lines = make_scratch(mirror)
    victim = release["assets"][0]["name"]
    release["assets"][0]["digest"] = "sha256:" + sha256(b"not the served bytes")
    code = run_scratch(mirror, tag, github, gitlab, root, lines)
    assert_true(code == 1, "a GitHub digest mismatch was not refused")
    assert_true(any(victim in line and "MISMATCH" in line for line in lines), f"mismatch message did not name {victim}")
    assert_true(not gitlab.uploads and gitlab.create_calls == 0 and not gitlab.releases, "mismatch left an upload or release")


def case_readback_corruption_rollback(mirror):
    _, tag, _release, github, gitlab, root, lines = make_scratch(mirror)
    gitlab.corrupt_downloads.add("alpha.bin")
    code = run_scratch(mirror, tag, github, gitlab, root, lines)
    assert_true(code == 1, "read-back corruption was not refused")
    assert_true(not gitlab.package_files(tag[1:]), "rollback left package files")
    assert_true(tag not in gitlab.releases, "rollback left the release")
    assert_true(any("rollback removed" in line for line in lines), "rollback removals were not printed")


def case_missing_github_asset(mirror):
    _, tag, release, github, gitlab, root, lines = make_scratch(mirror)
    victim = release["assets"][0]["name"]
    del release["assets"][0]["digest"]
    code = run_scratch(mirror, tag, github, gitlab, root, lines)
    assert_true(code == 1 and any(victim in line and "digest" in line for line in lines), "an asset without digest was not refused by name")
    assert_true(not gitlab.uploads and not gitlab.releases, "missing digest left an upload or release")

    _, tag, _release, github, gitlab, root, lines = make_scratch(mirror)
    del github.files["alpha.bin"]
    code = run_scratch(mirror, tag, github, gitlab, root, lines)
    assert_true(code == 1 and any("alpha.bin" in line and "HTTP 404" in line for line in lines), "a 404 asset download was not refused by name")
    assert_true(not gitlab.uploads and not gitlab.releases, "download 404 left an upload or release")


def case_rerun_idempotent(mirror):
    _, tag, _release, github, gitlab, root, lines = make_scratch(mirror)
    code = run_scratch(mirror, tag, github, gitlab, root, lines)
    assert_true(code == 0, "first run failed")
    uploads_after_first = len(gitlab.uploads)
    lines.clear()
    code = run_scratch(mirror, tag, github, gitlab, root, lines)
    assert_true(code == 0, "second run failed")
    assert_true(any("already mirrored, verified: 4 files equal" in line for line in lines), "second run was not a verified noop")
    assert_true(len(gitlab.uploads) == uploads_after_first, "noop uploaded files")
    assert_true(gitlab.create_calls == 1, "noop created another release")
    assert_true(tag in gitlab.releases, "the single release disappeared")


def case_repair(mirror):
    _, tag, _release, github, gitlab, root, lines = make_scratch(mirror)
    code = run_scratch(mirror, tag, github, gitlab, root, lines)
    assert_true(code == 0, "first run failed")
    version = tag[1:]
    missing = "beta.bin"
    del gitlab.files[version][missing]
    links = gitlab.releases[tag]["assets"]["links"]
    gitlab.releases[tag]["assets"]["links"] = [link for link in links if link["name"] != missing]
    uploads_before = len(gitlab.uploads)
    links_before = len(gitlab.added_links)
    lines.clear()
    code = run_scratch(mirror, tag, github, gitlab, root, lines)
    assert_true(code == 0, f"repair run failed: {lines}")
    assert_true(len(gitlab.uploads) == uploads_before + 1, "repair did not upload exactly one file")
    assert_true(gitlab.uploads[-1] == (version, missing), "repair uploaded the wrong file")
    assert_true(len(gitlab.added_links) == links_before + 1, "repair did not add exactly one link")
    assert_true(gitlab.added_links[-1]["name"] == missing, "repair added the wrong link")


def case_missing_link_repaired_without_upload(mirror):
    _, tag, _release, github, gitlab, root, lines = make_scratch(mirror)
    code = run_scratch(mirror, tag, github, gitlab, root, lines)
    assert_true(code == 0, "first run failed")
    missing = {"alpha.bin", "gamma.txt"}
    links = gitlab.releases[tag]["assets"]["links"]
    gitlab.releases[tag]["assets"]["links"] = [link for link in links if link["name"] not in missing]
    uploads_before = len(gitlab.uploads)
    lines.clear()
    code = run_scratch(mirror, tag, github, gitlab, root, lines)
    assert_true(code == 0, f"link repair run failed: {lines}")
    assert_true(len(gitlab.uploads) == uploads_before, "link-only repair uploaded files")
    assert_true({link["name"] for link in gitlab.added_links} == missing, "link-only repair did not add exactly the missing links")
    assert_true(any("0 missing file(s), 2 missing link(s)" in line for line in lines), "link repair count was not reported")
    assert_true(any("added 2 missing release link(s)" in line for line in lines), "added link count was not reported")


def case_existing_different_hash(mirror):
    _, tag, _release, github, gitlab, root, lines = make_scratch(mirror)
    code = run_scratch(mirror, tag, github, gitlab, root, lines)
    assert_true(code == 0, "first run failed")
    version = tag[1:]
    victim = "alpha.bin"
    original = gitlab.files[version][victim]["data"]
    gitlab.files[version][victim]["data"] = original + b"different"
    uploads_before = len(gitlab.uploads)
    lines.clear()
    code = run_scratch(mirror, tag, github, gitlab, root, lines)
    assert_true(code == 1, "a different pre-existing GitLab hash was not refused")
    assert_true(any(victim in line and "never overwrites" in line for line in lines), "overwrite refusal did not name the file")
    assert_true(tag in gitlab.releases, "the pre-existing release was deleted")
    assert_true(len(gitlab.files[version]) == 4, "pre-existing package files were deleted")
    assert_true(gitlab.files[version][victim]["data"] == original + b"different", "the differing file was overwritten or deleted")
    assert_true(len(gitlab.uploads) == uploads_before, "the refused rerun uploaded files")


def case_profiles(mirror):
    assert_true(release_mirror_core.profile_for_tag("v0.7.0") == "release", "v0.7.0 is not the release profile")
    assert_true(release_mirror_core.profile_for_tag("v0.0.0-scratch-20261214") == "scratch", "scratch tag is not the scratch profile")
    for bad in ("v0.0.0", "v0.7.0-rc1", "scratch-20261214", "v0.0.0-scratch-2026"):
        expect_failure(lambda bad=bad: release_mirror_core.profile_for_tag(bad), "not a mirrorable", f"{bad} was accepted")

    _, tag, _release, github, gitlab, root, lines = make_scratch(mirror, prerelease=False)
    code = run_scratch(mirror, tag, github, gitlab, root, lines)
    assert_true(code == 1 and any("requires a GitHub prerelease" in line for line in lines), "non-prerelease scratch was not refused")
    assert_true(not gitlab.uploads and not gitlab.releases, "non-prerelease scratch left state")

    _, tag, _release, github, gitlab, root, lines = make_scratch(mirror, draft=True)
    code = run_scratch(mirror, tag, github, gitlab, root, lines)
    assert_true(code == 1 and any("draft" in line for line in lines), "draft release was not refused")
    assert_true(not gitlab.uploads and not gitlab.releases, "draft left state")


def case_compose_sums_byte_identical(mirror):
    # The GitLab mirror must carry the GitHub SHA256SUMS.txt and its Sigstore
    # bundle byte-for-byte, and no lowercase alias is composed: the
    # GitLab asset set must be identical to the GitHub asset set.
    root = Path(tempfile.gettempdir()) / ("udm-mirror-compose-" + uuid.uuid4().hex)
    root.mkdir(parents=True)
    try:
        zip_name = "UDM-9.9.9-portable.zip"
        alias_name = "udm-9.9.9-portable.zip"
        zip_bytes = b"portable fixture bytes\n"
        (root / zip_name).write_bytes(zip_bytes)
        sums_bytes = f"{sha256(zip_bytes)}  {zip_name}\n".encode("utf-8")
        (root / "SHA256SUMS.txt").write_bytes(sums_bytes)
        bundle_bytes = b'{"fixture":"github-signed bundle"}\n'
        (root / "SHA256SUMS.txt.sigstore.json").write_bytes(bundle_bytes)
        paths = {
            zip_name: str(root / zip_name),
            "SHA256SUMS.txt": str(root / "SHA256SUMS.txt"),
            "SHA256SUMS.txt.sigstore.json": str(root / "SHA256SUMS.txt.sigstore.json"),
        }
        composed = mirror.compose_release_assets(
            paths, root, "9.9.9", zip_name, out=lambda _line: None
        )
        assert_true(
            (root / "SHA256SUMS.txt").read_bytes() == sums_bytes,
            "compose mutated the GitHub SHA256SUMS.txt",
        )
        assert_true(
            (root / "SHA256SUMS.txt.sigstore.json").read_bytes() == bundle_bytes,
            "compose deleted or replaced the GitHub Sigstore bundle",
        )
        assert_true(alias_name not in (root / "SHA256SUMS.txt").read_text(encoding="utf-8"),
                    "the alias line reappeared in the mirrored SHA256SUMS.txt")
        assert_true(composed == set(), f"compose added files: {composed}")
        assert_true(alias_name not in paths, "the alias zip was composed")
        assert_true(alias_name + ".sha256" not in paths, "the alias sidecar was composed")
        assert_true(not (root / "alias").exists(), "compose created an alias directory")
        expected = mirror.expected_gitlab_files(
            {zip_name: sha256(zip_bytes)}, "release", paths, zip_name
        )
        assert_true(set(expected) == {zip_name}, f"expected set diverged: {sorted(expected)}")

        # Negative: a GitHub listing that already carries the alias line is
        # the divergent shape; compose refuses instead of mirroring it, and
        # leaves the listing and bundle untouched.
        divergent = sums_bytes + f"{sha256(zip_bytes)}  {alias_name}\n".encode("utf-8")
        (root / "SHA256SUMS.txt").write_bytes(divergent)
        expect_failure(
            lambda: mirror.compose_release_assets(
                paths, root, "9.9.9", zip_name, out=lambda _line: None
            ),
            alias_name,
            "a SHA256SUMS.txt already listing the alias was not refused by name",
        )
        assert_true(
            (root / "SHA256SUMS.txt").read_bytes() == divergent,
            "the refused compose still mutated SHA256SUMS.txt",
        )
        assert_true(
            (root / "SHA256SUMS.txt.sigstore.json").read_bytes() == bundle_bytes,
            "the refused compose deleted or replaced the Sigstore bundle",
        )
    finally:
        shutil.rmtree(root, ignore_errors=True)


def case_cleanup_scratch(mirror):
    _, tag, _release, github, gitlab, root, lines = make_scratch(mirror)
    code = run_scratch(mirror, tag, github, gitlab, root, lines)
    assert_true(code == 0, "first run failed")
    lines.clear()
    code = mirror.cleanup_scratch(tag, gitlab, out=lines.append)
    assert_true(code == 0, "scratch cleanup failed")
    assert_true(any("scratch cleanup proof: release 404, package files 0" in line for line in lines), "cleanup proof line missing")
    assert_true(tag not in gitlab.releases and not gitlab.package_files(tag[1:]), "cleanup left release state")

    gitlab = FakeGitLab()
    gitlab.releases["v0.7.0"] = {"description": "keep", "assets": {"links": []}}
    gitlab.upload("0.7.0", "keep.bin", b"keep")
    lines = []
    code = mirror.cleanup_scratch("v0.7.0", gitlab, out=lines.append)
    assert_true(code == 1, "CleanupScratch on a release tag was not refused")
    assert_true("v0.7.0" in gitlab.releases, "release-tag cleanup deleted the release")
    assert_true(len(gitlab.package_files("0.7.0")) == 1, "release-tag cleanup deleted package files")


def case_gitlab_ci_runner_placement(_mirror):
    # The tag mirror leg waits up to 120 minutes for the GitHub release; it
    # must not occupy the self-hosted build PC. It still needs Windows
    # (WinTrust Authenticode verification), so the placement is GitLab-hosted
    # Windows, and the self-hosted preflight must stay out of tag pipelines.
    ci = (Path(__file__).resolve().parent.parent / ".gitlab-ci.yml").read_text(encoding="utf-8")
    for job in ("mirror-release", "mirror-verify", "mirror-scratch-cleanup"):
        block = ci.split(f"\n{job}:", 1)[1].split("\n\n#", 1)[0]
        assert_true("tags: [saas-windows-medium-amd64]" in block,
                    f"{job} is not placed on the GitLab-hosted Windows runner")
        assert_true("udm-windows" not in block,
                    f"{job} still references the self-hosted runner")
    preflight = ci.split("\npreflight:", 1)[1].split("\n\n#", 1)[0]
    assert_true("if: $CI_COMMIT_TAG" in preflight and "when: never" in preflight,
                "preflight still runs on tag pipelines")
    release = ci.split("\nmirror-release:", 1)[1].split("\n\n#", 1)[0]
    assert_true("timeout: 150m" in release and "-WaitMinutes 120" in release,
                "mirror-release timeout does not cover its 120-minute wait")


def case_stumbling_host(mirror):
    """A GET is asked again after a passing error; a PUT and a real answer are not."""
    import http.server
    import threading

    core = sys.modules["release_mirror_core"]
    answers, asked = [], []

    class Host(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            asked.append(self.command)
            status = answers.pop(0)
            self.send_response(status)
            self.send_header("Content-Length", "2")
            self.end_headers()
            self.wfile.write(b"[]")

        do_PUT = do_GET

        def log_message(self, *args):
            pass

    server = http.server.HTTPServer(("127.0.0.1", 0), Host)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        url = f"http://127.0.0.1:{server.server_port}/"
        for method, given, status, count in (
            ("GET", [500, 429, 200], 200, 3),
            ("GET", [500] * 5, 500, 5),
            ("GET", [404], 404, 1),
            ("PUT", [500], 500, 1),
        ):
            answers[:], asked[:] = given, []
            pauses = []
            got, _ = core.urllib_transport(method, url, {}, None, sleep=pauses.append)
            assert got == status and len(asked) == count, (method, given, got, len(asked))
            assert len(pauses) == count - 1, pauses
    finally:
        server.shutdown()
        server.server_close()


def main():
    mirror = load_mirror()
    cases = [
        ("scratch happy path", case_scratch_happy),
        ("hash mismatch", case_hash_mismatch),
        ("read-back corruption rollback", case_readback_corruption_rollback),
        ("missing GitHub asset", case_missing_github_asset),
        ("rerun idempotent", case_rerun_idempotent),
        ("repair", case_repair),
        ("missing link repaired without upload", case_missing_link_repaired_without_upload),
        ("existing different hash", case_existing_different_hash),
        ("profiles", case_profiles),
        ("compose sums byte-identical", case_compose_sums_byte_identical),
        ("cleanup scratch", case_cleanup_scratch),
        ("gitlab ci runner placement", case_gitlab_ci_runner_placement),
        ("a host that stumbles", case_stumbling_host),
    ]
    passed = 0
    failures = []
    for name, case in cases:
        try:
            case(mirror)
            passed += 1
            print(f"ok - {name}")
        except Exception as exc:
            failures.append((name, exc))
            print(f"FAIL - {name}: {exc}")
    print(f"test-release-mirror: {passed}/{len(cases)} passed")
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
