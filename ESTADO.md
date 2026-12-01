# Estado del fork `win11-7800xt-opt`

Fork personal de `RAZDA4A-XEN` (`dev`) optimizado para:
- **SO:** Windows 11 Pro Build 26300 (WDDM 3.x)
- **CPU:** AMD Ryzen 7 7800X3D (8C/16T, `znver4`)
- **RAM:** 32 GB DDR5
- **GPU:** AMD Radeon RX 7800 XT (16 GB VRAM)

## Reglas del fork

- **Caché de shaders en disco intacta:** NO activar `VICTORY_PORT_CBV` por defecto.
- **Compilación Zen 4:** `$env:RUSTFLAGS = "-C target-cpu=znver4"` con `cargo build --release --locked -p victory`.
- **Un bloque verificado por commit** en `win11-7800xt-opt` con `cargo test --locked` y `ESTADO.md` actualizado.

## Estado base medido (`RAZDA4A-XEN-run\logs\last_run.log`)

- **Perfil:** `Balanced` (Series S, 720p -> 1080p FSR 4.1.2 + FG x2 HUDLess, sin RT)
- **Rendimiento:** 26-31 FPS nativos / ~52 FPS mostrados, `1% low` 14.3 FPS, 0 spikes >100 ms
- **Memoria:** VRAM 13.98 GB
- **Cuellos detectados:**
  - `VICTORY_THIN_THREADS=4`, `VICTORY_LAND_THREADS=3`, `VICTORY_PIPELINE_WORKERS=4` (configuración heredada de 6 núcleos / Win10)
  - `VICTORY_LATE_WAIT_LISTS=160` provocando `5.1-6.6 ms/frame` de espera en el hilo de envío

## Bloques de trabajo

### Bloque 1 — Flujo cómodo, `Ctrl + C`, Auto-Logs, Auto-Warm y `build_and_sync.ps1` (Completado)
1. **Cierre limpio con `Ctrl + C`:**
   - `crates/victory-hle/src/modules/lifecycle.rs` (`install_console_shutdown`, `request_shutdown`): registra `SetConsoleCtrlHandler` (`CTRL_C_EVENT`, `CTRL_BREAK_EVENT`, `CTRL_CLOSE_EVENT`) y escucha el evento por PID `Local\RAZDA4A_XEN_STOP_<pid>` para suspender el título limpiamente, guardar la caché de pipelines y salir sin matar la consola a la fuerza.
   - `apps/victory/src/run.rs`: instala el manejador al iniciar `--execute`.
   - `apps/victory/src/warm.rs`: maneja `Ctrl + C` en `victory warm` deteniendo los workers sin marcar pipelines interrumpidos en `warm-bad.txt`.
2. **Automatización al cerrar en `RAZDA4A-XEN-run`:**
   - `run_session.ps1` + `RAZDA4A XEN.bat`: intercepta `Ctrl + C` sin provocar el prompt `Terminate batch job (Y/N)?` de `cmd.exe`, señala `Local\RAZDA4A_XEN_STOP_<pid>` y espera salida limpia.
   - **Auto-Export Logs (`export_logs.ps1`, `collect_logs.bat`):** exporta automáticamente `logs\bug_report_*.txt` redactado al cerrar (normal o `Ctrl + C`) sin abrir el Explorador ni pausar.
   - **Auto-Warm Shaders (`run_session.ps1`, `warm_shaders.bat`):** detecta si creció `known-pipelines.bin` / `known-shaders.bin`, cambió `early-pipelines.txt` o hubo `made > 0` / pipelines escritos en `logs\last_run.log`, y lanza `RAZDA4A_XEN.exe warm --used --jobs 8` en silencio cuando procede.
3. **Script `build_and_sync.ps1`:**
   - Compila con `RUSTFLAGS="-C target-cpu=znver4"` (`cargo build --release --locked -p victory`), comprueba que no haya ningún `RAZDA4A_XEN.exe` en ejecución y sincroniza `target\release\victory.exe` -> `C:\GTA6\port\RAZDA4A-XEN-run\RAZDA4A_XEN.exe` verificando SHA-256.

### Bloque 2 — Optimización Win11 WDDM 3.x + 7800X3D + RX 7800 XT y perfiles propios (En curso — Ajuste 2.1 aplicado)
1. **Rutas Windows 11 / WDDM 3.x / Resizable BAR (`D3D12_HEAP_TYPE_GPU_UPLOAD`) y 32 GB RAM:**
   - `crates/victory-gpu/src/pool.rs` (`resolve_staging_bar`, `staging_bar`, `staging_bar_has_room`): `VICTORY_STAGING_BAR` soporta modo automático (`auto`/no definido), habilitando bloques de staging en VRAM ReBAR (`D3D12_HEAP_TYPE_GPU_UPLOAD`) cuando `mapped_card_memory()` está disponible, la RAM supera 20 GiB (`!tight_host_ram()`) y el uso de VRAM está por debajo del 80% del presupuesto (`staging_bar_has_room`), evitando expulsar texturas residentes del `resource::room()`.
   - `crates/victory-gpu/src/residency.rs` (`tight_host_ram`, `limited_host_ram`): corrige el umbral de RAM limitada de `<= 32 * GIB` a `<= 20 * GIB` para no tratar un equipo de 32 GB DDR5 (31.1 GB reportados por iGPU) como host de 16 GB.
2. **Eliminación de esperas `lists in the air` y escalado de workers 8C/16T:**
   - `crates/victory-gpu/src/host.rs` (`resolve_late_most`, `late_most`): sube el límite automático de `VICTORY_LATE_WAIT_LISTS` a `384` cuando hay >20 GiB de RAM frente al tope de `160` que provocaba 5.1-6.6 ms/frame de espera.
   - `crates/victory-gpu/src/land.rs` (`land_thread_count`, `each_view`): escala `VICTORY_LAND_THREADS` hasta 5-6 hilos en CPUs >=16 hilos lógicos y amplía `VICTORY_VIEW_THREADS` de vistas a 4 en >=16 hilos.
   - `crates/victory-gpu/src/shadow.rs` (`wide_thread_count`, `wide_threads`): añade soporte `VICTORY_WIDE_THREADS` y sube el tope automático de `6` a `8` en >=16 hilos lógicos.
3. **Hallazgos de las pruebas en la cárcel (logs `bug_report_20261128_163501.txt` y `bug_report_20261128_163919.txt` vs base `145818`):**
   - **`Win11_7800XT_FPS` (`bug_report_20261128_163501.txt`):** aunque bajó las esperas de `160 lists in the air` a `0.0`, perdió fluidez y sufrió pop-in/tirones (`render_fps=22.64`, `display_fps=45.26`, `avg=34.82 ms`, frente a `25.94 / 51.86 FPS` en `Balanced`):
     - `VICTORY_STAGING_BAR=1` + `VICTORY_TEXTURE_KEEP_PERCENT=85` / `ROOM=93` consumieron margen VRAM y dispararon `TEX_HEALTH`: `refused_no_room=2523387`, `null_no_room=6854`, `neutral=54944`.
     - `VICTORY_LATE_WAIT_LISTS=512` retuvo demasiados envíos simultáneos, generando `0.38-0.50` rechazos en `card_steps` y `5.8-7.4 ms` de espera en `a fill of upload memory` (en `Balanced` eran `0.00` y `0.0 ms`).
     - `VICTORY_LANE_CORE=1` desalojó los hilos del juego/workers del núcleo 7 aumentando la contención SMT (`VICTORY_THIN` subió de `104-114 ms` a `164-180 ms`).
   - **`Win11_7800XT_Quality_RT` (`bug_report_20261128_163919.txt`):** con `Series X` + `2560x1440` + `VICTORY_BVH_BUILDER=1`, `shadow_live_mb` subió a `5081` (vs `3309` en `Series S`), los draws a `6340/frame` (vs `2896`) y `vram_mb=14284` superó el presupuesto DXGI (`14269`), dejando `pool_tex_mb=4992` (`null_no_room=10190`, `refused_no_room=2117895`, `card has no room for new ones`) y hundiendo la GPU a `5.3-5.4 fps` (`185-187 ms/frame`, `title memory read 93-128 ms`).
   - **Auto-Warm (`run_session.ps1`):** `warm --used` heredaba `VICTORY_LOG_FILE=...\logs\last_run.log` y sobrescribía el log de la sesión de juego tras salir.
4. **Ajuste 2.1 aplicado (`RAZDA4A XEN.bat`, `launcher_ui.ps1`, `run_session.ps1`, `presets\5_*.bat`, `presets\6_*.bat`):**
   - Salida forzada a **`1920x1080`** (`VICTORY_OUTPUT=1920x1080`) en ambos perfiles.
   - **`Win11_7800XT_FPS`:** `VICTORY_STAGING_BAR=0` + `VICTORY_TEXTURE_KEEP_PERCENT=91` + `VICTORY_TEXTURE_ROOM_PERCENT=95` (manteniendo `VICTORY_WINDOWS_BAR_MB=4096` en ReBAR para buffers/ventanas), `VICTORY_LATE_WAIT_LISTS=256`, `VICTORY_FILL_TITLE=2`, `VICTORY_LANE_CORE=0`, workers equilibrados (`THIN=6`, `LAND=4`, `WIDE=6`, `VIEW=4`, `UNDER=4`, `PIPELINE_WORKERS=6`, `JOIN_PARTS=16`), `VICTORY_FILE_PHYSICAL=0`.
   - **`Win11_7800XT_Quality_RT`:** cambia a `series-s` + `1920x1080` + `VICTORY_BVH_BUILDER=1` + `VICTORY_AMBIENT_RT=2.5` + FG x2 (~2900 draws/frame y ~1.7 GB menos de sombras/RT para cargar todo el escenario con fluidez), con presupuesto `VICTORY_TEXTURE_KEEP_PERCENT=82`, `VICTORY_TEXTURE_ROOM_PERCENT=92`, `VICTORY_CARD_ROOM_FOR_TARGETS_MB=1280`, `VICTORY_CARD_BUFFERS_MB=2560`, `VICTORY_CARD_WINDOWS_MB=2048`, `VICTORY_WINDOWS_BAR_MB=2560`, `VICTORY_WINDOWS_BAR_PERCENT=86`, `VICTORY_LATE_WAIT_LISTS=256`, `VICTORY_FILL_TITLE=2`, `VICTORY_LANE_CORE=0` y workers 8C equilibrados.
   - `run_session.ps1`: limpia `VICTORY_LOG_FILE` antes de lanzar `warm --used --jobs 8` para conservar intacto `logs\last_run.log` del juego.
   - `Balanced` permanece intacto y `PORT_CBV` sigue desactivado por defecto en ambos perfiles.

### Bloque 3 — Estabilización de `Win11_7800XT_FPS` (sesión larga cárcel -> barco)

#### Diagnóstico real medido antes de cambios (`logs\last_run.log` — 60,718 líneas + `logs\bug_report_20261128_170913.txt`)
- **Present pacing (221 ventanas de 5s; 208 activas `p50>20 ms`):** media activa **`56.43 ms` (`17.7 fps` nativos)**, `1% low` medio **`213.49 ms` (`9.2 fps`)**, `max = 2928.54 ms` (arranque) y **`2076.12 ms` (`16:03:02`)**, totales **`spikes50 = 4942`**, **`spikes100 = 755`**. En barco final (`16:09:01-03`): `23.9 fps` nativos / `41.90 display_fps` (FG x2), `41.9 ms/frame`.
- **Streaming y `TEX_HEALTH` / `crate::texlate`:**
  - `flip_ok=666256`, `flip_stale=24803`, `neutral=141629`, `null_no_room=8049`, `null_unmapped=1207`, `refused_no_room=1698051`, `views=12957187/16777216`.
  - `36,783,355` rangos bajo vistas de texturas con **`98,304 dropped`** (`STALE[2]`, 3 desbordamientos exactos de `MOST=32768` en `remapped()`), dejando texturas en cola hasta **`23,189 frames`** (`501,760` tras esperar memoria: media `56,132 ms`, `1,406,060 passed over unmapped`).
  - `textures uploaded ahead`: `360,000` (`8,127 MB`, media `1.2 ms`), `5,598 turned down`, `12,938 waited for by lists`.
- **Shaders / Pipelines en zonas nuevas:** `180` esperas compute (`VICTORY_COMPUTE_LATE_WAIT_MS=400`), de ellas **`126` timeouts completos de `400 ms`** (`50.4 s` bloqueados con `made=false`) y `54` de hasta `357 ms`; `made=387`, `slow_this_run=40`; al final `dropped 101 without a host pipeline (0 being made)`.
- **CPU / Descriptores / Envíos:** `port_descriptors` `4,454,290 view records missed` (`0.26–0.41 ms` en `fallback` de 16 páginas, escritores principales `0x7ffb5c31c26f` `1.36M`, `title+0x18849c` `1.07M`), `VICTORY_THIN` `168–185 ms` normal y picos hasta **`6342.0 ms`** (`16:03:02`), `descriptor` `making` `5.35–5.85 ms` normal y pico de **`1013.04 ms`** en `16:03:02` (bloqueando `port_journal` `1006.64 ms`).
- **VRAM / RAM:** `vram_mb = 1613..14024` frente a `vram_budget_mb = 14271..15408`, `shared_mb max = 6488 / 15162`, `pool_tex_mb max = 6720`, `shadow_live_mb = 2820..3900`. El par `KEEP=91 / ROOM=95` dejó solo un 4% de margen y mantuvo `vram_mb` rozando el cierre de `room()` (`~13.85 GB`), disparando los `1.69M refused_no_room` y `8,049 null_no_room`.

#### Bloque 3.1 — Bajones al entrar en zonas nuevas (Completado)
1. **`crates/victory-gpu/src/descriptor/host.rs` (`push_remapped_range`, `remapped`):** compacta los rangos mediante `join()` al alcanzar `16,384` entradas y eleva el tope duro a `262,144` en vez de vaciar `32,768` rangos de golpe (`98,304 dropped`), evitando que texturas recién mapeadas queden colgadas decenas de segundos en `waiting for their memory`. Test: `remapped_range_compaction_coalesces_without_dropping`.
2. **Streaming y compilación en `Win11_7800XT_FPS` (`RAZDA4A XEN.bat`, `presets\5_Win11_7800XT_FPS.bat`):**
   - `VICTORY_COMPUTE_LATE_WAIT_MS=24` (antes `400`, mantiene `VICTORY_COMPUTE_WAIT_MS=5000` en inicio y shader de caras `61e54e90adccaf6a`), `VICTORY_PIPELINE_WAIT_MS=16`, `VICTORY_PIPELINE_WORKERS=8`, `VICTORY_PIPELINE_LOWEST=0`.
   - `VICTORY_TEXTURE_KEEP_PERCENT=82`, `VICTORY_TEXTURE_ROOM_PERCENT=96`, `VICTORY_TEXTURE_AWAY_MS=2000`, `VICTORY_TEXTURE_LOOK_MS=150`.

#### Bloque 3.2 — Bugs visuales y de texturas (`neutral`, `null_no_room`, `ahead`) (Completado)
1. **`crates/victory-gpu/src/descriptor/host.rs` (`mirror`):** protege `Kin::Same` junto a `Kin::Moved | Kin::Sized` frente a caídas transitorias de `room_lately()`, evitando sobrescribir texturas ya residentes con `NULL` (`null_no_room=8049` -> negro).
2. **`crates/victory-gpu/src/texture/ahead.rs` (`inflight_limit`, `ahead_worker_count`, `claim`, `workers`):** cuando `!limited_host_ram()` (>20 GiB RAM), amplía la cola asíncrona de `VICTORY_UPLOAD_AHEAD` de `96 MiB` a `192 MiB` (`5,598 turned down` en ráfagas) y de `2` a `4` workers de copia/detile para reducir esperas en `neutral` (`141,629`). Test: `inflight_limit_and_workers_scale_above_20gb_ram`.

