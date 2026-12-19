param([string]$Scope, [string]$Parent)
$ErrorActionPreference = 'Continue'
$setupExe = "$env:RUNNER_TEMP\UDM-0.9.1-setup.exe"
$dir = if ($Scope -eq 'machine') { "$env:ProgramFiles\UDM" } else { "$env:LOCALAPPDATA\Programs\UDM" }
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
. "$env:GITHUB_WORKSPACE\scratch-repro\spawn.ps1"
function Texts($p) {
  try { $p.Refresh(); if ($p.MainWindowHandle -eq 0) { return '(no window)' }
    $root = [Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle)
    $all = $root.FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition)
    ($all | ForEach-Object { $_.Current.Name } | Where-Object { $_ } | Select-Object -Unique) -join ' | '
  } catch { "(uia error $_)" }
}
Add-Type -Namespace W -Name U -MemberDefinition '[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);'
function Find-Button($p, $names) {
  try { $p.Refresh(); if ($p.MainWindowHandle -eq 0) { return $null }
    $root = [Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle)
    $all = $root.FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition)
    foreach ($b in $all) {
      $c = $b.Current
      if ($c.ControlType.ProgrammaticName -eq 'ControlType.Button' -and ($names -contains $c.Name) -and $c.IsEnabled) { return $c }
    }
  } catch { "find error $_" | Out-Host }
  return $null
}
"===== LEG scope=$Scope parent=$Parent"
Get-Process UDM, UDM-host, msedge -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep 2
Remove-Item "$env:TEMP\UDM-setup-failure.log" -ErrorAction SilentlyContinue
# GUI started the way a user does: through explorer (unelevated shell).
Start-Process "$env:WINDIR\explorer.exe" -ArgumentList "`"$dir\UDM.exe`""
Start-Sleep 10
$gui = Get-Process UDM -ErrorAction SilentlyContinue | Select-Object -First 1
"gui pid=$($gui.Id) path=$($gui.Path)"
switch ($Parent) {
  'explorer' { $ppid = (Get-Process explorer | Select-Object -First 1).Id }
  'udm'      { $ppid = $gui.Id }
  'browser'  { $edge = Start-Process "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe" -ArgumentList '--no-first-run','about:blank' -PassThru; Start-Sleep 6; $ppid = (Get-Process msedge | Sort-Object StartTime | Select-Object -First 1).Id }
}
$sid = [Spawn]::Run($ppid, "`"$setupExe`" /P$($Scope.ToUpper())")
"setup pid=$sid parent=$ppid ($Parent)"
$setup = Get-Process -Id $sid; $null = $setup.Handle
$ws = New-Object -ComObject WScript.Shell
$sw = [Diagnostics.Stopwatch]::StartNew(); $presses = 0; $last = ''; $finished = $false
while ($sw.Elapsed.TotalSeconds -lt 90) {
  Start-Sleep -Seconds 2
  # The machine leg relaunches elevated: follow the newest setup process.
  $cur = Get-Process UDM-0.9.1-setup -ErrorAction SilentlyContinue | Sort-Object StartTime | Select-Object -Last 1
  $procs = (Get-Process | Where-Object { $_.ProcessName -like 'UDM*' } | ForEach-Object { "$($_.Id):$($_.ProcessName)" }) -join ' '
  if (-not $cur) { "[{0,5:N1}s] no setup process left; procs={1}" -f $sw.Elapsed.TotalSeconds, $procs; break }
  $t = Texts $cur
  if ($t -ne $last) { "[{0,5:N1}s] setup={1} texts: {2}" -f $sw.Elapsed.TotalSeconds, $cur.Id, $t; $last = $t }
  "[{0,5:N1}s] procs={1}" -f $sw.Elapsed.TotalSeconds, $procs
  if ($t -match '\| Finish|&Finish') { $finished = $true; "FINISH PAGE REACHED"; break }
  if ($presses -lt 8) {
    $btn = Find-Button $cur @('Next >','Install','Update')
    if ($btn) { [void][W.U]::PostMessage([IntPtr]$btn.NativeWindowHandle, 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero); $presses++; "[{0,5:N1}s] pressed '{1}' hwnd={2}" -f $sw.Elapsed.TotalSeconds, $btn.Name, $btn.NativeWindowHandle }
    else { "[{0,5:N1}s] no enabled button" -f $sw.Elapsed.TotalSeconds }
  }
}
Start-Sleep 3; "after: " + ((Get-Process | Where-Object { $_.ProcessName -like 'UDM*' } | ForEach-Object { "$($_.Id):$($_.ProcessName)" }) -join ' ')
"RESULT scope=$Scope parent=$Parent finished=$finished elapsed=$([int]$sw.Elapsed.TotalSeconds)s"
if (Test-Path "$env:TEMP\UDM-setup-failure.log") { "failure log: $(Get-Content "$env:TEMP\UDM-setup-failure.log")" }
Get-Process UDM-0.9.1-setup -ErrorAction SilentlyContinue | Stop-Process -Force
