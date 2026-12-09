<#
.SYNOPSIS
  Builds, signs and packages a UDM release on GitHub's hosted runner (or any Windows machine),
  and publishes it as a GitHub release (iamcino/udm).

.DESCRIPTION
  The build/sign/package core is tools\release-core.ps1, shared with tools\release-gitlab.ps1,
  so both hosts produce the same artifact set: installer, portable zip (+ lowercase alias and
  .sha256 sidecars), extension zips, LICENSE, the pinned .cer and signature reports,
  SHA256SUMS.txt with its Sigstore bundle, and release notes from the CHANGELOG
  "## <version>" section (or -NotesFile).

  Modes:
    (default)          build + package -Ref into -DistDir (dist\). Nothing is published.
    -DryRun            the same; additionally allowed for an untagged main commit (nothing
                       built from an untagged commit can be published).
    -Publish -Tag <t>  verify the dist set (SHA256SUMS, Sigstore bundle, sidecars, pinned
                       thumbprint on the installer and every exe inside the portable zip), then
                       create the GitHub release <t> with gh (GH_TOKEN in CI).

  Guards, all fail-closed, in every mode:
    - the release commit is reachable from main (-MainRef, default origin/main)
    - the tree carries no private agent documents (tripwire, same net as release-gitlab.ps1)
    - the tag exists locally and on the main remote at the same commit, and the Cargo.toml
      workspace version equals the tag version
    - signing is required unless -AllowUnsigned (owner approval only); -Publish always
      requires the pinned signatures

  Signing key, first match wins: the pinned certificate in Cert:\CurrentUser\My, -PfxPath, or
  <repo>\.signing\UDM-codesign.pfx; the PFX password comes from UDM_SIGN_PFX_PASSWORD.

.EXAMPLE
  .\tools\release-github-build.ps1 -Ref v0.6.0 -DryRun -MainRef gh/main
.EXAMPLE
  .\tools\release-github-build.ps1 -Ref v0.6.0 -PfxPath $pfx; .\tools\release-github-build.ps1 -Publish -Tag v0.6.0
