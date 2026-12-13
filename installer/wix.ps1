<#
.SYNOPSIS
    Put the pinned WiX build into .tools, once.

.DESCRIPTION
    WiX is pinned per project in `.tools` (installed on first run with the .NET SDK that
    ships the tool), so the machine's global dotnet tools are left alone. One script owns
    the version, so build.ps1, verify.ps1 and the CI job cannot drift apart.

    Writes an object with the wix.exe path and the version, for callers to use:

        $wixInfo = ./installer/wix.ps1
        & $wixInfo.Path build -ext "WixToolset.UI.wixext/$($wixInfo.Version)" ...
#>
[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$root = Split-Path -Parent $PSScriptRoot
$wixVersion = '5.0.2'
$wix = Join-Path $root '.tools\wix.exe'

if (-not (Test-Path -LiteralPath $wix)) {
    Write-Host "== installing WiX $wixVersion into .tools (per project)"
    # Host output, so a caller that captures this script's output gets only the object.
    & dotnet tool install --tool-path (Join-Path $root '.tools') wix --version $wixVersion 2>&1 |
        Write-Host
    if ($LASTEXITCODE -ne 0) { throw "Could not install WiX: exit code $LASTEXITCODE." }
}

foreach ($extension in @('WixToolset.UI.wixext', 'WixToolset.Util.wixext')) {
    & $wix extension add -g "$extension/$wixVersion" | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "Could not add WiX extension $extension." }
}

[pscustomobject]@{ Path = $wix; Version = $wixVersion }