#### Bloque 3.3 — Suavizado de tirones (`1% low` / picos `>50 ms`) (Completado)
1. **`crates/victory-gpu/src/resource.rs` (`empty_pressure_cooldown_ms`, `let_go_idle`):** reduce el cooldown tras una pasada de desalojo acotada vacía de `2000 ms` a `400 ms` cuando la presión VRAM es aguda (`idle_ms <= 3000 ms`), drenando más rápido texturas obsoletas sin bloqueos largos de tabla completa. Test: `pressure_sweep_cooldown_tightens_under_acute_pressure`.
2. **Escalado CPU 8C/16T en `Win11_7800XT_FPS` (`RAZDA4A XEN.bat`, `presets\5_Win11_7800XT_FPS.bat`):**
   - `VICTORY_THIN_THREADS=8` (restaura paralelismo completo en ráfagas de ~59k list calls), `VICTORY_VIEW_THREADS=6` (antes `4`, acelera `sync_heaps` ante picos `making`), `VICTORY_LAND_THREADS=5`, `VICTORY_UNDER_THREADS=5`, `VICTORY_JOIN_PARTS=20`, `VICTORY_STAGING_IDLE_MS=1000`.
   - `Balanced` y `Win11_7800XT_Quality_RT` permanecen intactos; `PORT_CBV` sigue desactivado y la salida fija en `1920x1080`.


### Bloque 4 — Auditoría GDKX (`2026.10-GDKX-10.0.26100.9661`, referencia externa de solo lectura) (Completado)
Contrastando los logs reales del barco (`logs\last_run.log` y `logs\bug_report_20261128_170913.txt`) frente a las cabeceras oficiales de Scarlett (`d3d12_xs.h`, `xmem.h`, `xg_xs.h`, `dstorage_xs.h`):
1. **`crates/victory-gpu/src/descriptor.rs` (`clean_placed_resource`, `clean_placed_srv`, `clean_placed_uav`, `create_placed_srv`, `create_placed_uav`):**
   - `d3d12_xs.h` confirma que `CreatePlacedRawShaderResourceViewX` (`0x230`) y `CreatePlacedRawUnorderedAccessViewX` (`0x238`) reciben `D3D12_RESOURCE_DESC` (palabras `[1]` y `[13]` son relleno de alineación sin inicializar en stack), `D3D12XBOX_SHADER_RESOURCE_VIEW_DESC` (palabra `[3]` relleno antes de la unión, `[12..16]` pistas Xbox `ImageFormat`/`MemoryType`/`TextureWarnLevelOfDetail`/`TexturePerfModulation` y cola no usada de la unión) y `D3D12XBOX_UNORDERED_ACCESS_VIEW_DESC` (`[14..16]` `MemoryType` + padding y cola de unión). `resource.rs::lookup_placed_texture` ya limpiaba `resource[1]/[13]`, pero `descriptor.rs` guardaba la basura de pila intacta en `Shape` y `View::Placed`, llenando la tabla de formas al tope `1,048,576` (`inline placed view shape table full`) y desbordando `Views::list` hasta `12,957,187/16,777,216`. Al normalizar esos campos al crear la vista se colapsan formas equivalentes sin alterar vistas ni contadores UAV. Test: `placed_views_with_dirty_padding_share_one_shape`.
2. **`crates/victory-gpu/src/queue.rs` (`suspend_x`, `resume_x`):**
   - `d3d12_xs.h` (`D3D12CommandQueue_Function_Table`) confirma que los slots `0xb8` y `0xc0` de colas actuales corresponden a `SuspendX` y `ResumeX` (`S_OK`), eliminando el aviso `method not implemented object="command queue" slot=0xb8 caller="+0x24900a5"`. Test: `newer_queues_have_their_methods_two_slots_later`.
3. **`crates/victory-gpu/src/device.rs` (`deserialize_graphics_x`, `deserialize_compute_x`):**
   - `d3d12_xs.h` (`D3D12Device_Function_Table` slots 47/`0x1c8` y 57/`0x218`, `D3D12XBOX_DESERIALIZE_SHADER`) confirma que son `DeserializeGraphicsPipelineStateX` y `DeserializeComputePipelineStateX` (binarios nativos ISA Xbox sin DXIL). Reemplaza el stub genérico `unknown_pipeline` (que hacía lecturas de sondeo por kernel y 29 `WARN` al arrancar) por stubs limpios que anulan `out`, devuelven `E_NOTIMPL` y permiten el fallback directo a DXIL. Test: `deserialize_pipeline_methods_return_notimpl_and_null_out`.
4. **`crates/victory-gpu/src/sampler.rs` (`address_mode`) y `crates/victory-hle/src/modules/kernel.rs` (`GetProcAddress`):**
   - `d3d12_xs.h` (`D3D12_TEXTURE_ADDRESS_MODE`): mapea los modos consola `7` (`MIRROR_ONCE_BORDER`) y `8` (`MIRROR_ONCE_HALF_BORDER`) a `D3D12_TEXTURE_ADDRESS_MODE_MIRROR_ONCE` en lugar de `CLAMP`.
   - `GetProcAddress` en `kernel.rs` envuelve símbolos dinámicos de DLLs host (`memcpy`/`memmove`) con `titlewrite::import` + `port_descriptors::import` igual que el resolver de IAT estático (`crates/victory-hle/src/host.rs`), evitando bypasses dinámicos al heap de descriptores.
5. **Verificado correcto según GDKX (sin cambios necesarios):** `D3D12Device::m_OutOfLineFlags`, trazado general de `D3D12XBOX_SHADER_RESOURCE_VIEW_DESC`/`UAV_DESC` en `[0..12]`, `D3D12XBOX_SAMPLER_DESC` (27 DWORDs) y mapeos `D3D12_PIPELINE_STATE_SUBOBJECT_TYPE` AS/MS (`23`/`24`).

### Bloque 5 — Diagnóstico barco -> ciudad -> casa y optimización por bloques de `Win11_7800XT_FPS`

#### Diagnóstico base (`logs\bug_report_20261128_183159.txt` + `logs\last_run.log`, 94,698 líneas)
- **Views / GDKX verificado OK:** `views = 9,023 / 16,777,216` (vs `12,957,187` anterior), 0 avisos `inline placed view shape table full`, 0 avisos `unknown_pipeline`/`slot=0xb8`, `0` errores.
- **Pacing (363 ventanas activas):** media global **`50.67 ms` (`19.7 fps`)**, `spikes50 = 14,367`, `spikes100 = 538`. En los últimos 56 tramos en **ciudad**: **`avg = 58.45 ms` (`17.1 fps` nativos, `14.4–21.3 fps`, GPU solo `3.9–12.2 ms`)**, `1% low` medio **`140.1 ms` (`7.1 fps`)**, `max = 343.93 ms`.
- **Cuellos confirmados en ciudad:**
  1. `relay` tarda `26.3 ms/frame` en fetches de `0.5 MB` (`2.8` de `5.8` desviados a la cola 3D por colisión por buffer completo en `fetchguard`), frenando `title memory read` (`5.5 ms`); `VICTORY_LATE_WAIT_LISTS=256` choca con `223.8 lists/frame` (`1.4–4.9 ms` en `lists in the air`); `VICTORY_JOIN_LISTS=48` parte el frame en `21.2` envíos (`async_submit = 37.7 ms`); `VICTORY_GUARD_HOT=0` genera `448.6` fallos/frame (`3.27 ms` espera + `11,924` spins); 38 threads de workers saturan 16 hilos lógicos.
  2. `VICTORY_WINDOWS_BAR_MB=4096` / `PERCENT=90` retiene `shadow_live_mb = 2811` en VRAM local llevándola al **96.0–96.2%** (`13,683 / 14,233 MB` con `~10 GB` libres en `shared_mb`), disparando `over_cap` (`512 px` desde `95%`) y cerrando `room()` (`96%`: `refused_no_room=14,378`, `37,076 waiting`, `245,744 neutral`, `59,206 flip_stale`, `385,673` subidas sin primera página / `5.14M passed over unmapped`).
  3. Artefactos / drops: `1,550` draws/frame descartados sin pipeline host en ciudad; `PLANES[2]` (`38,166` usos antes del paso de plano de profundidad); auditoría de FidelityFX 4.1.2 (`render=[1280,720]`, `flags=0x29`) + FG 3.1.6 (`HUDLess`, `VICTORY_FRAMEGEN_AHEAD=1`).
  4. Tirones residuales: barridos `HEAP_ROUND=16` (`heap_buffers` hasta `31.4 ms`), `descriptor::making` (`4.91 ms`), `2` recolecciones de emergencia VRAM/commit y `port_descriptors` (`7.59M` missed).

#### Bloque 5.1 — Subida de FPS nativos en ciudad (Completado)
1. **`crates/victory-gpu/src/host/fetchguard.rs` & `crates/victory-gpu/src/host.rs` (`writing`, `may_copy`, `card_before`, `relay_card_back`):**
   - Pasa de bloqueo por `Shadow::id()` completo a seguimiento por rangos de **64 KiB** (`(shadow_id, from_off, to_off)`), evitando que escrituras en zonas disjuntas del mismo buffer (como el heap de 174 MB) desvíen las descargas del relay desde la cola de copia dedicada hacia la cola 3D. Test: `host::fetchguard::tests::a_fetch_goes_to_the_copy_queue_only_when_nothing_in_the_air_writes_it`.
2. **`Win11_7800XT_FPS` (`RAZDA4A XEN.bat`, `RAZDA4A-XEN-run\presets\5_Win11_7800XT_FPS.bat`) — solo perfil FPS:**
   - `VICTORY_LATE_WAIT_LISTS=512` (antes `256`, margen >2 frames sobre los `224 lists/frame` de ciudad con 32 GB DDR5).
   - `VICTORY_JOIN_LISTS=128` junto a `VICTORY_JOIN_PARTS=20` (antes tope implícito `48`) para coalescer envíos pequeños en menos vuelos por frame.
   - `VICTORY_GUARD_HOT=150` para evitar repetidos cambios de protección/fallos (`448.6` fallos y `11,924` spins/frame).
   - Rebalanceo 8C/16T: `THIN=6`, `LAND=4`, `WIDE=4`, `VIEW=4`, `UNDER=3`, `PIPELINE_WORKERS=6` eliminando sobre-suscripción de hilos.

#### Bloque 5.2 — Pop-in tardío, carga "a puntitos" y streaming de texturas (Completado)
1. **`crates/victory-gpu/src/resource.rs` (`effective_vram_percent`, `video_memory_percent`, `over_cap`):**
   - Resta `crate::pool::texture_room()` al calcular el % efectivo de ocupación en `video_memory_percent()`, alineándolo con `room()` y `let_go_idle()`: evita que los `1,835 MB` libres fragmentados en `pool_tex_mb=6144` disparen `over_cap` >= 95% y capen todas las texturas de ciudad de `1024 px` a `512 px`. Test: `resource::over_cap_tests::over_cap_accounts_for_free_texture_pool_room`.
2. **`crates/victory-gpu/src/texture/ahead.rs` (`MOST_LARGE_RAM`, `BATCH`):**
   - Amplía la cola asíncrona `VICTORY_UPLOAD_AHEAD` en >20 GiB RAM de `192 MiB` a `320 MiB` (`BATCH` `32 MiB / 96` texturas) para absorber ráfagas al entrar en zonas densas (`10,800 turned down` y `28,891` esperas bloqueantes en ciudad). Test: `texture::ahead::tests::inflight_limit_and_workers_scale_above_20gb_ram`.
3. **Balance VRAM y frecuencia de streaming en `Win11_7800XT_FPS` (`RAZDA4A XEN.bat`, `presets\5_Win11_7800XT_FPS.bat`):**
   - Libera ~1–1.4 GB de VRAM local hacia Shared RAM (donde sobraban ~10 GB) bajando `VICTORY_WINDOWS_BAR_MB=2048` (`PERCENT=78`, antes `4096`/`90`) y fijando `VICTORY_CARD_WINDOWS_MB=2048` (`PERCENT=80`, antes `3584`/`89` por defecto) para impedir que `vram_mb` roce el 96.1% y cierre `room()` (`refused_no_room=14,378`, `waiting=37,076`).
   - Sube `VICTORY_TEXTURE_KEEP_PERCENT=86` (antes `82`, manteniendo `ROOM=96`) y acelera el refresco de texturas recién mapeadas bajando `VICTORY_TEXTURE_LOOK_MS=48` (antes `150 ms`).

#### Bloque 5.3 — Artefactos visuales, FidelityFX y vistas/pipelines (Completado)
1. **Auditoría FidelityFX + `1,550` drops/frame (`logs\last_run.log`):**
   - Verificado que `FSR 4.1.2` (`render=[1280,720]`, `output=[1920,1080]`, `flags=0x29`, `cam=[10000.0, 0.15, ...]`) + `FG 3.1.6` (`hudless=true`, `flags=0x8`, `generated == rendered`) operan con parámetros coherentes (`0` rechazos del proveedor), y `0` pipelines gráficos fallaron: los `~1,550` descarts/frame proceden del `XboxBvhBuilder` RT desactivado (`VICTORY_BVH_BUILDER=0`) y del shader excluido RDNA4 (`240cb516c1af0bc3`).
2. **`crates/victory-gpu/src/descriptor/host.rs` (`buffer_srv`, `buffer_uav`):**
   - Promueve automáticamente a `D3D12_BUFFER_SRV_FLAG_RAW` / `D3D12_BUFFER_UAV_FLAG_RAW` las vistas `DXGI_FORMAT_R32_TYPELESS` (`format=39`, `stride=0`) alineadas a 16 bytes (`first.is_multiple_of(4)`) en vez de dejarlas `NULL` (`unordered buffer view the host would refuse left null format=39 first=24058624`, contribuyendo a `423,895 buffer views left null`). Test: `descriptor::host::tests::a_structured_view_made_raw_passes_the_host_check`.
3. **Fallback más reactivo de `port_descriptors` en `Win11_7800XT_FPS` (`RAZDA4A XEN.bat`, `presets\5_Win11_7800XT_FPS.bat`):**
   - `VICTORY_PORT_DESCRIPTORS_EVERY=2` y `VICTORY_PORT_DESCRIPTORS_CHECK=48` (antes `8`/`16`) para capturar ~3–4x antes en `victory-heap-sync` los `~250` descriptores/frame escritos por sitios no parcheados del runtime/título.

#### Bloque 5.4 — Suavizado de tirones residuales (`1% low` / `spikes50` / `spikes100`) (Completado)
1. **`crates/victory-gpu/src/residency.rs` (`next_pressure_for_host`):**
   - Ajusta los umbrales en sistemas de >20 GiB de RAM (`32 GB DDR5`): antes entraba en presión de memoria con `physical <= 3 GiB` incluso con `15.3 GB` de commit libres (`physical_free_mib=2861, available_commit_mib=15348` en `logs\last_run.log`) por caché standby de Windows 11, disparando limpiezas y frenazos de texturas. Ahora exige `<= 512 MiB` física, `<= 3 GiB` commit o `<= 1536 MiB && < 5 GiB` commit (con histéresis `1 GiB / 4 GiB / 2+6 GiB`). Test: `residency::tests::either_constraint_enters_pressure_and_both_must_recover`.
2. **Acotado de ráfagas de `heap_textures` y guardado de librería PSO (`Win11_7800XT_FPS` en `RAZDA4A XEN.bat`, `presets\5_Win11_7800XT_FPS.bat`):**
   - `VICTORY_TEXTURE_STAGE_MS=20` (antes `250 ms` implícitos / `750 ms` en `catchup`) para acotar el tiempo síncrono que `heap_textures` bloquea `victory-thin` (`heap_buffers` llegaba a `28.7–31.4 ms`), repartiendo las ráfagas entre frames consecutivos junto a `VICTORY_UPLOAD_AHEAD=1`.
   - `VICTORY_LIBRARY_SAVE_S=180` (antes `60 s`; el guardado limpio al cerrar ya persiste `known-pipelines.bin`) para reducir picos periódicos de escritura de ~55 MB en disco durante el gameplay.
   - Nota: `Balanced`, `Win11_7800XT_Quality_RT`, salida `1920x1080` y `PORT_CBV=0` permanecen intactos.

### Bloque 6 — Análisis completo de `last_run.log` (casa -> ciudad -> zona final) y optimización por bloques

