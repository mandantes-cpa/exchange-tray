<#
.SYNOPSIS
    Sign Exchange Tray's exe and MSI with Authenticode, then prove the result.

.DESCRIPTION
    Signs with a certificate from Cert:\CurrentUser\My (-Thumbprint) or a PFX (-PfxPath):
    SHA-256, and a timestamp so the signature outlives the certificate. Then hands the files
    to signature.ps1 -- the same check verify-signature.ps1 and CI run -- and fails unless
    Windows reports Valid. A certificate Windows does not trust is an error here, not a
    warning: it produces exactly the "Unknown publisher" prompt signing is meant to remove.

    -SelfTest tests the pipeline without buying a certificate. It mints a throwaway
    code-signing certificate, signs copies of the built files, checks the signature is
    present and timestamped, changes one byte of code and requires the same check to reject
    it, then deletes the certificate and the copies. A self-signed certificate never helps a
    release -- its chain is unknown on every other machine -- so the script uses one for
    nothing but this test.

    Uses Set-AuthenticodeSignature / Get-AuthenticodeSignature, so no Windows SDK or
    signtool install is required.

.PARAMETER Path
    Files to sign. Defaults to the artifacts of the last build for -SelfTest.

.PARAMETER ExpectPublisher
    A string the signer's subject must contain (e.g. `mandantes-cpa`). Without it, any
    trusted certificate passes, including one that is not yours.

.EXAMPLE
    # certificate already in Cert:\CurrentUser\My
    ./installer/sign.ps1 -Path target/dist/exchange-tray.exe,target/dist/ExchangeTray-0.1.0-x64.msi -Thumbprint 0A1B2C...

.EXAMPLE
    # PFX file, never committed
    ./installer/sign.ps1 -Path target/dist/ExchangeTray-0.1.0-x64.msi -PfxPath ~/secrets/mandantes.pfx

.EXAMPLE
    # prove signing, timestamping and verification work, with no certificate
    ./installer/sign.ps1 -SelfTest
