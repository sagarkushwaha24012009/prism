param(
    [switch]$PreserveConfig = $true
)

$ErrorActionPreference = "SilentlyContinue"
$InstallDir = Split-Path -Parent $MyInvocation.MyCommand.Path

Write-Host "Uninstalling PRISM Crystal Glass Desktop..."
Get-Process -Name "PRISM", "PRISM.Runtime", "PRISM.Media" | Stop-Process -Force
Start-Sleep -Milliseconds 400

Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "PRISMRuntime"
Remove-Item -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\PRISMDesktop" -Recurse -Force
Remove-Item "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\PRISM.lnk" -Force
Remove-Item "$([Environment]::GetFolderPath('Desktop'))\PRISM.lnk" -Force

if (-not $PreserveConfig) {
    Remove-Item "$env:LOCALAPPDATA\PRISM" -Recurse -Force
}

Remove-Item (Join-Path $InstallDir "PRISM.exe") -Force
Remove-Item (Join-Path $InstallDir "PRISM.Runtime.exe") -Force
Remove-Item (Join-Path $InstallDir "PRISM.Media.exe") -Force
Remove-Item (Join-Path $InstallDir "prism.ico") -Force
Remove-Item (Join-Path $InstallDir "config") -Recurse -Force

Write-Host "PRISM uninstalled cleanly. User configuration preserved: $PreserveConfig"
