<#
.SYNOPSIS
    Read Authenticode signatures and decide whether a release may ship them.

.DESCRIPTION
    The one implementation behind verify-signature.ps1 (the command humans and CI run) and
    sign.ps1 (which proves its own output). It answers a single question per file: would
    Windows accept this? `Get-AuthenticodeSignature` is the arbiter -- the same API UAC and
    Explorer use -- so a certificate Windows does not trust fails here exactly as it fails
    on the user's machine.

    Dot-source it, then call Assert-Signed or Get-SignatureReport. It throws instead of
    exiting, so a caller can expect a failure (the signing self-test does) without killing
    the calling process.
#>

# Authenticode verification has one failure mode that is not a bad signature: a throwaway
# certificate, whose chain ends in a root nobody trusts. That is the only reason the
# self-test's own signature is allowed through.
$script:UntrustedRoot = '*not trusted by the trust provider*'

<#
.SYNOPSIS
    One row per file: what Windows says about its signature.

.PARAMETER Path
    Files, or directories (expanded to their .exe and .msi files).
#>
function Get-SignatureReport {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory = $true)]
        [string[]] $Path
    )

    $files = @()
    foreach ($entry in $Path) {
        if (Test-Path -LiteralPath $entry -PathType Container) {
            $files += Get-ChildItem -LiteralPath $entry -File |
                Where-Object { $_.Extension -in '.exe', '.msi' }
        }
        elseif (Test-Path -LiteralPath $entry -PathType Leaf) {
            $files += Get-Item -LiteralPath $entry
        }
        else {
            throw "Not found: $entry"
        }
    }
    if (-not $files) {
        throw "No .exe or .msi files to check in: $($Path -join ', ')"
    }

    foreach ($file in $files) {
        $signature = Get-AuthenticodeSignature -FilePath $file.FullName
        $signer = $signature.SignerCertificate
        [pscustomobject]@{
            File        = $file.Name
            Status      = $signature.Status
            Publisher   = if ($signer) { Get-CertificateName $signer.Subject } else { '' }
            Subject     = if ($signer) { $signer.Subject } else { '' }
            Expires     = if ($signer) { $signer.NotAfter } else { $null }
            Timestamped = [bool]$signature.TimeStamperCertificate
            Message     = $signature.StatusMessage
            Path        = $file.FullName
        }
    }
}

<#
.SYNOPSIS
    Throw unless every file carries a signature Windows accepts.

.PARAMETER AllowUnsigned
    Report unsigned files rather than failing: the honest state of a repository that has no
    certificate yet, where the caller decides whether to publish anyway.

.PARAMETER AllowUntrustedTestCert
    Accept a signature whose only defect is an unknown root. Only the signing self-test
    passes this, and never for a release.

.PARAMETER ExpectPublisher
    A string the signer's subject must contain, e.g. `mandantes-cpa`. Without it, any
    trusted certificate would satisfy the check, including one that is not yours.

.PARAMETER AllowMissingTimestamp
    Timestamps are required by default: a signature stops validating when the certificate
    expires, and a timestamp is what keeps an old release installable.
#>
function Assert-Signed {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory = $true)]
        [string[]] $Path,

        [string] $ExpectPublisher,

        [switch] $AllowUnsigned,

        [switch] $AllowUntrustedTestCert,

        [switch] $AllowMissingTimestamp
    )

    $problems = @()
    $report = @()

    foreach ($row in Get-SignatureReport -Path $Path) {
        $problem = $null
        $note = ''

        switch ($row.Status) {
            'Valid' {
                # Windows accepts it: nothing more to ask of the chain.
            }
            'NotSigned' {
                if (-not $AllowUnsigned) {
                    $problem = 'is not signed'
                }
                else {
                    $note = 'not signed'
                }
            }
            'UnknownError' {
                if ($AllowUntrustedTestCert -and $row.Timestamped -and
                    $row.Message -like $script:UntrustedRoot) {
                    $note = 'signed with a throwaway certificate (chain untrusted, as expected)'
                }
                else {
                    $problem = "is signed with a certificate Windows does not trust: $($row.Message)"
                }
            }
            default {
                # HashMismatch, NotTrusted, Incompatible: the file changed, or the signature
                # or its certificate is not usable. Either way, not shippable.
                $problem = "has an unusable signature ($($row.Status)): $($row.Message)"
            }
        }

        if (-not $problem -and $row.Status -ne 'NotSigned' -and -not $row.Timestamped -and
            -not $AllowMissingTimestamp) {
            $problem = 'has no timestamp; the signature would expire with the certificate'
        }

        if (-not $problem -and $row.Status -ne 'NotSigned' -and $row.Expires -and
            $row.Expires -lt (Get-Date)) {
            $problem = "was signed with a certificate that expired on $($row.Expires.ToString('yyyy-MM-dd')) and carries no usable timestamp"
        }

        if (-not $problem -and $row.Status -ne 'NotSigned' -and $ExpectPublisher -and
            $row.Subject -notlike "*$ExpectPublisher*") {
            $problem = "is signed by '$($row.Subject)', which does not name '$ExpectPublisher'"
        }

        $row | Add-Member -NotePropertyName Note -NotePropertyValue $note -Force
        $report += $row
        if ($problem) {
            $problems += "$($row.File) $problem"
        }
    }

    Write-Host ''
    $report | Select-Object File, Status, Publisher, Timestamped, Note |
        Format-Table -AutoSize | Out-String | Write-Host

    if ($problems) {
        throw ("Signatures are not shippable:`n  " + ($problems -join "`n  "))
    }

    $report
}

# "CN=mandantes-cpa, O=mandantes-cpa, C=PH" -> "mandantes-cpa", for a readable table.
function Get-CertificateName {
    param([Parameter(Mandatory = $true)] [string] $Subject)

    $match = [regex]::Match($Subject, 'CN=([^,]+)')
    if ($match.Success) { $match.Groups[1].Value.Trim('"') } else { $Subject }
}
