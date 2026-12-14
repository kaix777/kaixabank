# Changelog

All notable architectural milestones and optimization blocks for **`kaixabank`** are documented below. Detailed status and verification telemetry live in [`README.md`](README.md).

---

## v2.0.2 — NVIDIA Stability, Driver Lock & Warm Manifest Tuning (AMD RDNA 3 Unchanged)

- **Multi-Queue / Async Compute Restored on Non-AMD GPUs (`apps/larp/src/subrender.rs`):** Restricted the `s.async_compute = 0` (`single-queue RDNA 3 mode`) patch exclusively to AMD GPUs (`0x1002`), leaving native multi-queue async compute active on NVIDIA (`0x10de`) and Intel GPUs (with `LARP_ASYNC_COMPUTE=0/1` explicit overrides preserved).
- **`LARP_DEFER_LISTS` Off by Default on NVIDIA (`crates/larp-gpu/src/list/thin.rs`):** Defaulted deferred command list translation to `off` (`false`) on NVIDIA (`0x10de`) when unset in the environment, eliminating extra worker queue latency and `Present` wait stalls on NVIDIA while keeping AMD/Intel defaults untouched (`LARP_DEFER_LISTS=1`/`auto` opt-in).
- **NVIDIA PSO Worker Cap at 4 (`crates/larp-gpu/src/pipeline/make.rs`):** Capped default `LARP_PIPELINE_WORKERS` to `4` on NVIDIA (`0x10de`) instead of scaling up to 20–24 workers across high-core-count CPUs, preventing thread oversubscription and contention on NVIDIA's global `Create*PipelineState` driver lock (AMD RDNA scaling remains 100% unchanged).
- **NVIDIA Translator & Driver `select` Fix (`crates/larp-gpu/src/host.rs`, `crates/larp-shader/src/emit/lower.rs`):** Wired `larp_shader::emit::set_host_nvidia(is_nv)` during D3D12 device initialization alongside `set_host_amd`, and replaced the nested ternary `select` in `first_lane` half-exchange with a single combined condition (`use_hi = in_hi & lo_none`) to avoid an NVIDIA driver miscompile when both wave halves are empty.
- **Warm Manifest Stability Across RT Toggles (`crates/larp-gpu/src/pipeline/manifest.rs`):** Added `LARP_RAY_TRACING` and `KAIXABANK_RAY_TRACING` to `RUNTIME_ONLY` so switching between ray tracing on/off (`openworld` <-> `openworld-rtoff`) or console profiles sharing a cache directory no longer triggers `stale identity` manifest rebuilds.

---

## v2.0.1 — Audit & Fair-Test Fidelity Hardening (4/4 Gate Compliance)

- **Gate 1 — Zero Geometry/Draw Drops (`crates/larp-gpu/src/pipeline/make.rs`, `presets/*.bat`, `options.ini`):** Removed the `16 ms` (`WAIT_BUDGET_SKIP`) / `100 ms` (`LASTING_FRAME_SKIP`) skip budgets and ignored `skip` mode so pipeline compilation always waits without discarding draws or geometry; removed `LARP_PIPELINE_WAIT=0` and `LARP_SKIP_PIPELINES` from all presets (`presets/1_Xbox_Series_X.bat`, `presets/2_Xbox_Series_S.bat`) and switched `options.ini` to `shader_wait = full`.
- **Gate 2 — Synchronous Ray-Tracing AS Compliance (`crates/larp-gpu/src/rt.rs`):** Clarified `rt.rs` documentation around BLAS/TLAS construction order and null-pointer (`mask 0`) safety in `INSTANCES`; all requested BLAS builds/rehydrates execute synchronously before TLAS builds with zero visibility omissions or artificial triangle throttling.
- **Gate 3 — Fence-Safe Present Release & Clean Preset Defaults (`crates/larp-gpu/src/queue.rs`, `presets/*.bat`):** Removed unconditional `drain_held(true)` in `release_held_at_present` so `Present` only releases submissions whose fences and memory value waits are genuinely satisfied, and reset preset defaults to `KAIXABANK_FG=0` (`LARP_FRAME_GENERATION=0`) and `LARP_PIPELINE_WAIT=1`.
- **Gate 4 — Full Shader Loop Limit & Complete `DispatchMesh` / `DispatchMeshX` Support (`crates/larp-shader/src/emit/lower/tail.rs`, `crates/larp-gpu/src/{list.rs,draw.rs}`):** Removed the `128` / `256` / `4096` loop iteration caps in `tail.rs` in favor of the standard `LOOP_LIMIT` (`1 << 20`), forwarded full `(x, y, z)` dimensions in `dispatch_mesh`, and routed indirect `DispatchMeshX` calls through `ExecuteIndirect` (`MESH`, stride `12`) instead of dropping them.

---

## v1.3 (AMD Edition) — Xbox Series X Primary, Multi-Repo Sync & 4-Lane Pipeline Scheduler

