//! With the relay's fetch on the copy queue (`relay_copy`): the fetch never
//! runs beside drawing-queue work that writes the copies it reads.
//!
//! A copy-queue fetch of a landed flight's pieces used to run beside the
//! submissions sent after that flight, which may write the same card copies
//! (their shaders' UAV writes, the sync list's sends of title bytes). D3D12
//! allows one queue to write a buffer while another reads it only where the
//! two do not touch the same bytes; here they did, and the test
//! `a_result_caught_in_between_is_put_right` caught the fetch in the middle
//! of the next flight 12 times in 12 without `VICTORY_FETCH_CHECK`. On RDNA 2
//! cards the drawing queue and the high-priority copy queue at the same bytes
//! is the one cross-queue access the relay adds (issue #376: device resets
//! with the relay on, none without).
//!
//! Two rules make the access never overlap:
//!
//! - a copy is counted from its submission's `Host::card_before` (before
//!   anything of the submission goes to the drawing queue) until the
//!   submission's plan is dropped (`card_done`, after it ran); a fetch of a
//!   copy another submission counted is in the air for goes to the drawing
//!   queue, behind that submission, as without `VICTORY_RELAY_COPY`;
//! - a fetch that goes to the copy queue names its copies here before it is
//!   sent, and a submission counted while it is on its way makes the drawing
//!   queue wait for it (a wait on the card, not on the CPU) before its first
//!   list.
//!
//! Both take the one lock, so a submission is counted before a fetch looks,
//! or waits for the fetch.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicU64, Ordering::{Acquire, Relaxed, Release}};

use windows::Win32::Graphics::Direct3D12::{ID3D12CommandQueue, ID3D12Fence};

type Span = (u64, u64);

const FETCH_GRANULARITY: u64 = 64 << 10;

fn align_span(from: u64, to: u64) -> Span {
    if to == u64::MAX || from >= to {
        return (0, u64::MAX);
    }
    let mask = FETCH_GRANULARITY - 1;
    let lo = from & !mask;
    let hi = to.saturating_add(mask) & !mask;
    (lo, hi.max(lo.saturating_add(FETCH_GRANULARITY)))
}

fn spans_overlap(a: Span, b: Span) -> bool {
    a.0 < b.1 && b.0 < a.1
}

fn merge_spans(spans: &mut Vec<Span>) {
    if spans.len() <= 1 {
        return;
    }
    spans.sort_unstable();
    let mut write = 0usize;
    for read in 1..spans.len() {
        let next = spans[read];
        if next.0 <= spans[write].1 {
            spans[write].1 = spans[write].1.max(next.1);
        } else {
            write += 1;
            spans[write] = next;
        }
    }
    spans.truncate(write + 1);
}

#[derive(Default)]
struct Guard {
    /// By copy ([`crate::shadow::Shadow::id`]): active 64 KiB-aligned byte
    /// ranges written on the card by submissions not done yet, with refcounts.
    writers: HashMap<u64, HashMap<Span, u32>>,
    /// Per-submission active write spans paired with the drawing-queue fence
    /// signaled once that submission completes on the card.
    active: Vec<Arc<ActiveWrite>>,
    /// By copy: byte ranges of the fetch on the copy queue, the fence it
    /// signals and the value.
    fetching: HashMap<u64, Vec<Span>>,
    fence: Option<ID3D12Fence>,
    value: u64,
}

// SAFETY: free-threaded D3D12 objects, under the lock.
unsafe impl Send for Guard {}

static GUARD: Mutex<Option<Guard>> = Mutex::new(None);

/// Since the last frame-rate line: fetches on the copy queue, fetches sent
/// to the drawing queue instead, waits of the drawing queue for a fetch.
pub(super) static STATS: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

struct ActiveWrite {
    spans: Vec<(u64, Vec<Span>)>,
    /// Drawing-queue fence value signaled after this submission (`u64::MAX`
    /// while still being encoded prior to `Signal`).
    fence: AtomicU64,
}

/// The copies and byte spans one submission writes on the card, counted until it is
/// dropped.
pub(super) struct Writes(Arc<ActiveWrite>);

impl Writes {
    pub(super) fn spans(&self) -> &[(u64, Vec<Span>)] {
        &self.0.spans
    }

    pub(super) fn set_fence(&self, fence: u64) {
        self.0.fence.store(fence, Release);
    }
}

