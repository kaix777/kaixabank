//! Narrow `Select(cond, op(Select(cond, t, f)), fallback)` chains where
//! an intermediate value is used once per arm and the inner `Select` shares the
//! same condition (`vodka-main` `narrow_guarded_selects`, fixes red smoke / explosions).

use std::collections::HashSet;

use super::super::{Bin, Func, Inst, Module, Op, Term, V, for_each_operand, map_operands};
use super::{Effect, effect};

impl Module {
    pub(super) fn narrow_guarded_selects(&mut self) -> bool {
        let reached = self.reached();
        let mut uses = vec![0u32; self.insts.len()];
        for (b, blk) in self.blocks.iter().enumerate() {
            if !reached[b] {
                continue;
            }
            for &id in blk.phis.iter().chain(&blk.body) {
                for_each_operand(&self.insts[id as usize].op, |v| {
                    if let V::Inst(u) = v {
                        uses[u as usize] += 1;
                    }
                });
            }
            if let Some(Term::CondBr(V::Inst(u), _, _)) = blk.term {
                uses[u as usize] += 1;
            }
        }
        let is_safe_passthrough = |id: u32, insts: &[Inst], funcs: &[Func]| -> bool {
            let eff = match &insts[id as usize].op {
                Op::Call(f, _) => effect(&funcs[*f as usize]),
                _ => Effect::Pure,
            };
            if eff != Effect::Pure {
                return false;
            }
            matches!(
                insts[id as usize].op,
                Op::Bin(b, ..) if !matches!(b, Bin::SDiv | Bin::UDiv | Bin::URem)
            ) || matches!(
                insts[id as usize].op,
                Op::Cast(..) | Op::Cmp(..) | Op::Extract(..) | Op::Select(..)
            )
        };
        let mut dead_q = Vec::new();
        let drop_dead_uses = |dead_q: &mut Vec<u32>,
                              uses: &mut [u32],
                              insts: &[Inst],
                              funcs: &[Func]| {
            while let Some(d) = dead_q.pop() {
                let is_pure = match &insts[d as usize].op {
                    Op::Call(f, _) => effect(&funcs[*f as usize]) == Effect::Pure,
                    Op::Store(..) | Op::AtomicRmw(..) | Op::CmpXchg(..) => false,
                    _ => true,
                };
                if !is_pure {
                    continue;
                }
                for_each_operand(&insts[d as usize].op, |v| {
                    if let V::Inst(op) = v
                        && uses[op as usize] > 0
                    {
                        uses[op as usize] -= 1;
                        if uses[op as usize] == 0 {
                            dead_q.push(op);
                        }
                    }
                });
            }
        };
        for (b, blk) in self.blocks.iter().enumerate() {
            if !reached[b] {
                continue;
            }
            for &id in blk.phis.iter().chain(&blk.body) {
                if uses[id as usize] == 0 {
                    dead_q.push(id);
                }
            }
        }
        drop_dead_uses(&mut dead_q, &mut uses, &self.insts, &self.funcs);

        let mut changed = false;
        let block_count = self.blocks.len();
        for b in (0..block_count).rev() {
            if !reached[b] {
                continue;
            }
            for idx in (0..self.blocks[b].body.len()).rev() {
                let s_id = self.blocks[b].body[idx];
                if uses[s_id as usize] == 0 {
                    continue;
                }
                let Op::Select(cond, t, f) = self.insts[s_id as usize].op else {
                    continue;
                };
                let mut stack = vec![(t, true), (f, false)];
                let mut seen = HashSet::new();
                while let Some((val, want)) = stack.pop() {
                    let V::Inst(u) = val else {
                        continue;
                    };
                    if uses[u as usize] != 1
                        || !seen.insert(u)
                        || !is_safe_passthrough(u, &self.insts, &self.funcs)
                    {
                        continue;
                    }
                    let mut op = self.insts[u as usize].op.clone();
                    let mut local_changed = false;
                    let mut next = Vec::new();
                    map_operands(&mut op, |v| {
                        if let V::Inst(s2) = *v
                            && let Op::Select(c2, t2, f2) = self.insts[s2 as usize].op
                            && c2 == cond
                        {
                            let chosen = if want { t2 } else { f2 };
                            if chosen != *v {
                                if uses[s2 as usize] > 0 {
                                    uses[s2 as usize] -= 1;
                                    if uses[s2 as usize] == 0 {
                                        dead_q.push(s2);
                                    }
                                }
                                if let V::Inst(cn) = chosen {
                                    uses[cn as usize] += 1;
                                }
                                drop_dead_uses(&mut dead_q, &mut uses, &self.insts, &self.funcs);
                                local_changed = true;
                                next.push(chosen);
                                *v = chosen;
                                return;
                            }
                        }
                        next.push(*v);
                    });
                    if local_changed {
                        self.insts[u as usize].op = op;
                        changed = true;
                    }
                    for nv in next {
                        stack.push((nv, want));
                    }
                }
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::super::{DEAD, FOLD, REUSE};
    use crate::emit::bitcode::{Attr, Bin, Cast, Const, Module, Op, Term, V, pred};

    struct Kit {
        m: Module,
        b: usize,
        reads: V,
        writes: V,
    }

    fn kit() -> Kit {
        let mut m = Module::default();
        let i32t = m.int(32);
        let void = m.void();
        let fty = m.func_ty(i32t, vec![i32t, i32t]);
        m.ptr(fty);
        let reads = m.function("dx.op.bufferLoad.i32", fty, Some(Attr::ReadOnly), false);
        let writes = m.function("dx.op.bufferStore.i32", fty, Some(Attr::NoUnwind), false);
        let main_ty = m.func_ty(void, vec![]);
        m.ptr(main_ty);
        m.function("main", main_ty, None, true);
        let b = m.new_block();
        Kit { m, b, reads, writes }
    }

    fn mask(bits: u32) -> u64 {
        if bits >= 64 { !0 } else { (1 << bits) - 1 }
    }

    fn signed(bits: u32, x: u64) -> i64 {
        if bits < 64 && x >> (bits - 1) & 1 != 0 {
            (x | !mask(bits)) as i64
        } else {
            x as i64
        }
    }

    fn run(m: &Module, inputs: &[u32]) -> Vec<(String, Vec<u64>)> {
        let mut vals: Vec<Option<u64>> = vec![None; m.insts.len()];
        let mut memory = [0u64; 16];
        let mut trace = Vec::new();
        let eval = |vals: &[Option<u64>], v: V| -> u64 {
            match v {
                V::Inst(i) => vals[i as usize].expect("value defined"),
                V::Const(c) => match (&m.consts[c as usize].1, m.int_bits(m.consts[c as usize].0)) {
                    (Const::Int(x), Some(bits)) => *x as u64 & mask(bits),
                    (Const::Float(bits), _) => u64::from(*bits),
                    _ => 0,
                },
                _ => 0,
            }
        };
        let (mut b, mut from) = (0usize, usize::MAX);
        for _ in 0..4000 {
            let blk = &m.blocks[b];
            let joined: Vec<(u32, u64)> = blk
                .phis
                .iter()
                .map(|&p| {
                    let Op::Phi(inc) = &m.insts[p as usize].op else { unreachable!() };
                    let v = inc.iter().find(|x| x.1 == from).unwrap();
                    (p, eval(&vals, v.0))
                })
                .collect();
            for (p, x) in joined {
                vals[p as usize] = Some(x);
            }
            for &i in &blk.body {
                let inst = &m.insts[i as usize];
                let bits = m.int_bits(inst.ty);
                let float = |x: u64| f32::from_bits(x as u32);
                let r = match &inst.op {
                    Op::Bin(op, x, y) => {
                        let (x, y) = (eval(&vals, *x), eval(&vals, *y));
                        match bits {
                            Some(bits) => {
                                let r = match op {
                                    Bin::Add => x.wrapping_add(y),
                                    Bin::Sub => x.wrapping_sub(y),
                                    Bin::Mul => x.wrapping_mul(y),
                                    Bin::And => x & y,
                                    Bin::Or => x | y,
                                    Bin::Xor => x ^ y,
                                    Bin::Shl => x << y,
                                    Bin::LShr => x >> y,
                                    Bin::AShr => (signed(bits, x) >> y) as u64,
                                    _ => unreachable!(),
                                };
                                r & mask(bits)
                            }
                            None => {
                                let (x, y) = (float(x), float(y));
                                let r = match op {
                                    Bin::Add => x + y,
                                    Bin::Sub => x - y,
                                    _ => x * y,
                                };
                                u64::from(r.to_bits())
                            }
                        }
                    }
                    Op::Cmp(p, x, y) => {
                        let wide = m.int_bits(m.type_of(*x));
                        let (x, y) = (eval(&vals, *x), eval(&vals, *y));
                        let holds = match wide {
                            Some(bits) => {
                                let (sx, sy) = (signed(bits, x), signed(bits, y));
                                match *p {
                                    pred::EQ => x == y,
                                    pred::NE => x != y,
                                    pred::IUGT => x > y,
                                    pred::IUGE => x >= y,
                                    pred::IULT => x < y,
                                    pred::IULE => x <= y,
                                    pred::SGT => sx > sy,
                                    pred::SGE => sx >= sy,
                                    pred::SLT => sx < sy,
                                    _ => sx <= sy,
                                }
                            }
                            None => {
                                let (x, y) = (float(x), float(y));
                                if x.is_nan() || y.is_nan() {
                                    p & 8 != 0
                                } else {
                                    (p & 1 != 0 && x == y)
                                        || (p & 2 != 0 && x > y)
                                        || (p & 4 != 0 && x < y)
                                }
                            }
                        };
                        u64::from(holds)
                    }
                    Op::Select(c, t, f) => {
                        if eval(&vals, *c) != 0 {
                            eval(&vals, *t)
                        } else {
                            eval(&vals, *f)
                        }
                    }
                    Op::Cast(op, x) => {
                        let from_bits = m.int_bits(m.type_of(*x));
                        let x = eval(&vals, *x);
                        match (op, from_bits, bits) {
                            (Cast::Bitcast | Cast::ZExt, _, _) => x,
                            (Cast::SExt, Some(f), Some(t)) => signed(f, x) as u64 & mask(t),
                            (Cast::Trunc, _, Some(t)) => x & mask(t),
                            _ => unreachable!(),
                        }
                    }
                    Op::Call(f, args) => {
                        let a: Vec<u64> = args.iter().map(|&v| eval(&vals, v)).collect();
                        let name = m.funcs[*f as usize].name.as_str();
                        if name == "dx.op.bufferLoad.i32" {
                            u64::from(inputs[(a[0] ^ a[1]) as usize % inputs.len()])
                        } else {
                            memory[a[0] as usize % 16] = a[1];
                            trace.push((name.to_owned(), a));
                            0
                        }
                    }
                    _ => unreachable!(),
                };
                vals[i as usize] = Some(r);
            }
            from = b;
            b = match blk.term.unwrap() {
                Term::Ret => {
                    trace.push(("ret".into(), Vec::new()));
                    return trace;
                }
                Term::Br(t) => t,
                Term::CondBr(c, t, f) => if eval(&vals, c) != 0 { t } else { f },
            };
        }
        trace
    }

    #[test]
    fn narrow_guarded_selects_skips_dead_select_sharing_operand_with_live_arm() {
        // Regression test for red smoke / explosions in 6a17862db2c70793:
        // When `outer = select(cond, mid, fallback)` narrows `mid = select(cond, op(v), v)`
        // away (`uses[mid] -> 0`), `drop_dead_uses` drops `uses[v]` from 2 to 1 (its only
        // remaining use is inside the live TRUE arm `op(v)`). Visiting the now-dead `mid`
        // used to see `uses[v] == 1` on `mid`'s false arm and mutate `v = bitcast(sel1)`
        // to the false arm of `sel1`, silently corrupting the live true arm.
        let Kit {
            mut m,
            b: entry,
            reads,
            writes,
        } = kit();
        let f32t = m.float();
        let i32t = m.int(32);
        let zero_i = m.i32(0);
        let one_i = m.i32(1);
        let two_i = m.i32(2);
        let add_f = m.f32(1.5f32.to_bits());

        let cond_src = m.call(entry, reads, vec![zero_i, zero_i]);
        let new_val = m.call(entry, reads, vec![one_i, one_i]);
        let old_val = m.call(entry, reads, vec![two_i, two_i]);
        let cond = m.cmp(entry, pred::NE, cond_src, zero_i);

        let sel1_i = m.select(entry, cond, new_val, old_val);
        let v_f = m.cast(entry, Cast::Bitcast, sel1_i, f32t);
        let updated_f = m.bin(entry, Bin::Add, v_f, add_f);
        let mid_f = m.select(entry, cond, updated_f, v_f);
        let mid_i = m.cast(entry, Cast::Bitcast, mid_f, i32t);
        let outer_i = m.select(entry, cond, mid_i, zero_i);
        m.call(entry, writes, vec![outer_i, zero_i]);
        m.terminate(entry, Term::Ret);

        let cases = [
            [0u32, 2.0f32.to_bits(), 100.0f32.to_bits()],
            [1u32, 2.0f32.to_bits(), 100.0f32.to_bits()],
            [1u32, 0.25f32.to_bits(), 50.0f32.to_bits()],
        ];
        let expected: Vec<_> = cases.iter().map(|c| run(&m, c)[0].1[0]).collect();

        m.optimise(DEAD | FOLD | REUSE);

        for (case, want) in cases.iter().zip(expected) {
            assert_eq!(
                run(&m, case)[0].1[0],
                want,
                "dead inner select must not rewrite shared bitcast operand to false arm"
            );
        }
    }
}