### 1. Xbox Series X Primary Profile (`series-x` / `series-s`)
- **`presets/1_Xbox_Series_X.bat`, `presets/2_Xbox_Series_S.bat`, `options.ini`, `launcher/*`:**
  - Promoted **Xbox Series X (`series-x`)** to the primary and default launch profile (`1920x1080`, `FSR 0.67`, `RCAS 0.50`, `FSR FG`, `4K UI`, `LARP_RAY_TRACING=1`, `LARP_PIPELINE_WORKERS=8`), and renamed the secondary profile cleanly to **Xbox Series S** (`series-s`).
  - Kept `SHARE_UNDER = 10 << 30` and `place_limit = 90%` in `crates/larp-gpu/src/cardmem.rs` for 16 GB RDNA 3 cards.

### 2. Upstream (`larp-main`), AMD (`larp-amd`) & `GimzzyLarpSrcV3.0.0` Integrations
- **`crates/larp-gpu/src/{amdgen.rs,antilag.rs,cullfirst.rs,ownedslab.rs,residency.rs,tdr.rs,byteviews.rs,descriptor.rs,descriptor/host.rs,rt.rs,shadow.rs,mips.rs,shader_cache.rs}`:**
  - Ported AMD generation detection (`amdgen`) and **Anti-Lag 2** (`antilag`, yielding cleanly to frame generation), `cullfirst` culling-chain guard, WDDM tiered residency (`residency`), `ownedslab` elevated allocations, TDR reporting (`tdr`), `byteviews` overflow sanitization, `descriptor` / `rt` / `shadow` (`64 MiB` `SNAPSHOT_POOL_KEPT` + AVX2 `changed_runs_avx2`) safety improvements, and `no-live-quads-learned.txt` crash-recovery learning in `shader_cache.rs`.
- **`crates/larp-shader`, `shaders/replace/`, `apps/larp/build.rs`:**
  - Integrated `heap_first_lane`, `bvh_fences`, `DEFAULT_NO_LIVE_QUADS`, `with_forced_wave32` fallback, `perm.rs`, opt-in `LARP_F16_NATIVE` (`f16native.rs`, default `off`), and updated `shaders/replace/` (`view_heap_layout.hlsli`, `SHIFT_STRUCTURE`, `VIEW_INTEGER` / `VIEW_SIGNED`) while preserving `finish_f16` and `mask_all_lanes`.
- **`crates/larp-hle`, `crates/larp-game`, `apps/larp`, `crates/larp-formats`, `crates/larp-loader`:**
  - Synced `apu.rs`, `xasync.rs`, `xgamesave.rs`, `placement.rs`, `dstorage/store.rs`, `bcpack.rs`, `detour.rs`, `xmem::reserve_low4g_cushion`, and the `AudioMixUnlock` audio mixer lock fix.

### 3. 4-Lane Dynamic Pipeline Scheduler & Starvation Fix
- **`crates/larp-gpu/src/pipeline/make.rs`:**
  - Split pipeline queueing into 4 priority lanes (`requested_fast` -> `requested_compute` -> `queued_fast` -> `queued_compute`) and deduplicated per-frame `bump()` requests so heavy compute shaders never starve graphics/mesh/culling PSOs under `LARP_PIPELINE_WAIT=0`.
  - Dynamic compute concurrency cap (`compute_limit(8) = 5`): reserves up to 3 fast workers while graphics/mesh/culling PSOs are queued, and unlocks all 8 workers on heavy compute once `requested_fast` and `queued_fast` drain (`5,902` PSOs -> `0 dropped`, `0 being made`).

---

## v1.1 (AMD Edition) — Gimzzy Larp 2.0.0 Port & Stability Update

### 1. Audio & DirectStorage Improvements
- **`crates/larp-hle/src/modules/audio.rs`:** Ported Gimzzy Larp 2.0.0 ring buffer fill-ahead, hold/refill (`LARP_AUDIO_BUFFER_MS=60`, `LARP_XMA_HOLD_MS=50`, `LARP_XMA_REFILL=1`), `Tuning` / `LARP_AUDIO_PRIORITY` controls, `AvSetMmThreadCharacteristicsW("Pro Audio")` registration, and immediate decode wakeup on `advance_read` to prevent crackling/micro-stutters, while preserving `ABOVE_NORMAL` priority and adaptive `1 ms`/`2 ms` decoder park cadence.
- **`crates/larp-hle/src/modules/dstorage.rs`:** Added `LARP_DSTORAGE_STAGING_MB` staging override and `LARP_DSTORAGE_WORKERS` clamp (`1..16`), keeping the default bounded `4..8` `BELOW_NORMAL` worker pool.

