# kaixabank Roadmap (`v1.0+`)

## Completed (`v1.0` — AMD Edition)
- Full architectural migration to modern `larp` crates (`D3D12MA`, Enhanced Barriers, `shader_replace`, `by_hash` shader lowering).
- Complete native AMD RDNA 3 backend prioritization (high-performance DXGI adapter selection, FSR upscaling + frame generation default, zero NVAPI/Streamline/NGX overhead on non-NVIDIA GPUs).
- Clean `LARP_RAY_TRACING=0|1` profile/INI switching and BLAS-to-TLAS UAV barrier hardening for AMD Adrenalin stability.
- Ported `Gimzzy-Larp` audio DSP (`LARP_DSP_GAIN`, `LARP_DSP_CONVOLVE`), startup pipeline wait + 90 s stall protection (`LARP_PIPELINE_WAIT`), M&K sensitivity (`LARP_MOUSE_SENS`, `LARP_KEYBOARD`), and `options.ini` integration.
- Updated `kaixabank-launcher.exe` GUI (`v1.0`), English `README.md`, presets, and automated `build_and_sync.ps1` / `publish_release.ps1`.

## Next Milestones (`v1.1+`)
- In-game live runtime profiling telemetry on dense open-world & highway captures across AMD Adrenalin drivers (25.x/26.x) for both `1_RX_7800_XT.bat` (`series-s` `1920x1080`) and `2_Xbox_Series_X.bat` (`series-x` `RT ON`).
- Native WebView2 GUI controls for direct `options.ini` overrides (`ray_tracing`, `resolution`, `audio_gain`, `shader_wait`).
- Automated DXR/RTAS memory budget telemetry integration in `overlay.rs`.
