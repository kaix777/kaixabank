//! Per-thread scratch vector reuse for `rt::record_jobs` (`LARP_RT_RECORD_SCRATCH`,
//! on by default; `0` disables).
//!
//! Lifetimes: every vector is cleared (in reverse declaration order, matching local
//! drop order) before being returned to TLS so no `ID3D12Resource`, `Arc<Holds>`,
//! `Arc<Range>`, or `Arc<Span>` lives past the call. The TLS slot is only borrowed
//! during `take()` and `give()`, so re-entrant calls on the same thread cleanly
//! allocate fresh lists without panicking.

use std::cell::RefCell;
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;

use super::{Holds, Range, Span};

const TRANSIENT_SPARES_MAX: usize = 32;
const TRANSIENT_SPARES_MAX_BYTES: u64 = 64 << 20;
const TRANSIENT_POOLABLE_MAX_BYTES: u64 = 32 << 20;

fn rt_transient_pool_for(val: Option<&str>) -> bool {
    !val.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// Whether `LARP_RT_TRANSIENT_POOL` is enabled (on by default; `0`/`off`/`false`/`no` disables).
pub(super) fn transient_pool_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = rt_transient_pool_for(std::env::var("LARP_RT_TRANSIENT_POOL").ok().as_deref());
        tracing::info!(
            on,
            "host ray tracing transient UAV buffer pool (LARP_RT_TRANSIENT_POOL)"
        );
        on
    })
}

struct SpareUav {
    resource: ID3D12Resource,
    gpu: u64,
    cap: u64,
}
// SAFETY: D3D12 resources are free-threaded; spare buffers are only returned after flight landing.
unsafe impl Send for SpareUav {}

static TRANSIENT_SRV_SPARES: Mutex<(Vec<SpareUav>, u64)> = Mutex::new((Vec::new(), 0));
static TRANSIENT_UAV_SPARES: Mutex<(Vec<SpareUav>, u64)> = Mutex::new((Vec::new(), 0));

/// A transient GPU buffer for RT decoded inputs, instance tables (`srv_decay = true`:
/// starts in `COMMON`, promoted to `UAV`, transitioned to `NON_PIXEL_SHADER_RESOURCE`,
/// and decays back to `COMMON` after `ExecuteCommandLists`), or build scratch
/// (`srv_decay = false`: stays in `UNORDERED_ACCESS`).
///
/// Must be held on the recording `HostList` (`l.hold(Box::new(pooled))`) so `Drop`
/// only returns it to the spare pool after the GPU fence completes.
pub(super) struct PooledUav {
    resource: Option<ID3D12Resource>,
    gpu: u64,
    cap: u64,
    srv_decay: bool,
    poolable: bool,
}

// SAFETY: D3D12 resources are free-threaded.
unsafe impl Send for PooledUav {}

impl PooledUav {
    pub(super) fn resource(&self) -> &ID3D12Resource {
        self.resource.as_ref().expect("PooledUav live until drop")
    }

    #[allow(dead_code)]
    pub(super) fn gpu(&self) -> u64 {
        self.gpu
    }
}

impl Drop for PooledUav {
    fn drop(&mut self) {
        let Some(resource) = self.resource.take() else { return };
        if !self.poolable {
            drop(resource);
            return;
        }
        let pool = if self.srv_decay { &TRANSIENT_SRV_SPARES } else { &TRANSIENT_UAV_SPARES };
        let excess = {
            let mut g = pool.lock().unwrap_or_else(|e| e.into_inner());
            if g.0.len() < TRANSIENT_SPARES_MAX && g.1.saturating_add(self.cap) <= TRANSIENT_SPARES_MAX_BYTES {
                g.1 += self.cap;
                g.0.push(SpareUav { resource, gpu: self.gpu, cap: self.cap });
                None
            } else {
                Some(resource)
            }
        };
        drop(excess);
    }
}

