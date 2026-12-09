# Tests for tools/release-precheck.py (release_closeout Unit 1b, AC2).
#
# Builds a scratch closeout index with fixture evidence files, then:
#   case 1 (positive): the pre-check is GREEN, all 8 items PRESENT.
#   case 2 (AC2 negative): the screenshot-manifest item is removed from
#     the index; the pre-check must go RED naming item 4.
#   case 3 (negative): the VI first bullet is removed from the notes
#     draft; the pre-check must go RED naming item 1.
#   case 4 (negative, Item 3 repoint): against a scratch repo root -
#     4a the mirror pins a literal branch-ref identity; 4b the sidecar
#     constructor accepts the branch-ref SAN. Both must go RED naming
#     item 3, proving the repointed leg is fail-closed, not just green.
# Runs in drill mode (--skip-network): item 7 verifies its recorded
# fields only. Prints "precheck rules ok" and exits 0 on success.
from __future__ import annotations

import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
PRECHECK = REPO_ROOT / "tools" / "release-precheck.py"

SCOPE = "TEST scope sentence for the fixture installer."
BULLET_EN = "- TEST first bullet in English."
BULLET_VI = "- TEST first bullet in Vietnamese."
CANDIDATE = "a" * 64


def run_precheck(index_path: Path, repo_root: Path):
    r = subprocess.run(
        [sys.executable, str(PRECHECK), "--index", str(index_path),
         "--repo-root", str(repo_root), "--skip-network"],
        capture_output=True, text=True)
    return r.returncode, r.stdout + r.stderr


def expect(cond, label, text=""):
    if not cond:
        raise AssertionError(f"{label}\n{text}")


def main():
    scratch = Path(tempfile.mkdtemp(prefix="precheck-test-"))
    try:
        def fixture(name, text):
            (scratch / name).write_text(text, encoding="utf-8")
            return name

        notes = fixture("notes.md", f"header\n{SCOPE}\n{BULLET_EN}\n{BULLET_VI}\n")
        mel = fixture("mel.txt", "Mel: the release is live, please refresh.")
        board = fixture("board.txt", "Release 0.6.1 - pre-publish state.")
        manifest = fixture("manifest.json", json.dumps({
            "artifact_sha256": CANDIDATE,
            "shots": [{"name": f"shot{i}.png", "sha256": "b" * 64} for i in range(1, 9)],
        }))
        legs = [{"name": f"leg{i}", "owner": "owner", "machine": "machine",
                 "expected": "5 min", "fallback": "fallback"} for i in range(1, 7)]

        def write_index(**overrides):
            index = {
                "tag": "v0.6.1", "github_repo": "iamcino/UDM",
                "candidate_sha256": CANDIDATE,
                "notes_files": [notes],
                "notes_required": {"scope_sentence": SCOPE,
                                   "first_bullet_en": BULLET_EN,
                                   "first_bullet_vi": BULLET_VI},
                "mel_message_file": mel, "screenshot_manifest": manifest,
                "board_draft_file": board,
                "ci": {"github_run": "123", "gitlab_pipeline": "456"},
                "gate_verdict": "PASS record",
                "legs": legs, "exceptions": {},
            }
            index.update(overrides)
            p = scratch / "index.json"
            p.write_text(json.dumps(index), encoding="utf-8")
            return p

        # Case 1: positive, against the real repo tree.
        rc, out = run_precheck(write_index(), REPO_ROOT)
        expect(rc == 0, "case 1: expected GREEN rc 0", out)
        expect("PRECHECK GREEN" in out, "case 1: no GREEN line", out)
        expect("MISSING" not in out, "case 1: unexpected MISSING", out)

        # Case 2 (AC2): manifest item removed -> RED naming item 4.
        rc, out = run_precheck(write_index(screenshot_manifest=""), REPO_ROOT)
        expect(rc != 0, "case 2 (AC2): expected RED after removing the manifest item", out)
        expect("item 4 (screenshot manifest)" in out, "case 2 (AC2): RED but item 4 not named", out)

        # Case 3: VI bullet removed -> RED naming item 1.
        bad_notes = fixture("notes-bad.md", f"header\n{SCOPE}\n{BULLET_EN}\n")
        rc, out = run_precheck(write_index(notes_files=[bad_notes]), REPO_ROOT)
        expect(rc != 0, "case 3: expected RED after removing the VI bullet", out)
        expect("item 1 (notes drafts)" in out, "case 3: RED but item 1 not named", out)

        # Case 4: Item 3 negatives against a scratch repo root.
        fake = scratch / "fakerepo"
        (fake / "tools").mkdir(parents=True)
        (fake / ".github" / "workflows").mkdir(parents=True)
        shutil.copy(REPO_ROOT / "tools" / "release-sidecar.py", fake / "tools" / "release-sidecar.py")
        shutil.copy(REPO_ROOT / "tools" / "release-gitlab-mirror.py", fake / "tools" / "release-gitlab-mirror.py")
        shutil.copy(REPO_ROOT / ".gitlab-ci.yml", fake / ".gitlab-ci.yml")
        shutil.copy(REPO_ROOT / ".github" / "workflows" / "virustotal.yml", fake / ".github" / "workflows" / "virustotal.yml")

        # 4a: mirror pins a literal branch-ref identity -> RED naming item 3.
        mirror = fake / "tools" / "release-gitlab-mirror.py"
        good_mirror = mirror.read_text(encoding="utf-8")
        mirror.write_text(good_mirror + '\nPIN = "https://github.com/iamcino/UDM/.github/workflows/release.yml@refs/heads/main"\n', encoding="utf-8")
        rc, out = run_precheck(write_index(), fake)
        expect(rc != 0, "case 4a: expected RED with a branch-ref pin in the mirror", out)
        expect("item 3 (mirror dry run)" in out, "case 4a: RED but item 3 not named", out)
        mirror.write_text(good_mirror, encoding="utf-8")

        # 4b: sidecar constructor accepts the branch-ref SAN -> RED naming item 3.
        sidecar = fake / "tools" / "release-sidecar.py"
        sidecar.write_text(
            "def get_github_release_identity_regexp(github_repo, tag):\n"
            "    return '^https://github.com/' + github_repo + '/.github/workflows/release.yml@refs/(tags|heads)/'\n",
            encoding="utf-8")
        rc, out = run_precheck(write_index(), fake)
        expect(rc != 0, "case 4b: expected RED when the identity accepts a branch ref", out)
        expect("item 3 (mirror dry run)" in out, "case 4b: RED but item 3 not named", out)

        print("precheck rules ok")
        return 0
    finally:
        shutil.rmtree(scratch, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
