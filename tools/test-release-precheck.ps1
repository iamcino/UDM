# Tests for tools/release-precheck.ps1 (release_closeout Unit 1b, AC2).
#
# Builds a scratch closeout index with fixture evidence files, then:
#   case 1 (positive): the pre-check is GREEN, all 8 items PRESENT.
#   case 2 (AC2 negative): the screenshot-manifest item is removed from
#     the index; the pre-check must go RED naming item 4.
#   case 3 (negative): the VI first bullet is removed from the notes
#     draft; the pre-check must go RED naming item 1.
# Runs in drill mode (-SkipNetwork): item 7 verifies its recorded
# fields only. Prints "precheck rules ok" and exits 0 on success.
[CmdletBinding()]
param([string]$RepoRoot)
if (-not $RepoRoot) {
    $here = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path $MyInvocation.MyCommand.Path -Parent }
    $RepoRoot = Split-Path $here -Parent
}
$ErrorActionPreference = 'Stop'
$precheck = Join-Path $RepoRoot 'tools\release-precheck.ps1'

$scratch = Join-Path ([IO.Path]::GetTempPath()) ("precheck-test-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $scratch | Out-Null
function Write-Fixture([string]$Name, [string]$Text) {
    $p = Join-Path $scratch $Name
    [IO.File]::WriteAllText($p, $Text, (New-Object Text.UTF8Encoding($false)))
    return $Name
}

$scope = 'TEST scope sentence for the fixture installer.'
$bulletEn = '- TEST first bullet in English.'
$bulletVi = '- TEST first bullet in Vietnamese.'
$notesName = Write-Fixture 'notes.md' "header`n$scope`n$bulletEn`n$bulletVi`n"
$melName = Write-Fixture 'mel.txt' 'Mel: the release is live, please refresh.'
$boardName = Write-Fixture 'board.txt' 'Release 0.6.1 - pre-publish state.'
$candidate = 'a' * 64
$shots = 1..8 | ForEach-Object { [ordered]@{ name = "shot$_.png"; sha256 = ('b' * 64) } }
$manifest = [ordered]@{ artifact_sha256 = $candidate; shots = $shots } | ConvertTo-Json -Depth 4
$manifestName = Write-Fixture 'manifest.json' $manifest
$legs = 1..6 | ForEach-Object {
    [ordered]@{ name = "leg$_"; owner = 'owner'; machine = 'machine'; expected = '5 min'; fallback = 'fallback' }
}
function Write-Index([hashtable]$Overrides) {
    $index = [ordered]@{
        tag = 'v0.6.1'; github_repo = 'iamcino/UDM'; candidate_sha256 = $candidate
        notes_files = @($notesName)
        notes_required = [ordered]@{ scope_sentence = $scope; first_bullet_en = $bulletEn; first_bullet_vi = $bulletVi }
        mel_message_file = $melName; screenshot_manifest = $manifestName; board_draft_file = $boardName
        ci = [ordered]@{ github_run = '123'; gitlab_pipeline = '456' }; gate_verdict = 'PASS record'
        legs = $legs; exceptions = [ordered]@{}
    }
    foreach ($k in $Overrides.Keys) { $index[$k] = $Overrides[$k] }
    $p = Join-Path $scratch 'index.json'
    [IO.File]::WriteAllText($p, ($index | ConvertTo-Json -Depth 5), (New-Object Text.UTF8Encoding($false)))
    return $p
}
function Invoke-Precheck([string]$IndexPath) {
    $out = & powershell -NoProfile -ExecutionPolicy Bypass -File $precheck -Index $IndexPath -RepoRoot $RepoRoot -SkipNetwork 2>&1
    return @{ Exit = $LASTEXITCODE; Text = ($out -join "`n") }
}

try {
    $r = Invoke-Precheck (Write-Index @{})
    if ($r.Exit -ne 0) { throw "case 1: expected GREEN, got exit $($r.Exit)`n$($r.Text)" }
    if ($r.Text -notmatch 'PRECHECK GREEN') { throw "case 1: no GREEN line`n$($r.Text)" }
    if ($r.Text -match 'MISSING') { throw "case 1: unexpected MISSING`n$($r.Text)" }

    $r = Invoke-Precheck (Write-Index @{ screenshot_manifest = '' })
    if ($r.Exit -eq 0) { throw "case 2 (AC2): expected RED after removing the manifest item`n$($r.Text)" }
    if ($r.Text -notmatch 'item 4 \(screenshot manifest\)') { throw "case 2 (AC2): RED but item 4 not named`n$($r.Text)" }

    $badNotes = Write-Fixture 'notes-bad.md' "header`n$scope`n$bulletEn`n"
    $r = Invoke-Precheck (Write-Index @{ notes_files = @($badNotes) })
    if ($r.Exit -eq 0) { throw "case 3: expected RED after removing the VI bullet`n$($r.Text)" }
    if ($r.Text -notmatch 'item 1 \(notes drafts\)') { throw "case 3: RED but item 1 not named`n$($r.Text)" }

    Write-Host 'precheck rules ok'
    exit 0
}
finally {
    Remove-Item -Recurse -Force $scratch -ErrorAction SilentlyContinue
}