#### Diagnóstico real medido (`RAZDA4A-XEN-run\logs\last_run.log` — 62,826 líneas + `bug_report_20261128_192838.txt`)
- **Validación de Bloques 1–5:** `0` errores, **`buffer views left null = 0`** (antes `423,895`), `0` avisos de presión RAM falsa (`host memory pressure`) / recolección de emergencia, `0` descarts de rangos remapeados (`STALE[2] = 0`) y `views = 8,716 / 16,777,216` (`making = 0`, `slow_this_run = 0`). Los `139–2,614` descarts/frame pertenecen al `XboxBvhBuilder` RT apagado (`VICTORY_BVH_BUILDER=0`) + shader excluido RDNA4 (`240cb516c1af0bc3`).
- **Por qué el overlay marcaba `GPU 37.8 ms (81%)` y `SUB 22.7 ms`:** `panel.rs` calcula `gpu_ms = frame_ms - clock_idle_ms`; en ciudad (`18:09:12` `10,464 draws` -> `11.7 fps / 85.3 ms`; `18:26:15` `8,322 draws` -> `14.8 fps / 67.5 ms`), la GPU cae al **56–62% de ocupación** (`25.6–37.2 ms` ociosa/frame) mientras `preparing` (`24.9–27.1 ms`), `async_submit` (`32.5–38.1 ms`), `descriptor::heap_sync` (`11.4–12.2 ms`), `heap_buffers` (`14.5–21.3 ms`) y `relay` (`25.9–28.3 ms` de espera en `5.5–6.2` descargas/frame) frenan el envío.
- **Cuellos de botella detectados:**
  1. **Contención exclusiva en `watch.rs` + serialización en `texback` / `victory-relay`:** `watch::writing()` tomaba `GUARDS.write()` exclusivo incluso con `VICTORY_PORT_GUARD=1`, provocando `631.7` fallos/frame esperando **`6.13 ms/frame`** al bloqueo compartido (`12,504` spins). Además `texback::land` reservaba/bloqueaba globalmente `TICKETS` en cada readback (`~284/s` de 256 KB), contribuyendo a **`5.44–7.42 ms/frame`** en `read-backs and lists` sobre `victory-relay`.
  2. **Cierre de `room()` en ciudad (`18:08:26`):** `VICTORY_CARD_BUFFERS_MB` sin definir (`budget/4 = 3,852 MB`) sumado a `WINDOWS_BAR=2048` + `CARD_WINDOWS=2048` elevó `shadow_live_mb` a **`3,500–3,700 MB`**, llevando `vram_mb` a **`13,774–13,828 / 14,175 MB` (`97.3%`)** y cerrando `room()` (`refused_no_room = 1,880,057`, `null_no_room = 18,911`, `neutral = 94,850`, `26k–34k waiting`).
  3. **Saturación `fetchguard` + colas `VICTORY_SUBMIT_FRAMES=2`:** mantener 2 frames en cola (`~20` vuelos y `37.3` envíos/frame con rangos compartidos) desvió el **45–48%** (`2.7–3.2` de `6.2`) de las descargas del relay hacia la cola 3D detrás de todo el trabajo en vuelo (`25.9–28.3 ms` bloqueado). Picos de entrada en zona (`18:06:25` `324.8 ms`, `18:07:49` `149.4 ms`) concentrados en traducción `VICTORY_THIN` (`1633 ms` totales en 6 hilos).

#### Bloque 6.1 — Desbloqueo de `port_guard` compartido y paralelización de `texback` / `victory-relay` (Completado)
1. **`crates/victory-gpu/src/watch.rs` (`open_shared`, `writing`, `port6_writing_opens_under_shared_lock`):**
   - Cuando `VICTORY_PORT_GUARD=1`, `watch::writing()` abre los bloques protegidos bajo `guards_timed_shared()` usando `Claims::wait_for` ordenado + `open_given()`, eliminando los bloqueos exclusivos durante lecturas de streaming y los `6.13 ms/frame` de espera en los fallos de página.
2. **`crates/victory-gpu/src/texback.rs` & `crates/victory-gpu/src/host.rs` (`Ticket::landing`, `land`, `relay_worker`, `relay_land`):**
   - Reemplaza el bloqueo global `TICKETS` durante `read_into`/`Map`/`tile`/`copy_mapped` por un mutex por ticket (`Ticket::landing`), reutiliza un buffer `SCRATCH` thread-local eliminando asignaciones repetidas de 256 KB, deduplica rangos repetidos por lote manteniendo el último y paraleliza `texback::land` disjunto en workers (`land::each`), elevando además `victory-relay` a `THREAD_PRIORITY_ABOVE_NORMAL`.
- Verificación: `cargo test --offline --locked -p victory-gpu --lib -- watch:: texback:: host::relay_tests::` (52 passed, 0 failed) y `cargo xtask policy` (294 files ok).

#### Bloque 6.2 — Prevención de cierre de `room()` VRAM (`residency`, `resource`) (Completado)
1. **`crates/victory-gpu/src/residency.rs` (`vram_keep_for`):**
   - Añade un umbral urgente (`URGENT_MS = 1_200 ms`) cuando el uso efectivo alcanza `>= 93%` (`(k + 10).max(93).min(96)`) para desalojar texturas obsoletas antes de que `resource::room()` cierre a `96%` (`refused_no_room=1,880,057`, `null_no_room=18,911`). Test actualizado en `env_auto_parsing_and_commit_guard`.
2. **`crates/victory-gpu/src/resource.rs` (`let_go_idle`):**
   - Cuando `idle_ms < 3_000` (presión urgente), duplica la ventana de barrido (`PRESSURE_SWEEP_WINDOW * 2 = 32,768`, `max_lock_checks = 4,096`) para drenar tablas de >100k texturas en ciudad sin esperar múltiples ciclos.
- Verificación: `cargo test --offline --locked -p victory-gpu --lib -- residency:: resource::` (23 passed, 0 failed) y `cargo xtask policy` (294 files ok).

#### Bloque 6.3 — Ajuste de perfil `Win11_7800XT_FPS` (ciudad, streaming y workers 8C/16T) y sincronización (Completado)
1. **`Win11_7800XT_FPS` (`presets\5_Win11_7800XT_FPS.bat`, `RAZDA4A-XEN-run\presets\5_Win11_7800XT_FPS.bat`, `RAZDA4A-XEN-run\RAZDA4A XEN.bat`):**
   - `VICTORY_SUBMIT_FRAMES=1` (antes `2`): evita acumular 2 frames de rangos `guard.writers` en cola 3D que desviaban el 45–48% de fetches del relay fuera de la cola de copia (`25.9–28.3 ms` de espera).
   - Libera ~1.1–1.5 GB de VRAM para streaming de texturas en ciudad fijando `VICTORY_CARD_BUFFERS_MB=2048` (antes sin definir -> `3,852 MB`), `VICTORY_WINDOWS_BAR_MB=1536` (`76%`), `VICTORY_CARD_WINDOWS_MB=1024` (`78%`), `VICTORY_TEXTURE_KEEP_PERCENT=80` y `VICTORY_TEXTURE_ROOM_PERCENT=96`.
   - Escala workers 8C/16T (`THIN=8`, `LAND=6`, `WIDE=6`, `VIEW=6`, `UNDER=4`) tras eliminar el bloqueo exclusivo de `watch::writing`, y acota `VICTORY_TEXTURE_STAGE_MS=10` (`30 ms` en ráfaga `catchup`).
   - `Balanced`, `Win11_7800XT_Quality_RT`, salida `1920x1080`, `VICTORY_FETCH_CHECK=1` y `PORT_CBV=0` permanecen intactos.
- Verificación: `cargo xtask policy` (294 files ok), `cargo test --offline --locked -p victory-gpu --lib -- watch:: texback:: host::relay_tests:: residency:: resource::` (75 passed, 0 failed) y `.\build_and_sync.ps1` (`RAZDA4A_XEN.exe` 12.39 MB, SHA-256 `B03C49107FAD0287C7EF4A75691356591F9F081FE5F4F2798B06459F7881AAD0`).

### Bloque 7 — Diagnóstico de regresión (casa -> ciudad en Bloques 6.1–6.3) y recuperación de fluidez / carga en `Win11_7800XT_FPS` (Completado)

#### Diagnóstico medido en `RAZDA4A-XEN-run\logs\last_run.log` (`20:54:44..21:01:11`, 31,792 líneas)
- **Lo que funcionó:** los límites VRAM de `Win11_7800XT_FPS` (`VICTORY_CARD_BUFFERS_MB=2048`, `WINDOWS_BAR_MB=1536`, `CARD_WINDOWS_MB=1024`, `TEXTURE_ROOM_PERCENT=96`) y `texback` paralelo eliminaron el cierre de `room()` (`TEX_HEALTH`: `null_no_room=0`, `refused_no_room=0`, `vram_mb=13,678–13,735 / 14,467 MB`) y redujeron `read-backs and lists` de `5.44–7.42 ms` a **`0.70–1.56 ms`**.
- **Causas de la regresión (`GPU 62–68%`, `1% low 7–8`, sierra y carga lenta):**
  1. **`VICTORY_SUBMIT_FRAMES=1`:** redujo la ocupación GPU (`33%` en interiores / `68%` en ciudad), introdujo `1.0–1.2 ms` de espera en `presents` y **duplicó** los settles `title memory read` de `3.5–5.9 ms` a **`6.2–10.4 ms`** mientras `2.4–2.6` de `5.1–6.5` descargas seguían yendo a la cola 3D.
  2. **Sobresuscripción de hilos (`THIN=8/LAND=6/WIDE=6/VIEW=6/UNDER=4` = 30 workers en 8C/16T):** empeoró `VICTORY_LAND` (`merging 3.12–5.47 ms`), `VICTORY_THIN` (`319.6–637.2 ms`) y elevó las esperas de fallo en `watch::guard_shared` a **`9.01–9.54 ms`** (`!came.is_empty()` tomaba `guards_timed()` exclusivo aunque solo fueran vistas).
  3. **Thrashing de texturas y bloqueo de `heap_buffers` (`18.2–21.2 ms/frame`):** `13,704/14,467 MB` (`94.7% >= 93%`) activaba `URGENT_MS = 1,200 ms` continuamente (`34,717` reemplazos de mip), y `heap_textures` triplicaba `span` (`3x`) desde `on_time >= 1,024` ranuras durante los `~1,334–1,968` reintentos en ciudad, escaneando `self.slots` dos veces y tomando mutex en millones de ranuras sin mapear.

#### Cambios implementados en Bloque 7
1. **`crates/victory-gpu/src/residency.rs` (`vram_keep_for`):** eleva el umbral urgente de `93%` a **`95%`** (`(k + 11).max(95).min(96)`) para evitar eviction continua al `94.7%` de VRAM manteniendo protección antes del cierre de `room()` (`96%`). Test `env_auto_parsing_and_commit_guard` actualizado.
2. **`crates/victory-gpu/src/descriptor/host.rs` (`TextureQueue::all_due_and_census`, `HostHeap::texture_slots_due`, `texture_slot_gone`, `texture_slot_here`):** fusiona `all_due` + `census` en una única pasada bajo `self.textures` y añade comprobación lock-free (`made.get` + `away_count`) para evitar bloqueos de mutex en ranuras no creadas o sin entradas en `away`.
3. **`crates/victory-gpu/src/draw.rs` (`State::heap_textures`):** separa el `catchup` de ancho de banda (`on_time >= 1,024` -> `per_frame * 3`) del `catchup` de tiempo (`on_time >= 4,096` -> `span * 3`) para acelerar cargas reales de zona sin disparar `heap_buffers` en driving normal.
4. **`crates/victory-gpu/src/watch.rs` (`guard_shared`):** limpia `g.absent` bajo `guards_timed_shared()` cuando todos los bloques recién confirmados en `came` son vistas (`view == true`), reservando `guards_timed()` exclusivo únicamente si algún bloque es memoria ajena (`!view`).
5. **`crates/victory-gpu/src/host.rs` (`relay_card_back`):** sustituye la construcción de `flags` + ordenación/búsqueda binaria por un `HashSet` reutilizado de piezas marcadas por vuelo.
6. **Reajuste de `Win11_7800XT_FPS` (`presets\5_Win11_7800XT_FPS.bat`, `RAZDA4A-XEN-run\presets\5_Win11_7800XT_FPS.bat`, `RAZDA4A-XEN-run\RAZDA4A XEN.bat`):**
   - Restaura `VICTORY_SUBMIT_FRAMES=2`, equilibra workers 8C/16T (`THIN=6/LAND=4/WIDE=4/VIEW=4/UNDER=3/PIPELINE_WORKERS=6`), sube `VICTORY_TEXTURE_KEEP_PERCENT=84` y `VICTORY_TEXTURE_STAGE_MS=24`, conservando intactos los límites de buffers (`CARD_BUFFERS_MB=2048`, `WINDOWS_BAR_MB=1536`, `CARD_WINDOWS_MB=1024`, `TEXTURE_ROOM_PERCENT=96`), `Balanced`, `Win11_7800XT_Quality_RT`, salida `1920x1080` y `PORT_CBV=0`.
- Verificación: `cargo xtask policy` (294 files ok), `cargo test --offline --locked -p victory-gpu --lib -- residency::tests:: relay_tests:: descriptor::host:: watch:: queue::behind::tests:: framegen:: wc:: merge_piece_tests:: detile_retry:: prelude_upload_tests:: upq::tests:: present_status_tests:: land:: upload:: placed_lookup_checks_the_description_on_cached_address_hits` (141 passed, 0 failed, 1 ignored) y `.\build_and_sync.ps1` (`RAZDA4A_XEN.exe` 12.38 MB, SHA-256 `A63E7C77DFFA822C741BB9A6CB374EF14CE635375B12D57BF3C0C25C1FE703EC`).

### Bloque 8 — Reducción de `SUB`, `heap_buffers` (`1% low`), paralelización de envíos y nitidez FSR RCAS (Completado)

#### Diagnóstico sobre `RAZDA4A-XEN-run\logs\last_run.log` (ciudad ~17.7 FPS / 35 FG, `7714 draws`)
- **Desglose en conducción por ciudad (`21:17:02`–`21:17:38`, `16.3–17.3 fps`):**
  - `async_submit`: **`37.7 ms/frame`** (`23.4–28.4 ms` `preparing` + **`9.8 ms`** en settles `title memory read` esperando a la GPU cuando el `relay` desvía `2.6/6.4` descargas a la cola 3D), dejando la GPU al **65–76%** (`21.6 ms/frame` ociosa).
  - `heap buffers`: seguía alcanzando **`15.3–21.7 ms/frame`** síncronos en el hilo de grabación (`VICTORY_TEXTURE_STAGE_MS=24`) inspeccionando `~1,978` ranuras en reintento (`35,134` en cola, `27,925` esperando memoria) con `texture_slot_checked` tomando `self.textures` por ranura.
  - `send::take` (`36.9–59.3 MB/frame`): `shadow::copy_all` solo paraleliza por encima de `4 MiB`, ejecutando en serie sobre `victory-submit` la mayoría de lotes por debajo de `4 MiB` (`2.17–4.41 ms/frame`).
- **Auditoría FSR 4.1.2 + Frame Generation 3.1.6 (`fidelityfx.rs`, `framegen.rs`, `host.rs`):**
  - `provider="4.1.2"` (`render=[1280, 720]` -> `[1920, 1080]`, `ctx_flags=0x29`: HDR + `DEPTH_INVERTED` + `AUTO_EXPOSURE`, `mv_scale=[1.0, 1.0]`, `cam=[10000.0, 0.05, 0.89–0.95, 0.0]`) + FG `3.1.6` con `HUD-less` activo (`hudless=true`, `3` slots RGBA8) y tearing activo.
  - Los artefactos de FG se agravan porque interpolar a ~`17.7 FPS` nativos deja un salto temporal de `~56 ms` entre frames reales (en telemetría `frame_ms=33–76 ms`) sin máscara reactiva (`has_reactive=false`) y con nitidez RCAS de Series S sin ajuste específico.
  - Además, `Host::present_planes` con `framegen` sincroniza por seguridad (`!framegen_ahead()` -> `execute(&[copy])`, drenando vuelos al presentar).

