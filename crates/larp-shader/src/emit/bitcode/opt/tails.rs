//! [`TAILS`](super::TAILS) (on an AMD host by default): inside a loop, a join that a
//! branch's region is entered by from the side is copied into each block that
//! jumps to it.
//!
//! The console's compiler merges equal tails: two arms of a choice share their
//! last block while the third jumps past it. No nest of `if`s has that shape,
//! so AMD's compiler makes one by carrying which way was taken, and what only
//! one way computed, in registers; in a loop those stay live all the way
//! round. With a tail for each arm the choice nests as it is.
//!
//! Exact: every path runs the instructions it ran, in the same order and with
//! the same operands, and what is read further down is what its own path's
//! copy computed. Nothing whose result depends on which lanes run it together
//! is copied, and no loop's header, latch or exits change.
//!
//! The idea, and what it does to the title's programs on RDNA 2, are Edynu's
//! (larp-amd-rdna, GPL-3.0), read in larp-amd-21x9-custom's form of it.

use super::super::{Attr, MdDef, Module, Op, Term, TypeDef, V, for_each_operand, successors};
use super::{FxHashMap, map_operands};

/// A program grows by at most one part in this many. One whose joins would
/// take more (each copy can open the next) is left as it was: part of the way
/// is worse for the driver than none.
const GROWTH: usize = 8;

/// No block.
const NONE: usize = usize::MAX;

/// A join to copy.
struct Tail {
    block: usize,
    size: usize,
    /// The blocks that jump to it, each once.
    from: Vec<usize>,
}

/// Where a value is read.
enum Use {
    /// By this instruction of the block.
    Body(u32),
    /// By the block's branch.
    Branch,
    /// By this phi, on the edge from the block.
    Edge(u32),
}

/// The blocks' dominance, loops and post-dominators.
struct Shape {
    order: Vec<usize>,
    /// Per block: the blocks that branch to it, once per edge.
    preds: Vec<Vec<usize>>,
    /// Per block: when a walk of the dominator tree comes to it and leaves it.
    span: Vec<(usize, usize)>,
    header: Vec<bool>,
    latch: Vec<bool>,
    /// Per block: its innermost loop's header. Per header: the header of the loop round it.
    inner: Vec<usize>,
    outer: Vec<usize>,
    /// Per block: where all its ways to the end of the program first meet.
    meets: Vec<usize>,
}

impl Shape {
    fn dominates(&self, a: usize, b: usize) -> bool {
        self.span[a].0 <= self.span[b].0 && self.span[b].1 <= self.span[a].1
    }

    /// Whether block `x` is in the loop `header` heads.
    fn within(&self, x: usize, header: usize) -> bool {
        let mut at = self.inner[x];
        while at != NONE && at != header {
            at = self.outer[at];
        }
        at == header
    }
}

impl Module {
    /// [`TAILS`](super::TAILS). Returns how many joins were copied.
    pub(super) fn copy_tails(&mut self) -> usize {
        let mut limit = 0;
        let mut before = None;
        let mut copied = 0;
        loop {
            let (size, tails) = self.tails();
            if tails.is_empty() {
                return copied;
            }
            if before.is_none() {
                limit = size + size / GROWTH;
                before = Some((self.insts.clone(), self.blocks.clone()));
            }
            // The smallest that still fits.
            let Some(tail) = tails.iter().find(|t| size + t.size * (t.from.len() - 1) <= limit) else {
                if let Some((insts, blocks)) = before {
                    (self.insts, self.blocks) = (insts, blocks);
                }
                return 0;
            };
            self.copy_tail(tail);
            copied += 1;
        }
    }

