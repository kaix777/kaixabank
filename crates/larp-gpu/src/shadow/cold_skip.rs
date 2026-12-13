//! Refreshes of host copies that pass over title memory nothing was written in
//! (`LARP_COLD_SKIP=0` disables, `LARP_COLD_SKIP=alt` alternates; on by default).

use std::collections::BTreeMap;
use std::ops::Range;

/// Pages of a chunk: 2 MiB of 64 KiB pages.
pub(crate) const CHUNK_PAGES: usize = 32;

/// `LARP_COLD_SKIP`: 0 off, 1 on (default), 2 alternating (`alt`).
pub(crate) fn mode() -> u8 {
    static MODE: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| {
        let val = std::env::var("LARP_COLD_SKIP").ok();
        match val.as_deref().map(str::trim).map(str::to_ascii_lowercase).as_deref() {
            Some("0" | "false" | "off" | "no") => 0,
            Some("alt") => 2,
            _ => 1,
        }
    })
}

/// Whether a page taken at asking `taken` (0: never) holds its last write,
/// found at asking `write` (0: none).
pub(crate) fn fresh(taken: u64, write: u64) -> bool {
    taken != 0 && write <= taken
}

/// A journal's written pages (`page -> asking`) together with per-2 MiB
/// chunk write marks when `LARP_COLD_SKIP` is active.
pub(crate) struct Written {
    pages: BTreeMap<usize, u64>,
    marks: BTreeMap<usize, u64>,
    notes: u64,
}

impl Written {
    pub(crate) const fn new() -> Self {
        Written {
            pages: BTreeMap::new(),
            marks: BTreeMap::new(),
            notes: 0,
        }
    }

    pub(crate) fn insert(&mut self, page: usize, asking: u64) -> Option<u64> {
        self.note(page, asking, mode() != 0)
    }

    fn note(&mut self, page: usize, asking: u64, mark: bool) -> Option<u64> {
        if mark {
            self.notes += 1;
            self.marks.insert(page / CHUNK_PAGES, self.notes);
        }
        self.pages.insert(page, asking)
    }

    pub(crate) fn extend_noted(
        &self,
        first: usize,
        last: usize,
        marks: Option<&mut Vec<(usize, u64)>>,
        out: &mut Vec<(usize, u64)>,
    ) {
        if let Some(marks) = marks {
            let chunks = first / CHUNK_PAGES..last.div_ceil(CHUNK_PAGES);
            marks.extend(self.marks.range(chunks).map(|(&c, &m)| (c, m)));
        }
        out.extend(self.pages.range(first..last).map(|(&p, &w)| (p, w)));
    }
}

impl std::ops::Deref for Written {
    type Target = BTreeMap<usize, u64>;

    fn deref(&self) -> &Self::Target {
        &self.pages
    }
}

/// Pages `[first, last]` split at 2 MiB chunk boundaries.
pub(crate) fn spans(first: usize, last: usize) -> impl Iterator<Item = Range<usize>> {
    (first / CHUNK_PAGES..=last / CHUNK_PAGES).map(move |chunk| {
        (chunk * CHUNK_PAGES).max(first)..((chunk + 1) * CHUNK_PAGES).min(last + 1)
    })
}

/// Per-chunk verification cursor for a single `copy_stale` pass.
pub(crate) struct Chunks<'a> {
    pages: Range<usize>,
    verified: &'a mut Vec<u64>,
    marks: &'a [(usize, u64)],
}

impl<'a> Chunks<'a> {
    pub(crate) fn new(
        verified: &'a mut Vec<u64>,
        pages: Range<usize>,
        marks: &'a [(usize, u64)],
    ) -> Self {
        let count = pages
            .end
            .div_ceil(CHUNK_PAGES)
            .saturating_sub(pages.start / CHUNK_PAGES);
        verified.resize(count, 0);
        Chunks {
            pages,
            verified,
            marks,
        }
    }

    fn of(&self, page: usize) -> (usize, u64) {
        let chunk = page / CHUNK_PAGES;
        let mark = self
            .marks
            .binary_search_by_key(&chunk, |m| m.0)
            .map_or(0, |i| self.marks[i].1);
        (chunk.saturating_sub(self.pages.start / CHUNK_PAGES), mark)
    }

