//! Per-list constant buffer pool on the card (`CardConstPool`).
//!
//! Replaces the single fixed 1 MiB slab per `HostList` with a 256 KiB first
//! slab (`CARD_CONST_FIRST`) growing to 1 MiB (`CARD_CONST_FULL`) when needed,
//! and returns slabs to a bounded 32 MiB global spare pool (`CARD_CONST_SPARE`)
//! on `HostList::reset` and `HostList::drop`.

use std::sync::{LazyLock, Mutex};

use windows::Win32::Graphics::Direct3D12::*;

use super::{Host, HostList, Pool, host, name, retire, transition};

const CARD_CONST_FIRST: u64 = 256 << 10;
const CARD_CONST_FULL: u64 = 1 << 20;
const CARD_CONST_SPARE_MOST: u64 = 32 << 20;

/// Global spare pool for `card_constants` device-local `Pool::Bind` slabs.
pub(super) struct CardConstPool<T> {
    first: Vec<T>,
    full: Vec<T>,
    bytes: u64,
}

impl<T> CardConstPool<T> {
    fn new() -> Self {
        Self {
            first: Vec::with_capacity((CARD_CONST_SPARE_MOST / CARD_CONST_FIRST) as usize),
            full: Vec::with_capacity((CARD_CONST_SPARE_MOST / CARD_CONST_FULL) as usize),
            bytes: 0,
        }
    }

    fn take(&mut self, size: u64) -> Option<T> {
        let slab = match size {
            CARD_CONST_FIRST => self.first.pop()?,
            CARD_CONST_FULL => self.full.pop()?,
            _ => return None,
        };
        self.bytes -= size;
        Some(slab)
    }

    /// Admits returned slabs up to [`CARD_CONST_SPARE_MOST`]. Excess slabs
    /// remain in `slabs` so the caller retires/drops them outside the lock.
    fn give(&mut self, slabs: &mut Vec<(T, u64)>) {
        let kept: Vec<_> = slabs
            .extract_if(.., |&mut (_, size)| {
                if !matches!(size, CARD_CONST_FIRST | CARD_CONST_FULL)
                    || size > CARD_CONST_SPARE_MOST - self.bytes
                {
                    return false;
                }
                self.bytes += size;
                true
            })
            .collect();
        for (slab, size) in kept {
            if size == CARD_CONST_FIRST {
                self.first.push(slab);
            } else {
                self.full.push(slab);
            }
        }
    }
}

static CARD_CONST_SPARE: LazyLock<Mutex<CardConstPool<ID3D12Resource>>> =
    LazyLock::new(|| Mutex::new(CardConstPool::new()));

fn take_card_const_slab(host: &Host, size: u64) -> Option<ID3D12Resource> {
    let spare = CARD_CONST_SPARE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take(size);
    if let Some(slab) = spare {
        return Some(slab);
    }
    let buffer = host.uav_buffer(Pool::Bind, size)?;
    name(&buffer, || "list constants on the card".into());
    Some(buffer)
}

/// Returns active slabs to [`CARD_CONST_SPARE`] on list reset/drop, retiring any
/// excess behind in-flight GPU work so no slab is dropped while referenced.
pub(super) fn return_card_constants(constants: &Mutex<CardConstants>) {
    let mut slabs = {
        let mut active = constants.lock().unwrap_or_else(|e| e.into_inner());
        active.used = 0;
        active.readable = false;
        std::mem::take(&mut active.slabs)
    };
    if !slabs.is_empty() {
        CARD_CONST_SPARE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .give(&mut slabs);
        for (excess, _) in slabs {
            retire(excess);
        }
    }
}

/// Per-list active `card_constants` slabs.
#[derive(Default)]
pub(super) struct CardConstants {
    slabs: Vec<(ID3D12Resource, u64)>,
    used: u64,
    readable: bool,
}

impl CardConstants {
    fn alloc(&mut self, host: &Host, room: u64) -> Option<(&ID3D12Resource, u64, bool)> {
        if let Some((_, cap)) = self.slabs.last()
            && self.used + room <= *cap
        {
            let at = self.used;
            self.used += room;
            let was_readable = self.readable;
            return Some((&self.slabs.last()?.0, at, was_readable));
        }
        let size = if self.slabs.is_empty() && room <= CARD_CONST_FIRST {
            CARD_CONST_FIRST
        } else if room <= CARD_CONST_FULL {
            CARD_CONST_FULL
        } else {
            return None;
        };
        let slab = take_card_const_slab(host, size)?;
        self.slabs.push((slab, size));
        self.used = room;
        self.readable = false;
        Some((&self.slabs.last()?.0, 0, false))
    }
}

pub(super) fn card_constants_at(
    list: &HostList,
    shadow: &crate::shadow::Shadow,
    address: u64,
    len: u64,
) -> Option<(ID3D12Resource, u64)> {
    let host = host()?;
    let offset = shadow.offset_in(address)?;
    if len == 0 || shadow.left(address) < len {
        return None;
    }
    let room = len.next_multiple_of(256);
    let mut c = list.card_constants.lock().unwrap_or_else(|e| e.into_inner());
    let (buffer, at, was_readable) = c.alloc(host, room)?;
    let buffer = buffer.clone();
    // Read as a constant buffer (a root view) and through a raw view (a
    // table's constants): every read state a shader's buffer takes.
    let constants = D3D12_RESOURCE_STATE_VERTEX_AND_CONSTANT_BUFFER
        | D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE
        | D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE;
    // SAFETY: an open list; both buffers are live and the ranges inside
    // them (checked above).
    unsafe {
        if was_readable {
            list.list.ResourceBarrier(&[transition(&buffer, constants, D3D12_RESOURCE_STATE_COPY_DEST)]);
        }
        // What shaders of this list wrote to the copy before, first.
        list.list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
            ..Default::default()
        }]);
        list.list.CopyBufferRegion(&buffer, at, &shadow.buffer, offset, len);
        list.list.ResourceBarrier(&[transition(&buffer, D3D12_RESOURCE_STATE_COPY_DEST, constants)]);
    }
    c.readable = true;
    drop(c);
    list.card_reads.lock().unwrap_or_else(|e| e.into_inner()).push((
        std::ptr::from_ref(shadow) as usize,
        address as usize,
        (address + len) as usize,
    ));
    Some((buffer, at))
}

#[cfg(test)]
mod tests {
    use super::{CARD_CONST_FIRST, CARD_CONST_FULL, CARD_CONST_SPARE_MOST, CardConstPool};

    #[test]
    fn card_const_pool_reuses_slabs_and_bounds_retained_vram() {
        let mut pool: CardConstPool<u32> = CardConstPool::new();
        assert_eq!(pool.take(CARD_CONST_FIRST), None);

        let mut returned = vec![(1, CARD_CONST_FIRST), (2, CARD_CONST_FULL)];
        pool.give(&mut returned);
        assert!(returned.is_empty());
        assert_eq!(pool.bytes, CARD_CONST_FIRST + CARD_CONST_FULL);
        assert_eq!(pool.take(CARD_CONST_FIRST), Some(1));
        assert_eq!(pool.take(CARD_CONST_FULL), Some(2));
        assert_eq!(pool.bytes, 0);

        let n = (CARD_CONST_SPARE_MOST / CARD_CONST_FULL) as usize;
        let mut many: Vec<(u32, u64)> = (0..n + 2).map(|i| (i as u32, CARD_CONST_FULL)).collect();
        pool.give(&mut many);
        assert_eq!(pool.bytes, CARD_CONST_SPARE_MOST);
        assert_eq!(many.len(), 2);
    }
}
