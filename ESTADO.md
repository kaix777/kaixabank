# kaixabank Project Status (`v1.1` AMD Edition)

- **Repository:** `kaix777/kaixabank` (`main`)
- **Active Release Tag:** `v1.1` (AMD Edition)
- **Target Baseline Hardware:** AMD Ryzen 7 7800X3D · Radeon RX 7800 XT 16 GB (RDNA 3) · Windows 11
- **Core Runtime Architecture:** `larp` (`D3D12MA`, Enhanced Barriers, `shader_replace`, `by_hash`) + `Gimzzy-Larp 2.0.0` audio/menu/vehicle/perf/memory/half-precision fixes + Native AMD RDNA 3 adapter/FSR/RT layer

---

## Component & Verification Matrix

| Area | Status | Notes |
|---|---|---|
| Core Crates (`larp-*`, `apps/larp`) | Integrated | Full migration complete; zero-warning release compilation verified (`znver4` & `x86-64-v3`) |
| Native AMD Path (`ffx`, `fsr`, `fsrfg`) | Verified | Discrete DXGI high-perf adapter selection; NVIDIA (`dlss`, `dlssfg`, `streamline`, `reflex`, `nvprofile`, `aftermath`) cleanly bypassed when `VendorId != 0x10DE`; `fsrfg` & FG pacing updates applied |
| Ray Tracing (`rt.rs`, `bvh.rs`, `barriers.rs`, `host.rs`, `settings.rs`) | Verified | Live `F10` menu selector (`off` skips 512 MB RT pool on restart; `reduced` routes `CS_TraceShadowRays_*` to empty TLAS while keeping RTGI; `full` RTGI + shadows), scoped `barriers::rt_sync` (RT AS/Compute/Copy stages, no `SYNC_ALL` graphics stalls), `needs_build_barrier` scratch/dest alias serialization, and `Touch::meet` cross-queue ordering |
| Replacement Shaders & Lighting (`shader_replace.rs`, `shaders/replace/`) | Verified | Parameterized `HEAP_END`/`TITLE_END`/`HEAP_VIEW` across 86 HLSL/HLSLI sources; `build.rs` compiles `2M` (`2097151u`/`1703934u`/`1703935u`) + `1M` `portable/` DXIL sets selected automatically by heap limit |
| Wave32/Wave64 & Half-Precision (`larp-shader`, `host.rs`) | Verified | RDNA 3 `WaveLaneCountMax=64` preserved (`emit/mod.rs` + `lower.rs::half_sum` retry when `needs_every_lane` triggers); `finish_f16` (`valu16_op`, `v_interp_p2_f16`) fixes blocky smoke/fire/blood/glass artifacts |
| Gimzzy Optimizations & Perf Flags (`perf_flags.rs`, `copy_runs.rs`, `pieces.rs`, `descriptor/`) | Verified | `LARP_DSP_GAIN`, `LARP_DSP_CONVOLVE`, `LARP_PIPELINE_WAIT=0`, `LARP_PIPELINE_WORKERS=6`, `perf_flags`, `copy_runs`, `reap_now` + lock-free `pieces::take`, lock-free view mirror, batched list reuse, idle descriptor-table cleanup (`IDLE_RESETS=16`), `RangeAllocator` locking (`slot_ensure_locked` / `range_geometry_once`) |
| AMD PSO Cache (`make.rs`, `blobs.rs`, `draw.rs`) | Verified | On-demand default (`LARP_PREWARM_ALL=0`), `>5s` slow-PSO telemetry, 6-worker RDNA cap, `LARP_PIPELINE_WAIT=0` async `16 ms` wait, recurring compute `100 ms`/`250 ms` `wait_lasting` cap, 12 priority-queued one-shot `BAKE_PIXEL_SHADERS` (`4 s`/`8 s` + inline compile) |
| Stability, Audio & Vehicle Camera (`subrender.rs`, `audio.rs`, `dstorage.rs`, `vehicle.rs`) | Verified | Stock `LARP_SUBRENDER_WORKERS=5` default with async compute patched off (`LARP_ASYNC_COMPUTE=0` default) for zero-bubble single-queue RDNA 3 FPS, `audio.rs` ring lookahead + hold/refill + Pro Audio scheduling (`ABOVE_NORMAL` + `1 ms`/`2 ms` cadence), `dstorage` `LARP_DSTORAGE_STAGING_MB` / bounded workers, `vehicle.rs` + `driving_camera` (`on`/`auto`/`off`) |
| Controls & Clean Shutdown (`bindings.ini`, `mnk.rs`, `menu.rs`, `lifecycle.rs`) | Verified | GTA V PC keyboard/mouse layout (`bindings.ini`), `F2` free-cursor toggle (`cursor_free()`), `F10` Left/Right option editing & hit-tested mouse clicks (`overlay::middle_hit`), `install_console_shutdown()` (`Ctrl+C` & `Local\KAIXABANK_STOP_<pid>`) |
| Launcher (`kaixabank-launcher.exe`) | Verified | Standalone WebView2 GUI (`v1.1`), 100% English, pure ASCII `.ps1`, UTF-8 no-BOM CRLF `.bat`, `ray_tracing` (`full`/`reduced`/`off`/`default`) & `driving_camera` (`auto`/`off`/`on`) |
| Asset Policy & Agility SDK | Verified | `cargo xtask policy` & `cargo xtask agility` (`1.620.2`) pass cleanly |
