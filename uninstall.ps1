#Requires -Version 5.1
[CmdletBinding()]
param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA 'notify'),
    # Also delete the history, config and log.
    [switch]$Purge
)

$ErrorActionPreference = 'Stop'
$exe = Join-Path $InstallDir 'notify.exe'
$dataDir = Join-Path $env:USERPROFILE '.config\aea\.notify'

if (Test-Path $exe) {
    & $exe --quit
}
Get-Process notify -ErrorAction SilentlyContinue | Wait-Process -Timeout 10 -ErrorAction SilentlyContinue
Get-Process notify -ErrorAction SilentlyContinue | Stop-Process -Force -PassThru | Wait-Process -Timeout 5 -ErrorAction SilentlyContinue

Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'Notify' -ErrorAction SilentlyContinue
Remove-Item (Join-Path ([Environment]::GetFolderPath('Programs')) 'Notify.lnk') -Force -ErrorAction SilentlyContinue
Remove-Item -Force $exe -ErrorAction SilentlyContinue
# Only an empty folder goes: -InstallDir may point at a folder that holds other files.
if ((Test-Path $InstallDir) -and -not (Get-ChildItem -Force $InstallDir)) {
    Remove-Item -Force $InstallDir
}

if ($Purge) {
    Remove-Item -Recurse -Force $dataDir -ErrorAction SilentlyContinue
    Write-Host "Notify removed, with its data ($dataDir)."
} else {
    Write-Host 'Notify removed. Your history and config were kept; delete them yourself or run with -Purge:'
    Write-Host "  $dataDir  (notify.db, config.json, notify.log)"
}
