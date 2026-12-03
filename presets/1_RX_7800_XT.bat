@echo off
chcp 65001 >nul
setlocal

REM ============================================================================
REM  kaixabank - Profile: RX 7800 XT (Xbox Series S Base | 1080p)
REM  VRAM/RAM/COMMIT containment on Series S base + RDNA3 anti-stutter + FG Sync
REM ============================================================================

set "ROOT=%~dp0.."
for %%I in ("%ROOT%") do set "ROOT=%%~fI"

if not exist "%ROOT%\config.bat" (
    echo [ERROR] config.bat not found. Open "kaixabank-launcher.exe" or "kaixabank Launcher.bat" to select your game executable.
    pause
    exit /b 1
)
call "%ROOT%\config.bat"
if not exist "%GAME_EXE%" (
    echo [ERROR] Game executable not found: "%GAME_EXE%"
    pause
    exit /b 1
)

if not exist "%ROOT%\cache" mkdir "%ROOT%\cache"
if not exist "%ROOT%\data" mkdir "%ROOT%\data"
if not exist "%ROOT%\logs" mkdir "%ROOT%\logs"

for /f "delims==" %%V in ('set VICTORY_ 2^>nul') do set "%%V="

set "VICTORY_GAME_DIR=%GAME_DIR%"
set "VICTORY_CACHE_DIR=%ROOT%\cache"
set "VICTORY_DATA_DIR=%ROOT%\data"
set "VICTORY_FIDELITYFX_DIR=%ROOT%\fidelityfx"
set "VICTORY_LOG=info"
set "VICTORY_LOG_FILE=%ROOT%\logs\last_run.log"

set "VICTORY_OUTPUT=1920x1080"
set "VICTORY_PORT_CBV=0"
set "VICTORY_FSR_PC=1"
set "VICTORY_FSR_SHARPNESS=0.35"
set "VICTORY_SUBMIT_TRACE=1"
set "VICTORY_AMBIENT=0.75"
set "VICTORY_AMBIENT_AIR=1.5"
set "VICTORY_AMBIENT_REFLECT=1.0"
set "VICTORY_SCALAR_SPLITS=0"

set "VICTORY_FIDELITYFX_FRAMEGEN=1"
set "VICTORY_FRAMEGEN_HUDLESS=1"
set "VICTORY_FRAMEGEN_AHEAD=1"
set "VICTORY_FRAMEGEN_ASYNC=0"
set "VICTORY_ALLOW_TEARING=1"
set "VICTORY_VSYNC=0"
set "VICTORY_FRAME_INTERVAL_MS=16.667"

set "VICTORY_COMPUTE_WAIT_MS=5000"
set "VICTORY_COMPUTE_LATE_WAIT_MS=24"
set "VICTORY_PIPELINE_WAIT_MS=16"
set "VICTORY_PIPELINE_LOWEST=0"
set "VICTORY_HELPER_PRIORITY=1"
set "VICTORY_SUBMIT_FRAMES=2"
set "VICTORY_CARD_STEPS=2"
set "VICTORY_FILL_TITLE=2"
set "VICTORY_PLACED_ORDER=1"
set "VICTORY_FETCH_CHECK=1"
set "VICTORY_TEXTURE_NO_WAIT=1"
set "VICTORY_TEXTURE_LOOK_MS=250"
set "VICTORY_EARLY_TEXTURES_MS=12"
set "VICTORY_TEXTURE_STAGE_MS=20"
set "VICTORY_RELAY=2"
set "VICTORY_WIDE_BACK=1"
set "VICTORY_WIDE_SPIN=100"
set "VICTORY_CARD_REHASH_RUNS=1"
set "VICTORY_JOIN_COPIES=1"
set "VICTORY_JOIN_BARRIERS=1"
set "VICTORY_UP_QUEUE=1"
set "VICTORY_INDIRECT_WINDOW=0"
set "VICTORY_RELAY_COPY=1"
set "VICTORY_INDIRECT_BATCH=1"
set "VICTORY_MAP_THREADS=auto"
set "VICTORY_CARD_AWAKE=1"
set "VICTORY_SHOW_AFTER=1"
set "VICTORY_KEEP_SHOWN=2"
set "VICTORY_TEXTURE_AWAY_MS=1500"
set "VICTORY_THIN=1"
set "VICTORY_THIN_THREADS=8"
set "VICTORY_LAND_THREADS=4"
set "VICTORY_WIDE_THREADS=8"
set "VICTORY_VIEW_THREADS=4"
set "VICTORY_UNDER_THREADS=3"
set "VICTORY_LANE_CORE=0"
set "VICTORY_LAND_SKIP=1"
set "VICTORY_JOIN_PARTS=20"
set "VICTORY_JOIN_LISTS=128"
set "VICTORY_GUARD_HOT=150"
set "VICTORY_UPLOAD_AHEAD=1"
set "VICTORY_HOLES_ONCE=30"
set "VICTORY_FILE_CACHE=1"
set "VICTORY_WC_NO_BACK=1"
set "VICTORY_CLOSED_PLAN=1"
set "VICTORY_PORT_JOURNAL=1"
set "VICTORY_PORT_GUARD=1"
set "VICTORY_PORT_DESCRIPTORS=1"
set "VICTORY_PORT_DESCRIPTORS_EVERY=2"
set "VICTORY_PORT_DESCRIPTORS_CHECK=48"
set "VICTORY_SYNC_FINE=1"
set "VICTORY_SWEEP_ASYNC=1"

