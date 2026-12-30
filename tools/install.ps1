# For developers: installs your own build (target\release\PerfBar.exe) for the current user, no admin.
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\install.ps1
$ErrorActionPreference = 'Stop'
$exe = Join-Path (Split-Path $PSScriptRoot -Parent) 'target\release\PerfBar.exe'
if (-not (Test-Path $exe)) { throw 'Build first: cargo build --release' }
$p = Start-Process $exe -ArgumentList '--install', '--quiet' -PassThru
$p.WaitForExit()
if ($p.ExitCode -ne 0) { throw "The install failed (code $($p.ExitCode))." }
"Installed: $env:LOCALAPPDATA\PerfBar\PerfBar.exe"