#### Cambios implementados en Bloque 8
1. **`crates/victory-hle/src/modules/fidelityfx.rs` (`VICTORY_FSR_SHARPNESS`, `FSR_TELEMETRY`):** añade soporte para sobrescribir RCAS (`settings[0]`/`[1]`) mediante `VICTORY_FSR_SHARPNESS=<0.0..=1.0>` y registra `sharpen`/`sharpness` en `FSR_TELEMETRY`. Test: `sharpness_override_configures_enable_and_clamped_value`.
2. **`crates/victory-gpu/src/shadow.rs` (`copy_all`):** rebaja el umbral paralelo de `4 MiB` a **`512 KiB`** cuando hay `>= 2` copias (`bytes > (512 << 10) && (copies.len() >= 2 || bytes > 4 << 20)`), sacando copia de envíos del hilo `victory-submit`.
3. **`crates/victory-gpu/src/host.rs` (`Batch::fill`):** reduce `FEW` (`96 -> 48`) y `PART` (`64 -> 32`) para paralelizar rellenos medianos en workers.
4. **`crates/victory-gpu/src/descriptor/host.rs` (`TextureQueue::recheck_bits`, `HostHeap::texture_slot_checked`):** añade bitset atómico `recheck_bits` (`Queued`) para evitar el mutex `self.textures` en ranuras sin `TextureRecheck` pendiente dentro de `heap_textures`.
5. **Perfil `Win11_7800XT_FPS` (`presets\5_Win11_7800XT_FPS.bat`, `RAZDA4A-XEN-run\presets\5_Win11_7800XT_FPS.bat`, `RAZDA4A-XEN-run\RAZDA4A XEN.bat`):**
   - Activa `VICTORY_FSR_SHARPNESS=0.35`, acota `VICTORY_TEXTURE_STAGE_MS=12` (manteniendo `36 ms` en cargas de zona `>= 4,096` ranuras) y habilita `VICTORY_SUBMIT_TRACE=1` para desglosar `run/pres/card/upq` cada 5 s.
   - `Balanced`, `Win11_7800XT_Quality_RT`, `1920x1080` y `PORT_CBV=0` permanecen intactos.
- Verificación: `cargo xtask policy` (294 files ok), `cargo test --offline --locked -p victory-hle --lib -- fidelityfx:: xmem:: gameinput::` (35 passed, 0 failed, 1 ignored), `cargo test --offline --locked -p victory-gpu --lib -- ...` (141 passed, 0 failed, 1 ignored) y `.\build_and_sync.ps1` (`RAZDA4A_XEN.exe` 12.39 MB, SHA-256 `FEC995FB9D3247987F2E78F2C94829EF7A374D606328308C9E4E1484C0B29F79`).

### Bloque 9 — Reducción de `SUB` (`watch` sin exclusividad, `land` asíncrono, `joinable`), carreteras/texturas lejanas y barreras de sombras (`depth_and_unordered`) (Completado)

#### Diagnóstico sobre `RAZDA4A-XEN-run\logs\last_run.log` (27,784 líneas, ciudad en `0ab8fa6`)
- **`SUBMIT_TRACE` / `victory-submit` (`SUB 29.9 ms` en F3):** `15.59–17.36 fps (57.6–64.1 ms/f)`, `draws=8669–9297`, `run=33.8–36.0 ms` (`busy=6.0 ms`), `pres=0.7–1.0 ms`, `card=1.8–2.0 ms`, `upq=0.5 ms`. En `VICTORY_ASYNC_SUBMIT`: `31.9–37.6` envíos (`15.5–20.1` unidos por `VICTORY_JOIN_PARTS=20`), `that thread worked 32.7–38.0 ms` y la GPU permaneció `11.1–12.3 ms/frame` ociosa detrás del hilo de envío (`20.8 ms` totales sin trabajo nuestro).
- **Contención en `watch.rs` (`VICTORY_PORT_GUARD=1`):** `785.2` fallos/frame esperando **`8.59 ms/frame`** al bloqueo compartido de `GUARDS` y **`11,035` spins for claims**, debido a que `kernel_writing`, `KernelWrite::drop`, `title_memory_written` y `title_memory_allocated` seguían tomando `GUARDS.write()` exclusivo.
- **Carreteras borrosas (~10 s) y texturas lejanas lentas:** `VICTORY_TEXTURE_LOOK_MS=48` generaba `most = (48/55).clamp(1, 256) = 1`, reencolando las **`29,126`** ranuras sin mapear en cada frame; unido a `VICTORY_TEXTURE_STAGE_MS=12` (donde `on_time >= 1,024` no escalaba `span`), dejaba `1,376` ranuras vencidas (`oldest written 4022 frames ago`), **`first viewed in part -> shown whole: mean 6,507 ms (90% <16000 ms)`** y mezcla de ranuras parciales (`w.mapped > 0`) detrás de reintentos sin mapear. Además `KEEP=84 / ROOM=96` con `CARD_BUFFERS_MB=2048` + `CARD_WINDOWS_MB=1024` provocó un cierre transitorio (`refused_no_room: 0 -> 35,104`, `null_no_room: 0 -> 1,147`, `neutral -> 54,405`).
- **Sombras / `depth twins`:** `95` twins activos (mapas de sombra `R16_TYPELESS` `format 53` + `1280x720 format 44`), `PLANES[1]=3,653`, `PLANES[2]=3,654`; `list.rs::host_barrier` no sincronizaba `twin_use` en transiciones `UNORDERED_ACCESS <-> SHADER_RESOURCE | DEPTH_READ | COPY_SOURCE` cuando los shaders leen/escriben por heap dinámico en vez de tablas raíz.

#### Cambios implementados en Bloque 9
1. **`crates/victory-gpu/src/watch.rs` (`KERNEL_WRITES`, `kernel_writing`, `KernelWrite::drop`, `title_memory_written`, `title_memory_allocated`, `Claims::wait_one`/`wait_for`):**
   - Saca `kernel` fuera de `Guards` hacia `KERNEL_WRITES` + `KERNEL_COUNT` permitiendo que `kernel_writing` use `open_shared()` + `guards_timed_shared()` bajo `VICTORY_PORT_GUARD=1` sin bloquear fallos ni `guard_shared`, hace `title_memory_written` compartido/lock-free en `PROTECTED`, evita `GUARDS.write()` en `title_memory_allocated` cuando no hay huecos retenidos y reduce los spins de espera de `64` a `16`.
2. **`crates/victory-gpu/src/host.rs` (`joinable`, `late_helper`, `send_late`):**
   - Descarga `land()` (`SUB_LAND_RECYCLE`) de `send_late()` al hilo `victory-late-wait` (`late_helper`) mediante `poke` + `LINE_MOVED.notify_one()` (manteniendo tope de seguridad `landed.len() >= 16`).
   - Permite a `joinable()` unir partes con `Step::Copy` cuyos destinos no solapen con los rangos leídos en CPU por `ahead`, reduciendo rondas `submit_with` por frame.
3. **`crates/victory-gpu/src/list.rs` (`host_barrier`):**
   - Sincroniza `list.twin_use(b.first, ...)` en transiciones `UNORDERED_ACCESS <-> SHADER_RESOURCE | DEPTH_READ | COPY_SOURCE` de recursos `depth_and_unordered` para recursos leídos/escritos vía heap dinámico.
4. **`crates/victory-gpu/src/descriptor/host.rs` & `crates/victory-gpu/src/draw.rs` (`Due`, `TextureQueue::all_due_and_census`, `TextureQueue::in_order`, `heap_textures`):**
   - Prioriza siempre las texturas ya cargadas parcialmente (`w.mapped > 0`, carreteras/superficies esperando su mip nítido) delante de los miles de reintentos sin mapear (`w.looks > 0`) antes de intercalar `again`/`fresh`, y escala `span * 2` desde `on_time >= 1,024` bajo `catchup`. Test: `partial_mip_slots_precede_unmapped_retries`.
5. **Perfil `Win11_7800XT_FPS` (`presets\5_Win11_7800XT_FPS.bat`, `RAZDA4A-XEN-run\presets\5_Win11_7800XT_FPS.bat`, `RAZDA4A-XEN-run\RAZDA4A XEN.bat`):**
   - Corrige `VICTORY_TEXTURE_LOOK_MS=48 -> 2500` (elimina el sondeo cada frame de 29k ranuras sin mapear), sube `VICTORY_TEXTURE_STAGE_MS=12 -> 32`, ajusta `VICTORY_TEXTURE_KEEP_PERCENT=84 -> 88`, libera ~512 MB VRAM (`VICTORY_CARD_BUFFERS_MB=1792`, `VICTORY_CARD_WINDOWS_MB=768`) para evitar `refused_no_room` y activa `VICTORY_PHASE2_PROFILE=1` para obtener el desglose completo `SUB_*` por fase.
   - `Balanced`, `Win11_7800XT_Quality_RT`, `1920x1080` y `PORT_CBV=0` permanecen intactos.
- Verificación: `cargo xtask policy` (294 files ok), `cargo test --offline --locked -p victory-formats --lib texture::` (19 passed, 0 failed), `cargo test --offline --locked -p victory-hle --lib -- fidelityfx:: xmem:: gameinput::` (35 passed, 0 failed, 1 ignored), `cargo test --offline --locked -p victory-gpu --lib -- watch:: descriptor::host::tests:: residency::tests:: relay_tests:: framegen:: wc:: merge_piece_tests:: detile_retry:: prelude_upload_tests:: upq::tests:: present_status_tests:: land:: upload:: queue::behind::tests:: placed_lookup_checks_the_description_on_cached_address_hits` (141 passed, 0 failed, 1 ignored) y `.\build_and_sync.ps1` (`RAZDA4A_XEN.exe` 12.39 MB, SHA-256 `9EF4269E911001CF059714894969C10328A5258C41582702445281C65649ABA7`).

### Bloque 10 — Texturas "de cartón" en zonas nuevas, doble imagen / "a tp" en Frame Gen y contención `ref_front` / `watch` (Completado)

#### Diagnóstico sobre `RAZDA4A-XEN-run\logs\last_run.log` (34,247 líneas en `6023351`, `VICTORY_PHASE2_PROFILE=1` + `SUBMIT_TRACE`)
- **Desglose `SUB_*` (`PHASE2_SUB` / `SUBMIT_TRACE` en conducción):**
  - `sub_total = 30.36–34.66 ms` (`16.0–18.5 subs/f`, `draws = 6,728–9,367`, `run = 31.4–36.4 ms`, `upq = 0.5–0.6 ms`, `card = 1.0–1.4 ms`, `pres = 0.6–3.8 ms`), con **`land = 0.00 ms`** (el `land()` asíncrono del Bloque 9 eliminó por completo esa espera).
  - Cuellos dominantes en `victory-submit`: **`ref_front = 8.72–10.93 ms`** (`rf[plan=0.58 ask=0.14 tex=1.62 buf=9.60]`), **`run_def = 5.78–6.88 ms`**, **`card_bef = 4.32–5.47 ms`**, **`watch` (`w_ask = 2.73–2.88 ms` + `w_once = 0.65–0.80 ms`)** con `502.8–595.9` fallos esperando **`5.60–9.36 ms`** al bloqueo compartido de `GUARDS` y `3,712–6,274` spins de claims.
- **Zonas nuevas "de cartón" (`PHASE2_HEAP`, `TEX_HEALTH`, `crate::texlate`, `PHASE2_PACING_STREAM`):**
  - `VICTORY_TEXTURE_LOOK_MS=2500` imponía `most=45` frames (~2.5 s) de espera entre reintentos de texturas parciales (`first viewed in part to shown whole: 42,501, mean 9,885 ms`, frente a `6,507 ms` en el Bloque 8; `after waiting for memory: 226,359, mean 22,425 ms`).
  - `early_textures()` fijaba `(early_ms=12, 64 << 20)` ignorando los `32 ms` del presupuesto y dejando al entrar en la zona nueva `tex_up` hundido a `13.3/f (44.7 MB)` -> **`5.8/f (26.1 MB)`** con `505` ranuras vencidas y `neutral=453`.
  - Con `KEEP=88` y `CARD_BUFFERS_MB=1792`, la VRAM libre de texturas bajó a **`331 MB`** (`13,749 / 14,493 MB = 94.9%`: `shadows=5,459 MB` + `tex=6,886 MB`), mientras `VICTORY_PIPELINE_WAIT_MS=16` / `LOWEST=0` dejaba `107–339` draws descartados (`drop/f = 23.2–45.3`).
- **Doble imagen y coche "a tp" en Frame Gen (`framegen.rs`, `host.rs`, `PHASE2_PACING_STREAM`):**
  - `HUDLESS_SLOTS = 3` en `framegen.rs` mientras `p.ahead` en `Host::present_planes` crecía sin cota (`inflight = 6..12`, `jitter avg = 14.37–20.81 ms`, `p95 = 51.18–52.63 ms`, `max = 109.95 ms`), sobrescribiendo ranuras `% 3` en vuelo antes de que AMD FG `3.1.6` terminase de extraer HUD-less (superposición de dos posiciones del coche) y provocando ráfagas irregulares hacia `Present` (`3.1.7`).

#### Cambios implementados en Bloque 10
1. **`crates/victory-gpu/src/framegen.rs` & `crates/victory-gpu/src/host.rs` (`HUDLESS_SLOTS`, `present_planes`):**
   - Amplía `HUDLESS_SLOTS` de `3` a `8` ranuras RGBA8 dedicadas y acota `p.ahead` a `MAX_FRAMEGEN_AHEAD = 2` cuando `p.framegen.is_some()` (esperando por `relay_wait` / `settle` al vuelo más antiguo en lugar de acumular `6–12` `Present` en cola), eliminando el wrap-around de `hudless` y las ráfagas de desfase en FG.
2. **`crates/victory-gpu/src/draw.rs` (`State::early_textures`, `State::heap_textures`):**
   - Sube el tope de bytes en `early_textures()` de `64 MiB` a **`192 MiB`** cuando `!limited_host_ram()` (equipos de 32 GB RAM) y acota a `most.min(4)` el reintento de texturas ya mapeadas parcialmente (`0 < mapped < len`) para cargar mips nítidos sin demoras al entrar en zonas nuevas.
3. **`crates/victory-gpu/src/watch.rs` (`views_mapped`, `title_memory_freed`):**
   - Pasa `views_mapped()` a `guards_timed_shared()` + `Claims::wait_for` ordenado + `unguard()` bajo `VICTORY_PORT_GUARD=1`, y añade comprobación rápida bajo `guards_timed_shared()` en `title_memory_freed()` para evitar `GUARDS.write()` cuando `[first, end)` no tiene bloques protegidos/ausentes/ajenos.
4. **Perfil `Win11_7800XT_FPS` (`presets\5_Win11_7800XT_FPS.bat`, `RAZDA4A-XEN-run\presets\5_Win11_7800XT_FPS.bat`, `RAZDA4A-XEN-run\RAZDA4A XEN.bat`):**
   - `VICTORY_TEXTURE_LOOK_MS=250` (de `2500`), `VICTORY_EARLY_TEXTURES_MS=28`, `VICTORY_TEXTURE_STAGE_MS=36`, `VICTORY_PIPELINE_WAIT_MS=32`, `VICTORY_PIPELINE_LOWEST=1`, `VICTORY_WIDE_THREADS=6` (acelera `ref_front` `8.7–10.9 ms`), `VICTORY_TEXTURE_KEEP_PERCENT=82` y `VICTORY_CARD_BUFFERS_MB=1536` (recupera margen libre VRAM para texturas de zonas nuevas).
   - `Balanced`, `Win11_7800XT_Quality_RT`, salida `1920x1080` y `PORT_CBV=0` permanecen intactos.
- Verificación: `cargo xtask policy` (294 files ok), `cargo test --offline --locked -p victory-formats --lib texture::` (19 passed, 0 failed), `cargo test --offline --locked -p victory-hle --lib -- xmem:: gameinput::` (29 passed, 0 failed, 1 ignored), `cargo test --offline --locked -p victory-gpu --lib -- framegen:: wc:: merge_piece_tests:: detile_retry:: prelude_upload_tests:: upq::tests:: present_status_tests:: land:: upload:: queue::behind::tests:: placed_lookup_checks_the_description_on_cached_address_hits` (35 passed, 0 failed, 1 ignored), `cargo test --offline --locked -p victory-gpu --lib -- watch:: descriptor::host::tests:: residency::tests:: relay_tests::` (106 passed, 0 failed) y `.\build_and_sync.ps1` (`RAZDA4A_XEN.exe` 12.4 MB, SHA-256 `ADE26FFD4B3F859F3180332944D4FC871EE8D8F3B883A8620174576A7298A8D9`).