set "VICTORY_LIBRARY=1"
set "VICTORY_LIBRARY_STORE_LATER=1"
set "VICTORY_LIBRARY_SAVE_S=180"
set "VICTORY_PIPELINE_BOOK=1"
set "VICTORY_PIPELINE_WORKERS=6"

set "VICTORY_RESIDENCY=1"
set "VICTORY_DSTORAGE_WORKERS=8"
set "VICTORY_SEGMENT_TIGHT=90"
set "VICTORY_STAGING_IDLE_MS=4000"
set "VICTORY_WINDOW_IDLE_MS=20000"
set "VICTORY_WINDOW_BUDGET_MB=1024"
set "VICTORY_CARD_WINDOW_IDLE_MS=25000"
set "VICTORY_SCRATCH_SPARE_MB=128"
set "VICTORY_READ_KEEP_MB=16"
set "VICTORY_WAIT_RESIDENT=textures"
set "VICTORY_KEEP_FREED=0"
set "VICTORY_LIST_IDLE_MOST=512"
set "VICTORY_LIST_IDLE_TRIM_S=25"
set "VICTORY_LATE_WAIT_LISTS=512"
set "VICTORY_BURY_LAG=4"
set "VICTORY_SNAPSHOT_POOL=24"
set "VICTORY_MEMORY_MAP=0"
set "VICTORY_FILE_PHYSICAL=0"
set "VICTORY_STAGING_BAR=0"
set "VICTORY_CARD_BUFFERS_MB=1024"
set "VICTORY_WINDOWS_BAR_MB=768"
set "VICTORY_WINDOWS_BAR_PERCENT=70"
set "VICTORY_CARD_WINDOWS_MB=512"
set "VICTORY_CARD_WINDOWS_PERCENT=70"
set "VICTORY_TEXTURE_KEEP_PERCENT=78"
set "VICTORY_TEXTURE_ROOM_PERCENT=95"
set "VICTORY_PRESSURE_LEVELS=2"
set "VICTORY_SEND_BAR=0"
set "VICTORY_PHASE2_PROFILE=1"

set "VICTORY_SKIP_PIPELINES=240cb516c1af0bc3"
set "VICTORY_KBM_PC=1"
set "VICTORY_PANEL=1"
set "VICTORY_PANEL_POS=top-right"

echo ============================================================================
echo  kaixabank - RX 7800 XT (Xbox Series S Base ^| 1920x1080 ^| FG 2x Ahead)
echo  Controls: F2 or ~ = mouse-look ^| F3 = HUD ^| F1 = live menu
echo  Press Ctrl+C in this console to exit cleanly and export logs.
echo ============================================================================
pushd "%ROOT%"
if exist "%ROOT%\run_session.ps1" (
    powershell -NoProfile -ExecutionPolicy Bypass -File "%ROOT%\run_session.ps1" -RootDir "%ROOT%" -ConsoleMode "series-s" -GameExe "%GAME_EXE%"
) else (
    start "" /WAIT /B "%ROOT%\kaixabank.exe" run --console series-s "%GAME_EXE%" --execute
)
popd
