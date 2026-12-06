# Blocking cino-ui drift gate for this UDM tree.
# Exit 1 means drift. Exit 2 is a config error. Neither is a clean pass.
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$cino = $env:CINO_UI_ROOT
if (-not $cino) { $cino = 'C:\projects\slint-ui' }
$tool = Join-Path $cino 'tools\drift_check.py'
$vendor = Join-Path $repo 'crates\gui\vendor\cino-ui'
$manifest = Join-Path $vendor 'upstream-files.sha256'
if (-not (Test-Path $tool)) { Write-Error "drift tool missing: $tool"; exit 2 }
& python $tool --mode udm --canonical $cino --downstream $vendor --manifest $manifest
exit $LASTEXITCODE
