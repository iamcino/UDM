#!/usr/bin/env python3
"""Fixture tests for tools/assert_main_authors.py.

Eight legs, all offline:
1. Positive: a range of real Cino commits on main exits 0.
2. Negative: a fixture repo with one Shen-authored commit exits 1
   and names that commit's sha.
3. Broken input: a bogus range exits 2, never 0.
4. Wrong name: a fixture commit with Cino's email but another author
   name exits 1 and names that commit's sha.
5. Merge commit: a Cino-authored merge that brings in a foreign-
   authored commit exits 1 and names the foreign commit's sha.
6. Zero-before, foreign at-or-before the anchor: exits 0 - standing
   pre-guard history is not re-judged (spec case a).
7. Zero-before, foreign after the anchor via merge ancestry: exits
   1 and names the foreign commit's sha (spec case b).
8. Normal before..sha range with a foreign author: exits 1 (spec
   case c).

Run: python3 -m unittest tools.test_assert_main_authors
or:  python3 tools/test_assert_main_authors.py
"""

import os
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.path.join(HERE, "assert_main_authors.py")
REPO_ROOT = os.path.dirname(HERE)


def run_guard(range_spec, cwd, strict=False):
    cmd = [sys.executable, SCRIPT, range_spec]
    if strict:
        cmd = [sys.executable, SCRIPT, "--strict-identity", range_spec]
    proc = subprocess.run(cmd, cwd=cwd, capture_output=True)
    return proc.returncode, proc.stdout.decode("utf-8", errors="replace")


def run_guard_zero_before(target_sha, cwd, anchor_sha):
    """Run a copy of the guard whose anchor file names anchor_sha,
    invoked with a bare target sha (the zero-before CI form)."""
    tools_dir = os.path.join(cwd, "tools")
    os.makedirs(tools_dir, exist_ok=True)
    local_script = os.path.join(tools_dir, "assert_main_authors.py")
    shutil.copy(SCRIPT, local_script)
    with open(os.path.join(tools_dir, "author_guard_anchor.txt"), "w") as fh:
        fh.write(anchor_sha + "\n# fixture anchor\n")
    proc = subprocess.run(
        [sys.executable, local_script, target_sha],
        cwd=cwd,
        capture_output=True,
    )
    return proc.returncode, proc.stdout.decode("utf-8", errors="replace")


def commit_file(cwd, name, text, author, email, message):
    git(cwd, "config", "user.name", author)
    git(cwd, "config", "user.email", email)
    with open(os.path.join(cwd, name), "w") as fh:
        fh.write(text)
    git(cwd, "add", name)
    git(cwd, "commit", "-q", "-m", message)
    return git(cwd, "rev-parse", "HEAD")


def git(cwd, *args, env_extra=None):
    env = dict(os.environ)
    if env_extra:
        env.update(env_extra)
    proc = subprocess.run(
        ["git", *args], cwd=cwd, capture_output=True, env=env
    )
    if proc.returncode != 0:
        raise AssertionError(
            f"git {' '.join(args)} failed: "
            + proc.stderr.decode("utf-8", errors="replace")
        )
    return proc.stdout.decode("utf-8", errors="replace").strip()