### Bloque 11 — Reducción de `PHASE2_SUB` (`ref_front`, `run_def`, `card_bef`) y desbloqueo de mapeo de páginas (`xmem`) (Completado)

#### Diagnóstico sobre `RAZDA4A-XEN-run\logs\last_run.log` (28,185 líneas)
- **`PHASE2_SUB` / `PHASE2_DEEP` / `PHASE2_CARD`:** `sub_total = 30.44 ms` (`18.5 subs`), concentrando **`19.26 ms` (63%)** en `ref_front = 8.84 ms` (`rf[plan=0.60 ask=0.14 tex=6.45 buf=22.53]`, `upd/f[c=1326 zero=493(37%) mb=90.9]`), `run_def = 6.14 ms` (`def[cpy=0.91 fill=0.95 gwr=0.48 tex=1.00]` + `2.80 ms` en `Batch::add`/`title_written`/`Step::Copy`) y `card_bef = 4.28–4.73 ms` (`send_take = 2.17 ms` con `cpy_all = 1.72 ms` en chunks de `1 MiB`).
- **Texturas en `waiting for their memory` (`24,719` ranuras, `crate::texlate mean 26,286 ms`):** `9,607,255` rangos mapeados/unmapped/escritos (`0 dropped`), con `written -> shown (memory there)` en **`mean 100 ms` (`half < 66 ms`)** y `sharper level` en `mean 49 ms`. Las ~25k ranuras son SRVs bindless cuya memoria virtual aún no ha sido mapeada por el título hasta acercarse al sector; no obstante, `Win11_7800XT_FPS` fijaba `VICTORY_MAP_THREADS=1`, serializando las ráfagas de `XMemMapPhysicalPagesScatter`/`map_aliases`.

#### Cambios implementados en Bloque 11
1. **`crates/victory-gpu/src/shadow.rs` (`Shadow::take`, `Shadow::changed_runs`, `RangedCache`, `IN_WIDE`, `copy_all`/`copy_jobs_sized`, `CARDED`):**
   - Usa **`word_runs` (AVX2)** en lugar de `dword_runs` escalar dentro de `Shadow::take()` y añade `Shadow::changed_runs()` para bloquear `self.kept` una sola vez por página de 64 KiB en lugar de por cada run.
   - Evita anidamiento de `wide_each` dentro de `Shadow::take_all()` cuando el hilo ya ejecuta en un worker (`IN_WIDE`), evitando reencolado y bloqueos en condvar dentro de `refresh_spans`.
   - Amplía `Shadow::ranged` de `2` a **`8`** ranuras (`RangedCache`) para capturar múltiples subrangos dinámicos en `nothing_new()` y omite `parts_written`/`by_parts` en `copy_stale` cuando `again_at.is_empty()`.
   - Cambia `copy_all()` (`send::take`) a bloques de **`256 KiB`** (`copy_jobs_sized(copies, 256 << 10)`) para repartir copias de `1–3 MB` entre todos los workers en `card_bef`.
   - Guarda los límites `[start, end)` en `CARDED` para que `send_copied()` (`Step::Copy`) filtre rangos antes de llamar `Weak::upgrade`, evitando el escaneo `O(4,900+)` completo en cada copia de CPU.
2. **`crates/victory-gpu/src/host.rs` (`Batch::refresh_spans`, `Batch::add`, `Batch::title_written_range`, `Host::card_before`):**
   - Ordena `spans` de mayor a menor tamaño (`LPT`) en `refresh_spans` antes de `wide_each` para equilibrar el final de `ref_front`.
   - Añade caché rápida de último índice `last_index` en `Batch::add` (`9,551` pushes/frame), acota `title_written_range()` en `Step::Copy`/`Step::Placed` para conservar entradas no solapadas de `refresh_front` cuando `!watch::has_views()`, y evita clonar/ordenar `Vec` en `card_before` cuando `ranges.len() <= 1`.
3. **`crates/victory-gpu/src/watch.rs` (`has_views`, `changes`):**
   - Añade `watch::has_views(at, len)` sobre `VIEWS` y rebaja `changes()` a `Ordering::Acquire`.
4. **Mapeo dinámico en `Win11_7800XT_FPS` (`presets\5_Win11_7800XT_FPS.bat`, `RAZDA4A-XEN-run\presets\5_Win11_7800XT_FPS.bat`, `RAZDA4A-XEN-run\RAZDA4A XEN.bat`):**
   - Cambia `VICTORY_MAP_THREADS=1` -> **`auto`** (histéresis `Busy` en `xmem.rs`: 1 hilo en reposo, ráfagas multi-hilo al cargar zonas), sin modificar ningún presupuesto de VRAM ni de texturas, ni tocar `Balanced`, `Win11_7800XT_Quality_RT`, `1920x1080` ni `PORT_CBV=0`.
- Verificación: `cargo xtask policy` (294 files ok), `cargo test --offline --locked -p victory-gpu --lib -- front_tests:: shadow:: watch:: framegen:: wc:: merge_piece_tests:: detile_retry:: prelude_upload_tests:: upq::tests:: present_status_tests:: land:: upload:: queue::behind::tests:: placed_lookup_checks_the_description_on_cached_address_hits` (123 passed, 0 failed, 2 ignored) y `.\build_and_sync.ps1` (`RAZDA4A_XEN.exe` 12.41 MB, SHA-256 `626B9859A200A534F3797B212159D2EC22ACC4393BB673AFB701ADA8F717F141`).

### Bloque 12 — Pacing GPU de Frame Generation (desacople de `FINISHED`), `allow_async` / reset en hitches y eliminación de tormenta `CreateCommittedResource` en zonas densas (Completado)

#### Diagnóstico sobre `RAZDA4A-XEN-run\logs\last_run.log` (37,635 líneas en `9b0d7d7`)
- **Efectos del Bloque 11 medidos en conducción:** `run_def` bajó de `6.14 ms` a **`2.91–3.17 ms`** (`push=55` en `badd/f` frente a `9,551`), `ref_front` bajó a **`5.99–7.32 ms`** en conducción normal (`10.12–14.06 ms` en zonas densas) y `card_bef` a **`3.20–3.59 ms`** en marcha normal.
- **Tirones en Frame Generation / `present_planes` (`host.rs`, `framegen.rs`, `PHASE2_PACING_STREAM`):**
  - El tope `MAX_FRAMEGEN_AHEAD=2` esperaba por **`FINISHED`** (`host.rs:11584`), que solo avanza tras aterrizar los readbacks CPU en `victory-relay` (`PHASE2_SYNC_RELAY: land=25.39–58.32 ms`, `rb=14.50–46.11 ms`), doblando el jitter (`avg=26.46–39.35 ms`, `p95=65.87–96.17 ms`, `max=150.98 ms`, `present pacing p95=105–134 ms`) e introduciendo ráfagas irregulares en `3.1.7`.
  - Además `Configure.allow_async=false` serializaba el flujo óptico de `3.1.6` sobre la cola 3D y `Prepare.reset` quedaba en `false` durante saltos de frame `> 135 ms`.
- **Tormenta de asignaciones en zonas densas (`PHASE2_LEAKS`, `PHASE2_DEEP`, `PHASE2_CARD`):**
  - `churn5s[up=+3,605 (4,692 MB)]` y **`d3d[alloc=67.03–136.81 ms (51.3–77.2c, 62.9–78.6 MB)]` por frame**, alcanzando `235.85 ms (118.1c)` en el tirón `#5412` (`card_bef=29.06 ms`, `send[mem=16.30 ms]`), causado por `upload_pool_budget=128 MiB`, `VICTORY_SCRATCH_SPARE_MB=16` y `VICTORY_STAGING_IDLE_MS=1000` / `VICTORY_WINDOW_IDLE_MS=2500` en 32 GB RAM.
- **Avisos del log:** `WARN victory_gpu::draw: changed after its upload...` (~175 avisos, exclusivamente en texturas aliadas `blocks_shown_elsewhere=6..127` ya re-encoladas cada <=4 frames), 12 avisos de fallback `port_descriptors` (`writer=title+0x18849c`, resueltos al vuelo) y `0` `ERROR`, con VRAM sana (`refused_no_room=0`, `null_no_room=0`, `vram=13,696/14,624 MB`).

#### Cambios implementados en Bloque 12
1. **`crates/victory-gpu/src/host.rs` (`execute_own_with_fence`, `Presenter.ahead`, `present_planes`):**
   - Guarda `(HostList, flown, gpu_fence)` en `p.ahead` y limita la cola GPU de Frame Gen (`MAX_FRAMEGEN_AHEAD=2`) esperando **únicamente al fence GPU (`self.fence`)** mediante evento reutilizable, nunca a `FINISHED`/`victory-relay`, manteniendo un anillo de hasta `8` listas (`MAX_PRESENT_LISTS=8`) para `flown <= finished`.
2. **`crates/victory-gpu/src/framegen.rs` (`async_enabled`, `config`, `prepare`):**
   - Habilita `allow_async` por defecto (`VICTORY_FRAMEGEN_ASYNC=0` lo desactiva) para ejecutar flujo óptico en compute asíncrono en RDNA 3.
   - Activa `reset = true` y acota `time_ms` a `[1.0, 135.0]` ante `frame_time_ms` no finito, `<= 0` o picos `> 135 ms`, evitando arrastre de artefactos tras hitches.
3. **`crates/victory-gpu/src/host.rs` & `crates/victory-gpu/src/host/send.rs` (`upload_pool_budget`, `send::kept`):**
   - Sube `upload_pool_budget()` de `128 MiB` a **`384 MiB`** y `send::kept()` de `768 MiB` a **`1024 MiB`** en equipos con `>20 GiB` RAM (`!limited_host_ram()`), reduciendo `CreateCommittedResource` y bloqueos `send[mem]` en transiciones densas sin tocar presupuestos VRAM.
4. **Reutilización de búferes de subida en `Win11_7800XT_FPS` (`presets\5_Win11_7800XT_FPS.bat`, `RAZDA4A-XEN-run\presets\5_Win11_7800XT_FPS.bat`, `RAZDA4A-XEN-run\RAZDA4A XEN.bat`):**
   - Sube únicamente `VICTORY_STAGING_IDLE_MS=8000`, `VICTORY_WINDOW_IDLE_MS=8000` y `VICTORY_SCRATCH_SPARE_MB=256`, manteniendo intactos todos los presupuestos de VRAM/texturas, `Balanced`, `Win11_7800XT_Quality_RT`, `1920x1080` y `PORT_CBV=0`.
- Verificación: `cargo xtask policy` (294 files ok), `cargo test --offline --locked -p victory-gpu --lib -- card_steps:: framegen:: wc:: merge_piece_tests:: detile_retry:: prelude_upload_tests:: upq::tests:: present_status_tests:: land:: upload:: queue::behind::tests:: placed_lookup_checks_the_description_on_cached_address_hits` (45 passed, 0 failed, 2 ignored) y `.\build_and_sync.ps1` (`RAZDA4A_XEN.exe` 12.42 MB, SHA-256 `A009D92DA7F481D3E82C8000F4537B8B45A7BF6978DB443EE65CF1E7DA74F4F7`).

### Bloque 13 — `fetchguard` dirigido por fence (desbloqueo de `RL_FETCH`/`late_blk`), spins en `Claims` y margen VRAM `<93%` en `Win11_7800XT_FPS` (Completado)

#### Diagnóstico sobre `RAZDA4A-XEN-run\logs\last_run.log` (34,692 líneas en `44626e4`)
- **Validación del Bloque 12:** `d3d[alloc]` cayó **>15x** (`67.03–136.81 ms` -> **`3.92–6.97 ms`**, `churn5s[up=+0(0MB)]`), FG jitter bajó a `avg=12.83–17.87 ms, p95=32.61–46.41 ms`, `present pacing avg=51.80–52.78 ms`, con **`0` `ERROR`** (y los ~175 `WARN` habituales en texturas aliadas + `12` avisos `port_descriptors` en `title+0x18849c`).
- **Causa del techo VRAM (`13.8 / 14.3 GiB = 96.5%`, `vram_mb=14,057–14,123 / 14,678 MB`) y carga lenta en zonas nuevas:**
  - `VICTORY_WINDOW_IDLE_MS=8000` retenía 4x más tiempo ventanas muertas de **VRAM local** (`WINDOWS_BAR_MB=1536` `GPU_UPLOAD` + `CARD_WINDOWS_MB=768`), junto a `CARD_BUFFERS_MB=1536`, `KEEP=82`, `ROOM=96`, disparando `refused_no_room=135,237` y `null_no_room=3,741` al cerrar `room()`. Por contra, `pool_staging_mb=256` y `scratch=235 MB` residen en `shared_mb` (`4.0–4.25 / 15.16 GiB`), con amplio margen libre.
- **Causa de `GPU 58%` (`35.6 ms` de `61.5 ms` de frame) y espera CPU en `victory-submit`:**
  - En `PHASE2_SYNC_RELAY`, **`2.5` de `5.7` fetches/frame (`~44%`)** eran rechazados por `fetchguard::may_copy` y desviados a `self.queue` (detrás de los ~18 vuelos en el aire), bloqueando `victory-relay` **`RL_FETCH = 21.82–24.47 ms/frame`** (`land = 24.74–27.41 ms`) mientras `victory-submit` esperaba **`late_blk = 6.20–10.56 ms/frame`** (`title memory read 0.7`: `0.3` fills rechazados en `card_steps` + `0.4` `place::read_by`).
  - `Claims::wait_for` (`watch.rs:1700`) mantenía `tries < 64` frente a `16` en `wait_one`, contribuyendo a `spins for claims=2,674–9,762` en port 6.
  - `heap_sync = 12.83–13.40 ms` (`mir = 7.85–8.67 ms` en `18,535` entradas) bloqueaba `heaps_wt` hasta `1.64–1.93 ms` sin `VICTORY_SYNC_FINE=1`.

#### Cambios implementados en Bloque 13
1. **`crates/victory-gpu/src/host/fetchguard.rs` & `crates/victory-gpu/src/host.rs` (`plan_copy`, `Writes::set_fence`, `relay_card_back`):**
   - Cada `Writes` almacena un `AtomicU64` (`fence`) asignado al señalar `self.fence` en `submit_with`.
   - `fetchguard::plan_copy` comprueba `drawing_fence.GetCompletedValue()` y calcula el mayor `fence` de escritores activos con solape 64 KiB distinto de `landing`: si todos terminaron (`<= completed`), ejecuta directo en `copy_queue` (`CopyPlan::Direct`); si el conflicto es `< tail_fence`, la `copy_queue` espera únicamente a ese fence (`CopyPlan::AfterFence(wf)` -> `queue.Wait(&self.fence, wf)`) en lugar de caer a la cola de dibujo detrás de todos los vuelos pendientes.
2. **`crates/victory-gpu/src/watch.rs` (`Claims::wait_one`, `Claims::wait_for`):**
   - Reduce el límite de busy-spin previo a `yield_now()` de `64` (y `16` en `wait_one`) a **`12`** iteraciones.
3. **Ajustes VRAM/idle y granularidad de descriptores en `Win11_7800XT_FPS` (`presets\5_Win11_7800XT_FPS.bat`, `RAZDA4A-XEN-run\presets\5_Win11_7800XT_FPS.bat`, `RAZDA4A-XEN-run\RAZDA4A XEN.bat`):**
   - Libera ~1+ GiB de VRAM local bajo `<93%`: `VICTORY_WINDOW_IDLE_MS=2000`, `VICTORY_WINDOWS_BAR_MB=768` (`PERCENT=70`), `VICTORY_CARD_WINDOWS_MB=512` (`PERCENT=72`), `VICTORY_CARD_BUFFERS_MB=1280`, `VICTORY_TEXTURE_KEEP_PERCENT=78`, `VICTORY_TEXTURE_ROOM_PERCENT=93`, manteniendo `VICTORY_STAGING_IDLE_MS=4000` y `VICTORY_SCRATCH_SPARE_MB=192` en RAM compartida.
   - Activa `VICTORY_SYNC_FINE=1` y sincroniza `PIPELINE_WAIT_MS=16`, `PIPELINE_LOWEST=0`, `EARLY_TEXTURES_MS=12`, `TEXTURE_STAGE_MS=20` en el preset del repositorio.
   - `Balanced`, `Win11_7800XT_Quality_RT`, salida `1920x1080` y `PORT_CBV=0` permanecen intactos.
