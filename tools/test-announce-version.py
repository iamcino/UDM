#!/usr/bin/env python3
"""Tests of announce-version.py on a repository of their own. No network."""

import importlib.util
import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

TOOL = Path(__file__).resolve().parent / "announce-version.py"
spec = importlib.util.spec_from_file_location("announce_version", TOOL)
tool = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tool)

TEXT = (TOOL.parent.parent / "version.json").read_bytes().decode("utf-8")


class Announce(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.addCleanup(os.chdir, os.getcwd())
        base = Path(folder.name)
        self.server, self.clone, self.other = base / "server", base / "clone", base / "other"
        self.env = tool.environment("")
        self.git(base, "init", "--quiet", "--bare", "-b", "main", str(self.server))
        for clone in (self.clone, self.other):
            self.git(base, "clone", "--quiet", str(self.server), str(clone))
        self.write(TEXT, "start")
        os.chdir(self.clone)

    def git(self, where, *args):
        run = subprocess.run(["git", *args], cwd=where, env=self.env, check=True, capture_output=True)
        return run.stdout.decode()

    def write(self, text, message):
        """A push by someone else."""
        (self.other / "version.json").write_bytes(text.encode())
        (self.other / "note").write_text(message)
        self.git(self.other, "add", ".")
        self.git(self.other, "commit", "--quiet", "-m", message)
        self.git(self.other, "push", "--quiet", "origin", "HEAD:main")

    def test_main_gets_the_version_from_the_owner(self):
        tool.announce("99.0.0", "")
        shown = json.loads(self.git(self.server, "show", "main:version.json"))["latestWinVersion"]
        before = json.loads(TEXT)["latestWinVersion"]
        self.assertEqual(shown["versionName"], "99.0.0")
        self.assertEqual(shown["versionCode"], before["versionCode"] + 1)
        who = self.git(self.server, "log", "-1", "--format=%an <%ae> %cn <%ce>", "main").strip()
        cino = "Cino <duongtheson@proton.me>"
        self.assertEqual(who, f"{cino} {cino}")
        self.assertEqual(self.git(self.server, "show", "--format=", "--name-only", "main").split(), ["version.json"])

    def test_a_second_run_and_an_older_version_change_nothing(self):
        tool.announce("99.0.0", "")
        tip = self.git(self.server, "rev-parse", "main")
        tool.announce("99.0.0", "")
        tool.announce("98.0.0", "")
        self.assertEqual(self.git(self.server, "rev-parse", "main"), tip)

    def test_a_push_in_between_is_kept(self):
        real, pushed = tool.git, []

        def git(*args, env=None):
            if args[0] == "push" and not pushed:
                pushed.append(True)
                self.write(TEXT, "in between")
            return real(*args, env=env)

        tool.git = git
        self.addCleanup(setattr, tool, "git", real)
        tool.announce("99.0.0", "")
        self.assertIn("99.0.0", self.git(self.server, "show", "main:version.json"))
        self.assertEqual(self.git(self.server, "show", "main:note"), "in between")

    def test_the_token_stays_out_of_the_commands(self):
        env = tool.environment("secret-word")
        self.assertNotIn("MAIN_TOKEN", env)
        self.assertFalse([key for key, value in env.items() if "secret-word" in value])

    def test_an_unknown_file_is_refused(self):
        with self.assertRaises(ValueError):
            tool.bumped("{}", "1.0.0")


if __name__ == "__main__":
    unittest.main()
