//! The title's zeroing loop done natively on processors without `clzero`:
//! where the loop's `clzero` first faults, its first two instructions become
//! a call to a thunk that runs the loop to its end.
//!
//! The loop (`clzero`; `add rax, 40h`; `cmp rax, limit`; `jb` back to the
//! `clzero`) runs all through a frame. [`super::emulate`] does a whole loop
//! in one exception, but each entry into it is still one exception: on Intel
//! processors, which have no `clzero`, that is tens of thousands a second.
//! Miranda's loader measured some 37,000 a second in play on a Core Ultra 7
//! 155H and an i9-14900KS and patched the loop to native code (ref-mandy
//! 498f237de, 431cb034e, OreoFR); this is the same idea written for VIctyx's
//! patcher.
//!
//! `clzero` (3 bytes) and `add rax, 40h` (4, its short form) make 7 bytes: a
//! `call rel32` and a 2-byte NOP take their place. The thunk zeroes RAX's
//! line and adds 64 to RAX until RAX is not below the limit, at least once,
//! as the loop does; the loop's own `cmp` and `jb`, where the call returns,
//! then find RAX there and fall through. Every register but RAX and the
//! flags is left as it was (the `cmp` sets the flags next). No thread can
//! stand between the two replaced instructions: a processor without `clzero`
//! never runs past it, and the emulation leaves `Rip` at the loop's start or
//! after its end ([`super::zero`]).
//!
//! The patch is [`super::insertq_thunk`]'s: at the fault, in one
//! compare-exchange, the site remembered before its bytes change, with
//! unwind data; whatever fails stays emulated. A processor with `clzero`
//! never faults there, so nothing is patched on one.
//! `LARP_PATCH_CLZERO=0` emulates every loop instead.

use super::insertq_thunk::Layout;

/// The switch that turns the patch off.
const SWITCH: &str = "LARP_PATCH_CLZERO";

/// The bytes replaced: `clzero`, then `add rax, 40h` in its short form.
const SITE: [u8; 7] = [0x0F, 0x01, 0xFC, 0x48, 0x83, 0xC0, 0x40];

/// The registers the thunk may borrow (kept on the stack): RCX, RDX, RSI,
/// RDI, the first two of them the limit is not. Low registers all: one-byte
/// pushes and pops, no REX bits for them.
const BORROWED: [u8; 4] = [1, 2, 6, 7];

/// The slot of the thunk for a loop whose limit is the general register
/// numbered `limit` (`cmp rax, limit`). None for a limit in RAX or RSP, or
/// no register.
pub(super) fn layout(limit: usize) -> Option<Layout> {
    if limit > 15 || limit == 0 || limit == 4 {
        return None;
    }
    let mut free = BORROWED.into_iter().filter(|&r| usize::from(r) != limit);
    let (at, nil) = (free.next()?, free.next()?);
    let l = limit as u8;
    let mut code = Vec::with_capacity(64);
    // Prolog: push at; push nil.
    code.extend_from_slice(&[0x50 | at, 0x50 | nil]);
    let prolog = code.len() as u8;
    // at = rax rounded down to its line: lea at, [rax]; and at, -64.
    code.extend_from_slice(&[0x48, 0x8D, at << 3]);
    code.extend_from_slice(&[0x48, 0x83, 0xE0 | at, 0xC0]);
    // nil = 0: xor nil, nil (32 bits clear the rest).
    code.extend_from_slice(&[0x31, 0xC0 | nil << 3 | nil]);
    let turn = code.len();
    // The line: mov [at + 8k], nil for k in 0..8.
    for k in 0..8u8 {
        code.extend_from_slice(&[0x48, 0x89, 0x40 | nil << 3 | at, k * 8]);
    }
    // add at, 64; add rax, 64
    code.extend_from_slice(&[0x48, 0x83, 0xC0 | at, 0x40]);
    code.extend_from_slice(&[0x48, 0x83, 0xC0, 0x40]);
    // cmp rax, limit (cmp r/m64, r64: the limit in ModRM.reg)
    code.extend_from_slice(&[0x48 | (l >> 3) << 2, 0x39, 0xC0 | (l & 7) << 3]);
    // jb turn
    let back = i8::try_from(turn as i64 - (code.len() as i64 + 2)).ok()?;
    code.extend_from_slice(&[0x72, back as u8]);
    // Epilog: pop nil; pop at; ret.
    code.extend_from_slice(&[0x58 | nil, 0x58 | at]);
    let ret = code.len();
    code.push(0xC3);
    // UNWIND_INFO version 1, the prolog's two pushes (UWOP_PUSH_NONVOL), the
    // last one first.
    let unwind = [0x01, prolog, 2, 0, prolog, nil << 4, 1, at << 4];
    Layout::of(code, ret, &unwind)
}