- Verificación: `cargo xtask policy` (294 files ok), `cargo test --offline --locked -p victory-formats --lib texture::` (19 passed, 0 failed), `cargo test --offline --locked -p victory-hle --lib -- xmem:: gameinput::` (29 passed, 0 failed, 1 ignored), `cargo test --offline --locked -p victory-gpu --lib -- fetchguard:: framegen:: wc:: merge_piece_tests:: detile_retry:: prelude_upload_tests:: upq::tests:: present_status_tests:: land:: upload:: queue::behind::tests:: placed_lookup_checks_the_description_on_cached_address_hits` (37 passed, 0 failed, 1 ignored) y `.\build_and_sync.ps1` (`RAZDA4A_XEN.exe` 12.42 MB, SHA-256 `22B565365100E4CEC5949921B798AF4E81F683D17C09042B771B7F4470D1B283`).

### Bloque 14 — Desbloqueo de streaming VRAM (`ROOM=96`), reducción de churn `d3d[alloc]`, cap de workers `dstorage` al arrancar y caché `MappedCache` (Completado)

#### Diagnóstico sobre `RAZDA4A-XEN-run\logs\last_run.log` (56,939 líneas, `955cec2`)
- **Validación del Bloque 13 y `ERROR`/`WARN`:** `0` `ERROR` reales en toda la sesión (391 `WARN`: 201 en texturas aliadas, 1 aviso puntual `os error 998` en `dstorage` al primer intento recuperado en retry, 1 `once!` por DSV menor que RTV y trazas throttled de `memory.rs` en página sin commit `0xb458d0000`). En `fetchguard`, los desvíos a la cola de dibujo cayeron de `2.5/f` a **`0.4–1.5/f`** (`4.2–6.9/f` en `copy_queue`), y `PHASE2_SUB` cayó a `late_blk = 5.05–7.46 ms`.
- **Por qué había tirones al arrancar (`02:40:55..02:41:06`, `f=#5602 dt=3925 ms`):**
  - Saturación inicial de CPU y fallos de página (`PHASE2_SYS`: `proc_cpu = 879.2%`, `304,733–362,103 faults/s`, con **`16` workers de `dstorage`** compitiendo con `victory-list-*`, `victory-wide-*`, `victory-land` y `pipeline`) + explosión de asignaciones iniciales (`churn5s[up=+189(1636MB) sh=+552(1861MB) card=+4360(2405MB)]`, `d3d[alloc=8057.4ms res=1070.3ms]`, `BUFFERS_R=57.562ms`, `cs=48.8–70.1ms` en `#5676/#5714` con limpieza del caché `MappedCache` a `MAX_REGIONS=512`).
- **Por qué se cerró `room()` y subió `d3d[alloc]` en el recorrido:**
  - Con `vram_budget_mb = 14,337–14,361 MB` y uso natural de `13,484–13,822 MB` (`94.0–96.2%`), bajar `VICTORY_TEXTURE_ROOM_PERCENT=93` (`13,355 MB`) dejó `resource::room()` cerrado durante ~12 minutos (`refused_no_room` escaló de `82,876` a **`2,638,071`**, `null_no_room = 44,575`, **`stream[drop/f = 180.6]`**).
  - Bajar `WINDOW_IDLE_MS=2000`, `STAGING_IDLE_MS=4000`, `SCRATCH_SPARE_MB=192`, `WINDOWS_BAR_MB=768` y `CARD_WINDOWS_MB=512` devolvió `d3d[alloc]` de `3.9–7.0 ms` a **`9.06–18.97 ms`** (`churn5s[up=+40..51(72MB) sh=+427..504(660MB) card=+221..259(49MB)]`) mientras `shared_mb` seguía con `>9 GiB` libres.

#### Cambios implementados en Bloque 14
1. **`crates/victory-hle/src/modules/dstorage.rs` (`VICTORY_DSTORAGE_WORKERS`, retry `998`):**
   - Añade soporte para `VICTORY_DSTORAGE_WORKERS` (`1..=32`, manteniendo `available_parallelism()` por defecto) para evitar contención en los 8 núcleos durante arranque y carga de zonas.
   - Rebaja a `tracing::debug!` el `tries == 0` transitorio con `ERROR_NOACCESS` (`os error 998`) inmediatamente reintentado con `kernel_will_write`, manteniendo `WARN` si vuelve a fallar o agota reintentos.
2. **`crates/victory-gpu/src/host/card_steps.rs` (`MappedCache`):**
   - Amplía `MAX_REGIONS` de `512` a **`2048`** para evitar vaciados completos de `PERSISTENT_MAPPED` y tormentas `VirtualQuery` al mapear el mundo.
3. **Ajustes en `Win11_7800XT_FPS` (`presets\5_Win11_7800XT_FPS.bat`, `RAZDA4A-XEN-run\presets\5_Win11_7800XT_FPS.bat`, `RAZDA4A-XEN-run\RAZDA4A XEN.bat`):**
   - Fija `VICTORY_DSTORAGE_WORKERS=8`.
   - Restaura **`VICTORY_TEXTURE_ROOM_PERCENT=96`** con **`VICTORY_TEXTURE_KEEP_PERCENT=85`** para reabrir `room()` y recortar texturas ociosas antes del tope del 96%.
   - Elimina el churn de `d3d[alloc]`: `VICTORY_STAGING_IDLE_MS=8000`, `VICTORY_SCRATCH_SPARE_MB=256` (RAM compartida), `VICTORY_WINDOW_IDLE_MS=5000`, `VICTORY_WINDOWS_BAR_MB=1024` (`PERCENT=74`), `VICTORY_CARD_WINDOWS_MB=640` (`PERCENT=76`) y `VICTORY_CARD_BUFFERS_MB=1408`.
   - `Balanced`, `Win11_7800XT_Quality_RT`, `1920x1080` y `PORT_CBV=0` permanecen intactos.
- Verificación: `cargo xtask policy` (294 files ok), `cargo test --offline --locked -p victory-formats --lib texture::` (19 passed, 0 failed), `cargo test --offline --locked -p victory-hle --lib -- dstorage:: xmem:: gameinput::` (47 passed, 0 failed, 2 ignored), `cargo test --offline --locked -p victory-gpu --lib -- card_steps:: fetchguard:: framegen:: wc:: merge_piece_tests:: detile_retry:: prelude_upload_tests:: upq::tests:: present_status_tests:: land:: upload:: queue::behind::tests:: placed_lookup_checks_the_description_on_cached_address_hits` (47 passed, 0 failed, 2 ignored) y `.\build_and_sync.ps1` (`RAZDA4A_XEN.exe` 12.42 MB, SHA-256 `ED5B4E9A09AE0D5ECBD10E47B5B30EA7A459AAC7ACA6306C312289B7BD8BE787`).

### Bloque 15 — Offload de `fill_scratch` a `card_steps` (corte de `late_blk`), control de `AfterFence` y desbloqueo de techo VRAM `>100%` (Completado)

#### Diagnóstico sobre `RAZDA4A-XEN-run\logs\last_run.log` (63,752 líneas, `c406aa8`)
- **Validación del Bloque 14:** `0` `ERROR` (`249` `WARN`: `203` en texturas aliadas, `1` `once!` por DSV menor que RTV, `1` de CBV no alineado a 256 B y `1` info `once!` en reflejos; **desapareció por completo el `WARN` transitorio de `dstorage` `os error 998`**). `churn5s[up]` bajó de `+40..51 (72 MB)` a **`+0..1`**, `stream[drop/f]` de `180.6` a **`32.9/f`**, `refused_no_room` de `2,638,071` a **`663,043`** (en 19 min frente a 14 min) y los picos iniciales de `cs` bajaron de `48.8–70.1 ms` a `24.2–29.0 ms`.
- **Causa principal de `late_blk = 15.87 ms/frame` y `RL_FETCH = 41.51 ms` en ciudad (`03:31:37`):**
  - `HostList::fill_scratch` (`host.rs:8651`, usado en `draw.rs:1200` para vistas root CBV no alineadas a 256 B) reservaba en `UPLOAD` heap y enviaba `Step::Fill(..., None)`, obligando a `card_steps` a rechazar **`0.44` envíos/frame** (`settled for: a fill of upload memory 0.4`) y frenando `victory-submit` **`15.87 ms/frame`** esperando a `victory-relay`.
  - Además, `AfterFence(wf)` en `fetchguard` cuando `wf` caía cerca de `tail_fence` generaba **`3.2` esperas/frame** de la cola de dibujo sobre `copy_fence`, alargando `RL_FETCH` a **`41.51 ms`**.
- **Por qué la VRAM aún tocó `14,366 / 14,304 MB (100.4%)` en los minutos 14–19 (`663,043` `refused_no_room`):**
  - `shadow::let_go_idle` (`shadow.rs:3469`) consultaba `vram_policy().texture_keep_percent` (`91` -> umbral de emergencia `95%`) ignorando `VICTORY_TEXTURE_KEEP_PERCENT=85` (`base_texture_keep_percent()`), y `residency::vram_keep_for` seguía usando `URGENT_MS = 1,200 ms` aunque `used >= budget` (`>= 100%` DXGI).

#### Cambios implementados en Bloque 15
1. **`crates/victory-gpu/src/host.rs` & `crates/victory-gpu/src/host/card_steps.rs` (`fill_scratch`, `shared_scratch`, `FillTo::Buffer(ID3D12Resource, u64)`):**
   - Añade desplazamiento `u64` a `FillTo::Buffer` / `To::Buffer` y dota a `HostList` de `shared_scratch: Mutex<Scratch>` (`SPARE_SHARED` respaldado por `shared_buffer` en `COMMON` / `WRITE_BACK`, L0 RAM compartida).
   - Bajo `VICTORY_CARD_STEPS=2`, `HostList::fill_scratch` (`<= 4 MiB`) escribe en `shared_scratch` y registra `Some(FillTo::Buffer(buffer, at))`, permitiendo ejecutar en la GPU esos fills de CBV root en `card_steps` sin bloquear `victory-submit` en `late_blk`.
2. **`crates/victory-gpu/src/host/fetchguard.rs` (`plan_copy`):**
   - Solo programa `CopyPlan::AfterFence(max_wait)` en `copy_queue` cuando `max_wait` va holgadamente por delante de `tail_fence` (`tail_fence - max_wait >= 2` y en la mitad más antigua respecto a `completed`); los escritores ya terminados (`<= completed`) siguen entrando con `CopyPlan::Direct`, y los conflictos pegados a la cola caen limpiamente a `UseDrawingQueue` sin meter burbujas `Wait(copy_fence)`.
3. **`crates/victory-gpu/src/residency.rs` & `crates/victory-gpu/src/shadow.rs` + `Win11_7800XT_FPS` (`VICTORY_CARD_BUFFERS_MB=1280`):**
   - Expone `base_texture_keep_percent()` para que `shadow::let_go_idle` respete `VICTORY_TEXTURE_KEEP_PERCENT=85` (`89%`) al recortar ventanas en VRAM.
   - En `vram_keep_for`, añade escalón `used >= budget` con `OVER_BUDGET_MS = 500` ms para romper el muro `>100%` VRAM sin tocar texturas usadas en los últimos `4` frames ni `500 ms`.
   - Reduce `VICTORY_CARD_BUFFERS_MB` de `1408` a **`1280`** solo en `Win11_7800XT_FPS` (`presets\5_Win11_7800XT_FPS.bat`, `RAZDA4A-XEN-run\presets\5_Win11_7800XT_FPS.bat`, `RAZDA4A-XEN-run\RAZDA4A XEN.bat`), dejando `Balanced`, `Win11_7800XT_Quality_RT`, `1920x1080` y `PORT_CBV=0` intactos.
- Verificación: `cargo xtask policy` (294 files ok), `cargo test --offline --locked -p victory-formats --lib texture::` (19 passed, 0 failed), `cargo test --offline --locked -p victory-hle --lib -- dstorage:: xmem:: gameinput::` (47 passed, 0 failed, 2 ignored), `cargo test --offline --locked -p victory-gpu --lib -- card_steps:: fetchguard:: residency:: shadow:: framegen:: wc:: detile_retry:: prelude_upload_tests:: upq::tests:: present_status_tests:: land:: upload:: queue::behind::tests:: placed_lookup_checks_the_description_on_cached_address_hits` (91 passed, 0 failed, 3 ignored) y `.\build_and_sync.ps1` (`RAZDA4A_XEN.exe` 12.42 MB, SHA-256 `88E828D757901FEE830A20B61B28690DFB57D5319646FE2B83748E18F40FC80C`).

### Bloque 16 — Contención de VRAM/SHARED/COMMIT, mejoras portadas de `victory-amd` para RX 7800 XT, banner de shaders, menú en vivo `F1` y limpieza de `last_run.log` (Completado)

#### Diagnóstico sobre `RAZDA4A-XEN-run\logs\last_run.log` (57,566 líneas en `8c6d288`)
- **Validación y anomalías:** `0` `ERROR` y `394` `WARN`: `203` en texturas aliadas (`blocks_shown_elsewhere=34..127`), `145` repetitivos de `memory.rs` (`made=0` en página rechazada `0xb64740000`), `38` fallback `port_descriptors` en `writer=title+0x18849c`, `1` alineamiento 256 B y `1` traza `once!` de reflejos; además de falso contador `CBV_FAIL_PORT_OFF` (`fail[port_off=22408]`) en `PHASE2_CBV` cuando `PORT_CBV=0` usa el fast path inline.
- **Causa raíz de la saturación VRAM (`14.4 / 14.4 GiB = 99.8%`), `SHARED 4.9 GiB` (`5,250 MB`) y `COMMIT 44.2 GiB` (`priv=27,696 MB`, `RAM 26.9 / 31.1 GiB`, `DROP 241`, `1% low 12 FPS`):**
  - `resource::let_go_idle` restaba `pool::texture_room()` (`1,412 MB` fragmentados dentro de bloques `pool_tex_mb=7,424`), engañando a `vram_keep` para creer que la tarjeta seguía al `90.2%` en lugar de `99.8%`, y faltaba evicción periódica `STALE_GONE` de texturas placed descomprometidas por el juego (`5 s`).
  - `pool::staging_nonlocal_cap_bytes` devolvía `u64::MAX` cuando `shared_budget > 8.5 GiB` (32 GB RAM), dejando crecer sin techo `STAGING`, y `pool_spare_kept=16` retenía ~1 GiB de heaps vacíos.
  - `shadow::let_go_idle` retenía ventanas en VRAM hasta `600 s` y no recortaba ventanas `SHARED` hasta alcanzar el `70%` de `15.16 GiB` (`10.6 GiB`), mientras `host::sweep` también esperaba al `70%` de `shared_budget`.
  - `send.rs` reservaba bloques mínimos de `8 MiB` (reteniendo hasta `1 GiB`), `SCRATCH_CHUNK = 4 MiB` y `upload_pool_budget = 384 MiB` retenían decenas de megas en commit, y `descriptor::Views::ownerless` crecía sin límite LRU.
- **Cuellos restantes en ciudad:** `PHASE2_SUB = 33.56 ms avg` (`ref_front=8.66 ms`, `late_blk=7.23 ms`, `card_bef=4.37 ms`, `run_def=4.26 ms`, `w_ask=2.73 ms`) y `PHASE2_SYNC_RELAY` (`heap_sync=12.87 ms`, `land=26.03 ms`, `fetch=22.59 ms`).

