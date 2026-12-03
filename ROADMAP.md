# ROADMAP.md — Rediseño Arquitectónico `kaixabank` (`win11-7800xt-opt`)

**Hardware objetivo:** AMD Ryzen 7 7800X3D (8C/16T `znver4`, 32 GB DDR5) · Radeon RX 7800 XT (16 GB VRAM) · Windows 11 · `1920x1080` · Perfil `RX 7800 XT` (base `series-s`, `PORT_CBV=0`, caché de shaders en disco activa).

---

## Diagnóstico base medido (`logs/last_run.log` — 50,746 líneas, 139 ventanas activas, 11 ventanas de autopista `draws >= 9000`)

| Métrica | Activo (`draws >= 2500`) | Autopista (`draws >= 9000`) | Meta objetivo |
|---|---|---|---|
| **FPS nativos (`SUBMIT_TRACE` / Pacing)** | `22.85 FPS` (`46.28 ms`, `6,063 draws`) | `17.13 FPS` (`59.50 ms`, `9,595 draws`, max `10,661`) | **>30 FPS estables** (`<33 ms`) |
| **1% Low / Spikes `>100 ms`** | `12.80 FPS` (`117.0 ms`), `148` spikes100 | `9.42 FPS` (`112.7 ms`, min `7.10 FPS`), `49` spikes100 | **>24 FPS 1% low**, `0` hitches `d3d[alloc]` |
| **Uso GPU (`card clock busy`)** | `69.1%` (`idle = 14.95 ms`, `10.57 ms` tras submit) | `59.4%` (`idle = 24.76 ms`, `15.12 ms` tras submit) | **>90% sostenido** |
| **`draw_bind` (`victory-list-*` sumado)** | `209.11 ms` (`tables = 157.19 ms`, `listed = 48.17 ms`) | `284.86 ms` (`tables = 211.02 ms`, `listed = 64.84 ms`) | **`<80 ms`** |
| **`hb_state` / `hbp_work` / `heap_sync`** | `17.89 / 14.31 / 11.39 ms` | `26.63 / 15.08 / 13.00 ms` | **`<5 / <6 / <5 ms`** |
| **`PHASE2_SUB` (`victory-submit`)** | `35.50 ms` (`ref_front = 14.08 ms`) | `40.81 ms` (`ref_front = 17.57 ms`, `rf_buf = 51.18 ms`) | **`<14 ms`** |
| **`d3d[alloc]` (`CreateCommittedResource`)** | `7.44 ms/f` (hitches hasta `54.8+ ms`) | `10.74 ms/f` (`139–236` hitches `>=10 ms`) | **`~0 ms`** (subasignación en arena) |
| **`relay_wait` / `land` (`fetch`)** | `13.11 ms` / `18.71 ms` (`15.58 ms`) | `15.56 ms` / `20.42 ms` (`17.19 ms`) | **Solapado / `<4 ms` espera** |
| **Streaming texturas (`texlate`)** | `written->shown = 85 ms` (`after wait = 30,985 ms`) | `tex_due = 1,372`, `tex_wait = 37,784`, `420,835` unmapped | **Texturas nítidas al instante** |

