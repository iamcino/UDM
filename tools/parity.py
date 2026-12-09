#!/usr/bin/env python3
# Per-push parity: run the GitLab check job's test subset on this machine
# with one command, before pushing. Keep the skip list in step with .gitlab-ci.yml.
import shutil
import subprocess
import sys
from pathlib import Path

root = Path(__file__).resolve().parent.parent
python = shutil.which("python") or shutil.which("python3")
if not python:
    print("PREFLIGHT MISSING: python", file=sys.stderr)
    raise SystemExit(1)

commands = [
    [python, "tools/check-update-pin.py"],
    ["cargo", "test", "--workspace", "--locked", "--no-default-features", "--",
     "--skip", "unlimited_file_override_obeys_app_cap",
     "--skip", "windowed_workloads_survive_full_attempt_exposure",
     "--skip", "live_cap_edits_integrate_piecewise_rate",
     "--skip", "queue_membership_and_pause_wake_budget_sleepers",
     "--skip", "cancel_while_asleep_and_after_grant",
     "--skip", "stalled_origin_fails_while_throttled_tasks_complete",
     "--skip", "resume_and_retry_keep_hashes_under_cap",
     "--skip", "zero_ready_workers_do_not_spin",
     "--skip", "tiny_real_limit_progresses",
     "--skip", "composed_caps_charge_each_scope_once",
     "--skip", "real_segmented_measurement_battery"],
    ["cargo", "check", "-p", "udm-gui", "--locked", "--features", "slint-compile"],
]
for command in commands:
    result = subprocess.run(command, cwd=root)
    if result.returncode != 0:
        raise SystemExit(1)
print("PARITY PASS: per-push subset green on this machine")