    /// The blocks' [`Shape`]; `None` for a program with no loop, or with one
    /// that is entered in two places.
    fn shape(&self) -> Option<Shape> {
        let n = self.blocks.len();
        if n == 0 {
            return None;
        }
        let tree = self.dominator_tree();
        let mut span = vec![(0, 0); n];
        let mut clock = 0;
        let mut walk = vec![(0usize, false)];
        while let Some((b, done)) = walk.pop() {
            clock += 1;
            if done {
                span[b].1 = clock;
                continue;
            }
            span[b].0 = clock;
            walk.push((b, true));
            walk.extend(tree.children[b].iter().map(|&c| (c, false)));
        }
        let mut at = vec![NONE; n];
        for (k, &b) in tree.order.iter().enumerate() {
            at[b] = k;
        }
        let mut shape = Shape {
            meets: self.meets(&tree.order, &tree.preds),
            order: tree.order,
            preds: tree.preds,
            span,
            header: vec![false; n],
            latch: vec![false; n],
            inner: vec![NONE; n],
            outer: vec![NONE; n],
        };
        let mut latches = vec![Vec::new(); n];
        for &b in &shape.order {
            for &s in successors(self.blocks[b].term).iter() {
                if shape.dominates(s, b) {
                    shape.header[s] = true;
                    shape.latch[b] = true;
                    latches[s].push(b);
                } else if at[s] <= at[b] {
                    return None;
                }
            }
        }
        if !shape.header.contains(&true) {
            return None;
        }
        // Outer headers come first, so the last loop to claim a block is its innermost.
        let mut claimed = vec![NONE; n];
        for &h in &shape.order {
            if !shape.header[h] {
                continue;
            }
            shape.outer[h] = shape.inner[h];
            shape.inner[h] = h;
            claimed[h] = h;
            let mut stack = std::mem::take(&mut latches[h]);
            while let Some(b) = stack.pop() {
                if claimed[b] != h {
                    claimed[b] = h;
                    shape.inner[b] = h;
                    stack.extend(&shape.preds[b]);
                }
            }
        }
        Some(shape)
    }

    /// Per block: its immediate post-dominator; `blocks.len()` for the end of
    /// the program, [`NONE`] for a block no path leads from to the end.
    fn meets(&self, order: &[usize], preds: &[Vec<usize>]) -> Vec<usize> {
        let end = self.blocks.len();
        let ends: Vec<usize> =
            order.iter().copied().filter(|&b| successors(self.blocks[b].term).is_empty()).collect();
        let back = |b: usize| if b == end { &ends } else { &preds[b] };
        let mut seen = vec![false; end + 1];
        seen[end] = true;
        let mut post = Vec::new();
        let mut stack = vec![(end, 0)];
        while let Some(top) = stack.last_mut() {
            let (b, k) = *top;
            top.1 += 1;
            match back(b).get(k) {
                Some(&p) if !seen[p] => {
                    seen[p] = true;
                    stack.push((p, 0));
                }
                Some(_) => {}
                None => {
                    post.push(b);
                    stack.pop();
                }
            }
        }
        post.reverse();
        let mut at = vec![NONE; end + 1];
        for (k, &b) in post.iter().enumerate() {
            at[b] = k;
        }
        let mut meets = vec![NONE; end + 1];
        meets[end] = end;
        let mut changed = true;
        while changed {
            changed = false;
            for &b in &post[1..] {
                let next = successors(self.blocks[b].term);
                let next: &[usize] = if next.is_empty() { &[end] } else { &next };
                let mut new = NONE;
                for &s in next.iter().filter(|&&s| meets[s] != NONE) {
                    let mut other = s;
                    if new == NONE {
                        new = s;
                    }
                    while new != other {
                        while at[new] > at[other] {
                            new = meets[new];
                        }
                        while at[other] > at[new] {
                            other = meets[other];
                        }
                    }
                }
                if new != meets[b] {
                    meets[b] = new;
                    changed = true;
                }
            }
        }
        meets
    }

    /// How much the program holds, and the joins to copy, smallest first.
    fn tails(&self) -> (usize, Vec<Tail>) {
        let Some(shape) = self.shape() else { return (0, Vec::new()) };
        let size_of = |b: usize| self.blocks[b].phis.len() + self.blocks[b].body.len() + 1;
        let size = shape.order.iter().map(|&b| size_of(b)).sum();
        let found = self.entered_from_the_side(&shape);
        if found.is_empty() {
            return (size, Vec::new());
        }
        let fixed = self.values_that_cannot_join(&shape.order);
        let mut tails: Vec<Tail> = found
            .into_iter()
            .filter(|&b| !fixed[b] && !self.blocks[b].body.iter().any(|&i| self.runs_together(i)))
            .map(|block| {
                let mut from = shape.preds[block].clone();
                from.sort_unstable();
                from.dedup();
                Tail { block, size: size_of(block), from }
            })
            .collect();
        // (A stable sort: equal ones stay in the program's order.)
        tails.sort_by_key(|t| t.size);
        (size, tails)
    }

