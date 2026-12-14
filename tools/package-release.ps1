$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$Dist = Join-Path $Root "dist"
$ReleaseDir = Join-Path $Root "target\release"

New-Item -ItemType Directory -Force -Path $Dist | Out-Null

# 1. Stage Portable Package
$PortableStage = Join-Path $Dist "PRISM-1.0.0-portable"
if (Test-Path $PortableStage) { Remove-Item $PortableStage -Recurse -Force }
New-Item -ItemType Directory -Force -Path "$PortableStage\config" | Out-Null

$binMap = @(
    @{ Src = "PRISM.exe"; Dst = "PRISM.exe" },
    @{ Src = "PRISM_Runtime.exe"; Dst = "PRISM.Runtime.exe" },
    @{ Src = "PRISM_Media.exe"; Dst = "PRISM.Media.exe" }
)
foreach ($entry in $binMap) {
    $p = Join-Path $ReleaseDir $entry.Src
    if (-not (Test-Path $p)) { throw "Missing release binary: $p" }
    Copy-Item $p -Destination (Join-Path $PortableStage $entry.Dst) -Force
}
if (Test-Path (Join-Path $Root "assets\prism.ico")) {
    Copy-Item (Join-Path $Root "assets\prism.ico") -Destination (Join-Path $PortableStage "prism.ico") -Force
}
if (Test-Path (Join-Path $Root "assets\samples")) {
    New-Item -ItemType Directory -Force -Path "$PortableStage\samples" | Out-Null
    Copy-Item (Join-Path $Root "assets\samples\*") -Destination "$PortableStage\samples" -Force
}
Copy-Item (Join-Path $Root "config\*") -Destination "$PortableStage\config" -Force -Recurse
Copy-Item (Join-Path $Root "LICENSE") -Destination (Join-Path $PortableStage "LICENSE") -Force
Copy-Item (Join-Path $Root "THIRD_PARTY_NOTICES.md") -Destination (Join-Path $PortableStage "THIRD_PARTY_NOTICES.md") -Force
"portable" | Set-Content (Join-Path $PortableStage "portable.mode") -Encoding ASCII

$PortableZip = Join-Path $Dist "PRISM-1.0.0-windows-x64-portable.zip"
if (Test-Path $PortableZip) { Remove-Item $PortableZip -Force }
Compress-Archive -Path "$PortableStage\*" -DestinationPath $PortableZip

# 2. Stage Per-User Installer Bundle (ZIP + Self-Installing Setup.cmd)
$InstStage = Join-Path $Dist "PRISM-1.0.0-installer"
if (Test-Path $InstStage) { Remove-Item $InstStage -Recurse -Force }
New-Item -ItemType Directory -Force -Path "$InstStage\config" | Out-Null
    Copy-Item (Join-Path $PortableStage "PRISM.exe") -Destination (Join-Path $InstStage "PRISM.exe") -Force
    Copy-Item (Join-Path $PortableStage "PRISM.Runtime.exe") -Destination (Join-Path $InstStage "PRISM.Runtime.exe") -Force
    Copy-Item (Join-Path $PortableStage "PRISM.Media.exe") -Destination (Join-Path $InstStage "PRISM.Media.exe") -Force
if (Test-Path (Join-Path $Root "assets\prism.ico")) {
    Copy-Item (Join-Path $Root "assets\prism.ico") -Destination (Join-Path $InstStage "prism.ico") -Force
}
if (Test-Path (Join-Path $Root "assets\samples")) {
    New-Item -ItemType Directory -Force -Path "$InstStage\samples" | Out-Null
    Copy-Item (Join-Path $Root "assets\samples\*") -Destination "$InstStage\samples" -Force
}
Copy-Item (Join-Path $Root "config\*") -Destination "$InstStage\config" -Force -Recurse
Copy-Item (Join-Path $Root "packaging\Install.ps1") -Destination (Join-Path $InstStage "Install.ps1") -Force
Copy-Item (Join-Path $Root "packaging\Uninstall.ps1") -Destination (Join-Path $InstStage "Uninstall.ps1") -Force
Copy-Item (Join-Path $Root "LICENSE") -Destination (Join-Path $InstStage "LICENSE") -Force
Copy-Item (Join-Path $Root "THIRD_PARTY_NOTICES.md") -Destination (Join-Path $InstStage "THIRD_PARTY_NOTICES.md") -Force
"@echo off`r`npowershell -NoProfile -ExecutionPolicy Bypass -File `"%~dp0Install.ps1`" %*`r`npause`r`n" | Set-Content (Join-Path $InstStage "Install.cmd") -Encoding ASCII

$InstZip = Join-Path $Dist "PRISM-1.0.0-windows-x64-installer.zip"
if (Test-Path $InstZip) { Remove-Item $InstZip -Force }
Compress-Archive -Path "$InstStage\*" -DestinationPath $InstZip

# 3. Copy standalone Setup.exe and PRISM.exe into dist\
$SetupExe = Join-Path $ReleaseDir "PRISM_Setup.exe"
$DistSetup = Join-Path $Dist "PRISM-1.0.0-Setup.exe"
if (Test-Path $SetupExe) {
    Copy-Item $SetupExe -Destination $DistSetup -Force
}
Copy-Item (Join-Path $ReleaseDir "PRISM.exe") -Destination (Join-Path $Dist "PRISM.exe") -Force

# 4. Generate SHA256SUMS.txt
$Hashes = @()
$HashTargets = @($PortableZip, $InstZip)
if (Test-Path $DistSetup) { $HashTargets += $DistSetup }
$HashTargets += (Join-Path $Dist "PRISM.exe")
foreach ($file in $HashTargets) {
    $h = (Get-FileHash $file -Algorithm SHA256).Hash.ToLowerInvariant()
    $Hashes += "$h  $(Split-Path -Leaf $file)"
}
$Hashes | Set-Content (Join-Path $Dist "SHA256SUMS.txt") -Encoding UTF8

Write-Host "Packaged PRISM release artifacts in $Dist"
