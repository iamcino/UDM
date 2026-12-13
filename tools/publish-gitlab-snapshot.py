#!/usr/bin/env python3
# Publishes a sanitized snapshot of the private UDM repository on GitLab (cino-group/udm).
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from pscli import parse_ps_args, exit_with_error

USAGE = "Usage: publish-gitlab-snapshot.py [-Repo <dir>] [-Ref <ref>] [-Snapshot <dir>] [-GitLabRemote <name>] [-GitHubRemote <name>] [-Message <text>] [-Push]"
FIXED = ["AGENTS.md", "AGENT_START_HERE.md", "dev-log.md", "note_for_agents.md", "PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md", "review-artifacts"]
FORBIDDEN = re.compile(r"(^|/)(AGENTS?\.md|AGENT_START_HERE\.md|note_for_agents?\.md|dev-log\.md|PRIVATE_DOCS[^/]*)$|^review-artifacts/|(^|/)\.env(\.|$)|\.(pfx|p12|pem|key|redb)$|(^|/)\.signing/", re.IGNORECASE)


def step(text): print(f"\n== {text}")

def run_git(repo, args, capture=True, check=True, env=None):
    result = subprocess.run(["git", "-C", str(repo), *args], capture_output=capture, env=env)
    if check and result.returncode != 0:
        detail = (result.stdout + result.stderr).decode("utf-8", errors="replace").strip() if capture else ""
        raise RuntimeError(f"git {' '.join(args)} failed with exit code {result.returncode}" + (f": {detail}" if detail else ""))
    return result

def git_text(repo, args):
    return run_git(repo, args).stdout.decode("utf-8", errors="replace").strip()

def sync_github(snapshot, github_remote):
    remotes = run_git(snapshot, ["remote"]).stdout.decode().splitlines()
    if github_remote not in remotes:
        print(f"No '{github_remote}' remote in {snapshot}; GitHub not synced.")
        return
    step("Mirroring GitLab main and release tags to GitHub")
    run_git(snapshot, ["fetch", "--quiet", "--tags", "origin"], capture=False)
    run_git(snapshot, ["push", github_remote, "origin/main:refs/heads/main"], capture=False)
    run_git(snapshot, ["push", github_remote, "refs/tags/v*:refs/tags/v*"], capture=False)
    print(f"GitHub mirrors GitLab main at {git_text(snapshot, ['rev-parse', 'origin/main'])}")

