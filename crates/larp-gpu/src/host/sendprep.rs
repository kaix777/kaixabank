//! Group-wise submission pipelining (`LARP_SEND_SPLIT`, opt-in / off by
//! default; `1`/`on`/`true`/`yes` enables): splits a large title submission's
//! command lists at safe closed prefix boundaries so each group goes to the
//! host GPU queue under one `host.submitted` lock hold.
//!
//! A cut between `lists[..j]` and `lists[j..]` is taken only when the suffix
//! cannot invalidate or depend on the prefix's preparation:
//! - No `Step::Run` (arbitrary title memory write) in the suffix;
//! - No title buffer copy (`Step::Copy`) in the suffix overlapping any
//!   `watch::PAGE`-aligned range read by the prefix;
//! - No read in the suffix overlapping any `watch::PAGE`-aligned write (GPU
//!   write, readback, or in-flight card copy) produced by the prefix (with
//!   same-copy refreshes distinguished via `touches_other`);
//! - No non-carded `Shadow` refreshed in both the prefix and the suffix.

use std::sync::OnceLock;

use super::{Host, HostList, Step, join_copy_ranges, join_ranges, touches, touches_other};

const PARTS: usize = 2;
const MIN_WEIGHT: u64 = 96;
const MAX_TRIES: usize = 4;

const K_REFRESH: u8 = 0;
const K_COPY: u8 = 1;
const K_FILL: u8 = 2;
const K_HOST: u8 = 3;

#[inline]
fn page_align(from: usize, to: usize) -> (usize, usize) {
    let page = crate::watch::PAGE;
    let mask = page - 1;
    let a = from & !mask;
    let b = to.saturating_add(mask) & !mask;
    (a, b.max(a))
}

#[derive(Default)]
struct Summary {
    weight: u64,
    run: bool,
    reads: Vec<(usize, usize, usize, u8)>,
    writes: Vec<(usize, usize, usize)>,
    title_writes: Vec<(usize, usize)>,
    non_carded_refreshes: Vec<usize>,
}

fn summary_one(
    h: &HostList,
    line: Option<(&[(usize, usize)], &[(usize, usize, usize)])>,
) -> Summary {
    let mut s = Summary::default();
    let d = h.deferred();
    s.weight += 1;
    for step in &d.copies {
        s.weight += 1;
        match step {
            &Step::Copy(dst, src, len, _) => {
                s.weight += (len >> 16) as u64;
                let src_end = src.saturating_add(len);
                let dst_end = dst.saturating_add(len);
                let (sa, sb) = page_align(src, src_end);
                let (da, db) = page_align(dst, dst_end);
                s.reads.push((0, sa, sb, K_COPY));
                s.reads.push((0, da, db, K_COPY));
                s.title_writes.push((da, db));
                if let Some((w, _)) = line
                    && (touches(w, src, src_end) || touches(w, dst, dst_end))
                {
                    s.writes.push((0, da, db));
                }
            }
            &Step::Fill(_, src, len, _) => {
                s.weight += (len >> 16) as u64;
                let (sa, sb) = page_align(src, src.saturating_add(len));
                s.reads.push((0, sa, sb, K_FILL));
            }
            &Step::HostRead(src, len, _) => {
                let (sa, sb) = page_align(src, src.saturating_add(len));
                s.reads.push((0, sa, sb, K_HOST));
            }
            Step::Refresh(copy, address, len, _) | Step::Exact(copy, address, len, _) => {
                let (from, to) = (*address, address.saturating_add(*len));
                let (pa, pb) = page_align(from, to);
                let mine = std::sync::Arc::as_ptr(copy) as usize;
                s.reads.push((mine, pa, pb, K_REFRESH));
                if !copy.carded() && !s.non_carded_refreshes.contains(&mine) {
                    s.non_carded_refreshes.push(mine);
                }
                if matches!(step, Step::Refresh(..))
                    && let Some((w, by)) = line
                    && touches_other(w, by, mine, from, to)
                {
                    for &(o, a, b) in by.iter().filter(|&&(o, a, b)| o != mine && a < to && from < b) {
                        let (oa, ob) = page_align(a.max(from), b.min(to));
                        s.writes.push((o, oa, ob));
                    }
                }
            }
            Step::GpuWrite(copy, address, len) => {
                let (wa, wb) = page_align(*address, address.saturating_add(*len));
                s.writes.push((std::sync::Arc::as_ptr(copy) as usize, wa, wb));
            }
            Step::Run(_) => s.run = true,
            Step::Host(_) => {}
        }
    }
    for &(_, at, [row, rows, pitch]) in &d.backs {
        if row > 0 && rows > 0 {
            let span = rows.saturating_sub(1).saturating_mul(pitch).saturating_add(row);
            let (ba, bb) = page_align(at, at.saturating_add(span));
            s.writes.push((0, ba, bb));
        }
    }
    s
}

