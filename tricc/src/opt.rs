//! Optimizations on SSA form, and the way out of it (ADR-0022).
//!
//! | Pass | What it does |
//! |------|--------------|
//! | [`propagate`] | replaces copies and trivial φ functions by their operand |
//! | [`fold`] | computes operations on constants, with the semantics of `tisa` |
//! | [`addresses`] | puts constant offsets into loads and stores, and calls symbols directly |
//! | [`narrow_stores`] | drops the cut to a tryte of a value that `ST` cuts anyway |
//! | [`dce`] | removes pure instructions whose results are unused |
//! | [`prune`] | removes unreachable blocks and their φ arguments |
//!
//! [`optimize`] runs them until nothing changes. [`leave_ssa`] then
//! replaces each φ function by copies in the predecessors, [`thread`]
//! skips blocks that only jump, [`duplicate_tests`] puts the test of a loop
//! at its end, and [`sink`] moves the address of a symbol
//! next to its use, so that no register holds it across a call.

use std::collections::{HashMap, HashSet};

use tisa::Word;
use tisa::instruction::{DivMode, Imm15, RealOp, RegOp, StoreOp};
use tisa::real::{self, F54};
use tisa::semantics;

use crate::ir::{Alu, At, B, Block, Callee, Function, Inst, Operand, Phi, Term, V};

/// Runs every pass until none changes the function.
pub fn optimize(f: &mut Function) {
    loop {
        let mut changed = propagate(f);
        changed |= fold(f);
        changed |= addresses(f);
        changed |= narrow_stores(f);
        changed |= dce(f);
        changed |= prune(f);
        if !changed {
            break;
        }
    }
}

/// Follows a substitution to its end.
fn resolve(subst: &HashMap<V, Operand>, mut o: Operand) -> Operand {
    let mut steps = 0;
    while let Operand::V(v) = o {
        match subst.get(&v) {
            Some(&next) if next != o && steps < 10_000 => {
                o = next;
                steps += 1;
            }
            _ => break,
        }
    }
    o
}

/// Applies a substitution to every operand of the function.
fn substitute(f: &mut Function, subst: &HashMap<V, Operand>) {
    if subst.is_empty() {
        return;
    }
    for block in &mut f.blocks {
        for phi in &mut block.phis {
            for (_, o) in &mut phi.args {
                *o = resolve(subst, *o);
            }
        }
        for inst in &mut block.insts {
            for o in inst.operands_mut() {
                *o = resolve(subst, *o);
            }
        }
        for o in block.term.operands_mut() {
            *o = resolve(subst, *o);
        }
    }
}

/// Copy propagation, and removal of trivial φ functions: those whose
/// arguments, apart from the φ itself, are all one operand (Braun et al.).
pub fn propagate(f: &mut Function) -> bool {
    let mut subst: HashMap<V, Operand> = HashMap::new();
    let mut changed = false;
    let reals = &f.reals;
    loop {
        let mut again = false;
        for block in &mut f.blocks {
            block.insts.retain(|inst| {
                if let Inst::Copy { dst, a } = inst {
                    subst.insert(*dst, *a);
                    again = true;
                    false
                } else {
                    true
                }
            });
            block.phis.retain(|phi| {
                let mut same: Option<Operand> = None;
                for (_, a) in &phi.args {
                    let a = resolve(&subst, *a);
                    if a == Operand::V(phi.dst) || Some(a) == same {
                        continue;
                    }
                    if same.is_some() {
                        return true;
                    }
                    same = Some(a);
                }
                let nothing = if reals.contains(&phi.dst) {
                    Operand::R(F54::ZERO)
                } else {
                    Operand::K(0)
                };
                subst.insert(phi.dst, same.unwrap_or(nothing));
                again = true;
                false
            });
        }
        if !again {
            break;
        }
        changed = true;
    }
    substitute(f, &subst);
    changed
}

fn word(k: i128) -> Word {
    Word::new(k).expect("IR constants are words")
}

/// The value of `op` on constants, if it can be computed without a trap.
fn eval(op: Alu, a: i128, b: i128) -> Option<i128> {
    let (x, y) = (word(a), word(b));
    Some(match op {
        Alu::R(r) => semantics::alu(r, x, y).into(),
        Alu::Div(m) => semantics::divide(m, x, y)?.0.into(),
        Alu::Rem(m) => semantics::divide(m, x, y)?.1.into(),
        Alu::Bmul(w) => semantics::binary_mul(x, y, w).into(),
        Alu::Bmulh(w) => semantics::binary_mul_high(x, y, w).into(),
    })
}