class AuthorGuardTests(unittest.TestCase):
    def test_positive_real_main_range_exits_0(self):
        # The guard's premise is the rewritten public main line
        # (sole-author Cino since the 2026-12-07 rewrite). Anchor to
        # its tip commit when the repo carries it - it is this
        # branch's base - and fall back to origin/main otherwise.
        # (The private repo's pre-rewrite history carries Cino's old
        # iamcino@yahoo.com identity and is out of the guard's scope.)
        try:
            main = git(
                REPO_ROOT,
                "rev-parse",
                "--verify",
                "d6fcf1a5036b76a812763fc74f022126dabb48bb^{commit}",
            )
        except AssertionError:
            main = git(REPO_ROOT, "rev-parse", "origin/main")
        # The operative range shape is a landing range (BEFORE..SHA of
        # one push), so the positive leg checks exactly one landing:
        # main~1..main. A wider range is NOT all-Cino on the real
        # history - merges carry their branches' authors with them,
        # and several pre-rewrite fix-forwards sit on the mainline
        # under Shen's name. The guard is a forward guard; the CP2
        # checkpoint names the deeper history plainly.
        code, out = run_guard(f"{main}~1..{main}", REPO_ROOT)
        self.assertEqual(code, 0, out)
        self.assertIn("1 commit(s) checked", out)

    def test_negative_fixture_names_the_offending_sha(self):
        with tempfile.TemporaryDirectory() as tmp:
            git(tmp, "init", "-q")
            git(tmp, "config", "user.name", "Shen")
            git(tmp, "config", "user.email", "shen@example.invalid")
            with open(os.path.join(tmp, "f.txt"), "w") as fh:
                fh.write("fixture\n")
            git(tmp, "add", "f.txt")
            git(tmp, "commit", "-q", "-m", "fixture commit")
            sha = git(tmp, "rev-parse", "HEAD")
            code, out = run_guard("HEAD", tmp)
            self.assertEqual(code, 1, out)
            self.assertIn(sha, out)
            self.assertIn("shen@example.invalid", out)

    def test_wrong_name_right_email_exits_1(self):
        with tempfile.TemporaryDirectory() as tmp:
            git(tmp, "init", "-q")
            git(tmp, "config", "user.name", "Not Cino")
            git(tmp, "config", "user.email", "duongtheson@proton.me")
            with open(os.path.join(tmp, "f.txt"), "w") as fh:
                fh.write("fixture\n")
            git(tmp, "add", "f.txt")
            git(tmp, "commit", "-q", "-m", "fixture commit")
            sha = git(tmp, "rev-parse", "HEAD")
            code, out = run_guard("HEAD", tmp)
            self.assertEqual(code, 1, out)
            self.assertIn(sha, out)
            self.assertIn("Not Cino", out)

    def test_merge_commit_introducing_foreign_author_exits_1(self):
        with tempfile.TemporaryDirectory() as tmp:
            git(tmp, "init", "-q")
            git(tmp, "config", "user.name", "Cino")
            git(tmp, "config", "user.email", "duongtheson@proton.me")
            with open(os.path.join(tmp, "f.txt"), "w") as fh:
                fh.write("base\n")
            git(tmp, "add", "f.txt")
            git(tmp, "commit", "-q", "-m", "base commit")
            base = git(tmp, "rev-parse", "HEAD")
            main_branch = git(tmp, "rev-parse", "--abbrev-ref", "HEAD")
            git(tmp, "checkout", "-q", "-b", "side")
            git(tmp, "config", "user.name", "Shen")
            git(tmp, "config", "user.email", "shen@example.invalid")
            with open(os.path.join(tmp, "g.txt"), "w") as fh:
                fh.write("side\n")
            git(tmp, "add", "g.txt")
            git(tmp, "commit", "-q", "-m", "foreign side commit")
            foreign = git(tmp, "rev-parse", "HEAD")
            git(tmp, "checkout", "-q", main_branch)
            git(tmp, "config", "user.name", "Cino")
            git(tmp, "config", "user.email", "duongtheson@proton.me")
            git(tmp, "merge", "-q", "--no-ff", "-m", "merge side", "side")
            code, out = run_guard(f"{base}..HEAD", tmp)
            self.assertEqual(code, 1, out)
            self.assertIn(foreign, out)
            self.assertIn("shen@example.invalid", out)

    def test_zero_before_foreign_at_or_before_anchor_exits_0(self):
        # Spec case (a): the foreign commit sits at-or-before the
        # anchor; the zero-before fallback must not re-judge it.
        with tempfile.TemporaryDirectory() as tmp:
            git(tmp, "init", "-q")
            foreign = commit_file(
                tmp, "f.txt", "foreign\n", "Shen",
                "shen@example.invalid", "foreign pre-guard commit")
            anchor = commit_file(
                tmp, "a.txt", "anchor\n", "Cino",
                "duongtheson@proton.me", "anchor commit")
            head = commit_file(
                tmp, "h.txt", "head\n", "Cino",
                "duongtheson@proton.me", "post-anchor commit")
            code, out = run_guard_zero_before(head, tmp, anchor)
            self.assertEqual(code, 0, out)
            self.assertNotIn(foreign, out)

    def test_zero_before_foreign_after_anchor_via_merge_exits_1(self):
        # Spec case (b): the foreign commit lands after the anchor
        # and reaches the tip through merge ancestry.
        with tempfile.TemporaryDirectory() as tmp:
            git(tmp, "init", "-q")
            commit_file(
                tmp, "b.txt", "base\n", "Cino",
                "duongtheson@proton.me", "base commit")
            anchor = commit_file(
                tmp, "a.txt", "anchor\n", "Cino",
                "duongtheson@proton.me", "anchor commit")
            main_branch = git(tmp, "rev-parse", "--abbrev-ref", "HEAD")
            git(tmp, "checkout", "-q", "-b", "side")
            foreign = commit_file(
                tmp, "s.txt", "side\n", "Shen",
                "shen@example.invalid", "foreign side commit")
            git(tmp, "checkout", "-q", main_branch)
            git(tmp, "config", "user.name", "Cino")
            git(tmp, "config", "user.email", "duongtheson@proton.me")
            git(tmp, "merge", "-q", "--no-ff", "-m", "merge side", "side")
            head = git(tmp, "rev-parse", "HEAD")
            code, out = run_guard_zero_before(head, tmp, anchor)
            self.assertEqual(code, 1, out)
            self.assertIn(foreign, out)

    def test_explicit_range_with_foreign_author_exits_1(self):
        # Spec case (c): a normal before..sha range stays full-range.
        with tempfile.TemporaryDirectory() as tmp:
            git(tmp, "init", "-q")
            base = commit_file(
                tmp, "b.txt", "base\n", "Cino",
                "duongtheson@proton.me", "base commit")
            foreign = commit_file(
                tmp, "f.txt", "foreign\n", "Shen",
                "shen@example.invalid", "foreign commit")
            code, out = run_guard(f"{base}..HEAD", tmp)
            self.assertEqual(code, 1, out)
            self.assertIn(foreign, out)

    def test_bogus_range_exits_2_never_0(self):
        code, _ = run_guard("no-such-ref..HEAD", REPO_ROOT)
        self.assertEqual(code, 2)




    def test_strict_wrong_committer_exits_1(self):
        # v4: correct author, foreign committer -> strict mode exits 1
        # and names the sha; default mode exits 0 (author invariant).
        with tempfile.TemporaryDirectory() as td:
            git(td, "init", "-q")
            base = commit_file(td, "a.txt", "a\n", "Cino",
                               "duongtheson@proton.me", "base")
            env = {"GIT_COMMITTER_NAME": "AgentX",
                   "GIT_COMMITTER_EMAIL": "agent@example.com"}
            git(td, "config", "user.name", "Cino")
            git(td, "config", "user.email", "duongtheson@proton.me")
            with open(os.path.join(td, "b.txt"), "w") as fh:
                fh.write("b\n")
            git(td, "add", "b.txt")
            git(td, "commit", "-q", "-m", "foreign committer", env_extra=env)
            head = git(td, "rev-parse", "HEAD")
            rc, out = run_guard(f"{base}..{head}", td, strict=True)
            self.assertEqual(rc, 1, out)
            self.assertIn(head, out)
            rc2, out2 = run_guard(f"{base}..{head}", td)
            self.assertEqual(rc2, 0, out2)

    def test_strict_clean_range_exits_0(self):
        with tempfile.TemporaryDirectory() as td:
            git(td, "init", "-q")
            base = commit_file(td, "a.txt", "a\n", "Cino",
                               "duongtheson@proton.me", "base")
            head = commit_file(td, "b.txt", "b\n", "Cino",
                               "duongtheson@proton.me", "clean")
            rc, out = run_guard(f"{base}..{head}", td, strict=True)
            self.assertEqual(rc, 0, out)

    def test_strict_web_squash_identity_exits_0(self):
        # Cino ruling 2026-12-11: iamcino@yahoo.com is Cino's GitHub
        # account email; a GitHub squash-merge (author iamcino
        # <iamcino@yahoo.com>, committer GitHub <noreply@github.com>)
        # is a legitimate land and passes strict mode.
        with tempfile.TemporaryDirectory() as td:
            git(td, "init", "-q")
            base = commit_file(td, "a.txt", "a\n", "Cino",
                               "duongtheson@proton.me", "base")
            env = {"GIT_COMMITTER_NAME": "GitHub",
                   "GIT_COMMITTER_EMAIL": "noreply@github.com"}
            git(td, "config", "user.name", "iamcino")
            git(td, "config", "user.email", "iamcino@yahoo.com")
            with open(os.path.join(td, "b.txt"), "w") as fh:
                fh.write("b\n")
            git(td, "add", "b.txt")
            git(td, "commit", "-q", "-m", "web squash", env_extra=env)
            head = git(td, "rev-parse", "HEAD")
            rc, out = run_guard(f"{base}..{head}", td, strict=True)
            self.assertEqual(rc, 0, out)
            rc2, out2 = run_guard(f"{base}..{head}", td)
            self.assertEqual(rc2, 0, out2)

    def test_strict_web_flow_does_not_excuse_a_foreign_author(self):
        # GitHub as committer counts only once the author is the owner:
        # this is what a merge with an App token looks like.
        with tempfile.TemporaryDirectory() as td:
            git(td, "init", "-q")
            base = commit_file(td, "a.txt", "a\n", "Cino",
                               "duongtheson@proton.me", "base")
            env = {"GIT_COMMITTER_NAME": "GitHub",
                   "GIT_COMMITTER_EMAIL": "noreply@github.com"}
            git(td, "config", "user.name", "some-app[bot]")
            git(td, "config", "user.email",
                "1+some-app[bot]@users.noreply.github.com")
            git(td, "commit", "-q", "--allow-empty", "-m", "app squash",
                env_extra=env)
            head = git(td, "rev-parse", "HEAD")
            rc, out = run_guard(f"{base}..{head}", td, strict=True)
            self.assertEqual(rc, 1, out)
            self.assertIn(head, out)

    def test_foreign_merge_commit_of_owner_commits_exits_1(self):
        # Only the merge itself is foreign, both sides are the owner's.
        with tempfile.TemporaryDirectory() as td:
            git(td, "init", "-q")
            base = commit_file(td, "a.txt", "a\n", "Cino",
                               "duongtheson@proton.me", "base")
            main_branch = git(td, "rev-parse", "--abbrev-ref", "HEAD")
            git(td, "checkout", "-q", "-b", "side")
            commit_file(td, "s.txt", "s\n", "Cino",
                        "duongtheson@proton.me", "side")
            git(td, "checkout", "-q", main_branch)
            git(td, "config", "user.name", "Agent")
            git(td, "config", "user.email", "agent@example.com")
            git(td, "merge", "-q", "--no-ff", "-m", "merge side", "side")
            head = git(td, "rev-parse", "HEAD")
            rc, out = run_guard(f"{base}..{head}", td)
            self.assertEqual(rc, 1, out)
            self.assertIn(head, out)

    def test_empty_range_prints_the_count(self):
        code, out = run_guard("HEAD..HEAD", REPO_ROOT, strict=True)
        self.assertEqual(code, 0, out)
        self.assertIn("0 commit(s) checked", out)

    def test_wrong_usage_exits_2(self):
        proc = subprocess.run([sys.executable, SCRIPT, "HEAD", "HEAD"],
                              cwd=REPO_ROOT, capture_output=True)
        self.assertEqual(proc.returncode, 2)

    def test_bot_author_exits_1(self):
        # Bot authors stay banned under the two-email ruling.
        with tempfile.TemporaryDirectory() as td:
            git(td, "init", "-q")
            base = commit_file(td, "a.txt", "a\n", "Cino",
                               "duongtheson@proton.me", "base")
            head = commit_file(
                td, "b.txt", "b\n", "github-actions[bot]",
                "41898282+github-actions[bot]@users.noreply.github.com",
                "bot commit")
            rc, out = run_guard(f"{base}..{head}", td)
            self.assertEqual(rc, 1, out)
            self.assertIn(head, out)

    def test_range_with_a_missing_end_exits_2(self):
        # git would read the missing end as HEAD, check nothing and pass.
        with tempfile.TemporaryDirectory() as td:
            git(td, "init", "-q")
            commit_file(td, "a.txt", "a\n", "Cino",
                        "duongtheson@proton.me", "base")
            commit_file(td, "b.txt", "b\n", "Agent",
                        "agent@example.com", "foreign")
            for range_spec in ("..HEAD", "HEAD..", "..", "HEAD~1...HEAD", "--all"):
                with self.subTest(range_spec=range_spec):
                    rc, out = run_guard(range_spec, td)
                    self.assertEqual(rc, 2, out)

    def test_third_email_exits_1(self):
        # Cino's name with a third email is not an owner identity.
        with tempfile.TemporaryDirectory() as td:
            git(td, "init", "-q")
            base = commit_file(td, "a.txt", "a\n", "Cino",
                               "duongtheson@proton.me", "base")
            head = commit_file(td, "b.txt", "b\n", "Cino",
                               "agent@example.com", "third email")
            rc, out = run_guard(f"{base}..{head}", td)
            self.assertEqual(rc, 1, out)
            self.assertIn(head, out)

    def test_each_owner_email_exits_0(self):
        # Six-email ruling 2026-12-11: Cino under each of his six
        # emails (author and committer) passes, strict mode included.
        # Third-party and bot legs already exist above
        # (test_third_email_exits_1, test_bot_author_exits_1).
        for email in ["duongtheson@proton.me", "iamcino@yahoo.com",
                      "dtson.us@gmail.com", "bmt.cino@gmail.com",
                      "techlab.cino@gmail.com", "iamcino@live.com",
                      "3177672+iamcino@users.noreply.github.com"]:
            with self.subTest(email=email):
                with tempfile.TemporaryDirectory() as tmp:
                    git(tmp, "init", "-q")
                    base = commit_file(tmp, "base.txt", "base", "Cino",
                                       "duongtheson@proton.me", "base")
                    commit_file(tmp, "f.txt", "x", "Cino", email,
                                "owner email leg")
                    code, out = run_guard(f"{base}..HEAD", tmp, strict=True)
                    self.assertEqual(code, 0, out)

    def test_another_accounts_private_address_exits_1(self):
        # Only the owner's own account id is accepted.
        for email in ["1+iamcino@users.noreply.github.com",
                      "iamcino@users.noreply.github.com"]:
            with self.subTest(email=email):
                with tempfile.TemporaryDirectory() as td:
                    git(td, "init", "-q")
                    base = commit_file(td, "a.txt", "a\n", "Cino",
                                       "duongtheson@proton.me", "base")
                    commit_file(td, "b.txt", "b\n", "iamcino", email, "x")
                    rc, out = run_guard(f"{base}..HEAD", td)
                    self.assertEqual(rc, 1, out)


if __name__ == "__main__":
    unittest.main()
