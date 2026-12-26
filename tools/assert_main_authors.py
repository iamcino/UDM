#!/usr/bin/env python3
"""Author guard: every commit in a range must be authored by Cino.

Main history is sole-author Cino <duongtheson@proton.me>. A commit by
any other author reaching main once forced a full history rewrite
(2026-12-07); this guard catches that shape before it lands (the
land-path hook) and again in CI if it ever does.

Usage: assert_main_authors.py [range-or-sha]
  An explicit range (with ..) always wins and is checked full-range,
  merges included - no first-parent exemption. A bare full SHA, or
  no argument (target HEAD), is a zero-before push: the range is
  <anchor>..target when the anchor in tools/author_guard_anchor.txt
  is an ancestor of the target, else target~50..target, so standing
  pre-guard history is never re-judged. An unreadable anchor file or
  a git error exits 2, never 0.
Exit codes:
  0 - every commit in the range is Cino-authored (count printed).
  1 - offending commits exist; each is listed (sha, name, email,
      subject).
  2 - usage or git error. An empty explicit range still prints the
      range and the count; it never passes silently.
Only the author is checked, name and email both: the pair must be
one of the owner's identities (Cino ruling 2026-12-11: all six of Cino's emails (see OWNER_EMAILS below) are Cino; GitHub
squash-merge authors as "iamcino" <iamcino@yahoo.com>). The committer
is not checked in the default mode: merges and rebases churn
committer identity normally, author is the invariant.

With --strict-identity (v4, author_guard_discipline v4), the committer
is checked too, name and email both: an owner identity, or the GitHub
web-flow committer of a squash-merge whose author already passed. Every caller uses
it: the PR-range CI check, the land path (tools/push-both.py) and the
main-push backstop, for every range that names its start.

Landing (Cino ruling 2026-12-26): a local squash, or a squash-merge
from Cino's own GitHub account. Never merge with an App or bot token,
because the commit then carries its name: read the signed-in identity
again before a merge with gh, and stop at app/*.
"""

import os
import subprocess
import sys

# Owner identity set (Cino rulings 2026-12-11): all six of Cino's
# emails are the owner - duongtheson@proton.me (primary contact; local
# lands, Agent commits), iamcino@yahoo.com (GitHub account email;
# GitHub squash-merge authors as "iamcino" <iamcino@yahoo.com>),
# dtson.us@gmail.com, bmt.cino@gmail.com, techlab.cino@gmail.com,
# iamcino@live.com. Name "Cino" is accepted for every email, plus
# "iamcino" for the yahoo pair. Bot/agent authors stay banned. Agents
# still commit only as Cino <duongtheson@proton.me> (Layer 0).
OWNER_EMAILS = (
    "duongtheson@proton.me",
    "iamcino@yahoo.com",
    "dtson.us@gmail.com",
    "bmt.cino@gmail.com",
    "techlab.cino@gmail.com",
    "iamcino@live.com",
)
# What GitHub writes on a web merge since the account keeps its addresses
# private (Cino ruling 2026-12-22). The number is the account's id, so it
# names no one else.
WEB_EMAIL = "3177672+iamcino@users.noreply.github.com"
OWNER_IDENTITIES = {("Cino", email) for email in (*OWNER_EMAILS, WEB_EMAIL)} | {
    ("iamcino", "iamcino@yahoo.com"),
    ("iamcino", WEB_EMAIL),
}
# Committer of a GitHub web squash-merge; acceptable only because the
# author check binds the commit to the owner first.
WEB_FLOW_COMMITTER = ("GitHub", "noreply@github.com")


def author_ok(name, email):
    return (name, email) in OWNER_IDENTITIES


def committer_ok(name, email):
    return (name, email) in OWNER_IDENTITIES or (name, email) == WEB_FLOW_COMMITTER
ANCHOR_FILE = os.path.join(
    os.path.dirname(os.path.abspath(__file__)), "author_guard_anchor.txt"
)


