# Dry closeout pre-check (release_closeout v1, Unit 1b of package 86c4c2).
#
# Runs the release_closeout "prepared before publish" table in dry mode
# against a closeout index file and prints every item as PRESENT, MISSING
# or EXCEPTED. A MISSING item holds the publish until it is prepared, or
# the release owner records an explicit exception for it in the index.
#
# The script only READS: notes drafts, the screenshot manifest, pipeline
# wiring, the board draft and (unless --skip-network) the two remotes. It
# uploads nothing and composes no release text.
#
# Python port of the former release-precheck.ps1 (ps1-to-Python batch,
# Unit 1b fix round): item semantics, PRESENT/MISSING/EXCEPTED states and
# exit codes are unchanged. Item 3 now consumes the Python successors of
# the retired PowerShell pair: tools/release-sidecar.py
# get_github_release_identity_regexp(), consumed by
# tools/release-gitlab-mirror.py.
#
# Exit code: 0 when no item is MISSING, 1 otherwise. The failing items
# are named on the summary line (the AC2 negative case relies on this).
from __future__ import annotations

import argparse
import importlib.util
import json
import re
import subprocess
import sys
from pathlib import Path

RESULTS = []


def add_result(item, name, state, detail):
    RESULTS.append((item, name, state))
    print(f"ITEM {item} [{state}] {name} - {detail}")


