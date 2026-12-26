#!/usr/bin/env python3
# Push a branch to both public remotes, sync missing tags, and verify both hosts agree.
# No secrets in this file: git uses the existing credential helpers.
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from pscli import parse_ps_args, exit_with_error

USAGE = "Usage: push-both.py [-Branch <name>] [-RemoteA <name>] [-RemoteB <name>]"


def git(args, capture=True, check=True):
    result = subprocess.run(["git", *args], capture_output=capture)
    if check and result.returncode != 0:
        detail = (result.stdout + result.stderr).decode("utf-8", errors="replace").strip() if capture else ""
        raise RuntimeError(f"git {' '.join(args)} failed with exit code {result.returncode}" + (f": {detail}" if detail else ""))
    return result


def git_lines(args):
    return git(args).stdout.decode("utf-8", errors="replace").splitlines()


def remote_by_host(host_part):
    for name in git_lines(["remote"]):
        result = git(["remote", "get-url", name], check=False)
        url = result.stdout.decode("utf-8", errors="replace").strip()
        if result.returncode == 0 and host_part in url:
            return name.strip()
    raise RuntimeError(f"no git remote points at {host_part} - add one or pass the remote name explicitly")


def remote_refs(remote):
    result = git(["ls-remote", remote])
    refs = {}
    for line in result.stdout.decode("utf-8", errors="replace").splitlines():
        parts = line.split()
        if len(parts) >= 2:
            refs[parts[1]] = parts[0]
    return refs


def local_tags():
    result = git(["show-ref", "--tags"], check=False)
    tags = {}
    if result.returncode != 0:
        return tags
    for line in result.stdout.decode("utf-8", errors="replace").splitlines():
        parts = line.split()
        if len(parts) >= 2:
            tags[parts[1]] = parts[0]
    return tags


def sync_missing_tags(remote, refs, tags):
    missing = [ref for ref in tags if ref not in refs]
    if missing:
        print(f"Pushing {len(missing)} missing tag(s) to '{remote}': {', '.join(missing)}")
        git(["push", remote, *missing], capture=False)


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        args = parse_ps_args(argv, {"Branch": "", "RemoteA": "", "RemoteB": ""}, usage=USAGE)
        remote_a = args["RemoteA"] or remote_by_host("github.com")
        remote_b = args["RemoteB"] or remote_by_host("gitlab.com")
        branch = args["Branch"]
        if not branch:
            result = git(["rev-parse", "--abbrev-ref", "HEAD"], check=False)
            branch = result.stdout.decode().strip()
            if result.returncode != 0 or not branch or branch == "HEAD":
                raise RuntimeError("cannot determine the current branch (detached HEAD?) - pass -Branch explicitly")
        if branch == "main":
            local_tip = git_lines(["rev-parse", branch])[0].strip()
            # No receipt for the exact tip = preflight never proved this tree;
            # CI must confirm, not discover (2026-12-18 repeat-red class).
            r = subprocess.run([sys.executable, "tools/pre-push.py", "--verify-receipt", local_tip])
            if r.returncode != 0:
                raise RuntimeError("preflight receipt missing/stale for main tip - run python tools/pre-push.py on a clean tree first")
            for remote in (remote_a, remote_b):
                line = git(["ls-remote", remote, "refs/heads/main"]).stdout.decode().strip()
                remote_tip = line.split()[0] if line else ""
                range_spec = None
                if remote_tip and remote_tip != local_tip:
                    range_spec = f"{remote_tip}..{local_tip}"
                elif not remote_tip:
                    range_spec = local_tip
                if range_spec:
                    print(f"Author guard: asserting {range_spec} for '{remote}'...")
                    # The whole history of an empty remote has one older committer address.
                    strict = ["--strict-identity"] if ".." in range_spec else []
                    result = subprocess.run([sys.executable, "tools/assert_main_authors.py", *strict, range_spec])
                    if result.returncode != 0:
                        raise RuntimeError(f"author guard: range {range_spec} is not fully Cino-authored - push to main blocked")
        print(f"Pushing branch '{branch}' to '{remote_a}' and '{remote_b}'...")
        git(["push", remote_a, branch], capture=False)
        git(["push", remote_b, branch], capture=False)
        tags = local_tags()
        sync_missing_tags(remote_a, remote_refs(remote_a), tags)
        sync_missing_tags(remote_b, remote_refs(remote_b), tags)
        print("Verifying both remotes agree...")
        refs_a = remote_refs(remote_a)
        refs_b = remote_refs(remote_b)
        branch_ref = "refs/heads/" + branch
        tip_a = refs_a.get(branch_ref)
        tip_b = refs_b.get(branch_ref)
        if not tip_a or not tip_b:
            raise RuntimeError(f"DIVERGENCE: {branch_ref} missing after push ({remote_a} tip: {tip_a} / {remote_b} tip: {tip_b})")
        if tip_a != tip_b:
            raise RuntimeError(f"DIVERGENCE: {branch_ref} tip differs - {remote_a} has {tip_a}, {remote_b} has {tip_b}")
        tag_keys = {k for k in refs_a if k.startswith("refs/tags/")} | {k for k in refs_b if k.startswith("refs/tags/")}
        for tag in sorted(tag_keys):
            if refs_a.get(tag) != refs_b.get(tag):
                raise RuntimeError(f"DIVERGENCE: tag {tag} differs between remotes - {remote_a} has {refs_a.get(tag)}, {remote_b} has {refs_b.get(tag)}")
        for ref, local in tags.items():
            remote_val = refs_a.get(ref)
            if remote_val and remote_val != local:
                print(f"WARNING: local tag {ref} points at {local} but both remotes carry {remote_val} (kept as-is; local tag not pushed)", file=sys.stderr)
        print(f"OK: {branch_ref} at {tip_a} on both remotes; {len(tag_keys)} tag refs identical between remotes.")
        return 0
    except SystemExit:
        raise
    except Exception as exc:
        return exit_with_error(exc)


if __name__ == "__main__":
    raise SystemExit(main())
