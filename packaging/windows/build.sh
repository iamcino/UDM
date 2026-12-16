#!/usr/bin/env bash
# Launcher for the Windows installer build (no PowerShell needed).
# Forwards all args to packaging/windows/build.py, e.g.
#   packaging/windows/build.sh -InstallerLang vi-VN -Sign
# The UDM_INSTALLER_LANG env is honored too by build.py
# (allowed: default|en-US|vi-VN; default follows the Windows UI language).
set -euo pipefail
cd "$(dirname "$0")"
exec python3 build.py "$@"