class Precheck:
    def __init__(self, index_path: Path, repo_root: Path, skip_network: bool):
        self.index_path = index_path
        self.repo_root = repo_root
        self.skip_network = skip_network
        self.idx = json.loads(index_path.read_text(encoding="utf-8"))

    # -- index helpers ------------------------------------------------------
    def index_text(self, rel):
        if not rel:
            return None
        p = Path(rel)
        if not p.is_absolute():
            p = self.index_path.parent / p
        if not p.is_file():
            return None
        return p.read_bytes()

    def exception(self, item):
        exc = self.idx.get("exceptions") or {}
        value = exc.get(str(item))
        return str(value) if value else None

    def complete(self, item, name, ok, detail):
        if ok:
            add_result(item, name, "PRESENT", detail)
            return
        exc = self.exception(item)
        if exc:
            add_result(item, name, "EXCEPTED", f"missing ({detail}); owner exception: {exc}")
        else:
            add_result(item, name, "MISSING", detail)

    # -- Item 1: notes drafts byte-checked ----------------------------------
    def item1(self):
        name = "notes drafts"
        files = self.idx.get("notes_files") or []
        if not files:
            return self.complete(1, name, False, "no notes_files in index")
        required = self.idx.get("notes_required") or {}
        for f in files:
            data = self.index_text(f)
            if data is None:
                return self.complete(1, name, False, f"file not found: {f}")
            if "�" in data.decode("utf-8", errors="replace"):
                return self.complete(1, name, False, f"U+FFFD present in {f}")
            for key in ("scope_sentence", "first_bullet_en", "first_bullet_vi"):
                needle = required.get(key)
                if not needle:
                    return self.complete(1, name, False, f"index lacks notes_required.{key}")
                if str(needle).encode("utf-8") not in data:
                    return self.complete(1, name, False, f"{key} not byte-present in {f}")
        return self.complete(1, name, True, f"{len(files)} file(s), byte checks pass")

    # -- Item 2: downstream refresh message drafted -------------------------
    def item2(self):
        name = "refresh message draft"
        data = self.index_text(self.idx.get("mel_message_file"))
        if data is None or not data.decode("utf-8", errors="replace").strip():
            return self.complete(2, name, False, "mel_message_file missing or empty")
        return self.complete(2, name, True, "draft exists, non-empty")

    # -- Item 3: mirror dry run (signer identity built from the tag) --------
    def item3(self):
        name = "mirror dry run"
        tag = self.idx.get("tag")
        repo = self.idx.get("github_repo")
        if not tag or not repo:
            return self.complete(3, name, False, "index lacks tag or github_repo")
        sidecar_path = self.repo_root / "tools" / "release-sidecar.py"
        spec = importlib.util.spec_from_file_location("release_sidecar", sidecar_path)
        sidecar = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(sidecar)
        regexp = sidecar.get_github_release_identity_regexp(repo, tag)
        tag_san = f"https://github.com/{repo}/.github/workflows/release.yml@refs/tags/{tag}"
        branch_san = f"https://github.com/{repo}/.github/workflows/release.yml@refs/heads/main"
        if not re.search(regexp, tag_san):
            return self.complete(3, name, False, "constructed identity rejects the tag-ref SAN")
        if re.search(regexp, branch_san):
            return self.complete(3, name, False, "constructed identity accepts the branch-ref SAN")
        mirror = (self.repo_root / "tools" / "release-gitlab-mirror.py").read_text(encoding="utf-8")
        if "@refs/heads/" in mirror or "@refs/tags/" in mirror:
            return self.complete(3, name, False, "mirror script pins a literal ref identity instead of constructing it from the tag")
        if "get_github_release_identity_regexp" not in mirror:
            return self.complete(3, name, False, "mirror does not consume the shared identity constructor")
        return self.complete(3, name, True, f"identity for {tag} constructed from the tag ref; branch ref rejected; uploads nothing")

    # -- Item 4: screenshot manifest pinned to the candidate -----------------
    def item4(self):
        name = "screenshot manifest"
        raw = self.index_text(self.idx.get("screenshot_manifest"))
        if raw is None:
            return self.complete(4, name, False, "manifest file not found")
        man = json.loads(raw.decode("utf-8"))
        if str(man.get("artifact_sha256")) != str(self.idx.get("candidate_sha256")):
            return self.complete(4, name, False, f"artifact hash mismatch (manifest {man.get('artifact_sha256')}, candidate {self.idx.get('candidate_sha256')})")
        shots = man.get("shots") or []
        if len(shots) != 8:
            return self.complete(4, name, False, f"expected 8 shots, manifest lists {len(shots)}")
        for s in shots:
            if not s.get("sha256"):
                return self.complete(4, name, False, f"shot {s.get('name')} lacks sha256")
        return self.complete(4, name, True, "artifact hash pinned, 8 shots listed")

    # -- Item 5: malware-scan wiring in both pipelines -----------------------
    def item5(self):
        name = "scan wiring"
        gl = (self.repo_root / ".gitlab-ci.yml").read_text(encoding="utf-8")
        if not re.search(r"(?m)^virustotal:", gl):
            return self.complete(5, name, False, "no virustotal job in .gitlab-ci.yml")
        m = re.search(r"(?ms)^virustotal:.*?(?=^\S|\Z)", gl)
        if m and re.search(r"when:\s*never", m.group(0)):
            return self.complete(5, name, False, "GitLab virustotal job is when:never")
        if not (self.repo_root / ".github" / "workflows" / "virustotal.yml").is_file():
            return self.complete(5, name, False, "no .github/workflows/virustotal.yml")
        return self.complete(5, name, True, "virustotal job present in both pipelines, not disabled")

    # -- Item 6: board draft carries the release ------------------------------
    def item6(self):
        name = "board draft"
        data = self.index_text(self.idx.get("board_draft_file"))
        if data is None:
            return self.complete(6, name, False, "board_draft_file not found")
        version = str(self.idx.get("tag", "")).lstrip("v")
        if version.encode("utf-8") not in data:
            return self.complete(6, name, False, f"board draft does not name {version}")
        return self.complete(6, name, True, f"draft names {version}")

    # -- Item 7: tag == main both hosts, CI + gate on record -------------------
    def item7(self):
        name = "tag/main + CI + gate record"
        ci = self.idx.get("ci") or {}
        for key in ("github_run", "gitlab_pipeline"):
            if not ci.get(key):
                return self.complete(7, name, False, f"index lacks ci.{key}")
        if not self.idx.get("gate_verdict"):
            return self.complete(7, name, False, "index lacks gate_verdict")
        if self.skip_network:
            return self.complete(7, name, True, "CI + gate recorded; remote equality SKIPPED (drill mode)")
        tag = str(self.idx.get("tag"))
        for remote in ("gh", "gl"):
            r = subprocess.run(
                ["git", "-C", str(self.repo_root), "ls-remote", remote, f"refs/tags/{tag}^{{}}", "refs/heads/main"],
                capture_output=True, text=True)
            if r.returncode != 0:
                return self.complete(7, name, False, f"ls-remote {remote} failed")
            peeled = main = ""
            for line in r.stdout.splitlines():
                sha, _, ref = line.partition("\t")
                if ref == f"refs/tags/{tag}^{{}}":
                    peeled = sha.strip()
                elif ref == "refs/heads/main":
                    main = sha.strip()
            if not peeled or peeled != main:
                return self.complete(7, name, False, f"{remote}: tag {tag} peels to {peeled}, main is {main}")
        return self.complete(7, name, True, f"tag {tag} == main on gh and gl; CI + gate on record")

    # -- Item 8: closeout index legs complete -----------------------------------
    def item8(self):
        name = "closeout index legs"
        legs = self.idx.get("legs") or []
        if len(legs) < 6:
            return self.complete(8, name, False, f"expected at least 6 legs, index has {len(legs)}")
        for leg in legs:
            for field in ("name", "owner", "machine", "expected", "fallback"):
                if not leg.get(field):
                    return self.complete(8, name, False, f"leg {leg.get('name')} lacks {field}")
        return self.complete(8, name, True, f"{len(legs)} legs, all fields filled")

    def run(self):
        self.item1(); self.item2(); self.item3(); self.item4()
        self.item5(); self.item6(); self.item7(); self.item8()
        missing = [(i, n) for (i, n, s) in RESULTS if s == "MISSING"]
        if missing:
            names = ", ".join(f"item {i} ({n})" for i, n in missing)
            print(f"PRECHECK RED: missing {names}")
            return 1
        print("PRECHECK GREEN: evidence index complete (exceptions noted above)")
        return 0


def main(argv=None):
    ap = argparse.ArgumentParser(description="Dry closeout pre-check (release_closeout Unit 1b).")
    ap.add_argument("--index", required=True, help="closeout index JSON file")
    ap.add_argument("--repo-root", default=None, help="repo root (default: parent of this script's directory)")
    ap.add_argument("--skip-network", action="store_true", help="drill mode: item 7 verifies recorded fields only")
    args = ap.parse_args(argv)
    repo_root = Path(args.repo_root).resolve() if args.repo_root else Path(__file__).resolve().parent.parent
    return Precheck(Path(args.index), repo_root, args.skip_network).run()


if __name__ == "__main__":
    sys.exit(main())
