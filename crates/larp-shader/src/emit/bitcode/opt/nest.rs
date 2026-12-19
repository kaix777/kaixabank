//! [`NEST`](super::NEST): a join many blocks jump to from different depths is
//! reached through small joins, one for each depth.
//!
//! The console's code leaves a loop's turn ("this light does not matter:
//! the next one") from wherever it finds out, so one join gets an edge from
//! each test. AMD's compiler rebuilds nested control flow from ours, and
//! tells such joins apart by carrying a block's number in a register that
//! every arm reads back. Here the edges are gathered along the dominator
//! tree: those from below a block meet first, and that block's own edge joins
//! them one level up, as `if (a) { if (b) { .. } }` would have them.
//!
//! Exact: the new blocks hold nothing but phis and a jump. A phi in one
//! takes values the edges into it carried to the join before, and where they
//! all carried one value it goes on as it is (a value that dominates every
//! block of a group dominates the group's join). What leaves a loop that the
//! join lies outside of is gathered in one block for the whole loop, so no
//! loop gets more exit blocks than it had (`Module::skip_empty_edges` says
//! what several cost). A join's back edges are left alone.

use super::super::{Module, Op, Term, V};
use super::Tree;

/// Joins with fewer forward edges than this are left as they are.
const FEWEST: usize = 100;

/// The edges from the blocks below one dominator-tree node: the node's own
/// edge, then what each child's subtree comes down to.
struct Gather<'a> {
    tree: &'a Tree,
    /// Per block: whether it, or a block it dominates, has an edge to gather.
    below: Vec<bool>,
    /// Per block: whether it has one itself.
    own: Vec<bool>,
    /// Per block: the header of the outermost loop round it that the join lies outside of.
    leaves: Vec<usize>,
}

impl Module {
    /// [`NEST`](super::NEST). Returns whether a join was changed.
    pub(super) fn nest_joins(&mut self) -> bool {
        self.nest_joins_from(FEWEST)
    }

    /// [`Self::nest_joins`] for joins of `fewest` forward edges and more.
    fn nest_joins_from(&mut self, fewest: usize) -> bool {
        if self.blocks.is_empty() {
            return false;
        }
        let tree = self.dominator_tree();
        let n = self.blocks.len();
        let mut number = vec![usize::MAX; n];
        for (k, &b) in tree.order.iter().enumerate() {
            number[b] = k;
        }
        let dominates = |a: usize, mut b: usize| {
            while number[b] > number[a] {
                b = tree.idom[b];
            }
            a == b
        };
        // The natural loops: (header, its blocks).
        let mut loops: Vec<(usize, Vec<bool>)> = Vec::new();
        for &h in &tree.order {
            let mut stack: Vec<usize> = tree.preds[h].iter().copied().filter(|&p| dominates(h, p)).collect();
            if stack.is_empty() {
                continue;
            }
            let mut within = vec![false; n];
            within[h] = true;
            while let Some(b) = stack.pop() {
                if !within[b] {
                    within[b] = true;
                    stack.extend(&tree.preds[b]);
                }
            }
            loops.push((h, within));
        }

        let mut changed = false;
        for &join in &tree.order {
            let mut from: Vec<usize> = tree.preds[join].iter().copied().filter(|&p| !dominates(join, p)).collect();
            from.sort_unstable();
            // (A block both of whose sides go to the join has one entry in its phis.)
            if from.len() < fewest || from.windows(2).any(|w| w[0] == w[1]) {
                continue;
            }
            let root = tree.idom[join];
            let mut gather =
                Gather { tree: &tree, below: vec![false; n], own: vec![false; n], leaves: vec![usize::MAX; n] };
            for &p in &from {
                gather.own[p] = true;
                let mut b = p;
                while !gather.below[b] {
                    gather.below[b] = true;
                    if b == root {
                        break;
                    }
                    b = tree.idom[b];
                }
                // Headers come in order: the first that holds the edge is the outermost.
                if let Some(&(h, _)) = loops.iter().find(|(_, within)| within[p] && !within[join]) {
                    gather.leaves[p] = h;
                }
            }
            let before = self.blocks.len();
            let groups = self.groups(&gather, root);
            // (What is left goes to the join itself; its phis name the groups' joins now.)
            for (block, edges) in groups.joins {
                self.funnel(block, &edges, join);
            }
            changed |= self.blocks.len() != before;
        }
        changed
    }