#[derive(Default)]
struct Prefix {
    written: Vec<(usize, usize)>,
    by_copy: Vec<(usize, usize, usize)>,
    read: Vec<(usize, usize)>,
    non_carded_refreshes: Vec<usize>,
}

impl Prefix {
    fn take(&mut self, s: &Summary) {
        join_ranges(&mut self.written, s.writes.iter().map(|&(_, a, b)| (a, b)));
        join_copy_ranges(&mut self.by_copy, s.writes.iter().copied());
        join_ranges(&mut self.read, s.reads.iter().map(|&(_, a, b, _)| (a, b)));
        for &copy in &s.non_carded_refreshes {
            if !self.non_carded_refreshes.contains(&copy) {
                self.non_carded_refreshes.push(copy);
            }
        }
    }
}

fn touches_same(by_copy: &[(usize, usize, usize)], copy: usize, from: usize, to: usize) -> bool {
    copy != 0 && from < to && by_copy.iter().any(|&(owner, a, b)| owner == copy && a < to && b > from)
}

fn is_cut_safe(p: &Prefix, rest: &[Summary]) -> bool {
    if rest.iter().any(|s| s.run) {
        return false;
    }
    if !p.non_carded_refreshes.is_empty()
        && rest
            .iter()
            .flat_map(|s| s.non_carded_refreshes.iter())
            .any(|copy| p.non_carded_refreshes.contains(copy))
    {
        return false;
    }
    if rest.iter().flat_map(|s| s.title_writes.iter()).any(|&(a, b)| touches(&p.read, a, b)) {
        return false;
    }
    if p.written.is_empty() {
        return true;
    }
    let mut envelopes: Vec<(usize, usize, usize, usize)> = Vec::new();
    for s in rest {
        for &(copy, a, b, kind) in &s.reads {
            if kind == K_REFRESH {
                if let Some(entry) = envelopes.iter_mut().find(|e| e.0 == copy) {
                    entry.1 = entry.1.min(a);
                    entry.2 = entry.2.max(b);
                    entry.3 += 1;
                } else {
                    envelopes.push((copy, a, b, 1));
                }
            }
        }
    }
    for &(copy, ea, eb, count) in &envelopes {
        if touches_other(&p.written, &p.by_copy, copy, ea, eb) {
            return false;
        }
        if count > 1 && touches_same(&p.by_copy, copy, ea, eb) {
            return false;
        }
    }
    for s in rest {
        for &(_, a, b, kind) in &s.reads {
            if kind != K_REFRESH && touches(&p.written, a, b) {
                return false;
            }
        }
    }
    true
}

fn plan_bounds(sums: &[Summary]) -> Vec<usize> {
    let n = sums.len();
    if n < 2 {
        return vec![0, n];
    }
    let total: u64 = sums.iter().map(|s| s.weight).sum();
    if total < MIN_WEIGHT {
        return vec![0, n];
    }
    let targets: [u64; PARTS - 1] = [total >> 1];
    let mut bounds = vec![0];
    let mut t = 0;
    let mut weight = 0u64;
    let mut prefix = Prefix::default();
    let mut tries = 0;
    for j in 1..n {
        weight += sums[j - 1].weight;
        prefix.take(&sums[j - 1]);
        if t >= targets.len() || weight < targets[t] {
            continue;
        }
        if is_cut_safe(&prefix, &sums[j..]) {
            bounds.push(j);
            while t < targets.len() && weight >= targets[t] {
                t += 1;
            }
        } else {
            tries += 1;
            if tries >= MAX_TRIES {
                break;
            }
        }
    }
    bounds.push(n);
    bounds
}

fn reaches_min_weight(lists: &[crate::list::Detached], order: &[usize]) -> bool {
    let mut weight = 0u64;
    for &i in order {
        let d = lists[i].host().deferred();
        weight += 1 + d.copies.len() as u64;
        if weight >= MIN_WEIGHT {
            return true;
        }
        for step in &d.copies {
            match step {
                &Step::Copy(_, _, len, _) | &Step::Fill(_, _, len, _) => {
                    weight += (len >> 16) as u64;
                    if weight >= MIN_WEIGHT {
                        return true;
                    }
                }
                _ => {}
            }
        }
    }
    false
}

fn send_split_for(val: Option<&str>) -> bool {
    val.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"))
}

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| send_split_for(std::env::var("LARP_SEND_SPLIT").ok().as_deref()))
}

