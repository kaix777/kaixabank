//! `LARP_PHASE_ORDER` (on; `0` turns it off): a recording thread that is free takes the longest
//! render phase that is ready, in place of the next in the phase list's order (LPT).
//!
//! `frame_run_render_phases` queues a batch of phases and waits for the last to end, so a long phase
//! taken late is what the whole batch waits for. At the thread's take, under the queue's lock, the
//! phase to go next is moved to the queue's front, the rest keeping their order:
//! - the longest of those that are ready (they wait for no other phase, or for one that is done) and
//!   take [`LONG`] or more, by a running mean of each phase's own time ([`learn`]);
//! - else the first that is ready, so that no thread stands at a wait while there is work;
//! - else the first. What it waits for was queued before it, so a thread has that one already.
//!
//! The lists go to the card in the phase list's order as before. Two limits of the title's hold for
//! phases taken ahead of their turn (from VIctyx / GimzzyLarp):
//! - a thread hands its list on through 64 places by its task's number and stands while the task 64
//!   below is not done, so a phase is taken only while its number is fewer than [`REACH`] above the
//!   lowest one queued;
//! - the command chunks dealt out at a row's start belong to its first tasks, and one ahead of them
//!   takes from a reserve and stands when that is empty: the reserve is raised once they are dealt.
//!   With no chunk left at all the title waits for one to come free, as it always did.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::time::Instant;

/// The recording thread's call of `subrender_exec_task(task, context, async_context)`, in the build
/// whose `frame_run_render_phases` is at [`RUN_PHASES`].
const EXEC_AT: usize = 0x43C_430F;
const EXEC_OLD: [u8; 5] = [0xE8, 0x5C, 0x00, 0x00, 0x00];
const EXEC_TASK: usize = 0x43C_4370;
const RUN_PHASES: usize = 0x43C_38A0;
/// A batch's tasks, [`TASK`] bytes each, in the order they are queued: each batch fills them anew.
const TASKS: usize = 0x9C3_BE60;
const TASK: usize = 48;

/// The recording thread's call that locks the queue, before it takes the next task.
const LOCK_AT: usize = 0x43C_42AC;
const LOCK_OLD: [u8; 5] = [0xE8, 0x8F, 0x73, 0xAD, 0x00];
const LOCK: usize = 0x4E9_B640;
/// The row's call that deals the command chunks out to its tasks.
const DEAL_AT: usize = 0x43C_3A45;
const DEAL_OLD: [u8; 5] = [0xE8, 0x06, 0xDB, 0x40, 0xFC];
const DEAL: usize = 0x07D_1550;
/// The reserve of chunks, and what it is raised to: more than a row takes.
const RESERVE: usize = 0x9C3_D7EC;
const RAISED: u32 = 1 << 20;

/// The queue: a ring of task addresses, the place last taken from and how many are queued. A null
/// sends a thread out of the row, and stands behind every task.
const RING: usize = 0x9C3_BA30;
const PLACES: usize = 128;
const TAKEN: usize = 0x9C3_BE4C;
const QUEUED: usize = 0x9C3_BE50;

/// How far above the lowest task queued a task may be numbered to be taken: under the title's 64.
const REACH: usize = 60;
/// The shortest phase taken ahead of its turn, in microseconds.
const LONG: u32 = 1000;

static BASE: AtomicUsize = AtomicUsize::new(0);

/// The running mean of each phase's time in microseconds, by its number.
static MEAN: [AtomicU32; 256] = [const { AtomicU32::new(0) }; 256];

/// A phase took `micros`.
fn learn(number: u32, micros: u32) {
    if let Some(mean) = MEAN.get(number as usize) {
        let was = mean.load(Ordering::Relaxed);
        mean.store(if was == 0 { micros } else { was - was / 8 + micros / 8 }, Ordering::Relaxed);
    }
}

/// A queued task: its number, whether it is ready, and its phase's mean time.
#[derive(Clone, Copy, Default)]
struct Queued {
    number: usize,
    ready: bool,
    mean: u32,
}

/// Which of `queued`, in the queue's order, is to be taken.
fn next(queued: &[Queued]) -> usize {
    let lowest = queued.iter().map(|q| q.number).min().unwrap_or(0);
    let mut first = None;
    let mut longest: Option<usize> = None;
    for (j, q) in queued.iter().enumerate() {
        if !q.ready || q.number >= lowest + REACH {
            continue;
        }
        first = first.or(Some(j));
        if q.mean >= LONG && longest.is_none_or(|l| q.mean > queued[l].mean) {
            longest = Some(j);
        }
    }
    longest.or(first).unwrap_or(0)
}

/// In place of the recording thread's call of `subrender_exec_task` to learn each phase's time.
extern "system" fn exec_task(task: usize, context: usize, async_context: usize) -> u64 {
    let base = BASE.load(Ordering::Relaxed);
    // SAFETY: `task` is the live task the title's thread took; its first word is its phase,
    // and +0x1c is its number.
    let number = unsafe {
        let phase = (task as *const usize).read();
        ((phase + 0x1C) as *const u32).read()
    };
    let from = Instant::now();
    // SAFETY: the title's own function, of which this call was (checked at [`install`]).
    let exec: extern "system" fn(usize, usize, usize) -> u64 = unsafe { std::mem::transmute(base + EXEC_TASK) };
    let result = exec(task, context, async_context);
    let to = Instant::now();
    learn(number, u32::try_from((to - from).as_micros()).unwrap_or(u32::MAX / 2));
    result
}

