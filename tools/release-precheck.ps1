# Dry closeout pre-check (release_closeout v1, Unit 1b of package 86c4c2).
#
# Runs the release_closeout "prepared before publish" table in dry mode
# against a closeout index file and prints every item as PRESENT, MISSING
# or EXCEPTED. A MISSING item holds the publish until it is prepared, or
# the release owner records an explicit exception for it in the index.
#
# The script only READS: notes drafts, the screenshot manifest, pipeline
# wiring, the board draft and (unless -SkipNetwork) the two remotes. It
# uploads nothing and composes no release text.
#
# Exit code: 0 when no item is MISSING, 1 otherwise. The failing items
# are named on the summary line (the AC2 negative case relies on this).
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Index,
    [string]$RepoRoot,
    [switch]$SkipNetwork
)
if (-not $RepoRoot) {
    $here = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path $MyInvocation.MyCommand.Path -Parent }
    $RepoRoot = Split-Path $here -Parent
}
$ErrorActionPreference = 'Stop'

$script:Results = @()
function Add-Result([int]$Item, [string]$Name, [string]$State, [string]$Detail) {
    $script:Results += [pscustomobject]@{ Item = $Item; Name = $Name; State = $State; Detail = $Detail }
    Write-Host ("ITEM {0} [{1}] {2} - {3}" -f $Item, $State, $Name, $Detail)
}
function Get-IndexText([string]$Path) {
    if (-not $Path) { return $null }
    $full = if ([IO.Path]::IsPathRooted($Path)) { $Path } else { Join-Path (Split-Path $Index -Parent) $Path }
    if (-not (Test-Path $full)) { return $null }
    return [IO.File]::ReadAllText($full)
}

$idx = Get-Content $Index -Raw | ConvertFrom-Json
function Get-Exception([int]$Item) {
    if ($idx.exceptions) {
        $prop = $idx.exceptions.PSObject.Properties[[string]$Item]
        if ($prop -and $prop.Value) { return [string]$prop.Value }
    }
    return $null
}
function Complete-Item([int]$Item, [string]$Name, [bool]$Ok, [string]$Detail) {
    if ($Ok) { Add-Result $Item $Name 'PRESENT' $Detail; return }
    $exc = Get-Exception $Item
    if ($exc) { Add-Result $Item $Name 'EXCEPTED' "missing ($Detail); owner exception: $exc" }
    else { Add-Result $Item $Name 'MISSING' $Detail }
}

# --- Item 1: notes drafts byte-checked -------------------------------------
function Test-Item1 {
    $files = @($idx.notes_files)
    if (-not $files -or $files.Count -eq 0) { Complete-Item 1 'notes drafts' $false 'no notes_files in index'; return }
    foreach ($f in $files) {
        $text = Get-IndexText $f
        if ($null -eq $text) { Complete-Item 1 'notes drafts' $false "file not found: $f"; return }
        if ($text.Contains([char]0xFFFD)) { Complete-Item 1 'notes drafts' $false "U+FFFD present in $f"; return }
        foreach ($key in 'scope_sentence', 'first_bullet_en', 'first_bullet_vi') {
            $needle = [string]$idx.notes_required.$key
            if (-not $needle) { Complete-Item 1 'notes drafts' $false "index lacks notes_required.$key"; return }
            if (-not $text.Contains($needle)) { Complete-Item 1 'notes drafts' $false "$key not byte-present in $f"; return }
        }
    }
    Complete-Item 1 'notes drafts' $true "$($files.Count) file(s), byte checks pass"
}

# --- Item 2: downstream refresh message drafted -----------------------------
function Test-Item2 {
    $text = Get-IndexText ([string]$idx.mel_message_file)
    if ($null -eq $text -or $text.Trim().Length -eq 0) { Complete-Item 2 'refresh message draft' $false 'mel_message_file missing or empty'; return }
    Complete-Item 2 'refresh message draft' $true 'draft exists, non-empty'
}

# --- Item 3: mirror dry run (signer identity built from the tag) ------------
function Test-Item3 {
    $tag = [string]$idx.tag
    $repo = [string]$idx.github_repo
    if (-not $tag -or -not $repo) { Complete-Item 3 'mirror dry run' $false 'index lacks tag or github_repo'; return }
    . (Join-Path $RepoRoot 'tools\release-sidecar.ps1')
    $regexp = Get-GitHubReleaseIdentityRegexp -GitHubRepo $repo -Tag $tag
    $tagSan = "https://github.com/$repo/.github/workflows/release.yml@refs/tags/$tag"
    $branchSan = "https://github.com/$repo/.github/workflows/release.yml@refs/heads/main"
    if ($tagSan -notmatch $regexp) { Complete-Item 3 'mirror dry run' $false 'constructed identity rejects the tag-ref SAN'; return }
    if ($branchSan -match $regexp) { Complete-Item 3 'mirror dry run' $false 'constructed identity accepts the branch-ref SAN'; return }
    $mirror = [IO.File]::ReadAllText((Join-Path $RepoRoot 'tools\release-gitlab-mirror.ps1'))
    if ($mirror.Contains('refs/heads/main')) { Complete-Item 3 'mirror dry run' $false 'mirror script still pins a branch-ref identity'; return }
    if (-not $mirror.Contains('Get-GitHubReleaseIdentityRegexp')) { Complete-Item 3 'mirror dry run' $false 'mirror does not consume the shared identity constructor'; return }
    Complete-Item 3 'mirror dry run' $true "identity for $tag constructed from the tag ref; branch ref rejected; uploads nothing"
}

