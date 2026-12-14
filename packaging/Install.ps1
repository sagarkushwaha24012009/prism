param(
    [string]$InstallDir = "$env:LOCALAPPDATA\Programs\PRISM",
    [switch]$CreateDesktopShortcut = $false,
    [switch]$StartWithWindows = $false
)

$ErrorActionPreference = "Stop"
$SourceDir = Split-Path -Parent $MyInvocation.MyCommand.Path

Write-Host "Installing PRISM Crystal Glass Desktop to $InstallDir ..."
New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
New-Item -ItemType Directory -Force -Path "$InstallDir\config" | Out-Null

# Stop running PRISM processes cleanly if upgrading
Get-Process -Name "PRISM", "PRISM.Runtime", "PRISM.Media" -ErrorAction SilentlyContinue | Stop-Process -Force

foreach ($bin in @("PRISM.exe", "PRISM.Runtime.exe", "PRISM.Media.exe", "prism.ico")) {
    $src = Join-Path $SourceDir $bin
    if (Test-Path $src) {
        Copy-Item $src -Destination (Join-Path $InstallDir $bin) -Force
    }
}
if (Test-Path (Join-Path $SourceDir "config")) {
    Copy-Item (Join-Path $SourceDir "config\*") -Destination "$InstallDir\config" -Force -Recurse
}
if (Test-Path (Join-Path $SourceDir "samples")) {
    New-Item -ItemType Directory -Force -Path "$InstallDir\samples" | Out-Null
    Copy-Item (Join-Path $SourceDir "samples\*") -Destination "$InstallDir\samples" -Force -Recurse
}
Copy-Item (Join-Path $SourceDir "Uninstall.ps1") -Destination (Join-Path $InstallDir "Uninstall.ps1") -Force

# Preserve existing user configuration in %LOCALAPPDATA%\PRISM (never overwritten)
$DataDir = "$env:LOCALAPPDATA\PRISM"
if (-not (Test-Path $DataDir)) {
    New-Item -ItemType Directory -Force -Path $DataDir | Out-Null
}

# Create Start Menu shortcut
$StartMenu = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs"
$WshShell = New-Object -ComObject WScript.Shell
$Shortcut = $WshShell.CreateShortcut("$StartMenu\PRISM.lnk")
$Shortcut.TargetPath = Join-Path $InstallDir "PRISM.exe"
$Shortcut.WorkingDirectory = $InstallDir
if (Test-Path (Join-Path $InstallDir "prism.ico")) {
    $Shortcut.IconLocation = Join-Path $InstallDir "prism.ico"
}
$Shortcut.Description = "PRISM Crystal Glass Desktop"
$Shortcut.Save()

if ($CreateDesktopShortcut) {
    $Desktop = [Environment]::GetFolderPath("Desktop")
    $DShortcut = $WshShell.CreateShortcut("$Desktop\PRISM.lnk")
    $DShortcut.TargetPath = Join-Path $InstallDir "PRISM.exe"
    $DShortcut.WorkingDirectory = $InstallDir
    if (Test-Path (Join-Path $InstallDir "prism.ico")) {
        $DShortcut.IconLocation = Join-Path $InstallDir "prism.ico"
    }
    $DShortcut.Save()
}

if ($StartWithWindows) {
    $RunKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
    Set-ItemProperty -Path $RunKey -Name "PRISMRuntime" -Value "`"$(Join-Path $InstallDir 'PRISM.Runtime.exe')`" --autostart"
}

# Register per-user Apps & Features uninstall entry (no admin privileges required)
$UninstallKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\PRISMDesktop"
New-Item -Path $UninstallKey -Force | Out-Null
Set-ItemProperty -Path $UninstallKey -Name "DisplayName" -Value "PRISM Crystal Glass Desktop"
Set-ItemProperty -Path $UninstallKey -Name "DisplayVersion" -Value "1.0.0"
Set-ItemProperty -Path $UninstallKey -Name "Publisher" -Value "PRISM Contributors"
Set-ItemProperty -Path $UninstallKey -Name "InstallLocation" -Value $InstallDir
Set-ItemProperty -Path $UninstallKey -Name "UninstallString" -Value "powershell.exe -ExecutionPolicy Bypass -File `"$(Join-Path $InstallDir 'Uninstall.ps1')`""
Set-ItemProperty -Path $UninstallKey -Name "NoModify" -Value 1 -Type DWord
Set-ItemProperty -Path $UninstallKey -Name "NoRepair" -Value 1 -Type DWord

Write-Host "PRISM installed successfully."
