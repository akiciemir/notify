#Requires -Version 5.1
[CmdletBinding()]
param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA 'notify'),
    [string]$Token = $env:GH_TOKEN,
    [switch]$FromSource,
    [string]$Exe
)

$ErrorActionPreference = 'Stop'
$repo = 'akiciemir/notify'
$target = Join-Path $InstallDir 'notify.exe'

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null

# Stop a running daemon before the exe is replaced. The center closes with its own window.
if (Test-Path $target) {
    & $target --quit
}
Get-Process notify -ErrorAction SilentlyContinue | Wait-Process -Timeout 10 -ErrorAction SilentlyContinue
Get-Process notify -ErrorAction SilentlyContinue | Stop-Process -Force -PassThru | Wait-Process -Timeout 5 -ErrorAction SilentlyContinue

if ($Exe) {
    Copy-Item $Exe $target -Force
} elseif ($FromSource) {
    $root = $PSScriptRoot
    if (-not (Test-Path (Join-Path $root 'Cargo.toml'))) {
        throw 'Cargo.toml not found next to install.ps1.'
    }
    Push-Location $root
    try {
        cargo build --release
        if ($LASTEXITCODE -ne 0) { throw 'cargo build failed.' }
    } finally {
        Pop-Location
    }
    Copy-Item (Join-Path $root 'target\release\notify.exe') $target -Force
} else {
    $headers = @{}
    if ($Token) {
        $headers.Authorization = "Bearer $Token"
    }
    $url = "https://github.com/$repo/releases/latest/download/notify.exe"
    Invoke-WebRequest -Uri $url -OutFile $target -UseBasicParsing -Headers $headers
}

$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
if (-not (Test-Path $runKey)) { New-Item -Path $runKey | Out-Null }
Set-ItemProperty -Path $runKey -Name 'Notify' -Value ('"' + $target + '" --daemon')

$programs = [Environment]::GetFolderPath('Programs')
$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut((Join-Path $programs 'Notify.lnk'))
$link.TargetPath = $target
$link.WorkingDirectory = $InstallDir
$link.Description = 'A searchable notification center for Windows'
# Minimized: notify.exe is a console program (for `notify send`) and drops its console at once.
$link.WindowStyle = 7
$link.Save()

Start-Process $target -ArgumentList '--daemon' -WindowStyle Hidden

Write-Host "Notify installed at $target"
Write-Host 'Try: notify send --title "Hello" --body "from PowerShell"   (add the folder to PATH, or use the full path)'
Write-Host 'Win+Alt+N opens the center. Config: %USERPROFILE%\.config\aea\.notify\config.json'