### 2. F10 Settings Menu, Driving Camera & Frame Generation Stability
- **`crates/larp-game/src/settings.rs`, `crates/larp-hle/src/settings.rs`, `crates/larp-hle/src/settings/menu.rs`, `crates/larp-gpu/src/overlay.rs`, `crates/larp-hle/src/modules/gameinput/mnk.rs`, `crates/larp-hle/src/vehicle.rs`:**
  - Added `Target::RayTracing` (`off` / `reduced` / `full`, live `When::Now` updates across `rt_*` block fields in `asking()`) and `Target::VehicleCamera` (`on` / `auto` / `off` via `LARP_VEHICLE_AUTO_CENTER` + runtime `vehicle.rs` hook avoiding automatic recentering during active mouse motion), updated `QUALITY_MEDIUM_UP`, and updated the menu footer to `kaixabank v1.1 (AMD Edition)`.
  - Fixed the `F10` menu navigation so **Left/Right arrows** directly open edit mode and cycle the selected setting instead of jumping between `[Picture]` and `[Untested]` sections (`Tab` / `PgUp` / `PgDn` / `LB` / `RB` switch pages), and added hit-tested mouse click & scroll-wheel support (`overlay::middle_hit`).
  - Removed forced `LARP_RAY_TRACING` / `LARP_VEHICLE_AUTO_CENTER` env overrides from `presets/*.bat` and switched `options.ini` to `default` (`full` / `auto`) so `F10` remains unlocked for live editing and saving.
  - Connected `settings.ini` (`RT_MODE`) to `larp_gpu::set_rt_enabled` and `set_rt_shadow_rays` (`load()` and live `F10`): `off` now cleanly skips the `512 MB` RT positions pool / BVH structures on launch, `reduced` binds the empty TLAS for all 5 `CS_TraceShadowRays_*` shadow passes while keeping RTGI active, and `settings` / `applying` log applied modes via `tracing::info!`.
- **`apps/larp/src/subrender.rs` (Async Compute Off with 5 Stock Workers):** Patched `s.async_compute` off (`[0]`, opt-in via `LARP_ASYNC_COMPUTE=1`) even under `LARP_SUBRENDER_WORKERS=5`, eliminating cross-queue `GRAPHICS` <-> `COMPUTE` fence waits (`Touch::meet` `rt_writes`/`rt_reads`) on RDNA 3 while keeping stock 5-worker city stability.
- **`build_and_sync.ps1`:** Warns if `kaixabank-launcher.exe` is running and continues syncing `kaixabank.exe`, `options.ini`, `bindings.ini`, `shader-replace/`, and `presets/*.bat`.
- **`crates/larp-gpu/src/barriers.rs`, `perf_flags.rs`, `host.rs`, `host/copy_runs.rs`, `pieces.rs`, `descriptor.rs`, `descriptor/host.rs`, `heapfeed.rs`, `list.rs`, `queue.rs`, `draw.rs`, `dlssfg.rs`, `fsrfg.rs`:**
  - Scoped `barriers::rt_sync` from `SYNC_ALL -> SYNC_ALL` (`ACCESS_COMMON`) down to actual RT/Compute/Copy stages (`BUILD_RAYTRACING_ACCELERATION_STRUCTURE | COPY_RAYTRACING_ACCELERATION_STRUCTURE | EMIT_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO | COMPUTE_SHADING | COPY` and matching accesses) so RDNA 3 rasterization/pixel stages no longer stall during AS builds/copies while preserving `needs_build_barrier` and TDR protection.
  - Ported `perf_flags` optimization toggles, batched copy-run deduplication (`copy_runs`), background COM reaping (`host::reap_now` + lock-free `HAS_COPIES`/`NEXT_REST` fast path in `pieces.rs`), complete 12-hash `BAKE_PIXEL_SHADERS` priority set (`draw.rs`), lock-free descriptor buffer mirror & striped view tables, batched command-list reuse, present-time deferred release draining, and FG pacing improvements (`take_due`, `LARP_FG_PACE_MADE`, `SL_STUCK_AFTER = 600` / `SL_STUCK_TRIES = 1`) while preserving native AMD `FSR 3.1.6` FG and NVIDIA bypass (`is_nvidia_adapter()`).

### 3. Memory Cleanup, Range Allocator Lock, Half-Precision Shader Fix & GTA V Controls
- **`crates/larp-gpu/src/draw.rs`:** Released idle unused descriptor table slots after `IDLE_RESETS` (`16`) clears in `State::clear`.
- **`crates/larp-game/src/hooks.rs`, `apps/larp/src/hooks.rs`, `apps/larp/src/run.rs`:** Added `RangeAllocator` hooks, `slot_ensure_locked()`, and `range_geometry_once()` serialization to eliminate range-allocator race freezes and crashes.
- **`crates/larp-shader/src/emit/lower.rs`:** Added `finish_f16` (`omod`, `clamp`, `f16_narrow`, `write_half`) for `valu16_op` and `v_interp_p2_f16`, fixing half-precision blocky artifacts on smoke, fire, blood, and vehicle glass while preserving Wave64 `needs_every_lane` support.
- **`bindings.ini`, `options.ini`, `presets/*.bat`, `launcher/*`, `crates/larp-gpu/src/host.rs`, `crates/larp-hle/src/modules/gameinput/mnk.rs`:** Updated `bindings.ini` to the GTA V PC control layout, added `F2` free-cursor toggle (`cursor_free()`), added `driving_camera = default` and `ray_tracing = default` across `options.ini`, presets, and `kaixabank-launcher.exe` (`v1.1`).

