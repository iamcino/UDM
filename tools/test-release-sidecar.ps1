# Offline checks for the portable-zip sidecars. No network, no publish.
# SPDX-License-Identifier: MIT OR Apache-2.0
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2

. (Join-Path $PSScriptRoot 'release-sidecar.ps1')

$dir = Join-Path ([IO.Path]::GetTempPath()) ("udm-sidecar-test-" + [guid]::NewGuid().ToString('n'))
New-Item -ItemType Directory -Force $dir | Out-Null
try {
    # caps primary and lowercase alias, each in its own folder: the Windows temp
    # disk is case-insensitive, so the two spellings cannot share one directory.
    foreach ($pair in @(@('caps', 'UDM-9.9.9-portable.zip'), @('alias', 'udm-9.9.9-portable.zip'))) {
        $sub = Join-Path $dir $pair[0]
        New-Item -ItemType Directory -Force $sub | Out-Null
        $zipName = $pair[1]
        $zip = Join-Path $sub $zipName
        [IO.File]::WriteAllBytes($zip, [byte[]](1, 2, 3, 4, 5))
        $sidecar = New-PortableSidecar -ZipPath $zip -OutDir $sub
        if ((Split-Path $sidecar -Leaf) -cne "$zipName.sha256") { throw "sidecar name is not the versioned zip name" }
        Test-PortableSidecar -ZipPath $zip -SidecarPath $sidecar -ExpectedName $zipName
        $text = [IO.File]::ReadAllText($sidecar)
        if (-not $text.StartsWith((Get-FileHash $zip -Algorithm SHA256).Hash.ToLower())) {
            throw "sidecar does not start with the zip digest"
        }
        if ($text.Substring(64).Trim() -cne $zipName) { throw "sidecar name line does not name $zipName" }

        $digit = if ($text[0] -eq '0') { '1' } else { '0' }
        $broken = $digit + $text.Substring(1)
        [IO.File]::WriteAllText($sidecar, $broken)
        $failed = $false
        try { Test-PortableSidecar -ZipPath $zip -SidecarPath $sidecar -ExpectedName $zipName }
        catch { $failed = $_.Exception.Message -like '*does not match*' }
        if (-not $failed) { throw "a mismatched sidecar was accepted" }

        # wrong-twin negative (the run 48245307466 failure shape): the hash is
        # CORRECT for this zip, but the name line names the other twin. The
        # hash check alone cannot tell the byte-identical twins apart; the
        # name-line check inside Test-PortableSidecar must reject it.
        $twin = if ($zipName -ceq 'UDM-9.9.9-portable.zip') { 'udm-9.9.9-portable.zip' } else { 'UDM-9.9.9-portable.zip' }
        $hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
        [IO.File]::WriteAllText($sidecar, "$hash  $twin`n")
        $failed = $false
        try { Test-PortableSidecar -ZipPath $zip -SidecarPath $sidecar -ExpectedName $zipName }
        catch { $failed = $_.Exception.Message -like "*does not name $zipName*" }
        if (-not $failed) { throw "a sidecar naming the twin $twin was accepted for $zipName" }
    }

    # Canonical names come from the one definition.
    $names = Get-PortableZipNames '9.9.9'
    if ($names.Primary -cne 'UDM-9.9.9-portable.zip') { throw "canonical primary name drifted: $($names.Primary)" }
    if ($names.Alias -cne 'udm-9.9.9-portable.zip') { throw "canonical alias name drifted: $($names.Alias)" }

    # Resolve-DistFile against a dist-shaped tree (caps in root, alias in
    # alias\): each name resolves to its OWN directory's file, and a
    # cross-case query against the wrong directory returns nothing instead
    # of the twin - the exact trap the old DistPath fell into.
    $tree = Join-Path $dir 'tree'
    $treeAlias = Join-Path $tree 'alias'
    New-Item -ItemType Directory -Force $treeAlias | Out-Null
    [IO.File]::WriteAllText((Join-Path $tree 'UDM-9.9.9-portable.zip.sha256'), "caps")
    [IO.File]::WriteAllText((Join-Path $treeAlias 'udm-9.9.9-portable.zip.sha256'), "alias")
    if ((Resolve-DistFile -Dir $tree -Name 'UDM-9.9.9-portable.zip.sha256') -cne (Join-Path $tree 'UDM-9.9.9-portable.zip.sha256')) { throw "Resolve-DistFile missed the caps sidecar in its own directory" }
    if ((Resolve-DistFile -Dir $treeAlias -Name 'udm-9.9.9-portable.zip.sha256') -cne (Join-Path $treeAlias 'udm-9.9.9-portable.zip.sha256')) { throw "Resolve-DistFile missed the alias sidecar in its own directory" }
    if ($null -ne (Resolve-DistFile -Dir $tree -Name 'udm-9.9.9-portable.zip.sha256')) { throw "Resolve-DistFile returned the caps twin for a lowercase query" }
    if ($null -ne (Resolve-DistFile -Dir $treeAlias -Name 'UDM-9.9.9-portable.zip.sha256')) { throw "Resolve-DistFile returned the alias twin for a caps query" }

    # The GitHub release identity the mirror verifies: exact tag ref only.
    $idRe = Get-GitHubReleaseIdentityRegexp -GitHubRepo 'iamcino/udm' -Tag 'v9.9.9'
    $san = 'https://github.com/iamcino/UDM/.github/workflows/release.yml@refs/tags/v9.9.9'
    if ($san -notmatch $idRe) { throw "the mirror identity rejects the real signer SAN for its own tag" }
    if ('https://github.com/iamcino/UDM/.github/workflows/release.yml@refs/heads/main' -match $idRe) { throw "the mirror identity accepts a branch-dispatched signer (the 18789963637 defect, inverted)" }
    if ('https://github.com/iamcino/UDM/.github/workflows/release.yml@refs/tags/v9.9.10' -match $idRe) { throw "the mirror identity accepts a bundle signed for a different tag" }
    if ('https://github.com/iamcino/UDM/.github/workflows/ci.yml@refs/tags/v9.9.9' -match $idRe) { throw "the mirror identity accepts a different workflow's signer" }
    $mirror = Get-Content (Join-Path $PSScriptRoot 'release-gitlab-mirror.ps1') -Raw
    if ($mirror -notmatch 'Get-GitHubReleaseIdentityRegexp') { throw "the mirror does not take its signer identity from the shared constructor" }
    if ($mirror -match 'refs/heads/main') { throw "the mirror still pins a branch dispatch ref" }

    $name = 'UDM-9.9.9-portable.zip.sha256'
    Test-VersionedSidecarLink -Link @{ direct_asset_path = "/$name" } -SidecarName $name
    Test-VersionedSidecarLink -Link @{
        direct_asset_url = "https://gitlab.com/cino-group/udm/-/releases/v9.9.9/downloads/$name"
    } -SidecarName $name
    $aliasName = 'udm-9.9.9-portable.zip.sha256'
    Test-VersionedSidecarLink -Link @{ direct_asset_path = "/$aliasName" } -SidecarName $aliasName
    foreach ($short in @('/udm-setup.exe', '/UDM-setup.exe')) {
        $shortened = $false
        try {
            Test-VersionedSidecarLink -Link @{ direct_asset_path = $short } -SidecarName $name
        }
        catch { $shortened = $_.Exception.Message -like '*not the versioned path*' }
        if (-not $shortened) { throw "a shortened GitLab path was accepted: $short" }
    }

    $gitlab = Get-Content (Join-Path $PSScriptRoot 'release-gitlab.ps1') -Raw
    if ($gitlab -notmatch 'SHA256SUMS\.txt') { throw "SHA256SUMS.txt is no longer published" }
    # Since the shared-core refactor (b447899) the GitLab release generates
    # its sidecars inside release-core.ps1, which release-gitlab.ps1
    # dot-sources; check the generator where it actually lives.
    $core = Get-Content (Join-Path $PSScriptRoot 'release-core.ps1') -Raw
    if ($core -notmatch 'New-PortableSidecar') { throw "the GitLab release does not generate the sidecar" }
    if ($gitlab -cnotmatch 'UDM-setup\.exe') { throw "the GitLab release lost the UDM-setup.exe permalink" }
    if ($gitlab -cnotmatch 'udm-setup\.exe') { throw "the GitLab release lost the udm-setup.exe alias link" }
    # The alias zip itself is produced by the shared core under the
    # canonical name (pinned by the Get-PortableZipNames case above); the
    # GitLab release ships every alias file the core hands it.
    if ($gitlab -notmatch 'AliasFiles') { throw "the GitLab release lost the lowercase alias zip" }
    if ($core -notmatch 'Get-PortableZipNames') { throw "the producer does not take the zip names from the canonical definition" }
    $build = Get-Content (Join-Path $PSScriptRoot 'release-github-build.ps1') -Raw
    if ($build -notmatch 'Get-PortableZipNames') { throw "the verifier does not take the zip names from the canonical definition" }
    if ($build -notmatch 'Resolve-DistFile') { throw "the verifier does not resolve dist files through Resolve-DistFile" }
    $github = Get-Content (Join-Path $PSScriptRoot 'release-github.ps1') -Raw
    if ($github -notmatch 'Test-PortableSidecar') { throw "the GitHub mirror does not verify the sidecar" }
    if ($github -notmatch 'Test-VersionedSidecarLink') { throw "the GitHub mirror does not check the versioned path" }
    if ($github -cnotmatch 'UDM-') { throw "the GitHub mirror does not require the caps primary zip" }
    Write-Host "sidecar rules ok"
}
finally {
    Remove-Item -Recurse -Force $dir -ErrorAction SilentlyContinue
}
