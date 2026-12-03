@echo off
chcp 65001 >nul
setlocal

set "ROOT=%~dp0"
if "%ROOT:~-1%"=="\" set "ROOT=%ROOT:~0,-1%"

powershell -NoProfile -ExecutionPolicy Bypass -STA -WindowStyle Hidden -File "%ROOT%\kaixabank_launcher.ps1" -RootDir "%ROOT%"
if errorlevel 10 (
    call "%ROOT%\kaixabank.bat"
)
