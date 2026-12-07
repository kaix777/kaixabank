@echo off
setlocal
chcp 65001 >nul
set "ROOT=%~dp0"
if "%ROOT:~-1%"=="\" set "ROOT=%ROOT:~0,-1%"

if exist "%ROOT%\kaixabank-launcher.exe" (
    start "" "%ROOT%\kaixabank-launcher.exe"
    exit /b 0
)

if exist "%ROOT%\presets\1_Xbox_Series_X.bat" (
    call "%ROOT%\presets\1_Xbox_Series_X.bat"
    exit /b %ERRORLEVEL%
)

echo [ERROR] kaixabank-launcher.exe not found in %ROOT%.
pause
exit /b 1