### Muros reales detectados en código (`crates/*` + auditoría externa de solo lectura)
1. **Muro A — Techo de CPU y hambre de GPU:**
   - **Descriptores en `victory-thin` (`draw.rs`, `descriptor/host.rs`):** `fresh_tables` usa `(table_va, n, hash)` como clave, fallando el `58.7%` de tablas (`17,491 misses/f` en autopista) cuando el juego rota direcciones virtuales en su ring de descriptores; además las entradas `UAV`/no-SRV saltan cachés en `table_entry`, `fresh_hit` re-verifica todo ante cambios de `write_epoch`, y el path de CBVs inline (`PORT_CBV=0`) intercala `CopyDescriptorsSimple(1)` rompiendo `CopyBatch` (`11,693` llamadas COM/f).
   - **Streaming O(N) y sondeos ciegos (`draw.rs`, `descriptor/host.rs`):** `TextureQueue::all_due_and_census` escanea linealmente `37,784` entradas en un `BTreeMap` cada pasada; `heap_textures` realiza `5,942` iteraciones bloqueando/soltando `self.textures` por ranura para subir solo `139` texturas (`2.3%`), acumulando `420,835` pases sobre memoria sin mapear; `heap_buffer_pass` corre en solo 4 hilos `victory-views` haciendo `CopyDescriptorsSimple(1)`.
   - **Tormenta WDDM `CreateCommittedResource` (`host.rs`, `pool.rs`, `texture.rs`, `upq.rs`, `send.rs`):** Cada fallo de pool o resize en `SPARE`/`UPLOAD_POOL`/`RelayFetch`/`upq`/fallbacks de textura llama directamente al driver (`MakeResident` + `CreateCommittedResource`) en los hilos críticos (`10.74 ms/f` de media en autopista y picos de `54.8+ ms`).
   - **Serialización en `victory-submit` y `victory-relay` (`host.rs`, `shadow.rs`, `fetchguard.rs`):** `victory-relay` bloquea síncronamente en `WaitForSingleObject` (`17.19 ms`) cada fetch antes de aterrizar CPU shadows o lanzar el siguiente; `Shadow::copy_stale` re-copia páginas frontera en `4,400+` vistas desalineadas (`104.56 MB/f`); `card_steps` y `late_blocked` duplican clones/escaneos en `submit_with`.
2. **Muro B — Fidelidad gráfica, barreras DX12, shaders y FG3/FSR4:**
   - **Estado gráfico corrompido por `pass_plane` post-`bind` (`draw.rs:2158-2230`, `host.rs:8386-8411`):** `prepare_for` llama a `twin_use(self.depth, false, true)` *después* de `self.bind()`, permitiendo que `pass_plane` (`record_plane_pass`) sobreescriba PSO, Root Signature, Descriptor Heaps y Render Targets ya preparados para el draw del juego (`PLANES[2] = 5,886`).
   - **Enhanced Barriers y clears sin seguimiento (`list.rs:865-906, 1525-1617, 2323-2342`):** `barrier_groups` ignora por completo las barreras/layouts en `D3D12_BARRIER_GROUP` emitiendo solo un `UAV_BARRIER` genérico; `clear_rtv`/`clear_dsv` no notifican `texture::host_written`.
   - **Bugs de traducción en `victory-shader/src/emit/lower.rs`:** `cube_direction` (`12425`) ignora el índice de slice (`face >> 3`) en `CubeArray`; `fence_only` (`2125-2140`) desactiva `SYNC_THREAD_GROUP` en *todos* los `s_barrier` del shader si cualquier bucle tiene `LaneExit::Jump`; `LOOP_LIMIT` en PS (`128` iteraciones -> `discard`) descarta píxeles válidos en shaders complejos; `d16` image loads asumen siempre float corrompiendo vistas enteras.
   - **Swizzles, FSR 4.1.2 y FG3 (`descriptor/host.rs:4733`, `fidelityfx.rs:795`, `framegen.rs:688,891`):** `fidelityfx.rs` pasa `viewSpaceToMetersFactor = 0.0` sin sanitizar a FSR 4.1.2 (rompiendo escala de profundidad en el upscaler); `capture_hudless` etiqueta `R8G8B8A8_UNORM_SRGB (29)` como `RGBA8_UNORM (10)` lineal y descarta `R10G10B10A2`/`BGRA8`; `buffer_srv` sobreescribe swizzles no por defecto.

---

## Plan de Hitos Estructurales (ordenado por impacto)

