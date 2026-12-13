<#
.SYNOPSIS
    Build the release executable and the Exchange Tray MSI, with checksums.

.DESCRIPTION
    One command from a clean checkout to a shippable pair:

        cargo build --release
        target/release/exchange-tray.exe      the portable app
        target/dist/ExchangeTray-<ver>-x64.msi  the installer
        target/dist/SHA256SUMS.txt            hashes of both

    WiX is pinned per project in .tools (installed on first run with the .NET SDK that
    ships the tool), so the machine's global dotnet tools are left alone.

.PARAMETER SkipBuild
    Reuse the existing target/release/exchange-tray.exe instead of running cargo.

.PARAMETER PfxPath
    Code-signing certificate to sign with (or -Thumbprint, from Cert:\CurrentUser\My).
    The exe is signed before WiX packages it, so the copy inside the MSI is signed too.

.PARAMETER ExpectPublisher
    A string the signing certificate's subject must contain, checked after signing.

.PARAMETER AllowUntrustedTestCert
    Tests only: accept the throwaway certificate from sign.ps1 -SelfTest, which no trust
    provider knows. A release build must never pass this.

.EXAMPLE
    ./installer/build.ps1
#>
[CmdletBinding()]
param(
    [switch] $SkipBuild,
    [string] $Thumbprint,
    [string] $PfxPath,
    [securestring] $PfxPassword,
    [string] $ExpectPublisher,
    [switch] $AllowUntrustedTestCert
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$root = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot 'signature.ps1')
$exe = Join-Path $root 'target\release\exchange-tray.exe'
$dist = Join-Path $root 'target\dist'

$manifest = Get-Content -LiteralPath (Join-Path $root 'Cargo.toml') -Raw
if ($manifest -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
    throw 'Could not read the version from Cargo.toml.'
}
$cargoVersion = $Matches[1]
# MSI ProductVersion is major.minor.build: strip "-beta.1" and any build metadata.
$msiVersion = ($cargoVersion -split '[-+]')[0]
if ($msiVersion -notmatch '^\d+\.\d+\.\d+$') {
    throw "MSI version must look like 1.2.3, got '$cargoVersion'."
}

if (-not $SkipBuild) {
    Write-Host '== cargo build --release'
    & cargo build --release --manifest-path (Join-Path $root 'Cargo.toml')
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE." }
}
if (-not (Test-Path -LiteralPath $exe)) {
    throw "Missing $exe. Run without -SkipBuild, or build first."
}

# The MSI embeds this exact file, so a -SkipBuild run that picks up a binary from another
# version ships it under this version's number with no other warning: that is how the 0.2.0
# settings window once went out as 0.1.0. The exe stamps its Cargo.toml version into
# itself at compile time (BUILD_STAMP in src/main.rs), so ask the payload what it is.
$payload = [System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes($exe))
$stamped = [regex]::Matches($payload, 'ExchangeTray-Version:([0-9A-Za-z.+-]+)')
if ($stamped.Count -eq 0) {
    throw "$exe carries no version stamp, so it was not built by this checkout. Run without -SkipBuild."
}
$exeVersion = $stamped[0].Groups[1].Value
if ($exeVersion -ne $cargoVersion) {
    throw "$exe was built from $exeVersion but Cargo.toml says $cargoVersion. Run without -SkipBuild so the MSI does not embed the wrong binary."
}

$sign = [bool]($Thumbprint -or $PfxPath)

# Signed before packaging, not after: the MSI embeds a copy of this file, so a signature
# applied to target/dist afterwards would leave the installed exe unsigned.
if ($sign) {
    $signArgs = @{ Path = @($exe) }
    if ($Thumbprint) { $signArgs.Thumbprint = $Thumbprint }
    if ($PfxPath) { $signArgs.PfxPath = $PfxPath }
    # Passed through so CI never blocks on the password prompt.
    if ($PfxPassword) { $signArgs.PfxPassword = $PfxPassword }
    if ($AllowUntrustedTestCert) { $signArgs.AllowUntrustedTestCert = $true }
    & (Join-Path $PSScriptRoot 'sign.ps1') @signArgs
}

# One pinned WiX for build.ps1, verify.ps1 and CI; installed into .tools on first run.
$wixInfo = & (Join-Path $PSScriptRoot 'wix.ps1')
$wix = $wixInfo.Path
$wixVersion = $wixInfo.Version

New-Item -ItemType Directory -Force -Path $dist | Out-Null
$msi = Join-Path $dist "ExchangeTray-$msiVersion-x64.msi"

Write-Host "== wix build $msiVersion"
& $wix build `
    -arch x64 `
    -b $PSScriptRoot `
    -ext "WixToolset.UI.wixext/$wixVersion" `
    -ext "WixToolset.Util.wixext/$wixVersion" `
    -d "ProductVersion=$msiVersion" `
    -d "AppExe=$exe" `
    -pdbtype none `
    -o $msi `
    (Join-Path $PSScriptRoot 'ExchangeTray.wxs')
if ($LASTEXITCODE -ne 0) { throw "wix build failed with exit code $LASTEXITCODE." }

Write-Host '== wix msi validate'
& $wix msi validate $msi
if ($LASTEXITCODE -ne 0) { throw "ICE validation failed with exit code $LASTEXITCODE." }

if ($sign) {
    $signArgs = @{ Path = @($msi) }
    if ($Thumbprint) { $signArgs.Thumbprint = $Thumbprint }
    if ($PfxPath) { $signArgs.PfxPath = $PfxPath }
    # Passed through so CI never blocks on the password prompt.
    if ($PfxPassword) { $signArgs.PfxPassword = $PfxPassword }
    if ($AllowUntrustedTestCert) { $signArgs.AllowUntrustedTestCert = $true }
    & (Join-Path $PSScriptRoot 'sign.ps1') @signArgs

    # The check a user's Windows makes: Valid, timestamped, and from our publisher.
    $check = @{ Path = @($exe, $msi) }
    if ($ExpectPublisher) { $check.ExpectPublisher = $ExpectPublisher }
    if ($AllowUntrustedTestCert) { $check.AllowUntrustedTestCert = $true }
    Assert-Signed @check | Out-Host
}

Copy-Item -LiteralPath $exe -Destination (Join-Path $dist 'exchange-tray.exe') -Force

$sums = foreach ($file in @($msi, (Join-Path $dist 'exchange-tray.exe'))) {
    $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash.ToLowerInvariant()
    "$hash *$(Split-Path -Leaf $file)"
}
$sumsPath = Join-Path $dist 'SHA256SUMS.txt'
# Joined and written without Set-Content's per-line newline, which is CRLF on Windows:
# the \r would end up inside each file name, and `sha256sum -c` on Linux and macOS then
# reports every entry as a missing file. A sums file has to be portable.
Set-Content -LiteralPath $sumsPath -Value (($sums -join "`n") + "`n") -Encoding ascii -NoNewline

Write-Host ''
Write-Host "installer : $msi"
Write-Host "portable  : $(Join-Path $dist 'exchange-tray.exe')"
Write-Host "checksums : $sumsPath"
