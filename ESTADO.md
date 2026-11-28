# Estado del fork `win11-7800xt-opt`

Fork personal de `RAZDA4A-XEN` (`dev`) optimizado para:
- **SO:** Windows 11 Pro Build 26300 (WDDM 3.x)
- **CPU:** AMD Ryzen 7 7800X3D (8C/16T, `znver4`)
- **RAM:** 32 GB DDR5
- **GPU:** AMD Radeon RX 7800 XT (16 GB VRAM)

## Reglas del fork

- **Caché de shaders en disco intacta:** NO activar `VICTORY_PORT_CBV` por defecto.
- **Compilación Zen 4:** `$env:RUSTFLAGS = "-C target-cpu=znver4"` con `cargo build --release --locked -p victory`.
- **Un bloque verificado por commit** en `win11-7800xt-opt` con `cargo test --locked` y `ESTADO.md` actualizado.

## Estado base medido (`RAZDA4A-XEN-run\logs\last_run.log`)

- **Perfil:** `Balanced` (Series S, 720p -> 1080p FSR 4.1.2 + FG x2 HUDLess, sin RT)
- **Rendimiento:** 26-31 FPS nativos / ~52 FPS mostrados, `1% low` 14.3 FPS, 0 spikes >100 ms
- **Memoria:** VRAM 13.98 GB
- **Cuellos detectados:**
  - `VICTORY_THIN_THREADS=4`, `VICTORY_LAND_THREADS=3`, `VICTORY_PIPELINE_WORKERS=4` (configuración heredada de 6 núcleos / Win10)
  - `VICTORY_LATE_WAIT_LISTS=160` provocando `5.1-6.6 ms/frame` de espera en el hilo de envío

## Bloques de trabajo

### Bloque 1 — Flujo cómodo, `Ctrl + C`, Auto-Logs, Auto-Warm y `build_and_sync.ps1` (Completado)
1. **Cierre limpio con `Ctrl + C`:**
   - `crates/victory-hle/src/modules/lifecycle.rs` (`install_console_shutdown`, `request_shutdown`): registra `SetConsoleCtrlHandler` (`CTRL_C_EVENT`, `CTRL_BREAK_EVENT`, `CTRL_CLOSE_EVENT`) y escucha el evento por PID `Local\RAZDA4A_XEN_STOP_<pid>` para suspender el título limpiamente, guardar la caché de pipelines y salir sin matar la consola a la fuerza.
   - `apps/victory/src/run.rs`: instala el manejador al iniciar `--execute`.
   - `apps/victory/src/warm.rs`: maneja `Ctrl + C` en `victory warm` deteniendo los workers sin marcar pipelines interrumpidos en `warm-bad.txt`.
2. **Automatización al cerrar en `RAZDA4A-XEN-run`:**
   - `run_session.ps1` + `RAZDA4A XEN.bat`: intercepta `Ctrl + C` sin provocar el prompt `Terminate batch job (Y/N)?` de `cmd.exe`, señala `Local\RAZDA4A_XEN_STOP_<pid>` y espera salida limpia.
   - **Auto-Export Logs (`export_logs.ps1`, `collect_logs.bat`):** exporta automáticamente `logs\bug_report_*.txt` redactado al cerrar (normal o `Ctrl + C`) sin abrir el Explorador ni pausar.
   - **Auto-Warm Shaders (`run_session.ps1`, `warm_shaders.bat`):** detecta si creció `known-pipelines.bin` / `known-shaders.bin`, cambió `early-pipelines.txt` o hubo `made > 0` / pipelines escritos en `logs\last_run.log`, y lanza `RAZDA4A_XEN.exe warm --used --jobs 8` en silencio cuando procede.
3. **Script `build_and_sync.ps1`:**
   - Compila con `RUSTFLAGS="-C target-cpu=znver4"` (`cargo build --release --locked -p victory`), comprueba que no haya ningún `RAZDA4A_XEN.exe` en ejecución y sincroniza `target\release\victory.exe` -> `C:\GTA6\port\RAZDA4A-XEN-run\RAZDA4A_XEN.exe` verificando SHA-256.

