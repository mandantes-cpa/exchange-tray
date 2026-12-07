<#
.SYNOPSIS
    Assert that release files carry the Authenticode signature Windows will accept.

.DESCRIPTION
    Fails (exit 1) unless every file is signed, the signature is Valid per Windows, it is
    timestamped, and -- when -ExpectPublisher is given -- it names the publisher you expect.
    That is the check CI runs on the artifacts it is about to publish and again on what the
    release actually serves.

    -AllowUnsigned turns "not signed" into a visible warning instead of a failure. It exists
    for a repository that has no certificate yet: the run then says plainly that Windows
    will call the publisher unknown, instead of pretending the files are signed.

.PARAMETER Path
    Files, or directories (expanded to their .exe and .msi files).

.EXAMPLE
    ./installer/verify-signature.ps1 -Path target/dist/exchange-tray.exe,target/dist/ExchangeTray-0.1.0-x64.msi -ExpectPublisher mandantes-cpa

.EXAMPLE
    # before a certificate exists: report, do not fail
    ./installer/verify-signature.ps1 -Path target/dist -AllowUnsigned
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true, Position = 0)]
    [string[]] $Path,

    [string] $ExpectPublisher,

    [switch] $AllowUnsigned,

    [switch] $AllowUntrustedTestCert,

    [switch] $AllowMissingTimestamp
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

. (Join-Path $PSScriptRoot 'signature.ps1')

$arguments = @{
    Path                  = $Path
    AllowUnsigned         = $AllowUnsigned
    AllowUntrustedTestCert = $AllowUntrustedTestCert
    AllowMissingTimestamp = $AllowMissingTimestamp
}
if ($ExpectPublisher) { $arguments.ExpectPublisher = $ExpectPublisher }

try {
    $report = Assert-Signed @arguments
}
catch {
    # Plain stderr, not Write-Error: CI logs read as a failure, not a stack trace.
    [Console]::Error.WriteLine($_.Exception.Message)
    exit 1
}

if ($AllowUnsigned -and ($report | Where-Object { $_.Status -eq 'NotSigned' })) {
    Write-Warning ('Not signed: Windows will show "Unknown publisher" for these files. ' +
        'See README -> Signing for the certificate that fixes it.')
}

Write-Host "$($report.Count) file(s) checked."
exit 0
