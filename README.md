<p align="center">
  <img src="assets/logo.png" width="220" alt="Kaixabank Logo">
</p>

<h1 align="center">Kaixabank Launcher (v2.0.0)</h1>
<h3 align="center">A lightweight Windows x64 launcher and compatibility layer companion for game_scarlett_master.exe</h3>

<p align="center">
  <img src="assets/screenshot1.png" width="49%" alt="Kaixabank Launcher - Game & Runtime Setup">
  <img src="assets/screenshot2.png" width="49%" alt="Kaixabank Launcher - Visual Fidelity & Upscaling">
</p>
<p align="center">
  <em>Izquierda: Game &amp; Runtime Setup, autodetección de hardware (GPU, VRAM, Resizable BAR) y estado de SDKs con SHA-256. Derecha: Visual Fidelity &amp; Upscaling, presets (Native 1:1 Series X, Sharp &amp; Smooth), AMD FSR 3.1/4.0, NVIDIA DLSS y Ray Tracing.</em>
</p>

---

## Descripción Técnica

Kaixabank es un launcher nativo y capa de compatibilidad en PC para `game_scarlett_master.exe`, facilitando la integración de DirectX 12 Agility SDK, escalado AMD FSR 3.1 + Frame Generation, gestión de sombras y Ray Tracing (RTGI), precompilación de shaders y control de ejecución en sistemas modernos.

> Este repositorio y su paquete portable no contienen archivos originales del juego, código propietario del título, cachés ni partidas guardadas. El usuario debe aportar su propia copia de `game_scarlett_master.exe`.

---

## Características Técnicas

- **Control de Ejecución:** Inicio nativo y detención segura mediante botón `STOP` (señal `Local\KAIXABANK_STOP_<pid>` en ejecución del título para vaciar cachés de pipelines y terminación directa del proceso hijo durante la precompilación) para cerrar el proceso sin bloqueos.
- **Gráficos & Ray Tracing:** Selección entre Ray Tracing `Reduced` y `Full` (RTGI), junto con perfiles de consola `Xbox Series X` y `Xbox Series S` (conservando el fallback nativo TAA2 en Series S).
- **Escalado & Postprocesado:** AMD FSR 3.1.6 (`Native AA (1.0)`, `Quality`, `Balanced`, `Performance`, `Ultra Perf`, `Off`), NVIDIA DLSS y Frame Generation (`Off`, `2x`, `3x`, `4x`).
- **Rendimiento y Shaders:** Gestión de `Pipeline Wait` (`On`/`Off`), controles A/B de runtime (`LARP_DEFER_LISTS`, `LARP_SUBMIT_AHEAD`, `LARP_ALLOCATOR`, `LARP_WARM_MANIFEST`, `LARP_PREWARM_ALL`) y herramienta integrada de precarga/precompilación en streaming de shaders y pipelines (`translate --pipelines`) para mitigar el stuttering.
- **Audio & API:** Backend SDL3 Audio y DirectX 12 Agility SDK `1.620.2`, con aprovechamiento de Resizable BAR (`GPU_UPLOAD_HEAP`), *Enhanced Barrier* coalescing y DXIL nativo para AMD RDNA 2/3/4, NVIDIA RTX e Intel Arc.

---

## Guía de Uso Rápido

1. Extraer `Kaixabank-v2.0.0.zip` en cualquier directorio fuera de `Program Files`.
2. Ejecutar `"Kaixabank Launcher.exe"`.
3. Seleccionar la ruta que contiene `game_scarlett_master.exe`.
4. Ajustar las opciones (o pulsar **Recommended**) y hacer clic en `"PLAY KAIXABANK"`.

### Atajos en Ejecución
- `F10`: Abre/cierra el menú de ajustes en vivo (sincronizado bidireccionalmente con `settings.ini` y el launcher).
- `F9`: Muestra/oculta el panel de telemetría (FPS, frametime, resolución interna y VRAM).
- `F2`: Libera/captura el puntero para teclado y ratón (`bindings.ini`).
- `Alt + Enter`: Alterna pantalla completa sin bordes.

---

## Guía de Configuración Recomendada (RX 7000 / RTX 40)

- **Máximo rendimiento (60+ FPS):** Ray Tracing `"Reduced"`, FSR 3.1 `"Performance"`, Frame Generation `"Enabled"` (`2x`), Pipeline Wait `"Disabled"`.
- **Modo Cinematográfico (30 FPS estables):** Ray Tracing `"Full"`, FSR 3.1 `"Quality/Balanced"`, Frame Rate Limit `"30 FPS"`, Pipeline Wait `"Disabled"`.
- **Fidelidad 1:1 Nativa (Benchmark / Referencia):** Preset `"Native (1:1 Series X)"` (`LARP_UPSCALER=off`, `LARP_FRAME_GENERATION=0`, `LARP_RAY_TRACING=full`).

---

## Compilación desde Fuente

Requisitos: Windows 10/11 x64, MSVC Build Tools 2022 (`vcvars64.bat`) y Rust (`1.88+`, edition `2024`).

```powershell
# Validación completa del workspace (política de repositorio, traductor DXIL, D3D12, HLE y launcher)
cmd /c '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul && set RUSTFLAGS=-C target-cpu=x86-64-v3 && cargo test --workspace --offline --locked'

# Generación del paquete portable (dist\Kaixabank-v2.0.0.zip + dist\SHA256SUMS.txt)
powershell -ExecutionPolicy Bypass -File scripts\package_release.ps1
```

---

## Credits & License

Licenciado bajo **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)** — ver [LICENSE](LICENSE) y [NOTICE](NOTICE).  
Kaixabank se apoya en investigación open-source GPL-3.0-or-later del ecosistema de traducción Xbox Series / DXIL / Direct3D 12 (incluyendo referencias de `larp`, `clancy-larp`, `vodka` y `darner`). Las DLLs opcionales de terceros (Microsoft Agility SDK, SDL3, AMD FidelityFX, NVIDIA DLSS/Streamline e Intel XeSS) permanecen sujetas a las licencias de sus respectivos autores.
