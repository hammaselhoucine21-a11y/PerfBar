# Builds dist\PerfBar-Setup.exe, the file for a GitHub release:
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\build-setup.ps1
# The setup is PerfBar.exe itself under another name. Local folder names (they hold the user name) are kept out of it.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$env:CARGO_ENCODED_RUSTFLAGS = @('-C', 'target-feature=+crt-static', "--remap-path-prefix=$cargoHome=cargo", "--remap-path-prefix=$root=perfbar") -join [char]0x1f
cargo build --release --locked --manifest-path (Join-Path $root 'Cargo.toml')
if ($LASTEXITCODE -ne 0) { throw 'The build failed.' }
$out = New-Item -ItemType Directory -Force (Join-Path $root 'dist')
$setup = Join-Path $out 'PerfBar-Setup.exe'
Copy-Item (Join-Path $root 'target\release\PerfBar.exe') $setup -Force
$text = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($setup))
if ($text -match [regex]::Escape($env:USERPROFILE)) { throw 'The setup holds a personal folder name.' }
Get-FileHash $setup | Format-List Path, Hash