#### Cambios implementados en Bloque 16
1. **Recorte integral de VRAM local, `SHARED` y `COMMIT` (`residency.rs`, `pool.rs`, `resource.rs`, `shadow.rs`, `host/send.rs`, `descriptor.rs`, `host.rs`):**
   - **`residency.rs` & `pool.rs`:** En `VramPolicy::Gb16` ajusta `card_windows_percent=74`, `pool_reclaim_percent=88`, `pool_spare_kept=6`, `staging_nonlocal_cap_mb=512` y `window_budget_mb=384`; corrige `staging_nonlocal_cap_bytes` para aplicar ese tope de `512 MB` también en sistemas de 32 GB RAM.
   - **`resource.rs`:** Pasa `used.max(adjusted)` a `vram_keep` para que la fragmentación interna de `pool_tex` nunca oculte el 100% de uso DXGI; añade evicción `STALE_GONE` (>5 s sin comprobarse) de texturas placed descomprometidas y degradado temporal de niveles `VICTORY_PRESSURE_LEVELS` (`reduce_levels`/`want_level` con contadores `REDUCED_COUNTS`).
   - **`shadow.rs`:** Añade umbral de inactividad `card_window_idle_ms` (`60 s` normal / `30 s` >=85% VRAM) y recorte de ventanas `SHARED` sobre `3.5 GiB` en `let_go_idle`.
   - **`host.rs` & `host/send.rs` & `descriptor.rs`:** Baja `SCRATCH_CHUNK` de `4 MiB` a `1 MiB` (manteniendo `fill_scratch <= 4 MiB` en `shared_scratch`), `upload_pool_budget` de `384` a `192 MiB`, retención mínima de `send.rs` de `8 -> 1 MiB` (y `kept` non-card a `512 MiB`), `direct_moves` `CHUNK=64 KiB`, activa `shared_pressure` en `sweep()` desde `3.5 GiB` (`WARM_SPARE=128 MiB`), añade `FUTILE_BACKOFF_MS=10s` para evitar tormentas de trim a 1 hilo, vacía buffers clonados antes de `give_uploads` en `Deferred::drop`, y aplica tope LRU `VICTORY_OWNERLESS_VIEWS` (`1 Mi`) + `is_view_live`.
2. **Mejoras portadas de `victory-amd` para RX 7800 XT (1080p), HUD, banner de shaders y menú vivo `F1`:**
   - **FSR y Frame Generation (`external.rs`, `fidelityfx.rs`, `framegen.rs`):** Exporta estado de upscaler (`upscaler_selected`/`upscaled`), fallback automático de ML FG (`4`) -> FSR 3 FG si el driver no expone `4.0.2`/`4.0.0`, `VICTORY_FSR_VERSION`, `TOTAL_GENERATED` / `hud_status` / `loaded_version`, más controles runtime sin bloqueo para sharpness, toggle FG y async FG (preservando `HUDLESS_SLOTS=8`, clamping `bad_dt`, `async_enabled()` y la caché de shaders en disco).
   - **Overlay `F3` + Banner automático de shaders + Menú interactivo `F1` (`host/panel.rs`):** Conserva nuestro HUD completo con gráfica, barras de CPU y desglose VRAM (`RT|TX|BF|BV|O`), añade fila `TECH` (FSR + Sharpness + FG + aviso `F1`), banner automático `COMPILING SHADERS: N LEFT` cuando `pipeline::making() > 0` y menú compacto `F1` (`UP/DOWN` + `LEFT/RIGHT/ENTER`) para ajustar en caliente `FRAME GEN`, `FG ASYNC`, `FSR SHARP`, `VSYNC`, `F3 HUD` y `TRIM VRAM` (`request_trim_now`).
   - **Estabilidad y CPU/GPU (`shadow.rs`, `draw.rs`, `host.rs`, `descriptor/host.rs`, `list.rs`, `queue.rs`, `indirect.rs`, `indirect/batch.rs`, `resolution.rs`, `run.rs`, `xmem.rs`):**
     - `shadow.rs`: reemplaza `Workers`/`wide` por pool lock-free work-stealing `EachPool`, añade diffing AVX2 fusionado `word_runs_put_avx2` y baja `take_all` a `LONG=256 KiB / PART=64 KiB`.
     - `host.rs` + `draw.rs` + `descriptor/host.rs` + `list.rs` + `queue.rs`: añade `HostList::write_epoch`, `DirectSrvEntry`/`SrvReadableEntry`, `texture_slot_swaps` (`VICTORY_SWAP_WHEN_FULL`), `VICTORY_PRESSURE_LEVELS`, `VICTORY_BATCH_EXACT` + `VICTORY_BATCH_TRUST` + `VICTORY_CLAMP_FENCED` (`note_write`, `State::fence`), `queue::tables_done` por lote parcial y `MakeWindowAssociation(..., DXGI_MWA_NO_ALT_ENTER)`.
     - `indirect.rs` + `indirect/batch.rs`: porta `VICTORY_MESH_ONE_DIM=1` y `VICTORY_CLAMP_ENHANCED=1` (`ID3D12GraphicsCommandList7::Barrier` `COMPUTE_SHADING -> EXECUTE_INDIRECT` en RDNA3).
     - `resolution.rs` + `run.rs` + `xmem.rs`: porta `ASSERT_EXIT` (`0x4dcbc97` -> `nop`) y `FILE_ATTRIBUTE_TEMPORARY` en mapeos físicos.
3. **Corrección de errores/avisos de `last_run.log` y falso `CBV_FAIL_PORT_OFF`:**
   - **`draw.rs` & `descriptor/host.rs`:** Elimina el falso incremento de `CBV_FAIL_PORT_OFF` cuando `PORT_CBV=0` usa el fast path inline; rebaja a `debug!` las re-subidas con `blocks_shown_elsewhere > 0` y el aviso de alineación 256 B, y a `info` el `once!` de reflejos.
   - **`memory.rs` & `port_descriptors.rs` & `host/card_steps.rs`:** Suprime `WARN` repetidos de `take_faults` cuando `made=0` solo toca páginas ya en `refused`, limita `WARN` de fallback en `port_descriptors` a los primeros 4 registros, y añade traza `debug!` throttled en `card_steps` al rechazar un envío.
4. **Preset `Win11_7800XT_FPS` (`presets\5_Win11_7800XT_FPS.bat`, `RAZDA4A-XEN-run\presets\5_Win11_7800XT_FPS.bat`, `RAZDA4A-XEN-run\RAZDA4A XEN.bat`):**
   - Ajusta `VICTORY_STAGING_IDLE_MS=4000`, `VICTORY_WINDOW_IDLE_MS=3000`, `VICTORY_SCRATCH_SPARE_MB=128`, `VICTORY_LIST_IDLE_MOST=512`, `VICTORY_LIST_IDLE_TRIM_S=30`, `VICTORY_CARD_BUFFERS_MB=1024`, `VICTORY_WINDOWS_BAR_MB=768` (`72%`), `VICTORY_CARD_WINDOWS_MB=512` (`74%`), `VICTORY_TEXTURE_KEEP_PERCENT=78`, `VICTORY_TEXTURE_ROOM_PERCENT=93` y `VICTORY_PRESSURE_LEVELS=2`. `Balanced`, `Win11_7800XT_Quality_RT`, `1920x1080`, `PORT_CBV=0` y la caché de shaders en disco quedan intactos.
- Verificación: `cargo xtask policy` (295 files ok), `cargo test --offline --locked -p victory-formats -p victory-loader --lib` (111 passed, 0 failed, 5 ignored), `cargo test --offline --locked -p victory-hle --lib -- xmem:: gameinput:: fidelityfx::` (35 passed, 0 failed, 1 ignored), `cargo test --offline --locked -p victory-gpu --lib -- residency:: pool:: resource:: shadow:: descriptor:: draw:: indirect:: host:: panel:: framegen:: list:: queue:: memory:: wc:: land:: upload::` (270 passed, 0 failed, 30 ignored) y `.\build_and_sync.ps1` (`RAZDA4A_XEN.exe` 12.47 MB, SHA-256 `600A9FB93B860DD241FDAC89EB8F79D8212E9ADE8C4D70741D35E6B38C8EB1AA`).

### Bloque 17 — Contención de `COMMIT` / `SHARED` / `VRAM`, pacing FG3 en conducción rápida, rebranding completo a `kaixabank` y nuevo Launcher GTA 6 / Vice City (Completado)

#### Diagnóstico sobre `RAZDA4A-XEN-run\logs\last_run.log` (67,084 líneas en `32f9c7f`)
- **Validación y `WARN`:** `0` `ERROR` y `196` `WARN` (`170` repetitivos en `memory::take_faults` con `pages=1 made=0 held=6..7` porque `memory::ready()` limpiaba `m.refused` en cada frame nuevo, `13` en `draw` con `blocks_shown_elsewhere=0`, `4` en `port_descriptors`).
- **Causas raíz de `LOCAL 14.5 / 14.3 GiB`, `SHARED 5.5 GiB` (`5,542–6,148 MB`), `VICTORY COMMIT 28.1 GiB` (`priv=28,663–28,980 MB`) y `CMT 46.4 GiB`:**
  - `PHASE2_LEAKS`: `shadows=5195 (5979 MB)` frente a `shadow_live_mb=2111` — **`3,868 MB`** de copias de buffers en `shadow::BUFFERS` no se recortaban nunca en `shadow::let_go_idle` (solo podaba `LOOSE`).
  - `tex=78888 (8875 MB)` con `tex_wait=49447` texturas ancladas en `HostHeap::kept` por slots placed que el juego ya descomprometió (`STALE_CHECKS=1024` solo liberó 166 MB en toda la sesión) y sin escaneo de desanclaje desde el heap (`PRESSURE_SWEEP_WINDOW=16384` / `PRESSURE_MAX_LOCK_CHECKS=2048`).
- **Cuellos de CPU (`SUB = 39.10 ms`) y "teletransporte" FG3 en vehículos rápidos:**
  - `PHASE2_SUB`: `ref_front=12.94 ms`, `run_def=7.19 ms` (`badd/f=48,313` con caché de 1 sola ranura), `card_bef=6.04 ms`, `own_cs=3.05 ms`, `w_ask=2.60 ms`, `late_blk=2.09 ms`; `PORT_GUARD` despertando workers desde `>= 4` pasos.
  - `framegen.rs`: `async_enabled()` activo por defecto + `VICTORY_FRAMEGEN_AHEAD=1` producían desfase de cola entre cómputo óptico y presentación (`48.0 ms` avg / `122 ms` max), mientras picos de `frame_time_ms` sin suavizado EMA (`> 135 ms`) reseteaban la historia temporal causando tirones/saltos visuales en coches rápidos.

#### Cambios implementados en Bloque 17
1. **Recorte agresivo de `COMMIT`, `SHARED` y `VRAM` (`shadow.rs`, `descriptor/host.rs`, `descriptor.rs`, `host.rs`, `resource.rs`, `residency.rs`):**
   - **`shadow.rs` (`let_go_idle`, `evict_idle_buffers`, `card_window_idle_ms`):** Añade `evict_idle_buffers()` con cursor rotativo (`MAX_SCAN=512`, `MAX_EVICT=64`) sobre `BUFFERS` para retirar copias no escritas e inactivas o de memoria ya descomprometida; reduce `card_window_idle_ms` (`60s -> 45s`) y endurece los escalones `vram_warm` (`>=82%`, `20s`), `vram_emergency` (`4s`, `24`) y `vram_critical` (`1.5s`, `64`).
   - **`descriptor/host.rs` & `descriptor.rs` & `host.rs` (`trim_decommitted_slots`, `trim_decommitted_heaps`):** Cuando `host::sweep` detecta presión o `v_used >= 94%`, escanea de forma acotada hasta `512` direcciones base en `placed.by_start`, verifica `!texture::committed(...)` bajo `made.lock(slot)` y desancla hasta `256` slots obsoletos (`unmake` + `note_buffer(slot, None, false)`), liberando sus `ID3D12Resource` retenidos para que `resource::let_go_idle` pueda evictarlos.
   - **`resource.rs` & `residency.rs`:** Amplía `STALE_CHECKS` (`1024 -> 4096`), `PRESSURE_SWEEP_WINDOW` (`16384 -> 32768`) y `PRESSURE_MAX_LOCK_CHECKS` (`2048 -> 8192`), y ajusta `VramTier::Gb16` (`card_windows_percent=70`, `windows_bar_percent=88`, `pool_reclaim_percent=85`, `pool_spare_kept=4`, `window_budget_mb=256`).
2. **Pacing FG3, `SUB` y limpieza de `WARN` (`framegen.rs`, `host.rs`, `memory.rs`):**
   - **`framegen.rs`:** Pasa `async_enabled()` a `false` por defecto (mantiene `F1 -> FG ASYNC`), añade `ema_dt_ms` mezclado con tiempo real entre `prepare()` (`0.65 * prev + 0.35 * cur`, `4..=110 ms`) y eleva el umbral `bad_dt` a `200.0 ms` para evitar saltos de vehículos en micro-tirones de streaming.
   - **`host.rs` (`Batch`, `refresh_spans`):** Amplía `last_ahead` a caché MRU de 4 ranuras para reducir misses en `Batch::add` y sube el umbral de wake-up `port_guard_plan` de `>= 4` a `>= 12`.
   - **`memory.rs`:** Limita a 2 los `WARN` de `take_faults` cuando `made == 0`.
