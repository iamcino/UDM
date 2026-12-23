#!/usr/bin/env python3
"""Automated tests (including mandatory negative cases) for tools/pre-push.py
and tools/install-pre-push-hook.py.
"""

from __future__ import annotations

import contextlib
import importlib.util
import io
import json
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
import unittest.mock
from pathlib import Path

TOOLS_DIR = Path(__file__).resolve().parent
REPO_ROOT = TOOLS_DIR.parent


def _load_module(name: str, path: Path):
    spec = importlib.util.spec_from_file_location(name, str(path))
    assert spec and spec.loader
    mod = importlib.util.module_from_spec(spec)
    sys.modules[name] = mod
    spec.loader.exec_module(mod)
    return mod


pre_push = _load_module("udm_pre_push", TOOLS_DIR / "pre-push.py")
installer = _load_module("udm_install_hook", TOOLS_DIR / "install-pre-push-hook.py")


def _git(cwd: Path, *args: str) -> str:
    res = subprocess.run(
        ["git", "-C", str(cwd), *args],
        capture_output=True,
        text=True,
        check=True,
    )
    return res.stdout.strip()


def _init_temp_repo(base: Path) -> Path:
    repo = base / "repo"
    repo.mkdir(parents=True, exist_ok=True)
    _git(repo, "init")
    _git(repo, "branch", "-M", "main")
    _git(repo, "config", "user.name", "Cino")
    _git(repo, "config", "user.email", "duongtheson@proton.me")
    (repo / "tools").mkdir(exist_ok=True)
    # Minimal guard stubs so the guard legs can execute in the temp repo.
    for guard in ("junk-guard.py", "docs-check.py", "leak-guard.py", "workflow-guard.py", "test-workflow-guard.py", "test-changelog-tool.py"):
        (repo / "tools" / guard).write_text(
            "import sys; sys.exit(0)\n", encoding="utf-8"
        )
    # The rustfmt-diff leg re-enters this script as tools/pre-push.py.
    (repo / "tools" / "pre-push.py").write_bytes(
        (TOOLS_DIR / "pre-push.py").read_bytes()
    )
    toolchain_src = REPO_ROOT / "rust-toolchain.toml"
    if toolchain_src.is_file():
        (repo / "rust-toolchain.toml").write_text(
            toolchain_src.read_text(encoding="utf-8"), encoding="utf-8"
        )
    (repo / "README.md").write_text("# temp\n", encoding="utf-8")
    _git(repo, "add", ".")
    _git(repo, "commit", "-m", "init")
    return repo


