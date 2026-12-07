@echo off
setlocal
cd /d "%~dp0"
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\start-mobile.ps1" -OpenQrPage
if errorlevel 1 (
  echo.
  echo Mobile server startup failed. Check logs\mobile-server.err.log
  pause
  exit /b 1
)
timeout /t 3 >nul
