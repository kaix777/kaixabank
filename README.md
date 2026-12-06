# kaixabank (`v1.2` — AMD RDNA 3 Edition)

High-performance Windows 11 D3D12 translation runtime (`kaixabank.exe`) and native Edge WebView2 graphical launcher (`kaixabank-launcher.exe`), built on the modern `larp` (`D3D12MA` + `shader_replace` + `by_hash`) architecture with a 100% native AMD RDNA 3 port targeting **AMD Ryzen 7 7800X3D + Radeon RX 7800 XT 16 GB**.

> **Zero-Asset Policy:** This repository contains source code, launcher scripts, replacement HLSL shader sources (`shaders/replace/`), and synthetic tests only. Game files, proprietary DLLs, compiled `.dxil` blobs, caches, and logs stay strictly outside the tree (`docs/asset-policy.md`). Always point `config.bat` / `LARP_GAME_DIR` to your own `your_executable.exe`.

---

## What Is New in `v1.2` (AMD RDNA 3 Edition)

1. **Visual Quality & 4K UI Plane:**
   - Default **FSR Quality (`0.67`)** + **RCAS Sharpness (`0.50`)** in `1_RX_7800_XT.bat` and launcher defaults for sharper textures and foliage.
   - Restored native **4K UI/HUD overlay plane** without FSR ghosting.
   - Safe `When::Start` guard when toggling `Ray tracing: off` in `F10` to prevent hot-teardown TDRs (`0x887A0006`).
2. **Performance, VRAM & Smart Precompilation:**
   - **Smart background precompilation (`make.rs`):** Eliminated ~27k unused background PSO variants so workers finish before entering the world.
   - **VRAM & D3D12 efficiency:** `place_limit` raised to `90%` on `>=12 GB` GPUs (`cardmem.rs`), D3D12 fixed-function state deduplication (`draw.rs` / `host.rs`), stack-allocated barrier buffers (`list.rs`), and reduced descriptor staging churn (`stage.rs`).
   - **Measured on RX 7800 XT + 7800X3D:** ~40 (80) FPS balcony / ~33-34 (66-68) FPS city, `1% low` 24-25 FPS, `preparing` 2.5-4.3 ms.
3. **Stability & Shader Fixes:**
   - Fixed null entity-box views on line 0 of the fed heap in `CS_ShadowTileClassify` (`FED_PREFIX` in `shadow.rs`).
   - Separated `SWAP_PRESENT` from `PRESENTING` in `dlssfg.rs` and added persistent stack dumps to `stalls.log`.
   - Native Wave64 lowering fixes (`lower.rs`) for volumetric compute shaders (`CS_TransmissionVolumetrics*`) and clean `LARP_SKIP_PIPELINES` handling in `execute_indirect`.

---

## Launch Profiles (`presets/`)

| Profile | Console Mode | Resolution | Upscaler & FG | Ray Tracing | Target |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `1_RX_7800_XT.bat` | `series-s` | `1920x1080` | Native AMD FSR Quality (`0.67`) + FG | `reduced` (`LARP_RAY_TRACING=1`) | Best FPS + visual sharpness on RX 7800 XT |
| `2_Xbox_Series_X.bat` | `series-x` | `1920x1080` | Native AMD FSR + FG (`RCAS 0.50`) | Full RTGI (`LARP_RAY_TRACING=1`) | Full Xbox Series X fidelity |

Every setting can also be customized without touching `.bat` files in `options.ini`.

---

## Quick Start

1. Download `kaixabank-win64-znver4.zip` (Ryzen 7000/9000 AVX-512) or `kaixabank-win64-generic.zip` (`x86-64-v3` portable) from [GitHub Releases](https://github.com/kaix777/kaixabank/releases/tag/v1.2), or build from source with `.\build_and_sync.ps1`.
2. Ensure `D3D12\D3D12Core.dll` (via `cargo xtask agility`), `shader-replace\`, and `fidelityfx\` DLLs (`amd_fidelityfx_loader_dx12.dll`, `amd_fidelityfx_upscaler_dx12.dll`, `amd_fidelityfx_framegeneration_dx12.dll`) are present in your runtime folder.
3. Double-click `kaixabank-launcher.exe` (or `kaixabank.bat`) -> click `Select your_executable.exe` -> choose `RX 7800 XT` or `Xbox Series X` -> click `PLAY`.
4. In-game shortcuts: `F2` / `~` free cursor & mouse look · `F9` performance overlay · `F10` live settings menu.

---

## Key Environment Switches

- `LARP_GAME_DIR`, `LARP_CACHE_DIR`, `LARP_DATA_DIR`, `LARP_FSR_PATH`, `LARP_SHADER_REPLACE`, `LARP_MNK_BINDINGS`
- `LARP_RESOLUTION` (`1920x1080`, `2560x1440`, `3840x2160`), `LARP_FRAME_RATE` (`30`, `40`, `60`), `LARP_RAY_TRACING` (`0` / `1`)
- `LARP_UPSCALER` (`fsr` / `off`), `LARP_UPSCALER_SCALE` (`0.67`), `KAIXABANK_SHARPNESS` (`0.50`), `LARP_FRAME_GENERATOR` (`fsr`), `LARP_FRAME_GENERATION` (`0`..`2`)
- `LARP_DSP_GAIN` (`1`), `LARP_DSP_CONVOLVE` (`1` / `0`), `LARP_PIPELINE_WAIT` (`0` / `1`), `LARP_PIPELINE_WORKERS` (`6`), `LARP_PREWARM_ALL` (`0` / `1`), `LARP_SUBRENDER_WORKERS` (`5`), `LARP_KEYBOARD` (`1` / `0`), `LARP_MOUSE_SENS` (`1.0`), `LARP_HOST_MAX_WAVE` (`32` / `64`), `LARP_SKIP_PIPELINES` (`240cb516c1af0bc3`), `LARP_LOG`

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

License: [GNU GPL v3 or later](https://github.com/kaix777/kaixabank/blob/main/LICENSE).