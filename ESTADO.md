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

### Bloque 2 — Optimización Win11 WDDM 3.x + 7800X3D + RX 7800 XT y perfiles propios (Pendiente)
- Rutas de Windows 11 (WDDM 3.x / `D3D12_HEAP_TYPE_GPU_UPLOAD` / Resizable BAR).
- Ajuste de workers 8C/16T (`VICTORY_THIN_THREADS`, `VICTORY_LAND_THREADS`, `VICTORY_PIPELINE_WORKERS`) y `VICTORY_LATE_WAIT_LISTS`.
- Perfiles `Win11_7800XT_FPS` y `Win11_7800XT_Quality_RT` (`VICTORY_AMBIENT_RT`) manteniendo `Balanced` intacto.
