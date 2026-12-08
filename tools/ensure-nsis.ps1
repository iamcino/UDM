<#
.SYNOPSIS
  Put NSIS 3 (makensis) on PATH for a hosted Windows build without depending on a live package feed.

.DESCRIPTION
  build_reliability class E8 (hosted-runner per-job toolchain fetch): the Windows jobs used to run
  `choco install nsis` on every job. On 2026-12-07 the Chocolatey feed returned 503, choco still
  exited 0, and the build died at packaging\windows\build.ps1:234 with "makensis is not recognized"
  (CI run 47921446529, attempt 1). This script replaces that step. It tries, in order:

    1. preinstalled - makensis already on PATH, or in Program Files\NSIS (runner image or a dev box);
    2. cache        - the pinned NSIS zip in -CacheDir (restored by actions/cache, key = pinned
                      version + SHA256), verified against the pinned SHA256 on every use;
    3. download     - the pinned zip from -Url, verified against the pinned SHA256, then kept in
                      -CacheDir so actions/cache saves it for later jobs.

  If none works it stops before the build starts, with one error that names the missing toolchain
  and the outcome of every source tried. It never leaves a half-usable makensis on PATH.

  Every run prints one line "NSIS source: <preinstalled|cache|download> ..." for the job log.

.PARAMETER SkipPreinstalled
  Drill and test only: ignore any installed NSIS, so the cache and download paths are exercised.

.EXAMPLE
  ./tools/ensure-nsis.ps1 -CacheDir "$env:RUNNER_TEMP\udm-nsis-cache"
