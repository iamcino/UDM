#!/usr/bin/env python3
"""Diff-mapped pre-push automation for UDM.

Maps the pushed git diff to reduced, relevant verification legs so defects are
caught locally before hitting GitHub/GitLab CI while keeping total runtime
under 5 minutes:

- docs-only diffs: skip Rust/cargo legs (runs junk/leak guards only).
- crate diffs (core/cli/host/gui): fmt check on changed .rs files, clippy and
  cargo test -p <crate> --locked --no-default-features -j <N>, plus workspace
  cargo check when library crates change, and Slint compile check when GUI or
  manifest files change. For usagi, the hook runs its lib unit tests and
  compiles (--no-run) all its test targets; usagi integration-test execution
  is left to CI, which runs cargo test --workspace per push.
- changelog/version diffs: changelog-tool + update-pin verification.
- tools/extension diffs: relevant Python self-tests.

Every run records structured metrics (sha, legs, duration, result, fail_class)
to a local NDJSON file and, when available, to `orch ledger`.

Exit codes:
  0  all planned legs passed
  1  one or more legs failed or timed out (blocks push)
  2  usage / environment setup error
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import os
import re
import socket
import subprocess
import sys
import tempfile
import time
from collections import Counter
from dataclasses import dataclass, field
from pathlib import Path, PurePosixPath
from typing import Any

ZERO_SHA = "0" * 40
DEFAULT_LEG_TIMEOUT_S = 120.0
DEFAULT_TOTAL_TIMEOUT_S = 270.0  # strictly < 5 minutes (300s)
DEFAULT_LEDGER_DB = Path("C:/ProgramData/orch/ledger.db")
DEFAULT_ORCH_SRC = Path("C:/projects/orch/src")

# Matches the heavy timing-sensitive usagi tests skipped in per-push CI
# (.github/workflows/ci.yml); full battery runs in battery-nightly.yml.
USAGI_PER_PUSH_SKIP = [
    "unlimited_file_override_obeys_app_cap",
    "windowed_workloads_survive_full_attempt_exposure",
    "live_cap_edits_integrate_piecewise_rate",
    "queue_membership_and_pause_wake_budget_sleepers",
    "cancel_while_asleep_and_after_grant",
    "stalled_origin_fails_while_throttled_tasks_complete",
    "resume_and_retry_keep_hashes_under_cap",
    "zero_ready_workers_do_not_spin",
    "tiny_real_limit_progresses",
    "composed_caps_charge_each_scope_once",
    "real_segmented_measurement_battery",
]

CRATE_MAP: dict[str, str] = {
    "crates/core": "usagi",
    "crates/cli": "udm-cli",
    "crates/host": "udm-host",
    "crates/gui": "udm-gui",
}

LIBRARY_CRATES = {"usagi", "udm-host"}

FAIL_CLASSES = (
    "compile",
    "test",
    "fmt-clippy",
    "changelog-version",
    "flake-load",
    "env",
)


@dataclass
class LegSpec:
    name: str
    cmd: list[str]
    category: str  # compile | test | fmt-clippy | changelog-version | guard
    timeout_s: float | None = None
    env_extra: dict[str, str] = field(default_factory=dict)


@dataclass
class LegResult:
    name: str
    category: str
    status: str  # pass | fail | timeout
    duration_s: float
    returncode: int
    cmd: list[str]
    fail_class: str | None = None
    evidence: str = ""


def repo_root(cwd: Path | None = None) -> Path:
    base = cwd or Path.cwd()
    res = subprocess.run(
        ["git", "-C", str(base), "rev-parse", "--show-toplevel"],
        capture_output=True,
        text=True,
    )
    if res.returncode == 0 and res.stdout.strip():
        return Path(res.stdout.strip())
    return Path(__file__).resolve().parent.parent


def git_common_dir(root: Path) -> Path:
    res = subprocess.run(
        ["git", "-C", str(root), "rev-parse", "--git-common-dir"],
        capture_output=True,
        text=True,
    )
    if res.returncode == 0 and res.stdout.strip():
        p = Path(res.stdout.strip())
        return p if p.is_absolute() else (root / p)
    return root / ".git"


def current_head_sha(root: Path) -> str:
    res = subprocess.run(
        ["git", "-C", str(root), "rev-parse", "HEAD"],
        capture_output=True,
        text=True,
    )
    return res.stdout.strip() if res.returncode == 0 else "unknown"


def current_branch(root: Path) -> str:
    res = subprocess.run(
        ["git", "-C", str(root), "rev-parse", "--abbrev-ref", "HEAD"],
        capture_output=True,
        text=True,
    )
    return res.stdout.strip() if res.returncode == 0 else "unknown"


def is_docs_path(path: str) -> bool:
    """Match tools/ci-path-filter.py docs classification."""
    parts = PurePosixPath(path).parts
    if not parts:
        return False
    name = parts[-1]
    return (
        parts[0] == "docs"
        or name.endswith(".md")
        or (len(parts) == 1 and name.startswith("README"))
    )


def is_gui_path(path: str) -> bool:
    """Match tools/ci-path-filter.py GUI / Slint classification."""
    return (
        path.startswith("crates/gui/")
        or path.endswith(".slint")
        or path in ("Cargo.toml", "Cargo.lock")
    )


def _git_commit_exists(root: Path, sha: str) -> bool:
    if not sha or sha == ZERO_SHA:
        return False
    res = subprocess.run(
        ["git", "-C", str(root), "cat-file", "-e", f"{sha}^{{commit}}"],
        capture_output=True,
    )
    return res.returncode == 0


def _git_is_ancestor(root: Path, ancestor_sha: str, descendant_sha: str) -> bool:
    res = subprocess.run(
        [
            "git",
            "-C",
            str(root),
            "merge-base",
            "--is-ancestor",
            ancestor_sha,
            descendant_sha,
        ],
        capture_output=True,
    )
    return res.returncode == 0


def _resolve_base_for_new_ref(root: Path, local_sha: str) -> str | None:
    for candidate in ("origin/main", "main", "gitlab/main"):
        res = subprocess.run(
            ["git", "-C", str(root), "merge-base", local_sha, candidate],
            capture_output=True,
            text=True,
        )
        if res.returncode == 0 and res.stdout.strip():
            mb = res.stdout.strip()
            if mb != local_sha:
                return mb
    # Fallback to parent commit if available
    res = subprocess.run(
        ["git", "-C", str(root), "rev-parse", f"{local_sha}^"],
        capture_output=True,
        text=True,
    )
    if res.returncode == 0 and res.stdout.strip():
        return res.stdout.strip()
    return None


def changed_files_for_range(root: Path, diff_range: str) -> list[str]:
    res = subprocess.run(
        ["git", "-C", str(root), "diff", "--name-only", "-z", diff_range],
        capture_output=True,
    )
    if res.returncode != 0:
        raise RuntimeError(
            f"git diff --name-only -z {diff_range} failed: "
            f"{res.stderr.decode('utf-8', errors='replace').strip()}"
        )
    return [p for p in res.stdout.decode("utf-8", errors="replace").split("\0") if p]


def changed_files_for_root_commit(root: Path, local_sha: str) -> list[str]:
    res = subprocess.run(
        [
            "git",
            "-C",
            str(root),
            "diff-tree",
            "--no-commit-id",
            "--name-only",
            "-r",
            "-z",
            "--root",
            local_sha,
        ],
        capture_output=True,
    )
    if res.returncode != 0:
        return []
    return [p for p in res.stdout.decode("utf-8", errors="replace").split("\0") if p]


def parse_stdin_updates(stdin_text: str) -> list[tuple[str, str, str, str]]:
    updates: list[tuple[str, str, str, str]] = []
    for raw in stdin_text.splitlines():
        line = raw.strip()
        if not line:
            continue
        parts = line.split()
        if len(parts) >= 4:
            updates.append((parts[0], parts[1], parts[2], parts[3]))
    return updates


def resolve_changed_paths_from_hook(
    root: Path, updates: list[tuple[str, str, str, str]]
) -> tuple[list[str], str]:
    """Return (unique sorted changed paths, representative head sha)."""
    paths: set[str] = set()
    head_sha = current_head_sha(root)
    for _local_ref, local_sha, _remote_ref, remote_sha in updates:
        if local_sha == ZERO_SHA:
            # Ref deletion; nothing to compile/test.
            continue
        head_sha = local_sha
        if _git_commit_exists(root, remote_sha) and _git_is_ancestor(
            root, remote_sha, local_sha
        ):
            paths.update(changed_files_for_range(root, f"{remote_sha}..{local_sha}"))
        else:
            base = _resolve_base_for_new_ref(root, local_sha)
            if base:
                paths.update(changed_files_for_range(root, f"{base}..{local_sha}"))
            else:
                paths.update(changed_files_for_root_commit(root, local_sha))
    return sorted(paths), head_sha


def default_jobs() -> int:
    cpu = os.cpu_count() or 2
    return max(1, min(4, cpu))


def plan_legs(
    root: Path,
    changed_paths: list[str],
    jobs: int,
    python_exe: str | None = None,
) -> list[LegSpec]:
    """Map changed paths to the reduced pre-push verification legs."""
    py = python_exe or sys.executable
    legs: list[LegSpec] = [
        LegSpec(
            name="junk-guard",
            cmd=[py, "tools/junk-guard.py"],
            category="env",
        ),
        LegSpec(
            name="docs-check",
            cmd=[py, "tools/docs-check.py"],
            category="env",
        ),
        LegSpec(
            name="leak-guard",
            cmd=[py, "tools/leak-guard.py"],
            category="env",
        ),
        LegSpec(name="workflow-guard", cmd=[py, "tools/workflow-guard.py"], category="env"),
        LegSpec(name="workflow-guard-tests", cmd=[py, "tools/test-workflow-guard.py"], category="test"),
        # Current-version changelog section must parse before any tag/build;
        # cheap, so it runs on every push, not only changelog diffs.
        LegSpec(name="changelog-current-section", cmd=[py, "tools/test-changelog-tool.py"], category="changelog-version"),
    ]

    if not changed_paths:
        return legs

    non_docs = [p for p in changed_paths if not is_docs_path(p)]
    if not non_docs:
        # Docs-only diff: skip all Rust/cargo/changelog legs.
        return legs

    # 1. Determine affected crates from changed paths.
    touched_crates: set[str] = set()
    workspace_manifest_touched = any(
        p in ("Cargo.toml", "Cargo.lock") for p in non_docs
    )
    if workspace_manifest_touched:
        touched_crates.update(CRATE_MAP.values())
    else:
        for path in non_docs:
            for prefix, crate_name in CRATE_MAP.items():
                if path.startswith(prefix + "/") or path == prefix:
                    touched_crates.add(crate_name)

    # 2. Formatting check scoped to changed .rs files that exist on disk.
    changed_rs = [
        p for p in non_docs if p.endswith(".rs") and (root / p).is_file()
    ]
    if changed_rs:
        legs.append(
            LegSpec(
                name="rustfmt-diff",
                cmd=[py, "tools/pre-push.py", "--rustfmt-check", *changed_rs],
                category="fmt-clippy",
            )
        )

    # 3. Clippy + Test per directly touched crate (explicit -j <jobs>, no bare --parallel).
    ordered_crates = [
        c for c in ("usagi", "udm-cli", "udm-host", "udm-gui") if c in touched_crates
    ]
    for crate in ordered_crates:
        legs.append(
            LegSpec(
                name=f"clippy-{crate}",
                cmd=[
                    "cargo",
                    "clippy",
                    "-p",
                    crate,
                    "--locked",
                    "--no-default-features",
                    "-j",
                    str(jobs),
                ],
                category="fmt-clippy",
            )
        )

    # 4. Dependent workspace compile check if a library crate changed.
    if any(c in LIBRARY_CRATES for c in touched_crates) and not workspace_manifest_touched:
        legs.append(
            LegSpec(
                name="check-workspace-dependents",
                cmd=[
                    "cargo",
                    "check",
                    "--workspace",
                    "--locked",
                    "--no-default-features",
                    "-j",
                    str(jobs),
                ],
                category="compile",
            )
        )

    # 5. Slint source compile check when GUI or manifest/lockfile changed.
    if any(is_gui_path(p) for p in non_docs):
        legs.append(
            LegSpec(
                name="check-slint-gui",
                cmd=["cargo", "check", "-p", "udm-gui", "--locked", "-j", str(jobs)],
                category="compile",
            )
        )

    # 6. Crate unit/integration tests (reduced per-push subset for usagi).
    for crate in ordered_crates:
        cmd = [
            "cargo",
            "test",
            "-p",
            crate,
            "--locked",
            "--no-default-features",
            "-j",
            str(jobs),
        ]
        if crate == "usagi":
            legs.append(
                LegSpec(
                    name="build-usagi-tests",
                    cmd=[
                        "cargo",
                        "test",
                        "-p",
                        "usagi",
                        "--locked",
                        "--no-default-features",
                        "-j",
                        str(jobs),
                        "--tests",
                        "--no-run",
                    ],
                    category="compile",
                )
            )
            cmd.append("--lib")
            cmd.append("--")
            for skip_name in USAGI_PER_PUSH_SKIP:
                cmd.extend(["--skip", skip_name])
        legs.append(
            LegSpec(
                name=f"test-{crate}",
                cmd=cmd,
                category="test",
            )
        )

    # 7. Changelog / version gate if touched.
    version_or_changelog_files = {
        "CHANGELOG.md",
        "CHANGELOG.vi.md",
        "version.json",
        "Cargo.toml",
        "extension/manifest.json",
        "tools/changelog-tool.py",
        "tools/check-update-pin.py",
    }
    if any(p in version_or_changelog_files for p in changed_paths):
        legs.append(
            LegSpec(
                name="changelog-version-gate",
                cmd=[py, "tools/check-update-pin.py"],
                category="changelog-version",
            )
        )
        if (root / "tools/test-changelog-tool.py").is_file():
            legs.append(
                LegSpec(
                    name="changelog-tool-tests",
                    cmd=[py, "tools/test-changelog-tool.py"],
                    category="changelog-version",
                )
            )

    # 8. Tools / extension self-tests when those directories are touched.
    if any(p.startswith("tools/") or p.startswith(".github/workflows/") for p in non_docs):
        if (root / "tools/ci-path-filter.py").is_file():
            legs.append(LegSpec(name="tools-ci-path-filter",
                cmd=[py, "tools/ci-path-filter.py", "--self-test"], category="test"))
        # Changed tool -> its own test; changed test -> itself. CI must not
        # be the first runner of a tool test.
        seen = {l.name for l in legs}
        for path in non_docs:
            stem = Path(path).stem
            for cand in (f"tools/test-{stem}.py", f"tools/test_{stem}.py", path if stem.startswith("test") else ""):
                if cand and (root / cand).is_file() and Path(cand).stem not in seen:
                    seen.add(Path(cand).stem)
                    legs.append(LegSpec(name=Path(cand).stem, cmd=[py, cand], category="test"))
    if any(p.startswith("extension/") for p in non_docs):
        legs.append(LegSpec(name="extension-node-tests",
            cmd=["node", "--test", "extension/tests/*.test.js"], category="test"))
        for ext_test in (
            "tools/test-extension-decoupling.py",
            "tools/test-package-extension.py",
        ):
            if (root / ext_test).is_file():
                legs.append(
                    LegSpec(
                        name=Path(ext_test).stem,
                        cmd=[py, ext_test],
                        category="test",
                    )
                )

    return legs


def classify_failure(leg: LegSpec, output: str, timed_out: bool, missing_tool: bool) -> str:
    """Classify a leg failure into one of the 6 spec classes."""
    if missing_tool:
        return "env"
    if timed_out:
        return "flake-load"

    low = output.lower()
    if any(
        pat in low
        for pat in (
            "rustup could not choose",
            "not recognized as an internal or external command",
            "no such file or directory",
            "permission denied",
            "blocking waiting for file lock",
        )
    ):
        if "blocking waiting for file lock" in low:
            return "flake-load"
        return "env"

    if leg.category == "changelog-version":
        return "changelog-version"

    if leg.category == "fmt-clippy":
        # If cargo clippy failed because of a hard compile error rather than a lint,
        # classify as compile so the user sees the real root cause.
        if re.search(r"error\[E\d+\]:|could not compile|aborting due to", output):
            return "compile"
        return "fmt-clippy"

    if re.search(r"error\[E\d+\]:|could not compile|aborting due to \d+ previous error|linker .+ failed", output):
        return "compile"

    if leg.category == "test" or "test result: failed" in low or "panicked at" in low:
        return "test"

    if leg.category == "compile":
        return "compile"

    return "env"


def _extract_evidence(output: str, max_lines: int = 12) -> str:
    lines = [ln.rstrip() for ln in output.splitlines() if ln.strip()]
    if not lines:
        return "(no output captured)"
    interesting = [
        ln
        for ln in lines
        if any(
            k in ln.lower()
            for k in ("error", "fail", "panic", "diff in", "timeout", "warning:")
        )
    ]
    picked = interesting[:max_lines] if interesting else lines[-max_lines:]
    return "\n".join(picked)


def _kill_process_tree(proc: subprocess.Popen[str]) -> None:
    if proc.poll() is not None:
        return
    if os.name == "nt":
        subprocess.run(
            ["taskkill", "/F", "/T", "/PID", str(proc.pid)],
            capture_output=True,
        )
    else:
        import signal

        try:
            os.killpg(os.getpgid(proc.pid), signal.SIGKILL)
        except OSError:
            proc.kill()
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        proc.kill()


def run_leg(root: Path, leg: LegSpec, timeout_s: float) -> LegResult:
    env = os.environ.copy()
    env.update(leg.env_extra)
    start = time.monotonic()

    popen_kwargs: dict[str, Any] = {
        "cwd": str(root),
        "stdout": subprocess.PIPE,
        "stderr": subprocess.STDOUT,
        "text": True,
        "encoding": "utf-8",
        "errors": "replace",
        "env": env,
    }
    if os.name == "nt":
        popen_kwargs["creationflags"] = subprocess.CREATE_NEW_PROCESS_GROUP
    else:
        popen_kwargs["start_new_session"] = True

    try:
        proc = subprocess.Popen(leg.cmd, **popen_kwargs)
    except FileNotFoundError as exc:
        elapsed = round(time.monotonic() - start, 3)
        return LegResult(
            name=leg.name,
            category=leg.category,
            status="fail",
            duration_s=elapsed,
            returncode=127,
            cmd=leg.cmd,
            fail_class="env",
            evidence=f"Executable not found: {exc}",
        )

    try:
        stdout, _ = proc.communicate(timeout=max(0.1, timeout_s))
        elapsed = round(time.monotonic() - start, 3)
        rc = proc.returncode or 0
        if rc == 0:
            return LegResult(
                name=leg.name,
                category=leg.category,
                status="pass",
                duration_s=elapsed,
                returncode=0,
                cmd=leg.cmd,
            )
        fclass = classify_failure(leg, stdout or "", timed_out=False, missing_tool=False)
        return LegResult(
            name=leg.name,
            category=leg.category,
            status="fail",
            duration_s=elapsed,
            returncode=rc,
            cmd=leg.cmd,
            fail_class=fclass,
            evidence=_extract_evidence(stdout or ""),
        )
    except subprocess.TimeoutExpired as exc:
        _kill_process_tree(proc)
        elapsed = round(time.monotonic() - start, 3)
        partial = exc.stdout if isinstance(exc.stdout, str) else ""
        return LegResult(
            name=leg.name,
            category=leg.category,
            status="timeout",
            duration_s=elapsed,
            returncode=124,
            cmd=leg.cmd,
            fail_class="flake-load",
            evidence=f"Leg '{leg.name}' exceeded timeout ({timeout_s:.1f}s) and was killed.\n{_extract_evidence(partial)}",
        )


def _load_orch_ledger_store(ledger_db: Path, orch_src: Path = DEFAULT_ORCH_SRC) -> Any | None:
    if not ledger_db or not orch_src.is_dir():
        return None
    src_str = str(orch_src)
    if src_str not in sys.path:
        sys.path.insert(0, src_str)
    try:
        from orch.ledger import LedgerStore  # type: ignore

        return LedgerStore(ledger_db)
    except Exception:
        return None


def record_metrics(
    *,
    metrics_file: Path,
    ledger_db: Path | None,
    sha: str,
    branch: str,
    remote: str,
    legs: list[LegResult],
    duration_s: float,
    result: str,
    fail_class: str | None,
    orch_src: Path = DEFAULT_ORCH_SRC,
) -> dict[str, Any]:
    record = {
        "timestamp": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "sha": sha,
        "branch": branch,
        "remote": remote,
        "legs": [
            {
                "name": l.name,
                "status": l.status,
                "duration_s": l.duration_s,
                "class": l.fail_class,
            }
            for l in legs
        ],
        "duration_s": round(duration_s, 3),
        "result": result,
        "class": fail_class,
    }
    metrics_file.parent.mkdir(parents=True, exist_ok=True)
    with metrics_file.open("a", encoding="utf-8") as fh:
        fh.write(json.dumps(record, ensure_ascii=False) + "\n")

    if ledger_db is not None:
        store = _load_orch_ledger_store(ledger_db, orch_src=orch_src)
        if store is not None:
            try:
                holder = "udm-prepush"
                machine = socket.gethostname() or "local"
                idem_key = f"prepush-{sha[:12]}-{time.time_ns()}"
                scope = f"udm-prepush/{idem_key}"
                lease = store.acquire_lease(scope, holder, machine)
                if lease.get("ok"):
                    req_hash = hashlib.sha256(
                        json.dumps(record, sort_keys=True).encode("utf-8")
                    ).hexdigest()
                    spec_ptr = str(Path(__file__).resolve())
                    spec_sha = hashlib.sha256(
                        Path(__file__).read_bytes()
                    ).hexdigest()
                    enq = store.enqueue(
                        idem_key=idem_key,
                        request_hash=req_hash,
                        spec_pointer=spec_ptr,
                        spec_sha256=spec_sha,
                        acceptance_ref="udm-prepush-ci",
                        agent_cli=holder,
                        lease_id=lease["lease_id"],
                        epoch=lease["epoch"],
                    )
                    if enq.get("ok") and not enq.get("duplicate"):
                        cid = enq["claim_id"]
                        store.claim(cid, holder, lease["lease_id"], lease["epoch"])
                        store.done(cid, json.dumps(record, ensure_ascii=False))
            finally:
                store.close()

    return record


def summarize_metrics(
    metrics_file: Path,
    ledger_db: Path | None = None,
    orch_src: Path = DEFAULT_ORCH_SRC,
) -> dict[str, Any]:
    rows: list[dict[str, Any]] = []
    if metrics_file.is_file():
        for line in metrics_file.read_text(encoding="utf-8", errors="replace").splitlines():
            line = line.strip()
            if not line:
                continue
            try:
                rows.append(json.loads(line))
            except json.JSONDecodeError:
                continue

    # Also read orch ledger entries if present and metrics_file was empty.
    if not rows and ledger_db is not None and ledger_db.is_file():
        store = _load_orch_ledger_store(ledger_db, orch_src=orch_src)
        if store is not None:
            try:
                for claim in store.myclaims(holder="udm-prepush"):
                    row = store._conn.execute(
                        "SELECT result_json FROM idempotency WHERE idem_key=?",
                        (claim["idem_key"],),
                    ).fetchone()
                    if row and row["result_json"]:
                        try:
                            rows.append(json.loads(row["result_json"]))
                        except json.JSONDecodeError:
                            pass
            finally:
                store.close()

    total = len(rows)
    blocked = sum(1 for r in rows if r.get("result") != "pass")
    passed = total - blocked
    class_counts = Counter(
        r["class"] for r in rows if r.get("result") != "pass" and r.get("class")
    )
    durations = [float(r.get("duration_s", 0.0)) for r in rows]
    return {
        "total_runs": total,
        "passed": passed,
        "blocked": blocked,
        "avg_duration_s": round(sum(durations) / total, 3) if total else 0.0,
        "max_duration_s": round(max(durations), 3) if total else 0.0,
        "common_failure_classes": class_counts.most_common(),
    }


def format_cmd(cmd: list[str]) -> str:
    return " ".join(subprocess.list2cmdline([c]) if " " in c else c for c in cmd)


def rustfmt_check_files(root: Path, files: list[str]) -> int:
    """Check changed Rust files in isolation by feeding their bytes to rustfmt."""
    any_diff = False
    any_error = False
    for name in files:
        input_path = Path(name)
        if not input_path.is_absolute():
            input_path = Path.cwd() / input_path
        try:
            data = input_path.read_bytes()
        except OSError as exc:
            print(f"{name}: unable to read file: {exc}", file=sys.stderr)
            any_error = True
            continue

        try:
            res = subprocess.run(
                ["rustfmt", "--edition", "2021", "--check"],
                input=data,
                capture_output=True,
                cwd=root,
            )
        except OSError as exc:
            print(f"{name}: unable to execute rustfmt: {exc}", file=sys.stderr)
            any_error = True
            continue

        stdout = res.stdout.decode("utf-8", errors="replace")
        stderr = res.stderr.decode("utf-8", errors="replace")
        if "Diff in " in stdout:
            any_diff = True
            print(f"--- {name}")
            print(stdout, end="" if stdout.endswith("\n") else "\n")
            if stderr:
                print(stderr, end="" if stderr.endswith("\n") else "\n")
            continue

        if res.returncode != 0 or stderr.strip():
            any_error = True
            print(f"{name}: rustfmt error (exit {res.returncode})", file=sys.stderr)
            details = (stdout + stderr).strip()
            if details:
                print(details, file=sys.stderr)

    if any_error:
        return 2
    if any_diff:
        return 1
    return 0


def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(description="UDM diff-mapped pre-push automation.")
    p.add_argument("remote_name", nargs="?", default="manual")
    p.add_argument("remote_url", nargs="?", default="")
    p.add_argument("--rustfmt-check", nargs="+", metavar="FILE", default=None, help="Check files through rustfmt stdin without module recursion and exit.")
    p.add_argument("--range", dest="diff_range", default=None, help="Explicit git diff range (e.g. origin/main..HEAD).")
    p.add_argument("--files-file", default=None, help="Newline-separated list of changed paths (for testing).")
    p.add_argument("--jobs", type=int, default=default_jobs(), help="Explicit cargo build job count (-j N).")
    p.add_argument("--leg-timeout", type=float, default=DEFAULT_LEG_TIMEOUT_S, help="Per-leg timeout in seconds.")
    p.add_argument("--total-timeout", type=float, default=DEFAULT_TOTAL_TIMEOUT_S, help="Total pre-push timeout in seconds (<300s).")
    p.add_argument("--ledger-db", default=None, help="Path to orch ledger SQLite DB.")
    p.add_argument("--no-ledger", action="store_true", help="Disable orch ledger recording.")
    p.add_argument("--metrics-file", default=None, help="Path to NDJSON metrics log.")
    p.add_argument("--dry-run", action="store_true", help="Print planned legs without running.")
    p.add_argument("--summary", action="store_true", help="Print aggregated ledger metrics summary and exit.")
    p.add_argument("--allow-dirty", action="store_true", help="Manual runs only; hook/push paths refuse a dirty tree.")
    p.add_argument("--verify-receipt", default=None, metavar="SHA", help="Exit 0 only if a passing receipt binds this exact SHA.")
    return p


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    root = repo_root()
    if args.rustfmt_check:
        return rustfmt_check_files(root, args.rustfmt_check)
    common_dir = git_common_dir(root)
    metrics_file = (
        Path(args.metrics_file)
        if args.metrics_file
        else (common_dir / "udm-prepush-metrics.ndjson")
    )

    if args.no_ledger:
        ledger_db: Path | None = None
    elif args.ledger_db:
        ledger_db = Path(args.ledger_db)
    elif os.environ.get("UDM_PREPUSH_LEDGER_DB"):
        ledger_db = Path(os.environ["UDM_PREPUSH_LEDGER_DB"])
    elif DEFAULT_LEDGER_DB.exists():
        ledger_db = DEFAULT_LEDGER_DB
    else:
        ledger_db = None

    if args.summary:
        summary = summarize_metrics(metrics_file, ledger_db=ledger_db)
        print(json.dumps(summary, indent=2, ensure_ascii=False))
        return 0

    if args.jobs < 1:
        print("pre-push: --jobs must be >= 1", file=sys.stderr)
        return 2
    if args.total_timeout >= 300.0:
        print("pre-push: --total-timeout must be < 300s", file=sys.stderr)
        return 2

    head_sha = current_head_sha(root)
    branch = current_branch(root)
    receipt_file = common_dir / "udm-preflight-receipt.json"
    if args.verify_receipt:
        try:
            r = json.loads(receipt_file.read_text(encoding="utf-8"))
        except Exception:
            print("PREFLIGHT RECEIPT MISSING: run python tools/pre-push.py first", file=sys.stderr); return 1
        ok = r.get("result") == "pass" and r.get("sha") == args.verify_receipt
        print(f"preflight receipt {'OK' if ok else 'STALE'} sha={r.get('sha','')[:10]} result={r.get('result')}")
        return 0 if ok else 1
    if not args.allow_dirty and not args.dry_run:
        dirty = subprocess.run(["git","-C",str(root),"status","--porcelain"],
            capture_output=True, text=True).stdout.strip()
        if dirty:
            print("PRE-PUSH BLOCKED dirty tree: evidence must bind the exact committed SHA\n"+dirty, file=sys.stderr)
            return 1

    if args.files_file:
        changed = [
            ln.strip()
            for ln in Path(args.files_file).read_text(encoding="utf-8").splitlines()
            if ln.strip()
        ]
    elif args.diff_range:
        changed = changed_files_for_range(root, args.diff_range)
    elif not sys.stdin.isatty():
        stdin_text = sys.stdin.read()
        updates = parse_stdin_updates(stdin_text)
        if updates:
            changed, head_sha = resolve_changed_paths_from_hook(root, updates)
        else:
            changed = []
    else:
        base = _resolve_base_for_new_ref(root, head_sha)
        changed = changed_files_for_range(root, f"{base}..{head_sha}") if base else []

    legs = plan_legs(root, changed, jobs=args.jobs)
    print(
        f"udm-prepush: sha={head_sha[:10]} branch={branch} remote={args.remote_name} "
        f"changed={len(changed)} legs={[l.name for l in legs]} jobs={args.jobs}"
    )

    if args.dry_run:
        for l in legs:
            print(f"  [dry-run] {l.name}: {format_cmd(l.cmd)}")
        return 0

    suite_start = time.monotonic()
    results: list[LegResult] = []
    failures: list[LegResult] = []

    for leg in legs:
        elapsed_total = time.monotonic() - suite_start
        remaining = args.total_timeout - elapsed_total
        if remaining <= 0.5:
            failures.append(LegResult(name=leg.name, category=leg.category,
                status="timeout", duration_s=0.0, returncode=124, cmd=leg.cmd,
                fail_class="flake-load",
                evidence=f"Total pre-push budget ({args.total_timeout:.1f}s) exhausted before '{leg.name}'."))
            results.append(failures[-1])

        leg_budget = min(leg.timeout_s or args.leg_timeout, remaining)
        res = run_leg(root, leg, timeout_s=leg_budget)
        results.append(res)
        print(f"  [{res.status.upper()}] {res.name} ({res.duration_s:.2f}s)")
        if res.status != "pass":
            failures.append(res)  # collect all: one red must not hide the next

    total_elapsed = time.monotonic() - suite_start
    overall_result = "pass" if not failures else "fail"
    overall_class = failures[0].fail_class if failures else None
    receipt_file.write_text(json.dumps({
        "sha": head_sha, "branch": branch, "result": overall_result,
        "changed_hash": hashlib.sha256("\n".join(changed).encode()).hexdigest(),
        "legs": [{"name": l.name, "status": l.status} for l in results],
        "signatures": sorted({hashlib.sha256((l.name+l.evidence).encode()).hexdigest()[:12] for l in failures}),
        "timestamp": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())}, indent=2), encoding="utf-8")

    record_metrics(
        metrics_file=metrics_file,
        ledger_db=ledger_db,
        sha=head_sha,
        branch=branch,
        remote=args.remote_name,
        legs=results,
        duration_s=total_elapsed,
        result=overall_result,
        fail_class=overall_class,
    )

    if failures:
        print(f"\nPRE-PUSH BLOCKED: {len(failures)} leg(s) failed in one pass - fix all, then rerun", file=sys.stderr)
        for f in failures:
            sig = hashlib.sha256((f.name+f.evidence).encode()).hexdigest()[:12]
            print(f"  [{f.fail_class}] {f.name} sig={sig} reproduce: {format_cmd(f.cmd)}", file=sys.stderr)
            for line in f.evidence.splitlines()[:6]:
                print(f"    {line}", file=sys.stderr)
        return 1

    print(f"PRE-PUSH OK ({len(results)} leg(s) in {total_elapsed:.2f}s)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