class PrePushTests(unittest.TestCase):
    def test_docs_only_diff_skips_heavy_legs(self) -> None:
        legs = pre_push.plan_legs(
            REPO_ROOT, ["docs/BUILD.md", "README.md", "docs/guide.md"], jobs=2
        )
        self.assertEqual([l.name for l in legs], ["junk-guard", "docs-check", "leak-guard", "workflow-guard", "workflow-guard-tests", "changelog-current-section"])

        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            repo = _init_temp_repo(tmp_path)
            base_sha = _git(repo, "rev-parse", "HEAD")
            (repo / "docs").mkdir(exist_ok=True)
            (repo / "docs" / "notes.md").write_text("hello\n", encoding="utf-8")
            _git(repo, "add", "docs/notes.md")
            _git(repo, "commit", "-m", "docs update")
            head_sha = _git(repo, "rev-parse", "HEAD")

            metrics_file = tmp_path / "metrics.ndjson"
            ledger_db = tmp_path / "ledger.db"
            res = subprocess.run(
                [
                    sys.executable,
                    str(TOOLS_DIR / "pre-push.py"),
                    "--range",
                    f"{base_sha}..{head_sha}",
                    "--metrics-file",
                    str(metrics_file),
                    "--ledger-db",
                    str(ledger_db),
                    "--jobs",
                    "2",
                ],
                cwd=str(repo),
                capture_output=True,
                text=True,
            )
            self.assertEqual(res.returncode, 0, res.stdout + res.stderr)
            self.assertIn("workflow-guard", res.stdout)
            rows = [
                json.loads(line)
                for line in metrics_file.read_text(encoding="utf-8").splitlines()
                if line.strip()
            ]
            self.assertEqual(len(rows), 1)
            self.assertEqual(rows[0]["result"], "pass")
            self.assertEqual([l["name"] for l in rows[0]["legs"]], ["junk-guard", "docs-check", "leak-guard", "workflow-guard", "workflow-guard-tests", "changelog-current-section"])

    def test_rebased_force_push_maps_only_branch_changes(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            repo = _init_temp_repo(Path(tmp))

            _git(repo, "checkout", "-b", "feature")
            (repo / "feature.txt").write_text("feature\n", encoding="utf-8")
            _git(repo, "add", "feature.txt")
            _git(repo, "commit", "-m", "feature change")
            feature_before = _git(repo, "rev-parse", "HEAD")

            _git(repo, "checkout", "main")
            main_only = repo / "crates" / "core" / "src" / "main_only.rs"
            main_only.parent.mkdir(parents=True, exist_ok=True)
            main_only.write_text("pub fn main_only() {}\n", encoding="utf-8")
            _git(repo, "add", "crates/core/src/main_only.rs")
            _git(repo, "commit", "-m", "main change")

            _git(repo, "checkout", "feature")
            _git(repo, "rebase", "main")
            feature_after = _git(repo, "rev-parse", "HEAD")

            changed, head = pre_push.resolve_changed_paths_from_hook(
                repo,
                [
                    (
                        "refs/heads/feature",
                        feature_after,
                        "refs/heads/feature",
                        feature_before,
                    )
                ],
            )
            self.assertEqual(head, feature_after)
            self.assertEqual(changed, ["feature.txt"])

    def test_fast_forward_push_still_uses_remote_range(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            repo = _init_temp_repo(Path(tmp))
            (repo / "remote-tip.txt").write_text("remote tip\n", encoding="utf-8")
            _git(repo, "add", "remote-tip.txt")
            _git(repo, "commit", "-m", "remote tip")
            remote_tip = _git(repo, "rev-parse", "HEAD")

            (repo / "new-tip.txt").write_text("new tip\n", encoding="utf-8")
            _git(repo, "add", "new-tip.txt")
            _git(repo, "commit", "-m", "new tip")
            new_tip = _git(repo, "rev-parse", "HEAD")

            changed, head = pre_push.resolve_changed_paths_from_hook(
                repo,
                [
                    (
                        "refs/heads/main",
                        new_tip,
                        "refs/heads/main",
                        remote_tip,
                    )
                ],
            )
            self.assertEqual(head, new_tip)
            self.assertEqual(changed, ["new-tip.txt"])

    @unittest.skipUnless(shutil.which("rustfmt"), "rustfmt is required")
    def test_rustfmt_check_ignores_unchanged_child_module(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "lib.rs").write_text("mod child;\n", encoding="utf-8")
            (root / "child.rs").write_text("fn   badly_formatted( ) { }\n", encoding="utf-8")
            res = subprocess.run(
                [sys.executable, str(TOOLS_DIR / "pre-push.py"), "--rustfmt-check", "lib.rs"],
                cwd=root,
                capture_output=True,
                text=True,
            )
            self.assertEqual(res.returncode, 0, res.stdout + res.stderr)

    @unittest.skipUnless(shutil.which("rustfmt"), "rustfmt is required")
    def test_rustfmt_check_fails_on_badly_formatted_file(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "bad.rs").write_text("pub  mod   badly_formatted;\n", encoding="utf-8")
            res = subprocess.run(
                [sys.executable, str(TOOLS_DIR / "pre-push.py"), "--rustfmt-check", "bad.rs"],
                cwd=root,
                capture_output=True,
                text=True,
            )
            self.assertEqual(res.returncode, 1, res.stdout + res.stderr)
            self.assertIn("bad.rs", res.stdout + res.stderr)

    @unittest.skipUnless(
        shutil.which("cargo")
        and subprocess.run(["cargo", "clippy", "--version"], capture_output=True).returncode == 0,
        "cargo + clippy are required",
    )
    def test_compile_error_in_touched_crate_blocks_push(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            repo = _init_temp_repo(tmp_path)
            (repo / "Cargo.toml").write_text(
                '[workspace]\nresolver = "2"\nmembers = ["crates/cli"]\n',
                encoding="utf-8",
            )
            cli_src = repo / "crates" / "cli" / "src"
            cli_src.mkdir(parents=True)
            (repo / "crates" / "cli" / "Cargo.toml").write_text(
                '[package]\nname = "udm-cli"\nversion = "0.1.0"\nedition = "2021"\n',
                encoding="utf-8",
            )
            (cli_src / "main.rs").write_text(
                "fn main() {\n    println!(\"ok\");\n}\n", encoding="utf-8"
            )
            subprocess.run(
                ["cargo", "generate-lockfile", "--offline"],
                cwd=str(repo),
                check=True,
                capture_output=True,
            )
            _git(repo, "add", ".")
            _git(repo, "commit", "-m", "add valid crate")
            base_sha = _git(repo, "rev-parse", "HEAD")

            # Introduce an intentional compile error in crates/cli.
            (cli_src / "main.rs").write_text(
                "fn main() {\n    let x: i32 = \"not_an_int\";\n}\n",
                encoding="utf-8",
            )
            _git(repo, "add", "crates/cli/src/main.rs")
            _git(repo, "commit", "-m", "broken compile")
            head_sha = _git(repo, "rev-parse", "HEAD")

            metrics_file = tmp_path / "metrics.ndjson"
            ledger_db = tmp_path / "ledger.db"
            res = subprocess.run(
                [
                    sys.executable,
                    str(TOOLS_DIR / "pre-push.py"),
                    "--range",
                    f"{base_sha}..{head_sha}",
                    "--metrics-file",
                    str(metrics_file),
                    "--ledger-db",
                    str(ledger_db),
                    "--jobs",
                    "2",
                ],
                cwd=str(repo),
                capture_output=True,
                text=True,
            )
            self.assertNotEqual(res.returncode, 0, "compile error must block push")
            self.assertIn("PRE-PUSH BLOCKED", res.stderr)
            self.assertIn("[compile]", res.stderr)
            self.assertIn("reproduce:", res.stderr)

            summary = pre_push.summarize_metrics(metrics_file, ledger_db=ledger_db)
            self.assertEqual(summary["total_runs"], 1)
            self.assertEqual(summary["blocked"], 1)
            self.assertEqual(summary["common_failure_classes"], [("compile", 1)])

    def test_timeout_kills_hanging_leg(self) -> None:
        leg = pre_push.LegSpec(
            name="hanging-leg",
            cmd=[sys.executable, "-c", "import time; time.sleep(30)"],
            category="test",
        )
        t0 = time.monotonic()
        res = pre_push.run_leg(REPO_ROOT, leg, timeout_s=0.6)
        elapsed = time.monotonic() - t0
        self.assertEqual(res.status, "timeout")
        self.assertNotEqual(res.returncode, 0)
        self.assertEqual(res.fail_class, "flake-load")
        self.assertLess(elapsed, 5.0)
        self.assertIn("exceeded timeout", res.evidence)

    def test_hook_install_idempotent_and_worktree_safe(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            repo = _init_temp_repo(tmp_path)
            hook_parent = installer.resolve_hook_path(repo).parent
            if hook_parent.exists() and not hook_parent.is_dir():
                self.skipTest("core.hooksPath points at a file in this environment")

            status1, hook1 = installer.install_hook(repo)
            self.assertEqual(status1, "installed")
            content1 = hook1.read_text(encoding="utf-8")
            self.assertIn(installer.MANAGED_MARKER, content1)

            status2, hook2 = installer.install_hook(repo)
            self.assertEqual(status2, "unchanged")
            self.assertEqual(hook1, hook2)
            self.assertEqual(hook2.read_text(encoding="utf-8"), content1)

            # Unmanaged hook must not be overwritten without --force.
            hook1.write_text("#!/bin/sh\necho custom\n", encoding="utf-8")
            with self.assertRaises(RuntimeError):
                installer.install_hook(repo, force=False)
            status3, _ = installer.install_hook(repo, force=True)
            self.assertEqual(status3, "installed")

            # Worktree hook resolution
            wt = tmp_path / "wt"
            _git(repo, "worktree", "add", "-b", "cino/test-wt", str(wt))
            wt_status1, wt_hook = installer.install_hook(wt)
            self.assertIn(wt_status1, ("installed", "unchanged"))
            self.assertTrue(wt_hook.exists())
            wt_status2, _ = installer.install_hook(wt)
            self.assertEqual(wt_status2, "unchanged")

    def test_classify_failure_all_classes(self) -> None:
        self.assertEqual(
            pre_push.classify_failure(
                pre_push.LegSpec("x", ["echo"], "compile"),
                "error[E0308]: mismatched types",
                timed_out=False,
                missing_tool=False,
            ),
            "compile",
        )
        self.assertEqual(
            pre_push.classify_failure(
                pre_push.LegSpec("x", ["echo"], "test"),
                "test result: FAILED. 0 passed; 1 failed",
                timed_out=False,
                missing_tool=False,
            ),
            "test",
        )
        self.assertEqual(
            pre_push.classify_failure(
                pre_push.LegSpec("x", ["echo"], "fmt-clippy"),
                "Diff in crates/cli/src/main.rs at line 3",
                timed_out=False,
                missing_tool=False,
            ),
            "fmt-clippy",
        )
        self.assertEqual(
            pre_push.classify_failure(
                pre_push.LegSpec("x", ["echo"], "changelog-version"),
                "mismatch in version.json",
                timed_out=False,
                missing_tool=False,
            ),
            "changelog-version",
        )
        self.assertEqual(
            pre_push.classify_failure(
                pre_push.LegSpec("x", ["echo"], "test"),
                "",
                timed_out=True,
                missing_tool=False,
            ),
            "flake-load",
        )
        self.assertEqual(
            pre_push.classify_failure(
                pre_push.LegSpec("x", ["echo"], "env"),
                "",
                timed_out=False,
                missing_tool=True,
            ),
            "env",
        )

    @unittest.skipUnless(pre_push.DEFAULT_ORCH_SRC.is_dir(), "orch ledger source not present")
    def test_ledger_metrics_and_summary(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            metrics_file = tmp_path / "metrics.ndjson"
            ledger_db = tmp_path / "ledger.db"

            pre_push.record_metrics(
                metrics_file=metrics_file,
                ledger_db=ledger_db,
                sha="1111111111111111111111111111111111111111",
                branch="cino/test",
                remote="origin",
                legs=[pre_push.LegResult("junk-guard", "env", "pass", 0.1, 0, ["py"])],
                duration_s=0.1,
                result="pass",
                fail_class=None,
            )
            pre_push.record_metrics(
                metrics_file=metrics_file,
                ledger_db=ledger_db,
                sha="2222222222222222222222222222222222222222",
                branch="cino/test",
                remote="origin",
                legs=[pre_push.LegResult("test-udm-cli", "test", "fail", 1.2, 1, ["cargo"], "test", "boom")],
                duration_s=1.2,
                result="fail",
                fail_class="test",
            )
            pre_push.record_metrics(
                metrics_file=metrics_file,
                ledger_db=ledger_db,
                sha="3333333333333333333333333333333333333333",
                branch="cino/test",
                remote="origin",
                legs=[pre_push.LegResult("test-udm-cli", "test", "fail", 1.5, 1, ["cargo"], "test", "boom2")],
                duration_s=1.5,
                result="fail",
                fail_class="test",
            )

            # Verify orch ledger recorded 3 done claims for udm-prepush.
            store = pre_push._load_orch_ledger_store(ledger_db)
            self.assertIsNotNone(store)
            try:
                claims = store.myclaims(holder="udm-prepush")
                self.assertEqual(len(claims), 3)
                self.assertTrue(all(c["state"] == "done" for c in claims))
            finally:
                store.close()

            # Summarize from metrics file, and also verify ledger-only fallback.
            summary = pre_push.summarize_metrics(metrics_file, ledger_db=ledger_db)
            self.assertEqual(summary["total_runs"], 3)
            self.assertEqual(summary["passed"], 1)
            self.assertEqual(summary["blocked"], 2)
            self.assertEqual(summary["common_failure_classes"], [("test", 2)])

            summary_from_ledger = pre_push.summarize_metrics(
                tmp_path / "missing.ndjson", ledger_db=ledger_db
            )
            self.assertEqual(summary_from_ledger["total_runs"], 3)
            self.assertEqual(summary_from_ledger["blocked"], 2)

    def test_usagi_integration_tests_compile_locally_and_run_in_ci(self) -> None:
        legs = pre_push.plan_legs(REPO_ROOT, ["crates/core/src/lib.rs"], jobs=2)
        names = [l.name for l in legs]
        self.assertIn("build-usagi-tests", names)
        self.assertIn("test-usagi", names)
        self.assertLess(names.index("build-usagi-tests"), names.index("test-usagi"))
        build_leg = next(l for l in legs if l.name == "build-usagi-tests")
        self.assertIn("--tests", build_leg.cmd)
        self.assertIn("--no-run", build_leg.cmd)
        self.assertEqual(build_leg.category, "compile")
        test_leg = next(l for l in legs if l.name == "test-usagi")
        self.assertIn("--lib", test_leg.cmd)
        for leg in legs:
            if leg.cmd[:4] == ["cargo", "test", "-p", "usagi"]:
                self.assertTrue(
                    "--lib" in leg.cmd or "--no-run" in leg.cmd,
                    f"usagi test leg {leg.name} runs integration tests: {leg.cmd}",
                )

    def test_leg_over_budget_blocks_push_end_to_end(self) -> None:
        patched_legs = [
            pre_push.LegSpec("fast-leg", [sys.executable, "-c", "pass"], "env"),
            pre_push.LegSpec(
                "slow-leg",
                [sys.executable, "-c", "import time; time.sleep(30)"],
                "test",
                timeout_s=1.0,
            ),
            pre_push.LegSpec("never-reached", [sys.executable, "-c", "pass"], "env"),
        ]

        def run_case(extra_args: list[str], legs: list) -> tuple[int, str, dict, float]:
            with tempfile.TemporaryDirectory() as tmp:
                tmp_path = Path(tmp)
                files_file = tmp_path / "files.txt"
                files_file.write_text("crates/core/src/lib.rs\n", encoding="utf-8")
                metrics_file = tmp_path / "metrics.ndjson"
                t0 = time.monotonic()
                out_buf = io.StringIO()
                err_buf = io.StringIO()
                with unittest.mock.patch.object(
                    pre_push, "plan_legs", return_value=legs
                ), contextlib.redirect_stdout(out_buf), contextlib.redirect_stderr(err_buf):
                    rc = pre_push.main(
                        [
                            "--allow-dirty",
                        "--files-file",
                            str(files_file),
                            "--no-ledger",
                            "--metrics-file",
                            str(metrics_file),
                            "--jobs",
                            "1",
                            *extra_args,
                        ]
                    )
                wall = time.monotonic() - t0
                rows = [
                    json.loads(line)
                    for line in metrics_file.read_text(encoding="utf-8").splitlines()
                    if line.strip()
                ]
                return rc, err_buf.getvalue(), rows[0], wall

        rc, stderr, row, wall = run_case([], patched_legs)
        self.assertEqual(rc, 1)
        self.assertIn("PRE-PUSH BLOCKED", stderr)
        self.assertEqual(row["result"], "fail")
        self.assertEqual(row["class"], "flake-load")
        self.assertEqual([l["name"] for l in row["legs"]], ["fast-leg", "slow-leg", "never-reached"])  # collect-all
        self.assertEqual(row["legs"][1]["status"], "timeout")
        self.assertLess(wall, 15.0)

        legs_no_timeout = [
            pre_push.LegSpec("fast-leg", [sys.executable, "-c", "pass"], "env"),
            pre_push.LegSpec(
                "slow-leg",
                [sys.executable, "-c", "import time; time.sleep(30)"],
                "test",
            ),
            pre_push.LegSpec("never-reached", [sys.executable, "-c", "pass"], "env"),
        ]
        rc, stderr, row, wall = run_case(["--leg-timeout", "1"], legs_no_timeout)
        self.assertEqual(rc, 1)
        self.assertIn("PRE-PUSH BLOCKED", stderr)
        self.assertEqual(row["result"], "fail")
        self.assertEqual(row["class"], "flake-load")
        self.assertEqual([l["name"] for l in row["legs"]], ["fast-leg", "slow-leg", "never-reached"])  # collect-all
        self.assertEqual(row["legs"][1]["status"], "timeout")
        self.assertLess(wall, 15.0)

    def test_failing_test_leg_blocks_push_end_to_end(self) -> None:
        patched_legs = [
            pre_push.LegSpec(
                "failing-test",
                [
                    sys.executable,
                    "-c",
                    "import sys; print('test result: FAILED. 0 passed; 1 failed'); sys.exit(101)",
                ],
                "test",
            ),
            pre_push.LegSpec("never-reached", [sys.executable, "-c", "pass"], "env"),
        ]
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            files_file = tmp_path / "files.txt"
            files_file.write_text("crates/core/src/lib.rs\n", encoding="utf-8")
            metrics_file = tmp_path / "metrics.ndjson"
            out_buf = io.StringIO()
            err_buf = io.StringIO()
            with unittest.mock.patch.object(
                pre_push, "plan_legs", return_value=patched_legs
            ), contextlib.redirect_stdout(out_buf), contextlib.redirect_stderr(err_buf):
                rc = pre_push.main(
                    [
                        "--allow-dirty",
                        "--files-file",
                        str(files_file),
                        "--no-ledger",
                        "--metrics-file",
                        str(metrics_file),
                        "--jobs",
                        "1",
                    ]
                )
            self.assertEqual(rc, 1)
            self.assertIn("PRE-PUSH BLOCKED", err_buf.getvalue())
            self.assertIn("[test] failing-test", err_buf.getvalue())
            rows = [
                json.loads(line)
                for line in metrics_file.read_text(encoding="utf-8").splitlines()
                if line.strip()
            ]
            self.assertEqual(len(rows), 1)
            self.assertEqual([l["name"] for l in rows[0]["legs"]], ["failing-test", "never-reached"])
            self.assertEqual(rows[0]["legs"][0]["status"], "fail")
            self.assertEqual(rows[0]["legs"][0]["class"], "test")


if __name__ == "__main__":
    unittest.main(verbosity=2)