pub(super) fn execute_detached(
    host: &Host,
    lists: Vec<crate::list::Detached>,
    order: Vec<usize>,
    queue: usize,
    after: [u64; 2],
) {
    if order.len() < 2
        || !on()
        || order.iter().any(|&i| i >= lists.len())
        || (1..order.len()).any(|k| order[..k].contains(&order[k]))
        || !reaches_min_weight(&lists, &order)
    {
        host.execute_late_single(lists, order, queue, after);
        return;
    }
    let bounds = {
        let (written, by_copy) = {
            let line = super::line();
            (line.written.clone(), line.by_copy.clone())
        };
        let sums: Vec<Summary> = order
            .iter()
            .map(|&i| summary_one(lists[i].host(), Some((&written, &by_copy))))
            .collect();
        plan_bounds(&sums)
    };
    if bounds.len() <= 2 {
        host.execute_late_single(lists, order, queue, after);
        return;
    }
    let mut slots: Vec<Option<crate::list::Detached>> = lists.into_iter().map(Some).collect();
    let mut submitted = Some(host.submitted.lock().unwrap_or_else(|e| e.into_inner()));
    let mut sent_any = false;
    for pair in bounds.windows(2) {
        let group_lists: Vec<_> = order[pair[0]..pair[1]]
            .iter()
            .filter_map(|&idx| slots[idx].take())
            .collect();
        if group_lists.is_empty() {
            continue;
        }
        let group_order: Vec<usize> = (0..group_lists.len()).collect();
        let group_after = if !sent_any { after } else { [0; 2] };
        sent_any = true;
        let guard = submitted.take().expect("submitted lock held across split groups");
        submitted = Some(
            host.execute_late_locked(guard, group_lists, group_order, queue, group_after)
                .unwrap_or_else(|| host.submitted.lock().unwrap_or_else(|e| e.into_inner())),
        );
    }
    drop(submitted);
    let leftover: Vec<_> = slots.into_iter().flatten().collect();
    if !leftover.is_empty() {
        crate::list::recycle(leftover, &[]);
    }
}

#[cfg(test)]
mod tests {
    use super::{K_COPY, K_REFRESH, Summary, page_align, plan_bounds, send_split_for};

    #[test]
    fn send_split_defaults_off_and_honors_enable() {
        assert!(!send_split_for(None));
        assert!(!send_split_for(Some("0")));
        assert!(!send_split_for(Some("off")));
        assert!(!send_split_for(Some("false")));
        assert!(send_split_for(Some("1")));
        assert!(send_split_for(Some("on")));
        assert!(send_split_for(Some("true")));
        assert!(send_split_for(Some("yes")));
    }

    #[test]
    fn splits_independent_heavy_lists_into_groups() {
        let sums: Vec<Summary> = (0..8).map(|_| Summary { weight: 20, ..Default::default() }).collect();
        assert_eq!(plan_bounds(&sums), vec![0, 4, 8]);
    }

    #[test]
    fn refuses_cut_when_suffix_has_run_or_overlapping_write() {
        let mut sums: Vec<Summary> = (0..8).map(|_| Summary { weight: 20, ..Default::default() }).collect();
        sums[7].run = true;
        assert_eq!(plan_bounds(&sums), vec![0, 8]);

        let mut sums2: Vec<Summary> = (0..4).map(|_| Summary { weight: 32, ..Default::default() }).collect();
        let (ra, rb) = page_align(0x10_0000, 0x10_0100);
        let (wa, wb) = page_align(0x10_8000, 0x10_8100);
        sums2[0].reads.push((0, ra, rb, K_COPY));
        sums2[3].title_writes.push((wa, wb));
        assert_eq!(plan_bounds(&sums2), vec![0, 4]);

        let mut sums3: Vec<Summary> = (0..4).map(|_| Summary { weight: 32, ..Default::default() }).collect();
        sums3[0].writes.push((0xAAA, 0x40000, 0x50000));
        sums3[3].reads.push((0xBBB, 0x40000, 0x50000, K_REFRESH));
        assert_eq!(plan_bounds(&sums3), vec![0, 4]);

        sums3[3].reads[0].0 = 0xAAA;
        assert!(plan_bounds(&sums3).len() > 2);

        let mut sums4: Vec<Summary> = (0..4).map(|_| Summary { weight: 32, ..Default::default() }).collect();
        sums4[0].non_carded_refreshes.push(0xCCC);
        sums4[3].non_carded_refreshes.push(0xCCC);
        assert_eq!(plan_bounds(&sums4), vec![0, 4]);
    }
}
