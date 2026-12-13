#!/usr/bin/env python3
# Mirrors a published UDM GitHub release onto GitLab.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
import getpass
import importlib.util
import json
import os
from pathlib import Path
import re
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
USAGE = "Usage: release-gitlab-mirror.py -Tag <tag> [-GitHubRepo <owner/repo>] [-Project <group/project>] [-GitLab <url>] [-WaitMinutes <n>] [-DryRun]"

def step(text): print(f"\n== {text}")

def request_json(url, headers=None, method="GET", data=None, content_type=None, raw=False):
    h = dict(headers or {})
    if content_type: h["Content-Type"] = content_type
    req = urllib.request.Request(url, data=data, headers=h, method=method)
    with urllib.request.urlopen(req) as response: body = response.read()
    if raw: return body
    return json.loads(body.decode("utf-8")) if body else None

def download(url, path, headers=None):
    req = urllib.request.Request(url, headers=dict(headers or {}))
    with urllib.request.urlopen(req) as response, open(path, "wb") as out: shutil.copyfileobj(response, out)

def upload(url, headers, path):
    req = urllib.request.Request(url, data=Path(path).read_bytes(), headers=dict(headers), method="PUT")
    with urllib.request.urlopen(req) as response: response.read()

def run(command):
    result = subprocess.run(command)
    if result.returncode != 0: raise RuntimeError(f"{command[0]} failed with exit code {result.returncode}")

