//! Small host copies packed into shared heaps (`LARP_PACK_COPIES`).
//! On AMD drivers or GPUs under 10 GiB VRAM, committed 64 KiB buffers
//! allocate full 256 KiB driver slabs; packing up to 192 KiB copies into
//! shared 256 KiB heaps avoids wasting VRAM.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::{ID3D12Heap, ID3D12Resource};

use crate::hostmem::Pool;

pub(crate) const SLAB: u64 = 256 << 10;
pub(crate) const MOST: u64 = SLAB - STEP;
const STEP: u64 = 64 << 10;

#[derive(Debug, Default)]
struct Cutter {
    used: u64,
}

impl Cutter {
    fn cut(&mut self, size: u64) -> Option<u64> {
        if size > MOST {
            return None;
        }
        let size = size.max(1).next_multiple_of(STEP);
        let at = self.used;
        if at + size > SLAB {
            return None;
        }
        self.used = at + size;
        Some(at)
    }
}

fn packed(size: u64) -> bool {
    size <= MOST
}
const _: () = assert!(MOST.is_multiple_of(STEP));

struct Filling {
    heap: ID3D12Heap,
    cutter: Cutter,
}

static FILLING: Mutex<Option<Filling>> = Mutex::new(None);
static FILLING_MAPPED: Mutex<Option<Filling>> = Mutex::new(None);

static PLACED: AtomicU64 = AtomicU64::new(0);
static HEAPS: AtomicU64 = AtomicU64::new(0);
static REFUSED: AtomicU64 = AtomicU64::new(0);

fn place(size: u64) -> Option<(ID3D12Heap, u64)> {
    place_in(&FILLING, size, || {
        let heap = crate::host::host()?.buffer_heap(Pool::Copies, SLAB)?;
        crate::host::name(&heap, || "small host copies, a heap of them".to_owned());
        said_first_heap();
        Some(heap)
    })
}

fn place_in(
    filling: &Mutex<Option<Filling>>,
    size: u64,
    new_heap: impl FnOnce() -> Option<ID3D12Heap>,
) -> Option<(ID3D12Heap, u64)> {
    let mut filling = filling.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(f) = filling.as_mut()
        && let Some(offset) = f.cutter.cut(size)
    {
        return Some((f.heap.clone(), offset));
    }
    let heap = new_heap()?;
    let mut cutter = Cutter::default();
    let offset = cutter.cut(size)?;
    *filling = Some(Filling { heap: heap.clone(), cutter });
    Some((heap, offset))
}

fn said_first_heap() {
    if HEAPS.fetch_add(1, Relaxed) == 0 {
        tracing::info!(
            slab = SLAB,
            most = MOST,
            "host copies: copies up to {} KiB packed into shared {} KiB heaps (LARP_PACK_COPIES)",
            MOST >> 10,
            SLAB >> 10
        );
    }
}

pub(crate) fn mapped_buffer(
    size: u64,
    make: impl FnOnce(&ID3D12Heap, u64) -> Option<ID3D12Resource>,
) -> Option<ID3D12Resource> {
    if !packed(size) {
        return None;
    }
    let placed = place_in(&FILLING_MAPPED, size, || {
        let heap = crate::host::host()?.mapped_buffer_heap(Pool::Copies, SLAB)?;
        crate::host::name(&heap, || "small host copies in CPU-mapped card heap".to_owned());
        Some(heap)
    })
    .and_then(|(heap, offset)| make(&heap, offset).filter(|buffer| hold(buffer, &heap)));
    match placed {
        Some(_) => PLACED.fetch_add(1, Relaxed),
        None => REFUSED.fetch_add(1, Relaxed),
    };
    placed
}

pub(crate) fn buffer(size: u64, make: impl FnOnce(&ID3D12Heap, u64) -> Option<ID3D12Resource>) -> Option<ID3D12Resource> {
    if !packed(size) || !crate::cardmem::pack_copies() {
        return None;
    }
    let placed = place(size).and_then(|(heap, offset)| make(&heap, offset).filter(|buffer| hold(buffer, &heap)));
    match placed {
        Some(_) => PLACED.fetch_add(1, Relaxed),
        None => REFUSED.fetch_add(1, Relaxed),
    };
    placed
}

#[cfg_attr(not(feature = "diagnostics"), allow(dead_code))]
pub(crate) fn counts() -> [u64; 3] {
    [PLACED.load(Relaxed), HEAPS.load(Relaxed), REFUSED.load(Relaxed)]
}

fn hold(buffer: &ID3D12Resource, heap: &ID3D12Heap) -> bool {
    const KEY: windows::core::GUID = windows::core::GUID::from_u128(0x3c7b1e52_9a40_4f0d_8b6e_2d5a91c0f7a3);
    // SAFETY: live D3D12 resource holding a reference to its placement heap.
    match unsafe { buffer.SetPrivateDataInterface(&KEY, heap) } {
        Ok(()) => true,
        Err(e) => {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| {
                tracing::warn!(error = %e, "host copies: placed copy could not hold shared heap (said once)")
            });
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Cutter, MOST, SLAB, packed};

    const K64: u64 = 64 << 10;

    #[test]
    fn four_copies_of_64_kib_fill_a_heap() {
        let mut c = Cutter::default();
        assert_eq!(c.cut(K64), Some(0));
        assert_eq!(c.cut(K64), Some(K64));
        assert_eq!(c.cut(K64), Some(2 * K64));
        assert_eq!(c.cut(K64), Some(3 * K64));
        assert_eq!(c.cut(K64), None);
    }

    #[test]
    fn packing_bounds_are_aligned() {
        let mut c = Cutter::default();
        assert_eq!(c.cut(1), Some(0));
        assert_eq!(c.cut(MOST), Some(K64));
        assert!(!packed(SLAB));
        assert!(!packed(u64::MAX));
    }
}