impl Drop for Writes {
    fn drop(&mut self) {
        let mut guard = GUARD.lock().unwrap_or_else(|e| e.into_inner());
        let Some(guard) = guard.as_mut() else {
            return;
        };
        guard.active.retain(|w| !Arc::ptr_eq(w, &self.0));
        for (id, spans) in &self.0.spans {
            let Some(active) = guard.writers.get_mut(id) else {
                continue;
            };
            for &span in spans {
                if let Some(n) = active.get_mut(&span) {
                    *n -= 1;
                    if *n == 0 {
                        active.remove(&span);
                    }
                }
            }
            if active.is_empty() {
                guard.writers.remove(id);
            }
        }
    }
}

/// A submission is about to write `(shadow_id, from, to)` spans on the card:
/// counted, and if a fetch on the copy queue is reading an overlapping byte
/// range, `drawing` waits for it before anything sent to it after this call.
pub(super) fn writing(drawing: &ID3D12CommandQueue, raw_spans: Vec<(u64, u64, u64)>) -> Writes {
    let mut by_id: HashMap<u64, Vec<Span>> = HashMap::new();
    for (id, from, to) in raw_spans {
        by_id.entry(id).or_default().push(align_span(from, to));
    }
    let mut normalized: Vec<(u64, Vec<Span>)> = by_id
        .into_iter()
        .map(|(id, mut spans)| {
            merge_spans(&mut spans);
            (id, spans)
        })
        .collect();
    normalized.sort_unstable_by_key(|(id, _)| *id);
    let mut guard = GUARD.lock().unwrap_or_else(|e| e.into_inner());
    let guard = guard.get_or_insert_with(Guard::default);
    for (id, spans) in &normalized {
        let entry = guard.writers.entry(*id).or_default();
        for &span in spans {
            *entry.entry(span).or_insert(0) += 1;
        }
    }
    let conflict = guard.fence.as_ref().is_some_and(|fence| {
        normalized.iter().any(|(id, w_spans)| {
            guard.fetching.get(id).is_some_and(|f_spans| {
                w_spans
                    .iter()
                    .any(|&w| f_spans.iter().any(|&f| spans_overlap(w, f)))
            })
        })
        .then_some(fence)
        .is_some()
    });
    if conflict && let Some(fence) = &guard.fence {
        // SAFETY: a live queue and fence; the value is signalled behind the
        // fetch, which waits for nothing.
        if unsafe { drawing.Wait(fence, guard.value) }.is_ok() {
            STATS[2].fetch_add(1, Relaxed);
        } else {
            super::fail(format_args!("the drawing queue could not wait for a fetch on the copy queue"));
        }
    }
    let active = Arc::new(ActiveWrite {
        spans: normalized,
        fence: AtomicU64::new(u64::MAX),
    });
    guard.active.push(active.clone());
    Writes(active)
}

/// How [`may_copy`] / [`plan_copy`] schedules a fetch of `CardPlan` pieces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CopyPlan {
    /// Run directly on the copy queue; no overlapping active writer on the GPU.
    Direct,
    /// Run on the copy queue after waiting for `fence` on the drawing queue.
    AfterFence(u64),
    /// Fall back to the drawing queue (overlap reaches tail or fence not yet known).
    UseDrawingQueue,
}

fn any_span_overlap(a: &[(u64, Vec<Span>)], fetch_by_id: &HashMap<u64, Vec<Span>>) -> bool {
    a.iter().any(|(id, w_spans)| {
        fetch_by_id
            .get(id)
            .is_some_and(|f_spans| w_spans.iter().any(|&w| f_spans.iter().any(|&f| spans_overlap(w, f))))
    })
}