# --- Item 4: screenshot manifest pinned to the candidate --------------------
function Test-Item4 {
    $raw = Get-IndexText ([string]$idx.screenshot_manifest)
    if ($null -eq $raw) { Complete-Item 4 'screenshot manifest' $false 'manifest file not found'; return }
    $man = $raw | ConvertFrom-Json
    if ([string]$man.artifact_sha256 -ne [string]$idx.candidate_sha256) {
        Complete-Item 4 'screenshot manifest' $false "artifact hash mismatch (manifest $($man.artifact_sha256), candidate $($idx.candidate_sha256))"; return
    }
    $shots = @($man.shots)
    if ($shots.Count -ne 8) { Complete-Item 4 'screenshot manifest' $false "expected 8 shots, manifest lists $($shots.Count)"; return }
    foreach ($s in $shots) { if (-not $s.sha256) { Complete-Item 4 'screenshot manifest' $false "shot $($s.name) lacks sha256"; return } }
    Complete-Item 4 'screenshot manifest' $true 'artifact hash pinned, 8 shots listed'
}

# --- Item 5: malware-scan wiring in both pipelines --------------------------
function Test-Item5 {
    $gl = [IO.File]::ReadAllText((Join-Path $RepoRoot '.gitlab-ci.yml'))
    if ($gl -notmatch '(?m)^virustotal:') { Complete-Item 5 'scan wiring' $false 'no virustotal job in .gitlab-ci.yml'; return }
    $glJob = [regex]::Match($gl, '(?ms)^virustotal:.*?(?=^\S|\z)').Value
    if ($glJob -match 'when:\s*never') { Complete-Item 5 'scan wiring' $false 'GitLab virustotal job is when:never'; return }
    $ghFile = Join-Path $RepoRoot '.github\workflows\virustotal.yml'
    if (-not (Test-Path $ghFile)) { Complete-Item 5 'scan wiring' $false 'no .github/workflows/virustotal.yml'; return }
    Complete-Item 5 'scan wiring' $true 'virustotal job present in both pipelines, not disabled'
}

# --- Item 6: board draft carries the release --------------------------------
function Test-Item6 {
    $text = Get-IndexText ([string]$idx.board_draft_file)
    if ($null -eq $text) { Complete-Item 6 'board draft' $false 'board_draft_file not found'; return }
    $version = ([string]$idx.tag) -replace '^v', ''
    if (-not $text.Contains($version)) { Complete-Item 6 'board draft' $false "board draft does not name $version"; return }
    Complete-Item 6 'board draft' $true "draft names $version"
}

# --- Item 7: tag == main both hosts, CI + gate on record --------------------
function Test-Item7 {
    foreach ($key in 'github_run', 'gitlab_pipeline') {
        if (-not ([string]$idx.ci.$key)) { Complete-Item 7 'tag/main + CI + gate record' $false "index lacks ci.$key"; return }
    }
    if (-not ([string]$idx.gate_verdict)) { Complete-Item 7 'tag/main + CI + gate record' $false 'index lacks gate_verdict'; return }
    if ($SkipNetwork) {
        Complete-Item 7 'tag/main + CI + gate record' $true 'CI + gate recorded; remote equality SKIPPED (drill mode)'
        return
    }
    $tag = [string]$idx.tag
    foreach ($remote in 'gh', 'gl') {
        $lines = git -C $RepoRoot ls-remote $remote "refs/tags/$tag^{}" 'refs/heads/main'
        if ($LASTEXITCODE -ne 0) { Complete-Item 7 'tag/main + CI + gate record' $false "ls-remote $remote failed"; return }
        $peeled = ($lines | Where-Object { $_ -match [regex]::Escape("refs/tags/$tag^{}") }) -replace '\s.*$', ''
        $main = ($lines | Where-Object { $_ -match 'refs/heads/main$' }) -replace '\s.*$', ''
        if (-not $peeled -or $peeled -ne $main) {
            Complete-Item 7 'tag/main + CI + gate record' $false "${remote}: tag $tag peels to $peeled, main is $main"
            return
        }
    }
    Complete-Item 7 'tag/main + CI + gate record' $true "tag $tag == main on gh and gl; CI + gate on record"
}

# --- Item 8: closeout index legs complete ------------------------------------
function Test-Item8 {
    $legs = @($idx.legs)
    if ($legs.Count -lt 6) { Complete-Item 8 'closeout index legs' $false "expected at least 6 legs, index has $($legs.Count)"; return }
    foreach ($leg in $legs) {
        foreach ($field in 'name', 'owner', 'machine', 'expected', 'fallback') {
            if (-not ([string]$leg.$field)) { Complete-Item 8 'closeout index legs' $false "leg $($leg.name) lacks $field"; return }
        }
    }
    Complete-Item 8 'closeout index legs' $true "$($legs.Count) legs, all fields filled"
}

Test-Item1; Test-Item2; Test-Item3; Test-Item4; Test-Item5; Test-Item6; Test-Item7; Test-Item8

$missing = @($script:Results | Where-Object { $_.State -eq 'MISSING' })
if ($missing.Count -gt 0) {
    $names = ($missing | ForEach-Object { "item $($_.Item) ($($_.Name))" }) -join ', '
    Write-Host "PRECHECK RED: missing $names"
    exit 1
}
Write-Host 'PRECHECK GREEN: evidence index complete (exceptions noted above)'
exit 0
