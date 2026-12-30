@echo off
rem Double-click me: downloads the latest PerfBar and installs it. No admin rights, nothing to build.
title PerfBar
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1"
echo.
pause