/// Plans a fetch of `(shadow_id, from, to)` pieces for the flights whose plans'
/// counts are `landing`.
///
/// When non-`landing` active writers overlap `pieces` only at earlier drawing-queue
/// fences (`< tail_fence`) and have already submitted their `Signal`, returns
/// [`CopyPlan::AfterFence`] so the copy queue waits only for that writer instead of
/// falling behind unrelated later flights on the drawing queue. If all conflicting
/// writers have already completed on `drawing_fence`, returns [`CopyPlan::Direct`].
pub(super) fn plan_copy<'a>(
    pieces: impl Iterator<Item = (u64, u64, u64)>,
    landing: impl Iterator<Item = &'a Writes>,
    drawing_fence: Option<(&ID3D12Fence, u64)>,
    copy_fence: &ID3D12Fence,
    value: u64,
) -> CopyPlan {
    let mut fetch_by_id: HashMap<u64, Vec<Span>> = HashMap::new();
    for (id, from, to) in pieces {
        fetch_by_id.entry(id).or_default().push(align_span(from, to));
    }
    for spans in fetch_by_id.values_mut() {
        merge_spans(spans);
    }
    let mut ours: HashMap<u64, HashMap<Span, u32>> = HashMap::new();
    let mut ours_ptrs: Vec<*const ActiveWrite> = Vec::new();
    for writes in landing {
        ours_ptrs.push(Arc::as_ptr(&writes.0));
        for (id, spans) in writes.spans() {
            let entry = ours.entry(*id).or_default();
            for &span in spans {
                *entry.entry(span).or_insert(0) += 1;
            }
        }
    }
    let mut guard = GUARD.lock().unwrap_or_else(|e| e.into_inner());
    let guard = guard.get_or_insert_with(Guard::default);
    let others = fetch_by_id.iter().any(|(id, f_spans)| {
        let Some(w_active) = guard.writers.get(id) else {
            return false;
        };
        let mine = ours.get(id);
        w_active.iter().any(|(&w_span, &total)| {
            let our_count = mine.and_then(|m| m.get(&w_span).copied()).unwrap_or(0);
            total > our_count && f_spans.iter().any(|&f| spans_overlap(w_span, f))
        })
    });
    let plan = if !others {
        CopyPlan::Direct
    } else if let Some((d_fence, tail_fence)) = drawing_fence {
        // SAFETY: plain lock-free query on a live fence.
        let completed = unsafe { d_fence.GetCompletedValue() };
        let mut max_wait = 0u64;
        let mut pending = false;
        for w in &guard.active {
            if ours_ptrs.contains(&Arc::as_ptr(w)) {
                continue;
            }
            if any_span_overlap(&w.spans, &fetch_by_id) {
                let f = w.fence.load(Acquire);
                if f == u64::MAX {
                    pending = true;
                    break;
                }
                if f > completed {
                    max_wait = max_wait.max(f);
                }
            }
        }
        if pending || max_wait >= tail_fence {
            CopyPlan::UseDrawingQueue
        } else if max_wait == 0 {
            CopyPlan::Direct
        } else {
            // Waiting on the copy engine for any earlier completed-to-tail fence
            // (< tail_fence) overlaps DMA with subsequent drawing submissions.
            CopyPlan::AfterFence(max_wait)
        }
    } else {
        CopyPlan::UseDrawingQueue
    };
    if matches!(plan, CopyPlan::UseDrawingQueue) {
        STATS[1].fetch_add(1, Relaxed);
        return plan;
    }
    guard.fetching = fetch_by_id;
    guard.fence = Some(copy_fence.clone());
    guard.value = value;
    STATS[0].fetch_add(1, Relaxed);
    plan
}

/// Test helper matching legacy boolean behavior (without drawing-fence wait optimization).
#[cfg(test)]
pub(super) fn may_copy<'a>(
    pieces: impl Iterator<Item = (u64, u64, u64)>,
    landing: impl Iterator<Item = &'a Writes>,
    fence: &ID3D12Fence,
    value: u64,
) -> bool {
    matches!(plan_copy(pieces, landing, None, fence, value), CopyPlan::Direct)
}