/// Constant folding and a few identities (`x + 0`, `x × 1`), and branches
/// on constants.
#[expect(
    clippy::too_many_lines,
    reason = "one kind of instruction after the other"
)]
pub fn fold(f: &mut Function) -> bool {
    let mut changed = false;
    for block in &mut f.blocks {
        for inst in &mut block.insts {
            let new = match inst {
                Inst::Bin {
                    dst,
                    op,
                    a: Operand::K(a),
                    b: Operand::K(b),
                } => eval(*op, *a, *b).map(|v| Inst::Copy {
                    dst: *dst,
                    a: Operand::K(v),
                }),
                Inst::Frame { dst, slot, off } => Some(Inst::Copy {
                    dst: *dst,
                    a: Operand::F(*slot, *off),
                }),
                Inst::Bin { dst, op, a, b } => match (op, *a, *b) {
                    (Alu::R(RegOp::Add), Operand::F(s, o), Operand::K(k))
                    | (Alu::R(RegOp::Add), Operand::K(k), Operand::F(s, o)) => {
                        offset(o, k).map(|o| Inst::Copy {
                            dst: *dst,
                            a: Operand::F(s, o),
                        })
                    }
                    (
                        Alu::R(
                            RegOp::Add
                            | RegOp::Sub
                            | RegOp::Sh
                            | RegOp::Bsh
                            | RegOp::Bor
                            | RegOp::Bxor,
                        ),
                        x,
                        Operand::K(0),
                    )
                    | (Alu::R(RegOp::Add | RegOp::Bor | RegOp::Bxor), Operand::K(0), x)
                    | (Alu::R(RegOp::Mul), x, Operand::K(1))
                    | (Alu::R(RegOp::Mul), Operand::K(1), x) => {
                        Some(Inst::Copy { dst: *dst, a: x })
                    }
                    _ => None,
                },
                Inst::Wrap {
                    dst,
                    width,
                    a: Operand::K(a),
                } => Some(Inst::Copy {
                    dst: *dst,
                    a: Operand::K(semantics::wrap_to(word(*a), *width).into()),
                }),
                Inst::Real {
                    dst,
                    op,
                    format,
                    a: Operand::R(a),
                    b: Operand::R(b),
                } => {
                    let compute = match op {
                        RealOp::Fadd => real::add,
                        RealOp::Fsub => real::sub,
                        RealOp::Fmul => real::mul,
                        RealOp::Fdiv => real::div,
                    };
                    Some(Inst::Copy {
                        dst: *dst,
                        a: Operand::R(compute(*a, *b, *format)),
                    })
                }
                Inst::Fcmp {
                    dst,
                    a: Operand::R(a),
                    b: Operand::R(b),
                } => Some(Inst::Copy {
                    dst: *dst,
                    a: Operand::K(real::compare(*a, *b).into()),
                }),
                Inst::Ftow {
                    dst,
                    a: Operand::R(a),
                } => Some(Inst::Copy {
                    dst: *dst,
                    a: Operand::K(real::to_word(*a, DivMode::Truncate).into()),
                }),
                Inst::Wtof {
                    dst,
                    format,
                    a: Operand::K(a),
                } => Some(Inst::Copy {
                    dst: *dst,
                    a: Operand::R(real::from_word(word(*a), *format)),
                }),
                _ => None,
            };
            if let Some(new) = new {
                *inst = new;
                changed = true;
            }
        }
        let jump = match &block.term {
            Term::Branch {
                a: Operand::K(a),
                b: Operand::K(b),
                targets,
            } => Some(targets[(a.cmp(b) as i32 + 1) as usize]),
            Term::Branch { targets, .. }
                if targets[0] == targets[1] && targets[1] == targets[2] =>
            {
                Some(targets[0])
            }
            _ => None,
        };
        if let Some(t) = jump {
            block.term = Term::Jump(t);
            changed = true;
        }
    }
    changed
}

/// `off + k`, if an immediate holds it.
fn offset(off: i64, k: i128) -> Option<i64> {
    let sum = i128::from(off) + k;
    (sum.abs() <= i128::from(Imm15::MAX)).then_some(sum as i64)
}