#>
[CmdletBinding(DefaultParameterSetName = 'Thumbprint')]
param(
    [Parameter(Mandatory = $true, ParameterSetName = 'Thumbprint', Position = 0)]
    [Parameter(Mandatory = $true, ParameterSetName = 'File', Position = 0)]
    [Parameter(ParameterSetName = 'SelfTest', Position = 0)]
    [string[]] $Path,

    [Parameter(Mandatory = $true, ParameterSetName = 'Thumbprint')]
    [string] $Thumbprint,

    [Parameter(Mandatory = $true, ParameterSetName = 'File')]
    [string] $PfxPath,

    [Parameter(ParameterSetName = 'File')]
    [securestring] $PfxPassword,

    [Parameter(Mandatory = $true, ParameterSetName = 'SelfTest')]
    [switch] $SelfTest,

    [string] $TimestampServer = 'http://timestamp.digicert.com',

    [string] $ExpectPublisher,

    # Only the self-test, whose certificate no trust provider knows yet.
    [switch] $AllowUntrustedTestCert
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

. (Join-Path $PSScriptRoot 'signature.ps1')

$root = Split-Path -Parent $PSScriptRoot

function Get-SigningCertificate {
    if ($PSCmdlet.ParameterSetName -eq 'Thumbprint') {
        $found = Get-ChildItem -Path Cert:\CurrentUser\My -CodeSigningCert |
            Where-Object { $_.Thumbprint -eq $Thumbprint } |
            Select-Object -First 1
        if (-not $found) {
            throw "No code-signing certificate with thumbprint $Thumbprint in Cert:\CurrentUser\My."
        }
        return $found
    }

    if (-not $PfxPassword) {
        $PfxPassword = Read-Host -AsSecureString "Password for $PfxPath"
    }
    return Get-PfxCertificate -FilePath $PfxPath -Password $PfxPassword
}

function Invoke-Signing {
    param(
        [Parameter(Mandatory = $true)] $Certificate,
        [Parameter(Mandatory = $true)] [string[]] $Files
    )

    if (-not $Certificate.HasPrivateKey) {
        throw "Certificate $($Certificate.Subject) has no private key; cannot sign."
    }

    foreach ($file in $Files) {
        if (-not (Test-Path -LiteralPath $file)) {
            throw "Not found: $file"
        }
        Write-Host "signing $file"
        $result = Set-AuthenticodeSignature `
            -FilePath $file `
            -Certificate $Certificate `
            -HashAlgorithm SHA256 `
            -TimestampServer $TimestampServer

        if ($result.Status -eq 'NotSigned') {
            throw "Signing $file produced no signature: $($result.StatusMessage)"
        }
        $stamped = if ($result.TimeStamperCertificate) { ', timestamped' } else { '' }
        Write-Host ("  {0}{1}" -f $result.Status, $stamped)
    }
}

function Get-BuiltArtifacts {
    if ($Path) { return $Path }

    $exe = Join-Path $root 'target\dist\exchange-tray.exe'
    $msi = Get-ChildItem -Path (Join-Path $root 'target\dist\ExchangeTray-*-x64.msi') -File `
        -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not (Test-Path -LiteralPath $exe) -or -not $msi) {
        throw 'Nothing built to test: run installer/build.ps1 first, or pass -Path.'
    }
    return @($exe, $msi.FullName)
}

if ($SelfTest) {
    $files = Get-BuiltArtifacts
    $temp = Join-Path ([IO.Path]::GetTempPath()) ('exchange-tray-signing-selftest-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $temp | Out-Null
    $certificate = $null

    try {
        Write-Host '== signing self-test: throwaway certificate, copies of the built files'
        $certificate = New-SelfSignedCertificate `
            -Type CodeSigningCert `
            -Subject 'CN=Exchange Tray signing self-test' `
            -KeyUsage DigitalSignature `
            -KeyAlgorithm RSA `
            -KeyLength 2048 `
            -KeyExportPolicy Exportable `
            -NotAfter (Get-Date).AddDays(1) `
            -CertStoreLocation Cert:\CurrentUser\My

        $copies = foreach ($file in $files) {
            $copy = Join-Path $temp (Split-Path -Leaf $file)
            Copy-Item -LiteralPath $file -Destination $copy
            $copy
        }

        Invoke-Signing -Certificate $certificate -Files $copies
        $report = Assert-Signed -Path $copies -AllowUntrustedTestCert -ExpectPublisher 'Exchange Tray signing self-test'
        if (-not ($report | Where-Object { $_.Timestamped })) {
            throw 'A signature came back without a timestamp.'
        }

        # A check that cannot fail proves nothing: change one byte of code and require a refusal.
        $changed = $copies | Where-Object { $_ -like '*.exe' } | Select-Object -First 1
        $bytes = [IO.File]::ReadAllBytes($changed)
        $at = [int]($bytes.Length / 2)
        $bytes[$at] = $bytes[$at] -bxor 0xFF
        [IO.File]::WriteAllBytes($changed, $bytes)

        $rejected = $false
        try {
            Assert-Signed -Path @($changed) -AllowUntrustedTestCert | Out-Null
        }
        catch {
            $rejected = $true
            Write-Host "  a changed file is rejected: $($_.Exception.Message)"
        }
        if (-not $rejected) {
            throw 'A file changed after signing still passed verification.'
        }

        Write-Host ''
        Write-Host 'self-test passed: signing, timestamping and verification work, and a changed file is caught.'
        Write-Host 'What it cannot show is Windows calling the publisher known: that needs a certificate from a public CA.'
    }
    finally {
        if ($certificate) {
            Remove-Item -LiteralPath ('Cert:\CurrentUser\My\' + $certificate.Thumbprint) `
                -Force -ErrorAction SilentlyContinue
        }
        Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue
    }

    return
}

$certificate = Get-SigningCertificate
Invoke-Signing -Certificate $certificate -Files $Path

$check = @{ Path = $Path; AllowUntrustedTestCert = $AllowUntrustedTestCert }
if ($ExpectPublisher) { $check.ExpectPublisher = $ExpectPublisher }
Assert-Signed @check | Out-Host

Write-Host 'all signatures valid'