fn select_spare_index(caps: impl Iterator<Item = u64>, need: u64) -> Option<usize> {
    let max_cap = need.saturating_mul(4).max(256 << 10);
    caps.enumerate()
        .filter(|&(_, cap)| cap >= need && cap <= max_cap)
        .min_by_key(|&(_, cap)| cap)
        .map(|(i, _)| i)
}

/// Acquires a transient GPU buffer for RT inputs (`srv_decay = true`) or scratch (`srv_decay = false`).
pub(super) fn take_transient_uav<F>(size: u64, srv_decay: bool, make: F) -> Option<PooledUav>
where
    F: FnOnce(u64, D3D12_RESOURCE_STATES) -> Option<ID3D12Resource>,
{
    let need = size.max(256).next_multiple_of(256);
    if !transient_pool_on() {
        let res = make(need, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)?;
        // SAFETY: live buffer.
        let gpu = unsafe { res.GetGPUVirtualAddress() };
        return Some(PooledUav { resource: Some(res), gpu, cap: need, srv_decay, poolable: false });
    }
    let pool = if srv_decay { &TRANSIENT_SRV_SPARES } else { &TRANSIENT_UAV_SPARES };
    let reused = {
        let mut g = pool.lock().unwrap_or_else(|e| e.into_inner());
        let idx = select_spare_index(g.0.iter().map(|s| s.cap), need);
        idx.map(|i| {
            let s = g.0.swap_remove(i);
            g.1 = g.1.saturating_sub(s.cap);
            s
        })
    };
    if let Some(s) = reused {
        return Some(PooledUav { resource: Some(s.resource), gpu: s.gpu, cap: s.cap, srv_decay, poolable: true });
    }
    let poolable = need <= TRANSIENT_POOLABLE_MAX_BYTES;
    let cap = if poolable { need.next_power_of_two().max(64 << 10) } else { need };
    let initial = if srv_decay { D3D12_RESOURCE_STATE_COMMON } else { D3D12_RESOURCE_STATE_UNORDERED_ACCESS };
    let res = make(cap, initial)?;
    // SAFETY: live buffer.
    let gpu = unsafe { res.GetGPUVirtualAddress() };
    Some(PooledUav { resource: Some(res), gpu, cap, srv_decay, poolable })
}

#[allow(dead_code)]
pub(super) fn clear_transient_uavs() {
    for pool in [&TRANSIENT_SRV_SPARES, &TRANSIENT_UAV_SPARES] {
        let mut g = pool.lock().unwrap_or_else(|e| e.into_inner());
        g.0.clear();
        g.1 = 0;
    }
}

/// Whether `LARP_RT_RECORD_SCRATCH` is enabled (on by default; `0`/`off`/`false`/`no` disables).
pub(super) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        !std::env::var("LARP_RT_RECORD_SCRATCH")
            .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
    })
}

/// An instance table of `record_jobs` (job index, instance buffer, holds, ranges).
pub(super) type Table = (usize, ID3D12Resource, Arc<Holds>, Arc<Vec<Arc<Range>>>);
/// A build of `record_jobs` (description, job index, compacted size qword slot).
pub(super) type Desc = (D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC, usize, Option<u32>);
/// Per-build scratch location, scratch byte size, and result byte size (`BuildBatch`).
pub(super) type BuildMem = (Result<u64, u64>, u64, u64);
/// A top level built (dest, buffer, address, span, holds, build_gen).
pub(super) type Top = (u64, ID3D12Resource, u64, Option<Arc<Span>>, Option<Arc<Holds>>, u64);

/// `record_jobs`' reusable lists.
#[derive(Default)]
pub(super) struct Lists {
    pub(super) written: Vec<ID3D12Resource>,
    pub(super) tables: Vec<Table>,
    pub(super) build_resources: Vec<ID3D12Resource>,
    pub(super) descs: Vec<Desc>,
    pub(super) scratch_at: Vec<BuildMem>,
    pub(super) writes: Vec<(usize, Arc<Range>)>,
    pub(super) tops: Vec<Top>,
    pub(super) rt_ranges: Vec<(u64, u64)>,
}

thread_local! {
    static KEPT: RefCell<Lists> = RefCell::new(Lists::default());
}