    pub(crate) fn unchanged(&self, span: &Range<usize>) -> bool {
        let (at, mark) = self.of(span.start);
        self.verified.get(at).is_some_and(|&v| v != 0 && mark < v)
    }

    pub(crate) fn walked(&mut self, span: &Range<usize>, all_fresh: bool) {
        let chunk = span.start / CHUNK_PAGES;
        let whole = span.start <= (chunk * CHUNK_PAGES).max(self.pages.start)
            && span.end >= ((chunk + 1) * CHUNK_PAGES).min(self.pages.end);
        if all_fresh && whole {
            let (at, mark) = self.of(span.start);
            if let Some(slot) = self.verified.get_mut(at) {
                *slot = mark + 1;
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::single_range_in_vec_init)]
mod tests {
    use super::*;

    struct Rig {
        pages: Range<usize>,
        copied: Vec<u64>,
        verified: Vec<u64>,
        written: Written,
        asked: u64,
    }

    type Walk = (Vec<Range<usize>>, usize);

    impl Rig {
        fn new(base: usize, pages: usize) -> Self {
            Rig {
                pages: base..base + pages,
                copied: vec![0; pages],
                verified: Vec::new(),
                written: Written::new(),
                asked: 0,
            }
        }

        fn ask(&mut self) -> u64 {
            self.asked += 1;
            self.asked
        }

        fn write(&mut self, page: usize) {
            let asking = self.ask();
            self.written.note(page, asking, true);
        }

        fn refresh(&mut self, first: usize, last: usize, skip: bool) -> Walk {
            let now = self.ask();
            self.refresh_at(now, first, last, skip, |_| true)
        }

        fn refresh_at(
            &mut self,
            now: u64,
            first: usize,
            last: usize,
            skip: bool,
            whole: impl Fn(usize) -> bool,
        ) -> Walk {
            let mut marks = Vec::new();
            let mut noted = Vec::new();
            self.written
                .extend_noted(first, last + 1, skip.then_some(&mut marks), &mut noted);
            let written: BTreeMap<_, _> = noted.into_iter().collect();
            let mut chunks =
                skip.then(|| Chunks::new(&mut self.verified, self.pages.clone(), &marks));
            let (mut runs, mut run, mut passed) = (Vec::new(), None, 0);
            for span in spans(first, last) {
                if chunks.as_ref().is_some_and(|c| c.unchanged(&span)) {
                    runs.extend(run.take().map(|a| a..span.start));
                    passed += span.len();
                    continue;
                }
                let mut all_fresh = true;
                for page in span.clone() {
                    let write = written.get(&page).copied().unwrap_or(0);
                    let at = &mut self.copied[page - self.pages.start];
                    if !fresh(*at, write) {
                        if whole(page) {
                            *at = now;
                        }
                        all_fresh &= fresh(*at, write);
                        run.get_or_insert(page);
                    } else {
                        runs.extend(run.take().map(|a| a..page));
                    }
                }
                if let Some(chunks) = chunks.as_mut() {
                    chunks.walked(&span, all_fresh);
                }
            }
            runs.extend(run.map(|a| a..last + 1));
            (runs, passed)
        }
    }

    #[test]
    fn spans_are_cut_where_chunks_begin() {
        assert_eq!(spans(5, 5).collect::<Vec<_>>(), [5..6]);
        assert_eq!(spans(31, 64).collect::<Vec<_>>(), [31..32, 32..64, 64..65]);
    }

    #[test]
    fn the_first_walk_takes_all_and_the_next_passes_over_all() {
        let mut r = Rig::new(40, 100);
        assert_eq!(r.refresh(40, 139, true), (vec![40..140], 0));
        assert_eq!(r.refresh(40, 139, true), (vec![], 100));
    }

    #[test]
    fn a_write_has_its_chunk_walked_and_no_other() {
        let mut r = Rig::new(0, 128);
        r.refresh(0, 127, true);
        r.write(70);
        assert_eq!(r.refresh(0, 127, true), (vec![70..71], 96));
        assert_eq!(r.refresh(0, 127, true), (vec![], 128));
    }
}
