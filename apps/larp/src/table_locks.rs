//! Per-block locks for the title's global blocks' shared tables
//! (`crate::hooks::global_tables`).
//!
//! A block's table is rewritten by its first bind of a frame, and no other thread may record
//! from it meanwhile. Each block has a lock of its own, so the recording threads, which all
//! begin with their phases' first binds, wait only for the block they need themselves.
//! `LARP_TABLE_LOCKS=0`: one lock for all blocks, which had lighting wait for the blocks the
//! geometry phases were rewriting.

use std::cell::Cell;
use std::sync::{Mutex, MutexGuard, OnceLock, TryLockError};
use std::time::{Duration, Instant};

/// More than the title's blocks; one that is past the end shares the last lock.
const LOCKS: usize = 64;

/// How long a bind made inside another block's rewrite waits for its own block. Two such binds
/// could each hold what the other waits for; the title's setters are not known to bind in a
/// circle, and past this the bind goes on without the lock, as the title itself does.
const NESTED_WAIT: Duration = Duration::from_millis(2);

static TABLES: [Mutex<()>; LOCKS] = [const { Mutex::new(()) }; LOCKS];

thread_local! {
    /// The blocks whose locks this thread holds, a bit each.
    static HOLDS: Cell<u64> = const { Cell::new(0) };
}

/// A block's lock, held by this thread for one rewrite.
pub(crate) struct Held {
    bit: u64,
    _lock: MutexGuard<'static, ()>,
}

impl Drop for Held {
    fn drop(&mut self) {
        HOLDS.set(HOLDS.get() & !self.bit);
    }
}

fn each_its_own() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        !std::env::var("LARP_TABLE_LOCKS")
            .ok()
            .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
    })
}

/// The lock to hold while `block`'s table may be rewritten. None: this thread is inside a
/// rewrite that covers it, or waited as long as it may.
pub(crate) fn enter(block: usize) -> Option<Held> {
    enter_as(block, each_its_own())
}

fn enter_as(block: usize, each_its_own: bool) -> Option<Held> {
    let at = if each_its_own { block.min(LOCKS - 1) } else { 0 };
    let (bit, holds) = (1u64 << at, HOLDS.get());
    if holds & bit != 0 {
        return None;
    }
    let lock = if holds == 0 {
        TABLES[at].lock().unwrap_or_else(|e| e.into_inner())
    } else {
        within(&TABLES[at], NESTED_WAIT)?
    };
    HOLDS.set(holds | bit);
    Some(Held { bit, _lock: lock })
}

fn within(lock: &'static Mutex<()>, most: Duration) -> Option<MutexGuard<'static, ()>> {
    let began = Instant::now();
    loop {
        match lock.try_lock() {
            Ok(held) => return Some(held),
            Err(TryLockError::Poisoned(e)) => return Some(e.into_inner()),
            Err(TryLockError::WouldBlock) if began.elapsed() < most => std::thread::yield_now(),
            Err(TryLockError::WouldBlock) => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::enter_as;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    const SOON: Duration = Duration::from_millis(50);
    const SURELY: Duration = Duration::from_secs(20);

    /// Takes `block` on another thread; the receiver hears when it has it.
    fn elsewhere(block: usize, each: bool) -> (std::sync::mpsc::Receiver<bool>, std::thread::JoinHandle<()>) {
        let (said, heard) = channel();
        let thread = std::thread::spawn(move || {
            let held = enter_as(block, each);
            let _ = said.send(held.is_some());
        });
        (heard, thread)
    }

    #[test]
    fn a_block_waits_for_itself_and_for_no_other() {
        let held = enter_as(40, true).unwrap();
        let (other, a) = elsewhere(41, true);
        assert_eq!(other.recv_timeout(SURELY), Ok(true));
        let (same, b) = elsewhere(40, true);
        assert!(same.recv_timeout(SOON).is_err());
        drop(held);
        assert_eq!(same.recv_timeout(SURELY), Ok(true));
        a.join().unwrap();
        b.join().unwrap();
    }

    #[test]
    fn with_one_lock_blocks_wait_for_each_other_and_a_bind_inside_passes() {
        let held = enter_as(42, false).unwrap();
        assert!(enter_as(43, false).is_none());
        let (other, a) = elsewhere(43, false);
        assert!(other.recv_timeout(SOON).is_err());
        drop(held);
        assert_eq!(other.recv_timeout(SURELY), Ok(true));
        a.join().unwrap();
    }

    #[test]
    fn a_bind_inside_a_rewrite_does_not_wait_for_ever() {
        let outer = enter_as(50, true).unwrap();
        assert!(enter_as(50, true).is_none());
        let inner = enter_as(51, true).unwrap();
        drop(inner);
        // Another thread holds 52 and will not let go while this one holds 50.
        let (said, heard) = channel();
        let (go, wait) = channel::<()>();
        let thread = std::thread::spawn(move || {
            let held = enter_as(52, true);
            said.send(()).unwrap();
            let _ = wait.recv();
            drop(held);
        });
        heard.recv().unwrap();
        assert!(enter_as(52, true).is_none());
        go.send(()).unwrap();
        thread.join().unwrap();
        assert!(enter_as(52, true).is_some());
        drop(outer);
        assert!(enter_as(50, true).is_some());
    }
}
