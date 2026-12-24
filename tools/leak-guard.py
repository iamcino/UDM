#!/usr/bin/env python3
"""Leak guard: internal material must not enter this public repository.

junk-guard.py covers tracked junk *paths* (logs, scratch notes). This
guard covers the leak classes that slipped past it repeatedly
(THEMES-CENSUS.md at the root via PR #96, preserved run logs carrying a
real Windows account path, internal machine names in test comments):

1. Root allowlist - a new file at the repository root, or a new
   top-level directory, fails until it is added to the allowlist in
   the same change. Scratch notes, handoffs and evidence dumps have
   no root path to land on by accident.
2. Secret and agent-material paths - .env files, private keys,
   signing containers, agent skill/config directories (.agents/,
   .claude/) and note_for_agent* handoff notes are refused anywhere,
   even if force-added past .gitignore. Regression knowledge that is
   worth keeping belongs in docs/, written for any reader.
3. Content scan of every tracked file for high-confidence internal
   identifiers: private-key headers, token formats, private and
   CGNAT/tailnet addresses, real user-account paths (placeholder
   names such as C:\\Users\\u stay legal), and internal machine
   names. Binary files are scanned as latin-1 so text embedded in
   image metadata is covered too; pixel content is not (screenshots
   still need the manifest assertion at capture time).

Deliberate exceptions go in CONTENT_EXEMPTIONS with a reason, scoped
to one rule and one path prefix. Keep that list short: every entry
is a hole.

Usage: leak-guard.py
Exit codes: 0 clean, 1 findings listed, 2 git error.
"""

import fnmatch
import re
import subprocess
import sys
from pathlib import Path, PurePosixPath

ROOT_FILES = {
    ".gitattributes",
    ".gitignore",
    ".gitlab-ci.yml",
    "CHANGELOG.md",
    "CHANGELOG.vi.md",
    "Cargo.lock",
    "Cargo.toml",
    "LICENSE",
    "README.en.md",
    "README.md",
    "deny.toml",
    "rust-toolchain.toml",
    "version.json",
}

TOP_DIRS = {
    ".cargo",
    ".github",
    "assets",
    "crates",
    "docs",
    "extension",
    "packaging",
    "tools",
}

SECRET_SUFFIXES = (".pfx", ".p12", ".pem", ".key", ".keystore", ".jks")

# Agent working material, refused at any depth: skill/config
# directories and handoff notes addressed to an agent. The second
# note pattern is subsumed by the first; both are listed so the
# policy reads exactly as ruled.
AGENT_DIRS = {".agents", ".claude"}
AGENT_NOTE_PATTERNS = ("note_for_agent*", "note_for_agents*")

PLACEHOLDER_USERS = {
    "u", "x", "me", "user", "username", "runner", "public", "default",
    "example", "exampleuser", "cino", "test", "temp", "tmp",
}

# (rule, path prefix) -> reason. The guard's own source and tests name
# the patterns they block, so they are exempt from content rules only;
# path rules still apply to them.
CONTENT_EXEMPTIONS = {
    ("*", "tools/leak-guard.py"): "guard source names the patterns",
    ("*", "tools/test-leak-guard.py"): "negative cases embed samples",
    ("user-path", "docs/transport-flake/"):
        "preserved timing evidence; account path is part of the record",
    ("private-address", "crates/core/src/net/stack.rs"):
        "the standard local network ranges, which never use a proxy",
}

RULES = [
    ("private-key", re.compile(r"-----BEGIN [A-Z ]*PRIVATE KEY-----")),
    ("token", re.compile(
        r"\b(?:ghp_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}"
        r"|glpat-[A-Za-z0-9_-]{15,}|AKIA[0-9A-Z]{16}"
        r"|xox[baprs]-[A-Za-z0-9-]{10,})\b")),
    ("private-address", re.compile(
        r"\b(?:10\.\d{1,3}\.\d{1,3}\.\d{1,3}"
        r"|172\.(?:1[6-9]|2\d|3[01])\.\d{1,3}\.\d{1,3}"
        r"|192\.168\.\d{1,3}\.\d{1,3}"
        r"|100\.(?:6[4-9]|[7-9]\d|1[01]\d|12[0-7])\.\d{1,3}\.\d{1,3})\b")),
    ("internal-machine", re.compile(
        r"\b(?:garen-pc|viktor-pc|shen-lxc)\b", re.IGNORECASE)),
]

USER_PATH = re.compile(
    r"(?:[A-Za-z]:\\Users\\|/home/|/Users/)([A-Za-z0-9_.-]+)")


def path_reason(path):
    parts = PurePosixPath(path).parts
    name = parts[-1]
    if any(part.lower() in AGENT_DIRS for part in parts):
        return "agent material directory (.agents/.claude) is never tracked"
    if any(fnmatch.fnmatchcase(name.lower(), pattern)
           for pattern in AGENT_NOTE_PATTERNS):
        return "agent handoff note (note_for_agent*) is never tracked"
    if len(parts) == 1 and name not in ROOT_FILES:
        return "root file not in allowlist (add deliberately or move it)"
    if len(parts) > 1 and parts[0] not in TOP_DIRS:
        return "top-level directory not in allowlist"
    if name == ".env" or (name.startswith(".env.")
                          and name != ".env.example"):
        return "environment file"
    if name.lower().endswith(SECRET_SUFFIXES):
        return "secret material file"
    return None


def exempt(rule, path):
    return any(
        (r == "*" or r == rule) and path.startswith(prefix)
        for (r, prefix) in CONTENT_EXEMPTIONS
    )


def content_findings(path, text):
    """[(rule, matched sample)] for one file's text."""
    findings = []
    for rule, pattern in RULES:
        if exempt(rule, path):
            continue
        match = pattern.search(text)
        if match:
            findings.append((rule, match.group(0)[:60]))
    if not exempt("user-path", path):
        for match in USER_PATH.finditer(text):
            if match.group(1).lower() not in PLACEHOLDER_USERS:
                findings.append(("user-path", match.group(0)[:60]))
                break
    return findings


def tracked_files():
    result = subprocess.run(
        ["git", "ls-files", "-z"],
        stdout=subprocess.PIPE, stderr=subprocess.PIPE, check=False)
    if result.returncode != 0:
        sys.stderr.write(result.stderr.decode("utf-8", "replace"))
        return None
    return [p for p in result.stdout.decode("utf-8", "replace").split("\0") if p]


def main():
    files = tracked_files()
    if files is None:
        print("leak-guard: git ls-files failed")
        return 2
    problems = []
    for path in files:
        reason = path_reason(path)
        if reason:
            problems.append((path, reason))
            continue
        try:
            text = Path(path).read_bytes().decode("latin-1")
        except OSError as exc:
            problems.append((path, f"unreadable: {exc}"))
            continue
        for rule, sample in content_findings(path, text):
            problems.append((path, f"{rule}: {sample}"))
    if problems:
        print(f"leak-guard: {len(problems)} finding(s)")
        for path, why in problems:
            print(f"  {why:40} {path}")
        print("Remove the material, or record a scoped exemption "
              "in CONTENT_EXEMPTIONS with a reason.")
        return 1
    print(f"leak-guard: ok - {len(files)} tracked files, "
          "no internal material found")
    return 0


if __name__ == "__main__":
    sys.exit(main())