### 4. RX 7800 XT Max FPS, Stutter Elimination & Residual Shader/TDR Fixes
- **`crates/larp-gpu/src/rt.rs`:**
  - Removed redundant legacy `uav_barrier()` calls adjacent to `barriers::rt_sync` in `make_empty`, `copied`, `record_jobs` (instance-array loop, pre/post build barriers), and `give_sizes`; deduplicated per-TLAS `rt_sync` inside `record_jobs`, skipped empty-`active_builds` first-build barriers, and skipped trailing `give_sizes` sync when no buffer copies occurred.
  - Added `effective_build_flags` so per-frame TLAS and non-compacted dynamic (`ALLOW_UPDATE && !ALLOW_COMPACTION`) BLAS builds use `PREFER_FAST_BUILD` instead of `PREFER_FAST_TRACE`, keeping `PREFER_FAST_TRACE` for static/compacted BLAS geometry.
- **`presets/1_RX_7800_XT.bat`:** Tuned default `LARP_UPSCALER_SCALE` from `0.6667` to `0.58` (FSR Balanced, `1120x624` internal -> `1920x1080`, preserving `KAIXABANK_SHARPNESS=0.35`).
- **`crates/larp-gpu/src/pipeline/{created.rs,make.rs,blobs.rs}`:**
  - Implemented smart background precompilation (`THREAD_PRIORITY_BELOW_NORMAL`, zero menu hold `HOLD = false`) that loads creation/shader records once (`load_with_sizes` + `seed_disk`, avoiding 250 MB synchronous re-reads during `save()`) and queues Tier 1 (`compute` + `BAKE_PIXEL_SHADERS`) and Tier 2 (`used-pipelines.txt` + `quad-pipelines.txt` with `set_warm_keep()` up to `4096` resident PSOs).
  - Eliminated extra `Arc::from` payload copies in `blobs::read` (`Found::Disk(Vec<u8>)`) and merged header+payload writes in `blobs::write` into a single `write_all`.
- **`crates/larp-gpu/src/{host.rs,draw.rs}`:** Optimized `preparing` CPU hot paths (`FastMap` for `Batch::index` and `spans`, empty `PLANNED` fast-path skipping in `submit_with`/`run_deferred`, `has_carded_writes` list flag so `card_before` skips scanning non-carded `Deferred::copies`, flattened `backs`/`writes` collection, empty `owned_all` partition skip, and zero-alloc fast paths in `draw::State::stage_lists`).
- **`crates/larp-shader/src/emit/lower.rs`, `crates/larp-gpu/src/list.rs`, `crates/larp-hle/src/settings{.rs,/menu.rs}`:**
  - Extended `mask_dword` (`mask_all_lanes`) to native Wave64 hosts (`!host_uses_wave32()`) so shaders reading non-EXEC lane masks as data (`MASK_ELSEWHERE`, including `CS_TransmissionVolumetrics` `6871d6e4b3ac9a10` and `CS_TransmissionVolumetricsSubmerged` `926c46bab3b86bd6`) translate cleanly instead of dropping their indirect dispatches every frame.
  - Guarded `list::execute_indirect` against logging false per-signature `WARN`s when drops occur solely while an async pipeline is still compiling (`tracing::debug!`).
  - Added a restart guard (`When::Start`) in `Opt::when` when toggling `Ray tracing` into or out of `off` in `F10` so live teardown no longer triggers `0x887A0006` device removal (while preserving live `full` <-> `reduced` switching and saving to `options.ini`), keeping the 4K UI overlay plane intact for proper HUD scale and FSR stability.

### 5. `Not Responding` Stall Diagnosis, FG Pacer Lock Separation & Smart Prewarm Queue Fix
- **`crates/larp-gpu/src/pipeline/make.rs` (`listed`, `smart_prewarm_decision`):** Fixed the `!full` smart background prewarm filter so unused pipelines sharing `target_sets` and unused `quad_of` variants (`27,442` extra PSOs in `last_run.log`) are no longer queued at startup (`30,768 -> ~3,800` used/quad/lasting PSOs), eliminating ongoing 6-worker Adrenalin shader-compiler & CPU contention minutes into city driving.
- **`crates/larp-gpu/src/dlssfg.rs`, `stall.rs`, `host.rs`:** Separated swap-chain backbuffer copy + `Present()` serialization into `SWAP_PRESENT` (strictly outer to `PRESENTING`) and introduced `prepare_show` / `present_swap_chain` so neither `dlssfg::pacer` nor `dlssfg::present` holds `PRESENTING` across `IDXGISwapChain3::Present()`, while preventing `before_resize` from racing with background presents. Instrumented `Doing::Present`, `Doing::Idle` (on `pacer` condvar waits), and blocking `Host` card fence waits in `stall.rs`, and switched `HostList::pipelines` from `BTreeSet<String>` to `HashSet<String>` for lower per-draw overhead.
- **`crates/larp-loader/src/stacks.rs` (`dump_stacks`):** Persisted watchdog thread stack dumps directly to `LARP_DATA_DIR/stalls.log` in addition to stderr so any future stall always preserves full call stacks on disk.
- **Verified Hardware Run (`1_RX_7800_XT.bat`, Ryzen 7 7800X3D + RX 7800 XT 16 GB, `ray_tracing = reduced`, 4K UI plane):**
  - **House / Balcony:** `40 (80) FPS` (`40.6–41.0` native logged), `100%` GPU, `VRAM 8.6 / 14.1 GB`, smart background prewarm (`4,850` PSOs) finished before world entry (`0 being made`, `0 dropped without a host pipeline`).
  - **Busy City (`9,737`–`10,612 draws/frame`):** `34 (68) FPS` (`31.0–37.2` native logged, `2.5–4.3 ms preparing`), `1% low 25 FPS`, `0.1% low 22 FPS`, `99%` GPU, `VRAM 13.1 / 13.2 GB` (`streamed textures 4.4 GB`, `heaps' free space 1.2 GB`), zero crashes, zero stalls, and zero shader/PSO/descriptor/indirect warnings over an 8-minute driving session.