#>
# SPDX-License-Identifier: MIT OR Apache-2.0
param(
    [string]$Version = '3.13',
    # SHA256 of nsis-3.13.zip (SourceForge "NSIS 3/3.13"); its MD5 matches the MD5 SourceForge
    # publishes for the file (530e3623c077cba879ed2ae6e13be362), checked 2026-12-08.
    [string]$Sha256 = 'ba63dffc4410ee89193e1cb5a41989991bd77c61068da17e3156d136b7b0b3d8',
    [string]$Url = '',
    [Parameter(Mandatory = $true)][string]$CacheDir,
    [string]$InstallDir = '',
    [switch]$SkipPreinstalled,
    [int]$DownloadAttempts = 3,
    [int]$DownloadTimeoutSec = 60
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2

if (-not $Url) { $Url = "https://downloads.sourceforge.net/project/nsis/NSIS%203/$Version/nsis-$Version.zip" }
if (-not $InstallDir) {
    $base = if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else { [IO.Path]::GetTempPath() }
    $InstallDir = Join-Path $base "udm-nsis-$Version"
}
$Sha256 = $Sha256.ToLower()
$zipName = "nsis-$Version.zip"
$tried = New-Object System.Collections.Generic.List[string]

function Get-MakensisVersion([string]$exe) {
    try {
        $out = & $exe /VERSION 2>$null
        if ($LASTEXITCODE -ne 0) { return $null }
        return ("$out").Trim()
    } catch { return $null }
}

function Use-Nsis([string]$dir, [string]$source, [string]$detail) {
    $exe = Join-Path $dir 'makensis.exe'
    $ver = Get-MakensisVersion $exe
    $env:Path = "$dir;$env:Path"
    if ($env:GITHUB_PATH) { Add-Content -Path $env:GITHUB_PATH -Value $dir }
    if ($env:GITHUB_OUTPUT) { Add-Content -Path $env:GITHUB_OUTPUT -Value "source=$source" }
    Write-Host "NSIS source: $source ($detail) makensis $ver at $exe"
}

function Test-ZipDigest([string]$path) {
    return (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLower() -eq $Sha256
}

# Unpacks the verified zip and checks makensis reports the pinned version. Returns the bin dir or
# throws; a failed unpack leaves nothing on PATH.
function Expand-Nsis([string]$zip) {
    if (Test-Path -LiteralPath $InstallDir) { Remove-Item -LiteralPath $InstallDir -Recurse -Force }
    New-Item -ItemType Directory -Force $InstallDir | Out-Null
    Expand-Archive -LiteralPath $zip -DestinationPath $InstallDir -Force
    $dir = Join-Path $InstallDir "nsis-$Version"
    $ver = Get-MakensisVersion (Join-Path $dir 'makensis.exe')
    if ($ver -ne "v$Version") { throw "unpacked makensis reports '$ver', expected v$Version" }
    return $dir
}

# ------------------------------------------------------------------ 1. preinstalled
if ($SkipPreinstalled) {
    $tried.Add('preinstalled: skipped (-SkipPreinstalled)')
} else {
    $candidates = @()
    $onPath = Get-Command makensis -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($onPath) { $candidates += Split-Path $onPath.Source -Parent }
    foreach ($pf in @(${env:ProgramFiles(x86)}, $env:ProgramFiles)) {
        if ($pf) { $candidates += Join-Path $pf 'NSIS' }
    }
    $found = $null
    foreach ($dir in $candidates) {
        $ver = Get-MakensisVersion (Join-Path $dir 'makensis.exe')
        if ($ver -and $ver -match '^v3\.') { $found = $dir; break }
    }
    if ($found) {
        Use-Nsis $found 'preinstalled' 'runner image or host install'
        exit 0
    }
    $tried.Add("preinstalled: no NSIS 3 makensis on PATH or in $($candidates -join ', ')")
}

# ------------------------------------------------------------------ 2. cache
New-Item -ItemType Directory -Force $CacheDir | Out-Null
$cachedZip = Join-Path $CacheDir $zipName
if (Test-Path -LiteralPath $cachedZip) {
    if (Test-ZipDigest $cachedZip) {
        try {
            $dir = Expand-Nsis $cachedZip
            Use-Nsis $dir 'cache' "$cachedZip, SHA256 $Sha256 verified"
            exit 0
        } catch {
            $tried.Add("cache: $cachedZip matched the pin but did not unpack to a working makensis: $($_.Exception.Message)")
        }
    } else {
        $tried.Add("cache: $cachedZip does not match the pinned SHA256 $Sha256 - discarded")
    }
    Remove-Item -LiteralPath $cachedZip -Force
} else {
    $tried.Add("cache: miss ($cachedZip not present)")
}

# ------------------------------------------------------------------ 3. pinned download
$partial = "$cachedZip.partial"
$lastError = ''
for ($i = 1; $i -le $DownloadAttempts; $i++) {
    try {
        if (Test-Path -LiteralPath $partial) { Remove-Item -LiteralPath $partial -Force }
        $uri = [Uri]$Url
        if ($uri.IsFile) {
            Copy-Item -LiteralPath $uri.LocalPath -Destination $partial
        } else {
            # a non-browser user agent: SourceForge answers PowerShell's default (browser-like) agent
            # with an HTML mirror page instead of redirecting to the file
            Invoke-WebRequest -UseBasicParsing -UserAgent 'Wget' -Uri $Url -OutFile $partial -TimeoutSec $DownloadTimeoutSec
        }
        if (-not (Test-ZipDigest $partial)) {
            $got = (Get-FileHash -LiteralPath $partial -Algorithm SHA256).Hash.ToLower()
            # a wrong digest is not transient: do not retry, do not cache
            Remove-Item -LiteralPath $partial -Force
            $lastError = "checksum mismatch (got $got, pinned $Sha256)"
            break
        }
        Move-Item -LiteralPath $partial -Destination $cachedZip -Force
        $dir = Expand-Nsis $cachedZip
        Use-Nsis $dir 'download' "$Url, SHA256 $Sha256 verified, kept in $CacheDir"
        exit 0
    } catch {
        $lastError = $_.Exception.Message
        Write-Host "NSIS download attempt $i/$DownloadAttempts failed: $lastError"
        if ($i -lt $DownloadAttempts) { Start-Sleep -Seconds (5 * $i) }
    }
}
if (Test-Path -LiteralPath $partial) { Remove-Item -LiteralPath $partial -Force }
$tried.Add("pinned download: $Url failed: $lastError")

$msg = "NSIS 3 toolchain (makensis $Version) is not available; the build was not started. Sources tried: " +
       (($tried | ForEach-Object { "[$_]" }) -join ' ')
# one unwrapped line for the log (a thrown error is wrapped at the console width), then a non-zero exit
Write-Host $msg
if ($env:GITHUB_ACTIONS) { Write-Host "::error title=NSIS toolchain unavailable::$msg" }
exit 1