    /// The joins to make below `root`, inner ones first.
    fn groups(&mut self, g: &Gather, root: usize) -> Groups {
        let mut out = Groups { joins: Vec::new() };
        // Children before their parents, with no recursion (a chain of tests is as deep as it is long).
        let mut walk = vec![root];
        let mut k = 0;
        while k < walk.len() {
            let b = walk[k];
            walk.extend(g.tree.children[b].iter().copied().filter(|&c| g.below[c]));
            k += 1;
        }
        let mut found: Vec<Vec<usize>> = vec![Vec::new(); g.tree.children.len()];
        // Edges that leave a loop wait at its header.
        for b in 0..g.own.len() {
            if g.own[b] && g.leaves[b] != usize::MAX {
                found[g.leaves[b]].push(b);
            }
        }
        for &b in walk.iter().rev() {
            let mut edges = std::mem::take(&mut found[b]);
            // What left the loop `b` heads is one edge from here on.
            if g.own[b] && g.leaves[b] == usize::MAX {
                edges.push(b);
            }
            if b == root {
                break;
            }
            let one = match edges[..] {
                [] => continue,
                [e] => e,
                _ => {
                    let block = self.new_block();
                    out.joins.push((block, edges));
                    block
                }
            };
            found[g.tree.idom[b]].push(one);
        }
        out
    }

    /// `block` takes the edges that went from each of `edges` to `join`, and goes on to it.
    fn funnel(&mut self, block: usize, edges: &[usize], join: usize) {
        let to = |x: usize| if x == join { block } else { x };
        for &p in edges {
            self.blocks[p].term = match self.blocks[p].term {
                Some(Term::Br(x)) => Some(Term::Br(to(x))),
                Some(Term::CondBr(c, x, y)) => Some(Term::CondBr(c, to(x), to(y))),
                other => other,
            };
        }
        self.terminate(block, Term::Br(join));
        for phi in self.blocks[join].phis.clone() {
            let Op::Phi(incoming) = &mut self.insts[phi as usize].op else { continue };
            let mut taken = Vec::with_capacity(edges.len());
            incoming.retain(|&(v, p)| {
                let ours = edges.contains(&p);
                if ours {
                    taken.push((v, p));
                }
                !ours
            });
            let Some(&(first, _)) = taken.first() else { continue };
            let v = if taken.iter().all(|&(v, _)| v == first) {
                first
            } else {
                let ty = self.insts[phi as usize].ty;
                let v: V = self.phi(block, ty);
                self.set_phi(v, taken);
                v
            };
            if let Op::Phi(incoming) = &mut self.insts[phi as usize].op {
                incoming.push((v, block));
            }
        }
    }
}

struct Groups {
    joins: Vec<(usize, Vec<usize>)>,
}

#[cfg(test)]
mod tests {
    use super::super::super::{Attr, Module, Op, Term, V, pred, successors};