    /// The joins inside a loop that some branch's region holds (the blocks
    /// between the branch and where its ways meet) and that a block outside
    /// the region jumps to as well, in the program's order.
    fn entered_from_the_side(&self, shape: &Shape) -> Vec<usize> {
        let n = self.blocks.len();
        let next = |b: usize| successors(self.blocks[b].term);
        // `write` folds an empty latch into the one block before it, which is the latch then.
        let becomes_latch = |b: usize, s: usize| {
            let k = &self.blocks[s];
            shape.latch[s] && k.phis.is_empty() && k.body.is_empty() && shape.preds[s] == [b]
        };
        let movable = |b: usize| {
            let home = shape.inner[b];
            home != NONE
                && !shape.header[b]
                && !shape.latch[b]
                && next(b).iter().all(|&s| shape.within(s, home) && !becomes_latch(b, s))
                && shape.preds[b].iter().all(|&p| shape.inner[p] == home)
        };
        let mut region = vec![NONE; n];
        let mut found = vec![false; n];
        let (mut members, mut stack) = (Vec::new(), Vec::new());
        for &b in &shape.order {
            let Some(Term::CondBr(_, yes, no)) = self.blocks[b].term else { continue };
            let meet = shape.meets[b];
            if yes == no || shape.inner[b] == NONE || meet >= n || shape.inner[meet] != shape.inner[b] {
                continue;
            }
            members.clear();
            stack.extend([yes, no].into_iter().filter(|&s| !shape.dominates(s, b)));
            while let Some(x) = stack.pop() {
                if x == meet || x == b || region[x] == b {
                    continue;
                }
                region[x] = b;
                members.push(x);
                stack.extend(next(x).iter().copied().filter(|&s| !shape.dominates(s, x)));
            }
            for &x in &members {
                if !found[x] && shape.preds[x].iter().any(|&p| p != b && region[p] != b) {
                    found[x] = movable(x);
                }
            }
        }
        shape.order.iter().copied().filter(|&b| found[b]).collect()
    }

    /// Per block: whether something reads a value of its that the block's
    /// copies could not give it: one that is no number (DXIL has no phi of a
    /// handle), one the metadata names, or one of a phi's own block.
    fn values_that_cannot_join(&self, order: &[usize]) -> Vec<bool> {
        let mut home = vec![NONE; self.insts.len()];
        for &b in order {
            for &i in self.blocks[b].phis.iter().chain(&self.blocks[b].body) {
                home[i as usize] = b;
            }
        }
        let home_of = |v: V| match v {
            V::Inst(i) => home[i as usize],
            _ => NONE,
        };
        let number = |v: V| {
            matches!(
                self.types[self.type_of(v).0 as usize],
                TypeDef::Int(_) | TypeDef::Half | TypeDef::Float | TypeDef::Double
            )
        };
        let mut fixed = vec![false; self.blocks.len()];
        for &b in order {
            let block = &self.blocks[b];
            let mut read = |v: V| {
                let h = home_of(v);
                if h != NONE && h != b && !number(v) {
                    fixed[h] = true;
                }
            };
            block.body.iter().for_each(|&i| for_each_operand(&self.insts[i as usize].op, &mut read));
            if let Some(Term::CondBr(c, ..)) = block.term {
                read(c);
            }
            for &p in &block.phis {
                let Op::Phi(incoming) = &self.insts[p as usize].op else { continue };
                for &(v, from) in incoming {
                    let h = home_of(v);
                    if h != NONE && (h == b || (h != from && !number(v))) {
                        fixed[h] = true;
                    }
                }
            }
        }
        for md in &self.mds {
            if let MdDef::Value(_, v) = md
                && home_of(*v) != NONE
            {
                fixed[home_of(*v)] = true;
            }
        }
        fixed
    }

