<#
.SYNOPSIS
  Builds and publishes a UDM release on GitLab (cino-group/udm): the per-user installer, the
  portable zip, its .sha256 sidecar, SHA256SUMS.txt and LICENSE, with release notes from the changelog.

  A version bump updates ten files and is not done here: Cargo.toml, Cargo.lock, CHANGELOG.md,
  CHANGELOG.vi.md, docs/BUILD.md, docs/OPERATIONS.md, extension/manifest.json,
  extension/manifest.firefox.json, packaging/windows/installer.nsi, and version.json
  (versionName is the new version and versionCode increases by 1).

.DESCRIPTION
  Run it from a clone of the public GitLab repository (or inside GitLab CI), never from the
  private GitHub checkout: a release is always built from exactly the source that is public on
  GitLab. Publish the snapshot first with tools\publish-gitlab-snapshot.ps1, then release that
  commit. The script refuses a tree that still contains the private agent documents, and a
  commit that is not on GitLab main.

  Needs Windows with Rust (MSVC toolchain), the MSVC build tools and NSIS 3. The build runs in
  a clean temporary worktree of -Ref, so your checkout is not touched. The version is the
  workspace version in Cargo.toml; the tag is v<version> and GitLab creates it with the release.

  Release notes: -NotesFile, or the "## <version>" section of CHANGELOG.md (and CHANGELOG.vi.md
  when it exists).

  Signing is required. UDM.exe, UDM-cli.exe, UDM-host.exe and the installer are signed with the pinned UDM
  certificate (docs\signing\UDM-codesign.cer) and checked against its thumbprint; the .cer and
  signature reports are published with the release. Key, first match wins:
    1. the pinned certificate in Cert:\CurrentUser\My
    2. -PfxPath, or <repo>\.signing\UDM-codesign.pfx, with the password from
       UDM_SIGN_PFX_PASSWORD or %LOCALAPPDATA%\UDM-signing\pfx-password.clixml (DPAPI),
       or asked for when the script runs
  -AllowUnsigned skips signing. Use it only when the owner approved an unsigned release.

  GitLab access: a project access token (scope: api) from GITLAB_TOKEN, from
  %LOCALAPPDATA%\UDM-release\gitlab-token.clixml (DPAPI), the CI job token inside GitLab CI, or
  asked for when the script starts. The script never writes it anywhere.

.EXAMPLE
  .\tools\release-gitlab.ps1 -DryRun                      # build and package main; nothing is uploaded
.EXAMPLE
  .\tools\release-gitlab.ps1                              # build and publish GitLab main's version
.EXAMPLE
  .\tools\release-gitlab.ps1 -NotesFile D:\notes-0.1.0.md
