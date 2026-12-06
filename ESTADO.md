# kaixabank Project Status (`v1.0` AMD Edition)

- **Repository:** `kaix777/kaixabank` (`main`)
- **Active Release Tag:** `v1.0` (AMD Edition)
- **Target Baseline Hardware:** AMD Ryzen 7 7800X3D · Radeon RX 7800 XT 16 GB (RDNA 3) · Windows 11
- **Core Runtime Architecture:** `larp` (`D3D12MA`, Enhanced Barriers, `shader_replace`, `by_hash`) + `Gimzzy-Larp` DSP/input/pipeline-wait optimizations + Native AMD RDNA 3 adapter/FSR/RT layer

---

## Component & Verification Matrix

| Area | Status | Notes |
|---|---|---|
| Core Crates (`larp-*`, `apps/larp`) | Integrated | Full migration complete; zero-warning release compilation verified (`znver4` & `x86-64-v3`) |
| Native AMD Path (`ffx`, `fsr`, `fsrfg`) | Verified | Discrete DXGI high-perf adapter selection; NVIDIA (`dlss`, `dlssfg`, `streamline`, `reflex`, `nvprofile`, `aftermath`) cleanly bypassed when `VendorId != 0x10DE` |
| Ray Tracing (`rt.rs`, `bvh.rs`, `barriers.rs`, `host.rs`) | Verified | Clean `LARP_RAY_TRACING=0\|1` switch, `barriers::rt_sync` enhanced barriers, `needs_build_barrier` scratch/dest alias serialization, and `Touch::meet` cross-queue `rt_writes`/`rt_reads` ordering |
| Replacement Shaders & Lighting (`shader_replace.rs`, `shaders/replace/`) | Verified | Parameterized `HEAP_END`/`TITLE_END`/`HEAP_VIEW` across 86 HLSL/HLSLI sources; `build.rs` compiles `2M` (`2097151u`/`1703934u`/`1703935u`) + `1M` `portable/` DXIL sets selected automatically by heap limit |
| Wave32/Wave64 (`larp-shader`, `host.rs`) | Verified | RDNA 3 `WaveLaneCountMax=64` preserved; `emit/mod.rs` + `lower.rs::half_sum` retry `without_early_outs`/`without_skips`/`widen` on Wave64 when `needs_every_lane` triggers (`b22a16a178976e1b`) |
| Gimzzy Optimizations | Verified | `LARP_DSP_GAIN`, `LARP_DSP_CONVOLVE`, `LARP_PIPELINE_WAIT=0` (`shader_wait = skip`) + 90 s timeout, `LARP_PIPELINE_WORKERS=6`, `LARP_KEYBOARD`, `LARP_MOUSE_SENS`, `options.ini` |
| AMD PSO Cache (`make.rs`, `blobs.rs`) | Verified | On-demand default (`LARP_PREWARM_ALL=0`), `>5s` slow-PSO telemetry, 6-worker RDNA cap, `LARP_PIPELINE_WAIT=0` async `16 ms` wait, recurring compute `100 ms`/`250 ms` `wait_lasting` cap, priority-queued one-shot `BAKE_PIXEL_SHADERS` (`4 s`/`8 s` + inline compile) |
| Stability & Audio (`subrender.rs`, `audio.rs`, `dstorage.rs`) | Verified | Stock `LARP_SUBRENDER_WORKERS=5` default (eliminates dense-city camera-turn watchdog freezes), `larp XMA decoder` `ABOVE_NORMAL` priority + `1 ms` active cadence, `dstorage` bounded (`<=8` `BELOW_NORMAL` workers) |
| Clean Shutdown (`lifecycle.rs`) | Verified | `install_console_shutdown()` handles `Ctrl+C` & `Local\KAIXABANK_STOP_<pid>` |
| Launcher (`kaixabank-launcher.exe`) | Verified | Standalone WebView2 GUI (`v1.0`), 100% English, pure ASCII `.ps1`, UTF-8 no-BOM CRLF `.bat` |
| Asset Policy & Agility SDK | Verified | `cargo xtask policy` & `cargo xtask agility` (`1.620.2`) pass cleanly |