/// What an address is computed from.
enum Base {
    /// A symbol plus an offset.
    Sym(String, i64),
    /// Another operand plus a constant.
    Plus(Operand, i128),
}

/// Constant offsets go into the loads, the stores and the symbol addresses
/// that use them, and a call through the address of a symbol becomes a
/// direct call.
pub fn addresses(f: &mut Function) -> bool {
    let mut bases: HashMap<V, Base> = HashMap::new();
    for inst in f.blocks.iter().flat_map(|b| &b.insts) {
        match inst {
            Inst::Addr { dst, sym, off } => {
                bases.insert(*dst, Base::Sym(sym.clone(), *off));
            }
            Inst::Bin {
                dst,
                op: Alu::R(RegOp::Add),
                a,
                b,
            } => match (*a, *b) {
                (x @ Operand::V(_), Operand::K(k)) | (Operand::K(k), x @ Operand::V(_)) => {
                    bases.insert(*dst, Base::Plus(x, k));
                }
                _ => {}
            },
            Inst::Bin {
                dst,
                op: Alu::R(RegOp::Sub),
                a: x @ Operand::V(_),
                b: Operand::K(k),
            } => {
                bases.insert(*dst, Base::Plus(*x, -k));
            }
            _ => {}
        }
    }
    let of = |o: &Operand| match o {
        Operand::V(v) => bases.get(v),
        _ => None,
    };
    let mut changed = false;
    for inst in f.blocks.iter_mut().flat_map(|b| &mut b.insts) {
        match inst {
            Inst::Load { base, off, .. }
            | Inst::Store { base, off, .. }
            | Inst::LoadReal { base, off, .. }
            | Inst::StoreReal { base, off, .. } => {
                while let Some(Base::Plus(x, k)) = of(base)
                    && let Some(sum) = offset(*off, *k)
                {
                    (*base, *off) = (*x, sum);
                    changed = true;
                }
            }
            Inst::Bin { dst, .. } => {
                if let Some(Base::Plus(x, k)) = bases.get(dst)
                    && let Some(Base::Sym(sym, off)) = of(x)
                    && let Some(off) = offset(*off, *k)
                {
                    *inst = Inst::Addr {
                        dst: *dst,
                        sym: sym.clone(),
                        off,
                    };
                    changed = true;
                }
            }
            Inst::Call { callee, .. } => {
                if let Callee::Indirect(o) = callee
                    && let Some(Base::Sym(sym, 0)) = of(o)
                {
                    *callee = Callee::Direct(sym.clone());
                    changed = true;
                }
            }
            _ => {}
        }
    }
    changed
}

/// A value cut to its low 9 trits by a shift up and one down, and then
/// stored by `ST`, which keeps the low 9 trits itself (spec §5.7): the
/// store takes the whole value.
pub fn narrow_stores(f: &mut Function) -> bool {
    const CUT: i128 = 18;
    let mut shifts: HashMap<V, (Operand, i128)> = HashMap::new();
    for inst in f.blocks.iter().flat_map(|b| &b.insts) {
        if let Inst::Bin {
            dst,
            op: Alu::R(RegOp::Sh),
            a,
            b: Operand::K(k),
        } = inst
        {
            shifts.insert(*dst, (*a, *k));
        }
    }
    let mut changed = false;
    for inst in f.blocks.iter_mut().flat_map(|b| &mut b.insts) {
        if let Inst::Store {
            op: StoreOp::St,
            val: val @ Operand::V(_),
            ..
        } = inst
            && let Operand::V(v) = *val
            && let Some((Operand::V(up), k)) = shifts.get(&v)
            && *k == -CUT
            && let Some((whole, up)) = shifts.get(up)
            && *up == CUT
        {
            *val = *whole;
            changed = true;
        }
    }
    changed
}

/// Sends each jump to a block that only jumps on to where that one goes.
/// The function is out of SSA form.
pub fn thread(f: &mut Function) {
    let next: Vec<Option<B>> = f
        .blocks
        .iter()
        .map(|b| match b.term {
            Term::Jump(t) if b.insts.is_empty() => Some(t),
            _ => None,
        })
        .collect();
    for block in &mut f.blocks {
        for from in block.term.succs() {
            let mut to = from;
            // A loop of empty blocks is left as it is.
            for _ in 0..next.len() {
                match next[to] {
                    Some(t) => to = t,
                    None => break,
                }
            }
            if next[to].is_none() {
                block.term.retarget(from, to);
            }
        }
    }
}