### Hito 1 — Rediseño del Pipeline de Descriptores en `victory-thin` (`draw_bind`: `285 ms` -> `<100 ms`)
- **Estado:** `[x] Completado` (`SHA-256 A0F2E7164ABC57AB94DC58CF124C996ECCCEB0D77169866CADA8026EE25340D2`)
- **Archivos:** `crates/victory-gpu/src/draw.rs`, `crates/victory-gpu/src/descriptor/host.rs`
- **Rediseño arquitectónico:**
  1. **Caché de tablas por contenido `(n, hash)` independiente de dirección virtual (`State::fresh_tables` + índice LRU):** Desacoplar la identidad de la tabla dinámica de la VA transitoria (`table`) del ring buffer del juego mediante un cache contenido-direccionado con reciclaje seguro por `write_epoch` / `LIST_VIEWS` epoch, eliminando la mayor parte de los `17,491 misses/f` en autopista.
  2. **Caché unificada en `table_entry` y `fresh_hit`:** Extender la caché de `direct_srv` / `srv_readable` en `State` a entradas `UAV` y vistas cacheadas por `(words, kind, epoch, tested_depth)`, y evitar re-escaneos completos en `fresh_hit` cuando `write_epoch` solo cambió por operaciones que no afectan al conjunto leído o usando bitmask de validez por tabla.
  3. **Coalescencia real de `CopyBatch` y eliminación de `CopyDescriptorsSimple(1)` por CBVs (`PORT_CBV=0`):** Ampliar `CopyBatch` (`CAP = 256`), diferir su `flush` a través de todas las tablas de un mismo draw, y enrutar los CBVs inline (`PORT_CBV=0`) creando el CBV dentro del heap temporal TLS (`ListViews` / anillo scratch de descriptores no-visible) para empujarlos al mismo `CopyBatch` contiguo en lugar de emitir 2 `CopyDescriptorsSimple(1)` directos que parten las corridas contiguas de `CopyDescriptors`.

### Hito 2 — Fidelidad Gráfica, Barreras DX12, `victory-shader` y Pipeline FSR4 / FG3
- **Estado:** `[x] Completado` (`SHA-256 E41227508C03459A9B6A50CD72A8EF2DDA7C5B133D24E93669CFD8B0FBDC3B06`)
- **Archivos:** `crates/victory-gpu/src/draw.rs`, `crates/victory-gpu/src/list.rs`, `crates/victory-gpu/src/descriptor/host.rs`, `crates/victory-gpu/src/framegen.rs`, `crates/victory-hle/src/modules/fidelityfx.rs`, `crates/victory-shader/src/lib.rs`, `crates/victory-shader/src/emit/lower.rs`
- **Rediseño arquitectónico:**
  1. **Orden estricto de `twin_use` / `pass_plane` antes de `State::bind` (`draw.rs`):** Evaluar `twin_use(self.depth, false, write)` *antes* de `self.bind()` (respetando `self.depth_state == DEPTH_READ` vs `DEPTH_WRITE`), o restaurar inmediatamente los heaps/root-sig/PSO/RTs si `bind()` dispara un `pass_plane`, eliminando el clobbering de estado en draws tras `pass_plane`.
  2. **Enhanced Barriers y tracking completo de writes (`list.rs`):** Decodificar `D3D12_BARRIER_GROUP` (`Texture` / `Buffer` / `Global`) en `barrier_groups` según GDKX `d3d12_xs.h` para ejecutar transiciones reales de estado/layout además del fence de memoria, y registrar `texture::host_written` en `clear_rtv` / `clear_dsv`.
  3. **Correcciones de semántica DXIL en `victory-shader` (con bump de `TRANSLATOR_VERSION`):**
     - Soportar `CubeArray` en `cube_direction` extrayendo `face & 7` y `slice = face >> 3` (`cs[3]`).
     - Restringir `fence_only` en `s_barrier` por alcanzabilidad local del bloque respecto a bucles recortados (`cut_short` por bloque/región), sin desactivar `SYNC_THREAD_GROUP` en barreras uniformes previas o independientes.
     - Elevar `LOOP_LIMIT` en PS (`128 -> 512`) sin `discard` destructivo en abortos no divergentes (retornando la salida calculada o evitando matar píxeles válidos), distinguir vistas enteras en `d16` image loads y respetar coordenadas `Cube`/`Array` cuando proceda.
  4. **Sanitización FSR 4.1.2 + FG3 limpio + swizzles:** Sanitizar `settings[5..=8]` (`viewSpaceToMetersFactor`, `near`, `far`, `fov`) y `frame_time_ms` antes de `host.dispatch` en `fidelityfx.rs`; corregir etiquetado sRGB vs lineal (`DXGI_FORMAT_R8G8B8A8_UNORM_SRGB`) y soportar `R10G10B10A2_UNORM` / `B8G8R8A8_*` en `framegen.rs::capture_hudless` (con histéresis de `bad_dt` en `reset`); preservar `Shader4ComponentMapping` válido de D3D12 en `buffer_srv` salvo máscaras inválidas.