def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        args = parse_ps_args(argv, {"Repo":str(Path(__file__).resolve().parent.parent), "Ref":"main", "Snapshot":r"C:\work\udm-gitlab", "GitLabRemote":"gitlab", "GitHubRemote":"github", "Message":"", "Push":False}, usage=USAGE)
        repo=Path(args["Repo"]).resolve(); snapshot=Path(args["Snapshot"]).resolve()
        step(f"Source {args['Ref']}")
        commit=git_text(repo,["rev-parse","--verify",args["Ref"]+"^{commit}"])
        print(f"commit {commit}  {git_text(repo,['log','-1','--format=%s',commit])}")
        manifest=[]
        if git_text(repo,["ls-tree","--name-only",commit,"--","PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md"]):
            text=git_text(repo,["show",f"{commit}:PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md"])
            for line in text.splitlines():
                m=re.match(r"^\s*-\s+`([^`]+)`\s*$",line)
                if m: manifest.append(m.group(1))
            print(f"manifest lists {len(manifest)} private paths")
        else: print("no PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md at this ref; using the fixed list only")
        private=sorted(set(FIXED+manifest))
        step("GitLab main")
        run_git(repo,["fetch","--quiet",args["GitLabRemote"],"main"],capture=False)
        base=git_text(repo,["rev-parse","--verify",f"refs/remotes/{args['GitLabRemote']}/main^{{commit}}"])
        print(f"GitLab main is {base}  {git_text(repo,['log','-1','--format=%s',base])}")
        if not (snapshot/".git").exists(): raise RuntimeError(f"{snapshot} is not a clone of cino-group/udm")
        if run_git(snapshot,["status","--porcelain"]).stdout.decode(): raise RuntimeError(f"{snapshot} has uncommitted changes")
        run_git(snapshot,["fetch","--quiet","origin","main"],capture=False)
        snap_remote=git_text(snapshot,["rev-parse","origin/main"])
        if snap_remote != base: raise RuntimeError(f"{snapshot} sees GitLab main at {snap_remote}, but {args['GitLabRemote']}/main is {base}. Fetch both and retry.")
        if git_text(snapshot,["rev-parse","--abbrev-ref","HEAD"]) != "main": raise RuntimeError(f"{snapshot} is not on main")
        run_git(snapshot,["merge","--quiet","--ff-only","origin/main"],capture=False)
        step("Building the public tree")
        fd,index=tempfile.mkstemp(prefix="udm-snapshot-",suffix=".index"); os.close(fd); Path(index).unlink(missing_ok=True)
        env=os.environ.copy(); env["GIT_INDEX_FILE"]=index
        try:
            run_git(repo,["read-tree",commit],env=env,capture=False)
            for path in private: run_git(repo,["rm","--cached","-r","-q","--ignore-unmatch","--",path],env=env,capture=False)
            tree=git_text(repo,["write-tree"]) if False else run_git(repo,["write-tree"],env=env).stdout.decode().strip()
        finally: Path(index).unlink(missing_ok=True)
        files=run_git(repo,["ls-tree","-r","--name-only",tree]).stdout.decode().splitlines()
        leak=[x for x in files if FORBIDDEN.search(x)]
        for path in private: leak += [x for x in files if x==path or x.startswith(path+"/")]
        if leak: raise RuntimeError("Private files are still in the public tree:\n  "+"\n  ".join(sorted(set(leak))))
        print(f"{len(files)} files, none private")
        if tree == git_text(repo,["rev-parse",base+"^{tree}"]):
            print("\nGitLab main already has exactly this tree. Nothing to publish.")
            if args["Push"]: sync_github(snapshot,args["GitHubRemote"])
            return 0
        step("Snapshot commit")
        subject=args["Message"] or "UDM public snapshot update"
        body=f"Source: iamcino/udm @ {commit[:7]}. Private agent documents are not included."
        env2=os.environ.copy()
        user_name=git_text(snapshot,["config","user.name"]); user_email=git_text(snapshot,["config","user.email"])
        env2.update({"GIT_AUTHOR_NAME":user_name,"GIT_COMMITTER_NAME":user_name,"GIT_AUTHOR_EMAIL":user_email,"GIT_COMMITTER_EMAIL":user_email})
        msg_file=Path(tempfile.gettempdir())/f"udm-snapshot-{os.getpid()}.msg"; msg_file.write_text(subject+"\n\n"+body+"\n",encoding="utf-8")
        try: new=run_git(repo,["commit-tree",tree,"-p",base,"-F",str(msg_file)],env=env2).stdout.decode().strip()
        finally: msg_file.unlink(missing_ok=True)
        diff=run_git(repo,["diff","--stat",base,new]).stdout.decode(); print(diff,end="")
        pending="refs/gitlab-snapshot/pending"; run_git(repo,["update-ref",pending,new],capture=False)
        try:
            run_git(snapshot,["fetch","--quiet","--no-tags",str(repo),pending],capture=False)
            run_git(snapshot,["merge","--quiet","--ff-only",new],capture=False)
        finally: run_git(repo,["update-ref","-d",pending],capture=False)
        print(f"{snapshot} main is now {new}")
        if args["Push"]:
            step("Pushing GitLab main")
            run_git(snapshot,["push","origin","main"],capture=False)
            print(f"Done: https://gitlab.com/cino-group/udm/-/commit/{new}")
            sync_github(snapshot,args["GitHubRemote"])
        else: print("\nNot pushed. Check it, then run this script again with -Push")
        return 0
    except SystemExit: raise
    except Exception as exc: return exit_with_error(exc)

if __name__ == "__main__": raise SystemExit(main())
