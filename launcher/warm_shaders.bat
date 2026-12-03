@echo off
chcp 65001 >nul
setlocal
set "ROOT=%~dp0"
if "%ROOT:~-1%"=="\" set "ROOT=%ROOT:~0,-1%"
call "%ROOT%\config.bat"
if not exist "%GAME_EXE%" (
    echo [ERROR] Edita config.bat primero. No encontrado: "%GAME_EXE%"
    pause
    exit /b 1
)
echo ============================================================================
echo  kaixabank - Precompilacion de shaders usados (8 hilos)
echo  Asegurate de que kaixabank.exe NO este ejecutandose.
echo ============================================================================
set "VICTORY_GAME_DIR=%GAME_DIR%"
set "VICTORY_CACHE_DIR=%ROOT%\cache"
set "VICTORY_DATA_DIR=%ROOT%\data"
set "VICTORY_SCALAR_SPLITS=0"
set "VICTORY_SKIP_PIPELINES=240cb516c1af0bc3"
set "VICTORY_LIBRARY=1"
"%ROOT%\kaixabank.exe" warm --used --jobs 8
if /I not "%~1"=="--auto" pause