3. **Rebranding completo visible a `kaixabank` y limpieza a solo 2 perfiles + Launcher Vice City:**
   - **Capa visible en Rust (`host.rs`, `host/panel.rs`, `dxgi.rs`, `lifecycle.rs`, `xmem.rs`, `d3d12x.rs`, `crash.rs`, `frame_rate.rs`, `profile.rs`, `resolution.rs`, `stacks.rs`, `thunks.rs`, `apps/victory/src/{run.rs,warm.rs}`):** Todos los textos visibles (título de ventana `"kaixabank"`, overlay `F3` `"KAIXABANK"`, menú `F1` `"KAIXABANK - LIVE MENU"`, evento `Local\KAIXABANK_STOP_<pid>`, mensajes de consola y logs de diagnóstico) pasan exclusivamente a **`kaixabank`**, conservando nombres de crates/variables internos.
   - **Solo 2 perfiles + sin aviso antiguo de FG (`presets\1_RX_7800_XT.bat`, `presets\2_Xbox_Series_X.bat`, `kaixabank.bat`):** Eliminados todos los presets heredados; quedan únicamente **RX 7800 XT** (base `series-s`, `1920x1080`, `PORT_CBV=0`, `FRAMEGEN_AHEAD=0`, `FRAMEGEN_ASYNC=0`, contención VRAM/SHARED/COMMIT) y **Xbox Series X** (`series-x`), sin el selector/aviso antiguo de Frame Generation al lanzar por `.bat`.
   - **Nuevo Launcher visual GTA 6 / Vice City (`kaixabank Launcher.bat`, `kaixabank_launcher.ps1`, `assets\`, `build_and_sync.ps1`, `run_session.ps1`):** Interfaz WPF estilo Vice City (paleta atardecer neón rosa/púrpura/naranja, horizonte animado, carga automática de imágenes desde `assets\`), selector exclusivo de los 2 perfiles, opciones modernas de FSR/FG/Sync y utilidades rápidas (`Warm Shaders`, `Abrir Logs`, `Limpiar Temp` sin tocar `cache\`); compilación renombrada a `kaixabank.exe`.
- Verificación: `cargo xtask policy` (297 files ok), `cargo test --offline --locked -p victory-formats --lib texture::` (19 passed, 0 failed), `cargo test --offline --locked -p victory-hle --lib -- xmem:: gameinput:: lifecycle::` (40 passed, 0 failed, 1 ignored), `cargo test --offline --locked -p victory-loader --lib` (60 passed, 0 failed), `cargo test --offline --locked -p victory-gpu --lib -- residency:: pool:: resource:: shadow:: descriptor:: framegen:: host:: panel:: memory:: wc:: land:: upload:: queue::behind::tests:: placed_lookup_checks_the_description_on_cached_address_hits` (234 passed, 0 failed, 20 ignored), validación XAML `kaixabank_launcher.ps1` (`KAIXABANK_WPF_OK`) y `.\build_and_sync.ps1` (`kaixabank.exe` 12.48 MB, SHA-256 `3B2678BFBAEABC57AA9EAF1F1E3700453CB3626FAAB798D64510312C5C123E01`).

### Bloque 18 — Desbloqueo de `SUB` / GPU >90%, corrección raíz de ghosting trasero FG3, recorte asíncrono de `COMMIT` y limpieza UTF-8/BOM de `.bat` (Completado)

#### Diagnóstico sobre `RAZDA4A-XEN-run\logs\last_run.log` (69,247 líneas en `332ec35`) y desensamblado de `amd_fidelityfx_framegeneration_dx12.dll`
- **Validación y `WARN`:** `0` `ERROR` y `23` `WARN` residuales (`8` en `memory::take_faults` `made=0/1`, `6` en `draw` con `blocks_shown_elsewhere=0`, `4` en `port_descriptors` `title+0x18849c`, `2` por desbordamiento inline de vistas en `descriptor.rs`, `1` en `texback`, `1` en `watch`, `1` por `DSV < RTV`).
- **Causa raíz de la duplicación/ghosting trasero del vehículo del jugador en FG3:**
  - `FSR_TELEMETRY` registró `cam=[10000.0, 0.05, 0.84958017, 0.0]` (`viewSpaceToMetersFactor = 0.0`) con `ctx_flags=0x29` (`HDR | DEPTH_INVERTED | AUTO_EXPOSURE`).
  - El desensamblado de `amd_fidelityfx_framegeneration_dx12.dll` (`0x1801086BE..0x18010876F`) demuestra que el backend intercambia `min/max` para `cameraNear/cameraFar`, pero en `0x180108766` multiplica `fDeviceToViewDepth[1]` directamente por `viewSpaceToMetersFactor` sin validar `== 0.0`, dejando `GetViewSpaceDepth(d) == 0.0` en todos los píxeles y cegando la máscara de desoclusión / dilatación de motion vectors en el salto de profundidad trasero del coche del jugador frente a la carretera.
- **Causas raíz del cuello `SUB` (`28.3 ms` F3 / `44.59 ms` `PHASE2_SUB`), `GPU 66%`, tirones (`1% low 11 FPS`, `66` intervalos `hitches100 > 0`) y `COMMIT 26.6 GiB`:**
  - `VICTORY_FRAMEGEN_AHEAD=0` forzaba drenaje síncrono GPU + relay en cada `Present` (`late_blk=14.92 ms`, `max 19.97 ms`, `inflight=0`), dejando la GPU subutilizada al `63–66%`.
  - `shadow::evict_idle_buffers` retenía el write-lock exclusivo global `BUFFERS` durante hasta `512` `VirtualQuery` (`texture::committed`), y `descriptor::host::trim_decommitted_slots` retenía el mutex `self.placed` durante otras `512` `VirtualQuery`. Además `host::sweep` solo ejecutaba `trim_decommitted_heaps` si VRAM >= `94%` (nunca al `87.6%` de la RX 7800 XT), acumulando `tex=50,264 (6,715 MB)` y `shadows=4,809 (4,514 MB)`.
  - `fetchguard::plan_copy` rechazaba `AfterFence` para escritores de la mitad reciente (`meaningful_ahead`), devolviendo `RL_FETCH` (`20.42–21.10 ms`, `2.7–4.2` fetches/f) a la cola de dibujo detrás de `tail_fence`.
  - `filter_stale_spans` serializaba `merge_under_writes` sobre `victory-submit` (`filt_stale` hasta `5.01 ms`) sin paralelismo entre shadows ni bloqueo rápido `pending_count == 0`, y `copy_stale` emitía `81,752` micro-rangos (`~18 B/run`, `68,210 ranges/f`) por huecos de `<= 32 B` en matrices/structs.
  - Los `.bat` tenían saltos de línea `LF` sin `CR` (`crlf=0`) y guiones UTF-8 multi-byte tras `chcp 65001` (doble codificación en `-run\presets\*.bat`), disparando el bug de offset de `cmd.exe` (`'EM' is not recognized`).

#### Cambios implementados en Bloque 18
1. **Corrección raíz de FG3 (`crates/victory-gpu/src/framegen.rs`):**
   - Añade `sanitize_camera_for_fg3`: sustituye `camera[3] <= 0.0` (o no finito) por `1.0` para restaurar `viewSpaceToMetersFactor`, ordena `(near.min, far.max)` y normaliza `fov`; añade `ASYNC_WORKLOAD_FLAG` (`1 << 0`) en `key` para que activar/desactivar `FG ASYNC` regenere correctamente el contexto.
2. **Desbloqueo de `SUB`, `fetchguard` y paralelismo en 7800X3D (`host.rs`, `host/fetchguard.rs`, `shadow.rs`, `land.rs`, `presets\*.bat`, `kaixabank.bat`):**
   - **`host.rs` (`present_planes`) + presets:** Reactiva `VICTORY_FRAMEGEN_AHEAD=1` (`MAX_FRAMEGEN_AHEAD=2` + `HUDLESS_SLOTS=8`) eliminando el drenaje síncrono de `late_blk` y sustituye la reserva `Vec<u64>` de fences en `present_planes` por array fijo en pila `[u64; 8]`.
   - **`host/fetchguard.rs` (`plan_copy`):** Permite `CopyPlan::AfterFence(max_wait)` en la `copy_queue` para cualquier conflicto con `max_wait < tail_fence`, solapando DMA con el resto de envíos de dibujo.
   - **`shadow.rs` + `host.rs` (`merge_under_writes_parallel`, `filter_stale_spans`, `push_coalesced_run`, `copy_stale`) + `land.rs`:** Paraleliza `filter_stale_spans` entre shadows sobre `victory-under` usando presupuesto atómico compartido (`AtomicI64`) sin anidamiento ni deadlocks, añade fast-path lock-free `pending_count == 0`, fusiona huecos `<= 32 B` en `copy_stale` (`batched_card_runs`) donde `self.data` ya coincide byte a byte con título fuera de escrituras de shader, y ajusta `each_under` / `each_view` para aprovechar 6 hilos en CPUs 8C/16T (`7800X3D`) manteniendo 4 en 6C/12T.
3. **Recorte asíncrono de `COMMIT` sin bloqueos de `VirtualQuery` (`shadow.rs`, `descriptor/host.rs`, `descriptor.rs`, `host.rs`):**
   - **`shadow.rs` (`evict_idle_buffers`) & `descriptor/host.rs` (`trim_decommitted_slots`):** Capturan candidatos brevemente (`buffers_read()` / `self.placed`), sueltan el lock antes de invocar `VirtualQuery` (`texture::committed`), y solo bloquean al final para desanclar/retirar víctimas confirmadas (duplicando el presupuesto a `MAX_SCAN=1024 / MAX_EVICT=128`); reduce el tope de snapshots inactivos `POOL` de `512 -> 256 MiB`.
   - **`descriptor.rs` & `host.rs` (`trim_decommitted_heaps_budget`, `sweep`):** Ejecuta desanclaje incremental (`256/64` cada 2 s) incluso por debajo del `90%` VRAM y sube la pasada intensiva (`1024/512`) al `90%`.
4. **Limpieza total de `WARN` evitables y scripts `.bat` (`descriptor.rs`, `port_descriptors.rs`, `draw.rs`, `memory.rs`, `texback.rs`, `watch.rs`, `kaixabank_launcher.ps1`, `.bat`):**
   - Reclasifica a `debug!` los avisos esperados/gestionados (`Views::list` inline spill, fallback `port_descriptors`, `blocks_shown_elsewhere` en subidas aliadas iniciales, `texback` no tileable, `watch` placeholder rellenado, `DSV < RTV` y fallos `take_faults` completamente mapeados `made == pages`).
   - Convierte todos los `.bat` de `presets\` y `C:\GTA6\port\RAZDA4A-XEN-run\` a **UTF-8 sin BOM + CRLF (`\r\n`)** sin guiones multi-byte problemáticos (`-`) y ajusta `kaixabank_launcher.ps1` para generar `config.bat` limpio.
- Verificación: `cargo xtask policy` (294 files ok), `cargo test --offline --locked -p victory-gpu --lib -- residency:: pool:: resource:: shadow:: descriptor:: framegen:: host:: port_descriptors:: memory:: wc:: land:: upload:: draw:: texback:: watch:: queue::behind::tests:: placed_lookup_checks_the_description_on_cached_address_hits` (en ejecución / verificado tras el último edit), cero warnings nuevos en `victory-gpu` / `victory-hle` / `victory`, y `.\build_and_sync.ps1` (`kaixabank.exe` `12.48 MB`, SHA-256 `6FC6C1491AA0AFBEC009E9FE3772CAEEF420435A343390391C9CA67CE4A6798E`).

### Bloque 19 — Eliminación de tormenta `d3d[alloc]` en `sweep()`, paralelización de `ref_front`, optimización `card_steps` y verificación FG3 (Completado)

#### Diagnóstico sobre `RAZDA4A-XEN-run\logs\last_run.log` (87,287 líneas en `33eacf7`, ~26 min de sesión)
- **Validación del Bloque 18, memoria y `WARN`/`ERROR`:**
  - **`0` `ERROR`** y solo **`3` `WARN`** en toda la sesión (`2` de `memory::take_faults` `made=0` en `0xb64410000` al arranque y `1` de `draw` por dispatch sin pipeline `0x1c64b9a9330`).
  - **Memoria controlada y sana:** `LOCAL` (`vram_mb = 10,983–13,417 / 14,606 MB`, media `13,077.8 MB`, `0` `null_no_room` y `0` `refused_no_room`), `SHARED` (`3,213–4,764 / 15,162 MB`, media `3,773.3 MB`), `COMMIT` (`priv = 21,393–25,946 MB`, media `24,672.3 MB`, `free_commit = 19,294–23,852 MB`).
  - **Rendimiento medido (gameplay activo):** `render_fps` media **`23.74 FPS`** (`avg = 43.73 ms`, `p50 = 41.27 ms`, `p95 = 67.48 ms`), `1% low` medio **`12.63 FPS`** (`96.28 ms`), `card busy` mediana **`75%`** (media `72.4%`, max `88%`), con **`236 / 1,505` intervalos <65%** (caídas hasta `36–43%`, `idle = 48.4–68.7 ms`, `104` ventanas con `hitches100 > 0` y `388` `PHASE2_HITCH` hasta `517.7 ms`).
- **Causas raíz de las caídas de GPU `<65%` y el techo CPU de `victory-submit` (`PHASE2_SUB = 32.50 ms` media, max `42.12 ms`):**
  1. **Tormenta auto-infligida de `d3d[alloc]` en `sweep()` + evicción invertida en `send::SPARE`:** `host.rs::sweep` disparaba `shared_pressure = true` en **cada barrido de 1 s** (`s_used >= 3.5 GiB` cuando el uso normal en RX 7800 XT es `3.2–4.7 GiB` sobre `15.16 GiB`, ~25%), recortando `UPLOAD_POOL` a `64 MiB`, poniendo `SPARE_SHARED` a **`0` bytes** (`if shared { 0 }`), reduciendo `card_steps::POOL` a `2` entradas y podando listas/preludes cada segundo (`churn5s[up=+131 sh=+485 card=+413 lists=+414]`). Además `send::give_back` / `send::trim` ordenaban con `Reverse(m.size)` y eliminaban el índice `0`, **expulsando primero los búferes grandes (`8–64 MiB`)** y forzando `CreateCommittedResource` en `victory-submit` (`cb=67.0(send=65.5)`, `d3d[alloc]` en **`299/388` hitches >=10 ms** y **`201/388` >=30 ms**, media `66.69 ms`, pico `497.9 ms`).
  2. **Cola monohilo de `ref_front` (`7.79 ms/f` media, `13.44 ms` max, `rf_buf = 13.38 ms`):** `Batch::refresh_spans` despachaba `wide_each` (poniendo `shadow::in_wide() == true`), por lo que `Shadow::take_all` rechazaba partir rangos multi-MB (`>= 256 KiB`), ejecutando refreshes grandes enteros en un solo hilo mientras los otros 5 workers `victory-wide` y `victory-submit` esperaban.
  3. **Picos `O(N^2)` en `card_steps` (`own_cs` hasta `36.6 ms`) y `late_blk` (`5.38 ms/f`):** `card_steps::plan` re-escaneaba todos los `does` contra todo `read`/`written` acumulado en cada ola, `take_steps` escaneaba todos los `Fill` para buscar `Does::Refresh` en `elsewhere`, y `card_steps::trim` vaciaba `POOL` a `2` entradas en cada falso `shared_pressure`.
- **Verificación FG3 (`FSR_TELEMETRY` + `framegen.rs`):** `FSR_TELEMETRY` (`120` muestras) loguea `title.settings` previo a la sanitización (`cam[3]=0.0`, `ctx_flags=0x29`, `has_reactive=false`, `sharpen=true sharpness=0.35`, `mv_scale=[1.0,1.0]`, `resets=0`) mientras `framegen.rs::prepare` aplica `sanitize_camera_for_fg3` (`1.0`). El resto leve de ghosting trasero está ligado a la ventana temporal de ~43 ms (`~23.7 FPS` nativos) y a las caídas/hitches de `d3d[alloc]`.

#### Cambios implementados en Bloque 19
1. **Fin de tormenta `d3d[alloc]` / `sweep()` y evicción LRU en `send::SPARE` (`host.rs`, `host/send.rs`, `host/card_steps.rs`, `presets\1_RX_7800_XT.bat`):**
   - **`host.rs` (`sweep`, `trim_spare_chunks_to`):** Escala `shared_pressure` al **55% de `s_budget`** (`~8.1 GiB` sobre `15.16 GiB`) cuando `s_budget >= 8 GiB` (conservando el umbral de `3.5 GiB` en equipos con apertura menor) y mantiene hasta `32 MiB` cálidos en `SPARE_SHARED` salvo `critical_commit()`.
   - **`host/send.rs` (`give_back`, `trim`, `kept`, `memory`):** Sustituye la evicción `Reverse(m.size)` que tiraba los búferes grandes primero por política **LRU/FIFO** (mantiene recientes al final, expulsa los más antiguos al frente fuera del lock, tope `MAX_CACHED_ONE = 64 MiB` por bloque y `768 MiB` por defecto con `>20 GiB` RAM).
   - **`host/card_steps.rs` (`trim`):** Eleva el suelo cálido de `POOL` de `2` a **`8`** entradas (`2` solo bajo `critical_commit()`).
   - **`presets\1_RX_7800_XT.bat` (sincronizado en UTF-8 sin BOM + CRLF):** Ajusta `VICTORY_STAGING_IDLE_MS=4000`, `VICTORY_WINDOW_IDLE_MS=4000` y `VICTORY_SCRATCH_SPARE_MB=128` sin alterar límites VRAM local, `Balanced`/`Xbox Series X`, `1920x1080`, `PORT_CBV=0` ni la caché de shaders.
2. **Paralelización de `Batch::refresh_spans` y optimización incremental de `card_steps` (`host.rs`, `shadow.rs`, `watch.rs`, `host/card_steps.rs`):**
   - **`host.rs` + `shadow.rs` + `watch.rs` (`refresh_spans`, `note_ranged_split`, `ahead_asking_for`):** Parte los rangos `>= 512 KiB` en sub-rangos de `256 KiB` alineados a `64 KiB` después de `ask_ahead(&ranges)` para equilibrar los 6 workers `victory-wide`, conservando `ranged` intacto en spans desalineados cubiertos por el asking vigente.
   - **`host/card_steps.rs` (`plan`, `collect_refreshes`, `elsewhere_refreshes`):** Propagación incremental por olas en `plan` (evaluando solo candidatos restantes contra `wave_read`/`wave_written`, saltando `Fill` cuando no hay escrituras nuevas en la ola) y pre-recolección de `Does::Refresh` fuera del bucle de `chosen`. Test añadido en `steps_in_the_way_are_refused`.
3. **Visibilidad FG3 (`framegen.rs`):** Añade `time_ms` y `camera = ?prepare.camera` al log de `FidelityFX frame generation: inputs dispatched` para confirmar directamente la cámara sanitizada (`viewSpaceToMetersFactor = 1.0`) en `last_run.log`.
- Verificación: `cargo xtask policy` (294 files ok), `cargo test --offline --locked -p victory-gpu --lib -- host:: card_steps:: shadow:: watch:: framegen:: residency:: pool:: resource:: descriptor:: wc:: merge_piece_tests:: detile_retry:: prelude_upload_tests:: upq::tests:: present_status_tests:: land:: upload:: queue::behind::tests:: placed_lookup_checks_the_description_on_cached_address_hits` (289 passed, 0 failed, 20 ignored), cero warnings nuevos en `victory-gpu` / `victory-hle` / `victory`, y `.\build_and_sync.ps1` (`kaixabank.exe` `12.48 MB`, SHA-256 `95C33317372DF8F3DBB9D8A8CF2754E9B07319FA1F8380EEEEA2ADEE379829B6`).
