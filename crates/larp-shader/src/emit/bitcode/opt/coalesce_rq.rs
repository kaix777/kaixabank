//! Reuses a single `allocateRayQuery` handle across sequential (non-overlapping)
//! `TraceRayInline` sites sharing the same `constRayFlags`, cutting multi-query
//! RT shaders from 5–8 live handles down to 1–3 without changing semantics.
//!
//! Ported from `mothercore-main` (`coalesce_ray_queries`).

use super::super::{FxHashMap, Module, Op, Term, V, for_each_operand, map_operands};

impl Module {
    pub(super) fn coalesce_ray_queries(&mut self) -> bool {
        if self.blocks.is_empty() {
            return false;
        }
        let tree = self.dominator_tree();
        let nb = self.blocks.len();

        let mut handles: Vec<(u32, V)> = Vec::new();
        for &inst_id in &self.blocks[0].body {
            if let Op::Call(f, ref args) = self.insts[inst_id as usize].op
                && self.funcs[f as usize].name == "dx.op.allocateRayQuery"
                && let Some(&flags_v) = args.get(1)
            {
                handles.push((inst_id, flags_v));
            }
        }
        if handles.len() <= 1 {
            return false;
        }
        let nh = handles.len();
        let mut id_to_idx: FxHashMap<u32, usize> = FxHashMap::default();
        for (idx, &(inst_id, _)) in handles.iter().enumerate() {
            id_to_idx.insert(inst_id, idx);
        }

        let mut pinned = vec![false; nh];
        let mut trace_in = vec![vec![false; nb]; nh];
        let mut upward_use = vec![vec![false; nb]; nh];
        let mut first_pos = vec![vec![usize::MAX; nb]; nh];
        let mut last_pos = vec![vec![0usize; nb]; nh];
        let mut touched = vec![vec![false; nb]; nh];

        for &b in &tree.order {
            for &phi_id in &self.blocks[b].phis {
                for_each_operand(&self.insts[phi_id as usize].op, |v| {
                    if let V::Inst(hid) = v
                        && let Some(&h) = id_to_idx.get(&hid)
                    {
                        pinned[h] = true;
                    }
                });
            }
            for (pos, &inst_id) in self.blocks[b].body.iter().enumerate() {
                if id_to_idx.contains_key(&inst_id) {
                    continue;
                }
                let op = &self.insts[inst_id as usize].op;
                if let Op::Call(f, args) = op {
                    let fname = self.funcs[*f as usize].name.as_str();
                    if fname == "dx.op.rayQuery_TraceRayInline"
                        && let Some(&V::Inst(hid)) = args.get(1)
                        && let Some(&h) = id_to_idx.get(&hid)
                    {
                        trace_in[h][b] = true;
                        if !touched[h][b] {
                            first_pos[h][b] = pos;
                            touched[h][b] = true;
                        }
                        last_pos[h][b] = pos;
                        continue;
                    }
                    let is_rq_op = fname.starts_with("dx.op.rayQuery_");
                    for &arg in args {
                        if let V::Inst(hid) = arg
                            && let Some(&h) = id_to_idx.get(&hid)
                        {
                            if !is_rq_op {
                                pinned[h] = true;
                            }
                            if !trace_in[h][b] {
                                upward_use[h][b] = true;
                            }
                            if !touched[h][b] {
                                first_pos[h][b] = pos;
                                touched[h][b] = true;
                            }
                            last_pos[h][b] = pos;
                        }
                    }
                } else {
                    for_each_operand(op, |v| {
                        if let V::Inst(hid) = v
                            && let Some(&h) = id_to_idx.get(&hid)
                        {
                            pinned[h] = true;
                        }
                    });
                }
            }
        }

        let mut succs: Vec<Vec<usize>> = vec![Vec::new(); nb];
        for &b in &tree.order {
            match self.blocks[b].term {
                Some(Term::Br(t)) => succs[b].push(t),
                Some(Term::CondBr(_, t, f)) => {
                    succs[b].push(t);
                    if f != t {
                        succs[b].push(f);
                    }
                }
                Some(Term::Ret) | None => {}
            }
        }

        let mut live_in = vec![vec![false; nb]; nh];
        let mut live_out = vec![vec![false; nb]; nh];
        for h in 0..nh {
            if pinned[h] {
                continue;
            }
            loop {
                let mut changed = false;
                for &b in tree.order.iter().rev() {
                    let out = succs[b].iter().any(|&s| live_in[h][s]);
                    let inn = upward_use[h][b] || (out && !trace_in[h][b]);
                    if out != live_out[h][b] || inn != live_in[h][b] {
                        live_out[h][b] = out;
                        live_in[h][b] = inn;
                        changed = true;
                    }
                }
                if !changed {
                    break;
                }
            }
        }

        let interferes = |a: usize, b: usize| -> bool {
            for &blk in &tree.order {
                let a_active = live_in[a][blk] || live_out[a][blk] || touched[a][blk];
                let b_active = live_in[b][blk] || live_out[b][blk] || touched[b][blk];
                if !a_active || !b_active {
                    continue;
                }
                let blen = self.blocks[blk].body.len();
                let a_lo = if live_in[a][blk] { 0 } else { first_pos[a][blk] };
                let a_hi = if live_out[a][blk] { blen } else { last_pos[a][blk] };
                let b_lo = if live_in[b][blk] { 0 } else { first_pos[b][blk] };
                let b_hi = if live_out[b][blk] { blen } else { last_pos[b][blk] };
                if a_lo <= b_hi && b_lo <= a_hi {
                    return true;
                }
            }
            false
        };

        let mut groups: Vec<(V, Vec<usize>)> = Vec::new();
        let mut repl: FxHashMap<u32, V> = FxHashMap::default();
        for h in 0..nh {
            if pinned[h] {
                continue;
            }
            let flags = handles[h].1;
            let mut placed = false;
            for (gflags, members) in &mut groups {
                if *gflags == flags && !members.iter().any(|&m| interferes(m, h)) {
                    let rep_id = handles[members[0]].0;
                    repl.insert(handles[h].0, V::Inst(rep_id));
                    members.push(h);
                    placed = true;
                    break;
                }
            }
            if !placed {
                groups.push((flags, vec![h]));
            }
        }
        if repl.is_empty() {
            return false;
        }

        for &b in &tree.order {
            for &inst_id in &self.blocks[b].body {
                map_operands(&mut self.insts[inst_id as usize].op, |v| {
                    if let V::Inst(id) = *v
                        && let Some(&r) = repl.get(&id)
                    {
                        *v = r;
                    }
                });
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::{Attr, Module, Op, Term, V};

    #[test]
    fn coalesces_sequential_ray_queries_and_preserves_overlapping() {
        let mut m = Module::default();
        let void = m.void();
        let i1t = m.int(1);
        let i32t = m.int(32);
        let b0 = m.new_block();

        let alloc_ty = m.func_ty(i32t, vec![i32t, i32t]);
        m.ptr(alloc_ty);
        let f_alloc = m.function("dx.op.allocateRayQuery", alloc_ty, Some(Attr::NoUnwind), false);

        let trace_ty = m.func_ty(void, vec![i32t, i32t]);
        m.ptr(trace_ty);
        let f_trace =
            m.function("dx.op.rayQuery_TraceRayInline", trace_ty, Some(Attr::NoUnwind), false);

        let proc_ty = m.func_ty(i1t, vec![i32t, i32t]);
        m.ptr(proc_ty);
        let f_proc = m.function("dx.op.rayQuery_Proceed", proc_ty, Some(Attr::NoUnwind), false);

        let op_alloc = m.i32(178);
        let op_trace = m.i32(179);
        let op_proc = m.i32(180);
        let flags = m.i32(0x101);

        // Two sequential queries with identical flags + a third overlapping the second.
        let q0 = m.call(b0, f_alloc, vec![op_alloc, flags]);
        let q1 = m.call(b0, f_alloc, vec![op_alloc, flags]);
        let q2 = m.call(b0, f_alloc, vec![op_alloc, flags]);

        m.call(b0, f_trace, vec![op_trace, q0]);
        let _p0 = m.call(b0, f_proc, vec![op_proc, q0]);

        m.call(b0, f_trace, vec![op_trace, q1]);
        m.call(b0, f_trace, vec![op_trace, q2]);
        let _p1 = m.call(b0, f_proc, vec![op_proc, q1]);
        let _p2 = m.call(b0, f_proc, vec![op_proc, q2]);
        m.terminate(b0, Term::Ret);

        assert!(m.coalesce_ray_queries());

        // q1 reuses q0 because q0 ended before q1 started; q2 overlaps q1 so stays separate.
        let trace_handles: Vec<V> = m.blocks[b0]
            .body
            .iter()
            .filter_map(|&id| match &m.insts[id as usize].op {
                Op::Call(f, args) if *f == match f_trace { V::Func(i) => i, _ => unreachable!() } => {
                    Some(args[1])
                }
                _ => None,
            })
            .collect();
        assert_eq!(trace_handles, vec![q0, q0, q2]);
    }
}