def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        args = parse_ps_args(argv, {"Tag":"", "GitHubRepo":"iamcino/udm", "Project":os.environ.get("CI_PROJECT_PATH","cino-group/udm"), "GitLab":os.environ.get("CI_SERVER_URL","https://gitlab.com"), "WaitMinutes":0, "DryRun":False}, mandatory=("Tag",), usage=USAGE)
        tag=args["Tag"]
        match=re.fullmatch(r"v(\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?)",tag)
        if not match: raise RuntimeError(f"{tag} is not a release tag (v<major>.<minor>.<patch>)")
        version=match.group(1)
        if os.environ.get("CI_COMMIT_TAG") and os.environ["CI_COMMIT_TAG"] != tag: raise RuntimeError(f"pipeline tag {os.environ['CI_COMMIT_TAG']} differs from -Tag {tag}")
        repo=Path(__file__).resolve().parent.parent
        api=f"{args['GitLab']}/api/v4/projects/{urllib.parse.quote(args['Project'],safe='')}"
        os.environ["CODESIGN_PROJECT_NAME"]="UDM"
        verify=repo/"tools"/"signing"/"verify.py"
        thumb=release_core.cert_thumbprint(repo/"docs"/"signing"/"UDM-codesign.cer")
        gh_identity=sidecar.get_github_release_identity_regexp(args["GitHubRepo"],tag)
        token=os.environ.get("GITLAB_TOKEN")
        token_file=Path(os.environ.get("LOCALAPPDATA",""))/"UDM-release"/"gitlab-token.clixml"
        if not token and token_file.is_file(): token=release_core.signing_common.read_password(token_file)
        headers={"PRIVATE-TOKEN":token} if token else {}
        if not token and os.environ.get("CI_JOB_TOKEN"): headers={"JOB-TOKEN":os.environ["CI_JOB_TOKEN"]}
        elif not token and not args["DryRun"]:
            token=getpass.getpass("GitLab access token (scope: api): "); headers={"PRIVATE-TOKEN":token}
        step(f"Reading GitHub release {tag} ({args['GitHubRepo']})")
        gh_headers={"Accept":"application/vnd.github+json","User-Agent":"udm-release-mirror"}
        if os.environ.get("GITHUB_TOKEN"): gh_headers["Authorization"]="Bearer "+os.environ["GITHUB_TOKEN"]
        deadline=time.time()+args["WaitMinutes"]*60; encoded_tag=urllib.parse.quote(tag,safe="")
        while True:
            try:
                release=request_json(f"https://api.github.com/repos/{args['GitHubRepo']}/releases/tags/{encoded_tag}",gh_headers); break
            except Exception as exc:
                if time.time()>=deadline: raise RuntimeError(f"GitHub release {tag} not found: {exc}") from None
                print("not there yet, waiting a minute"); time.sleep(60)
        if release.get("draft"): raise RuntimeError(f"GitHub release {tag} is a draft: mirror only a published release")
        assets=release.get("assets",[]); print(f"{release.get('name')}, {len(assets)} files")
        if not args["DryRun"]:
            exists=True
            try: request_json(f"{api}/releases/{encoded_tag}",headers)
            except Exception: exists=False
            if exists: raise RuntimeError(f"GitLab release {tag} already exists. The mirror never overwrites a release.")
        out=repo/"target"/"release-gitlab-mirror"/tag; shutil.rmtree(out,ignore_errors=True); out.mkdir(parents=True,exist_ok=True)
        alias_dir=out/"alias"; alias_dir.mkdir(exist_ok=True)
        paths={}
        for asset in assets:
            file=out/asset["name"]
            for attempt in range(1,6):
                try: download(asset["browser_download_url"],file,{"User-Agent":"udm-release-mirror"}); break
                except Exception:
                    if attempt>=5: raise
                    time.sleep(30*attempt)
            paths[asset["name"]]=str(file); print("  "+asset["name"])
        step("Checking the files")
        setup_name=f"UDM-{version}-setup.exe"; zip_names=sidecar.get_portable_zip_names(version); zip_name=zip_names["Primary"]; alias_zip_name=zip_names["Alias"]
        sums_file=out/"SHA256SUMS.txt"
        if "SHA256SUMS.txt" not in paths: raise RuntimeError("SHA256SUMS.txt is missing from the GitHub release")
        listed=[]
        for line in sums_file.read_text(encoding="utf-8").splitlines():
            if not line.strip(): continue
            digest,name=line.split(None,1); name=name.strip()
            if name not in paths: raise RuntimeError(f"{name} is listed in SHA256SUMS.txt but was not attached to the GitHub release")
            if sidecar.sha256_file(paths[name]).lower()!=digest.lower(): raise RuntimeError(f"{name} does not match SHA256SUMS.txt")
            listed.append(name); print(f"  {name} OK")
        for need in (setup_name,zip_name,"udm-setup.exe"):
            if need not in listed: raise RuntimeError(f"{need} is not listed in the GitHub SHA256SUMS.txt")
        if zip_name+".sha256" not in paths: raise RuntimeError(f"the sidecar {zip_name}.sha256 is missing from the GitHub release")
        bundle_path=Path(str(sums_file)+".sigstore.json")
        if not bundle_path.is_file(): raise RuntimeError("SHA256SUMS.txt.sigstore.json is missing from the GitHub release")
        cosign=os.environ.get("COSIGN_PATH") or shutil.which("cosign")
        if not cosign: raise RuntimeError("cosign is not available to verify the GitHub Sigstore bundle")
        result=subprocess.run([cosign,"verify-blob","--bundle",str(bundle_path),"--certificate-oidc-issuer","https://token.actions.githubusercontent.com","--certificate-identity-regexp",gh_identity,str(sums_file)])
        if result.returncode!=0: raise RuntimeError("Sigstore verification of the GitHub SHA256SUMS.txt failed")
        print("  SHA256SUMS.txt Sigstore signature OK (GitHub release workflow identity)")
        zip_path=paths[zip_name]; sidecar.test_portable_sidecar(zip_path,paths[zip_name+".sha256"],zip_name); print(f"  {zip_name}.sha256 OK")
        for target in (paths[setup_name],paths["udm-setup.exe"]): run([sys.executable,str(verify),"-Path",target,"-ExpectedThumbprint",thumb,"-ProjectName","UDM"])
        check=repo/"target"/"release-gitlab-mirror"/f"{tag}-zip"; shutil.rmtree(check,ignore_errors=True); check.mkdir(parents=True)
        with zipfile.ZipFile(zip_path) as archive: archive.extractall(check)
        exes=list(check.rglob("*.exe"))
        if not exes: raise RuntimeError("the portable zip carries no executables")
        for exe in exes: run([sys.executable,str(verify),"-Path",str(exe),"-ExpectedThumbprint",thumb,"-ProjectName","UDM"])
        shutil.rmtree(check,ignore_errors=True)
        step("Composing the GitLab asset set")
        alias_zip=alias_dir/alias_zip_name; shutil.copyfile(zip_path,alias_zip)
        alias_sidecar=sidecar.new_portable_sidecar(alias_zip,alias_dir); alias_sidecar_name=Path(alias_sidecar).name
        sidecar.test_portable_sidecar(alias_zip,alias_sidecar,alias_zip_name)
        bundle_path.unlink(missing_ok=True); paths.pop("SHA256SUMS.txt.sigstore.json",None)
        lines=[x for x in sums_file.read_text(encoding="utf-8").splitlines() if x.strip()]
        lines.append(f"{sidecar.sha256_file(alias_zip)}  {alias_zip_name}")
        sums_file.write_text("\n".join(lines)+"\n",encoding="utf-8")
        paths[alias_zip_name]=str(alias_zip); paths[alias_sidecar_name]=alias_sidecar
        signed=False
        if not args["DryRun"]:
            signed=bool(sign_sums.sign_sha256_sums(sums_file))
            if os.environ.get("CI") and not signed: raise RuntimeError("the GitLab SHA256SUMS.txt could not be signed with Sigstore")
            if signed: paths["SHA256SUMS.txt.sigstore.json"]=str(sums_file)+".sigstore.json"
        notes=f"{release.get('body','')}\n\nThe same files are published on GitHub: https://github.com/{args['GitHubRepo']}/releases/tag/{tag}"
        if signed: notes+=f"\n\nOn GitLab, `SHA256SUMS.txt` also lists `{alias_zip_name}` and is signed under the GitLab job identity: `cosign verify-blob --bundle SHA256SUMS.txt.sigstore.json --certificate-oidc-issuer https://gitlab.com --certificate-identity-regexp '^https://gitlab.com/{args['Project']}//' SHA256SUMS.txt`."
        notes+="\n"
        if args["DryRun"]:
            step("Dry run: nothing uploaded")
            for name in sorted(paths): print("  "+name)
            print(f"Kept in {out}"); return 0
        step("Uploading to the GitLab package registry")
        stable={setup_name:"UDM-setup.exe"}; links=[]
        for name in sorted(paths):
            url=f"{api}/packages/generic/udm/{version}/{urllib.parse.quote(name)}"
            upload(url,headers,paths[name]); print("  "+name)
            is_package=name in stable or name=="udm-setup.exe"; direct=stable.get(name,name)
            links.append({"name":name,"url":url,"direct_asset_path":"/"+direct,"link_type":"package" if is_package else "other"})
        for s in (zip_name+".sha256",alias_sidecar_name):
            link=next((x for x in links if x["name"]==s),None)
            if not link: raise RuntimeError(f"the sidecar {s} was not added to the release")
            sidecar.test_versioned_sidecar_link(link,s)
        step(f"Creating GitLab release {tag}")
        body=json.dumps({"name":release.get("name"),"tag_name":tag,"description":notes,"assets":{"links":links}},ensure_ascii=False).encode("utf-8")
        request_json(f"{api}/releases",headers,method="POST",data=body,content_type="application/json; charset=utf-8")
        step("Verifying the published notes")
        raw=request_json(f"{api}/releases/{encoded_tag}",headers,raw=True); stored=json.loads(raw.decode("utf-8")).get("description","")
        if stored.rstrip()!=notes.rstrip(): raise RuntimeError("The stored GitLab release notes differ from the composed notes (encoding corruption in the publish chain).")
        print("Stored notes match the composed notes exactly."); print(f"Done: {args['GitLab']}/{args['Project']}/-/releases/{tag}"); print(f"Latest installer: {args['GitLab']}/{args['Project']}/-/releases/permalink/latest/downloads/UDM-setup.exe")
        return 0
    except SystemExit: raise
    except Exception as exc: return exit_with_error(exc)

if __name__ == "__main__": raise SystemExit(main())