---

## v1.0 (AMD Edition) — Architecture Migration & Native RDNA 3 Port

### 1. New `larp` Architecture & Shader Pipeline (`crates/larp-*`, `apps/larp`, `shaders/replace/`)
- Replaced legacy `victory-*` runtime crates with the modern `larp` stack (`larp-core`, `larp-pe`, `larp-loader`, `larp-hle`, `larp-gpu` backed by `D3D12MA`, `larp-shader` with `by_hash` lowering, `larp-formats`, `larp-pipeline`, `larp-game`, `larp-tracy`).
- Integrated replacement HLSL shader sources in `shaders/replace/` (compiled to `target/shader-replace/` by `apps/larp/build.rs` using Windows SDK `dxc.exe`) and updated `xtask/src/policy.rs` + `xtask/src/agility.rs` + `xtask/src/switches.rs` so zero-asset verification and Agility SDK `1.620.2` packaging remain automatic.

### 2. 100% Native AMD RDNA 3 Path (`Ryzen 7 7800X3D + Radeon RX 7800 XT`)
- **`crates/larp-gpu/src/host.rs`:** Added `IDXGIFactory6::EnumAdapterByGpuPreference(DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE)` selection so discrete RX 7800 XT always wins over Ryzen 7000 integrated RDNA 2 graphics, plus `is_nvidia_adapter()` / `is_amd_adapter()` telemetry and `LARP_HOST_MAX_WAVE` Wave32/Wave64 override support.
- **NVIDIA Decoupling:** Bypassed `nvprofile.rs`, `aftermath.rs`, `streamline.rs`, `reflex.rs`, and NGX (`dlss.rs` / `dlssfg.rs` / `apps/larp/src/run.rs`) cleanly whenever the active D3D12 adapter `VendorId != 0x10DE`, defaulting directly to native AMD FidelityFX (`ffx.rs` / `fsr.rs` / `fsrfg.rs`).
- **Ray Tracing Toggle, TDR Hardening, & World Lighting Fix (`rt.rs`, `bvh.rs`, `barriers.rs`, `host.rs`, `shader_replace.rs`, `shaders/replace/`, `larp-shader`):** Added clean `LARP_RAY_TRACING=0|1` runtime switching (`ray_tracing = on|off` in `options.ini`), enhanced `SYNC_ALL -> SYNC_ALL` (`barriers::rt_sync`) + intra-batch scratch/destination aliasing barriers (`needs_build_barrier`) around `BuildRaytracingAccelerationStructure`, `CopyRaytracingAccelerationStructure`, and `make_empty`, and cross-queue (`GRAPHICS` <-> `COMPUTE`) `rt_writes`/`rt_reads` ordering in `HostList`/`Touch`/`meet` to prevent AMD RDNA 3 TDRs (`0x887A0005`). Fixed black world lighting on RX 7800 XT by: (1) parameterizing all 86 `shaders/replace/*.hlsl`/`*.hlsli` files (`HEAP_END`, `TITLE_END`, `HEAP_VIEW`) and compiling both `UNCAPPED_VIEWS` (`2097151u`/`1703934u`/`1703935u` in `target/shader-replace/`) and `PORTABLE_VIEWS` (`999999u`/`606782u`/`606783u` in `target/shader-replace/portable/`) variants in `apps/larp/build.rs` with runtime selection in `shader_replace.rs`; and (2) enabling `without_early_outs`/`without_skips`/`widen` retry forms for Wave64 (`!host_uses_wave32()`) compute shaders failing `needs_every_lane` in `crates/larp-shader/src/emit/mod.rs` and `lower.rs::half_sum` so `CS_TransposeVecMatMulAlignedOperation` (`b22a16a178976e1b`, 14 dispatches/frame) translates natively. Also added `LARP_LOG_FILE` mirroring (`crates/larp-core/src/logging.rs`) so `logs/last_run.log` captures live session diagnostics.

