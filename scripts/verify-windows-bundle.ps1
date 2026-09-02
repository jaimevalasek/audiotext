<#
.SYNOPSIS
    Verify a promoted AudioText Windows installer without installing it.

.DESCRIPTION
    Runs after scripts/build-windows.ps1 -Task bundle. It checks that the
    promoted artifact exists, is a real PE executable, matches the sha256 the
    coordinator recorded at promotion time, and carries the expected version.

    Authenticode signing is an external release requirement: this script
    reports the signature status but an unsigned installer is still a valid
    engineering output for QA. It never installs, never launches the binary and
    never deletes a previously promoted version.

.PARAMETER Version
    Version directory under artifacts/windows. Defaults to package.json version.
#>
[CmdletBinding()]
param(
    [string]$Version
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$RepoRoot    = Split-Path -Parent $PSScriptRoot
$ArtifactDir = Join-Path $RepoRoot 'artifacts\windows'

function Write-Check { param([string]$Message) Write-Host "[verify] $Message" }
function Write-Bad   { param([string]$Message) Write-Host "[verify] $Message" -ForegroundColor Red }
function Get-Sha256 {
    param([string]$Path)
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try {
        $bytes = [System.IO.File]::ReadAllBytes($Path)
        return ([System.BitConverter]::ToString($sha.ComputeHash($bytes))).Replace('-', '')
    }
    finally {
        $sha.Dispose()
    }
}

if (-not $Version) {
    $packageJson = Join-Path $RepoRoot 'package.json'
    if (-not (Test-Path $packageJson)) { throw 'package.json not found; pass -Version explicitly.' }
    $Version = (Get-Content $packageJson -Raw | ConvertFrom-Json).version
}

$target = Join-Path $ArtifactDir $Version
if (-not (Test-Path $target)) {
    Write-Bad "No promoted bundle at $target. Run: npm run build:desktop"
    exit 1
}

$installers = @(Get-ChildItem -Path $target -Filter '*-setup.exe' -File)
if ($installers.Count -eq 0) {
    Write-Bad "No *-setup.exe under $target."
    exit 1
}

$failures = 0

foreach ($installer in $installers) {
    Write-Check "artifact : $($installer.Name)"
    Write-Check "size     : $([math]::Round($installer.Length / 1MB, 2)) MiB"

    # PE header check. A truncated or partially copied installer fails here
    # before anyone tries to run it.
    $header = [System.IO.File]::ReadAllBytes($installer.FullName)[0..1]
    if ($header[0] -ne 0x4D -or $header[1] -ne 0x5A) {
        Write-Bad '  not a PE executable (missing MZ header)'
        $failures++
        continue
    }
    Write-Check '  PE header: ok'

    $recorded = "$($installer.FullName).sha256"
    if (Test-Path $recorded) {
        $expected = (Get-Content $recorded -Raw).Split(' ')[0].Trim()
        $actual   = Get-Sha256 -Path $installer.FullName
        if ($expected -ne $actual) {
            Write-Bad "  sha256 mismatch: recorded $expected, found $actual"
            $failures++
            continue
        }
        Write-Check "  sha256: matches promotion record"
    }
    else {
        Write-Bad '  no .sha256 promotion record next to the installer'
        $failures++
        continue
    }

    if ($installer.Name -notlike "*$Version*") {
        Write-Bad "  filename does not carry version $Version"
        $failures++
        continue
    }
    Write-Check "  version tag: $Version"

    try {
        $signature = Get-AuthenticodeSignature -FilePath $installer.FullName -ErrorAction Stop
    }
    catch {
        $signature = [pscustomobject]@{ Status = 'Unavailable'; SignerCertificate = $null }
    }
    if ($signature.Status -eq 'Valid') {
        Write-Check "  authenticode: valid ($($signature.SignerCertificate.Subject))"
    }
    else {
        # Expected for local engineering builds. Publication is gated
        # externally on signing and a distribution channel.
        Write-Check "  authenticode: $($signature.Status) - local build only, not publishable"
    }
}

if ($failures -gt 0) {
    Write-Bad ("{0} artifact(s) failed verification. The previously promoted version was left untouched." -f $failures)
    exit 1
}

Write-Check 'All promoted artifacts verified.'
exit 0
