# Installs PerfBar for the current user (no admin): copies PerfBar.exe to %LOCALAPPDATA%\PerfBar, puts a "PerfBar"
# shortcut on the Desktop, turns on "Start with Windows" and starts it. Run from a normal PowerShell window:
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\install.ps1
# It takes dist\PerfBar.exe (your own build) or a PerfBar.exe next to this script (a downloaded release).
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$src = Join-Path $root 'dist\PerfBar.exe'
if (-not (Test-Path $src)) { $src = Join-Path $PSScriptRoot 'PerfBar.exe' }
if (-not (Test-Path $src)) { throw "Build first: dotnet publish PerfBar -c Release -r win-x64 --self-contained true -p:PublishSingleFile=true -p:IncludeNativeLibrariesForSelfExtract=true -o dist" }

$dir = Join-Path $env:LOCALAPPDATA 'PerfBar'
$exe = Join-Path $dir 'PerfBar.exe'

# stop the running copy (only one instance is allowed)
Get-Process PerfBar -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Seconds 2

New-Item -ItemType Directory -Force $dir | Out-Null
for ($i = 0; $i -lt 20; $i++) { try { Copy-Item $src $exe -Force -ErrorAction Stop; break } catch { Start-Sleep -Milliseconds 500 } }
if ((Get-Item $exe).Length -ne (Get-Item $src).Length) { throw "Could not copy to $exe" }

Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'PerfBar' -Value ('"' + $exe + '" --autostart')

$desktop = [Environment]::GetFolderPath('Desktop')
$sh = New-Object -ComObject WScript.Shell
$lnk = $sh.CreateShortcut((Join-Path $desktop 'PerfBar.lnk'))
$lnk.TargetPath = $exe
$lnk.WorkingDirectory = $dir
$lnk.IconLocation = $exe + ',0'
$lnk.Description = 'PerfBar'
$lnk.Save()

Start-Process $exe
"Installed: $exe"
"Desktop shortcut and Start with Windows: on"
