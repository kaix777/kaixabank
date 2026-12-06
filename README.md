# kaixabank (`v1.0` — AMD Edition)

High-performance Windows 11 D3D12 translation runtime (`kaixabank.exe`) and native Edge WebView2 graphical launcher (`kaixabank-launcher.exe`), built on the modern `larp` (`D3D12MA` + `shader_replace` + `by_hash`) architecture with `Gimzzy-Larp` stability/performance optimizations and a **100% native AMD RDNA 3 port** targeting **AMD Ryzen 7 7800X3D + Radeon RX 7800 XT 16 GB**.

> **Zero-Asset Policy:** This repository contains source code, launcher scripts, replacement HLSL shader sources (`shaders/replace/`), and synthetic tests only. Game files, proprietary DLLs, compiled `.dxil` blobs, caches, and logs stay strictly outside the tree (`docs/asset-policy.md`). Always point `config.bat` / `LARP_GAME_DIR` to your own `your_executable.exe`.

---

## What Is New in `v1.0` (AMD Edition)

1. **Modern `larp` Engine Architecture + `D3D12MA` & Replacement Shaders:**
   - Integrated `larp-core`, `larp-pe`, `larp-loader`, `larp-hle`, `larp-gpu` (AMD `D3D12MemoryAllocator`, Enhanced Barriers, RT acceleration structures), `larp-shader` (`by_hash` Wave32/Wave64 lowering), `larp-formats`, `larp-pipeline`, `larp-game`, `larp-tracy`, and `shaders/replace/` (`.hlsl`, `.views`, `.interface`).
   - D3D12 Agility SDK `1.620.2` (`D3D12Core.dll`) automatically staged alongside `kaixabank.exe` on sync via `cargo xtask agility`.
2. **100% Native AMD RDNA 3 GPU Path (`RX 7800 XT` + `7800X3D`):**
   - High-performance discrete DXGI adapter selection (`IDXGIFactory6` / `DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE`) ensures the Radeon RX 7800 XT 16 GB is always chosen ahead of integrated RDNA 2 graphics.
   - Clean non-NVIDIA decoupling (`VendorId != 0x10DE`): `dlss.rs`, `dlssfg.rs`, `streamline.rs`, `reflex.rs`, `nvprofile.rs`, and `aftermath.rs` bypass NGX/NVAPI/Streamline probes cleanly and prioritize native **AMD FidelityFX (`ffx.rs` / `fsr.rs` / `fsrfg.rs`)** upscaling and frame generation.
   - RDNA 3 `Wave32` / `Wave64` control (`LARP_HOST_MAX_WAVE`) and intra-batch BLAS-to-TLAS UAV barrier hardening in `rt.rs` to prevent driver TDR timeouts when hardware Ray Tracing is enabled.
   - Clean `LARP_RAY_TRACING=0|1` toggle (and `ray_tracing = on|off` in `options.ini`) between Series S performance mode and Series X fidelity mode.
3. **Ported `Gimzzy-Larp` Optimizations & Clean Shutdown:**
   - Audio DSP clipping & reverb controls: `LARP_DSP_GAIN=1` default (prevents TV/phone audio clipping) and `LARP_DSP_CONVOLVE=0|1`.
   - Pipeline wait control (`LARP_PIPELINE_WAIT=0` / `shader_wait = skip` by default in `options.ini` and both presets), automatic `>5s` slow PSO driver compilation logging (hash + kind + shaders + elapsed time), and on-demand PSO compilation (`LARP_PREWARM_ALL=0` by default) to avoid queuing 84k+ unused background pipelines at startup.
   - **AMD ~50k PSO Wall Fix (`make.rs`, `blobs.rs`):** Capped default RDNA compiler concurrency at **6 threads** (`LARP_PIPELINE_WORKERS=6`) to prevent Adrenalin compiler contention past ~50k PSOs, gated `DONE` condvar wakeups on active waiters, sharded the pending blob map 16 ways, cached `00..ff` blob shard directories, and deferred heavy `created-pipelines.bin` / `created-shaders.bin` flushes until the blob writer queue is idle or at clean shutdown (`Ctrl+C`).
   - Keyboard & sensitivity controls (`LARP_KEYBOARD=0|1`, `LARP_MOUSE_SENS=<float>`) alongside `bindings.ini` (`LARP_MNK_BINDINGS`).
   - Clean shutdown via `Ctrl+C` and `Local\KAIXABANK_STOP_<pid>` (`install_console_shutdown`) to flush pipeline caches on exit.

