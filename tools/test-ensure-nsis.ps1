# Feed-outage drill for tools/ensure-nsis.ps1 (build_reliability class E8). No network: the
# "feed" is a dead local endpoint, and the good download is a file:// URL to the pinned zip.
# Every case runs ensure-nsis.ps1 with -SkipPreinstalled in its own process, so an NSIS on the
# host or runner image cannot mask a broken cache or download path.
#
#   .\tools\test-ensure-nsis.ps1 -NsisZip <path to the pinned nsis-3.13.zip>
# SPDX-License-Identifier: MIT OR Apache-2.0
param([Parameter(Mandatory = $true)][string]$NsisZip)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2

$script = Join-Path $PSScriptRoot 'ensure-nsis.ps1'
$shell = (Get-Process -Id $PID).Path
$NsisZip = (Resolve-Path $NsisZip).Path
$deadUrl = 'http://127.0.0.1:9/nsis-3.13.zip'   # discard port: connection refused at once
$goodUrl = ([Uri]$NsisZip).AbsoluteUri
$root = Join-Path ([IO.Path]::GetTempPath()) ("udm-ensure-nsis-test-" + [guid]::NewGuid().ToString('n'))
$failures = 0

function Invoke-Case([string]$name, [string]$url, [scriptblock]$seed, [bool]$expectOk, [string[]]$expectText) {
    $case = Join-Path $root $name
    $cache = Join-Path $case 'cache'
    New-Item -ItemType Directory -Force $cache | Out-Null
    if ($seed) { & $seed $cache }
    $sw = [Diagnostics.Stopwatch]::StartNew()
    # GITHUB_* unset for the child: the drill must not touch the job's PATH or outputs
    $saved = @{}
    foreach ($v in 'GITHUB_PATH', 'GITHUB_OUTPUT', 'GITHUB_ACTIONS') {
        $saved[$v] = [Environment]::GetEnvironmentVariable($v)
        [Environment]::SetEnvironmentVariable($v, $null)
    }
    $eap = $ErrorActionPreference
    # Windows PowerShell 5.1 turns a child's stderr into a terminating error under 'Stop'
    $ErrorActionPreference = 'Continue'
    try {
        $out = & $shell -NoProfile -ExecutionPolicy Bypass -File $script -CacheDir $cache `
            -InstallDir (Join-Path $case 'nsis') -Url $url -SkipPreinstalled -DownloadAttempts 2 2>&1 | Out-String
        $code = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $eap
        foreach ($v in $saved.Keys) { [Environment]::SetEnvironmentVariable($v, $saved[$v]) }
    }
    $sw.Stop()
    $ok = ($code -eq 0)
    $problems = @()
    if ($ok -ne $expectOk) { $problems += "exit code $code, expected $(if ($expectOk) { 0 } else { 'non-zero' })" }
    foreach ($t in $expectText) { if ($out -notlike "*$t*") { $problems += "output lacks '$t'" } }
    if (-not $expectOk -and $sw.Elapsed.TotalSeconds -gt 60) { $problems += "took $([int]$sw.Elapsed.TotalSeconds)s to fail, expected fail-fast" }
    $script:lastCache = $cache
    if ($problems) {
        $script:failures++
        Write-Host "FAIL $name : $($problems -join '; ')"
        Write-Host ($out.Trim() -replace '(?m)^', '    | ')
    } else {
        Write-Host ("PASS {0} ({1:n1}s): {2}" -f $name, $sw.Elapsed.TotalSeconds, (($out -split "`r?`n" | Where-Object { $_ -match 'NSIS source:|not available' } | Select-Object -First 1) -replace '^\s+', ''))
    }
}

New-Item -ItemType Directory -Force $root | Out-Null
try {
    # feed down, cold cache, no preinstalled NSIS -> fail fast, naming the toolchain and every source
    Invoke-Case 'outage-cold-cache' $deadUrl $null $false @('NSIS 3 toolchain (makensis', 'build was not started', 'preinstalled: skipped', 'cache: miss', "pinned download: $deadUrl failed")

    # feed down, warm cache -> build proceeds from the cache
    Invoke-Case 'outage-warm-cache' $deadUrl { param($c) Copy-Item $NsisZip (Join-Path $c 'nsis-3.13.zip') } $true @('NSIS source: cache', 'SHA256', 'makensis v3.13')

    # feed down, tampered cache -> cache discarded, fail fast with the digest named
    Invoke-Case 'outage-tampered-cache' $deadUrl { param($c) [IO.File]::WriteAllBytes((Join-Path $c 'nsis-3.13.zip'), [byte[]](1, 2, 3)) } $false @('does not match the pinned SHA256', 'pinned download:')
    if (Test-Path (Join-Path $script:lastCache 'nsis-3.13.zip')) { $failures++; Write-Host 'FAIL outage-tampered-cache: tampered zip left in the cache' }

    # endpoint up, cold cache -> pinned download, verified, kept for actions/cache
    Invoke-Case 'download-cold-cache' $goodUrl $null $true @('NSIS source: download', 'makensis v3.13')
    if (-not (Test-Path (Join-Path $script:lastCache 'nsis-3.13.zip'))) { $failures++; Write-Host 'FAIL download-cold-cache: download not kept in the cache' }

    # endpoint serves the wrong bytes -> checksum refusal, nothing cached
    $bad = Join-Path $root 'wrong.zip'
    [IO.File]::WriteAllBytes($bad, [byte[]](80, 75, 5, 6))
    Invoke-Case 'download-wrong-digest' ([Uri]$bad).AbsoluteUri $null $false @('checksum mismatch', 'build was not started')
    if (Test-Path (Join-Path $script:lastCache 'nsis-3.13.zip')) { $failures++; Write-Host 'FAIL download-wrong-digest: unverified zip left in the cache' }
} finally {
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}
if ($failures) { throw "ensure-nsis drill: $failures failure(s)" }
Write-Host 'ensure-nsis drill: all cases passed'
# explicit: the last child (an expected failure) left LASTEXITCODE=1, which a GitHub pwsh step returns
exit 0