/// Puts a copy of a short block that ends in a branch in the place of a
/// jump to it: the test of a loop then also ends its body, which saves the
/// jump back. The function is out of SSA form.
pub fn duplicate_tests(f: &mut Function) {
    let tests: Vec<Option<Block>> = f
        .blocks
        .iter()
        .map(|b| {
            let short = b.insts.len() <= 1 && b.insts.iter().all(Inst::is_pure);
            (short && matches!(b.term, Term::Branch { .. })).then(|| b.clone())
        })
        .collect();
    for block in &mut f.blocks {
        if let Term::Jump(to) = block.term
            && let Some(test) = &tests[to]
        {
            block.insts.extend(test.insts.iter().cloned());
            block.term = test.term.clone();
            block.at = test.at;
        }
    }
}

/// Moves the address of a symbol that is used once, in the same block, to
/// just before its use.
pub fn sink(f: &mut Function) {
    let mut uses: HashMap<V, usize> = HashMap::new();
    for block in &mut f.blocks {
        for inst in &block.insts {
            for v in inst.uses() {
                *uses.entry(v).or_default() += 1;
            }
        }
        for o in block.term.operands_mut() {
            if let Operand::V(v) = o {
                *uses.entry(*v).or_default() += 1;
            }
        }
    }
    for block in &mut f.blocks {
        let local: HashSet<V> = block.insts.iter().flat_map(Inst::uses).collect();
        let mut waiting: HashMap<V, Inst> = HashMap::new();
        let mut out = Vec::with_capacity(block.insts.len());
        for inst in std::mem::take(&mut block.insts) {
            if let Inst::Addr { dst, .. } = inst
                && uses.get(&dst) == Some(&1)
                && local.contains(&dst)
            {
                waiting.insert(dst, inst);
                continue;
            }
            for v in inst.uses() {
                out.extend(waiting.remove(&v));
            }
            out.push(inst);
        }
        block.insts = out;
    }
}

/// Dead-code elimination: removes pure instructions and φ functions whose
/// results are never used.
pub fn dce(f: &mut Function) -> bool {
    let mut live: HashSet<V> = HashSet::new();
    let mut defs: HashMap<V, Vec<V>> = HashMap::new();
    let mut work: Vec<V> = Vec::new();
    for block in &f.blocks {
        for phi in &block.phis {
            let uses = phi
                .args
                .iter()
                .filter_map(|(_, o)| match o {
                    Operand::V(v) => Some(*v),
                    Operand::K(_) | Operand::F(..) | Operand::R(_) => None,
                })
                .collect();
            defs.insert(phi.dst, uses);
        }
        for inst in &block.insts {
            if inst.is_pure() {
                for d in inst.defs() {
                    defs.insert(d, inst.uses());
                }
            } else {
                work.extend(inst.uses());
            }
        }
        let mut t = block.term.clone();
        for o in t.operands_mut() {
            if let Operand::V(v) = o {
                work.push(*v);
            }
        }
    }
    while let Some(v) = work.pop() {
        if live.insert(v) {
            if let Some(uses) = defs.get(&v) {
                work.extend(uses.iter().copied());
            }
        }
    }
    let mut changed = false;
    for block in &mut f.blocks {
        let before = block.insts.len() + block.phis.len();
        block.phis.retain(|p| live.contains(&p.dst));
        block
            .insts
            .retain(|i| !i.is_pure() || i.defs().iter().any(|d| live.contains(d)));
        changed |= before != block.insts.len() + block.phis.len();
    }
    changed
}

/// Empties unreachable blocks and drops φ arguments from predecessors that
/// are gone.
pub fn prune(f: &mut Function) -> bool {
    let reachable: HashSet<B> = f.reverse_postorder().into_iter().collect();
    let mut changed = false;
    for (b, block) in f.blocks.iter_mut().enumerate() {
        if !reachable.contains(&b)
            && (!block.insts.is_empty() || !block.phis.is_empty() || !block.term.succs().is_empty())
        {
            *block = Block {
                phis: Vec::new(),
                insts: Vec::new(),
                term: Term::Ret(Vec::new()),
                at: At::default(),
            };
            changed = true;
        }
    }
    let preds = f.preds();
    for (b, block) in f.blocks.iter_mut().enumerate() {
        for phi in &mut block.phis {
            let before = phi.args.len();
            phi.args.retain(|(p, _)| preds[b].contains(p));
            changed |= before != phi.args.len();
        }
    }
    changed
}

