<#
.SYNOPSIS
  Mirrors a published UDM GitHub release (iamcino/udm) onto GitLab (cino-group/udm).

.DESCRIPTION
  Since the mirror flip (SUP1843, Cino 2026-12-07) releases are built, signed and published
  once, by the GitHub hosted build (.github/workflows/release.yml, tools\release-github-build.ps1).
  GitLab is the mirror leg: this script copies that release to GitLab so both sites ship
  byte-identical binaries. It never builds or signs a binary, so there is one publish path.
    1. reads the GitHub release <tag> and downloads every asset
    2. checks the assets against SHA256SUMS.txt, verifies the Sigstore bundle under the
       GitHub release workflow identity, checks the portable zip sidecar, and checks that
       the installer, udm-setup.exe and every executable inside the portable zip carry the
       pinned UDM signature (docs\signing\UDM-codesign.cer)
    3. adds the lowercase bridge twin udm-<version>-portable.zip (+ its .sha256 sidecar),
       which GitHub cannot hold next to the caps zip (asset names are case-insensitive
       there) but the shipped 0.4.0 updater downloads from GitLab; the twin is a byte copy
       of the verified caps zip
    4. rewrites SHA256SUMS.txt for the GitLab asset set, signs it with Sigstore under the
       GitLab job identity (DEC D1), uploads everything to the generic package registry and
       creates the GitLab release <tag> with the same name and notes, the
       permalink/latest/downloads/UDM-setup.exe stable path, the udm-setup.exe alias link and
       versioned direct paths for the portable zips and sidecars

  The GitLab `release` job (.gitlab-ci.yml) runs it by hand on a v* tag pipeline after the
  GitHub release is published. It can also be run on a Windows machine with a GitLab token.

  GitLab access: GITLAB_TOKEN, %LOCALAPPDATA%\UDM-release\gitlab-token.clixml (DPAPI), the CI
  job token inside GitLab CI, or asked for when the script starts (same order as
  tools\release-gitlab.ps1). The script never writes it anywhere.

.EXAMPLE
  .\tools\release-gitlab-mirror.ps1 -Tag v0.6.0 -DryRun     # download and verify; nothing uploaded
.EXAMPLE
  .\tools\release-gitlab-mirror.ps1 -Tag v0.6.0
