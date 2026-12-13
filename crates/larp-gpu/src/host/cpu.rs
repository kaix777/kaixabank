//! CPU core topology detection and thread EcoQoS opt-out.

use std::sync::OnceLock;

/// Opts the calling thread out of Windows 11 EcoQoS execution-speed throttling.
pub(crate) fn disable_thread_power_throttling() {
    // SAFETY: plain call on our own thread; `state` outlives the call.
    unsafe {
        use windows::Win32::System::Threading::{
            GetCurrentThread, SetThreadInformation, THREAD_POWER_THROTTLING_CURRENT_VERSION,
            THREAD_POWER_THROTTLING_EXECUTION_SPEED, THREAD_POWER_THROTTLING_STATE,
            ThreadPowerThrottling,
        };
        let state = THREAD_POWER_THROTTLING_STATE {
            Version: THREAD_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: THREAD_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: 0,
        };
        let _ = SetThreadInformation(
            GetCurrentThread(),
            ThreadPowerThrottling,
            (&raw const state).cast(),
            size_of_val(&state) as u32,
        );
    }
}

/// `(physical_cores, logical_threads)` reported by Windows `GetLogicalProcessorInformationEx`,
/// cached once per run. Used so background workers scale cleanly without oversubscribing `subrender`.
pub(crate) fn cpu_topology() -> (usize, usize) {
    static TOPOLOGY: OnceLock<(usize, usize)> = OnceLock::new();
    *TOPOLOGY.get_or_init(|| {
        let logical = std::thread::available_parallelism().map_or(8, |n| n.get());
        let physical = query_physical_cores().unwrap_or_else(|| (logical / 2).max(1));
        (physical.max(1).min(logical), logical)
    })
}

fn query_physical_cores() -> Option<usize> {
    use windows_sys::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
    use windows_sys::Win32::System::SystemInformation::{
        GetLogicalProcessorInformationEx, RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
    };
    let mut len = 0u32;
    // SAFETY: length query with null buffer.
    let ok = unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, std::ptr::null_mut(), &mut len) };
    if ok != 0 || len == 0 {
        return None;
    }
    // SAFETY: GetLastError only read after failure.
    if unsafe { windows_sys::Win32::Foundation::GetLastError() } != ERROR_INSUFFICIENT_BUFFER {
        return None;
    }
    let mut buf = vec![0u8; len as usize];
    // SAFETY: buffer size equals `len` bytes returned by Windows.
    let ok = unsafe {
        GetLogicalProcessorInformationEx(
            RelationProcessorCore,
            buf.as_mut_ptr().cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>(),
            &mut len,
        )
    };
    if ok == 0 {
        return None;
    }
    let mut cores = 0usize;
    let mut offset = 0usize;
    let usable = (len as usize).min(buf.len());
    while offset + size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>() <= usable {
        // SAFETY: `offset` is within `usable` and aligned/copied via `read_unaligned`.
        let entry = unsafe {
            buf[offset..]
                .as_ptr()
                .cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>()
                .read_unaligned()
        };
        if entry.Size == 0 || offset + entry.Size as usize > usable {
            break;
        }
        if entry.Relationship == RelationProcessorCore {
            cores += 1;
        }
        offset += entry.Size as usize;
    }
    (cores > 0).then_some(cores)
}

/// Active title subrender recording thread count (`5` stock, or `6..=8` via `LARP_SUBRENDER_WORKERS`).
pub(crate) fn subrender_workers_hint() -> usize {
    static HINT: OnceLock<usize> = OnceLock::new();
    *HINT.get_or_init(|| {
        std::env::var("LARP_SUBRENDER_WORKERS")
            .or_else(|_| std::env::var("KAIXABANK_SUBRENDER_WORKERS"))
            .ok()
            .and_then(|s| s.trim().parse::<usize>().ok())
            .filter(|n| (5..=8).contains(n))
            .unwrap_or(5)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_topology_is_bounded_and_nonzero() {
        let (physical, logical) = cpu_topology();
        assert!(physical >= 1);
        assert!(logical >= physical);
    }
}
