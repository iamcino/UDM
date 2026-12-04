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
        Test-PortableSidecar -ZipPath $zip -SidecarPath $sidecar
        $text = [IO.File]::ReadAllText($sidecar)
        if (-not $text.StartsWith((Get-FileHash $zip -Algorithm SHA256).Hash.ToLower())) {
            throw "sidecar does not start with the zip digest"
        }
        if ($text.Substring(64).Trim() -cne $zipName) { throw "sidecar name line does not name $zipName" }

        $digit = if ($text[0] -eq '0') { '1' } else { '0' }
        $broken = $digit + $text.Substring(1)
        [IO.File]::WriteAllText($sidecar, $broken)
        $failed = $false
        try { Test-PortableSidecar -ZipPath $zip -SidecarPath $sidecar }
        catch { $failed = $_.Exception.Message -like '*does not match*' }
        if (-not $failed) { throw "a mismatched sidecar was accepted" }
    }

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
    if ($gitlab -notmatch 'New-PortableSidecar') { throw "the GitLab release does not generate the sidecar" }
    if ($gitlab -cnotmatch 'UDM-setup\.exe') { throw "the GitLab release lost the UDM-setup.exe permalink" }
    if ($gitlab -cnotmatch 'udm-setup\.exe') { throw "the GitLab release lost the udm-setup.exe alias link" }
    if ($gitlab -cnotmatch 'udm-\$version-portable\.zip') { throw "the GitLab release lost the lowercase alias zip" }
    $github = Get-Content (Join-Path $PSScriptRoot 'release-github.ps1') -Raw
    if ($github -notmatch 'Test-PortableSidecar') { throw "the GitHub mirror does not verify the sidecar" }
    if ($github -notmatch 'Test-VersionedSidecarLink') { throw "the GitHub mirror does not check the versioned path" }
    if ($github -cnotmatch 'UDM-') { throw "the GitHub mirror does not require the caps primary zip" }
    Write-Host "sidecar rules ok"
}
finally {
    Remove-Item -Recurse -Force $dir -ErrorAction SilentlyContinue
}