/// Takes this thread's cached lists from its last call (or fresh ones if off / re-entrant).
pub(super) fn take() -> Lists {
    if !on() {
        return Lists::default();
    }
    KEPT.try_with(|k| k.try_borrow_mut().map(|mut g| std::mem::take(&mut *g)).unwrap_or_default())
        .unwrap_or_default()
}

impl Lists {
    /// Clears all lists in reverse declaration order so no GPU resources or `Arc`s
    /// outlive the call, then returns their heap allocations to TLS.
    #[allow(clippy::too_many_arguments)]
    #[inline(never)]
    pub(super) fn give(
        mut self,
        written: Vec<ID3D12Resource>,
        tables: Vec<Table>,
        build_resources: Vec<ID3D12Resource>,
        descs: Vec<Desc>,
        scratch_at: Vec<BuildMem>,
        writes: Vec<(usize, Arc<Range>)>,
        tops: Vec<Top>,
        rt_ranges: Vec<(u64, u64)>,
    ) {
        (self.written, self.tables, self.build_resources, self.descs) =
            (written, tables, build_resources, descs);
        (self.scratch_at, self.writes, self.tops, self.rt_ranges) =
            (scratch_at, writes, tops, rt_ranges);
        self.rt_ranges.clear();
        self.tops.clear();
        self.writes.clear();
        self.scratch_at.clear();
        self.descs.clear();
        self.build_resources.clear();
        self.tables.clear();
        self.written.clear();
        if on() {
            let _ = KEPT.try_with(|k| {
                if let Ok(mut g) = k.try_borrow_mut() {
                    *g = self;
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scratch_take_and_give_reuses_capacity_without_retaining_items() {
        let mut lists = take();
        lists.rt_ranges.push((0x1000, 0x2000));
        lists.scratch_at.push((Ok(0x3000), 256, 512));
        let cap_ranges = lists.rt_ranges.capacity();
        let cap_scratch = lists.scratch_at.capacity();
        Lists::default().give(
            lists.written,
            lists.tables,
            lists.build_resources,
            lists.descs,
            lists.scratch_at,
            lists.writes,
            lists.tops,
            lists.rt_ranges,
        );
        let reused = take();
        assert!(reused.rt_ranges.is_empty());
        assert!(reused.scratch_at.is_empty());
        assert!(reused.rt_ranges.capacity() >= cap_ranges);
        assert!(reused.scratch_at.capacity() >= cap_scratch);
    }

    #[test]
    fn rt_transient_pool_defaults_on_and_honors_disable() {
        assert!(rt_transient_pool_for(None));
        assert!(rt_transient_pool_for(Some("1")));
        assert!(rt_transient_pool_for(Some("on")));
        assert!(!rt_transient_pool_for(Some("0")));
        assert!(!rt_transient_pool_for(Some("off")));
        assert!(!rt_transient_pool_for(Some("false")));
        assert!(!rt_transient_pool_for(Some("no")));
    }

    #[test]
    fn select_spare_index_picks_tightest_fit_within_cap_ratio() {
        let caps = [64 << 10, 1 << 20, 256 << 10, 512 << 10];
        // For 128 KiB, max_cap is max(512 KiB, 256 KiB) = 512 KiB -> 256 KiB beats 512 KiB.
        assert_eq!(select_spare_index(caps.into_iter(), 128 << 10), Some(2));
        // For 16 KiB, max_cap is 256 KiB -> 64 KiB is tightest.
        assert_eq!(select_spare_index(caps.into_iter(), 16 << 10), Some(0));
        // Too small for 1 MiB (max_cap 4 MiB) -> 1 MiB exact match.
        assert_eq!(select_spare_index(caps.into_iter(), 1 << 20), Some(1));
        // For 2 MiB -> no spare large enough.
        assert_eq!(select_spare_index(caps.into_iter(), 2 << 20), None);
        // For 32 KiB when only a 1 MiB spare exists -> exceeds max_cap (256 KiB).
        assert_eq!(select_spare_index([1 << 20].into_iter(), 32 << 10), None);
    }
}