/// The fetch that signals `value` has run.
pub(super) fn fetched(value: u64) {
    let mut guard = GUARD.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(guard) = guard.as_mut()
        && guard.value == value
    {
        guard.fetching.clear();
        guard.fence = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Direct3D12::D3D12_FENCE_FLAG_NONE;

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    /// Counts come and go with the submissions; a fetch of a copy a
    /// submission in the air writes in an overlapping byte range is refused,
    /// while disjoint 64 KiB ranges in the same shadow buffer proceed on the
    /// copy queue without blocking on the drawing queue.
    #[test]
    fn a_fetch_goes_to_the_copy_queue_only_when_nothing_in_the_air_writes_it() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let Some(host) = super::super::host() else {
            return;
        };
        // SAFETY: plain object creation.
        let fence: ID3D12Fence = unsafe { host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE) }.unwrap();
        // (Ids no copy has: the counts are the test's own.)
        let (a, b) = (u64::MAX - 7, u64::MAX - 8);
        let landing = writing(&host.queue, vec![(a, 0, 4096)]);
        let later = writing(&host.queue, vec![(a, 0, 4096), (a, 4096, 8192)]);
        assert!(
            !may_copy([(a, 0, 4096)].into_iter(), [&landing].into_iter(), &fence, 1),
            "a later submission writes an overlapping range"
        );
        // Disjoint 64 KiB block in the same buffer must succeed on copy queue.
        assert!(
            may_copy([(a, 128 << 10, (128 << 10) + 4096)].into_iter(), [&landing].into_iter(), &fence, 2),
            "disjoint range in same buffer may use copy queue"
        );
        // Whole-span write conflicts on copy queue until fence completes.
        drop(later);
        fetched(2);
        let disjoint = writing(&host.queue, vec![(a, 256 << 10, (256 << 10) + 4096)]);
        assert!(
            may_copy([(a, 0, 4096)].into_iter(), [&landing].into_iter(), &fence, 3),
            "only the landing flight writes [0..64 KiB)"
        );
        // While [0..64 KiB) is on its way, a submission that writes [0..64 KiB) makes
        // the drawing queue wait (the value is signalled first: other tests
        // share the queue, it must not stand).
        // SAFETY: a live fence.
        unsafe { fence.Signal(3) }.unwrap();
        let waits = STATS[2].load(Relaxed);
        let during = writing(&host.queue, vec![(a, 0, 4096), (b, 0, 4096)]);
        assert_eq!(during.spans().iter().map(|(id, _)| *id).collect::<Vec<_>>(), [b, a]);
        assert!(STATS[2].load(Relaxed) > waits, "the drawing queue waits for the fetch");
        fetched(3);
        assert!(GUARD.lock().unwrap().as_ref().unwrap().fence.is_none());
        drop((landing, disjoint, during));
        assert!(!GUARD.lock().unwrap().as_ref().unwrap().writers.contains_key(&a));
        assert!(!GUARD.lock().unwrap().as_ref().unwrap().writers.contains_key(&b));
    }

    #[test]
    fn copy_queue_waits_for_earlier_writer_fence_without_blocking_on_tail() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let Some(host) = super::super::host() else {
            return;
        };
        // SAFETY: plain object creation.
        let draw_fence: ID3D12Fence = unsafe { host.device.CreateFence(10, D3D12_FENCE_FLAG_NONE) }.unwrap();
        let copy_fence: ID3D12Fence = unsafe { host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE) }.unwrap();
        let (a, b) = (u64::MAX - 9, u64::MAX - 10);
        let landing = writing(&host.queue, vec![(a, 0, 4096)]);
        let finished_early = writing(&host.queue, vec![(a, 0, 4096)]);
        finished_early.set_fence(10); // already <= completed (10)
        assert_eq!(
            plan_copy([(a, 0, 4096)].into_iter(), [&landing].into_iter(), Some((&draw_fence, 20)), &copy_fence, 1),
            CopyPlan::Direct,
            "finished active writer does not stall copy queue"
        );
        fetched(1);

        let mid_writer = writing(&host.queue, vec![(a, 0, 4096)]);
        mid_writer.set_fence(14);
        let tail_other = writing(&host.queue, vec![(b, 0, 4096)]);
        tail_other.set_fence(20);
        assert_eq!(
            plan_copy([(a, 0, 4096)].into_iter(), [&landing].into_iter(), Some((&draw_fence, 20)), &copy_fence, 2),
            CopyPlan::AfterFence(14),
            "overlapping writer at earlier fence schedules Wait(14) on copy queue instead of falling to tail 20"
        );
        fetched(2);

        let late_mid_writer = writing(&host.queue, vec![(a, 0, 4096)]);
        late_mid_writer.set_fence(18);
        assert_eq!(
            plan_copy([(a, 0, 4096)].into_iter(), [&landing].into_iter(), Some((&draw_fence, 20)), &copy_fence, 3),
            CopyPlan::AfterFence(18),
            "overlapping writer at any fence < tail (even newer half) schedules Wait(18) on copy queue"
        );
        fetched(3);

        let tail_writer = writing(&host.queue, vec![(a, 0, 4096)]);
        tail_writer.set_fence(20);
        assert_eq!(
            plan_copy([(a, 0, 4096)].into_iter(), [&landing].into_iter(), Some((&draw_fence, 20)), &copy_fence, 4),
            CopyPlan::UseDrawingQueue,
            "overlapping writer at tail falls back to drawing queue"
        );
        drop((landing, finished_early, mid_writer, late_mid_writer, tail_other, tail_writer));
    }
}
