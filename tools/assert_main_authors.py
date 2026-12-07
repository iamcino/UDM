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
Only the author is checked, name and email both: they must equal
Cino <duongtheson@proton.me> exactly. The committer is not checked:
merges and rebases churn committer identity normally, author is the
invariant.
"""

import os
import subprocess
import sys

ALLOWED_AUTHOR_EMAIL = "duongtheson@proton.me"
ALLOWED_AUTHOR_NAME = "Cino"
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


def git_log(range_spec):
    """Return the decoded log text for range_spec, or None on git error."""
    fmt = FIELD_SEP.join(["%H", "%an", "%ae", "%s"])
    proc = subprocess.run(
        ["git", "log", "--format=" + fmt, range_spec],
        capture_output=True,
    )
    if proc.returncode != 0:
        sys.stderr.write(proc.stderr.decode("utf-8", errors="replace"))
        return None
    return proc.stdout.decode("utf-8", errors="replace")


def offenders(range_spec):
    """Return (count, [offending lines]) or None on git error."""
    text = git_log(range_spec)
    if text is None:
        return None
    rows = [line for line in text.splitlines() if line]
    bad = []
    for line in rows:
        sha, name, email, subject = line.split(FIELD_SEP, 3)
        if name != ALLOWED_AUTHOR_NAME or email != ALLOWED_AUTHOR_EMAIL:
            bad.append((sha, name, email, subject))
    return len(rows), bad


def main(argv):
    if len(argv) > 2:
        print("usage: assert_main_authors.py [range]", file=sys.stderr)
        return 2
    if len(argv) == 2 and ".." in argv[1]:
        range_spec = argv[1]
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
    result = offenders(range_spec)
    if result is None:
        return 2
    count, bad = result
    print(f"range {range_spec}: {count} commit(s) checked")
    if bad:
        for sha, name, email, subject in bad:
            print(f"OFFENDING {sha} {name} <{email}> {subject}")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
