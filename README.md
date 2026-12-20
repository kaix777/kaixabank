<p align="center">
  <img src="assets/logo.png" width="220" alt="Kaixabank Logo">
</p>

<h1 align="center">Kaixabank Launcher (v2.3.2)</h1>
<h3 align="center">A lightweight Windows x64 launcher and compatibility layer companion for game_scarlett_master.exe</h3>

<p align="center">
  <img src="assets/launcher-graphics-dark.png" width="49%" alt="Kaixabank Launcher v2.3.0 - Graphics (Dark Mode)">
  <img src="assets/launcher-display-dark.png" width="49%" alt="Kaixabank Launcher v2.3.0 - Display (Dark Mode)">
</p>
<p align="center">
  <img src="assets/launcher-graphics-light.png" width="49%" alt="Kaixabank Launcher v2.3.0 - Graphics (Light Mode)">
  <img src="assets/launcher-display-light.png" width="49%" alt="Kaixabank Launcher v2.3.0 - Display (Light Mode)">
</p>
<p align="center">
  <em>Kaixabank Launcher v2.3.0 in Dark and Light themes: Graphics presets, automatic GPU/VRAM estimator, search, local profiles, Display output controls, and 120 FPS frame rate cap.</em>
</p>

---

## Overview

Kaixabank is a portable native Xbox Series X / Series S runtime (`kaixabank.exe`) and Windows x64 GUI launcher (`Kaixabank Launcher.exe`) designed to run unmodified builds of `game_scarlett_master.exe` directly on Windows PCs. The compatibility layer translates Xbox D3D12.X command streams and GFX10 shaders into standard host Direct3D 12 and DXIL, pairing Microsoft DirectX 12 Agility SDK `1.620.2`, SDL3 audio/input, and AMD FidelityFX / NVIDIA Streamline SDKs with per-hardware tuning.

> **Repository Policy:** This repository and its portable release archive contain no original game files, proprietary game code, saves, or local user configurations. Supply your own copy of `game_scarlett_master.exe`.

---

## Key Features

- **Native GUI Launcher (`Kaixabank Launcher.exe`):** Zero-install Rust (`eframe`/`egui`) interface with Dark/Light themes, collapsible sidebar, 5 presets (`Max FPS`, `Performance`, `Balanced`, `Quality`, `Custom`), automatic GPU/VRAM/Resizable BAR detection, live VRAM estimator (`Trim to fit`), local profiles, settings search, `Show changed`, draw distance and population density controls (`draw_scale`, `crowd_density`, `traffic_density`), SHA-256 verified SDK downloads, streaming shader precompilation, and a clickable **`STOP`** button (signaling `Local\KAIXABANK_STOP_<pid>` to flush pipeline caches cleanly).
- **Presentation & Sharpness:** True 1:1 native scene-sized swapchain in borderless fullscreen (`LARP_DISPLAY_MODE=borderless`, no double scaling or white title bar), preserved 4K UI plane to prevent oversized HUD, normal cursor scaling, `RCAS` / `CAS` / `NIS` sharpening filters (`upscaler_sharpening` defaults to `0.2` / 20% RCAS to match upstream clarity out of the box), and optional `mip_bias`.
- **FSR Frame Generation & 120 FPS:** `FrameClock` support for real `120 FPS` caps (`30`/`40`/`60`/`120`), `turn_limit` patch to keep full camera motion vectors during fast turns and flicks, fixed vehicle ghosting, doubling, and teleporting at high speeds via live command-list barrier tracking (`guide_transitions`, `HostList::layout_of_now`, `flush_pending_barriers`, preserving `ACCESS_SHADER_RESOURCE`) and upstream `Present`-based pacing (`waiting: Option<Instant>`, `Show`, `Cadence::permit`), hardware `Ray Tracing` (`Full` RTGI, `Reduced`, `Off`), `AMD FSR` (`3.1.6` / `4.1.2`), `NVIDIA DLSS`, `Frame Generation` (`Off`, `2x`, `3x`, `4x`), and `AMD Anti-Lag 2` / `NVIDIA Reflex`.
- **Shader & Pipeline Management:** `104` verified shader replacements (`104` primary + `104` portable `.dxil`, `0 refused`) remain active on **AMD** GPUs; 10 graphics-stage shaders incompatible with the `#2811 USER_ZERO` workaround are automatically gated off on **NVIDIA** GPUs (`0x10DE`) to prevent visual artifacts (black objects, foliage flicker, tree model swapping). Includes persistent translated shader/DXIL and host PSO caches, configurable `Pipeline Wait`, dedicated background precompilation (`kaixabank.exe translate --pipelines`), and optional `LARP_PREWARM_ALL=1` / `LARP_CUT_PSO_PRELOAD` / `LARP_WARM_SIBLINGS` switches.
- **Hardware-Aware Performance Tuning:** Single-queue RDNA 3 default on AMD (`0x1002`), native multi-queue async compute + direct list recording (`LARP_DEFER_LISTS=off`) + 4-worker PSO cap on NVIDIA (`0x10de`), `LARP_COALESCE_SENDS`, `LARP_SKIP_EMPTY_LISTS`, `LARP_RT_TRANSIENT_POOL`, `LARP_KEEP_SRV_LAYOUT`, Resizable BAR `GPU_UPLOAD_HEAP` fast-path, `LARP_ALLOCATOR` (`system` / `mimalloc`), and `x86-64-v3` release binaries (`lto = "fat"`, `codegen-units = 1`).

