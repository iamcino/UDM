# Shared build/sign/package core for the UDM release scripts.
#
# Dot-sourced by tools\release-gitlab.ps1 (GitLab release, self-hosted runner or a developer
# machine) and tools\release-github-build.ps1 (GitHub hosted release build). Both hosts ship
# the same artifact set, built by exactly this code:
#   - private-document tripwire over the release commit
#   - clean temporary worktree build (packaging\windows\build.ps1), signing against the pinned
#     certificate (docs\signing\UDM-codesign.cer), signature check on UDM.exe, UDM-cli.exe,
#     UDM-host.exe, the installer and every exe inside the portable zip
#   - installer + portable zip + extension zips + LICENSE, lowercase alias zip/installer,
#     SHA256SUMS.txt, portable-zip .sha256 sidecars, Sigstore bundle (tools\sign-sums.ps1,
#     fail-closed in CI), release notes from the CHANGELOG "## <version>" section
# Publishing is host-specific and stays in the calling script.
# SPDX-License-Identifier: MIT OR Apache-2.0

. (Join-Path $PSScriptRoot 'release-sidecar.ps1')

function Step($text) { Write-Host "`n== $text" -ForegroundColor Cyan }
function Quiet { $old = $ErrorActionPreference; $ErrorActionPreference = 'Continue'; try { & $args[0] @($args | Select-Object -Skip 1) 2>&1 | Out-Null } finally { $ErrorActionPreference = $old } }
function Run($exe) {
    $old = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    try { & $exe @args } finally { $ErrorActionPreference = $old }
    if ($LASTEXITCODE -ne 0) { throw "$exe failed with exit code $LASTEXITCODE" }
}
function Unprotect($secure) {
    [Runtime.InteropServices.Marshal]::PtrToStringBSTR([Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure))
}

# the same net as tools\publish-gitlab-snapshot.ps1 uses over the public tree
$script:UdmPrivateDocs = '(?i)(^|/)(AGENTS?\.md|AGENT_START_HERE\.md|note_for_agents?\.md|dev-log\.md|PRIVATE_DOCS[^/]*)$|^review-artifacts/|(^|/)\.env(\.|$)|\.(pfx|p12|pem|key|redb)$|(^|/)\.signing/'

# Resolves -Ref, refuses a tree with private documents, reads the workspace version.
function Get-UdmReleaseSource {
    param(
        [Parameter(Mandatory)][string]$Repo,
        [Parameter(Mandatory)][string]$Ref,
        [string]$LeakHint = 'Release from the GitLab clone, after tools\publish-gitlab-snapshot.ps1.'
    )
    $commit = (git -C $Repo rev-parse --verify "$Ref^{commit}")
    if ($LASTEXITCODE -ne 0 -or -not $commit) { throw "Unknown ref $Ref" }
    $commit = $commit.Trim()
    $leak = @(git -C $Repo ls-tree -r --name-only $commit | Where-Object { $_ -match $script:UdmPrivateDocs })
    if ($leak.Count) {
        throw "$Ref contains private documents ($($leak[0]), ...). $LeakHint"
    }
    $cargo = (git -C $Repo show "${commit}:Cargo.toml") -join "`n"
    if ($cargo -notmatch '(?ms)^\[workspace\.package\].*?^version\s*=\s*"([^"]+)"') { throw 'No workspace version in Cargo.toml' }
    $version = $Matches[1]
    [pscustomobject]@{ Commit = $commit; Version = $version; Tag = "v$version" }
}

