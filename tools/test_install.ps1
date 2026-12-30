# Compile a test-only Inno installer. Never run the installed application.
[CmdletBinding()]
param([string]$Iscc, [ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = Split-Path -Parent $PSScriptRoot
if (!$Version) {
    $Version = (Get-Item -LiteralPath "$root\dist\1.0\Pulse.exe").VersionInfo.ProductVersion
}
$priorExe = "$root\dist\1.0\previous\Pulse.exe"
$previous = if (Test-Path -LiteralPath $priorExe) { (Get-Item -LiteralPath $priorExe).VersionInfo.ProductVersion } else { $null }
if (!$Iscc) {
    $Iscc = Join-Path $root 'target\inno\ISCC.exe'
    if (!(Test-Path -LiteralPath $Iscc)) { $Iscc = (Get-Command ISCC.exe).Source }
}
$Iscc = (Resolve-Path -LiteralPath $Iscc).Path
$target = New-Item -ItemType Directory -Force -Path (Join-Path $root 'target')
if ($target.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Refusing redirected target directory' }
$work = (New-Item -ItemType Directory -Path (Join-Path $target.FullName ('install-test-' + [guid]::NewGuid().ToString('N')))).FullName
if ($work -match '[{}"]') { throw 'Unsupported Inno path' }
$inputDir = (New-Item -ItemType Directory -Path "$work\input").FullName
$appDir = "$work\app"
$marker = "$appDir\user-data.keep"
$setupScript = "$PSScriptRoot\pulse.iss"
$documents = @('LICENSE','README.md','README.ru.md','CODE_OF_CONDUCT.md','ROADMAP.md','ARCHITECTURE.md','CHANGELOG.md','CHECKS.md','CONTRIBUTING.md',
               'OPENWRT.md','SECURITY.md','TELEMETRY.md','THIRD_PARTY.md')
function Invoke-InstallTestProcess([string]$Path, [string[]]$Extra = @()) {
    if (!(Test-Path -LiteralPath $Path -PathType Leaf)) { throw "Missing $Path" }
    $process = Start-Process -FilePath $Path -WorkingDirectory $work -PassThru -Wait -WindowStyle Hidden -ArgumentList (@('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/NOICONS') + $Extra)
    if ($process.ExitCode -ne 0) { throw "Installer exit code $($process.ExitCode)" }
}
function Install-TestPackage([string]$Release, [switch]$Portable) {
    $branch = $Release.Substring(0,$Release.LastIndexOf('.'))
    $dist = "$root\dist\$branch"
    foreach ($file in ($documents + @('Pulse.exe','Pulse.ico'))) {
        $source = "$dist\$file"
        if ($Release -eq $previous -and $Release -ne $Version -and $file -eq 'Pulse.exe') {
            $source = $priorExe
        }
        Copy-Item -LiteralPath $source -Destination $inputDir -Force
    }
    if ((Get-Item -LiteralPath "$inputDir\Pulse.exe").VersionInfo.ProductVersion -ne $Release) {
        throw "Unexpected binary version for $Release"
    }
    & $Iscc /Q "/DPulseTestDir=$work" "/DPulseVersion=$Release" $setupScript
    if ($LASTEXITCODE) { throw "Test installer compilation failed ($Release)" }
    $options = @()
    if ($Portable) { $options += '/PULSELOCAL=1' }
    Invoke-InstallTestProcess "$inputDir\Pulse-$Release-Setup.exe" -Extra $options
    foreach ($file in ($documents + @('Pulse.exe'))) {
        if ((Get-FileHash -LiteralPath "$inputDir\$file").Hash -ne (Get-FileHash -LiteralPath "$appDir\$file").Hash) {
            throw "Unexpected contents for $file"
        }
    }
    if ($Portable) {
        if (Get-ChildItem -LiteralPath $appDir -Filter 'unins*') { throw 'Unexpected portable uninstaller' }
    } elseif (!(Test-Path -LiteralPath "$appDir\unins000.exe")) { throw 'Missing uninstaller' }
    Write-Output "Installed $Release and verified contents"
}
function Assert-TestData {
    if ((Get-Content -LiteralPath $marker -Raw) -ne 'preserve') { throw 'User data changed' }
}
function Uninstall-TestPackage {
    Set-Content -LiteralPath "$work\startup-test.txt" -Value 'pending' -Encoding ascii
    Invoke-InstallTestProcess "$appDir\unins000.exe"
    if ((Get-Content -LiteralPath "$work\startup-test.txt" -Raw) -ne 'ok') { throw 'Startup ownership test failed' }
    Assert-TestData
    $extra = Get-ChildItem -LiteralPath $appDir -Force | Where-Object { $_.FullName -ne $marker }
    if ($extra) { throw "Installer leftovers: $($extra.Name)" }
    Write-Output 'Uninstalled, marker retained'
}
# In test mode the setup launches only a probe, never the user's app.
$signal = "$appDir\tray-launch.txt"
$probeSource = 'fn main() {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new().create(true).append(true)
        .open("tray-launch.txt").unwrap();
    writeln!(f, "{}", std::env::args().skip(1).collect::<Vec<_>>().join(" ")).unwrap();
}'
Set-Content -LiteralPath "$inputDir\probe.rs" -Value $probeSource -Encoding ascii
& rustc "$inputDir\probe.rs" -o "$inputDir\probe.exe"
if ($LASTEXITCODE) { throw 'Launch probe compilation failed' }
function Test-TrayUpdate([switch]$Portable, [switch]$Legacy) {
    if (Test-Path -LiteralPath $signal) { throw 'Unexpected launch outside the update flow' }
    $options = @('/DIR="' + $appDir + '"')
    if ($Portable) { $options += '/PULSELOCAL=1' }
    if ($Legacy) {
        Copy-Item -LiteralPath $priorExe -Destination "$appDir\Pulse.exe" -Force
    } else {
        $options += '/PULSEUPDATE=1'
    }
    Invoke-InstallTestProcess "$inputDir\Pulse-$Version-Setup.exe" -Extra $options
    for ($i=0; $i -lt 50 -and !(Test-Path -LiteralPath $signal); $i++) {
        Start-Sleep -Milliseconds 100
    }
    if ((Get-Content -LiteralPath $signal -Raw).Trim() -ne '--tray --resume') {
        throw 'Missing or duplicate tray restart'
    }
    Remove-Item -LiteralPath $signal
    if ((Get-Item -LiteralPath "$appDir\Pulse.exe").VersionInfo.ProductVersion -ne $Version) {
        throw 'Unexpected version after restart'
    }
    Write-Output "OK tray restart portable=$Portable legacy=$Legacy"
}
Write-Output "Test workspace $work"
$hasPrevious = $previous -and ([version]$Version -gt [version]$previous)
if ($hasPrevious) { Install-TestPackage $previous } else { Install-TestPackage $Version }
Set-Content -LiteralPath $marker -Value 'preserve' -NoNewline -Encoding ascii
if (!$hasPrevious) {
    Write-Output 'No earlier build available, testing replacement of a synthetic stale file'
    Set-Content -LiteralPath "$appDir\Pulse.exe" -Value 'stale' -Encoding ascii
}
Install-TestPackage $Version
Test-TrayUpdate
if ($hasPrevious) { Test-TrayUpdate -Legacy }
if ($hasPrevious) {
    $oldSetup = Join-Path $inputDir "Pulse-$previous-Setup.exe"
    $before = (Get-FileHash -LiteralPath "$appDir\Pulse.exe").Hash
    $attempt = Start-Process -FilePath $oldSetup -WorkingDirectory $work -PassThru -Wait -WindowStyle Hidden -ArgumentList @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/NOICONS')
    if ($attempt.ExitCode -ne 7 -or (Get-FileHash -LiteralPath "$appDir\Pulse.exe").Hash -ne $before) {
        throw 'Expected PrepareToInstall to reject downgrade before replacing Pulse.exe'
    }
    Write-Output 'OK newer executable retained after denied downgrade'
}
Assert-TestData
Uninstall-TestPackage
Install-TestPackage $Version
Assert-TestData
Uninstall-TestPackage
Install-TestPackage $Version -Portable
Test-TrayUpdate -Portable
if ($hasPrevious) { Test-TrayUpdate -Portable -Legacy }
Assert-TestData
Write-Output 'OK isolated install, upgrade, removal, startup command matching and portable mode. Real login, registry, shortcuts and signing excluded.'

Set-Content -LiteralPath "$appDir\README.md" -Value 'unrelated' -NoNewline -Encoding ascii
Invoke-InstallTestProcess "$inputDir\Pulse-$Version-Setup.exe" -Extra @('/PULSELOCAL=1')
if ((Get-Content -LiteralPath "$appDir\README.md" -Raw) -ne 'unrelated') { throw 'Portable update replaced existing document' }
if (Test-Path -LiteralPath $signal) { throw 'Manual portable reinstall started Pulse' }
Write-Output 'OK portable document preservation'
