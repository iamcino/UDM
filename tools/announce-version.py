#!/usr/bin/env python3
"""Tells UDM up to 0.15.0 about a release that is out.

Those builds read version.json on main and offer its version at once, so the
file changes only after the files of the release are published. Newer builds ask
for the latest release and never read it.

Usage: python3 tools/announce-version.py vX.Y.Z
Run by release.yml in a clone of the repository. MAIN_TOKEN is a token of the
owner's own account that may write the contents of this repository; it is only
handed to git and never printed. Exit 0 when main names the version.
"""

import base64
import os
import re
import subprocess
import sys
from pathlib import Path

OWNER = {"NAME": "Cino", "EMAIL": "duongtheson@proton.me"}
FILE = "version.json"


def number(version):
    return tuple(int(part) for part in version.split("."))


def bumped(text, version):
    """version.json with `version` in it, or None when it is there already."""
    name = re.search(r'"versionName": "(\d+\.\d+\.\d+)"', text)
    code = re.search(r'"versionCode": (\d+)', text)
    if not name or not code:
        raise ValueError(f"{FILE} does not have the expected fields")
    if number(name.group(1)) >= number(version):
        return None
    text = text.replace(name.group(0), f'"versionName": "{version}"')
    return text.replace(code.group(0), f'"versionCode": {int(code.group(1)) + 1}')


def git(*args, env=None):
    return subprocess.run(["git", *args], check=True, capture_output=True, env=env).stdout


def environment(token):
    env = dict(os.environ)
    env.pop("MAIN_TOKEN", None)
    for role in ("AUTHOR", "COMMITTER"):
        for key, value in OWNER.items():
            env[f"GIT_{role}_{key}"] = value
    if token:
        # The empty value drops the header that actions/checkout left behind.
        login = base64.b64encode(f"x-access-token:{token}".encode()).decode()
        header = "http.https://github.com/.extraheader"
        env.update({
            "GIT_CONFIG_COUNT": "2",
            "GIT_CONFIG_KEY_0": header, "GIT_CONFIG_VALUE_0": "",
            "GIT_CONFIG_KEY_1": header, "GIT_CONFIG_VALUE_1": f"AUTHORIZATION: basic {login}",
        })
    return env


def announce(version, token):
    env = environment(token)
    for left in (2, 1, 0):
        git("fetch", "--quiet", "origin", "main", env=env)
        git("checkout", "--quiet", "--force", "--detach", "FETCH_HEAD")
        path = Path(git("rev-parse", "--show-toplevel").decode().strip()) / FILE
        text = bumped(path.read_bytes().decode("utf-8"), version)
        if text is None:
            return "main names this version or a newer one already"
        path.write_bytes(text.encode("utf-8"))
        git("add", FILE, env=env)
        git("commit", "--quiet", "-m", f"Announce UDM {version} to versions up to 0.15.0", env=env)
        try:
            git("push", "--quiet", "origin", "HEAD:refs/heads/main", env=env)
            return f"main names {version} now"
        except subprocess.CalledProcessError:
            # Someone may have pushed in between.
            if not left:
                raise


def main():
    tag = sys.argv[1] if len(sys.argv) == 2 else ""
    if not re.fullmatch(r"v\d+\.\d+\.\d+", tag):
        print(__doc__)
        return 2
    try:
        print(announce(tag[1:], os.environ.get("MAIN_TOKEN", "")))
        return 0
    except subprocess.CalledProcessError as error:
        print(f"git {error.cmd[1]} failed: {error.stderr.decode('utf-8', 'replace').strip()}")
        return 1


if __name__ == "__main__":
    sys.exit(main())
