<#
.SYNOPSIS
    Acceptance test for the installer: install, uninstall, repair and upgrade it.

.DESCRIPTION
    Run against a built MSI (installer/build.ps1) to hold the README's claims to what
    Windows and the MSI actually do.

      ./installer/verify.ps1 -Phase install     files, shortcut, uninstall entry, autostart
      ./installer/verify.ps1 -Phase uninstall   closes a running copy, removes every trace
      ./installer/verify.ps1 -Phase repair      what Repair puts back, and what it leaves
      ./installer/verify.ps1 -Phase upgrade     0.1.1 over 0.1.0, then a refused downgrade

    install leaves the product installed; uninstall leaves it removed; repair and upgrade
    expect it installed and leave it installed (upgrade ends by restoring -Msi).
#>
param(
    [ValidateSet('install', 'uninstall', 'repair', 'upgrade')]
    [string] $Phase = 'install',
    [string] $Msi
)

$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$dist = Join-Path $root 'target\dist'
if (-not $Msi) {
    $Msi = (Get-ChildItem (Join-Path $dist 'ExchangeTray-*-x64.msi') | Select-Object -First 1).FullName
}
if (-not $Msi -or -not (Test-Path -LiteralPath $Msi)) {
    throw 'No MSI found. Run installer/build.ps1 first.'
}
$version = [regex]::Match((Split-Path -Leaf $Msi), '^ExchangeTray-(.+)-x64\.msi$').Groups[1].Value
$shipped = Join-Path $dist 'exchange-tray.exe'
if (-not (Test-Path -LiteralPath $shipped)) {
    # CI downloads the artifact, which holds the build output but not build.ps1's copy.
    $shipped = Join-Path $root 'target\release\exchange-tray.exe'
}
if (-not (Test-Path -LiteralPath $shipped)) {
    throw 'No exchange-tray.exe to compare against. Run installer/build.ps1 first.'
}

$exe = Join-Path $env:LOCALAPPDATA 'Programs\Exchange Tray\exchange-tray.exe'
$dir = Join-Path $env:LOCALAPPDATA 'Programs\Exchange Tray'
$lnk = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Exchange Tray\Exchange Tray.lnk'
$lnkDir = Split-Path -Parent $lnk
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$componentKey = 'HKCU:\Software\mandantes-cpa\ExchangeTray'
$upgradeMsi = Join-Path $dist 'upgrade-next-x64.msi'

$fails = @()
function Check($name, $cond, $detail) {
    if ($cond) { Write-Host ("  PASS  {0,-48} {1}" -f $name, $detail) }
    else { Write-Host ("  FAIL  {0,-48} {1}" -f $name, $detail); $script:fails += $name }
}
function Sha($path) {
    if (-not (Test-Path -LiteralPath $path)) { return '' }
    (Get-FileHash -Algorithm SHA256 -LiteralPath $path).Hash.ToLowerInvariant()
}
function FindArp {
    foreach ($hive in 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall',
        'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall') {
        Get-ChildItem $hive -ErrorAction SilentlyContinue |
            ForEach-Object { Get-ItemProperty $_.PSPath } |
            Where-Object { $_.DisplayName -eq 'Exchange Tray' }
    }
}
function InvokeMsi($arguments, $logName) {
    $p = Start-Process msiexec.exe -ArgumentList "$arguments /qn /norestart /l*v `"$(Join-Path $dist $logName)`"" -PassThru
    if (-not $p.WaitForExit(180000)) { $p.Kill(); return -1 }
    $p.ExitCode
}
function Installed {
    $arp = FindArp
    if (-not $arp) { throw "Exchange Tray is not installed; run -Phase install first." }
    $arp | Select-Object -First 1
}
# Everything the package installs that must outlive a repair or an upgrade.
function Survivors($where, [switch] $KeepFile) {
    $arp = FindArp
    if (-not $KeepFile) {
        Check "$where file is the shipped build" ((Sha $exe) -eq (Sha $shipped)) "sha=$(Sha $exe)"
    }
    Check "$where uninstall entry" ($null -ne $arp) ($(if ($arp) { "$(($arp | Select-Object -First 1).DisplayVersion) $(($arp | Select-Object -First 1).Publisher)" } else { 'missing' }))
    Check "$where exactly one entry" (@($arp).Count -le 1) "count=$(@($arp).Count)"
    Check "$where shortcut" (Test-Path -LiteralPath $lnk) 'Start menu link'
    Check "$where HKCU key" ($null -ne (Get-ItemProperty -Path $componentKey -ErrorAction SilentlyContinue)) $componentKey
    Check "$where autostart" ((Get-ItemProperty -Path $runKey -ErrorAction SilentlyContinue).ExchangeTray -eq "`"$exe`"") 'points at installed copy'
}
function Corrupt {
    param([datetime] $Stamp = (Get-Date))
    Set-Content -LiteralPath $exe -Value 'not the shipped binary' -Encoding ascii
    (Get-Item -LiteralPath $exe).LastWriteTime = $Stamp
}