def read_anchor():
    """First non-comment line of the anchor file, or None."""
    try:
        with open(ANCHOR_FILE) as fh:
            for line in fh:
                line = line.strip()
                if line and not line.startswith("#"):
                    return line
    except OSError:
        return None
    return None


def is_ancestor(anc, rev):
    """True/False, or None on git error."""
    proc = subprocess.run(
        ["git", "merge-base", "--is-ancestor", anc, rev],
        capture_output=True,
    )
    if proc.returncode == 0:
        return True
    if proc.returncode == 1:
        return False
    return None


def zero_before_range(target):
    """Anchor-bounded range for a zero-before push to target.

    None means fail closed (the caller exits 2)."""
    anchor = read_anchor()
    if anchor is None:
        return None
    anc = is_ancestor(anchor, target)
    if anc is None:
        return None
    if anc:
        return anchor + ".." + target
    return target + "~50.." + target
FIELD_SEP = "\x1f"


def git_log(range_spec, strict=False):
    """Return the decoded log text for range_spec, or None on git error."""
    fields = ["%H", "%an", "%ae", "%s"]
    if strict:
        fields = ["%H", "%an", "%ae", "%cn", "%ce", "%s"]
    fmt = FIELD_SEP.join(fields)
    proc = subprocess.run(
        ["git", "log", "--format=" + fmt, range_spec],
        capture_output=True,
    )
    if proc.returncode != 0:
        sys.stderr.write(proc.stderr.decode("utf-8", errors="replace"))
        return None
    return proc.stdout.decode("utf-8", errors="replace")


def offenders(range_spec, strict=False):
    """Return (count, [offending lines]) or None on git error."""
    text = git_log(range_spec, strict)
    if text is None:
        return None
    rows = [line for line in text.splitlines() if line]
    bad = []
    for line in rows:
        if strict:
            sha, name, email, cname, cemail, subject = line.split(FIELD_SEP, 5)
            if not author_ok(name, email) or not committer_ok(cname, cemail):
                bad.append((sha, name, email, subject,
                            f"committer {cname} <{cemail}>"))
        else:
            sha, name, email, subject = line.split(FIELD_SEP, 3)
            if not author_ok(name, email):
                bad.append((sha, name, email, subject, None))
    return len(rows), bad


def main(argv):
    strict = "--strict-identity" in argv
    argv = [a for a in argv if a != "--strict-identity"]
    if len(argv) > 2 or any(a.startswith("-") for a in argv[1:]):
        print("usage: assert_main_authors.py [--strict-identity] [range]", file=sys.stderr)
        return 2
    if len(argv) == 2 and ".." in argv[1]:
        range_spec = argv[1]
        # Both ends must be named: git reads a missing one as HEAD, and
        # "..HEAD" would then check nothing and pass.
        old, _, new = range_spec.partition("..")
        if not old or not new or new.startswith("."):
            print(f"author guard: range must look like <old>..<new>, not {range_spec!r}",
                  file=sys.stderr)
            return 2
    elif len(argv) == 2 and len(argv[1]) == 40:
        # A bare full SHA is a zero-before push target (the CI form).
        range_spec = zero_before_range(argv[1])
        if range_spec is None:
            print("author guard: anchor resolution failed", file=sys.stderr)
            return 2
    elif len(argv) == 2:
        range_spec = argv[1]
    else:
        range_spec = zero_before_range("HEAD")
        if range_spec is None:
            print("author guard: anchor resolution failed", file=sys.stderr)
            return 2
    result = offenders(range_spec, strict)
    if result is None:
        return 2
    count, bad = result
    print(f"range {range_spec}: {count} commit(s) checked")
    if bad:
        for sha, name, email, subject, extra in bad:
            line = f"OFFENDING {sha} {name} <{email}> {subject}"
            if extra:
                line += f" ({extra})"
            print(line)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
