//! [`REMAT`](super::REMAT) (opt-in on Windows AMD): a value made only of constants,
//! constant-table reads and buffer reads [`FIXED`](super::FIXED) already
//! repeats, through pure arithmetic, is made again in each block that reads
//! it far from where it was made, instead of being carried there.
//!
//! The console keeps such values in scalar registers and re-reads them
//! cheaply. On RDNA 3 the driver's compiler restructures our branchy control
//! flow, and a uniform value carried across hundreds of blocks ends up held
//! in a whole vector register and re-read lane by lane at every arm. Made
//! again next to its reads, the value lives for a few instructions.
//!
//! Exact: every copy lies in a block the original's block dominates (SSA: a
//! read of a value is dominated by its making), so every path to a copy has
//! already run the original, and the copy computes the same value from the
//! same inputs: constants, a constant table, a buffer the program cannot
//! change ([`Module::fixed_read`]), a constant buffer. Nothing that reads
//! other lanes (wave, quad and derivative operations) or a phi is copied.
//! The originals nothing reads any more are dropped by the last
//! [`DEAD`](super::DEAD).

use super::super::{Module, Op, Term, V, for_each_operand};
use super::{Effect, map_operands};

/// The most instructions one copied value may take (its whole tree).
const MOST_INSTS: u32 = 12;
/// The most instructions one value's copies may add (blocks times tree
/// size): a cbuffer word of four instructions is made again in up to 128
/// blocks.
const BUDGET: usize = 512;

impl Module {
    /// [`REMAT`](super::REMAT). Returns whether anything was copied.
    pub(super) fn rematerialise(&mut self, effects: &[Effect]) -> bool {
        let n = self.insts.len();
        if n == 0 || self.blocks.is_empty() {
            return false;
        }
        // Each instruction's block.
        let mut home = vec![usize::MAX; n];
        for (b, blk) in self.blocks.iter().enumerate() {
            for &i in blk.phis.iter().chain(&blk.body) {
                home[i as usize] = b;
            }
        }
        let every = !self.stores_to_buffers();
        let ff = self.fixed_funcs();
        // Per instruction: its tree's size if it may be copied (`None`: not yet known).
        let mut size: Vec<Option<u32>> = vec![None; n];
        let mut known = vec![false; n];
        let copyable = |m: &Module, size: &mut Vec<Option<u32>>, known: &mut Vec<bool>, i: u32| -> bool {
            m.copy_size(effects, every, &ff, size, known, i, 0).is_some()
        };

        // The far reads: (block, instruction) pairs, by value; and the phi
        // and branch reads, made again at the end of the block they come from.
        let mut blocks_of: Vec<Vec<usize>> = vec![Vec::new(); n];
        let note = |blocks_of: &mut Vec<Vec<usize>>, i: u32, b: usize| {
            let at = &mut blocks_of[i as usize];
            if !at.contains(&b) {
                at.push(b);
            }
        };
        for (b, blk) in self.blocks.iter().enumerate() {
            for &u in &blk.body {
                for_each_operand(&self.insts[u as usize].op, |v| {
                    if let V::Inst(i) = v
                        && home[i as usize] != b
                        && home[i as usize] != usize::MAX
                    {
                        note(&mut blocks_of, i, b);
                    }
                });
            }
            for &p in &blk.phis {
                if let Op::Phi(inc) = &self.insts[p as usize].op {
                    for &(v, from) in inc {
                        if let V::Inst(i) = v
                            && home[i as usize] != from
                            && home[i as usize] != usize::MAX
                        {
                            note(&mut blocks_of, i, from);
                        }
                    }
                }
            }
            if let Some(Term::CondBr(V::Inst(i), ..)) = blk.term
                && home[i as usize] != b
                && home[i as usize] != usize::MAX
            {
                note(&mut blocks_of, i, b);
            }
        }
        let chosen: Vec<bool> = (0..n as u32)
            .map(|i| {
                let at = &blocks_of[i as usize];
                !at.is_empty()
                    && copyable(self, &mut size, &mut known, i)
                    && at.len() * size[i as usize].unwrap_or(u32::MAX) as usize <= BUDGET
            })
            .collect();
        if !chosen.iter().any(|&c| c) {
            return false;
        }

        // Per block: the copies made there (original -> copy), in order.
        let mut copied = false;
        for b in 0..self.blocks.len() {
            let mut made: Vec<(u32, u32)> = Vec::new();
            let mut start: Vec<u32> = Vec::new();
            let mut end: Vec<u32> = Vec::new();
            // Reads in the body: copies at the block's start.
            let body = self.blocks[b].body.clone();
            for &u in &body {
                let mut op = self.insts[u as usize].op.clone();
                let mut any = false;
                map_operands(&mut op, |v| match v {
                    V::Inst(i) if chosen[i as usize] && home[i as usize] != b => {
                        any = true;
                        V::Inst(self.copy_into(i, &mut made, &mut start))
                    }
                    _ => v,
                });
                if any {
                    self.insts[u as usize].op = op;
                    copied = true;
                }
            }
            // The branch condition: at the block's end.
            if let Some(Term::CondBr(V::Inst(i), t, f)) = self.blocks[b].term
                && chosen[i as usize]
                && home[i as usize] != b
            {
                let c = self.copy_into(i, &mut made, &mut end);
                self.blocks[b].term = Some(Term::CondBr(V::Inst(c), t, f));
                copied = true;
            }
            // What the successors' phis take from this block: at its end.
            let succs = super::super::successors(self.blocks[b].term);
            for s in succs.iter().copied() {
                let phis = self.blocks[s].phis.clone();
                for p in phis {
                    let Op::Phi(mut inc) = self.insts[p as usize].op.clone() else { continue };
                    let mut any = false;
                    for (v, from) in inc.iter_mut() {
                        if *from == b
                            && let V::Inst(i) = *v
                            && chosen[i as usize]
                            && home[i as usize] != b
                        {
                            *v = V::Inst(self.copy_into(i, &mut made, &mut end));
                            any = true;
                        }
                    }
                    if any {
                        self.insts[p as usize].op = Op::Phi(inc);
                        copied = true;
                    }
                }
            }
            if !start.is_empty() || !end.is_empty() {
                let blk = &mut self.blocks[b];
                let mut body = start;
                body.append(&mut blk.body);
                body.append(&mut end);
                blk.body = body;
            }
        }
        copied
    }