### 3. Ported `Gimzzy-Larp` Optimizations & Clean Shutdown
- **`crates/larp-hle/src/modules/dsp.rs`:** Added `LARP_DSP_GAIN` (clipping-free default `1.0`) and `LARP_DSP_CONVOLVE` (`0|1`) controls.
- **`crates/larp-gpu/src/pipeline/make.rs` & `blobs.rs` (AMD ~50k PSO Wall Fix & Slow PSO Telemetry — *superseded in v2.0.1*):** Defaulted to on-demand pipeline compilation (`LARP_PREWARM_ALL=0`), added automatic warning logs for pipelines taking `>5s`, reduced default AMD RDNA concurrency to **6 threads** (`LARP_PIPELINE_WORKERS`), guarded `DONE` condvar wakeups behind `WAITERS`, sharded `QUEUED` 16 ways, cached `00..ff` shard directories (`SHARD_DIRS`), and deferred `created-pipelines.bin` / `created-shaders.bin` saves until idle or shutdown (`Ctrl+C`). *(Note: historical `v1.0` presets using `LARP_PIPELINE_WAIT=0` / `16 ms` wait skipping and geometry drops were removed in `v2.0.1`.)*
- **`apps/larp/src/subrender.rs`, `presets/*.bat`, & `options.ini` (Busy-City Camera Freeze / 30s Watchdog `0xC0000005` Fix):** Changed default `LARP_SUBRENDER_WORKERS` from `8` (detoured + async compute forced off) to `5` (`stock` unpatched title subrender workers with native async compute enabled), eliminating dense-city camera-turn freezes where a 30 s stalled render loop triggered the title's watchdog write to `0x0` (`title+0x2215c35`, `0xC0000005`).
- **`crates/larp-hle/src/modules/audio.rs` & `dstorage.rs` (Audio Micro-Stutter Elimination):** Elevated the `"larp XMA decoder"` thread to `THREAD_PRIORITY_ABOVE_NORMAL` with dynamic `decoder_park_interval(active)` (`1 ms` while voices are active so stereo 48 kHz 256-byte rings cannot underrun every `1.33 ms`, `2 ms` when idle), and bounded `dstorage` decompression workers (`worker_count`, max 8 threads at `THREAD_PRIORITY_BELOW_NORMAL`) so city asset streaming cannot starve real-time XMA decoding or frame submission.
- **`crates/larp-hle/src/modules/gameinput/mnk.rs`:** Added `LARP_KEYBOARD=0|1` toggle and `LARP_MOUSE_SENS` sensitivity multiplier.
- **`crates/larp-hle/src/modules/lifecycle.rs`:** Ported `install_console_shutdown()` (`Ctrl+C` + `Local\KAIXABANK_STOP_<pid>`) so pipeline caches flush cleanly when stopped from console or `kaixabank-launcher.exe`.

### 4. English UX, Dual Profiles, & Build/Release Scripts
- Updated `presets/1_RX_7800_XT.bat` (`series-s` `1920x1080`, native FSR + FG, `LARP_RAY_TRACING=1` for RTGI lighting), `presets/2_Xbox_Series_X.bat` (`series-x`, `LARP_RAY_TRACING=1`), `options.ini`, `bindings.ini`, `launcher/kaixabank.bat` (launches `kaixabank-launcher.exe`), `launcher/run_session.ps1`, `build_and_sync.ps1`, `publish_release.ps1`, and `kaixabank-launcher.exe` (`v1.0`, 100% English, pure ASCII `.ps1`, UTF-8 no-BOM CRLF `.bat`).

---

## Post-Milestone 5 Fixes

### Graphical Launcher (`launcher/app`) — `kaixabank-launcher.exe` (Edge WebView2 GUI)
- **`launcher/app` (`kaixabank-launcher.exe`):** Standalone Windows 11 native GUI launcher compiled offline into a single binary (~388 KiB) using direct `EmbeddedBrowserWebView.dll` COM bindings (`windows-sys`) with zero external DLLs and zero changes to the workspace `Cargo.lock`.
- **Visuals & UX:** Frameless rounded window with custom drag/minimize/close titlebar, procedural HTML5 Canvas / SVG Neon Sunset backdrop (animated 3D grid, coastal palms, horizon glow, floating particles), splash intro, animated `RX 7800 XT` / `Xbox Series X` profile cards, live `kaixabank.exe` / shader cache / `config.bat` health indicators, running-state timer + clean stop trigger (`Local\KAIXABANK_STOP_<pid>`), `Open Logs`, integrated Changelog modal, and GitHub Releases update check.
- **`publish_release.ps1`:** Updated to build and bundle `kaixabank-launcher.exe` alongside `kaixabank.exe` in both `kaixabank-win64-znver4.zip` and `kaixabank-win64-generic.zip`.

### Block 30 (`725315c`) — `FillTo::Slot` Restoration & Fence-Gated Arena Recycling
- **`crates/victory-gpu/src/draw.rs` (`State::tables`):** Fixed both `list.defer_constants(...)` calls to pass the title `Heap` pointer (`std::ptr::from_ref(heap) as usize`) instead of `&HostHeap`, restoring 100% of `FillTo::Slot` constant buffer updates under `VICTORY_CARD_STEPS=2` and resolving the post-Milestone 1–5 10x GPU stall.
- **`crates/victory-gpu/src/pool.rs` (`Pool::give`, `Pool::reclaim`, `pool::buffer`):** Increased `BUFFER_REST` from `250 ms` to `1000 ms`, gated slot reuse behind the GPU `FINISHED` submission watermark (`STARTED + queued`), zero-initialized recycled `Upload` / `Shared` / `MappedCard` slots, and kept `BufferClass::CardUav` (`DEFAULT`) on OS-zeroed `CreateCommittedResource`.
- **`crates/victory-gpu/src/descriptor/host.rs` (`copy_runs`):** Replaced unchecked span subtraction with `checked_sub` for non-contiguous descriptor copy batches.