### Hito 3 — Arquitectura Event-Driven de Texturas (`heap_textures`), `heap_buffer_pass` y `heap_sync`
- **Estado:** `[x] Completado` (`SHA-256 DA70DCAE63B0478AAA81A822BFC4F312FC3F68013F7334F8C2911BED653852E5`)
- **Archivos:** `crates/victory-gpu/src/descriptor/host.rs`, `crates/victory-gpu/src/draw.rs`, `crates/victory-gpu/src/land.rs`
- **Rediseño arquitectónico:**
  1. **Cola `TextureQueue` por cubos de frame / bucketed queue `O(due)` (`descriptor/host.rs`):** Sustituir el escaneo completo de `37,784` entradas en `BTreeMap` por cubos indexados por `due_frame` + contadores incrementales de censo `O(1)`.
  2. **Batching de actualizaciones y eliminación de `420k` sondeos ciegos (`draw.rs`, `descriptor/host.rs`):** Dormir las ranuras colocadas sin memoria mapeada tras su comprobación inicial hasta recibir notificación real en `REMAPPED` / `PAGE_WRITTEN` (con sondeo de respaldo muy espaciado), y consolidar `texture_slot_checked`/`later`/`held`/`done` en un único bloqueo por lote de pasada en lugar de ~6,000 bloqueos por frame.
  3. **Escalado y batching en `heap_buffer_pass` / `heap_sync`:** Ampliar el pool `victory-views` en CPUs `>=16` hilos (`4 -> 6` workers en modo no-record) y agrupar copias de descriptores en `HostHeap::mirror` / `put_batch` para reducir `hbp_work` (`mir = 28.91 ms`).

### Hito 4 — Subasignador D3D12 Unificado por Arenas/Heaps Persistentes (`d3d[alloc] -> ~0 ms`)
- **Estado:** `[x] Completado` (`SHA-256 E94EAA327B8DF1737271CE629FF71600331D1670315BF9A6D43A068A72823782`)
- **Archivos:** `crates/victory-gpu/src/pool.rs`, `crates/victory-gpu/src/host.rs`, `crates/victory-gpu/src/texture.rs`, `crates/victory-gpu/src/host/upq.rs`, `crates/victory-gpu/src/host/send.rs`
- **Rediseño arquitectónico:**
  1. **Arena/Ring suballocator D3D12 para buffers de CPU/GPU (`UPLOAD`, `DEFAULT`, `SHARED`):** Reemplazar las llamadas dinámicas a `CreateCommittedResource` + `MakeResident` en `take_chunk`, `take_upload`, `send::memory`, `upq::Slot::bounce`, `RelayFetch::buffer`, `indirect_scratch` y el fallback de `texture::upload` / `prefill_levels` por subasignación (`CreatePlacedResource` sobre `ID3D12Heap` persistentes o sub-rangos dentro de buffers maestros de 64–256 MiB con reciclaje por fence), eliminando los hitches WDDM de `10.74 ms/f` medios y picos `>=50 ms`.