#>
# SPDX-License-Identifier: MIT OR Apache-2.0
param(
    [Parameter(Mandatory)][string]$Tag,
    [string]$GitHubRepo = 'iamcino/udm',
    [string]$Project = $(if ($env:CI_PROJECT_PATH) { $env:CI_PROJECT_PATH } else { 'cino-group/udm' }),
    [string]$GitLab = $(if ($env:CI_SERVER_URL) { $env:CI_SERVER_URL } else { 'https://gitlab.com' }),
    # how long to wait for the GitHub release to appear (the hosted build may still be publishing)
    [int]$WaitMinutes = 0,
    [switch]$DryRun
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2

function Step($text) { Write-Host "`n== $text" -ForegroundColor Cyan }
function Unprotect($secure) {
    [Runtime.InteropServices.Marshal]::PtrToStringBSTR([Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure))
}

if ($Tag -notmatch '^v(\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?)$') { throw "$Tag is not a release tag (v<major>.<minor>.<patch>)" }
$version = $Matches[1]
if ($env:CI_COMMIT_TAG -and $env:CI_COMMIT_TAG -ne $Tag) { throw "pipeline tag $($env:CI_COMMIT_TAG) differs from -Tag $Tag" }

$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
. (Join-Path $PSScriptRoot 'release-sidecar.ps1')
. (Join-Path $PSScriptRoot 'sign-sums.ps1')
$api = "$GitLab/api/v4/projects/$([Uri]::EscapeDataString($Project))"
$env:CODESIGN_PROJECT_NAME = 'UDM'
$verify = Join-Path $repo 'tools\signing\verify.ps1'
$thumb = (New-Object Security.Cryptography.X509Certificates.X509Certificate2 (Join-Path $repo 'docs\signing\UDM-codesign.cer')).Thumbprint.ToUpperInvariant()
# the identity tools\release-github-build.ps1 signs under (GitHub Actions OIDC, release workflow)
# on main (a real release is dispatched from main only). The SAN carries the canonical repo case
# (iamcino/UDM), so owner/repo match case-insensitively (RE2 (?i:...)); the rest stays exact.
$ghIdentity = "^https://github\.com/(?i:$([regex]::Escape($GitHubRepo)))/\.github/workflows/release\.yml@refs/heads/main$"

# ---------------------------------------------------------------- GitLab token
$token = $env:GITLAB_TOKEN
$tokenFile = Join-Path $env:LOCALAPPDATA 'UDM-release\gitlab-token.clixml'
if (-not $token -and (Test-Path $tokenFile)) { $token = Unprotect (Import-Clixml $tokenFile) }
$headers = @{ 'PRIVATE-TOKEN' = $token }
if (-not $token -and $env:CI_JOB_TOKEN) {
    $headers = @{ 'JOB-TOKEN' = $env:CI_JOB_TOKEN }
} elseif (-not $token -and -not $DryRun) {
    $token = Unprotect (Read-Host 'GitLab access token (scope: api)' -AsSecureString)
    $headers = @{ 'PRIVATE-TOKEN' = $token }
}

# ---------------------------------------------------------------- GitHub release
Step "Reading GitHub release $Tag ($GitHubRepo)"
$ghHeaders = @{ Accept = 'application/vnd.github+json'; 'User-Agent' = 'udm-release-mirror' }
if ($env:GITHUB_TOKEN) { $ghHeaders['Authorization'] = "Bearer $($env:GITHUB_TOKEN)" }
$deadline = (Get-Date).AddMinutes($WaitMinutes)
while ($true) {
    try {
        # decode the bytes as UTF-8 ourselves: Windows PowerShell reads a JSON response without a
        # charset as Latin-1, which garbles the Vietnamese release notes
        $response = Invoke-WebRequest -UseBasicParsing -Headers $ghHeaders "https://api.github.com/repos/$GitHubRepo/releases/tags/$([Uri]::EscapeDataString($Tag))"
        $release = [Text.Encoding]::UTF8.GetString($response.RawContentStream.ToArray()) | ConvertFrom-Json
        break
    }
    catch {
        if ((Get-Date) -ge $deadline) { throw "GitHub release $Tag not found: $($_.Exception.Message)" }
        Write-Host 'not there yet, waiting a minute'
        Start-Sleep -Seconds 60
    }
}
if ($release.draft) { throw "GitHub release $Tag is a draft: mirror only a published release" }
Write-Host "$($release.name), $(@($release.assets).Count) files"

if (-not $DryRun) {
    $exists = $true
    try { Invoke-RestMethod -Headers $headers "$api/releases/$([Uri]::EscapeDataString($Tag))" | Out-Null }
    catch { $exists = $false }
    if ($exists) { throw "GitLab release $Tag already exists. The mirror never overwrites a release." }
}

$out = Join-Path $repo "target\release-gitlab-mirror\$Tag"
Remove-Item -Recurse -Force $out -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $out | Out-Null
$aliasDir = Join-Path $out 'alias'
New-Item -ItemType Directory -Force $aliasDir | Out-Null
$paths = New-Object 'System.Collections.Generic.Dictionary[string,string]' ([StringComparer]::Ordinal)
foreach ($asset in $release.assets) {
    $file = Join-Path $out $asset.name
    for ($try = 1; ; $try++) {
        try { Invoke-WebRequest -UseBasicParsing -Headers @{ 'User-Agent' = 'udm-release-mirror' } $asset.browser_download_url -OutFile $file; break }
        catch {
            if ($try -ge 5) { throw }
            Start-Sleep -Seconds (30 * $try)
        }
    }
    $paths[$asset.name] = $file
    Write-Host "  $($asset.name)"
}

# ---------------------------------------------------------------- checks
Step 'Checking the files'
$setupName = "UDM-$version-setup.exe"
$zipName = "UDM-$version-portable.zip"
$aliasZipName = "udm-$version-portable.zip"
$sumsFile = Join-Path $out 'SHA256SUMS.txt'
if (-not $paths.ContainsKey('SHA256SUMS.txt')) { throw 'SHA256SUMS.txt is missing from the GitHub release' }
$listed = @()
foreach ($line in Get-Content $sumsFile) {
    if (-not $line.Trim()) { continue }
    $hash, $name = $line -split '\s+', 2
    if (-not $paths.ContainsKey($name)) { throw "$name is listed in SHA256SUMS.txt but was not attached to the GitHub release" }
    if ((Get-FileHash $paths[$name] -Algorithm SHA256).Hash.ToLower() -ne $hash.ToLower()) { throw "$name does not match SHA256SUMS.txt" }
    $listed += $name
    Write-Host "  $name OK"
}
foreach ($need in @($setupName, $zipName, 'udm-setup.exe')) {
    if ($listed -cnotcontains $need) { throw "$need is not listed in the GitHub SHA256SUMS.txt" }
}
if (-not $paths.ContainsKey("$zipName.sha256")) { throw "the sidecar $zipName.sha256 is missing from the GitHub release" }
# Sigstore: the hosted build signed the GitHub listing under the release workflow identity.
# Fail-closed: a hosted release always carries the bundle.
$bundlePath = "$sumsFile.sigstore.json"
if (-not (Test-Path $bundlePath)) { throw 'SHA256SUMS.txt.sigstore.json is missing from the GitHub release' }
$cosign = $env:COSIGN_PATH
if (-not $cosign) { $cmd = Get-Command cosign -ErrorAction SilentlyContinue; if ($cmd) { $cosign = $cmd.Source } }
if (-not $cosign) { throw 'cosign is not available to verify the GitHub Sigstore bundle' }
& $cosign verify-blob --bundle $bundlePath --certificate-oidc-issuer 'https://token.actions.githubusercontent.com' --certificate-identity-regexp $ghIdentity $sumsFile
if ($LASTEXITCODE -ne 0) { throw 'Sigstore verification of the GitHub SHA256SUMS.txt failed' }
Write-Host '  SHA256SUMS.txt Sigstore signature OK (GitHub release workflow identity)'
$zip = $paths[$zipName]
Test-PortableSidecar -ZipPath $zip -SidecarPath $paths["$zipName.sha256"]
if ([IO.File]::ReadAllText($paths["$zipName.sha256"]).Substring(64).Trim() -cne $zipName) { throw "the sidecar name line does not name $zipName" }
Write-Host "  $zipName.sha256 OK"
& $verify -Path $paths[$setupName] -ExpectedThumbprint $thumb -ProjectName UDM
& $verify -Path $paths['udm-setup.exe'] -ExpectedThumbprint $thumb -ProjectName UDM
$check = Join-Path $repo "target\release-gitlab-mirror\$Tag-zip"
Remove-Item -Recurse -Force $check -ErrorAction SilentlyContinue
Expand-Archive $zip $check -Force
$exes = @(Get-ChildItem $check -Recurse -Filter *.exe)
if (-not $exes.Count) { throw 'the portable zip carries no executables' }
foreach ($exe in $exes) { & $verify -Path $exe.FullName -ExpectedThumbprint $thumb -ProjectName UDM }
Remove-Item -Recurse -Force $check

# ---------------------------------------------------------------- GitLab asset set
Step 'Composing the GitLab asset set'
# The lowercase twin lives in alias\ (case-insensitive disk), byte copy of the verified caps zip.
$aliasZip = Join-Path $aliasDir $aliasZipName
Copy-Item $zip $aliasZip
$aliasSidecar = New-PortableSidecar -ZipPath $aliasZip -OutDir $aliasDir
$aliasSidecarName = Split-Path $aliasSidecar -Leaf
Test-PortableSidecar -ZipPath $aliasZip -SidecarPath $aliasSidecar
# The GitLab listing = the verified GitHub listing + the twin zip (sidecars are not listed, as in
# tools\release-core.ps1); the GitHub bundle covers the GitHub
# listing only, so it stays out of the GitLab set and the new listing is signed here.
Remove-Item $bundlePath -Force
$paths.Remove('SHA256SUMS.txt.sigstore.json') | Out-Null
$lines = @([IO.File]::ReadAllLines($sumsFile) | Where-Object { $_.Trim() })
$lines += "$((Get-FileHash $aliasZip -Algorithm SHA256).Hash.ToLower())  $aliasZipName"
[IO.File]::WriteAllText($sumsFile, ($lines -join "`n") + "`n", (New-Object Text.UTF8Encoding $false))
$paths[$aliasZipName] = $aliasZip
$paths[$aliasSidecarName] = $aliasSidecar
$signed = $false
if (-not $DryRun) {
    $signed = [bool](Sign-Sha256Sums -SumsPath $sumsFile | Select-Object -Last 1)
    if ($env:CI -and -not $signed) { throw 'the GitLab SHA256SUMS.txt could not be signed with Sigstore' }
    if ($signed) { $paths['SHA256SUMS.txt.sigstore.json'] = "$sumsFile.sigstore.json" }
}
$notes = "$($release.body)`n`nThe same files are published on GitHub: https://github.com/$GitHubRepo/releases/tag/$Tag"
if ($signed) {
    # the hosted notes name the GitHub identity; the GitLab listing is signed under the GitLab job
    $notes += "`n`nOn GitLab, ``SHA256SUMS.txt`` also lists ``$aliasZipName`` and is signed under the GitLab job identity: " +
        "``cosign verify-blob --bundle SHA256SUMS.txt.sigstore.json --certificate-oidc-issuer https://gitlab.com --certificate-identity-regexp '^https://gitlab.com/$Project//' SHA256SUMS.txt``."
}
$notes += "`n"
if ($DryRun) {
    Step 'Dry run: nothing uploaded'
    $paths.Keys | Sort-Object | ForEach-Object { Write-Host "  $_" }
    Write-Host "Kept in $out"
    return
}

# ---------------------------------------------------------------- upload
Step 'Uploading to the GitLab package registry'
# Same link layout as the self-hosted releases before the flip: the installer keeps the stable
# permalink path UDM-setup.exe (primary) with udm-setup.exe as its alias link; the portable zips
# and sidecars keep their versioned names as direct paths (the 0.5.0 updater fetches
# UDM-<version>-portable.zip, the shipped 0.4.0 updater the lowercase udm-<version>-portable.zip).
$stable = @{ $setupName = 'UDM-setup.exe' }
$links = @()
foreach ($name in ($paths.Keys | Sort-Object)) {
    $url = "$api/packages/generic/udm/$version/$name"
    Invoke-RestMethod -Method Put -Headers $headers -InFile $paths[$name] -Uri $url | Out-Null
    Write-Host "  $name"
    $isPackage = $stable.ContainsKey($name) -or $name -ceq 'udm-setup.exe'
    $path = if ($stable.ContainsKey($name)) { $stable[$name] } else { $name }
    $links += @{ name = $name; url = $url; direct_asset_path = "/$path"; link_type = $(if ($isPackage) { 'package' } else { 'other' }) }
}
foreach ($s in @("$zipName.sha256", $aliasSidecarName)) {
    $link = $links | Where-Object { $_.name -ceq $s } | Select-Object -First 1
    if (-not $link) { throw "the sidecar $s was not added to the release" }
    Test-VersionedSidecarLink -Link $link -SidecarName $s
}

Step "Creating GitLab release $Tag"
$body = @{
    name = $release.name
    tag_name = $Tag
    description = $notes
    assets = @{ links = $links }
} | ConvertTo-Json -Depth 5
Invoke-RestMethod -Method Post -Headers $headers -Uri "$api/releases" `
    -ContentType 'application/json; charset=utf-8' -Body ([Text.Encoding]::UTF8.GetBytes($body)) | Out-Null

# The notes must come back byte-for-byte (a codepage decode garbles the Vietnamese text silently).
Step 'Verifying the published notes'
$resp = Invoke-WebRequest -UseBasicParsing -Headers $headers "$api/releases/$([Uri]::EscapeDataString($Tag))"
$stored = ([Text.Encoding]::UTF8.GetString($resp.RawContentStream.ToArray()) | ConvertFrom-Json).description
if ($stored.TrimEnd() -cne $notes.TrimEnd()) { throw 'The stored GitLab release notes differ from the composed notes (encoding corruption in the publish chain).' }
Write-Host 'Stored notes match the composed notes exactly.'
Write-Host "Done: $GitLab/$Project/-/releases/$Tag"
Write-Host "Latest installer: $GitLab/$Project/-/releases/permalink/latest/downloads/UDM-setup.exe"