---

## Quick Start

1. Download `Kaixabank-v2.3.2.zip` and `SHA256SUMS.txt` from [GitHub Releases](https://github.com/kaix777/kaixabank/releases) (direct link: [v2.3.2](https://github.com/kaix777/kaixabank/releases/tag/v2.3.2)) and verify the archive checksum.
2. Extract `Kaixabank-v2.3.2.zip` to any writable folder outside `Program Files`.
3. Open **`Kaixabank Launcher.exe`**.
4. Select the folder containing `game_scarlett_master.exe` in **Settings -> Game**, apply **Recommended** (or pick a preset), and click **`PLAY`**.

### In-Game Controls & Overlays
- `F10` — Toggle redesigned Kaixabank live settings overlay (bidirectionally synced with `settings.ini` and the launcher).
- `F9` — Toggle redesigned real-time FPS / FG cadence, frame time, internal-to-output resolution, CPU/GPU timing, and VRAM overlay.
- `F2` — Release or recapture mouse cursor for Mouse & Keyboard play (`bindings.ini`).
- `Alt + Enter` — Toggle borderless fullscreen mode.

---

## Recommended Settings & Tuning (RX 7000 / RTX 40)

| Profile | Ray Tracing | Upscaler & Output | Frame Generation | Pipeline Wait | Notes |
|---|---|---|---|---|---|
| **High FPS (60–120 FPS)** | `Full` or `Reduced` | `AMD FSR` / `DLSS` `Quality` (`1920x1080` native 1:1) | `2x` (`Enabled`) | `Auto` / `On` | Smooth high-refresh play with `turn_limit` and `FrameClock` 120 FPS support |
| **Cinematic (Locked 30 FPS)** | `Full` (RTGI) | `Quality` / `Balanced` | `Off` | `On` (`Full Wait`) | `30` FPS cap for maximum lighting fidelity |
| **1:1 Native Reference** | `Full` (RTGI) | `Off (Native TAA2)` (`3840x2160`) | `Off` | `Auto` / `On` | Uncompromised Series X reference configuration |

- **`Ray Tracing: Full` vs `Reduced`:** `Full` enables full RTGI and ray-traced lighting passes; `Reduced` retains key ray-traced passes while cutting BVH/RT shader cost significantly on RX 7000 and RTX 40 GPUs.
- **Native 1:1 Output:** With `Resolution = Auto` and `Borderless fullscreen`, Kaixabank automatically sizes the swapchain to match your rendered scene plane (`1920x1080` on 1080p monitors) while preserving the 4K UI plane for crisp, properly scaled HUD elements and normal cursor sizing.

---

## Portable Package Layout

```text
Kaixabank-v2.3.2/
├── Kaixabank Launcher.exe               Native Rust GUI launcher
├── bin/
│   ├── kaixabank.exe                    Xbox Series runtime & CLI tool
│   ├── bindings.ini                     Default input/keyboard mappings
│   ├── SDL3.dll                         SDL3 audio & controller runtime
│   ├── amd_fidelityfx_*.dll             AMD FidelityFX FSR / FG libraries
│   ├── D3D12/                           DirectX 12 Agility SDK (1.620.2)
│   └── shader-replace/                  104 verified shader replacements (104 primary + 104 portable .dxil)
├── cache/                               Local translated shader & pipeline cache
├── data/                                Local per-title settings.ini & saves
├── logs/                                Runtime logs & diagnostic exports
├── README.txt
├── NOTICE
├── LICENSE
└── VERSION
```

---

## Building from Source

### Prerequisites
- Windows 10/11 (x64) with MSVC Build Tools 2022 (`vcvars64.bat`)
- Rust toolchain (`1.88+`, edition `2024`)

### Test & Release Build (`x86-64-v3`)
```powershell
# Run full workspace test suite (repository asset policy, DXIL translator, D3D12 host, HLE, launcher)
cmd /c '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul && set RUSTFLAGS=-C target-cpu=x86-64-v3 && cargo test --workspace --offline --locked'

# Build optimized release binaries
cmd /c '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul && set RUSTFLAGS=-C target-cpu=x86-64-v3 && cargo build --release --offline --locked -p larp -p kaixabank-launcher'

# Package portable release archive (dist\Kaixabank-v2.3.2.zip + dist\SHA256SUMS.txt)
powershell -ExecutionPolicy Bypass -File scripts\package_release.ps1 -Version 2.3.2
```

---

## Credits & License

Licensed under the **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)** — see [LICENSE](LICENSE) and [NOTICE](NOTICE).  
Kaixabank builds upon open-source `GPL-3.0-or-later` Xbox Series compatibility, DXIL translation, and D3D12 runtime research (`larp`, `clancy-larp`, `vodka`, and `darner`). Third-party redistributables (Microsoft DirectX 12 Agility SDK, SDL3, AMD FidelityFX, NVIDIA DLSS/Streamline, and Intel XeSS) remain subject to their respective upstream licenses.
