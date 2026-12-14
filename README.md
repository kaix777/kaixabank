<p align="center">
  <img src="assets/logo.png" width="220" alt="Kaixabank Logo">
</p>

<h1 align="center">Kaixabank Launcher (v2.0.2)</h1>
<h3 align="center">A lightweight Windows x64 launcher and compatibility layer companion for game_scarlett_master.exe</h3>

<p align="center">
  <img src="assets/screenshot1.png" width="49%" alt="Kaixabank Launcher - Game & Runtime Setup">
  <img src="assets/screenshot2.png" width="49%" alt="Kaixabank Launcher - Visual Fidelity & Upscaling">
</p>
<p align="center">
  <em>Left: Game &amp; Runtime Setup with automatic GPU/VRAM/Resizable BAR detection and SHA-256 verified SDK status. Right: Visual Fidelity &amp; Upscaling with presets, AMD FSR 3.1/4.x, NVIDIA DLSS, Frame Generation, and Ray Tracing controls.</em>
</p>

---

## Overview

Kaixabank is a portable native Xbox Series X / Series S runtime (`kaixabank.exe`) and Windows x64 GUI launcher (`Kaixabank Launcher.exe`) designed to run unmodified builds of `game_scarlett_master.exe` directly on Windows PCs. The compatibility layer translates Xbox D3D12.X command streams and GFX10 shaders into standard host Direct3D 12 and DXIL, pairing Microsoft DirectX 12 Agility SDK `1.620.2`, SDL3 audio/input, and AMD FidelityFX / NVIDIA Streamline SDKs with per-hardware tuning.

> **Repository Policy:** This repository and its portable release archive contain no original game files, proprietary game code, saves, or local user configurations. Supply your own copy of `game_scarlett_master.exe`.

---

## Key Features

- **Native GUI Launcher (`Kaixabank Launcher.exe`):** Zero-install Rust (`eframe`/`egui`) interface with no WebView2 dependency, automatic GPU/VRAM/Resizable BAR detection, one-click **Recommended** setup, sidebar quick telemetry, SHA-256 verified optional SDK downloads, live streaming shader precompilation without blocking console windows, and a clickable **`STOP`** button (signaling `Local\KAIXABANK_STOP_<pid>` to flush pipeline caches during gameplay, or terminating the child process cleanly during precompilation).
- **Display & Scaling:** Defaults to Borderless Fullscreen startup (`LARP_DISPLAY_MODE=borderless`), selectable output resolutions (`1080p` / `1440p` / `4K`), optional `Real 1:1 Native Output` (`LARP_DISPLAY_SIZE`) to bypass forced 4K HUD scaling, `Native AA (1.0)` upscaler mode, and one-click presets (`Native (1:1 Series X)`, `Sharp & Smooth`, `Best picture`, `Balanced`, `Most FPS`).
- **Graphics & Upscaling:** Hardware `Ray Tracing` (`Full` RTGI, `Reduced`, `Off`), `AMD FSR` (`3.1.6` / `4.x`), `NVIDIA DLSS`, `Frame Generation` (`Off`, `2x`, `3x`, `4x`), `AMD Anti-Lag 2` / `NVIDIA Reflex`, explicit `frame_rate` limits (`15`–`240` FPS), and automatic `Xbox Series S` native TAA2 fallback (`upscaler=off`) to prevent FidelityFX black screens.
- **Shader & Pipeline Management:** Persistent translated shader/DXIL and host PSO caches, configurable `Pipeline Wait` behavior, dedicated background precompilation (`kaixabank.exe translate --pipelines`), and a `Full pipeline prewarm on launch` option (`LARP_PREWARM_ALL=1`) to eliminate driving traversal stutters after first warm-up.
- **Hardware-Aware Performance Tuning:** Single-queue RDNA 3 default on AMD (`0x1002`), native multi-queue async compute + direct list recording (`LARP_DEFER_LISTS=off`) + 4-worker PSO cap on NVIDIA (`0x10de`) to avoid driver lock contention, configurable `Submit Ahead` (`LARP_SUBMIT_AHEAD=0` default), *Enhanced Barrier* deduplication with RDNA 3 RT aliasing/hazard guards, Resizable BAR `GPU_UPLOAD_HEAP` fast-path, `LARP_ALLOCATOR` (`system` / `mimalloc`) A/B switch, and `x86-64-v3` release binaries (`lto = "fat"`, `codegen-units = 1`).