/// In place of the recording thread's call that locks the queue: locked, the task to be taken next is
/// the one at its front.
extern "system" fn lock(mutex: usize) -> usize {
    let base = BASE.load(Ordering::Relaxed);
    // SAFETY: the title's own function, of which this call was (checked at [`install`]).
    let title: extern "system" fn(usize) -> usize = unsafe { std::mem::transmute(base + LOCK) };
    let locked = title(mutex);
    // SAFETY: the queue's lock is held; its words are the title's, in this build.
    let (taken, count) =
        unsafe { (((base + TAKEN) as *const u32).read() as usize, ((base + QUEUED) as *const u32).read() as usize) };
    if count < 2 || count > PLACES || taken >= PLACES {
        return locked;
    }
    let ring = (base + RING) as *mut usize;
    let place = |j: usize| (taken + 1 + j) % PLACES;
    let mut queued = [Queued::default(); PLACES];
    let mut n = 0;
    while n < count {
        // SAFETY: a place of the ring, under its lock.
        let task = unsafe { ring.add(place(n)).read() };
        if task == 0 {
            break;
        }
        let Some(at) = task.checked_sub(base + TASKS).filter(|at| at % TASK == 0) else { return locked };
        // SAFETY: a queued task, whose first word is its phase; the phase's first word is the semaphore it
        // waits on (its count is below 0 while a wait on it would pass at once), +0x1c its number.
        let (ready, number) = unsafe {
            let phase = (task as *const usize).read();
            let semaphore = (phase as *const usize).read();
            let ready = semaphore == 0 || (*(semaphore as *const std::sync::atomic::AtomicI32)).load(Ordering::Acquire) < 0;
            (ready, ((phase + 0x1C) as *const u32).read())
        };
        let mean = MEAN.get(number as usize).map_or(0, |m| m.load(Ordering::Relaxed));
        queued[n] = Queued { number: at / TASK, ready, mean };
        n += 1;
    }
    let chosen = next(&queued[..n]);
    if chosen > 0 {
        // SAFETY: places of the ring, under its lock.
        unsafe {
            let task = ring.add(place(chosen)).read();
            for j in (1..=chosen).rev() {
                ring.add(place(j)).write(ring.add(place(j - 1)).read());
            }
            ring.add(place(0)).write(task);
        }
    }
    locked
}

/// In place of the row's call that deals out the chunks: dealt, and the reserve raised.
extern "system" fn deal(chunks: u32, tasks: u32) {
    let base = BASE.load(Ordering::Relaxed);
    // SAFETY: the title's own function, of which this call was (checked at [`install`]).
    let title: extern "system" fn(u32, u32) = unsafe { std::mem::transmute(base + DEAL) };
    title(chunks, tasks);
    // SAFETY: the title's word, which it changes with interlocked steps only.
    unsafe { &*((base + RESERVE) as *const AtomicU32) }.store(RAISED, Ordering::Relaxed);
}

/// Whether it is on: yes, unless `LARP_PHASE_ORDER` says no.
fn asked() -> bool {
    !std::env::var("LARP_PHASE_ORDER")
        .ok()
        .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// Places it: the reserve first, as without it a phase taken ahead may stand forever.
pub(super) fn install(run_phases: usize, base: usize) {
    if !asked() {
        return;
    }
    if run_phases != RUN_PHASES {
        tracing::warn!("LARP_PHASE_ORDER: not for this build");
        return;
    }
    BASE.store(base, Ordering::Relaxed);
    // SAFETY: the mapped image before the title runs; each call's bytes are compared first.
    let placed = unsafe {
        larp_loader::call_site(base + EXEC_AT, &EXEC_OLD, exec_task as *const () as usize)
            .and_then(|()| larp_loader::call_site(base + DEAL_AT, &DEAL_OLD, deal as *const () as usize))
            .and_then(|()| larp_loader::call_site(base + LOCK_AT, &LOCK_OLD, lock as *const () as usize))
    };
    match placed {
        Ok(()) => tracing::info!("recording threads: the longest phase that is ready goes first (LARP_PHASE_ORDER)"),
        Err(e) => tracing::warn!("LARP_PHASE_ORDER: not placed: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::{LONG, Queued, REACH, next};

    fn task(number: usize, ready: bool, mean: u32) -> Queued {
        Queued { number, ready, mean }
    }

    #[test]
    fn the_longest_ready_one_goes_first() {
        let queued = [task(0, true, LONG), task(1, false, 9 * LONG), task(2, true, 5 * LONG), task(3, true, 2 * LONG)];
        assert_eq!(next(&queued), 2);
    }

    #[test]
    fn short_ones_keep_their_order_and_waiting_ones_stand_back() {
        let queued = [task(4, false, 0), task(5, true, 10), task(6, true, 20)];
        assert_eq!(next(&queued), 1);
        assert_eq!(next(&[task(4, false, 0), task(5, false, 5 * LONG)]), 0);
    }

    #[test]
    fn none_is_taken_out_of_the_titles_reach() {
        let queued = [task(7, false, 0), task(7 + REACH, true, 9 * LONG), task(6 + REACH, true, 2 * LONG)];
        assert_eq!(next(&queued), 2);
        assert_eq!(next(&queued[..2]), 0);
    }
}
