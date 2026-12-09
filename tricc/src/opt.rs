//! Optimizations on SSA form, and the way out of it (ADR-0022).
//!
//! | Pass | What it does |
//! |------|--------------|
//! | [`propagate`] | replaces copies and trivial φ functions by their operand |
//! | [`fold`] | computes operations on constants, with the semantics of `tisa` |
//! | [`dce`] | removes pure instructions whose results are unused |
//! | [`prune`] | removes unreachable blocks and their φ arguments |
//!
//! [`optimize`] runs them until nothing changes. [`leave_ssa`] then
//! replaces each φ function by copies in the predecessors.

use std::collections::{HashMap, HashSet};

use tisa::Word;
use tisa::instruction::RegOp;
use tisa::semantics;

use crate::ir::{Alu, B, Block, Function, Inst, Operand, Phi, Term, V};

/// Runs every pass until none changes the function.
pub fn optimize(f: &mut Function) {
    loop {
        let mut changed = propagate(f);
        changed |= fold(f);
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
                subst.insert(phi.dst, same.unwrap_or(Operand::K(0)));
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
                Inst::Bin { dst, op, a, b } => match (op, *a, *b) {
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
                    Operand::K(_) => None,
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
            let t = f.new_value();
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
        use tisa::instruction::{DivMode, Width};
        assert_eq!(eval(Alu::R(RegOp::Cmp), 3, 5), Some(-1));
        assert_eq!(eval(Alu::Div(DivMode::Truncate), -7, 2), Some(-3));
        assert_eq!(eval(Alu::Div(DivMode::Truncate), 1, 0), None);
        let w = Width::unsigned(32).unwrap();
        assert_eq!(eval(Alu::Bmul(w), 4_294_967_295, 4_294_967_295), Some(1));
    }
}
