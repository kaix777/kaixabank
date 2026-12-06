# kaixabank Project Status (`v1.1` AMD Edition)

- **Repository:** `kaix777/kaixabank` (`main`)
- **Active Release Tag:** `v1.1` (AMD Edition — Verified Stable)
- **Target Baseline Hardware:** AMD Ryzen 7 7800X3D · Radeon RX 7800 XT 16 GB (RDNA 3) · Windows 11
- **Core Runtime Architecture:** `larp` (`D3D12MA`, Enhanced Barriers, `shader_replace`, `by_hash`) + `Gimzzy-Larp 2.0.0` audio/menu/vehicle/perf/memory/half-precision fixes + Native AMD RDNA 3 adapter/FSR/RT layer
- **Verified Session Telemetry (`1_RX_7800_XT.bat`, `ray_tracing = reduced`, 4K UI):**
  - Balcony: `40 (80) FPS`, `100%` GPU, `VRAM 8.6 / 14.1 GB`, `4,850` smart-prewarmed PSOs finished before world entry (`0 being made`, no pipeline progress bar).
  - Busy City (`9,737`–`10,612 draws/frame`): `34 (68) FPS`, `1% low 25 FPS`, `0.1% low 22 FPS`, `2.5–4.3 ms preparing`, `99%` GPU, `VRAM 13.1 / 13.2 GB` (`4.4 GB streamed textures`, `1.2 GB heaps' free space` D3D12MA reuse pool headroom), zero crashes, zero stalls, zero runtime GPU/shader/descriptor WARNs.

---

## Component & Verification Matrix

| Area | Status | Notes |
|---|---|---|
| Core Crates (`larp-*`, `apps/larp`) | Integrated | Full migration complete; zero-warning release compilation verified (`znver4` & `x86-64-v3`) |
| Native AMD Path (`ffx`, `fsr`, `fsrfg`) | Verified | Discrete DXGI high-perf adapter selection; NVIDIA (`dlss`, `dlssfg`, `streamline`, `reflex`, `nvprofile`, `aftermath`) cleanly bypassed when `VendorId != 0x10DE`; `SWAP_PRESENT` decoupled from `PRESENTING` around `Present()`, `pacer`/`Present`/card waits instrumented via `stall::Doing`, and `dump_stacks()` persisted to `stalls.log` |
| Ray Tracing (`rt.rs`, `bvh.rs`, `barriers.rs`, `host.rs`, `settings.rs`) | Verified | `F10` menu selector (`off` enforces restart via `When::Start` to prevent live `0x887A0006` TDR and skips 512 MB RT pool on launch; `reduced` <-> `full` switches live), deduplicated `rt_sync` barriers (legacy redundant `uav_barrier` removed), `PREFER_FAST_BUILD` for per-frame TLAS & dynamic non-compacted BLASes, `needs_build_barrier`, and `Touch::meet` |
| Replacement Shaders & Lighting (`shader_replace.rs`, `shaders/replace/`) | Verified | Parameterized `HEAP_END`/`TITLE_END`/`HEAP_VIEW` across 86 HLSL/HLSLI sources; `build.rs` compiles `2M` (`2097151u`/`1703934u`/`1703935u`) + `1M` `portable/` DXIL sets selected automatically by heap limit |
| Wave32/Wave64 & Half-Precision (`larp-shader`, `host.rs`) | Verified | RDNA 3 `WaveLaneCountMax=64` preserved (`emit/mod.rs`, `lower.rs::half_sum`, and native Wave64 `mask_all_lanes` fixing `MASK_ELSEWHERE` in `CS_TransmissionVolumetrics*`); `finish_f16` (`valu16_op`, `v_interp_p2_f16`) fixes blocky smoke/fire/blood/glass artifacts |
| Gimzzy Optimizations & Perf Flags (`perf_flags.rs`, `copy_runs.rs`, `pieces.rs`, `descriptor/`) | Verified | `LARP_DSP_GAIN`, `LARP_DSP_CONVOLVE`, `LARP_PIPELINE_WAIT=0`, `LARP_PIPELINE_WORKERS=6`, `perf_flags`, `copy_runs`, `reap_now`, `FastMap` `Batch`/`spans`, `has_carded_writes`, `PLANNED` empty fast paths, `stage_lists` fast paths, `HashSet` `HostList::pipelines`, lock-free view mirror, batched list reuse, idle descriptor-table cleanup (`IDLE_RESETS=16`), `RangeAllocator` locking |
| AMD PSO Cache (`created.rs`, `make.rs`, `blobs.rs`, `draw.rs`, `list.rs`) | Verified | Smart background precompile (`LARP_PREWARM_ALL=0`, `HOLD=false`, `BELOW_NORMAL` loader seeding `DISK` once, Tier 1 compute + 12 `BAKE_PIXEL_SHADERS`, Tier 2 `used-pipelines.txt` + `quad-pipelines.txt` excluding unused `target_sets` neighbors via `smart_prewarm_decision`), zero-copy `Found::Disk` blob reads, single-syscall blob writes, and debug-gated async `execute_indirect` pipeline-wait logs |
| Stability, Audio & Vehicle Camera (`subrender.rs`, `audio.rs`, `dstorage.rs`, `vehicle.rs`) | Verified | Stock `LARP_SUBRENDER_WORKERS=5` default with async compute patched off (`LARP_ASYNC_COMPUTE=0` default) for zero-bubble single-queue RDNA 3 FPS, `audio.rs` ring lookahead + hold/refill + Pro Audio scheduling (`ABOVE_NORMAL` + `1 ms`/`2 ms` cadence), `dstorage` `LARP_DSTORAGE_STAGING_MB` / bounded workers, `vehicle.rs` + `driving_camera` (`on`/`auto`/`off`) |
| Controls & Clean Shutdown (`bindings.ini`, `mnk.rs`, `menu.rs`, `lifecycle.rs`) | Verified | GTA V PC keyboard/mouse layout (`bindings.ini`), `F2` free-cursor toggle (`cursor_free()`), `F10` Left/Right option editing & hit-tested mouse clicks (`overlay::middle_hit`), `install_console_shutdown()` (`Ctrl+C` & `Local\KAIXABANK_STOP_<pid>`) |
| Launcher (`kaixabank-launcher.exe`) | Verified | Standalone WebView2 GUI (`v1.1`), 100% English, pure ASCII `.ps1`, UTF-8 no-BOM CRLF `.bat`, `ray_tracing` (`full`/`reduced`/`off`/`default`) & `driving_camera` (`auto`/`off`/`on`) |
| Asset Policy & Agility SDK | Verified | `cargo xtask policy` & `cargo xtask agility` (`1.620.2`) pass cleanly |