### Bloque 2 — Optimización Win11 WDDM 3.x + 7800X3D + RX 7800 XT y perfiles propios (Completado, pendiente prueba in-game)
1. **Rutas Windows 11 / WDDM 3.x / Resizable BAR (`D3D12_HEAP_TYPE_GPU_UPLOAD`) y 32 GB RAM:**
   - `crates/victory-gpu/src/pool.rs` (`resolve_staging_bar`, `staging_bar`): `VICTORY_STAGING_BAR` ahora soporta modo automático (`auto`/no definido), habilitando bloques de staging de texturas en VRAM ReBAR (`D3D12_HEAP_TYPE_GPU_UPLOAD`) cuando `mapped_card_memory()` (`D3D12_FEATURE_D3D12_OPTIONS16.GPUUploadHeapSupported`) está disponible y la RAM del host supera 20 GiB (`!tight_host_ram()`), respetando `=0` y `=1`.
   - `crates/victory-gpu/src/residency.rs` (`tight_host_ram`, `limited_host_ram`): corrige el umbral de RAM limitada de `<= 32 * GIB` a `<= 20 * GIB` para no tratar un equipo de 32 GB DDR5 (31.1 GB reportados por iGPU) como host de 16 GB.
2. **Eliminación de esperas `lists in the air` y escalado de workers 8C/16T:**
   - `crates/victory-gpu/src/host.rs` (`resolve_late_most`, `late_most`): sube el límite automático de `VICTORY_LATE_WAIT_LISTS` a `384` cuando hay >20 GiB de RAM (y `512` en los perfiles Win11) frente al tope de `160` que provocaba 5.1-6.6 ms/frame de espera.
   - `crates/victory-gpu/src/land.rs` (`land_thread_count`, `each_view`): escala `VICTORY_LAND_THREADS` hasta 5-6 hilos en CPUs >=16 hilos lógicos (6 explícito en perfiles) y amplía `VICTORY_VIEW_THREADS` de vistas a 4 en >=16 hilos.
   - `crates/victory-gpu/src/shadow.rs` (`wide_thread_count`, `wide_threads`): añade soporte `VICTORY_WIDE_THREADS` y sube el tope automático de `6` a `8` en >=16 hilos lógicos (`8` en 7800X3D).
3. **Perfiles nuevos en `RAZDA4A-XEN-run` (manteniendo `Balanced` intacto):**
   - `Win11_7800XT_FPS` (`launcher_ui.ps1`, `RAZDA4A XEN.bat`, `presets\5_Win11_7800XT_FPS.bat`): Series S + FSR 4.1.2 + FG x2 + ReBAR (`VICTORY_STAGING_BAR=1`, `VICTORY_WINDOWS_BAR_MB=4096`), `VICTORY_LANE_CORE=1`, 8C workers (`VICTORY_THIN_THREADS=8`, `VICTORY_LAND_THREADS=6`, `VICTORY_WIDE_THREADS=8`, `VICTORY_PIPELINE_WORKERS=8`), `VICTORY_LATE_WAIT_LISTS=512`, `VICTORY_FILE_PHYSICAL=0`.
   - `Win11_7800XT_Quality_RT` (`launcher_ui.ps1`, `RAZDA4A XEN.bat`, `presets\6_Win11_7800XT_Quality_RT.bat`): Series X + `VICTORY_OUTPUT=2560x1440` + Ray Tracing (`VICTORY_BVH_BUILDER=1` + `VICTORY_AMBIENT_RT=2.5`) + FG x2 + workers 8C/16T + control estricto de VRAM <14 GB (`VICTORY_TEXTURE_KEEP_PERCENT=74`, `VICTORY_TEXTURE_ROOM_PERCENT=86`, `VICTORY_CARD_ROOM_FOR_TARGETS_MB=1792`, `VICTORY_CARD_BUFFERS_MB=2048`, `VICTORY_CARD_WINDOWS_MB=1536`, `VICTORY_WINDOWS_BAR_MB=2048`, `VICTORY_STAGING_BAR=0`).
   - `PORT_CBV` sigue desactivado por defecto en todos los perfiles principales (`Balanced`, `Win11_7800XT_FPS`, `Win11_7800XT_Quality_RT`).