---

## Launch Profiles (`presets/`)

| Profile | Console Mode | Resolution | Upscaler & FG | Ray Tracing | Target |
|---|---|---|---|---|---|
| **`1_RX_7800_XT.bat`** | `series-s` | `1920x1080` | Native AMD FSR + FSR FG | `LARP_RAY_TRACING=1` (`ON`) | Maximum fluid FPS & RTGI lighting in dense city/highway |
| **`2_Xbox_Series_X.bat`** | `series-x` | `1920x1080` | Native AMD FSR + FSR FG | `LARP_RAY_TRACING=1` (`ON`) | Full Xbox Series X visual fidelity with RT enabled |

Every setting can also be customized without touching `.bat` files in `options.ini` (`frame_rate`, `resolution`, `ray_tracing`, `stream_budget`, `recording_threads`, `audio_gain`, `audio_reverb`, `keyboard`, `mouse_sensitivity`, `shader_wait`).

---

## Quick Start

1. Download **`kaixabank-win64-znver4.zip`** (Ryzen 7000/9000 AVX-512) or **`kaixabank-win64-generic.zip`** (`x86-64-v3` portable) from GitHub Releases, or build from source with `.\build_and_sync.ps1`.
2. Ensure `D3D12\D3D12Core.dll` (via `cargo xtask agility`), `shader-replace\`, and `fidelityfx\` DLLs (`amd_fidelityfx_loader_dx12.dll`, `amd_fidelityfx_upscaler_dx12.dll`, `amd_fidelityfx_framegeneration_dx12.dll`) are present in your runtime folder.
3. Double-click **`kaixabank-launcher.exe`** (or **`kaixabank.bat`**) -> click **`Select your_executable.exe`** -> choose **`RX 7800 XT`** or **`Xbox Series X`** -> click **`PLAY`**.
4. In-game shortcuts: **`F2` / `~`** free cursor & mouse look · **`F9`** performance overlay (`LARP_PERF_OVERLAY`) · **`F10`** live settings menu.

---

## Key Environment Switches

- `LARP_GAME_DIR`, `LARP_CACHE_DIR`, `LARP_DATA_DIR`, `LARP_FSR_PATH`, `LARP_SHADER_REPLACE`, `LARP_MNK_BINDINGS`
- `LARP_RESOLUTION` (`1920x1080`, `2560x1440`, `3840x2160`), `LARP_FRAME_RATE` (`30`, `40`, `60`), `LARP_RAY_TRACING` (`0` / `1`)
- `LARP_UPSCALER` (`fsr` / `off`), `LARP_UPSCALER_SCALE`, `LARP_SHARPENING`, `LARP_FRAME_GENERATOR` (`fsr`), `LARP_FRAME_GENERATION` (`0`..`2`)
- `LARP_DSP_GAIN` (`1`), `LARP_DSP_CONVOLVE` (`1` / `0`), `LARP_PIPELINE_WAIT` (`0` / `1`), `LARP_PIPELINE_WORKERS` (`6`), `LARP_PREWARM_ALL` (`0` / `1`), `LARP_SUBRENDER_WORKERS` (`8`), `LARP_KEYBOARD` (`1` / `0`), `LARP_MOUSE_SENS` (`1.0`), `LARP_HOST_MAX_WAVE` (`32` / `64`), `LARP_SKIP_PIPELINES` (`240cb516c1af0bc3`), `LARP_LOG`

---

## Building from Source

```powershell
# 1. Fetch D3D12 Agility SDK 1.620.2 and verify asset policy
cargo xtask agility
cargo xtask policy

# 2. Build kaixabank.exe (znver4 or x86-64-v3) & kaixabank-launcher.exe and sync to runtime folder
.\build_and_sync.ps1

# 3. Run full workspace test suite
cargo test --workspace --offline --locked
```

License: [GNU GPL v3 or later](LICENSE).