#>
# SPDX-License-Identifier: MIT OR Apache-2.0
param(
    [string]$Repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path,
    [string]$Ref = 'main',
    [string]$Project = $(if ($env:CI_PROJECT_PATH) { $env:CI_PROJECT_PATH } else { 'cino-group/udm' }),
    [string]$GitLab = $(if ($env:CI_SERVER_URL) { $env:CI_SERVER_URL } else { 'https://gitlab.com' }),
    [string]$NotesFile,
    [string]$PfxPath,
    [switch]$AllowUnsigned,
    [switch]$SkipTests,
    [switch]$Prerelease,
    [switch]$DryRun
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2

# Build/sign/package core shared with tools\release-github-build.ps1.
. (Join-Path $PSScriptRoot 'release-core.ps1')
. (Join-Path $PSScriptRoot 'release-sidecar.ps1')

$projectId = [Uri]::EscapeDataString($Project)
$api = "$GitLab/api/v4/projects/$projectId"
if ($NotesFile) { $NotesFile = (Resolve-Path $NotesFile).Path }

# ---------------------------------------------------------------- token
$token = $env:GITLAB_TOKEN
# saved once with: Read-Host -AsSecureString | Export-Clixml "$env:LOCALAPPDATA\UDM-release\gitlab-token.clixml"
$tokenFile = Join-Path $env:LOCALAPPDATA 'UDM-release\gitlab-token.clixml'
if (-not $token -and (Test-Path $tokenFile)) { $token = Unprotect (Import-Clixml $tokenFile) }
$headers = @{ 'PRIVATE-TOKEN' = $token }
if (-not $token -and $env:CI_JOB_TOKEN) {
    $headers = @{ 'JOB-TOKEN' = $env:CI_JOB_TOKEN }
} elseif (-not $token -and -not $DryRun) {
    $token = Unprotect (Read-Host 'GitLab access token (scope: api)' -AsSecureString)
    $headers = @{ 'PRIVATE-TOKEN' = $token }
}

# ---------------------------------------------------------------- source checks
Step "Checking $Ref"
$src = Get-UdmReleaseSource -Repo $Repo -Ref $Ref
$commit = $src.Commit
if (-not $env:CI) {
    # a release must point at public source: the commit has to be on GitLab main already
    Quiet git -C $Repo fetch --quiet origin main
    Quiet git -C $Repo merge-base --is-ancestor $commit origin/main
    if ($LASTEXITCODE -ne 0 -and -not $DryRun) { throw "$commit is not on GitLab main (origin/main). Push the snapshot first." }
}
$version = $src.Version
$tag = $src.Tag
Write-Host "Version $version, tag $tag, commit $commit"
if ($env:CI_COMMIT_TAG -and $env:CI_COMMIT_TAG -ne $tag) {
    throw "Tag $($env:CI_COMMIT_TAG) does not match the Cargo.toml version $version"
}
if ($version.Contains('-') -and -not $Prerelease) {
    # GitLab has no pre-release flag: the newest release becomes "latest" for every download link
    throw "$version is a pre-release. Pass -Prerelease if it really should become the latest GitLab release."
}
if (-not $DryRun) {
    $exists = $true
    try { Invoke-RestMethod -Headers $headers "$api/releases/$tag" | Out-Null }
    catch { $exists = $false }
    if ($exists) { throw "GitLab release $tag already exists. Delete it first or raise the version." }
}

# ---------------------------------------------------------------- build, sign, package
$keep = Join-Path $Repo "target\release-gitlab\out-$version"
$built = Invoke-UdmReleaseBuild -Repo $Repo -Ref $Ref -Commit $commit -Version $version -WorkName 'release-gitlab' `
    -OutDir $keep -NotesFile $NotesFile -PfxPath $PfxPath -AllowUnsigned:$AllowUnsigned -SkipTests:$SkipTests -DryRun:$DryRun `
    -SigstoreIdentity "--certificate-oidc-issuer https://gitlab.com --certificate-identity-regexp '^https://gitlab.com/cino-group/udm//'"
$out = $built.OutDir
$aliasDir = $built.AliasDir
$files = $built.Files
$aliasFiles = $built.AliasFiles
$notes = $built.Notes
$sidecarName = $built.SidecarName
$aliasSidecarName = $built.AliasSidecarName
$setup = "UDM-$version-setup.exe"
if ($DryRun) {
    Step "Dry run: nothing uploaded"
    $files + $aliasFiles + 'release-notes.md' | ForEach-Object { Write-Host "  $_" }
    Write-Host "Kept in $keep"
    return
}

# ------------------------------------------------------------ upload
Step 'Uploading to the GitLab package registry'
# Stable paths for the installer only: .../permalink/latest/downloads/UDM-setup.exe is
# primary and udm-setup.exe stays as an alias link to the same file.
# The portable zips keep their versioned names as direct paths: the 0.5.0 updater downloads
# .../-/releases/v<version>/downloads/UDM-<version>-portable.zip, the shipped 0.4.0 updater
# the lowercase udm-<version>-portable.zip; a shortened path 404s there.
$stable = @{ $setup = 'UDM-setup.exe' }
$links = @()
foreach ($f in $files) {
    $url = "$api/packages/generic/udm/$version/$f"
    Invoke-RestMethod -Method Put -Headers $headers -InFile (Join-Path $out $f) -Uri $url | Out-Null
    Write-Host "  $f"
    $path = if ($stable.ContainsKey($f)) { $stable[$f] } else { $f }
    $links += @{ name = $f; url = $url; direct_asset_path = "/$path"; link_type = $(if ($stable.ContainsKey($f)) { 'package' } else { 'other' }) }
}
foreach ($f in $aliasFiles) {
    $url = "$api/packages/generic/udm/$version/$f"
    Invoke-RestMethod -Method Put -Headers $headers -InFile (Join-Path $aliasDir $f) -Uri $url | Out-Null
    Write-Host "  $f"
    $links += @{ name = $f; url = $url; direct_asset_path = "/$f"; link_type = $(if ($f -eq 'udm-setup.exe') { 'package' } else { 'other' }) }
}
$sideLink = $links | Where-Object { $_.name -eq $sidecarName } | Select-Object -First 1
if (-not $sideLink) { throw "the sidecar was not added to the release" }
Test-VersionedSidecarLink -Link $sideLink -SidecarName $sidecarName
$aliasSideLink = $links | Where-Object { $_.name -eq $aliasSidecarName } | Select-Object -First 1
if (-not $aliasSideLink) { throw "the lowercase alias sidecar was not added to the release" }
Test-VersionedSidecarLink -Link $aliasSideLink -SidecarName $aliasSidecarName

Step "Creating release $tag"
$body = @{
    name = "UDM $version"
    tag_name = $tag
    ref = $commit
    description = $notes
    assets = @{ links = $links }
} | ConvertTo-Json -Depth 5
Invoke-RestMethod -Method Post -Headers $headers -Uri "$api/releases" `
    -ContentType 'application/json; charset=utf-8' -Body ([Text.Encoding]::UTF8.GetBytes($body)) | Out-Null

# The notes must come back byte-for-byte: a console-codepage decode
# anywhere in the chain garbles the Vietnamese text silently, so the
# stored description is compared against the composed notes exactly.
Step 'Verifying the published notes'
$resp = Invoke-WebRequest -UseBasicParsing -Headers $headers "$api/releases/$tag"
$stored = ([Text.Encoding]::UTF8.GetString($resp.RawContentStream.ToArray()) | ConvertFrom-Json).description
if ($stored.TrimEnd() -cne $notes.TrimEnd()) { throw 'The stored GitLab release notes differ from the composed notes (encoding corruption in the publish chain).' }
Write-Host 'Stored notes match the composed notes exactly.'
Write-Host "Done: $GitLab/$Project/-/releases/$tag"
Write-Host "Latest installer: $GitLab/$Project/-/releases/permalink/latest/downloads/UDM-setup.exe"
