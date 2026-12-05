<#
.SYNOPSIS
  Publishes a UDM GitLab release on GitHub (iamcino/udm) with exactly the same files.

.DESCRIPTION
  Releases are built and signed once, by the GitLab release job (tools\release-gitlab.ps1).
  This script copies that release to GitHub so both sites ship byte-identical files:
    1. reads the GitLab release <tag> and downloads every file attached to it
    2. checks the files against SHA256SUMS.txt, checks the portable zip against its
       .sha256 sidecar, checks that the GitLab sidecar link keeps the versioned path,
       and checks that the installer and every executable inside the portable zip carry
       the pinned UDM signature (docs\signing\UDM-codesign.cer)
    3. creates the GitHub release <tag> with the same name, notes and files

  The GitHub workflow .github/workflows/release.yml runs it when a v* tag reaches GitHub
  (tools\publish-gitlab-snapshot.ps1 -Push mirrors GitLab's tags after a GitLab release).
  It can also be run by hand on a machine with gh signed in.

  Needs gh (GitHub CLI) with write access to the repository: GH_TOKEN in CI, or gh auth login.

.EXAMPLE
  .\tools\release-github.ps1 -Tag v0.1.0
#>
# SPDX-License-Identifier: MIT OR Apache-2.0
param(
    [Parameter(Mandatory)][string]$Tag,
    [string]$GitLabProject = 'cino-group/udm',
    [string]$GitLab = 'https://gitlab.com',
    [string]$GitHubRepo = $(if ($env:GITHUB_REPOSITORY) { $env:GITHUB_REPOSITORY } else { 'iamcino/udm' }),
    # how long to wait for the GitLab release to appear (the GitLab job may still be running)
    [int]$WaitMinutes = 0
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2

function Step($text) { Write-Host "`n== $text" -ForegroundColor Cyan }
function Run($exe) {
    $old = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    try { & $exe @args } finally { $ErrorActionPreference = $old }
    if ($LASTEXITCODE -ne 0) { throw "$exe failed with exit code $LASTEXITCODE" }
}

$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
. (Join-Path $PSScriptRoot 'release-sidecar.ps1')
$api = "$GitLab/api/v4/projects/$([Uri]::EscapeDataString($GitLabProject))"
$env:CODESIGN_PROJECT_NAME = 'UDM'
$verify = Join-Path $repo 'tools\signing\verify.ps1'
$thumb = (New-Object Security.Cryptography.X509Certificates.X509Certificate2 (Join-Path $repo 'docs\signing\UDM-codesign.cer')).Thumbprint.ToUpperInvariant()

# ---------------------------------------------------------------- GitLab release
Step "Reading GitLab release $Tag"
$deadline = (Get-Date).AddMinutes($WaitMinutes)
while ($true) {
    try {
        # decode the bytes as UTF-8 ourselves: Windows PowerShell reads a JSON response without a
        # charset as Latin-1, which garbles the Vietnamese release notes
        $response = Invoke-WebRequest -UseBasicParsing "$api/releases/$([Uri]::EscapeDataString($Tag))"
        $bytes = $response.RawContentStream.ToArray()
        $release = [Text.Encoding]::UTF8.GetString($bytes) | ConvertFrom-Json
        break
    }
    catch {
        if ((Get-Date) -ge $deadline) { throw "GitLab release $Tag not found: $($_.Exception.Message)" }
        Write-Host 'not there yet, waiting a minute'
        Start-Sleep -Seconds 60
    }
}
Write-Host "$($release.name), $(@($release.assets.links).Count) files"

$ErrorActionPreference = 'Continue'
& gh release view $Tag --repo $GitHubRepo *> $null
$ErrorActionPreference = 'Stop'
if ($LASTEXITCODE -eq 0) { throw "GitHub release $Tag already exists in $GitHubRepo." }
$global:LASTEXITCODE = 0

$out = Join-Path $repo "target\release-github\$Tag"
Remove-Item -Recurse -Force $out -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $out | Out-Null
# Case-only duplicates (caps primary vs lowercase alias) cannot share one directory
# on the Windows disk; the second spelling is staged under alias\. The path map is
# case-sensitive because PowerShell hashtables are not.
$paths = New-Object 'System.Collections.Generic.Dictionary[string,string]' ([StringComparer]::Ordinal)
$seen = @{}
$aliasDir = Join-Path $out 'alias'
foreach ($link in $release.assets.links) {
    $key = $link.name.ToLowerInvariant()
    $dir = $out
    if ($seen.ContainsKey($key) -and $seen[$key] -cne $link.name) {
        New-Item -ItemType Directory -Force $aliasDir | Out-Null
        $dir = $aliasDir
    }
    $seen[$key] = $link.name
    $file = Join-Path $dir $link.name
    for ($try = 1; ; $try++) {
        try { Invoke-WebRequest -UseBasicParsing $link.url -OutFile $file; break }
        catch {
            # gitlab.com rate-limits anonymous downloads; back off and retry
            if ($try -ge 5) { throw }
            Start-Sleep -Seconds (30 * $try)
        }
    }
    $paths[$link.name] = $file
    Write-Host "  $($link.name)"
}

# ---------------------------------------------------------------- checks
Step 'Checking the files'
$sumsFile = Join-Path $out 'SHA256SUMS.txt'
if (-not (Test-Path $sumsFile)) { throw 'SHA256SUMS.txt is missing from the GitLab release' }
foreach ($line in Get-Content $sumsFile) {
    if (-not $line.Trim()) { continue }
    $hash, $name = $line -split '\s+', 2
    if (-not $paths.ContainsKey($name)) { throw "$name is listed in SHA256SUMS.txt but was not attached to the GitLab release" }
    $actual = (Get-FileHash $paths[$name] -Algorithm SHA256).Hash.ToLower()
    if ($actual -ne $hash.ToLower()) { throw "$name does not match SHA256SUMS.txt" }
    Write-Host "  $name OK"
}
# Sigstore: when the GitLab release carries a signature bundle, verify it against
# the listing just checked (DEC D1). A bundle that fails verification stops the
# mirror; a missing bundle (releases before D1) only warns.
$bundlePath = Join-Path $out 'SHA256SUMS.txt.sigstore.json'
if (Test-Path $bundlePath) {
    $cosign = $env:COSIGN_PATH
    if (-not $cosign) { $cmd = Get-Command cosign -ErrorAction SilentlyContinue; if ($cmd) { $cosign = $cmd.Source } }
    if (-not $cosign) { throw 'the GitLab release is Sigstore-signed but cosign is not available to verify it' }
    & $cosign verify-blob --bundle $bundlePath --certificate-oidc-issuer 'https://gitlab.com' --certificate-identity-regexp '^https://gitlab\.com/cino-group/udm//' $sumsFile
    if ($LASTEXITCODE -ne 0) { throw 'Sigstore verification of the GitLab SHA256SUMS.txt failed' }
    Write-Host '  SHA256SUMS.txt Sigstore signature OK'
} else {
    Write-Host '  no Sigstore bundle on the GitLab release (pre-D1 release)'
}
# -like is case-insensitive: matches the caps primary and the lowercase alias.
$setup = @($paths.Values | Where-Object { (Split-Path $_ -Leaf) -like 'udm-*-setup.exe' }) | Select-Object -First 1
$zips = @($paths.Values | Where-Object { (Split-Path $_ -Leaf) -like 'udm-*-portable.zip' })
if (-not $setup -or -not $zips.Count) { throw 'the installer or the portable zip is missing' }
$zip = $zips | Where-Object { (Split-Path $_ -Leaf) -clike 'UDM-*-portable.zip' } | Select-Object -First 1
$aliasZip = $zips | Where-Object { (Split-Path $_ -Leaf) -clike 'udm-*-portable.zip' } | Select-Object -First 1
$aliasZipName = if ($aliasZip) { Split-Path $aliasZip -Leaf } else { '' }
if (-not $zip -or -not $aliasZip) { throw 'the release must carry the UDM-<v>-portable.zip primary and the lowercase udm-<v>-portable.zip alias' }
foreach ($z in @($zip, $aliasZip)) {
    $zipName = Split-Path $z -Leaf
    $sidecarName = "$zipName.sha256"
    if (-not $paths.ContainsKey($sidecarName)) { throw "the sidecar $sidecarName is missing from the GitLab release" }
    $sidecar = $paths[$sidecarName]
    Test-PortableSidecar -ZipPath $z -SidecarPath $sidecar
    $sideText = [IO.File]::ReadAllText($sidecar)
    if ($sideText.Substring(64).Trim() -cne $zipName) { throw "the sidecar name line does not name $zipName" }
    $sideLink = @($release.assets.links) | Where-Object { $_.name -eq $sidecarName } | Select-Object -First 1
    if (-not $sideLink) { throw "the GitLab release has no $sidecarName link" }
    Test-VersionedSidecarLink -Link $sideLink -SidecarName $sidecarName
    Write-Host "  $sidecarName OK"
}
# the alias zip is byte-identical (SHA256SUMS above), so one signature sweep covers both
& $verify -Path $setup -ExpectedThumbprint $thumb -ProjectName UDM
$check = Join-Path $repo "target\release-github\$Tag-zip"
Remove-Item -Recurse -Force $check -ErrorAction SilentlyContinue
Expand-Archive $zip $check -Force
foreach ($exe in Get-ChildItem $check -Recurse -Filter *.exe) {
    & $verify -Path $exe.FullName -ExpectedThumbprint $thumb -ProjectName UDM
}
Remove-Item -Recurse -Force $check

# ---------------------------------------------------------------- GitHub release
Step "Creating GitHub release $Tag"
$notes = Join-Path $repo "target\release-github\$Tag-notes.md"
$text = "$($release.description)`n`nThe same files are published on GitLab: $GitLab/$GitLabProject/-/releases/$Tag`n"
[IO.File]::WriteAllText($notes, $text, (New-Object Text.UTF8Encoding $false))
# GitHub release asset names are unique case-insensitively, so the caps
# zip and its lowercase bridge twin cannot both be assets here. Upload
# the caps pair; GitLab carries both spellings, and both updater
# generations fall back across hosts when their spelling 404s.
$files = @($paths.Values | Where-Object {
    $leaf = Split-Path $_ -Leaf
    $leaf -cne $aliasZipName -and $leaf -cne ($aliasZipName + '.sha256')
})
# SHA256SUMS.txt must list only files this release actually carries:
# the GitLab listing names the lowercase zip twin that GitHub cannot
# hold, and the VirusTotal twin verifies the listing against the
# downloaded assets. Rewrite the listing for the upload set (the
# downloaded set was already verified against the GitLab listing).
$sumsPath = $files | Where-Object { (Split-Path $_ -Leaf) -eq 'SHA256SUMS.txt' } | Select-Object -First 1
if ($sumsPath) {
    $uploadNames = @($files | ForEach-Object { Split-Path $_ -Leaf })
    $kept = @([IO.File]::ReadAllLines($sumsPath) | Where-Object {
        $parts = $_ -split '\s+', 2
        $parts.Count -lt 2 -or ($uploadNames -ccontains $parts[1].Trim())
    })
    [IO.File]::WriteAllText($sumsPath, ($kept -join "`n") + "`n", (New-Object Text.UTF8Encoding $false))
    # The GitLab signature covers the GitLab listing, not this rewritten one, so the
    # GitHub listing gets its own keyless signature under the GitHub Actions identity
    # (DEC D1). The downloaded GitLab bundle stays out of the GitHub asset set.
    $files = @($files | Where-Object { (Split-Path $_ -Leaf) -ne 'SHA256SUMS.txt.sigstore.json' })
    . (Join-Path $PSScriptRoot 'sign-sums.ps1')
    if (Sign-Sha256Sums -SumsPath $sumsPath) { $files += "$sumsPath.sigstore.json" }
}
Run gh release create $Tag @files --repo $GitHubRepo --verify-tag --title $release.name --notes-file $notes

# The notes must come back byte-for-byte: the v0.2.0 GitHub notes were
# garbled by a codepage decode in the publish chain and nobody noticed
# until the owner read them. Compare the stored body against the composed
# text exactly and fail the release if they differ.
Step 'Verifying the published notes'
$ghToken = $env:GH_TOKEN
if (-not $ghToken) { $ghToken = (gh auth token).Trim() }
$ghResp = Invoke-WebRequest -UseBasicParsing -Headers @{ Authorization = "Bearer $ghToken"; Accept = 'application/vnd.github+json' } "https://api.github.com/repos/$GitHubRepo/releases/tags/$Tag"
$ghBody = ([Text.Encoding]::UTF8.GetString($ghResp.RawContentStream.ToArray()) | ConvertFrom-Json).body
if ($ghBody.TrimEnd() -cne $text.TrimEnd()) { throw 'The stored GitHub release notes differ from the composed notes (encoding corruption in the publish chain).' }
Write-Host 'Stored notes match the composed notes exactly.'
Write-Host "Done: https://github.com/$GitHubRepo/releases/tag/$Tag"
