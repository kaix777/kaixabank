@echo off
setlocal
chcp 65001 >nul
set "ROOT=%~dp0"
if "%ROOT:~-1%"=="\" set "ROOT=%ROOT:~0,-1%"

if not exist "%ROOT%\kaixabank.exe" (
    echo [ERROR] kaixabank.exe not found in %ROOT%.
    pause
    exit /b 1
)
if not exist "%ROOT%\config.bat" (
    echo [ERROR] config.bat not found. Launch kaixabank-launcher.exe first.
    pause
    exit /b 1
)
call "%ROOT%\config.bat"

set "LARP_GAME_DIR=%GAME_DIR%"
set "LARP_CACHE_DIR=%ROOT%\cache"
set "LARP_DATA_DIR=%ROOT%\data"
set "LARP_SHADER_REPLACE=%ROOT%\shader-replace"
set "LARP_FSR_PATH=%ROOT%\fidelityfx"

echo [kaixabank] Pre-translating shaders and pipelines...
"%ROOT%\kaixabank.exe" translate --pipelines "%GAME_DIR%"
echo [kaixabank] Done. Exit code: %ERRORLEVEL%
pause
