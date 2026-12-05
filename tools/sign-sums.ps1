# sign-sums.ps1 - Sigstore keyless signature over SHA256SUMS.txt (DEC D1, Cino 2026-12-05).
#
# Produces <SumsPath>.sigstore.json next to the listing. Keyless: no key custody - the
# signing identity is the CI job's OIDC identity (GitLab id_token or GitHub Actions
# id-token), and the signature is logged in the public Rekor transparency log.
#
# Fail-closed in CI: when a CI identity token is present, any signing failure throws and
# stops the release before upload. On a developer machine without cosign or a token the
# step warns loudly and skips, so a local DryRun still works; a real local release can
# pass -Interactive to sign through the browser OAuth flow.
#
# cosign is pinned: v3.1.6, SHA256 0a5abb35f16b18266d6f3991cb69f8933c4449c1eafb475ae57bde554b273ddf
# (cosign-windows-amd64.exe). CI installs it with that hash verified; see .gitlab-ci.yml
# and .github/workflows/release.yml.
function Sign-Sha256Sums {
    param(
        [Parameter(Mandatory = $true)][string]$SumsPath,
        [switch]$Interactive
    )
    $bundle = "$SumsPath.sigstore.json"
    $cosign = $env:COSIGN_PATH
    if (-not $cosign) {
        $cmd = Get-Command cosign -ErrorAction SilentlyContinue
        if ($cmd) { $cosign = $cmd.Source }
    }
    $inCi = [bool]$env:SIGSTORE_ID_TOKEN -or [bool]$env:ACTIONS_ID_TOKEN_REQUEST_URL
    if (-not $cosign) {
        if ($inCi) { throw 'cosign is required in CI for Sigstore signing but was not found' }
        Write-Host 'WARNING: cosign not found - SHA256SUMS.txt will ship UNSIGNED (local run only)'
        return $false
    }
    $args = @('sign-blob', '--yes', '--bundle', $bundle)
    if ($env:SIGSTORE_ID_TOKEN) { $args += @('--identity-token', $env:SIGSTORE_ID_TOKEN) }
    elseif (-not $inCi -and -not $Interactive) {
        Write-Host 'WARNING: no CI identity token - SHA256SUMS.txt will ship UNSIGNED (local run only; pass -Interactive to sign)'
        return $false
    }
    $args += $SumsPath
    & $cosign @args
    if ($LASTEXITCODE -ne 0) { throw "cosign sign-blob failed with exit code $LASTEXITCODE" }
    if (-not (Test-Path $bundle)) { throw "cosign reported success but $bundle is missing" }
    Write-Host "  signed: $(Split-Path $bundle -Leaf)"
    return $true
}