/// Replaces φ functions by copies (out of SSA form).
///
/// Critical edges, from a block with several successors to a block with φ
/// functions, are split first, so that each copy has a block of its own to
/// go in. The copies of one edge are a *parallel* copy; they are put in an
/// order that never overwrites a value still to be read, breaking cycles
/// with a new value.
pub fn leave_ssa(f: &mut Function) {
    let preds = f.preds();
    for b in f.reverse_postorder() {
        if f.blocks[b].phis.is_empty() {
            continue;
        }
        for &p in &preds[b] {
            if f.blocks[p].term.succs().len() > 1 {
                let n = f.blocks.len();
                f.blocks.push(Block {
                    phis: Vec::new(),
                    insts: Vec::new(),
                    term: Term::Jump(b),
                    at: f.blocks[p].at,
                });
                f.blocks[p].term.retarget(b, n);
                for phi in &mut f.blocks[b].phis {
                    for (q, _) in &mut phi.args {
                        if *q == p {
                            *q = n;
                        }
                    }
                }
            }
        }
    }
    for b in 0..f.blocks.len() {
        let phis: Vec<Phi> = std::mem::take(&mut f.blocks[b].phis);
        if phis.is_empty() {
            continue;
        }
        let mut by_pred: HashMap<B, Vec<(V, Operand)>> = HashMap::new();
        for phi in &phis {
            for (p, a) in &phi.args {
                by_pred.entry(*p).or_default().push((phi.dst, *a));
            }
        }
        for (p, copies) in by_pred {
            let seq = sequentialize(f, copies);
            f.blocks[p].insts.extend(seq);
        }
    }
}

/// Orders a parallel copy.
fn sequentialize(f: &mut Function, copies: Vec<(V, Operand)>) -> Vec<Inst> {
    let mut pending: Vec<(V, Operand)> = copies
        .into_iter()
        .filter(|(d, s)| Operand::V(*d) != *s)
        .collect();
    let mut out = Vec::new();
    while !pending.is_empty() {
        let ready = pending
            .iter()
            .position(|(d, _)| !pending.iter().any(|(_, s)| *s == Operand::V(*d)));
        if let Some(i) = ready {
            let (dst, a) = pending.remove(i);
            out.push(Inst::Copy { dst, a });
        } else {
            // A cycle: save one destination and read the saved copy instead.
            let d = pending[0].0;
            let t = f.new_like(d);
            out.push(Inst::Copy {
                dst: t,
                a: Operand::V(d),
            });
            for (_, s) in &mut pending {
                if *s == Operand::V(d) {
                    *s = Operand::V(t);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_swap_is_broken_with_a_temporary() {
        let mut f = Function {
            name: "f".into(),
            is_static: false,
            variadic: false,
            blocks: Vec::new(),
            slots: Vec::new(),
            values: 2,
            reals: HashSet::new(),
            places: Vec::new(),
            lines: HashMap::new(),
        };
        let seq = sequentialize(&mut f, vec![(0, Operand::V(1)), (1, Operand::V(0))]);
        assert_eq!(
            seq,
            [
                Inst::Copy {
                    dst: 2,
                    a: Operand::V(0)
                },
                Inst::Copy {
                    dst: 0,
                    a: Operand::V(1)
                },
                Inst::Copy {
                    dst: 1,
                    a: Operand::V(2)
                },
            ]
        );
    }

    #[test]
    fn constants_fold_with_the_machine_semantics() {
        use tisa::instruction::Width;
        assert_eq!(eval(Alu::R(RegOp::Cmp), 3, 5), Some(-1));
        assert_eq!(eval(Alu::Div(DivMode::Truncate), -7, 2), Some(-3));
        assert_eq!(eval(Alu::Div(DivMode::Truncate), 1, 0), None);
        let w = Width::unsigned(32).unwrap();
        assert_eq!(eval(Alu::Bmul(w), 4_294_967_295, 4_294_967_295), Some(1));
    }
}
