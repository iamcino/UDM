# Shared sidecar rules for the GitLab and GitHub release scripts.
# The portable zip's .sha256 file is generated from the final zip, and the
# GitLab link keeps that versioned name as its direct path.
#
# The two portable zip names are defined ONCE here (Get-PortableZipNames):
# the caps primary and the lowercase bridge alias - the shipped 0.4.0 updater
# fetches the lowercase name, so both ship. Producers and verifiers take the
# names from that one definition, never from a filesystem query. On the
# case-insensitive Windows disk, (Get-Item <path>).Name echoes the QUERIED
# spelling instead of the on-disk casing, so a case guard built on it passes
# vacuously and a cross-case lookup silently reads the twin file - that is
# exactly how the v0.6.0 publish verify read the caps sidecar for the alias
# zip and threw at the name line (run 48245307466). Resolve-DistFile below
# is the only sanctioned lookup: one known directory, matched against the
# directory's enumerated on-disk names.
# SPDX-License-Identifier: MIT OR Apache-2.0

function Get-PortableZipNames {
    param([Parameter(Mandatory)][string]$Version)
    [pscustomobject]@{
        Primary = "UDM-$Version-portable.zip"
        Alias   = "udm-$Version-portable.zip"
    }
}

function Get-GitHubReleaseIdentityRegexp {
    # The exact Sigstore certificate identity a real GitHub release signs
    # under: the release workflow's OIDC SAN, anchored to THIS release's
    # tag ref. Real releases are dispatched from refs/tags/<tag> (the
    # workflow guard accepts nothing else), never from a branch - an
    # expectation pinned to refs/heads/main verifies nothing that can
    # still be produced and rejects every real release (mirror job
    # 18789963637). Exact-tag anchoring: a bundle signed for another tag
    # or another workflow does not verify.
    param(
        [Parameter(Mandatory)][string]$GitHubRepo,
        [Parameter(Mandatory)][string]$Tag
    )
    "^https://github\.com/(?i:$([regex]::Escape($GitHubRepo)))/\.github/workflows/release\.yml@refs/tags/$([regex]::Escape($Tag))$"
}

function Resolve-DistFile {
    param(
        [Parameter(Mandatory)][string]$Dir,
        [Parameter(Mandatory)][string]$Name
    )
    foreach ($f in Get-ChildItem $Dir -File) {
        if ($f.Name -ceq $Name) { return $f.FullName }
    }
    return $null
}

function New-PortableSidecar {
    param(
        [Parameter(Mandatory)][string]$ZipPath,
        [Parameter(Mandatory)][string]$OutDir
    )
    $name = Split-Path $ZipPath -Leaf
    $hash = (Get-FileHash $ZipPath -Algorithm SHA256).Hash.ToLower()
    $text = "$hash  $name`n"
    $sidecar = Join-Path $OutDir "$name.sha256"
    [IO.File]::WriteAllText($sidecar, $text)
    return $sidecar
}

function Test-PortableSidecar {
    param(
        [Parameter(Mandatory)][string]$ZipPath,
        [Parameter(Mandatory)][string]$SidecarPath,
        [Parameter(Mandatory)][string]$ExpectedName
    )
    $text = [IO.File]::ReadAllText($SidecarPath)
    if ($text.Length -lt 64 -or $text.Substring(0, 64) -notmatch '^[0-9a-fA-F]{64}$') {
        throw "sidecar does not start with 64 hex characters"
    }
    $hex = $text.Substring(0, 64).ToLower()
    $actual = (Get-FileHash $ZipPath -Algorithm SHA256).Hash.ToLower()
    if ($hex -ne $actual) { throw "the sidecar does not match the portable zip" }
    if ($text.Substring(64).Trim() -cne $ExpectedName) { throw "the sidecar name line does not name $ExpectedName" }
}

function Test-VersionedSidecarLink {
    param(
        [Parameter(Mandatory)]$Link,
        [Parameter(Mandatory)][string]$SidecarName
    )
    $path = $null
    if ($Link -is [System.Collections.IDictionary]) {
        if ($Link.Contains('direct_asset_path')) { $path = $Link['direct_asset_path'] }
        elseif ($Link.Contains('direct_asset_url')) { $path = $Link['direct_asset_url'] }
    } else {
        if ($Link.PSObject.Properties.Name -contains 'direct_asset_path' -and $Link.direct_asset_path) {
            $path = $Link.direct_asset_path
        } elseif ($Link.PSObject.Properties.Name -contains 'direct_asset_url') {
            $path = $Link.direct_asset_url
        }
    }
    if (-not $path) { throw "GitLab sidecar link has no direct path" }
    $leaf = ([string]$path).TrimEnd('/') -split '/' | Select-Object -Last 1
    if ($leaf -ne $SidecarName) {
        throw "GitLab sidecar link is not the versioned path: $path"
    }
}