    /// The size of `i`'s tree if it may be copied, memoised in `size`/`known`.
    #[allow(clippy::too_many_arguments)]
    fn copy_size(
        &self,
        effects: &[Effect],
        every: bool,
        ff: &super::FixedFuncs,
        size: &mut Vec<Option<u32>>,
        known: &mut Vec<bool>,
        i: u32,
        depth: u32,
    ) -> Option<u32> {
        if known[i as usize] {
            return size[i as usize];
        }
        if depth > MOST_INSTS {
            return None;
        }
        let own = match &self.insts[i as usize].op {
            Op::Phi(_) | Op::Store(..) | Op::AtomicRmw(..) | Op::CmpXchg(..) => false,
            Op::Call(f, args) => {
                let full = self.funcs[*f as usize].name.as_str();
                let name = full.strip_prefix("dx.op.").unwrap_or(full);
                // Derivatives (`unary` 83-86) read the quad's other lanes.
                let derivative = name.starts_with("unary")
                    && args
                        .first()
                        .and_then(|&op| self.int_k(op))
                        .is_some_and(|(_, op)| (83..=86).contains(&op));
                !derivative
                    && !name.starts_with("wave")
                    && !name.starts_with("quad")
                    && (effects[*f as usize] == Effect::Pure || self.fixed_read(i, every, ff))
            }
            _ => self.class(effects, i) == Effect::Pure,
        };
        if !own {
            known[i as usize] = true;
            size[i as usize] = None;
            return None;
        }
        let mut operands = Vec::new();
        for_each_operand(&self.insts[i as usize].op, |v| {
            if let V::Inst(j) = v {
                operands.push(j);
            }
        });
        let mut total = Some(1u32);
        for j in operands {
            let s = self.copy_size(effects, every, ff, size, known, j, depth + 1);
            total = total.zip(s).map(|(t, s)| t + s).filter(|&t| t <= MOST_INSTS);
            if total.is_none() {
                break;
            }
        }
        // A tree cut short by depth alone is not memoised as uncopyable at a
        // shallower start; only full answers are kept.
        if total.is_some() || depth == 0 {
            known[i as usize] = true;
            size[i as usize] = total;
        }
        total
    }

