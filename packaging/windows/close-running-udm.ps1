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
#   - Then Process.Kill on the still-running verified pids and
#     a second bounded wait.
#   - Output: WAS_RUNNING=1 when the GUI was running (installer
#     relaunches the new build), RESULT=clear / RESULT=still-running.
#   - Exit 0 = clear, 3 = busy, 5 = removal failed,
#     2 = bad arguments.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$InstallDir,
    [int]$GracefulSeconds = 5,
    [int]$KillSeconds = 5,
    [switch]$RemoveImages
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

# Only missing-path errors prove absence. File.Exists also returns false
# for inaccessible files, which must never qualify as successful removal.
# Windows PowerShell 5.1 can route an IOException to the wrong typed
# catch after repeated probes. Check the underlying exception explicitly.
function Test-Missing($exception) {
    $cause = $exception.GetBaseException()
    return ($cause -is [IO.FileNotFoundException] -or
            $cause -is [IO.DirectoryNotFoundException])
}

function Test-Absent($image) {
    try { [void][IO.File]::GetAttributes($image) }
    catch { return (Test-Missing $_.Exception) }
    return $false
}

$clock = [Diagnostics.Stopwatch]::StartNew()
$CloseCapMs = 1000 * ($GracefulSeconds + $KillSeconds)
$images = foreach ($name in $names) { [IO.Path]::Combine($dir, "$name.exe") }

if ($RemoveImages) {
    # Unregister has to run between preflight and removal. A browser can
    # reopen the host in that interval. Never overwrite a previous aside.
    $RemoveCapMs = 4000
    $suffix = [guid]::NewGuid().ToString('N')
    [Console]::Out.WriteLine("ASIDE=$suffix")
    do {
        foreach ($image in $images) {
            if (Test-Absent $image) { continue }
            try { [IO.File]::Delete($image) } catch {
                if ($clock.ElapsedMilliseconds -lt 500) { continue }
                $aside = "$image.$suffix.old"
                try { [IO.File]::Move($image, $aside) } catch { continue }
                [Console]::Out.WriteLine("RENAMED=$aside")
                try { [IO.File]::Delete($aside) } catch {
                    # A mapped image can deny deletion until its last user
                    # exits. NSIS retries these exact names with /REBOOTOK.
                    [Console]::Out.WriteLine("PENDING=$aside")
                }
            }
        }
        $left = @($images | Where-Object { -not (Test-Absent $_) })
        if (!$left.Count) { exit 0 }
        Start-Sleep -Milliseconds 100
    } while ($clock.ElapsedMilliseconds -lt $RemoveCapMs)
    [Console]::Out.WriteLine("RESULT=remove-failed images=$left")
    exit 5
}

function Test-Replaceable {
    # Hold the whole set exclusively until the last image is checked.
    $handles = @()
    try {
        foreach ($image in $images) {
            try {
                $handles += [IO.File]::Open($image, [IO.FileMode]::Open,
                    [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
            } catch {
                if (!(Test-Missing $_.Exception)) { return $false }
            }
        }
        return $true
    } finally {
        foreach ($handle in $handles) { $handle.Dispose() }
    }
}

$seen = @{}
$guiWasRunning = 0
do {
    $targets = @(Get-Targets)
    foreach ($proc in $targets) {
        if ($clock.ElapsedMilliseconds -ge $CloseCapMs) { break }
        if ($proc.ProcessName -eq 'UDM') {
            $guiWasRunning = 1
            if (!$seen.ContainsKey($proc.Id)) {
                $seen[$proc.Id] = $true
                try { [void]$proc.CloseMainWindow() } catch { }
            }
        }
        if ($clock.ElapsedMilliseconds -lt 1000 * $GracefulSeconds) { continue }
        # Revalidate the current image and retain its handle through Kill.
        $now = $null
        try {
            $now = [Diagnostics.Process]::GetProcessById($proc.Id)
            [void]$now.Handle
            if ($names -contains $now.ProcessName -and
                [IO.Path]::GetDirectoryName($now.MainModule.FileName) -ieq $dir) {
                $now.Kill()
            }
        } catch { } # Exited, or inaccessible - recheck before declaring clear.
        finally { if ($now) { $now.Dispose() } }
    }
    foreach ($proc in $targets) { $proc.Dispose() }
    if (!$targets.Count -and (Test-Replaceable)) {
        [Console]::Out.WriteLine("WAS_RUNNING=$guiWasRunning")
        [Console]::Out.WriteLine('RESULT=clear')
        exit 0
    }
    Start-Sleep -Milliseconds 100
} while ($clock.ElapsedMilliseconds -lt $CloseCapMs)
[Console]::Out.WriteLine("WAS_RUNNING=$guiWasRunning")
[Console]::Out.WriteLine('RESULT=locked-or-still-running')
exit 3
