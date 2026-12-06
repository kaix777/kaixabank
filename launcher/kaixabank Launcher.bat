@echo off
setlocal
chcp 65001 >nul
set "ROOT=%~dp0"
if "%ROOT:~-1%"=="\" set "ROOT=%ROOT:~0,-1%"

if exist "%ROOT%\kaixabank-launcher.exe" (
    start "" "%ROOT%\kaixabank-launcher.exe"
    exit /b 0
)

powershell -NoProfile -ExecutionPolicy Bypass -STA -File "%ROOT%\kaixabank_launcher.ps1"
exit /b %ERRORLEVEL%
