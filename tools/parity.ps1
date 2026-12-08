# Per-push parity (f86f79, Cino 2026-12-08 19:30): run the GitLab
# check job's test subset on this machine with ONE command, before
# pushing:
#
#   pwsh tools/parity.ps1
#
# Mirrors .gitlab-ci.yml `check` exactly for the parts a dev
# machine can run: the update-pin check, the defect-covering
# battery subset (same --skip list), and the GUI compile check.
# The NSIS packaging step (build.ps1) is CI-only and not part of
# parity. Keep the skip list in step with .gitlab-ci.yml.
$ErrorActionPreference = 'Continue'

$python = Get-Command python -ErrorAction SilentlyContinue
if (-not $python) { $python = Get-Command python3 -ErrorAction SilentlyContinue }
if (-not $python) { throw 'PREFLIGHT MISSING: python' }
& $python.Source tools/check-update-pin.py
if ($LASTEXITCODE -ne 0) { exit 1 }

cargo test --workspace --locked --no-default-features -- --skip unlimited_file_override_obeys_app_cap --skip windowed_workloads_survive_full_attempt_exposure --skip live_cap_edits_integrate_piecewise_rate --skip queue_membership_and_pause_wake_budget_sleepers --skip cancel_while_asleep_and_after_grant --skip stalled_origin_fails_while_throttled_tasks_complete --skip resume_and_retry_keep_hashes_under_cap --skip zero_ready_workers_do_not_spin --skip tiny_real_limit_progresses --skip composed_caps_charge_each_scope_once --skip real_segmented_measurement_battery
if ($LASTEXITCODE -ne 0) { exit 1 }

cargo check -p udm-gui --locked --features slint-compile
if ($LASTEXITCODE -ne 0) { exit 1 }

Write-Host 'PARITY PASS: per-push subset green on this machine'