#>
# SPDX-License-Identifier: MIT OR Apache-2.0
param(
    [string]$Repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path,
    [string]$Ref,
    [string]$Tag,
    [string]$NotesFile,
    [string]$PfxPath,
    [string]$MainRef = 'origin/main',
    [string]$DistDir,
    [string]$GitHubRepo = $(if ($env:GITHUB_REPOSITORY) { $env:GITHUB_REPOSITORY } else { 'iamcino/udm' }),
    [switch]$AllowUnsigned,
    [switch]$SkipTests,
    [switch]$DryRun,
    [switch]$Publish
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2

. (Join-Path $PSScriptRoot 'release-core.ps1')
. (Join-Path $PSScriptRoot 'release-sidecar.ps1')

if (-not $DistDir) { $DistDir = Join-Path $Repo 'dist' }
if ($NotesFile) { $NotesFile = (Resolve-Path $NotesFile).Path }
$identityRegexp = "^https://github\.com/$([regex]::Escape($GitHubRepo))/\.github/workflows/release\.yml@"
$identityFlags = "--certificate-oidc-issuer https://token.actions.githubusercontent.com --certificate-identity-regexp '$identityRegexp'"

# ---------------------------------------------------------------- mode
if ($Publish) {
    if (-not $Tag) { throw '-Publish needs -Tag' }
    if ($DryRun) { throw '-Publish and -DryRun exclude each other' }
    if ($AllowUnsigned) { throw '-Publish never publishes unsigned files' }
    if ($Ref -and $Ref -ne $Tag) { throw "-Publish publishes the tag; -Ref $Ref differs from -Tag $Tag" }
    $Ref = $Tag
}
if (-not $Ref) { throw 'Pass -Ref (the release tag, or a main commit with -DryRun)' }
if (-not $Tag) {
    Quiet git -C $Repo rev-parse --verify --quiet "refs/tags/$Ref"
    if ($LASTEXITCODE -eq 0) { $Tag = $Ref }
}
if (-not $Tag -and -not $DryRun) { throw "$Ref is not a tag: only a tag can be built for release (use -DryRun for an untagged main commit)" }

# ---------------------------------------------------------------- guards
Step "Checking $Ref"
$src = Get-UdmReleaseSource -Repo $Repo -Ref $Ref -LeakHint 'A public release tree must not carry them.'
$commit = $src.Commit
$version = $src.Version
$mainRemote, $mainBranch = $MainRef -split '/', 2
if (-not $mainBranch) { throw "-MainRef must be <remote>/<branch>, got $MainRef" }

if ($Tag) {
    if ($Tag -notmatch '^v\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$') { throw "$Tag is not a release tag (v<major>.<minor>.<patch>)" }
    $tagCommit = (git -C $Repo rev-parse --verify --quiet "refs/tags/$Tag^{commit}")
    if ($LASTEXITCODE -ne 0 -or -not $tagCommit) { throw "Tag $Tag does not exist in $Repo" }
    if ($tagCommit.Trim() -ne $commit) { throw "-Ref $Ref ($commit) is not the commit of tag $Tag ($($tagCommit.Trim()))" }
    # A stale local tag must not be released: the tag on the main remote has to be the same commit.
    $old = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    $remoteTag = @(git -C $Repo ls-remote --tags $mainRemote "refs/tags/$Tag" "refs/tags/$Tag^{}" 2>$null)
    $lsExit = $LASTEXITCODE
    $ErrorActionPreference = $old
    if ($lsExit -ne 0 -or -not $remoteTag.Count) { throw "Tag $Tag was not found on $mainRemote" }
    $peeled = $remoteTag | Where-Object { $_ -match '\^\{\}$' } | Select-Object -First 1
    if (-not $peeled) { $peeled = $remoteTag[0] }
    $remoteCommit = ($peeled -split '\s+')[0]
    if ($remoteCommit -ne $commit) { throw "Local tag $Tag ($commit) differs from $mainRemote's tag $Tag ($remoteCommit): refresh the local tag first" }
    if ($Tag -ne "v$version") { throw "Tag $Tag does not match the Cargo.toml workspace version $version" }
}
Quiet git -C $Repo fetch --quiet $mainRemote $mainBranch
Quiet git -C $Repo merge-base --is-ancestor $commit $MainRef
if ($LASTEXITCODE -ne 0) { throw "$commit is not reachable from ${MainRef}: a release is built only from main" }
$label = if ($Tag) { "tag $Tag" } else { 'UNTAGGED dry run (not publishable)' }
Write-Host "Version $version, $label, commit $commit (on $MainRef)"

# ---------------------------------------------------------------- build
if (-not $Publish) {
    $built = Invoke-UdmReleaseBuild -Repo $Repo -Ref $Ref -Commit $commit -Version $version -WorkName 'release-github' `
        -OutDir $DistDir -NotesFile $NotesFile -PfxPath $PfxPath -AllowUnsigned:$AllowUnsigned -SkipTests:$SkipTests `
        -DryRun:$DryRun -SigstoreIdentity $identityFlags
    $info = [ordered]@{
        tag = $Tag; commit = $commit; version = $version
        signed = [bool]$built.Thumbprint; thumbprint = $built.Thumbprint; sumsSigned = $built.SumsSigned; dryRun = [bool]$DryRun
    }
    [IO.File]::WriteAllText((Join-Path $DistDir 'release-build.json'), ($info | ConvertTo-Json) + "`n")
    Step $(if ($DryRun) { 'Dry run: nothing published' } else { "Built; publish with -Publish -Tag $Tag" })
    $built.Files + @($built.AliasFiles | ForEach-Object { "alias\$_" }) + 'release-notes.md' | ForEach-Object { Write-Host "  $_" }
    Write-Host "In $DistDir"
    return
}

# ---------------------------------------------------------------- verify dist (publish)
Step "Verifying $DistDir for $Tag"
$infoPath = Join-Path $DistDir 'release-build.json'
if (-not (Test-Path $infoPath)) { throw "$infoPath is missing: build with this script first" }
$info = Get-Content $infoPath -Raw | ConvertFrom-Json
if ($info.dryRun) { throw 'dist was built with -DryRun; build it again for release' }
if ($info.commit -ne $commit -or $info.version -ne $version) { throw "dist was built from $($info.commit) ($($info.version)), not $Tag ($commit)" }

$aliasDir = Join-Path $DistDir 'alias'
$setupName = "UDM-$version-setup.exe"
$zipNames = Get-PortableZipNames $version
$zipName = $zipNames.Primary
$aliasZipName = $zipNames.Alias
# Resolve inside ONE canonical directory via the enumerated on-disk names
# (release-sidecar.ps1). The old cross-directory search trusted
# (Get-Item <queried path>).Name, which echoes the queried spelling on the
# case-insensitive disk and silently returned the caps twin for the alias.
function DistPath($name, $dir) {
    if (-not $dir) { $dir = $DistDir }
    Resolve-DistFile -Dir $dir -Name $name
}
function DistDirFor($name) {
    if ($name -ceq $aliasZipName -or $name -ceq 'udm-setup.exe') { return $aliasDir }
    return $DistDir
}
$sumsFile = Join-Path $DistDir 'SHA256SUMS.txt'
if (-not (Test-Path $sumsFile)) { throw 'SHA256SUMS.txt is missing from dist' }
$listed = @()
foreach ($line in Get-Content $sumsFile) {
    if (-not $line.Trim()) { continue }
    $hash, $name = $line -split '\s+', 2
    $p = DistPath $name (DistDirFor $name)
    if (-not $p) { throw "$name is listed in SHA256SUMS.txt but is not in dist" }
    if ((Get-FileHash $p -Algorithm SHA256).Hash.ToLower() -ne $hash.ToLower()) { throw "$name does not match SHA256SUMS.txt" }
    $listed += $name
    Write-Host "  $name OK"
}
foreach ($need in @($setupName, $zipName, $aliasZipName, 'udm-setup.exe')) {
    if ($listed -cnotcontains $need) { throw "$need is not listed in SHA256SUMS.txt" }
}
# Sigstore: the build signed the full listing under this workflow's identity (fail-closed in CI).
$bundlePath = "$sumsFile.sigstore.json"
if (-not (Test-Path $bundlePath)) { throw 'SHA256SUMS.txt.sigstore.json is missing: the hosted build must sign the listing' }
$cosign = $env:COSIGN_PATH
if (-not $cosign) { $cmd = Get-Command cosign -ErrorAction SilentlyContinue; if ($cmd) { $cosign = $cmd.Source } }
if (-not $cosign) { throw 'cosign is not available to verify the Sigstore bundle' }
Run $cosign verify-blob --bundle $bundlePath --certificate-oidc-issuer 'https://token.actions.githubusercontent.com' --certificate-identity-regexp $identityRegexp $sumsFile
Write-Host '  SHA256SUMS.txt Sigstore signature OK'
foreach ($pair in @(@($zipName, $DistDir), @($aliasZipName, $aliasDir))) {
    $z, $zDir = $pair
    $sidecarName = "$z.sha256"
    $sidecar = DistPath $sidecarName $zDir
    if (-not $sidecar) { throw "the sidecar $sidecarName is missing from dist" }
    Test-PortableSidecar -ZipPath (DistPath $z $zDir) -SidecarPath $sidecar -ExpectedName $z
    # the asset name is the versioned path the updaters fetch
    Test-VersionedSidecarLink -Link @{ direct_asset_path = "/$sidecarName" } -SidecarName "$z.sha256"
    Write-Host "  $sidecarName OK"
}
$env:CODESIGN_PROJECT_NAME = 'UDM'
$verify = Join-Path $Repo 'tools\signing\verify.ps1'
$thumb = (New-Object Security.Cryptography.X509Certificates.X509Certificate2 (Join-Path $Repo 'docs\signing\UDM-codesign.cer')).Thumbprint.ToUpperInvariant()
& $verify -Path (DistPath $setupName $DistDir) -ExpectedThumbprint $thumb -ProjectName UDM
& $verify -Path (DistPath 'udm-setup.exe' $aliasDir) -ExpectedThumbprint $thumb -ProjectName UDM
# the alias zip is byte-identical (SHA256SUMS above), so one signature sweep covers both
$check = Join-Path $Repo "target\release-github\$Tag-zip"
Remove-Item -Recurse -Force $check -ErrorAction SilentlyContinue
Expand-Archive (DistPath $zipName $DistDir) $check -Force
$exes = @(Get-ChildItem $check -Recurse -Filter *.exe)
if (-not $exes.Count) { throw 'the portable zip carries no executables' }
foreach ($exe in $exes) { & $verify -Path $exe.FullName -ExpectedThumbprint $thumb -ProjectName UDM }
Remove-Item -Recurse -Force $check

# ---------------------------------------------------------------- GitHub release
$old = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
& gh release view $Tag --repo $GitHubRepo *> $null
$viewExit = $LASTEXITCODE
$ErrorActionPreference = $old
if ($viewExit -eq 0) { throw "GitHub release $Tag already exists in $GitHubRepo." }
$global:LASTEXITCODE = 0

Step "Creating GitHub release $Tag"
# GitHub release asset names are unique case-insensitively, so the caps zip and its lowercase
# bridge twin cannot both be assets here (same rule as tools\release-github.ps1): upload the
# caps pair; GitLab carries both spellings. SHA256SUMS.txt must list only the files this
# release carries, so the upload listing is rewritten and signed again (DEC D1).
$stage = Join-Path $Repo "target\release-github\publish-$Tag"
Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $stage | Out-Null
$skip = @('release-notes.md', 'release-build.json', 'SHA256SUMS.txt.sigstore.json', $aliasZipName, "$aliasZipName.sha256")
foreach ($f in @(Get-ChildItem $DistDir -File) + @(Get-ChildItem $aliasDir -File)) {
    if ($skip -ccontains $f.Name) { continue }
    Copy-Item $f.FullName (Join-Path $stage $f.Name)
}
$uploadNames = @(Get-ChildItem $stage -File | ForEach-Object Name)
$kept = @([IO.File]::ReadAllLines($sumsFile) | Where-Object {
    $parts = $_ -split '\s+', 2
    $parts.Count -lt 2 -or ($uploadNames -ccontains $parts[1].Trim())
})
$stageSums = Join-Path $stage 'SHA256SUMS.txt'
[IO.File]::WriteAllText($stageSums, ($kept -join "`n") + "`n", (New-Object Text.UTF8Encoding $false))
. (Join-Path $PSScriptRoot 'sign-sums.ps1')
if (-not [bool](Sign-Sha256Sums -SumsPath $stageSums | Select-Object -Last 1)) { throw 'the GitHub SHA256SUMS.txt could not be signed with Sigstore' }
$files = @(Get-ChildItem $stage -File | ForEach-Object FullName)
$notesPath = Join-Path $DistDir 'release-notes.md'
$text = [IO.File]::ReadAllText($notesPath, [Text.Encoding]::UTF8)
$pre = @(); if ($version.Contains('-')) { $pre = @('--prerelease') }
Run gh release create $Tag @files --repo $GitHubRepo --verify-tag --title "UDM $version" --notes-file $notesPath @pre

# The notes must come back byte-for-byte (the v0.2.0 notes were garbled by a codepage decode).
Step 'Verifying the published notes'
$ghToken = $env:GH_TOKEN
if (-not $ghToken) { $ghToken = (gh auth token).Trim() }
$ghResp = Invoke-WebRequest -UseBasicParsing -Headers @{ Authorization = "Bearer $ghToken"; Accept = 'application/vnd.github+json' } "https://api.github.com/repos/$GitHubRepo/releases/tags/$Tag"
$ghBody = ([Text.Encoding]::UTF8.GetString($ghResp.RawContentStream.ToArray()) | ConvertFrom-Json).body
if ($ghBody.TrimEnd() -cne $text.TrimEnd()) { throw 'The stored GitHub release notes differ from the composed notes (encoding corruption in the publish chain).' }
Write-Host 'Stored notes match the composed notes exactly.'
Write-Host "Done: https://github.com/$GitHubRepo/releases/tag/$Tag"