    /// Whether the lanes of every path to instruction `i` must run it
    /// together: a wave or quad operation, a derivative or a sample that takes
    /// one, a barrier, and a mesh program's calls that are made once.
    fn runs_together(&self, i: u32) -> bool {
        let Op::Call(f, args) = &self.insts[i as usize].op else { return false };
        let func = &self.funcs[*f as usize];
        let Some(name) = func.name.strip_prefix("dx.op.") else { return true };
        if func.attr == Some(Attr::NoDuplicate)
            || ["wave", "quad", "deriv", "barrier", "calculateLOD"].iter().any(|p| name.starts_with(p))
        {
            return true;
        }
        // DXIL's opcodes: Sample, SampleBias, SampleCmp, Barrier, CalculateLOD,
        // Deriv*, Wave* and Quad*, SetMeshOutputCounts, DispatchMesh,
        // WriteSamplerFeedback(Bias), QuadVote, Barrier*, SampleCmpBias.
        args.first().and_then(|&a| self.int_value(a)).is_none_or(|op| {
            matches!(op, 60 | 61 | 64 | 80 | 81 | 83..=86 | 110..=123 | 135 | 136 | 165..=168 | 173..=175 | 222 | 244..=246 | 255)
        })
    }

    /// Gives each block of `tail.from` its own copy of `tail.block`, which
    /// nothing reaches then.
    fn copy_tail(&mut self, tail: &Tail) {
        let b = tail.block;
        let block = std::mem::take(&mut self.blocks[b]);
        let term = block.term;
        self.blocks[b].term = term;
        let given = |values: &FxHashMap<u32, V>, v: V| match v {
            V::Inst(i) => values.get(&i).copied().unwrap_or(v),
            _ => v,
        };
        // Each copy's block, and what the join's values are in it.
        let mut copies: FxHashMap<usize, FxHashMap<u32, V>> = FxHashMap::default();
        let mut places = Vec::with_capacity(tail.from.len());
        for &p in &tail.from {
            let mut values: FxHashMap<u32, V> = FxHashMap::default();
            for &phi in &block.phis {
                if let Op::Phi(incoming) = &self.insts[phi as usize].op
                    && let Some(&(v, _)) = incoming.iter().find(|&&(_, from)| from == p)
                {
                    values.insert(phi, v);
                }
            }
            let place = match self.blocks[p].term {
                Some(Term::CondBr(c, yes, no)) => {
                    let place = self.new_block();
                    let to = |x: usize| if x == b { place } else { x };
                    self.blocks[p].term = Some(Term::CondBr(c, to(yes), to(no)));
                    place
                }
                _ => p,
            };
            for &i in &block.body {
                let mut inst = self.insts[i as usize].clone();
                map_operands(&mut inst.op, |v| given(&values, v));
                let copy = self.insts.len() as u32;
                self.insts.push(inst);
                self.blocks[place].body.push(copy);
                values.insert(i, V::Inst(copy));
            }
            self.blocks[place].term = match term {
                Some(Term::CondBr(c, yes, no)) => Some(Term::CondBr(given(&values, c), yes, no)),
                other => other,
            };
            copies.insert(place, values);
            places.push(place);
        }
        // What the next blocks' phis took from the join they take from each copy.
        let mut next = successors(term).to_vec();
        next.dedup();
        for s in next {
            for phi in self.blocks[s].phis.clone() {
                let Op::Phi(incoming) = &mut self.insts[phi as usize].op else { continue };
                let (ours, mut others): (Vec<_>, Vec<_>) = incoming.iter().copied().partition(|&(_, from)| from == b);
                for &(v, _) in &ours {
                    others.extend(places.iter().map(|&place| (given(&copies[&place], v), place)));
                }
                *incoming = others;
            }
        }
        let old: Vec<u32> = block.phis.iter().chain(&block.body).copied().collect();
        self.read_from_copies(&old, &copies);
    }