    /// `len` tests one below the other, each leaving for one join with its own number (or
    /// with the same one); in a loop of their own with `looped`, the join outside it.
    fn chain(len: usize, same: bool, looped: bool) -> (Module, usize) {
        let mut m = Module::default();
        let i32t = m.int(32);
        let void = m.void();
        let fty = m.func_ty(i32t, vec![i32t, i32t]);
        let read = m.function("dx.op.threadId.i32", fty, Some(Attr::ReadNone), false);
        let sty = m.func_ty(void, vec![i32t, i32t]);
        let sink = m.function("dx.op.sink", sty, Some(Attr::NoUnwind), false);
        let entry = m.new_block();
        let join = m.new_block();
        let k93 = m.i32(93);
        let x = m.call(entry, read, vec![k93, k93]);
        let tests: Vec<usize> = (0..len).map(|_| m.new_block()).collect();
        m.terminate(entry, Term::Br(tests[0]));
        let end = m.new_block();
        let mut inc = Vec::new();
        for (k, &b) in tests.iter().enumerate() {
            let kth = m.i32(k as u32);
            let c = m.cmp(b, pred::EQ, x, kth);
            m.terminate(b, Term::CondBr(c, join, tests.get(k + 1).copied().unwrap_or(end)));
            inc.push((if same { k93 } else { kth }, b));
        }
        if looped {
            let k7 = m.i32(7);
            let c = m.cmp(end, pred::EQ, x, k7);
            m.terminate(end, Term::CondBr(c, join, tests[0]));
        } else {
            m.terminate(end, Term::Br(join));
        }
        inc.push((k93, end));
        let p = m.phi(join, i32t);
        m.set_phi(p, inc);
        m.call(join, sink, vec![k93, p]);
        m.terminate(join, Term::Ret);
        (m, join)
    }

    /// What the join gets from test `k` (`None`: from the last block), by following the edges.
    fn arrives(m: &Module, join: usize, k: Option<usize>, len: usize) -> V {
        let first = 2;
        let mut at = first + k.unwrap_or(len);
        let mut value = None;
        // Out of the test on its first side, the last block on its way out.
        let mut next = successors(m.blocks[at].term)[0];
        loop {
            for &p in &m.blocks[next].phis {
                let Op::Phi(inc) = &m.insts[p as usize].op else { panic!() };
                let v = inc.iter().find(|&&(_, from)| from == at).expect("an entry for the edge").0;
                value = Some(match v {
                    V::Inst(i) if matches!(m.insts[i as usize].op, Op::Phi(_)) => value.expect("a value on the way"),
                    v => v,
                });
            }
            if next == join {
                return value.expect("a value");
            }
            at = next;
            next = successors(m.blocks[at].term)[0];
        }
    }

    fn ways_in(m: &Module, b: usize) -> usize {
        let reached = m.reached();
        (0..m.blocks.len()).filter(|&p| reached[p] && successors(m.blocks[p].term).contains(&b)).count()
    }

    #[test]
    fn a_chain_of_tests_meets_two_by_two_and_brings_the_same_values() {
        let (len, (mut m, join)) = (6, chain(6, false, false));
        let before: Vec<V> = (0..len).map(Some).chain([None]).map(|k| arrives(&m, join, k, len)).collect();
        assert!(m.nest_joins_from(4));
        assert!((0..m.blocks.len()).all(|b| ways_in(&m, b) <= 2));
        let after: Vec<V> = (0..len).map(Some).chain([None]).map(|k| arrives(&m, join, k, len)).collect();
        assert_eq!(before, after);
    }

    #[test]
    fn one_value_needs_no_phi_on_the_way() {
        let (mut m, join) = chain(6, true, false);
        assert!(m.nest_joins_from(4));
        let phis: usize = m.blocks.iter().map(|b| b.phis.len()).sum();
        assert_eq!((phis, m.blocks[join].phis.len()), (1, 1));
    }

    #[test]
    fn a_loop_keeps_its_one_exit_block() {
        let (mut m, join) = chain(6, false, true);
        m.nest_joins_from(4);
        // Every way out of the loop goes to one block.
        let outs: std::collections::BTreeSet<usize> = (2..9)
            .flat_map(|b| successors(m.blocks[b].term).to_vec())
            .filter(|&s| !(2..9).contains(&s))
            .collect();
        assert_eq!(outs.len(), 1, "{outs:?}");
        let _ = join;
    }

    #[test]
    fn a_small_join_is_left_alone() {
        let (mut m, _) = chain(2, false, false);
        assert!(!m.nest_joins_from(4));
    }
}
