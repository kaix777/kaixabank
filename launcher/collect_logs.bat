@echo off
chcp 65001 >nul
setlocal

set "ROOT=%~dp0"
if "%ROOT:~-1%"=="\" set "ROOT=%ROOT:~0,-1%"
if not exist "%ROOT%\logs" mkdir "%ROOT%\logs"

if /I "%~1"=="--auto" (
    powershell -NoProfile -ExecutionPolicy Bypass -File "%ROOT%\export_logs.ps1" -RootDir "%ROOT%"
    exit /b %ERRORLEVEL%
)

powershell -NoProfile -ExecutionPolicy Bypass -File "%ROOT%\export_logs.ps1" -RootDir "%ROOT%" -OpenExplorer
echo.
echo [kaixabank] Reporte generado en logs\.
pause