if ($Phase -eq 'install') {
    Write-Host "=== install $(Split-Path -Leaf $Msi) (non-elevated, silent)"
    $rc = InvokeMsi "/i `"$Msi`"" 'install.log'
    Check 'msiexec exit' ($rc -eq 0) "exit=$rc"

    Check 'file installed' (Test-Path -LiteralPath $exe) $exe
    if (Test-Path -LiteralPath $exe) {
        $size = (Get-Item -LiteralPath $exe).Length
        Check 'file size plausible' ($size -gt 500KB -and $size -lt 2MB) "bytes=$size"
    }

    Check 'start menu shortcut' (Test-Path -LiteralPath $lnk) $lnk
    if (Test-Path -LiteralPath $lnk) {
        $sh = (New-Object -ComObject WScript.Shell).CreateShortcut($lnk)
        Check 'shortcut target' ($sh.TargetPath -eq $exe) "target=$($sh.TargetPath)"
        Check 'shortcut has icon' ([bool]$sh.IconLocation) "icon=$($sh.IconLocation)"
    }

    $arp = FindArp
    Check 'uninstall entry' ($null -ne $arp) 'Exchange Tray listed for removal'
    if ($arp) {
        $a = $arp | Select-Object -First 1
        Check 'ARP version' ($a.DisplayVersion -eq $version) "DisplayVersion=$($a.DisplayVersion)"
        Check 'ARP publisher' ($a.Publisher -eq 'mandantes-cpa') "Publisher=$($a.Publisher)"
        Check 'ARP uninstall string' ($a.UninstallString -like '*msiexec*') "UninstallString=$($a.UninstallString)"
        Check 'ARP size' ($a.EstimatedSize -gt 0) "EstimatedSize=$($a.EstimatedSize) KB"
        Check 'ARP about link' ($a.URLInfoAbout -like '*github.com/mandantes-cpa*') "URLInfoAbout=$($a.URLInfoAbout)"
    }

    $installDir = (Get-ItemProperty -Path $componentKey -ErrorAction SilentlyContinue).InstallDir
    Check 'HKCU component keypath' ([string]$installDir.TrimEnd('\') -eq $dir) "InstallDir=$installDir"

    $runValue = (Get-ItemProperty -Path $runKey -ErrorAction SilentlyContinue).ExchangeTray
    Check 'autostart points at installed copy' ($runValue -eq "`"$exe`"") "value=$runValue"
}
elseif ($Phase -eq 'uninstall') {
    Write-Host '=== uninstall (with the widget running)'

    Start-Process -FilePath $exe | Out-Null
    Start-Sleep -Seconds 2
    Check 'widget running before uninstall' ($null -ne (Get-Process -Name 'exchange-tray' -ErrorAction SilentlyContinue)) 'process present'

    $code = (Installed).PSChildName
    Check 'product code found' ([bool]$code) "code=$code"

    $rc = InvokeMsi "/x $code" 'uninstall.log'
    Check 'msiexec exit' ($rc -eq 0) "exit=$rc"

    Start-Sleep -Seconds 2
    Check 'running copy closed' ($null -eq (Get-Process -Name 'exchange-tray' -ErrorAction SilentlyContinue)) 'no process left'
    Check 'file removed' (-not (Test-Path -LiteralPath $exe)) $exe
    Check 'install folder removed' (-not (Test-Path -LiteralPath $dir)) $dir
    Check 'shortcut removed' (-not (Test-Path -LiteralPath $lnk)) $lnk
    Check 'start menu folder removed' (-not (Test-Path -LiteralPath $lnkDir)) $lnkDir
    Check 'uninstall entry gone' ($null -eq (FindArp)) 'no ARP entry'
    Check 'HKCU key gone' ($null -eq (Get-ItemProperty -Path $componentKey -ErrorAction SilentlyContinue)) $componentKey
    Check 'autostart removed' ($null -eq (Get-ItemProperty -Path $runKey -Name 'ExchangeTray' -ErrorAction SilentlyContinue)) "$runKey\ExchangeTray"
}
elseif ($Phase -eq 'repair') {
    $code = (Installed).PSChildName
    Write-Host "=== repair the installed $version (product $code)"
    # A running exe cannot be overwritten, and Repair closes it anyway.
    Get-Process -Name 'exchange-tray' -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Seconds 1
    Check 'starts from the shipped build' ((Sha $exe) -eq (Sha $shipped)) "sha=$(Sha $exe)"

    Write-Host '  repair with nothing to fix: msiexec /f <code>'
    $before = Sha $exe
    $rc = InvokeMsi "/f $code" 'repair-none.log'
    Check 'exit' ($rc -eq 0) "exit=$rc"
    Check 'file unchanged' ((Sha $exe) -eq $before) 'same hash'
    Survivors 'after /f'

    # Windows Installer compares dates for an unversioned file, so an older copy is
    # replaced and a copy dated after the package is kept: that is the claim in the README.
    Write-Host '  repair after corrupting the exe, dated 2020: msiexec /fvomus <code>'
    Corrupt (Get-Date '2020-01-01')
    Check 'corrupted file is not the shipped build' ((Sha $exe) -ne (Sha $shipped)) 'hash differs'
    $rc = InvokeMsi "/fvomus $code" 'repair-older.log'
    Check 'exit' ($rc -eq 0) "exit=$rc"
    Check 'older copy replaced' ((Sha $exe) -eq (Sha $shipped)) "sha=$(Sha $exe)"
    Survivors 'after /fvomus'

    Write-Host '  repair after corrupting the exe, dated now: msiexec /fvomus <code>'
    Corrupt
    $rc = InvokeMsi "/fvomus $code" 'repair-newer.log'
    Check 'exit' ($rc -eq 0) "exit=$rc"
    Check 'newer copy kept' ((Sha $exe) -ne (Sha $shipped)) 'Windows Installer keeps the newer file'
    Survivors 'after /fvomus on a newer file' -KeepFile

    Write-Host '  force it: msiexec /fa <code> (reinstall all files)'
    $rc = InvokeMsi "/fa $code" 'repair-all.log'
    Check 'exit' ($rc -eq 0) "exit=$rc"
    Check 'newer copy replaced' ((Sha $exe) -eq (Sha $shipped)) "sha=$(Sha $exe)"

    Write-Host '  repair after deleting the exe: msiexec /fa <code>'
    Remove-Item -LiteralPath $exe -Force
    Check 'file deleted first' (-not (Test-Path -LiteralPath $exe)) 'gone'
    $rc = InvokeMsi "/fa $code" 'repair-missing.log'
    Check 'exit' ($rc -eq 0) "exit=$rc"
    Check 'missing file restored' ((Sha $exe) -eq (Sha $shipped)) "sha=$(Sha $exe)"
    Survivors 'after /fa on a missing file'
}
else {
    $code = (Installed).PSChildName
    Write-Host "=== in-place upgrade from the installed $version"
    Get-Process -Name 'exchange-tray' -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Seconds 1
    # The same pinned WiX build.ps1 uses, so there is one version to keep current.
    $wixInfo = & (Join-Path $PSScriptRoot 'wix.ps1')
    $wix = $wixInfo.Path
    $wixVersion = $wixInfo.Version

    # A second package at a later version, built from the same source, because an upgrade
    # is only an upgrade when the version moves. An installation of the same MSI is a
    # maintenance install and does not replace files on its own.
    Write-Host '  build a later version from the same source'
    & $wix build -arch x64 -b (Join-Path $root 'installer') `
        -ext "WixToolset.UI.wixext/$wixVersion" -ext "WixToolset.Util.wixext/$wixVersion" `
        -d "ProductVersion=99.0.0" -d "AppExe=$shipped" -pdbtype none -o $upgradeMsi `
        (Join-Path $root 'installer\ExchangeTray.wxs')
    Check 'later MSI built' (Test-Path -LiteralPath $upgradeMsi) (Split-Path -Leaf $upgradeMsi)

    try {
        Write-Host '  upgrade over the installed product'
        $rc = InvokeMsi "/i `"$upgradeMsi`"" 'upgrade.log'
        Check 'exit' ($rc -eq 0) "exit=$rc"
        $one = FindArp | Select-Object -First 1
        Check 'one uninstall entry' (@(FindArp).Count -eq 1) "count=$(@(FindArp).Count)"
        Check 'version upgraded' ($one.DisplayVersion -eq '99.0.0') "DisplayVersion=$($one.DisplayVersion)"
        Check 'old product removed' ([bool](Get-Content (Join-Path $dist 'upgrade.log') | Select-String 'RemoveExistingProducts')) 'RemoveExistingProducts ran'
        Check 'product code changed' ($one.PSChildName -ne $code) "before=$code after=$($one.PSChildName)"
        Survivors 'after the upgrade'

        Write-Host '  downgrade back to the older package must be refused'
        $rc = InvokeMsi "/i `"$Msi`"" 'downgrade.log'
        Check 'refused' ($rc -ne 0) "exit=$rc"
        Check 'says why' ([bool](Get-Content (Join-Path $dist 'downgrade.log') | Select-String 'newer version of Exchange Tray is already installed')) 'DowngradeErrorMessage shown'
        Check 'still the newer version' ((FindArp | Select-Object -First 1).DisplayVersion -eq '99.0.0') 'nothing changed'
    }
    finally {
        Write-Host '  restore the package under test'
        $rc = InvokeMsi ('/x ' + (FindArp | Select-Object -First 1).PSChildName) 'upgrade-cleanup.log'
        Check 'uninstalled the later version' ($rc -eq 0) "exit=$rc"
        $rc = InvokeMsi "/i `"$Msi`"" 'install.log'
        Check 'reinstalled the package under test' ($rc -eq 0) "exit=$rc"
        Check 'final version' ((FindArp | Select-Object -First 1).DisplayVersion -eq $version) "DisplayVersion=$((FindArp | Select-Object -First 1).DisplayVersion)"
        Remove-Item -LiteralPath $upgradeMsi -Force -ErrorAction SilentlyContinue
    }
}

Write-Host ''
if ($fails.Count -eq 0) { Write-Host "RESULT: all $Phase checks passed" }
else { Write-Host "RESULT: failed -> $($fails -join ', ')"; exit 1 }