    /// A copy of `i`'s tree for one block: its operands' copies first (each
    /// made once per block, `made`), pushed to `into` in order.
    fn copy_into(&mut self, i: u32, made: &mut Vec<(u32, u32)>, into: &mut Vec<u32>) -> u32 {
        if let Some(&(_, c)) = made.iter().find(|&&(o, _)| o == i) {
            return c;
        }
        let mut inst = self.insts[i as usize].clone();
        let mut operands = Vec::new();
        for_each_operand(&inst.op, |v| {
            if let V::Inst(j) = v {
                operands.push(j);
            }
        });
        let mut copies = Vec::with_capacity(operands.len());
        for j in operands {
            copies.push((j, self.copy_into(j, made, into)));
        }
        map_operands(&mut inst.op, |v| match v {
            V::Inst(j) => copies.iter().find(|&&(o, _)| o == j).map_or(v, |&(_, c)| V::Inst(c)),
            _ => v,
        });
        let c = self.insts.len() as u32;
        self.insts.push(inst);
        into.push(c);
        made.push((i, c));
        c
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::{Attr, Bin, Module, Op, Term, V};
    use super::super::{DEAD, REMAT};

    /// `entry` makes `x = cbuffer(1)` and `y = x + 5`, and reads a wave
    /// value `w`, then branches; `then` stores `y` and `w`, `other` stores `x`.
    fn module() -> (Module, [usize; 3], [V; 3]) {
        let mut m = Module::default();
        let i32t = m.int(32);
        let void = m.void();
        let fty = m.func_ty(i32t, vec![i32t, i32t]);
        m.ptr(fty);
        let cb = m.function("dx.op.cbufferLoadLegacy.i32", fty, Some(Attr::ReadOnly), false);
        let wave = m.function("dx.op.waveReadLaneFirst.i32", fty, Some(Attr::ReadOnly), false);
        let store = m.function("dx.op.bufferStore.i32", fty, Some(Attr::NoUnwind), false);
        let main_ty = m.func_ty(void, vec![]);
        m.ptr(main_ty);
        m.function("main", main_ty, None, true);
        let entry = m.new_block();
        let (one, five) = (m.i32(1), m.i32(5));
        let x = m.call(entry, cb, vec![one, one]);
        let y = m.bin(entry, Bin::Add, x, five);
        let w = m.call(entry, wave, vec![one, x]);
        let c = m.cmp(entry, super::super::super::pred::IULT, x, five);
        let (then, other) = (m.new_block(), m.new_block());
        m.terminate(entry, Term::CondBr(c, then, other));
        m.call(then, store, vec![y, w]);
        m.call(other, store, vec![x, x]);
        m.terminate(then, Term::Ret);
        m.terminate(other, Term::Ret);
        (m, [entry, then, other], [x, y, w])
    }

    fn stored(m: &Module, b: usize) -> Vec<V> {
        m.blocks[b]
            .body
            .iter()
            .filter_map(|&i| match &m.insts[i as usize].op {
                Op::Call(g, args) if m.funcs[*g as usize].name.contains("Store") => Some(args.clone()),
                _ => None,
            })
            .flatten()
            .collect()
    }

    fn home(m: &Module, v: V) -> Option<usize> {
        let V::Inst(i) = v else { return None };
        (0..m.blocks.len()).find(|&b| m.blocks[b].body.contains(&i))
    }

    #[test]
    fn constant_values_are_made_again_where_read_and_lane_values_are_not() {
        let (mut m, [entry, then, other], [x, y, w]) = module();
        m.optimise(DEAD | REMAT);
        let [sy, sw] = stored(&m, then)[..] else { panic!("one store of two values") };
        // `y` (and the `x` it is made of) made again in `then`.
        assert_ne!(sy, y);
        assert_eq!(home(&m, sy), Some(then));
        let Op::Bin(Bin::Add, sx, _) = m.insts[match sy {
            V::Inst(i) => i as usize,
            _ => unreachable!(),
        }]
        .op
        else {
            panic!("an add")
        };
        assert_eq!(home(&m, sx), Some(then));
        // The wave read is carried: it reads the other lanes.
        assert_eq!(sw, w);
        assert_eq!(home(&m, sw), Some(entry));
        // `other` reads its own `x`.
        let ox = stored(&m, other);
        assert!(ox.iter().all(|&v| v != x && home(&m, v) == Some(other)));
        // `y` was read nowhere else: gone from `entry`.
        assert_eq!(home(&m, y), None);
    }

    #[test]
    fn without_the_pass_nothing_moves() {
        let (mut m, [entry, then, _], [_, y, _]) = module();
        m.optimise(DEAD);
        assert_eq!(stored(&m, then)[0], y);
        assert_eq!(home(&m, y), Some(entry));
    }
}
