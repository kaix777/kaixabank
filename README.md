# kaixabank (`v1.3` — AMD RDNA 3 Edition)

High-performance Windows 11 D3D12 translation runtime (`kaixabank.exe`) and native Edge WebView2 graphical launcher (`kaixabank-launcher.exe`), built on the modern `larp` (`D3D12MA` + `shader_replace` + `by_hash`) architecture with a 100% native AMD RDNA 3 port targeting **AMD Ryzen 7 7800X3D + Radeon RX 7800 XT 16 GB**.

> **Zero-Asset Policy:** This repository contains source code, launcher scripts, replacement HLSL shader sources (`shaders/replace/`), and synthetic tests only. Game files, proprietary DLLs, compiled `.dxil` blobs, caches, and logs stay strictly outside the tree (`docs/asset-policy.md`). Always point `config.bat` / `LARP_GAME_DIR` to your own `your_executable.exe`.

---

## What Is New in `v1.3` (AMD RDNA 3 Edition)

1. **Xbox Series X Primary Target & Profile Cleanup:**
   - Switched primary and default console target to **Xbox Series X (`series-x`)** in `presets/1_Xbox_Series_X.bat`, `options.ini`, and `kaixabank-launcher.exe`, keeping **1920x1080**, **FSR Quality (`0.67`)**, **RCAS Sharpness (`0.50`)**, **FSR Frame Generation**, native **4K UI/HUD overlay plane** without ghosting, and **`LARP_RAY_TRACING=1`**.
   - Renamed the secondary profile to **Xbox Series S** (`presets/2_Xbox_Series_S.bat`, `series-s`).
2. **Upstream (`larp-main`), AMD (`larp-amd`) & `Gimzzy-Larp` Integrations:**
   - **AMD RDNA 3 & Shader Compiler:** Ported `amdgen`, AMD **Anti-Lag 2** (`antilag.rs`), `heap_first_lane`, `bvh_fences`, `DEFAULT_NO_LIVE_QUADS` + learned crash-recovery list (`no-live-quads-learned.txt`), opt-in `LARP_F16_NATIVE`, `cullfirst` culling-chain guard, and synced `shaders/replace/` (`view_heap_layout.hlsli`, `SHIFT_STRUCTURE`).
   - **Memory, Residency, Stability & Audio:** Ported `ownedslab` (`Priority::Elevated`), `residency` WDDM tiers, `tdr` logging, `xmem` low-4 GiB cushion, `rt.rs` `RwLock` + `live_parts`, `shadow.rs` 64 MiB `SNAPSHOT_POOL_KEPT` + AVX2 diffing, `byteviews` overflow guards, `apu`/`xasync`/`xgamesave`/`placement`/`dstorage` upstream updates, and `AudioMixUnlock` mixer lock fix.
3. **4-Lane Dynamic Pipeline Scheduler (`make.rs`):**
   - Split worker scheduling into 4 strict lanes (`requested_fast` -> `requested_compute` -> `queued_fast` -> `queued_compute`) with deduplicated `bump()` and `LARP_PIPELINE_WORKERS=8`: reserves up to 3 fast workers while graphics/mesh/cull PSOs are pending, and unlocks all 8 workers on compute once fast queues drain (`5,902` PSOs -> `0 dropped` / `0 being made`).
   - **Measured on RX 7800 XT + 7800X3D (`series-x`, `rt_mode=2` Full RTGI):** `30.24 FPS` avg (`33.79 ms/frame`, `4.31 ms` preparing, `5.56 ms` GPU), `1% low` avg `48.85 ms` (peak `220.2 ms`), `0` dropped pipelines, `0` crashes.

---

## Launch Profiles (`presets/`)

| Profile | Console Mode | Resolution | Upscaler & FG | Ray Tracing | Target |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `1_Xbox_Series_X.bat` | `series-x` | `1920x1080` | Native AMD FSR Quality (`0.67`) + FG (`RCAS 0.50`) | Full RTGI (`LARP_RAY_TRACING=1`) | Primary profile for RX 7800 XT + 7800X3D |
| `2_Xbox_Series_S.bat` | `series-s` | `1920x1080` | Native AMD FSR Quality (`0.67`) + FG (`RCAS 0.50`) | Full RTGI (`LARP_RAY_TRACING=1`) | Secondary lighter console profile |

Every setting can also be customized without touching `.bat` files in `options.ini`.

---

## Quick Start

1. Download `kaixabank-win64-znver4.zip` (Ryzen 7000/9000 AVX-512) or `kaixabank-win64-generic.zip` (`x86-64-v3` portable) from [GitHub Releases](https://github.com/kaix777/kaixabank/releases/tag/v1.3), or build from source with `.\build_and_sync.ps1`.
2. Ensure `D3D12\D3D12Core.dll` (via `cargo xtask agility`), `shader-replace\`, and `fidelityfx\` DLLs (`amd_fidelityfx_loader_dx12.dll`, `amd_fidelityfx_upscaler_dx12.dll`, `amd_fidelityfx_framegeneration_dx12.dll`) are present in your runtime folder.
3. Double-click `kaixabank-launcher.exe` (or `kaixabank.bat`) -> click `Browse...` (`your_executable.exe`) -> choose `Xbox Series X` or `Xbox Series S` -> click `PLAY`.
4. In-game shortcuts: `F2` / `~` free cursor & mouse look · `F9` performance overlay · `F10` live settings menu.

---

## Key Environment Switches

- `LARP_GAME_DIR`, `LARP_CACHE_DIR`, `LARP_DATA_DIR`, `LARP_FSR_PATH`, `LARP_SHADER_REPLACE`, `LARP_MNK_BINDINGS`
- `LARP_RESOLUTION` (`1920x1080`, `2560x1440`, `3840x2160`), `LARP_FRAME_RATE` (`30`, `40`, `60`), `LARP_RAY_TRACING` (`0` / `1`)
- `LARP_UPSCALER` (`fsr` / `off`), `LARP_UPSCALER_SCALE` (`0.67`), `KAIXABANK_SHARPNESS` (`0.50`), `LARP_FRAME_GENERATOR` (`fsr`), `LARP_FRAME_GENERATION` (`0`..`2`)
- `LARP_DSP_GAIN` (`1`), `LARP_DSP_CONVOLVE` (`1` / `0`), `LARP_PIPELINE_WAIT` (`0` / `1`), `LARP_PIPELINE_WORKERS` (`8`), `LARP_PREWARM_ALL` (`0` / `1`), `LARP_SUBRENDER_WORKERS` (`5`), `LARP_KEYBOARD` (`1` / `0`), `LARP_MOUSE_SENS` (`1.0`), `LARP_HOST_MAX_WAVE` (`32` / `64`), `LARP_SKIP_PIPELINES` (`240cb516c1af0bc3`), `LARP_LOG`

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