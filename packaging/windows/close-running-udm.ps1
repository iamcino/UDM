# Close UDM processes running from one exact install directory, bounded
# in wall-clock seconds. Run ONCE by the NSIS installer/uninstaller
# (packaging/windows/installer.nsi); never poll this script in a loop -
# a powershell spawn plus a full Win32_Process CIM enumeration costs
# 5-8 s on a loaded machine, and the old spawn-per-poll loop is what
# made an upgrade over a running (tray-hidden) GUI take 201-285 s.
#
# Contract:
#   - Only processes named UDM.exe / UDM-host.exe / UDM-cli.exe whose
#     image directory is exactly -InstallDir are touched. A UDM copy
#     elsewhere and unrelated processes in the install dir are left
#     alone. Identity is re-verified (name + image dir) immediately
#     before any force terminate.
#   - Graceful first: CloseMainWindow on the GUI, wait to a wall-clock
#     deadline. The 0.7.0 GUI hides to the tray on close, so this wait
#     normally expires - it is short on purpose.
#   - Then Stop-Process -Force on the still-running verified pids and
#     a second bounded wait.
#   - Output: WAS_RUNNING=1 when the GUI was running (installer
#     relaunches the new build), RESULT=clear / RESULT=still-running.
#   - Exit 0 = clear, 3 = a verified process is still running,
#     2 = bad arguments.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$InstallDir,
    [int]$GracefulSeconds = 5,
    [int]$KillSeconds = 5
)

$ErrorActionPreference = 'SilentlyContinue'

if ($GracefulSeconds -lt 0 -or $GracefulSeconds -gt 30 -or
    $KillSeconds -lt 0 -or $KillSeconds -gt 30) {
    [Console]::Out.WriteLine('RESULT=bad-arguments wait bounds must be 0-30 seconds')
    exit 2
}

$dir = [IO.Path]::GetFullPath($InstallDir).TrimEnd('\')
$names = @('UDM', 'UDM-host', 'UDM-cli')

function Get-Targets {
    $found = @()
    foreach ($proc in @(Get-Process -Name $names)) {
        if ($proc.Id -eq $PID) { continue }
        $path = $null
        try { $path = $proc.Path } catch { }
        if (-not $path) { continue }
        if ([IO.Path]::GetDirectoryName($path) -ieq $dir) {
            $found += $proc
        }
    }
    return $found
}

function Test-Alive([int]$Id) {
    return $null -ne (Get-Process -Id $Id)
}

# A missing process path or a separate file handle can hide a lock.
# Probe without truncating or renaming any image, even on same-version installs.
function Assert-Replaceable {
    foreach ($name in $names) {
        $image = [IO.Path]::Combine($dir, "$name.exe")
        try {
            [IO.File]::Open($image, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite,
                [IO.FileShare]::None).Dispose()
        } catch [IO.FileNotFoundException] {
            continue
        } catch [IO.DirectoryNotFoundException] {
            continue
        } catch {
            [Console]::Out.WriteLine("RESULT=locked image=$image")
            exit 3
        }
    }
}

$targets = @(Get-Targets)
$guiWasRunning = @($targets | Where-Object { $_.ProcessName -eq 'UDM' }).Count -gt 0
[Console]::Out.WriteLine("WAS_RUNNING=$(if ($guiWasRunning) { 1 } else { 0 })")
foreach ($proc in $targets) {
    [Console]::Out.WriteLine("FOUND pid=$($proc.Id) name=$($proc.ProcessName).exe")
}
if ($targets.Count -eq 0) {
    Assert-Replaceable
    [Console]::Out.WriteLine('RESULT=clear')
    exit 0
}

foreach ($proc in $targets) {
    if ($proc.ProcessName -eq 'UDM') {
        try { [void]$proc.CloseMainWindow() } catch { }
    }
}

$deadline = (Get-Date).AddSeconds($GracefulSeconds)
while ((Get-Date) -lt $deadline) {
    if (@($targets | Where-Object { Test-Alive $_.Id }).Count -eq 0) { break }
    Start-Sleep -Milliseconds 100
}

foreach ($proc in $targets) {
    if (-not (Test-Alive $proc.Id)) { continue }
    # Re-verify identity immediately before terminate: same pid could
    # have been recycled by an unrelated process during the wait.
    $now = Get-Process -Id $proc.Id
    $path = $null
    try { $path = $now.Path } catch { }
    if ($now -and $path -and $names -contains $now.ProcessName -and
        [IO.Path]::GetDirectoryName($path) -ieq $dir) {
        [Console]::Out.WriteLine("TERMINATE pid=$($proc.Id) name=$($now.ProcessName).exe")
        Stop-Process -Id $proc.Id -Force
    } else {
        [Console]::Out.WriteLine("REFUSE pid=$($proc.Id) identity changed before terminate")
    }
}

$deadline = (Get-Date).AddSeconds($KillSeconds)
while ((Get-Date) -lt $deadline) {
    if (@($targets | Where-Object { Test-Alive $_.Id }).Count -eq 0) { break }
    Start-Sleep -Milliseconds 100
}

$remaining = @($targets | Where-Object { Test-Alive $_.Id })
if ($remaining.Count -eq 0) {
    Assert-Replaceable
    [Console]::Out.WriteLine('RESULT=clear')
    exit 0
}
foreach ($proc in $remaining) {
    [Console]::Out.WriteLine("STILL-RUNNING pid=$($proc.Id) name=$($proc.ProcessName).exe")
}
[Console]::Out.WriteLine('RESULT=still-running')
exit 3