#[cfg(windows)]
pub(super) use host::{configure, patch};

#[cfg(windows)]
mod host {
    use super::super::insertq_thunk;
    use super::{SITE, SWITCH, layout};
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

    /// Whether loops are patched (read once, before the title runs).
    static ON: AtomicBool = AtomicBool::new(false);

    /// Reads [`SWITCH`] once: on unless it says off.
    pub(in super::super) fn configure() {
        let on = std::env::var_os(SWITCH).is_none() || !std::env::var(SWITCH).ok().is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"));
        ON.store(on, Relaxed);
    }

    /// The zeroing loop at `at`, its limit the general register numbered
    /// `limit`: its first two instructions become a call to its thunk where
    /// they are [`SITE`]'s bytes. Tried once per site.
    ///
    /// # Safety
    /// `at` is the address of the loop, whose `clzero` the processor ran.
    pub(in super::super) unsafe fn patch(at: u64, limit: usize) {
        if !ON.load(Relaxed) {
            return;
        }
        let mut now = [0u8; SITE.len()];
        // SAFETY: the loop's first bytes, which were decoded there.
        unsafe { std::ptr::copy_nonoverlapping(at as *const u8, now.as_mut_ptr(), SITE.len()) };
        let slot = (now == SITE).then(|| layout(limit)).flatten();
        // SAFETY: forwarded from the caller: the 7 bytes are the loop's
        // first two instructions, whose work the thunk does.
        unsafe { insertq_thunk::patch_slot("clzero loop", at, SITE.len(), slot) };
    }
}

#[cfg(test)]
mod tests {
    use super::{BORROWED, layout};

    #[test]
    fn a_limit_in_rax_or_rsp_or_no_register_stays_emulated() {
        for limit in [0, 4, 16, 99] {
            assert!(layout(limit).is_none(), "{limit}");
        }
        for limit in [1, 2, 3, 5, 6, 7, 8, 9, 13, 15] {
            assert!(layout(limit).is_some(), "{limit}");
        }
    }

    /// The prolog pushes two borrowed registers that are not the limit, the
    /// epilog pops them in reverse, and the unwind data says the pushes.
    #[test]
    fn the_thunk_keeps_what_it_borrows_and_says_so() {
        for limit in [1, 2, 6, 7, 9] {
            let slot = layout(limit).unwrap();
            let (a, b) = (slot.bytes[0] - 0x50, slot.bytes[1] - 0x50);
            assert!(BORROWED.contains(&a) && BORROWED.contains(&b) && a != b);
            assert!(usize::from(a) != limit && usize::from(b) != limit);
            assert_eq!(slot.bytes[slot.ret], 0xC3);
            assert_eq!(slot.bytes[slot.ret - 2..slot.ret], [0x58 | b, 0x58 | a]);
            assert_eq!(slot.bytes[slot.unwind..slot.unwind + 8], [1, 2, 2, 0, 2, b << 4, 1, a << 4]);
            assert_eq!(slot.unwind % 4, 0);
        }
    }

    /// Runs the thunk for a limit in `R9` on a buffer of ours: from RAX 5
    /// bytes into the buffer to a limit 193 bytes in, the loop zeroes three
    /// lines (RAX 5, 69, 133; 197 is past the limit) and leaves the fourth,
    /// RAX ends at 197, and the registers it borrows come back as they were.
    #[cfg(windows)]
    #[test]
    fn the_thunk_zeroes_the_loops_lines_and_nothing_else() {
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc,
            VirtualFree,
        };
        let slot = layout(9).unwrap();
        // SAFETY: a fresh page of ours, written then run, then freed.
        unsafe {
            let page = VirtualAlloc(std::ptr::null(), 4096, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE);
            assert!(!page.is_null());
            std::ptr::copy_nonoverlapping(slot.bytes.as_ptr(), page.cast::<u8>(), slot.ret + 1);
            #[repr(align(64))]
            struct Lines([u8; 320]);
            let mut buf = Lines([0xAB; 320]);
            let base = buf.0.as_mut_ptr() as u64;
            let (mut rax, mut rcx, mut rdx, mut rsi, mut rdi) = (base + 5, 11u64, 22u64, 33u64, 44u64);
            std::arch::asm!(
                "call r11",
                inout("rax") rax,
                in("r9") base + 193,
                inout("rcx") rcx,
                inout("rdx") rdx,
                inout("rsi") rsi,
                inout("rdi") rdi,
                in("r11") page as u64,
            );
            VirtualFree(page, 0, MEM_RELEASE);
            assert_eq!(rax, base + 197);
            assert_eq!((rcx, rdx, rsi, rdi), (11, 22, 33, 44));
            assert!(buf.0[..192].iter().all(|&b| b == 0));
            assert!(buf.0[192..].iter().all(|&b| b == 0xAB));
        }
    }
}
