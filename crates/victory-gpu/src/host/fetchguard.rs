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
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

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

/// The copies and byte spans one submission writes on the card, counted until it is
/// dropped.
pub(super) struct Writes(Vec<(u64, Vec<Span>)>);

impl Writes {
    pub(super) fn spans(&self) -> &[(u64, Vec<Span>)] {
        &self.0
    }
}

impl Drop for Writes {
    fn drop(&mut self) {
        let mut guard = GUARD.lock().unwrap_or_else(|e| e.into_inner());
        let Some(guard) = guard.as_mut() else {
            return;
        };
        for (id, spans) in &self.0 {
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
    Writes(normalized)
}

/// A fetch of `(shadow_id, from, to)` pieces for the flights whose plans'
/// counts are `landing`: whether it may go to the copy queue. If so its byte
/// spans are named here, with the value it will signal on `fence`; else a
/// submission still in the air writes an overlapping 64 KiB block, and it goes
/// to the drawing queue.
pub(super) fn may_copy<'a>(
    pieces: impl Iterator<Item = (u64, u64, u64)>,
    landing: impl Iterator<Item = &'a Writes>,
    fence: &ID3D12Fence,
    value: u64,
) -> bool {
    let mut fetch_by_id: HashMap<u64, Vec<Span>> = HashMap::new();
    for (id, from, to) in pieces {
        fetch_by_id.entry(id).or_default().push(align_span(from, to));
    }
    for spans in fetch_by_id.values_mut() {
        merge_spans(spans);
    }
    let mut ours: HashMap<u64, HashMap<Span, u32>> = HashMap::new();
    for writes in landing {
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
    if others {
        STATS[1].fetch_add(1, Relaxed);
        return false;
    }
    guard.fetching = fetch_by_id;
    guard.fence = Some(fence.clone());
    guard.value = value;
    STATS[0].fetch_add(1, Relaxed);
    true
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

    /// Counts come and go with the submissions; a fetch of a copy a
    /// submission in the air writes in an overlapping byte range is refused,
    /// while disjoint 64 KiB ranges in the same shadow buffer proceed on the
    /// copy queue without blocking on the drawing queue.
    #[test]
    fn a_fetch_goes_to_the_copy_queue_only_when_nothing_in_the_air_writes_it() {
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
}