# Builds, signs and packages $Commit in a clean worktree. The finished release set is moved to
# $OutDir (replaced if present): the files to publish at the top level, the lowercase alias
# files under alias\, and release-notes.md. Returns a description of the set.
function Invoke-UdmReleaseBuild {
    param(
        [Parameter(Mandatory)][string]$Repo,
        [Parameter(Mandatory)][string]$Ref,
        [Parameter(Mandatory)][string]$Commit,
        [Parameter(Mandatory)][string]$Version,
        # worktree parent under <repo>\target, for example release-gitlab
        [Parameter(Mandatory)][string]$WorkName,
        [Parameter(Mandatory)][string]$OutDir,
        # the cosign verify-blob identity flags quoted in the notes for this host
        [Parameter(Mandatory)][string]$SigstoreIdentity,
        [string]$NotesFile,
        [string]$PfxPath,
        [switch]$AllowUnsigned,
        [switch]$SkipTests,
        [switch]$DryRun
    )
    $version = $Version
    # inside the ignored target folder, not %TEMP%: antivirus locks fresh build scripts there
    $work = Join-Path $Repo "target\$WorkName\src-$($Commit.Substring(0, 8))"
    Step "Preparing a clean copy of $Ref"
    if (Test-Path $work) {
        Quiet git -C $Repo worktree remove --force $work
        Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
    }
    Run git -C $Repo worktree add --detach $work $Commit | Out-Host

    $here = Get-Location
    try {
        Set-Location $work

        # -------------------------------------------------------- notes (before the long build)
        function Get-Section($file) {
            if (-not (Test-Path $file)) { return $null }
            $section = @(); $found = $false
            foreach ($line in Get-Content $file -Encoding utf8) {
                if ($line.StartsWith('## ')) {
                    if ($found) { break }
                    $found = $line -match "^## \[?v?$([regex]::Escape($version))\]?(\s|$)"
                } elseif ($found) { $section += $line }
            }
            if ($found) { return ($section -join "`n").Trim() }
            return $null
        }
        if ($NotesFile) {
            $notes = (Get-Content $NotesFile -Raw -Encoding utf8).Trim()
        } else {
            $notes = Get-Section CHANGELOG.md
            if (-not $notes) {
                if (-not $DryRun) { throw "No release notes: pass -NotesFile, or add a '## $version' section to CHANGELOG.md." }
                $notes = "(dry run: no CHANGELOG.md section for $version)"
            }
            $vi = Get-Section CHANGELOG.vi.md
            if ($vi) { $notes += "`n`n## Ti$([char]0x1EBF)ng Vi$([char]0x1EC7)t`n`n$vi" }
        }

        # -------------------------------------------------------- signing key (before the long build)
        $env:CODESIGN_PROJECT_NAME = 'UDM'
        $cer = Join-Path $work 'docs\signing\UDM-codesign.cer'
        $buildArgs = @('-NoSlintCompile')
        $thumb = $null
        if ($AllowUnsigned) {
            Write-Host 'UNSIGNED release (-AllowUnsigned): only with the owner''s approval for this release' -ForegroundColor Yellow
        } else {
            if (-not (Test-Path $cer)) { throw "$Ref has no docs\signing\UDM-codesign.cer, so it cannot be signed. Publish a snapshot that has it." }
            $thumb = (New-Object Security.Cryptography.X509Certificates.X509Certificate2 $cer).Thumbprint.ToUpperInvariant()
            $buildArgs += '-Sign'
            if (Test-Path "Cert:\CurrentUser\My\$thumb") {
                Write-Host "Signing with certificate $thumb in CurrentUser\My"
            } else {
                $localPfx = Join-Path $Repo '.signing\UDM-codesign.pfx'
                if (-not $PfxPath -and (Test-Path $localPfx)) { $PfxPath = $localPfx }
                if (-not $PfxPath) { throw "No signing key: certificate $thumb is not in CurrentUser\My and no PFX was given (-PfxPath). Pass -AllowUnsigned only with the owner's approval." }
                if (-not $env:UDM_SIGN_PFX_PASSWORD) {
                    $pwFile = Join-Path $env:LOCALAPPDATA 'UDM-signing\pfx-password.clixml'
                    $securePw = if (Test-Path $pwFile) { Import-Clixml $pwFile } else { Read-Host 'PFX password' -AsSecureString }
                    $env:UDM_SIGN_PFX_PASSWORD = Unprotect $securePw
                }
                $PfxPath = (Resolve-Path $PfxPath).Path
                $buildArgs += @('-PfxPath', $PfxPath)
                Write-Host "Signing with $PfxPath (pinned $thumb)"
            }
        }

        # -------------------------------------------------------- test and build
        if (-not (Get-Command makensis -ErrorAction SilentlyContinue)) {
            $nsis = @("${env:ProgramFiles(x86)}\NSIS", "$env:ProgramFiles\NSIS") | Where-Object { Test-Path "$_\makensis.exe" } | Select-Object -First 1
            if (-not $nsis) { throw 'NSIS 3 not found. Run "winget install NSIS.NSIS" and try again.' }
            $env:Path = "$nsis;$env:Path"
        }
        if (-not $SkipTests) {
            Step 'Testing'
            Run cargo test --workspace --locked --no-default-features | Out-Host
        }
        Step 'Building and packaging (packaging\windows\build.ps1)'
        # in its own process: build.ps1 runs cargo under 'Stop', and Windows PowerShell turns cargo's
        # stderr progress into errors when the output is captured (as in CI)
        try {
            Run powershell -NoProfile -ExecutionPolicy Bypass -File .\packaging\windows\build.ps1 @buildArgs | Out-Host
        } finally {
            Remove-Item Env:\UDM_SIGN_PFX_PASSWORD -ErrorAction SilentlyContinue
        }
        $dist = Join-Path $work 'dist'
        $setup = "UDM-$version-setup.exe"
        $zip = (Get-PortableZipNames $version).Primary
        $extChrome = "udm-extension-chrome-$version.zip"
        $extFirefox = "udm-extension-firefox-$version.zip"
        foreach ($f in @($setup, $zip, $extChrome, $extFirefox)) {
            if (-not (Test-Path (Join-Path $dist $f))) { throw "build.ps1 did not produce $f" }
        }

        $out = Join-Path $work 'release-out'
        New-Item -ItemType Directory -Force $out | Out-Null
        Copy-Item (Join-Path $dist $setup), (Join-Path $dist $zip), (Join-Path $dist $extChrome), (Join-Path $dist $extFirefox), LICENSE $out
        if ($thumb) {
            Step 'Checking signatures against the pinned certificate'
            $verify = Join-Path $work 'tools\signing\verify.ps1'
            & $verify -Path (Join-Path $dist 'UDM.exe') -ExpectedThumbprint $thumb -ProjectName UDM -JsonPath (Join-Path $out 'udm-signature.json') | Out-Host
            & $verify -Path (Join-Path $dist 'UDM-cli.exe') -ExpectedThumbprint $thumb -ProjectName UDM | Out-Host
            & $verify -Path (Join-Path $dist 'UDM-host.exe') -ExpectedThumbprint $thumb -ProjectName UDM | Out-Host
            & $verify -Path (Join-Path $out $setup) -ExpectedThumbprint $thumb -ProjectName UDM -JsonPath (Join-Path $out "udm-$version-setup-signature.json") | Out-Host
            # the portable zip must carry the signed executables, not a stale copy
            $check = Join-Path $work 'zip-check'
            Expand-Archive (Join-Path $out $zip) $check -Force
            foreach ($exe in Get-ChildItem $check -Recurse -Filter *.exe) {
                & $verify -Path $exe.FullName -ExpectedThumbprint $thumb -ProjectName UDM | Out-Host
            }
            Copy-Item $cer $out
        }
        # The lowercase alias zip is staged in its own subfolder: on the case-insensitive
        # Windows disk it cannot sit next to the caps primary under a different case.
        # The shipped 0.4.0 updater fetches udm-<v>-portable.zip, so both names must ship.
        $aliasDir = Join-Path $out 'alias'
        New-Item -ItemType Directory -Force $aliasDir | Out-Null
        $aliasZip = (Get-PortableZipNames $version).Alias
        Copy-Item (Join-Path $out $zip) (Join-Path $aliasDir $aliasZip)
        # The lowercase installer permalink needs its own package file: GitLab
        # release links must have unique URLs, so a second link to the caps
        # setup URL is rejected as a duplicate. Same bytes, own name.
        $aliasSetup = 'udm-setup.exe'
        Copy-Item (Join-Path $out $setup) (Join-Path $aliasDir $aliasSetup)
        $lines = foreach ($f in @($setup, $zip, $extChrome, $extFirefox)) {
            "$((Get-FileHash (Join-Path $out $f) -Algorithm SHA256).Hash.ToLower())  $f"
        }
        $lines += "$((Get-FileHash (Join-Path $aliasDir $aliasZip) -Algorithm SHA256).Hash.ToLower())  $aliasZip"
        $lines += "$((Get-FileHash (Join-Path $aliasDir $aliasSetup) -Algorithm SHA256).Hash.ToLower())  $aliasSetup"
        [IO.File]::WriteAllText("$out\SHA256SUMS.txt", ($lines -join "`n") + "`n")
        $lines | ForEach-Object { Write-Host "  $_" }
        # The sidecars are from the final zips, after the signature check above. SHA256SUMS.txt
        # stays the manual-download listing and does not replace these files.
        . (Join-Path $PSScriptRoot 'release-sidecar.ps1')
        $sidecar = New-PortableSidecar -ZipPath (Join-Path $out $zip) -OutDir $out
        $sidecarName = Split-Path $sidecar -Leaf
        Write-Host "  $sidecarName"
        $aliasSidecar = New-PortableSidecar -ZipPath (Join-Path $aliasDir $aliasZip) -OutDir $aliasDir
        $aliasSidecarName = Split-Path $aliasSidecar -Leaf
        Write-Host "  $aliasSidecarName"

        # Sigstore keyless signature over SHA256SUMS.txt (DEC D1). In CI the identity is
        # this job's OIDC token and signing failure stops the release here, before
        # anything is uploaded. The bundle joins $out, so the upload sweep carries it.
        . (Join-Path $PSScriptRoot 'sign-sums.ps1')
        $sumsSigned = [bool](Sign-Sha256Sums -SumsPath (Join-Path $out 'SHA256SUMS.txt') | Select-Object -Last 1)

        $notes += "`n`n---`n`nRun ``$setup`` to install for all users on this machine (the default; Windows asks for administrator approval once). " +
            "To install for your own account only, run it with ``/PERUSER`` instead. Or unzip ``$zip`` and run ``UDM.exe`` (portable: data stays next to the program). Windows 11 x64. " +
            "The browser extension is inside both packages (the extension folder) and also attached below on its own (``$extChrome``, ``$extFirefox``).`n`n" +
            $(if ($thumb) {
                "Signed with the self-signed UDM code signing certificate, thumbprint ``$thumb`` (``UDM-codesign.cer`` in this release). " +
                "Windows does not know this certificate, so SmartScreen may still warn the first time. "
            } else {
                "**This release is not code signed.** Windows SmartScreen may warn the first time. "
            }) +
            "Check the files against ``SHA256SUMS.txt``." +
            $(if ($sumsSigned) { " ``SHA256SUMS.txt`` itself is signed with Sigstore (keyless): verify with ``cosign verify-blob --bundle SHA256SUMS.txt.sigstore.json $SigstoreIdentity SHA256SUMS.txt``." } else { "" }) + "`n"
        [IO.File]::WriteAllText("$out\release-notes.md", $notes, (New-Object Text.UTF8Encoding $false))

        Set-Location $here
        Remove-Item -Recurse -Force $OutDir -ErrorAction SilentlyContinue
        New-Item -ItemType Directory -Force (Split-Path $OutDir -Parent) | Out-Null
        Move-Item $out $OutDir
        [pscustomobject]@{
            OutDir           = $OutDir
            AliasDir         = (Join-Path $OutDir 'alias')
            Files            = @(Get-ChildItem $OutDir -File | Where-Object Name -ne 'release-notes.md' | ForEach-Object Name)
            AliasFiles       = @(Get-ChildItem (Join-Path $OutDir 'alias') -File | ForEach-Object Name)
            Notes            = $notes
            Thumbprint       = $thumb
            SumsSigned       = $sumsSigned
            SidecarName      = $sidecarName
            AliasSidecarName = $aliasSidecarName
        }
    }
    finally {
        Set-Location $here
        Quiet git -C $Repo worktree remove --force $work
    }
}
