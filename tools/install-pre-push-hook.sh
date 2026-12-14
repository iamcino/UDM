#!/usr/bin/env sh
# Idempotent launcher to install the UDM pre-push hook.
set -eu

REPO_ROOT="$(git rev-parse --show-toplevel 2>/dev/null || pwd)"

if command -v python3 >/dev/null 2>&1 && python3 --version >/dev/null 2>&1; then
    PY_BIN="python3"
elif command -v python >/dev/null 2>&1 && python --version >/dev/null 2>&1; then
    PY_BIN="python"
else
    echo "install-pre-push-hook.sh: error: Python 3 not found on PATH" >&2
    exit 2
fi

exec "$PY_BIN" "$REPO_ROOT/tools/install-pre-push-hook.py" "$@"