### Block 29 (`0358e7f`) — Dynamic Descriptor Leak Fix & Shader Warning Cleanup
- **`crates/victory-gpu/src/draw.rs` (`State::alloc_dynamic`):** Changed signature to accept `&crate::descriptor::Heap` directly and derive its pointer internally, preventing `&HostHeap` mismatches that exhausted all dynamic descriptor slots (`n=128`) on world load. Added unit tests for slot recycling and fallback recovery.
- **`crates/victory-shader/src/emit/lower.rs`:** Marked test-only `lower` and `lower_counted` helpers with `#[cfg(test)]`, eliminating remaining `dead_code` warnings without changing `TRANSLATOR_VERSION = 4` or invalidating the disk shader cache.

---

## Architectural Milestones ([`ROADMAP.md`](ROADMAP.md))

### Milestone 5 (`a7b24e4`, Block 28) — 3-Slot `RelayFetch` Ring, 4 KiB `copy_stale`, & Snapshot Unification
- **`crates/victory-gpu/src/host.rs` & `host/card_steps.rs`:** Converted `RelayFetch` into a 3-slot ring (`[RelayFetchSlot; 3]`) to overlap DMA fetches with CPU shadow landing (`relay_land`), and unified `line.written` / `card_steps::copies` snapshots inside `submit_with` (`card_steps_with_snapshot`).
- **`crates/victory-gpu/src/shadow.rs`:** Added lazy 4 KiB (`KERNEL_PAGE`) sub-page tracking in `CopiedState::sub` for unaligned 64 KiB boundary pages, replaced the fixed 16-slot `RangedCache` ring with `(largest, exact: HashMap<(usize, usize), u64>)`, and replaced `Peekable` in `by_parts` with direct index slicing.

### Milestone 4 (`ed8320b`, Block 27) — Unified 64 MiB D3D12 Arena Suballocator
- **`crates/victory-gpu/src/pool.rs`:** Extended 64 MiB `ID3D12Heap` arena suballocation (`CreatePlacedResource`, 64 KiB alignment) and COM `SetPrivateDataInterface` reclamation (`ReclaimTarget`) across `Upload`, `Shared` (`WRITE_BACK` L0), and `MappedCard` (`GPU_UPLOAD`) buffers (`VICTORY_BUFFER_POOL`), keeping `CreateCommittedResource` fallback for allocations `> 32 MiB`.
- **`crates/victory-gpu/src/host.rs` & `texture.rs`:** Routed `upload_buffer`, `shared_buffer`, `mapped_card_buffer`, and `uav_buffer` through `pool::buffer()`, and added 512-byte aligned `HostList::upload_scratch` for `texture::prefill_levels`.

### Milestone 3 (`e8ece43`, Block 26) — Event-Driven `TextureQueue`, `heap_buffer_pass`, & `heap_sync`
- **`crates/victory-gpu/src/descriptor/host.rs`:** Rebuilt `TextureQueue` around `slots: HashMap<u32, Waiting>` + frame-bucketed `by_due: BTreeMap<u64, Vec<u32>>` with `O(1)` `swap_remove` and incremental census counters (`count_partly`, `count_again`), cutting `all_due_and_census` from `O(N)` to `O(due)`. Added batched `texture_slots_due_batched` / `texture_slots_finish`, `mirror_sweep`, and vectorized `CopyBatch::copy_runs`.
- **`crates/victory-gpu/src/draw.rs` & `land.rs`:** Updated `heap_textures` to lock only twice per pass and sleep unmapped `self.placed` slots (`looks >= 3`) until `REMAPPED` / `PAGE_WRITTEN` wakeups; moved `heap_buffer_pass` filtering onto the `victory-views` worker pool (`each_view`, scaled up to 8 threads).

### Milestone 2 (`b48c82c`, Block 25) — Graphics Fidelity, DX12 Barriers, `victory-shader`, & FSR 4 / FG 3
- **`crates/victory-gpu/src/draw.rs` (`State::prepare_for`):** Passed accurate `depth_write` state to `list.twin_use` and added immediate `restore_after_plane_pass` + re-`bind` when a depth-twin `pass_plane` runs after `State::bind`.
- **`crates/victory-gpu/src/list.rs`:** Decoded `D3D12_BARRIER_GROUP` (`D3D12_TEXTURE_BARRIER` / `D3D12_BARRIER_LAYOUT`) in `barrier_groups` to emit real texture state transitions alongside `UAV_BARRIER` ordering, and tracked `texture::host_written` in `clear_rtv` / `clear_dsv`.
- **`crates/victory-shader/src/emit/lower.rs`:** Scoped `fence_only` barrier optimization via BFS reachability from `cut_short` loop headers, masked `cube_direction` (`f & 7`) for `CubeArray` slice indexing, and guarded integer `d16` image loads without bumping `TRANSLATOR_VERSION = 4`.
- **`crates/victory-hle/src/modules/fidelityfx.rs` & `crates/victory-gpu/src/framegen.rs`:** Sanitized `fov` and `viewSpaceToMetersFactor <= 0.0 -> 1.0` for FSR 4.1.2 dispatches and raised `framegen::prepare` `bad_dt` hysteresis to `2000 ms`.