    /// The reads of `old` (the values of a join that `copies` replace) read
    /// what the copy on their path made: one copy's value where only that one
    /// leads to the read, else a phi where the copies' ways meet.
    fn read_from_copies(&mut self, old: &[u32], copies: &FxHashMap<usize, FxHashMap<u32, V>>) {
        let tree = self.dominator_tree();
        let mut uses: FxHashMap<u32, Vec<(usize, Use)>> = old.iter().map(|&i| (i, Vec::new())).collect();
        for &b in &tree.order {
            let mut read = |v: V, at: usize, by: Use| {
                if let V::Inst(i) = v
                    && let Some(list) = uses.get_mut(&i)
                {
                    list.push((at, by));
                }
            };
            for &p in &self.blocks[b].phis {
                if let Op::Phi(incoming) = &self.insts[p as usize].op {
                    incoming.iter().for_each(|&(v, from)| read(v, from, Use::Edge(p)));
                }
            }
            for &i in &self.blocks[b].body {
                for_each_operand(&self.insts[i as usize].op, |v| read(v, b, Use::Body(i)));
            }
            if let Some(Term::CondBr(c, ..)) = self.blocks[b].term {
                read(c, b, Use::Branch);
            }
        }
        for &i in old {
            let uses = &uses[&i];
            if uses.is_empty() {
                continue;
            }
            let ty = self.insts[i as usize].ty;
            // Back from each read: the blocks whose start needs the value, up
            // to the copies; with more than one way in, a phi.
            let mut asked: FxHashMap<usize, Option<V>> = FxHashMap::default();
            let mut joins = Vec::new();
            let mut stack: Vec<usize> = uses.iter().map(|u| u.0).filter(|b| !copies.contains_key(b)).collect();
            while let Some(b) = stack.pop() {
                if asked.contains_key(&b) {
                    continue;
                }
                let mut from = tree.preds[b].clone();
                from.sort_unstable();
                from.dedup();
                stack.extend(from.iter().copied().filter(|p| !copies.contains_key(p)));
                let phi = (from.len() > 1).then(|| self.phi(b, ty));
                asked.insert(b, phi);
                if let Some(phi) = phi {
                    joins.push((b, phi, from));
                }
            }
            // The value at the end of `b`. The join dominated every read of
            // it, so the way back never comes to the entry.
            let value = |mut b: usize| loop {
                if let Some(values) = copies.get(&b) {
                    break values[&i];
                }
                if let Some(Some(phi)) = asked.get(&b) {
                    break *phi;
                }
                b = tree.preds[b][0];
            };
            for (_, phi, from) in &joins {
                self.set_phi(*phi, from.iter().map(|&p| (value(p), p)).collect());
            }
            // A phi of one value (round a loop the copies lie before) is that value.
            let mut stands: FxHashMap<V, V> = FxHashMap::default();
            let settle = |stands: &FxHashMap<V, V>, mut v: V| {
                while let Some(&next) = stands.get(&v) {
                    v = next;
                }
                v
            };
            loop {
                let before = stands.len();
                for &(_, phi, _) in &joins {
                    let V::Inst(p) = phi else { continue };
                    let Op::Phi(incoming) = &self.insts[p as usize].op else { continue };
                    if stands.contains_key(&phi) {
                        continue;
                    }
                    let mut others = incoming.iter().map(|&(v, _)| settle(&stands, v)).filter(|&v| v != phi);
                    if let Some(first) = others.next()
                        && others.all(|v| v == first)
                    {
                        stands.insert(phi, first);
                    }
                }
                if stands.len() == before {
                    break;
                }
            }
            for &(b, phi, _) in &joins {
                let V::Inst(p) = phi else { continue };
                if stands.contains_key(&phi) {
                    self.blocks[b].phis.retain(|&x| x != p);
                } else {
                    map_operands(&mut self.insts[p as usize].op, |v| settle(&stands, v));
                }
            }
            for (b, by) in uses {
                let new = settle(&stands, value(*b));
                let swap = |v: V| if v == V::Inst(i) { new } else { v };
                match by {
                    Use::Body(reader) => map_operands(&mut self.insts[*reader as usize].op, swap),
                    Use::Branch => {
                        if let Some(Term::CondBr(c, ..)) = &mut self.blocks[*b].term {
                            *c = swap(*c);
                        }
                    }
                    Use::Edge(phi) => {
                        if let Op::Phi(incoming) = &mut self.insts[*phi as usize].op {
                            incoming.iter_mut().filter(|(_, from)| from == b).for_each(|(v, _)| *v = swap(*v));
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::{Attr, Bin, Module, Op, Term, V, pred, successors};
    use super::FxHashMap;

    /// What a program says to its sink, run block by block for one lane whose
    /// inputs are the bits of `x`.
    fn run(m: &Module, x: i64) -> Vec<i64> {
        let mut values: FxHashMap<u32, i64> = FxHashMap::default();
        let (mut at, mut from, mut said) = (0, usize::MAX, Vec::new());
        for _ in 0..1000 {
            let get = |values: &FxHashMap<u32, i64>, v: V| match v {
                V::Inst(i) => values[&i],
                v => m.int_value(v).expect("a number"),
            };
            let block = &m.blocks[at];
            let joined: Vec<(u32, i64)> = block
                .phis
                .iter()
                .map(|&p| {
                    let Op::Phi(incoming) = &m.insts[p as usize].op else { panic!() };
                    let mut given = incoming.iter().filter(|&&(_, b)| b == from);
                    let v = given.next().expect("an entry for the edge").0;
                    assert!(given.next().is_none(), "one entry for each edge");
                    (p, get(&values, v))
                })
                .collect();
            values.extend(joined);
            for &i in &block.body {
                let v = match &m.insts[i as usize].op {
                    Op::Bin(Bin::Add, a, b) => get(&values, *a) + get(&values, *b),
                    Op::Cmp(_, a, b) => i64::from(get(&values, *a) == get(&values, *b)),
                    Op::Call(f, args) if m.funcs[*f as usize].name.contains("threadId") => {
                        x >> get(&values, args[1]) & 1
                    }
                    Op::Call(_, args) => {
                        said.push(get(&values, args[1]));
                        0
                    }
                    _ => panic!("an operation the test does not make"),
                };
                values.insert(i, v);
            }
            from = at;
            at = match block.term {
                Some(Term::Br(b)) => b,
                Some(Term::CondBr(c, yes, no)) => {
                    if get(&values, c) != 0 {
                        yes
                    } else {
                        no
                    }
                }
                _ => return said,
            };
        }
        panic!("the program does not end")
    }

    /// Three turns of a loop with a choice of three: two arms share their
    /// last block (`shared`), the third jumps past it. A block below `shared`
    /// reads what it computed. `call`: the operation `shared` also makes.
    fn shared_tail(call: Option<(&str, u32, Attr)>) -> (Module, usize) {
        let mut m = Module::default();
        let i32t = m.int(32);
        let void = m.void();
        let fty = m.func_ty(i32t, vec![i32t, i32t]);
        let read = m.function("dx.op.threadId.i32", fty, Some(Attr::ReadNone), false);
        let sty = m.func_ty(void, vec![i32t, i32t]);
        let sink = m.function("dx.op.sink", sty, Some(Attr::NoUnwind), false);
        let [entry, head, first, second, shared, below, past, meet, latch, end] = std::array::from_fn(|_| m.new_block());
        let k = |m: &mut Module, v: u32| m.i32(v);
        let (zero, one, three, op) = (k(&mut m, 0), k(&mut m, 1), k(&mut m, 3), k(&mut m, 93));
        let bit = |m: &mut Module, b: usize, at: V| {
            let v = m.call(b, read, vec![op, at]);
            m.cmp(b, pred::EQ, v, one)
        };
        m.terminate(entry, Term::Br(head));
        let turn = m.phi(head, i32t);
        let c = bit(&mut m, head, turn);
        m.terminate(head, Term::CondBr(c, first, second));
        m.terminate(first, Term::Br(shared));
        let at = m.bin(second, Bin::Add, turn, three);
        let c = bit(&mut m, second, at);
        m.terminate(second, Term::CondBr(c, shared, past));
        let (ten, twenty) = (k(&mut m, 10), k(&mut m, 20));
        let from = m.phi(shared, i32t);
        m.set_phi(from, vec![(ten, first), (twenty, second)]);
        let sum = m.bin(shared, Bin::Add, from, turn);
        if let Some((name, opcode, attr)) = call {
            let f = m.function(name, sty, Some(attr), false);
            let opcode = k(&mut m, opcode);
            m.call(shared, f, vec![opcode, sum]);
        }
        let six = k(&mut m, 6);
        let at = m.bin(shared, Bin::Add, turn, six);
        let c = bit(&mut m, shared, at);
        m.terminate(shared, Term::CondBr(c, below, meet));
        m.call(below, sink, vec![op, sum]);
        m.terminate(below, Term::Br(meet));
        let hundred = k(&mut m, 100);
        m.call(past, sink, vec![op, hundred]);
        m.terminate(past, Term::Br(meet));
        let last = m.phi(meet, i32t);
        m.set_phi(last, vec![(sum, shared), (from, below), (zero, past)]);
        m.call(meet, sink, vec![op, last]);
        m.terminate(meet, Term::Br(latch));
        let on = m.bin(latch, Bin::Add, turn, one);
        let c = m.cmp(latch, pred::EQ, on, three);
        m.terminate(latch, Term::CondBr(c, end, head));
        m.set_phi(turn, vec![(zero, entry), (on, latch)]);
        m.terminate(end, Term::Ret);
        (m, shared)
    }

    fn ways_in(m: &Module, b: usize) -> usize {
        let reached = m.reached();
        (0..m.blocks.len()).filter(|&p| reached[p] && successors(m.blocks[p].term).contains(&b)).count()
    }

    /// `shared_tail` is small: room to copy needs more program round it.
    fn padded(mut m: Module) -> Module {
        let one = m.i32(1);
        for _ in 0..200 {
            m.bin(0, Bin::Add, one, one);
        }
        m
    }

    #[test]
    fn a_shared_tail_is_copied_and_every_path_says_the_same() {
        let (m, shared) = shared_tail(None);
        let mut m = padded(m);
        let before: Vec<_> = (0..512).map(|x| run(&m, x)).collect();
        assert_eq!(ways_in(&m, shared), 2);
        assert!(m.copy_tails() > 0);
        assert_eq!(ways_in(&m, shared), 0);
        let after: Vec<_> = (0..512).map(|x| run(&m, x)).collect();
        assert_eq!(before, after);
        assert_eq!(m.copy_tails(), 0, "nothing is left to copy");
    }

    #[test]
    fn a_program_the_copies_would_bloat_is_left_as_it_was() {
        let (mut m, shared) = shared_tail(None);
        let (insts, blocks) = (m.insts.len(), m.blocks.len());
        assert_eq!(m.copy_tails(), 0);
        assert_eq!((m.insts.len(), m.blocks.len(), ways_in(&m, shared)), (insts, blocks, 2));
    }

    #[test]
    fn what_lanes_do_together_is_not_copied() {
        for (name, opcode, attr) in [
            ("dx.op.waveActiveOp.i32", 119, Attr::NoUnwind),
            ("dx.op.barrier", 80, Attr::NoDuplicate),
            ("dx.op.sample.f32", 60, Attr::ReadOnly),
        ] {
            let (m, shared) = shared_tail(Some((name, opcode, attr)));
            let mut m = padded(m);
            m.copy_tails();
            assert_eq!(ways_in(&m, shared), 2, "{name}");
        }
        // A plain store is a lane's own.
        let (m, shared) = shared_tail(Some(("dx.op.bufferStore.i32", 69, Attr::NoUnwind)));
        let mut m = padded(m);
        let before: Vec<_> = (0..512).map(|x| run(&m, x)).collect();
        assert!(m.copy_tails() > 0);
        assert_eq!(ways_in(&m, shared), 0);
        assert_eq!(before, (0..512).map(|x| run(&m, x)).collect::<Vec<_>>());
    }
}
