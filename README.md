# kaixabank

![Rust](https://img.shields.io/badge/Rust-1.88%20(Edition%202024)-orange?logo=rust)
![Platform](https://img.shields.io/badge/Platform-Windows%2011%20x64-0078D6?logo=windows)
![Graphics](https://img.shields.io/badge/API-DirectX%2012-107C10)
![Target](https://img.shields.io/badge/Target-AMD%20RDNA%203%20(znver4)-ED1C24)
![License](https://img.shields.io/badge/License-GPL--3.0--or--later-blue)

**`kaixabank`** is an open-source Windows x64 DirectX 12 translation and compatibility runtime written in Rust (branch `win11-7800xt-opt`, forked from `RAZDA4A-XEN`). It executes user-supplied Xbox Series executables natively on Windows 11 with a focused engineering pipeline targeting **AMD Ryzen 7 7800X3D (`znver4`)** and **AMD Radeon RX 7800 XT (16 GB VRAM)** at **`1920x1080`**.

> **Zero-Asset Policy:** This repository contains source code, build tooling, and launch presets only. No game files, proprietary executables, decrypted assets, shader dumps, or console SDK headers are included or distributed.

---

## Overview & Architecture

At runtime, `kaixabank` maps the user-supplied title image into native x86-64 memory, routes console OS and storage calls through HLE shims (`victory-hle`), translates Xbox D3D12.X command lists and memory models onto host Windows DirectX 12 (`victory-gpu`), and lowers console shader containers into host DXIL (`victory-shader`) backed by an on-disk pipeline cache (`cache/`). See [`docs/architecture.md`](docs/architecture.md) for the full crate map and import resolution model.

```text
user files (outside repo)             kaixabank runtime
─────────────────────────             ─────────────────────────────────────────
title executable ──► victory-loader ─► native x86-64 image + TLS/crash hooks
                                            │ imports & console APIs
                                            ▼
                                       victory-hle ──► host Windows APIs / DirectStorage
                                            │ D3D12.X command lists & heaps
                                            ▼
                                       victory-gpu ──► host DirectX 12 (RX 7800 XT)
                                            │ pipeline creation & warm-up
                                            ▼
                                       victory-shader ◄─► on-disk cache/
```

### Workspace Crates

| Crate | Responsibility |
|---|---|
| [`apps/victory`](apps/victory) | CLI front end (`run`, `warm`, `census`, `inspect`, `translate`, `replay`) |
| [`crates/victory-core`](crates/victory-core) | Configuration, outside-repo path enforcement, logging |
| [`crates/victory-pe`](crates/victory-pe) | Read-only PE32+ and import-library parser |
| [`crates/victory-loader`](crates/victory-loader) | Title image mapping, TLS redirection, stack/crash reporting |
| [`crates/victory-hle`](crates/victory-hle) | Console OS/runtime shims (`xmem`, `dstorage`, `fidelityfx`, `gameinput`) |
| [`crates/victory-gpu`](crates/victory-gpu) | D3D12.X translation, descriptor heaps, `RelayFetch`, FSR/FG3 presentation |
| [`crates/victory-shader`](crates/victory-shader) | SSA IR, structurization, resource tracing, and DXIL emission |
| [`crates/victory-formats`](crates/victory-formats) | GPU texture tiling/detiling, BCPack, XMA/Opus codecs |
| [`crates/victory-pipeline`](crates/victory-pipeline) | Converter traits and content-addressed asset cache |
| [`crates/victory-game`](crates/victory-game) | Title-specific format/build hooks |
| [`xtask`](xtask) | Clean-room asset-policy verifier (`policy`), Agility SDK fetcher, git hooks |

### 5 Implemented Architectural Milestones

Development on `win11-7800xt-opt` follows [`ROADMAP.md`](ROADMAP.md) to eliminate CPU descriptor overhead, WDDM allocation hitches, and GPU idle stalls:

1. **Milestone 1 — Content-Addressed Descriptor Pipeline (`victory-thin`):**
   Decouples dynamic descriptor table caching (`fresh_tables`, `n <= 64`) from transient ring-buffer virtual addresses using content hashing (`(heap_this, 0, n, hash)`), expands `direct_srv`/`srv_readable` caches (`1024` entries), widens `CopyBatch` (`CAP = 256`), and routes inline CBVs (`VICTORY_PORT_CBV=0`) through a per-thread CPU staging heap (`BatchStage`, `512` slots) into draw-scoped contiguous `CopyDescriptors` batches.
2. **Milestone 2 — Graphics Fidelity, DX12 Barriers, `victory-shader`, & FSR 4 / FG 3:**
   Enforces `twin_use` / `pass_plane` state preservation around `State::bind` (`restore_after_plane_pass`); decodes `D3D12_BARRIER_GROUP` (`D3D12_TEXTURE_BARRIER` / `D3D12_BARRIER_LAYOUT`) in `barrier_groups` plus `clear_rtv`/`clear_dsv` host write tracking; fixes `CubeArray` slice extraction (`f & 7`), BFS-scoped `fence_only` barrier reachability, and integer `d16` image-load guards in `victory-shader` (`TRANSLATOR_VERSION = 4` intact); sanitizes FSR 4.1.2 `fov` / `viewSpaceToMetersFactor` and adds `bad_dt` hysteresis (`2000 ms`) in FG 3.1.6.
3. **Milestone 3 — Event-Driven `TextureQueue`, `heap_buffer_pass`, & `heap_sync`:**
   Replaces full `BTreeMap` scans with an `O(due)` frame-bucketed `TextureQueue` (`HashMap<u32, Waiting>` + `BTreeMap<u64, Vec<u32>>`) and incremental census counters; consolidates `heap_textures` into two lock acquisitions per pass (`texture_slots_due_batched` / `texture_slots_finish`) with `REMAPPED`/`PAGE_WRITTEN` wakeups on sleeping unmapped slots; moves `heap_buffer_pass` filtering onto `victory-views` workers (`each_view`, up to 8 threads) with `mirror_sweep` and vectorized `CopyBatch::copy_runs`.
4. **Milestone 4 — Unified 64 MiB D3D12 Arena Suballocator (`pool::buffer`):**
   Suballocates `Upload`, `Shared` (`WRITE_BACK` L0), and `MappedCard` (`GPU_UPLOAD`) buffers via 64 KiB-aligned `CreatePlacedResource` over persistent 64 MiB `ID3D12Heap` arenas with COM `SetPrivateDataInterface` reclamation (`ReclaimTarget`, `VICTORY_BUFFER_POOL`), plus 512-byte aligned `HostList::upload_scratch` for `texture::prefill_levels`.
5. **Milestone 5 — 3-Slot `RelayFetch` Ring, 4 KiB `copy_stale`, & `submit_with` Snapshot:**
   Converts `RelayFetch` into an asynchronous 3-slot ring (`[RelayFetchSlot; 3]`) overlapping DMA copies with CPU shadow landing (`relay_land`), unifies `card_steps_with_snapshot` inside `submit_with`, and adds lazy 4 KiB (`KERNEL_PAGE`) sub-page tracking in `CopiedState::sub` alongside `(largest, exact)` `RangedCache`.

> **Post-Milestone 5 Correctness Fixes (Blocks 29–30):** Resolved a dynamic descriptor slot leak in `State::alloc_dynamic` and `list.defer_constants` (passing `&Heap` instead of `&HostHeap`), silenced `#[cfg(test)]` `dead_code` warnings in `victory-shader`, and fence-gated + zero-initialized recycled `pool::buffer` arenas (`BUFFER_REST = 1000 ms`, `FINISHED` watermark; `CardUav` kept on OS-zeroed `CreateCommittedResource`).

---

## Current Status & Real Benchmarks

All figures below come directly from recorded logs on the reference testbed:
**AMD Ryzen 7 7800X3D (8C/16T, `znver4`) · 32 GB DDR5 · AMD Radeon RX 7800 XT (16 GB VRAM) · Windows 11 Pro Build 26300 · `1920x1080`** (Series S base preset, FSR 4.1.2 + FG 3.1.6 HUDLess, RT OFF, `VICTORY_PORT_CBV=0`).

### Build & Verification Status

| Check | Status | Notes |
|---|---|---|
| Release Build (`znver4`) | **Passing** | `cargo build --release --locked -p victory` compiles with **0 warnings** |
| Asset Policy (`cargo xtask policy`) | **Passing** | Static allowlist verified across all tracked files |
| Runtime & Compiler Unit Tests | **Passing** | **1,187 passed, 0 failed** (47 ignored benchmarks/optional) across `victory` + all `victory-*` crates (`--test-threads=1`) |
| `xtask` Self-Tests | **10 / 11 passing** | `policy::tests::repository_passes_policy` passes; `switches::documented_switches_are_read` flags only a pre-existing upstream reference in [`docs/integration-community-prs.md`](docs/integration-community-prs.md) |

### Measured Runtime Baseline vs. Milestone Targets ([`ESTADO.md`](ESTADO.md) & [`ROADMAP.md`](ROADMAP.md))

| Metric | Block 23 Baseline (Active `draws >= 2500`) | Pre-Milestone Highway Audit (`draws >= 9000`) | Milestone 1–5 Target |
|---|---|---|---|
| **Native FPS (`SUBMIT_TRACE` / Pacing)** | `21.58 FPS` (`48.48 ms`) | `17.13 FPS` (`59.50 ms`, `9,595` draws) | `> 30 FPS` (`< 33 ms`) |
| **1% Low / Spikes `> 100 ms`** | `10.23 FPS` (`122.20 ms`) | `9.42 FPS` (`112.7 ms`, `49` spikes100) | `> 24 FPS` 1% low, `0` alloc hitches |
| **GPU Busy (`card clock busy`)** | `65.52%` (`18.25 ms` idle) | `59.4%` (`24.76 ms` idle) | `> 90%` sustained |
| **`draw_bind` (`victory-list-*`)** | — (`209.11 ms` in pre-H1 audit) | `284.86 ms` (`tables = 211.02 ms`) | `< 80 ms` |
| **`PHASE2_SUB` (`victory-submit`)** | `33.14 ms` (`ref_front = 14.11 ms`) | `40.81 ms` (`ref_front = 17.57 ms`) | `< 14 ms` |
| **`d3d[alloc]` (`CreateCommittedResource`)** | `4.81 ms/f` (peaks `152–676 ms`) | `10.74 ms/f` (`139–236` hitches `>= 10 ms`) | `~0 ms` (arena suballocation) |
| **Log Stability (`WARN` / `ERROR`)** | **`0 WARN / 0 ERROR`** (50,820 lines) | — | `0 WARN / 0 ERROR` |

### Known Limitations
- **Post-Block 30 Runtime Re-Benchmark Pending:** Milestones 1–5 and the Block 29–30 fixes (`0358e7f`, `725315c`) are verified at unit-test and release-build level; a fresh long-session highway/city runtime capture on `725315c` is still pending to measure final post-fix FPS and `draw_bind`/`d3d[alloc]` deltas.
- **CPU Draw Submission Ceiling:** Dense city/highway scenes (`>= 9,000` draws/frame) remain CPU-bound in command/descriptor recording prior to GPU submission.
- **Hardware & Feature Scope:** Tuned specifically for **AMD RDNA 3 / 16 GB VRAM / 32 GB RAM / Windows 11**. Hardware Ray Tracing is disabled by default in `1_RX_7800_XT.bat`, and NVIDIA / Intel GPUs are not targeted by this branch.

---

## Building from Source

### Prerequisites
- **OS & Toolchain:** Windows 11 x64 (`x86_64-pc-windows-msvc` MSVC toolchain; Rust version pinned in [`rust-toolchain.toml`](rust-toolchain.toml))
- **D3D12 Agility SDK:** Fetch once per fresh checkout via `cargo xtask agility`

### Build & Verification Commands

```powershell
# 1. Verify clean-room asset policy (mandatory before commits)
cargo xtask policy

# 2. Run offline locked unit tests
cargo test --offline --locked -p victory-formats --lib texture::
cargo test --offline --locked -p victory-hle --lib -- xmem:: gameinput:: fidelityfx::
cargo test --offline --locked -p victory-gpu --lib -- --test-threads=1
cargo test --offline --locked -p victory-shader --lib

# 3. Build optimized Zen 4 release binary
$env:RUSTFLAGS = "-C target-cpu=znver4"
cargo build --release --locked -p victory

# 4. Build standalone Edge WebView2 GUI launcher
cargo build --release --offline --locked --manifest-path launcher\app\Cargo.toml
```

Output binaries: `target\release\victory.exe` (local sync helper [`build_and_sync.ps1`](build_and_sync.ps1) copies it as `kaixabank.exe` and verifies SHA-256) and `launcher\app\target\release\kaixabank-launcher.exe`.

### Packaging & GitHub Releases

Prebuilt Windows x64 archives (`kaixabank-win64-znver4.zip` for Zen 4/5 AVX-512 CPUs and `kaixabank-win64-generic.zip` for portable `x86-64-v3` AVX2 CPUs) are generated cleanly via [`publish_release.ps1`](publish_release.ps1) containing `kaixabank-launcher.exe`, `kaixabank.exe`, the [`launcher/`](launcher/) fallback scripts, `presets/`, `README.md`, and `LICENSE`.

### Graphical Launcher & Launch Presets (`launcher/`, `presets/`)

- **[`kaixabank-launcher.exe`](launcher/app):** Standalone Windows 11 Edge WebView2 GUI (`launcher/app/`, zero external DLLs) with procedural Neon Sunset SVG/Canvas backdrop, live environment & shader-cache health checks, profile selector, `config.bat` executable browser, one-click `logs/last_run.log` opener, embedded `CHANGELOG.md` modal, and GitHub Releases update check.
- **Fallback CLI Presets (`presets/`):** Both presets use UTF-8 without BOM + CRLF (`\r\n`), fix `VICTORY_PORT_CBV=0`, preserve the disk shader cache (`cache/`), and assume an external `config.bat` pointing to your local `GAME_EXE` and `GAME_DIR`:

| Preset | Base Mode | Purpose |
|---|---|---|
| [`presets/1_RX_7800_XT.bat`](presets/1_RX_7800_XT.bat) | `series-s` | Primary `1920x1080` RX 7800 XT profile: FSR 4.1.2 (`sharpness=0.35`), FG 3.1.6 HUDLess (`ahead=1`), 8C/16T worker tuning, VRAM/Shared/Commit containment (`VICTORY_TEXTURE_ROOM_PERCENT=95`) |
| [`presets/2_Xbox_Series_X.bat`](presets/2_Xbox_Series_X.bat) | `series-x` | Console-fidelity `series-x` baseline with FSR 4.1.2 + FG 3.1.6 HUDLess (`ahead=1`) and `VICTORY_FILE_PHYSICAL=auto` |

Runtime controls: `F2` or `~` toggles mouse-look, `F3` toggles the telemetry HUD, `F1` opens the live tuning menu, and `Ctrl+C` performs a clean pipeline-cache flush and shutdown.

---

## Roadmap & Changelog

- [`ROADMAP.md`](ROADMAP.md) — Architectural bottleneck analysis, Milestone 1–5 status, and post-Block 30 next steps.
- [`CHANGELOG.md`](CHANGELOG.md) — Clean history grouped by architectural milestones and optimization blocks.
- [`ESTADO.md`](ESTADO.md) — Detailed engineering log covering Blocks 1–30, commit hashes, SHA-256 checksums, and session telemetry.
- [`docs/architecture.md`](docs/architecture.md) · [`docs/replay.md`](docs/replay.md) · [`docs/asset-policy.md`](docs/asset-policy.md) — Subsystem internals, GPU capture/replay, and Rule #1 enforcement.

---

## Legal Disclaimer

`kaixabank` is a technical and educational compatibility runtime project distributed under the **GNU General Public License v3.0 or later** ([`LICENSE`](LICENSE)).

- This repository contains **zero proprietary game files, executables, decrypted assets, shader dumps, or console SDK headers**.
- Users must supply their own lawfully obtained files stored outside the repository tree (`docs/asset-policy.md`), verified statically via `cargo xtask policy`.
- No affiliation with or endorsement by any console manufacturer, game studio, or hardware vendor is implied.