---

## Quick Start

1. Download `Kaixabank-v2.0.2.zip` and `SHA256SUMS.txt` from the [v2.0.2 Release](https://github.com/kaix777/kaixabank/releases/tag/v2.0.2) and verify the archive checksum.
2. Extract `Kaixabank-v2.0.2.zip` to any writable folder outside `Program Files`.
3. Open **`Kaixabank Launcher.exe`**.
4. Select the folder containing `game_scarlett_master.exe`, apply **Recommended** (or pick a preset), and click **`PLAY KAIXABANK`**.

### In-Game Controls & Overlays
- `F10` — Toggle live settings overlay (bidirectionally synced with `settings.ini` and the launcher).
- `F9` — Toggle real-time frame time, internal/output resolution, CPU/GPU timing, and VRAM overlay.
- `F2` — Release or recapture mouse cursor for Mouse & Keyboard play (`bindings.ini`).
- `Alt + Enter` — Toggle borderless fullscreen mode.

---

## Recommended Settings & Tuning (RX 7000 / RTX 40)

| Profile | Ray Tracing | Upscaler & Output | Frame Generation | Pipeline Wait | Notes |
|---|---|---|---|---|---|
| **High FPS (60+ FPS)** | `Reduced` | `AMD FSR 3.1` / `DLSS` `Performance` (`3840x2160`) | `2x` (`Enabled`) | `On` (`Full Wait`) | Highest smooth frame rate with RT reflections/shadows kept active |
| **Cinematic (Locked 30 FPS)** | `Full` (RTGI) | `Quality` / `Balanced` | `Off` | `On` (`Full Wait`) | `30` FPS cap for maximum lighting fidelity |
| **1:1 Native Reference** | `Full` (RTGI) | `Off (Native TAA2)` (`3840x2160`) | `Off` | `Auto` / `On` | Uncompromised `Native (1:1 Series X)` benchmark configuration |

- **`Ray Tracing: Full` vs `Reduced`:** `Full` enables full RTGI and ray-traced lighting passes; `Reduced` retains key ray-traced passes while cutting BVH/RT shader cost significantly on RX 7000 and RTX 40 GPUs.
- **Practical 1080p Sharpness Tip (`Sharp & Smooth`):** Selecting `3840x2160` output with `FSR 3.1 Performance` (`0.5` scale) renders the 3D scene internally at an exact `1920x1080` while outputting a crisp `2:1` integer downscale on 1080p monitors and preserving the original unscaled HUD sharpness. Alternatively, enable **`1080p 1:1 Crisp`** (`Real 1:1 Native Output`) on the `Display` tab for native `1920x1080` swap-chain output.

---

## Portable Package Layout

```text
Kaixabank-v2.0.2/
├── Kaixabank Launcher.exe               Native Rust GUI launcher
├── bin/
│   ├── kaixabank.exe                    Xbox Series runtime & CLI tool
│   ├── bindings.ini                     Default input/keyboard mappings
│   ├── SDL3.dll                         SDL3 audio & controller runtime
│   ├── amd_fidelityfx_*.dll             AMD FidelityFX FSR 3.1 / FG libraries
│   ├── D3D12/                           DirectX 12 Agility SDK (1.620.2)
│   └── shader-replace/                  Hand-authored / translated HLSL fixes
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

# Package portable release archive (dist\Kaixabank-v2.0.2.zip + dist\SHA256SUMS.txt)
powershell -ExecutionPolicy Bypass -File scripts\package_release.ps1
```

---

## Credits & License

Licensed under the **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)** — see [LICENSE](LICENSE) and [NOTICE](NOTICE).  
Kaixabank builds upon open-source `GPL-3.0-or-later` Xbox Series compatibility, DXIL translation, and D3D12 runtime research (`larp`, `clancy-larp`, `vodka`, and `darner`). Third-party redistributables (Microsoft DirectX 12 Agility SDK, SDL3, AMD FidelityFX, NVIDIA DLSS/Streamline, and Intel XeSS) remain subject to their respective upstream licenses.