### Milestone 1 (`7fa355e`, Block 24) — Content-Addressed Descriptor Pipeline (`victory-thin`)
- **`crates/victory-gpu/src/draw.rs`:** Added content-addressed `fresh_tables` caching (`n <= 64`, `table_key = 0`) independent of transient descriptor-ring virtual addresses, expanded `direct_srv` / `srv_readable` caches from `256` to `1024` entries, and scoped `CopyBatch` + `flush_retired_tls()` to full `State::bind` calls.
- **`crates/victory-gpu/src/descriptor/host.rs`:** Expanded `CopyBatch::CAP` (`64 -> 256`), added a 512-slot per-thread CPU staging heap (`BatchStage`), and routed inline CBVs (`PORT_CBV=0`), `make_at_into`, `make_null_into`, and `clear_twin_into` through `CopyBatch`.

---

## Earlier Optimization Blocks (`win11-7800xt-opt`)

### Blocks 17–23 — `kaixabank` Rebranding, Two-Preset Cleanup, Commit Containment, & Highway Streaming
- **Rebranding & Presets (Block 17):** Renamed user-facing runtime titles, `F3` HUD / `F1` live menu, shutdown events (`Local\KAIXABANK_STOP_<pid>`), and logs to `kaixabank`; consolidated launch presets to `presets/1_RX_7800_XT.bat` (`series-s` base, `1920x1080`, `PORT_CBV=0`) and `presets/2_Xbox_Series_X.bat` in UTF-8 without BOM + CRLF.
- **FG 3.1.6 Ghosting & `d3d[alloc]` Containment (Blocks 18–23):** Fixed FG3 `viewSpaceToMetersFactor = 0.0` camera input (`sanitize_camera_for_fg3`), scaled `shared_pressure` proportionally (`55%` of `s_budget`), replaced size-inverted `send::SPARE` eviction with LRU/FIFO, removed `VirtualQuery` lock contention in `evict_idle_buffers` / `trim_decommitted_slots`, introduced single-pass AVX2 `Shadow::take` (`safecopy::changed`) and lock-free `EachPool` workers, reduced `BUFFERS` lock invalidation, and prioritized `fresh` `4:1` over `again` in `TextureQueue::in_order` under backlog.
- **Measured Pre-Milestone Baseline (Block 23):** `21.58 FPS` native active (`17.21 FPS` highway `draws >= 9000`), `0 WARN / 0 ERROR` across a 50,820-line session.

### Blocks 11–16 — `victory-submit` Reduction, Fence-Driven `fetchguard`, & VRAM/RAM Guardrails
- **Submission & Copy-Back (Blocks 11–15):** Moved `Shadow::take()` to AVX2 `word_runs`, offloaded `HostList::fill_scratch` (`<= 4 MiB`) via `FillTo::Buffer` (`VICTORY_CARD_STEPS=2`), decoupled `MAX_FRAMEGEN_AHEAD=2` from CPU relay `FINISHED` onto GPU fences, added fence-aware `CopyPlan::AfterFence` in `fetchguard::plan_copy`, added `VICTORY_DSTORAGE_WORKERS=8`, and expanded `MappedCache` (`512 -> 2048`).
- **Memory & Diagnostics (Block 16):** Added `STALE_GONE` placed-texture eviction, `VICTORY_PRESSURE_LEVELS`, `VICTORY_OWNERLESS_VIEWS` LRU cap, `F1` interactive live menu + automatic shader compilation banner, `VICTORY_MESH_ONE_DIM=1`, and `VICTORY_CLAMP_ENHANCED=1` (`ID3D12GraphicsCommandList7::Barrier`).

### Blocks 4–10 — GDKX Layout Audit, Lock-Free `watch.rs`, & FG 3.1.6 Pacing
- **GDKX Header Audit (Block 4):** Stripped uninitialized stack padding and Xbox hardware hints from `Placed` SRV/UAV descriptors (`Views::list` peak dropped from `12,957,187` to `9,023`), implemented `SuspendX`/`ResumeX` (`S_OK`) and `Deserialize*PipelineStateX` (`E_NOTIMPL` DXIL fallback), mapped `MIRROR_ONCE_BORDER` variants, and hooked `GetProcAddress` host imports.
- **Lock Contention & Streaming (Blocks 5–10):** Switched `watch.rs` (`writing`, `kernel_writing`, `views_mapped`) to shared timed locks under `VICTORY_PORT_GUARD=1`, parallelized `texback::land` per-ticket, expanded `HUDLESS_SLOTS` (`3 -> 8`), prioritized partial-mip slots ahead of unmapped retries, and added `VICTORY_FSR_SHARPNESS`.

### Blocks 1–3 — Ergonomics, 32 GB RAM Thresholds, & Texture Residency
- Added clean `Ctrl+C` console shutdown (`SetConsoleCtrlHandler` + named event), `build_and_sync.ps1` (`znver4`), >20 GiB host RAM threshold detection (`limited_host_ram`), `remapped()` range compaction (`262,144` cap), `Kin::Same` residency protection, and `VICTORY_UPLOAD_AHEAD` scaling (`192 MiB`, 4 workers).
