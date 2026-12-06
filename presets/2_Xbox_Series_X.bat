@echo off
setlocal
chcp 65001 >nul
for %%I in ("%~dp0..") do set "ROOT=%%~fI"

if not exist "%ROOT%\kaixabank.exe" (
    echo [ERROR] kaixabank.exe not found in %ROOT%.
    pause
    exit /b 1
)

if not exist "%ROOT%\config.bat" (
    echo [ERROR] config.bat not found. Open "kaixabank-launcher.exe" to select your executable.
    pause
    exit /b 1
)

call "%ROOT%\config.bat"
if not defined GAME_EXE (
    echo [ERROR] GAME_EXE is not defined in config.bat.
    pause
    exit /b 1
)

if not exist "%GAME_EXE%" (
    echo [ERROR] Executable not found: %GAME_EXE%
    pause
    exit /b 1
)

if not defined GAME_DIR (
    for %%I in ("%GAME_EXE%") do set "GAME_DIR=%%~dpI"
    set "GAME_DIR=%GAME_DIR:~0,-1%"
)

if not exist "%ROOT%\cache" mkdir "%ROOT%\cache" >nul 2>&1
if not exist "%ROOT%\data" mkdir "%ROOT%\data" >nul 2>&1
if not exist "%ROOT%\logs" mkdir "%ROOT%\logs" >nul 2>&1

REM Read optional launcher preferences
set "KAIXABANK_FSR_ML=1"
set "KAIXABANK_SHARPNESS=0.35"
set "KAIXABANK_FG=1"
set "KAIXABANK_VSYNC=0"
if exist "%ROOT%\launcher_prefs.bat" call "%ROOT%\launcher_prefs.bat"

REM Clear any stale environment flags before applying profile
for /f "delims==" %%V in ('set LARP_ 2^>nul') do set "%%V="

REM --- Profile 2: Xbox Series X (Native Fidelity + Hardware Ray Tracing, AMD RDNA 3) ---
set "LARP_GAME_DIR=%GAME_DIR%"
set "LARP_CACHE_DIR=%ROOT%\cache"
set "LARP_DATA_DIR=%ROOT%\data"
set "LARP_LOG=info"
set "LARP_LOG_FILE=%ROOT%\logs\last_run.log"
set "LARP_FSR_PATH=%ROOT%\fidelityfx"
set "LARP_SHADER_REPLACE=%ROOT%\shader-replace"
set "LARP_MNK_BINDINGS=%ROOT%\bindings.ini"

REM Display, AMD FSR Upscaling & Frame Generation
set "LARP_RESOLUTION=1920x1080"
set "LARP_UPSCALER=fsr"
set "LARP_UPSCALER_SCALE=0.6667"
set "LARP_SHARPENING=%KAIXABANK_SHARPNESS%"
set "LARP_FRAME_GENERATOR=fsr"
if "%KAIXABANK_FG%"=="0" (
    set "LARP_FRAME_GENERATION=0"
) else (
    set "LARP_FRAME_GENERATION=2"
)
set "LARP_FRAME_RATE=60"

REM AMD RDNA 3 Stability, Pipeline Cache & Audio/Input Optimizations
REM Ray Tracing (default: full RTGI + RT Shadows) & Driving Camera (default: auto) are managed via options.ini / F10 menu
set "LARP_SUBRENDER_WORKERS=5"
set "LARP_DSP_GAIN=1"
set "LARP_DSP_CONVOLVE=1"
set "LARP_PIPELINE_WAIT=0"
set "LARP_PIPELINE_WORKERS=6"
set "LARP_PREWARM_ALL=0"
set "LARP_KEYBOARD=1"
set "LARP_MOUSE_SENS=1.0"
set "LARP_SKIP_PIPELINES=240cb516c1af0bc3"
set "LARP_PERF_OVERLAY=1"

echo ============================================================================
echo  kaixabank v1.1 ^(AMD Edition^) - Xbox Series X Profile ^(Native + RT FULL^)
echo  Hardware : Ryzen 7 7800X3D + Radeon RX 7800 XT 16 GB ^(Native RDNA 3^)
echo  Pipeline : FSR Native + FSR FG ^| Ray Tracing FULL ^(options.ini configurable^)
echo  Runtime  : %ROOT%\kaixabank.exe
echo ============================================================================
echo.

if exist "%ROOT%\run_session.ps1" (
    powershell -NoProfile -ExecutionPolicy Bypass -File "%ROOT%\run_session.ps1" -RootDir "%ROOT%" -ConsoleMode "series-x" -GameExe "%GAME_EXE%"
) else (
    "%ROOT%\kaixabank.exe" run --console series-x "%GAME_EXE%" --execute
)
set "EXIT_CODE=%ERRORLEVEL%"
if not "%EXIT_CODE%"=="0" (
    echo.
    echo [ERROR] Process exited with code %EXIT_CODE%. Check %ROOT%\logs\last_run.log.
    pause
)
exit /b %EXIT_CODE%