### Hito 5 — Pipeline Asíncrono Multi-Slot en `victory-relay`, `Shadow::copy_stale` Sub-Página y Desbloqueo de `victory-submit`
- **Estado:** `[x] Completado` (`a7b24e4` + Hotfix Bloque 29 `SHA-256 3670C00EE1AFD0874590118AF98CA4DFECC4E9DF8CFBE5BB3ABA5B9935A3B731`)
- **Archivos:** `crates/victory-gpu/src/host.rs`, `crates/victory-gpu/src/shadow.rs`, `crates/victory-gpu/src/host/fetchguard.rs`, `crates/victory-gpu/src/host/card_steps.rs`
- **Rediseño arquitectónico:**
  1. **Anillo multi-buffer de `RelayFetch` + solapamiento DMA/CPU (`host.rs`):** Usar 3 slots independientes (`list` + `fence` + `buffer`) en `victory-relay` para lanzar el fetch DMA `K+1` y aterrizar `land_back` (CPU shadows) concurrentemente mientras el fetch `K` viaja en GPU, recortando `relay_wait` (`15.56 ms`) y el `15.12 ms` de GPU idle tras `victory-submit`.
  2. **Refinamiento fino en `fetchguard` (`host/fetchguard.rs`):** Mantener la comprobación sobre las piezas reales devueltas por `differs` y evitar que escrituras puntuales en un heap de 174 MB bloqueen la cola de copia para piezas disjuntas.
  3. **Seguimiento sub-página en `Shadow::copy_stale` (`shadow.rs`) y consolidación de `submit_with` (`host.rs`):** Rastrear bloques de 4 KiB / intervalos exactos en vistas desalineadas a 64 KiB (`4,400+` copias frontera/frame) y compartir el snapshot de `line.written` / rangos entre `card_steps` y `late_blocked` en `submit_with` junto a `copy_mapped` paralelo en `run_deferred`.

> **Post-Hito 5 — Hotfixes críticos completados (Bloques 29 y 30):**
> - **Bloque 29 (`0358e7f`):** Corregida la fuga total de descriptores dinámicos introducida en Hito 1 (`7fa355e`) al pasar `&HostHeap` en vez de `&Heap` a `State::alloc_dynamic` (`draw.rs`), que causaba pantalla blanca al entrar al mundo (`n=128`, `12 draws/frame`), y limpiados los 2 warnings `dead_code` de `victory-shader` (`lower` / `lower_counted` en `lower.rs`).
> - **Bloque 30 (`725315c`):** Corregida la regresión GPU 10x tras Hitos 1–5 (`gpu[work]=363–1158 ms`): en `draw.rs` (`State::tables`), `list.defer_constants` aún recibía `&HostHeap` en vez de `&Heap` rompiendo el 100% de `FillTo::Slot`; y en `pool.rs` (`pool::buffer`), las piezas recicladas de `Upload`/`Shared`/`MappedCard` ahora se inicializan a cero y quedan protegidas por fence GPU (`BUFFER_REST = 1000 ms`, `FINISHED` watermark), mientras `BufferClass::CardUav` vuelve a `CreateCommittedResource` OS-zeroed.

## Próximos pasos (Post-Bloque 30)
- [x] Re-medición en gameplay activo tras `725315c` (`last_run.log` — 46,215 líneas, 118 ventanas activas `draws >= 2500`, `0 ERROR`, `1 WARN`).
- [ ] Evaluación del cuello residual de `victory-thin` (`draw_bind`) y `ref_front` en `victory-submit`.

## Próximo objetivo — Bloque 31
- **Medición real post-Bloque 30 (`118` ventanas activas, media `7,875` draws/f):** `22.63 FPS` nativos (`1% low` `13.61 FPS`, últimos tramos `24.6–25.1 FPS`, `0` spikes `>100 ms`), `gpu[work] = 45.18 ms`, `PHASE2_SUB = 36.21 ms` (`ref_front = 15.74 ms`), `draw_bind = 206.36 ms` (`tables = 146.76 ms`), `heap_sync = 8.92 ms`, **`d3d[alloc] = 0.89 ms`** (objetivo cumplido) y `texlate` (`memory there`) `86 ms`.
- **Cuello #1 a atacar:** **`draw_bind` (`206.36 ms/f`, con `tables = 146.76 ms`, `fresh_miss = 9,691/f`, `listed = 43.26 ms`, `read = 25.40 ms`, `cpDesc = 13,018`)** junto a **`ref_front` (`15.74 ms/f` de `36.21 ms` en `PHASE2_SUB`, `rf[buf = 32.82 ms]`, `69%` páginas sin cambios)**. Atacar los misses de `fresh_tables` (`n > 64` / invalidaciones de `LIST_VIEWS`) y el coste de `read`/`listed` + `ref_front` es el camino directo a superar los `30 FPS` nativos sostenidos.
