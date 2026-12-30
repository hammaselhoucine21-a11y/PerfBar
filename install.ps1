# Downloads the latest PerfBar and installs it for the current user (no admin, nothing to build). In CMD or PowerShell:
#   powershell -ExecutionPolicy Bypass -Command "irm https://raw.githubusercontent.com/hammaselhoucine21-a11y/PerfBar/main/install.ps1 | iex"
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    $setup = Join-Path $env:TEMP ('PerfBar-Setup-' + [guid]::NewGuid().ToString('N') + '.exe')
    try {
        Write-Host 'Downloading PerfBar...'
        Invoke-WebRequest -UseBasicParsing 'https://github.com/hammaselhoucine21-a11y/PerfBar/releases/latest/download/PerfBar-Setup.exe' -OutFile $setup
        Write-Host 'Installing...'
        $p = Start-Process $setup -ArgumentList '--install', '--quiet' -PassThru
        $p.WaitForExit()
        if ($p.ExitCode -ne 0) { throw "The installer stopped with code $($p.ExitCode)." }
        Write-Host 'Done. PerfBar is at the top of your screen; its icon is on the Desktop.' -ForegroundColor Green
    } catch {
        Write-Host "PerfBar was not installed: $($_.Exception.Message)" -ForegroundColor Red
        Write-Host 'Download it by hand: https://github.com/hammaselhoucine21-a11y/PerfBar/releases/latest'
    } finally {
        Remove-Item $setup -Force -ErrorAction SilentlyContinue
    }
}
