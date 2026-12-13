# Kaixabank

**Native Xbox Series X / Series S runtime and portable Windows launcher (`v2.0.0`)** engineered in Rust for Direct3D 12 hosts.

Kaixabank translates and executes unmodified Xbox Series console titles directly on Windows x86-64 hardware with **1:1 visual fidelity to Xbox Series X** — preserving native lighting, ray tracing, draw distances, global illumination, shadows, and reflections without quality downgrades.

---

## Key Features

- **1:1 Console Fidelity:** Zero visual shortcuts or geometry/lighting/LOD stripping. Includes built-in **Native (1:1 Series X)** preset (`LARP_UPSCALER=off`, `LARP_FRAME_GENERATION=0`, `LARP_RAY_TRACING=full`) and the native **Series S TAA2 fallback** to prevent FidelityFX black screens.
- **High-Throughput D3D12 Architecture:** Multi-threaded `subrender` command recording (bounded dynamically to CPU topology), *Enhanced Barrier* coalescing & global resource deduplication, Resizable BAR (`GPU_UPLOAD_HEAP`) fast-path, D3D12MA pool allocation, and zero-stall shader/pipeline warmup (`LARP_WARM_MANIFEST`).
- **AMD, NVIDIA & Intel Tuned:** Runtime vendor detection across AMD RDNA 2/3/4 (Anti-Lag 2, Wave32/64, RDNA3 RT hazard guards), NVIDIA Turing/Ampere/Ada/Blackwell (Reflex, DLSS, Streamline FG, driver profile tuning), and Intel Arc.
- **Zero-Install Portable Launcher (`Kaixabank Launcher.exe`):** Native Rust `eframe`/`egui` desktop app (no WebView2 runtime required) with 1-step setup, automatic hardware recommendations, live telemetry/status panel, optional SHA-256 verified SDK downloads (Agility SDK, SDL3, FSR, DLSS, Streamline, XeSS), A/B runtime toggles (`LARP_DEFER_LISTS`, `LARP_SUBMIT_AHEAD`, `LARP_ALLOCATOR`, `LARP_WARM_MANIFEST`), and bidirectional `F10` settings sync.

---

## 1-Step Installation (Portable Release)

1. Download and extract `Kaixabank-v2.0.0.zip` anywhere outside `Program Files`.
2. Open **`Kaixabank Launcher.exe`**.
3. Select the folder containing `game_scarlett_master.exe`.
4. Click **Recommended** (optional) and press **PLAY KAIXABANK**.

### In-Game Controls & Overlays
- **`F10`** — Open/close the live settings overlay (`settings.ini` stays synced with the launcher).
- **`F9`** — Toggle real-time frame pacing, CPU/GPU timing, and VRAM/pool overlay.
- **`F2`** — Free or recapture cursor for Mouse & Keyboard play (`bindings.ini`).
- **`Alt + Enter`** — Toggle borderless fullscreen mode.

---

## Building & Packaging from Source

### Prerequisites
- Windows 10/11 (x64) with MSVC Build Tools 2022 (`vcvars64.bat`)
- Rust toolchain (`1.88+`, edition `2024`)

### Build & Test
```powershell
# Initialize MSVC environment
cmd /c '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" && set RUSTFLAGS=-C target-cpu=x86-64-v3 && cargo test --workspace --locked'

# Create portable release folder (dist\Kaixabank-v2.0.0\) + zip + SHA256SUMS.txt
powershell -ExecutionPolicy Bypass -File scripts\package_release.ps1
```

### Runtime A/B Switches (`Kaixabank Launcher` -> *Advanced*)
| Variable | Purpose |
| :--- | :--- |
| `LARP_DEFER_LISTS` | Deferred D3D12 command list recording (`1` / `0`) |
| `LARP_SUBMIT_AHEAD` | Submit-ahead command queue overlap (`1` / `0`) |
| `LARP_ALLOCATOR` | Host heap allocator (`system` / `mimalloc`) |
| `LARP_WARM_MANIFEST` | Startup PSO/shader warm manifest (`1` / `0` / `verify`) |
| `LARP_SUBRENDER_WORKERS` | Override recording worker thread budget |
| `LARP_RESOLUTION` / `LARP_FRAME_RATE` | Output resolution and custom FPS cap (`15`–`240`) |

All `LARP_*` switches also accept `KAIXABANK_*` aliases cleanly while keeping `larp_hle::settings` output compatible with automated verification harnesses (`verify.ps1`).

---

## Credits & License

Licensed under the **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)** — see [LICENSE](LICENSE) and [NOTICE](NOTICE).  
Kaixabank builds upon open-source GPL-3.0-or-later Xbox Series runtime, DXIL translation, and D3D12 execution research from the open-source community (including upstream `larp`, `clancy-larp`, `vodka`, and `darner` technical references).  
Optional vendor SDK downloads (Microsoft D3D12 Agility SDK, SDL3, AMD FidelityFX, NVIDIA DLSS/Streamline, Intel XeSS) remain governed by their respective upstream licenses.
