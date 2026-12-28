//! Register allocation and emission of TAS assembly (ADR-0022).
//!
//! Registers are assigned by linear scan (Poletto and Sarkar, "Linear Scan
//! Register Allocation", TOPLAS 1999): each value's live interval is one
//! range of instruction positions; the intervals are visited by start, and
//! when no register is free the interval that ends last is spilled to a
//! stack word. A value live across a call gets a callee-saved register
//! `s0` … `s9`; others prefer `t0` … `t3`, then `a0` … `a5` if the value is
//! not live where those carry arguments and results (at a call, a return
//! or the reading of the parameters). A value that is a parameter, an
//! argument, or a result goes into the register that carries it when it
//! can, and a copy into the register of its source. `t4` and `t5` are kept as scratch
//! registers for spilled values and large constants (spec §11.4, §11.5).
//!
//! Reals have registers of their own, so the scan runs once for each class of
//! values, with the same rules: `g1` … `g13` across calls, else `f7` … `f11`, then
//! `f1` … `f6`; `f12` and `f13` are scratch. A real constant that is not a small
//! integer is a doubleword in `.rodata`.
//!
//! The frame, from `sp` upward: outgoing stack arguments, spill slots,
//! local objects, saved registers and, in a variadic function, the six
//! words where `a0` … `a5` are saved just below the incoming stack
//! arguments (spec §11.5). Its size is a multiple of 24 (spec §11.6).

use core::fmt::Write as _;
use std::collections::{HashMap, HashSet};

use tisa::instruction::{Imm15, RegOp};
use tisa::real::{self, F54, Format};

use crate::diag::{Diagnostic, Result};
use crate::ir::{Alu, At, B, Callee, Data, Function, Inst, Module, Operand, RealPlace, Term, V};
use crate::types::align_to;

const SAVED: [&str; 10] = ["s0", "s1", "s2", "s3", "s4", "s5", "s6", "s7", "s8", "s9"];
const ARGS: [&str; 6] = ["a0", "a1", "a2", "a3", "a4", "a5"];
const REAL_ARGS: [&str; 6] = ["f1", "f2", "f3", "f4", "f5", "f6"];

/// The registers of a class of values.
struct Class {
    temps: &'static [&'static str],
    args: &'static [&'static str; 6],
    saved: &'static [&'static str],
}

const WORDS: Class = Class {
    temps: &["t0", "t1", "t2", "t3"],
    args: &ARGS,
    saved: &SAVED,
};
const REALS: Class = Class {
    temps: &["f7", "f8", "f9", "f10", "f11"],
    args: &REAL_ARGS,
    saved: &[
        "g1", "g2", "g3", "g4", "g5", "g6", "g7", "g8", "g9", "g10", "g11", "g12", "g13",
    ],
};

/// The real constants of a file, each with the number of its label.
type Constants = HashMap<F54, usize>;

/// The largest constant `LI` loads in one instruction (spec §10.6).
const LI_ONE: i128 = 7_174_453;
/// The farthest a `B3` offset reaches, in instructions (spec §10.4).
const B3_REACH: i64 = 121;

/// Writes the module as TAS assembly, with the source line of each instruction
/// if `debug` (`.loc`, spec §10.7).
///
/// # Errors
///
/// Returns an error if a frame is too large for the immediates of TISA.
pub fn emit(m: &Module, source: &str, debug: bool) -> Result<String> {
    let mut out = format!("; Compiled by tricc from {source}.\n");
    if debug {
        // The first file of the object is its source, whatever comes first in it.
        let name = crate::lex::quote(source.as_bytes());
        let _ = writeln!(out, "        .loc    0, {name}");
    }
    let mut labels = 0;
    let mut constants = Constants::new();
    // Each function and each item of data in a section of its own, so that
    // a linker can leave out what a program does not use (spec §12.4,
    // ADR-0040).
    for f in &m.funcs {
        let _ = write!(out, "\n        .section .text.{}", f.name);
        out.push_str(&function(f, &mut labels, &mut constants, debug)?);
    }
    let mut constants: Vec<(F54, usize)> = constants.into_iter().collect();
    constants.sort_by_key(|c| c.1);
    for (x, n) in constants {
        let (high, low) = x.to_words();
        let _ = write!(
            out,
            "\n        .section .rodata.__R{n}\n        .align  3\n__R{n}:\n        .word   {low}, {high}\n"
        );
    }
    for section in [".rodata", ".data", ".bss"] {
        for d in m.data.iter().filter(|d| d.section == section) {
            let _ = writeln!(out, "\n        .section {section}.{}", d.label);
            data(&mut out, d);
        }
    }
    Ok(out)
}

fn data(out: &mut String, d: &Data) {
    if !d.is_static {
        let _ = writeln!(out, "        .global {}", d.label);
    }
    if d.align > 1 {
        let _ = writeln!(out, "        .align  {}", d.align);
    }
    let _ = writeln!(out, "{}:", d.label);
    let mut at = 0;
    for (off, size, text) in &d.items {
        if *off > at {
            let _ = writeln!(out, "        .space  {}", off - at);
        }
        let _ = writeln!(out, "        {text}");
        at = off + size;
    }
    if d.size > at {
        let _ = writeln!(out, "        .space  {}", d.size - at);
    }
}

/// Where a value lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Loc {
    Reg(&'static str),
    /// A stack word, or two for a real, at this offset from `sp`.
    Spill(i64),
}

/// One line of output, before branches are laid out.
#[derive(Debug)]
enum Item {
    /// Text written as it is.
    Raw(String),
    /// A label, written as `name:`.
    Label(String),
    Line(String, i64),
    Branch {
        a: String,
        b: String,
        targets: [String; 3],
        next: Option<String>,
    },
}

/// Live intervals and the positions of calls.
struct Intervals {
    ranges: HashMap<V, (usize, usize)>,
    calls: Vec<usize>,
    /// Positions where `a0` … `a5` carry values: calls, returns, and the
    /// reading of the parameters.
    fixed: Vec<usize>,
    /// The end of the positions where the parameters are read, or 0.
    params: usize,
    /// For a value that arrives in `a0` … `a5`, as a parameter or a result,
    /// which one.
    arrives: HashMap<V, usize>,
    /// For a value that a call or a return passes, the position and the
    /// register.
    leaves: HashMap<(V, usize), usize>,
    /// First results of calls with two.
    paired: HashSet<V>,
    /// The other side of each copy.
    copies: HashMap<V, Vec<V>>,
}

#[expect(
    clippy::too_many_lines,
    reason = "one kind of instruction after the other"
)]
fn liveness(f: &Function, order: &[B]) -> Intervals {
    let mut pos = 0;
    let mut start = HashMap::new();
    let mut end = HashMap::new();
    let mut ranges: HashMap<V, (usize, usize)> = HashMap::new();
    let mut calls = Vec::new();
    let mut fixed = Vec::new();
    let mut params = 0;
    let mut arrives = HashMap::new();
    let mut leaves = HashMap::new();
    let mut paired = HashSet::new();
    let mut copies: HashMap<V, Vec<V>> = HashMap::new();
    let mut leave = |words: &[Operand], pos: usize| {
        for (i, o) in words.iter().enumerate().take(ARGS.len()) {
            if let Operand::V(v) = o {
                leaves.entry((*v, pos)).or_insert(i);
            }
        }
    };
    let touch = |ranges: &mut HashMap<V, (usize, usize)>, v: V, p: usize| {
        let r = ranges.entry(v).or_insert((p, p));
        r.0 = r.0.min(p);
        r.1 = r.1.max(p);
    };
    for &b in order {
        start.insert(b, pos);
        for inst in &f.blocks[b].insts {
            for u in inst.uses() {
                touch(&mut ranges, u, pos);
            }
            for d in inst.defs() {
                touch(&mut ranges, d, pos + 1);
            }
            match inst {
                Inst::Call {
                    dsts, args, reals, ..
                } => {
                    calls.push(pos);
                    fixed.push(pos);
                    leave(args, pos);
                    leave(reals, pos);
                    arrives.extend(dsts.iter().enumerate().map(|(i, d)| (*d, i)));
                    if let [first, _] = dsts[..] {
                        paired.insert(first);
                    }
                }
                Inst::Param { dst, index } => {
                    fixed.extend(0..=pos + 1);
                    params = pos + 1;
                    if *index < ARGS.len() {
                        arrives.insert(*dst, *index);
                    }
                }
                Inst::ParamReal { dst, place } => {
                    fixed.extend(0..=pos + 1);
                    params = pos + 1;
                    if let RealPlace::Register(i) = place {
                        arrives.insert(*dst, *i);
                    }
                }
                Inst::VaBase { .. } => {
                    fixed.extend(0..=pos + 1);
                    params = pos + 1;
                }
                Inst::Copy {
                    dst,
                    a: Operand::V(a),
                } => {
                    copies.entry(*dst).or_default().push(*a);
                    copies.entry(*a).or_default().push(*dst);
                }
                _ => {}
            }
            pos += 2;
        }
        if let Term::Ret(words) = &f.blocks[b].term {
            fixed.push(pos);
            leave(words, pos);
        }
        let mut t = f.blocks[b].term.clone();
        for o in t.operands_mut() {
            if let Operand::V(v) = o {
                touch(&mut ranges, *v, pos);
            }
        }
        end.insert(b, pos);
        pos += 2;
    }
    let (live_in, live_out) = live_sets(f, order);
    for &b in order {
        for v in &live_in[&b] {
            touch(&mut ranges, *v, start[&b]);
        }
        for v in &live_out[&b] {
            touch(&mut ranges, *v, end[&b] + 1);
        }
    }
    fixed.sort_unstable();
    fixed.dedup();
    Intervals {
        ranges,
        calls,
        fixed,
        params,
        arrives,
        leaves,
        paired,
        copies,
    }
}

impl Intervals {
    /// The argument register that `v`, live from `s` to `e`, may hold even
    /// though it is live where those registers carry values: the one it
    /// arrives in or leaves by.
    fn own_register(&self, v: V, s: usize, e: usize) -> Option<usize> {
        let arrives = self.arrives.get(&v).copied();
        let leaves = self.leaves.get(&(v, e)).copied();
        let from = self.fixed.partition_point(|&p| p < s);
        let to = self.fixed.partition_point(|&p| p <= e);
        let inside = &self.fixed[from..to];
        let fits = |r: usize| {
            inside.iter().all(|&p| {
                (p <= self.params && s <= self.params && arrives == Some(r))
                    || (p == e && leaves == Some(r))
            })
        };
        leaves
            .filter(|r| fits(*r))
            .or_else(|| arrives.filter(|r| fits(*r)))
    }
}

/// The values live into and out of each block: in = use ∪ (out − def).
#[allow(clippy::type_complexity)]
fn live_sets(f: &Function, order: &[B]) -> (HashMap<B, HashSet<V>>, HashMap<B, HashSet<V>>) {
    let mut use_ = HashMap::new();
    let mut def = HashMap::new();
    for &b in order {
        let mut u: HashSet<V> = HashSet::new();
        let mut d: HashSet<V> = HashSet::new();
        for inst in &f.blocks[b].insts {
            for x in inst.uses() {
                if !d.contains(&x) {
                    u.insert(x);
                }
            }
            d.extend(inst.defs());
        }
        let mut t = f.blocks[b].term.clone();
        for o in t.operands_mut() {
            if let Operand::V(v) = o {
                if !d.contains(v) {
                    u.insert(*v);
                }
            }
        }
        use_.insert(b, u);
        def.insert(b, d);
    }
    let mut live_in: HashMap<B, HashSet<V>> = order.iter().map(|b| (*b, HashSet::new())).collect();
    let mut live_out: HashMap<B, HashSet<V>> = live_in.clone();
    loop {
        let mut changed = false;
        for &b in order.iter().rev() {
            let mut out: HashSet<V> = HashSet::new();
            for s in f.blocks[b].term.succs() {
                if let Some(i) = live_in.get(&s) {
                    out.extend(i.iter().copied());
                }
            }
            let mut inn: HashSet<V> = use_[&b].clone();
            for v in &out {
                if !def[&b].contains(v) {
                    inn.insert(*v);
                }
            }
            if inn.len() != live_in[&b].len() || out.len() != live_out[&b].len() {
                changed = true;
            }
            live_in.insert(b, inn);
            live_out.insert(b, out);
        }
        if !changed {
            break;
        }
    }
    (live_in, live_out)
}

/// Linear-scan allocation of the values of a class, which `is_in` tells. Returns
/// each one's location as a register or a spill index, and the number of spills.
fn allocate(
    iv: &Intervals,
    regs: &Class,
    is_in: impl Fn(V) -> bool,
) -> (HashMap<V, Result2>, usize) {
    let mut list: Vec<(V, usize, usize)> = iv
        .ranges
        .iter()
        .filter(|(v, _)| is_in(**v))
        .map(|(v, (s, e))| (*v, *s, *e))
        .collect();
    list.sort_by_key(|(v, s, _)| (*s, *v));
    let crosses = |s: usize, e: usize| iv.calls.iter().any(|&c| s < c && c < e);
    let touches_fixed = |s: usize, e: usize| iv.fixed.iter().any(|&c| s <= c && c <= e);
    let mut active: Vec<(V, usize, &'static str)> = Vec::new();
    let order: Vec<&'static str> = regs
        .temps
        .iter()
        .chain(regs.args)
        .chain(regs.saved)
        .copied()
        .collect();
    let mut free = order.clone();
    let mut out = HashMap::new();
    let mut spills = 0;
    for (v, s, e) in list {
        active.retain(|(_, end, r)| {
            if *end <= s {
                free.push(r);
                false
            } else {
                true
            }
        });
        let saved_only = crosses(s, e);
        let no_args = touches_fixed(s, e);
        let own = (!saved_only)
            .then(|| iv.own_register(v, s, e))
            .flatten()
            .map(|i| regs.args[i]);
        let paired = iv.paired.contains(&v);
        let ok = |r: &str| {
            let kept = regs.saved.contains(&r);
            let argument = regs.args.contains(&r);
            // The first of two results must not land on the second.
            let clash = paired && r == regs.args[1];
            (kept || !saved_only) && (own == Some(r) || !(argument && no_args)) && !clash
        };
        let copied = iv
            .copies
            .get(&v)
            .into_iter()
            .flatten()
            .find_map(|w| match out.get(w) {
                Some(Result2::Reg(r)) => Some(*r),
                _ => None,
            });
        let pick = own
            .into_iter()
            .chain(copied)
            .chain(order.iter().copied())
            .find(|r| free.contains(r) && ok(r));
        if let Some(r) = pick {
            free.retain(|x| *x != r);
            active.push((v, e, r));
            out.insert(v, Result2::Reg(r));
            continue;
        }
        // Spill the interval that ends last, among those whose register fits.
        let victim = active
            .iter()
            .enumerate()
            .filter(|(_, (_, _, r))| ok(r))
            .max_by_key(|(_, (_, end, _))| *end)
            .map(|(i, x)| (i, *x));
        match victim {
            Some((i, (w, wend, r))) if wend > e => {
                out.insert(w, Result2::Spill(spills));
                spills += 1;
                active.remove(i);
                active.push((v, e, r));
                out.insert(v, Result2::Reg(r));
            }
            _ => {
                out.insert(v, Result2::Spill(spills));
                spills += 1;
            }
        }
    }
    (out, spills)
}

#[derive(Clone, Copy, Debug)]
enum Result2 {
    Reg(&'static str),
    Spill(usize),
}

struct Emitter<'f> {
    f: &'f Function,
    items: Vec<Item>,
    loc: HashMap<V, Loc>,
    frame: i64,
    slots: Vec<i64>,
    saved: Vec<(&'static str, i64)>,
    labels: HashMap<B, String>,
    /// The label of the epilogue, once it is written.
    exit: Option<String>,
    constants: &'f mut Constants,
    /// Whether to tell the source lines, and the last one told.
    debug: bool,
    at: At,
}

/// The trytes a register takes when it is saved, and what saves and loads it.
fn saving(r: &str) -> (i64, &'static str, &'static str) {
    if r.starts_with('g') {
        (6, "FSD", "FLD")
    } else {
        (3, "SW", "LW")
    }
}

fn function(
    f: &Function,
    counter: &mut usize,
    constants: &mut Constants,
    debug: bool,
) -> Result<String> {
    let order = f.reverse_postorder();
    let iv = liveness(f, &order);
    let (alloc, spills) = allocate(&iv, &WORDS, |v| !f.reals.contains(&v));
    let (real_alloc, real_spills) = allocate(&iv, &REALS, |v| f.reals.contains(&v));
    let has_call = !iv.calls.is_empty();
    let out_words = f
        .blocks
        .iter()
        .flat_map(|b| &b.insts)
        .filter_map(|i| match i {
            Inst::Call { stack, .. } => stack.iter().map(|s| s.word + s.words()).max(),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    // Lay out the frame.
    let mut at = out_words * 3;
    let spill_base = at;
    at += spills as i64 * 3;
    let real_base = at;
    at += real_spills as i64 * 6;
    let mut slots = Vec::new();
    for s in &f.slots {
        at = align_to(at, s.align);
        slots.push(at);
        at += s.size;
    }
    at = align_to(at, 3);
    let mut used: Vec<&'static str> = WORDS
        .saved
        .iter()
        .chain(REALS.saved)
        .copied()
        .filter(|r| {
            alloc
                .values()
                .chain(real_alloc.values())
                .any(|l| matches!(l, Result2::Reg(x) if x == r))
        })
        .collect();
    if has_call {
        used.insert(0, "ra");
    }
    let mut saved = Vec::new();
    for r in used {
        saved.push((r, at));
        at += saving(r).0;
    }
    let frame = align_to(at + if f.variadic { 18 } else { 0 }, 24);
    if frame > i64::from(Imm15::MAX) {
        return Err(Diagnostic::general(format!(
            "{}: the stack frame of {frame} trytes is too large",
            f.name
        )));
    }
    let place = |base: i64, size: i64| {
        move |(v, r): (V, Result2)| match r {
            Result2::Reg(r) => (v, Loc::Reg(r)),
            Result2::Spill(i) => (v, Loc::Spill(base + size * i as i64)),
        }
    };
    let loc = alloc
        .into_iter()
        .map(place(spill_base, 3))
        .chain(real_alloc.into_iter().map(place(real_base, 6)))
        .collect();
    let mut labels = HashMap::new();
    for &b in &order {
        *counter += 1;
        labels.insert(b, format!("__B{counter}"));
    }
    let mut e = Emitter {
        f,
        items: Vec::new(),
        loc,
        frame,
        slots,
        saved,
        labels,
        exit: None,
        constants,
        debug,
        at: At::default(),
    };
    e.prologue();
    for (i, &b) in order.iter().enumerate() {
        let next = order.get(i + 1).copied();
        if i > 0 {
            e.items.push(Item::Label(e.labels[&b].clone()));
        }
        for inst in &f.blocks[b].insts {
            e.locate(f.line_of(inst));
            e.inst(inst);
        }
        e.locate(f.blocks[b].at);
        e.term(&f.blocks[b].term, next);
    }
    Ok(e.finish())
}

impl Emitter<'_> {
    /// Says that what follows comes from the source line `at`, if it is known.
    fn locate(&mut self, at: At) {
        if !self.debug || at == At(0) || at == self.at {
            return;
        }
        let (file, line) = &self.f.places[at.0 - 1];
        let known = self.at.0 > 0 && self.f.places[self.at.0 - 1].0 == *file;
        let file = if known {
            String::new()
        } else {
            format!(", {}", crate::lex::quote(file.as_bytes()))
        };
        self.items
            .push(Item::Raw(format!("        .loc    {line}{file}\n")));
        self.at = at;
    }

    fn line(&mut self, text: impl Into<String>) {
        let text = text.into();
        let words = if let Some(rest) = text.strip_prefix("LI ") {
            let k: i128 = rest
                .rsplit(", ")
                .next()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            if k.abs() <= LI_ONE { 1 } else { 2 }
        } else if text.starts_with("LA ") {
            2
        } else {
            1
        };
        self.items.push(Item::Line(text, words));
    }

    fn prologue(&mut self) {
        let name = self.f.name.clone();
        let mut head = String::new();
        if self.f.is_static {
            head.push('\n');
        } else {
            let _ = writeln!(head, "\n        .global {name}");
        }
        self.items.push(Item::Raw(head));
        self.items.push(Item::Label(name));
        // The first place is that of the function.
        self.locate(At(self.f.places.len().min(1)));
        if self.frame > 0 {
            self.line(format!("ADDI sp, sp, {}", -self.frame));
        }
        for (r, off) in self.saved.clone() {
            self.line(format!("{} {r}, {off}(sp)", saving(r).1));
        }
        if self.f.variadic {
            for (i, a) in ARGS.iter().enumerate() {
                self.line(format!("SW {a}, {}(sp)", self.frame - 18 + 3 * i as i64));
            }
        }
    }

    fn epilogue(&mut self) {
        // A long epilogue is written once; later returns jump to it.
        if let Some(l) = &self.exit {
            self.line(format!("J {l}"));
            return;
        }
        if self.saved.len() > 1 {
            let label = format!("{}x", self.labels[&0]);
            self.items.push(Item::Label(label.clone()));
            self.exit = Some(label);
        }
        for (r, off) in self.saved.clone() {
            self.line(format!("{} {r}, {off}(sp)", saving(r).2));
        }
        if self.frame > 0 {
            self.line(format!("ADDI sp, sp, {}", self.frame));
        }
        self.line("RET");
    }

    /// The register holding operand `o`, loading it into `scratch` if needed.
    fn read(&mut self, o: Operand, scratch: &'static str) -> &'static str {
        match o {
            Operand::K(0) => "zero",
            Operand::K(k) => {
                self.line(format!("LI {scratch}, {k}"));
                scratch
            }
            Operand::F(slot, off) => {
                self.line(format!("ADDI {scratch}, sp, {}", self.slots[slot] + off));
                scratch
            }
            Operand::V(v) => match self.loc.get(&v).copied() {
                Some(Loc::Reg(r)) => r,
                Some(Loc::Spill(off)) => {
                    self.line(format!("LW {scratch}, {off}(sp)"));
                    scratch
                }
                // A value that is never live is never read.
                None => "zero",
            },
            Operand::R(_) => unreachable!("a real is not in a word"),
        }
    }

    /// The register holding the real `o`, loading it into `scratch` if needed.
    fn read_real(&mut self, o: Operand, scratch: &'static str) -> &'static str {
        match o {
            Operand::V(v) => match self.loc.get(&v).copied() {
                Some(Loc::Reg(r)) => r,
                Some(Loc::Spill(off)) => {
                    self.line(format!("FLD {scratch}, {off}(sp)"));
                    scratch
                }
                None => "f0",
            },
            Operand::R(F54::ZERO) => "f0",
            Operand::R(x) => {
                self.real_constant(scratch, x);
                scratch
            }
            Operand::K(_) | Operand::F(..) => unreachable!("a word is not a real"),
        }
    }

    /// Loads a constant into `r`, by way of `t5`.
    fn real_constant(&mut self, r: &str, x: F54) {
        let whole = real::to_integer(x).filter(|k| k.abs() <= LI_ONE);
        if let Some(k) = whole.filter(|k| real::from_integer(*k, Format::F54) == x) {
            self.line(format!("LI t5, {k}"));
            self.line(format!("WTOF.D {r}, t5"));
            return;
        }
        let next = self.constants.len() + 1;
        let n = *self.constants.entry(x).or_insert(next);
        self.line(format!("LA t5, __R{n}"));
        self.line(format!("FLD {r}, 0(t5)"));
    }

    /// Moves the real `o` into register `r`.
    fn move_real(&mut self, r: &str, o: Operand) {
        match o {
            Operand::R(x) if x != F54::ZERO => self.real_constant(r, x),
            Operand::V(v) if matches!(self.loc.get(&v), Some(Loc::Spill(_))) => {
                if let Some(Loc::Spill(off)) = self.loc.get(&v).copied() {
                    self.line(format!("FLD {r}, {off}(sp)"));
                }
            }
            o => {
                let x = self.read_real(o, "f12");
                if x != r {
                    self.line(format!("FMV {r}, {x}"));
                }
            }
        }
    }

    /// The memory operand `base + off`, with the base in `t5` if it needs a
    /// register.
    fn place(&mut self, base: Operand, off: i64) -> String {
        if let Operand::F(slot, o) = base {
            let at = self.slots[slot] + o + off;
            if at.abs() <= i64::from(Imm15::MAX) {
                return format!("{at}(sp)");
            }
        }
        let r = self.read(base, "t5");
        format!("{off}({r})")
    }

    /// The register to compute `v` into.
    fn target(&self, v: V) -> &'static str {
        match self.loc.get(&v) {
            Some(Loc::Reg(r)) => r,
            _ if self.f.reals.contains(&v) => "f12",
            _ => "t4",
        }
    }

    /// Stores `v` if it is spilled, after it was computed into its target.
    fn written(&mut self, v: V) {
        if let Some(Loc::Spill(off)) = self.loc.get(&v).copied() {
            let real = self.f.reals.contains(&v);
            let store = if real { "FSD f12" } else { "SW t4" };
            self.line(format!("{store}, {off}(sp)"));
        }
    }

    /// Moves operand `o` into register `r`.
    fn move_to(&mut self, r: &str, o: Operand) {
        match o {
            Operand::K(k) => self.line(format!("LI {r}, {k}")),
            Operand::F(slot, off) => {
                self.line(format!("ADDI {r}, sp, {}", self.slots[slot] + off));
            }
            Operand::V(v) => match self.loc.get(&v).copied() {
                Some(Loc::Reg(x)) if x == r => {}
                Some(Loc::Reg(x)) => self.line(format!("MV {r}, {x}")),
                Some(Loc::Spill(off)) => self.line(format!("LW {r}, {off}(sp)")),
                None => self.line(format!("LI {r}, 0")),
            },
            Operand::R(_) => unreachable!("a real is not in a word"),
        }
    }

    #[allow(clippy::too_many_lines)]
    fn inst(&mut self, inst: &Inst) {
        match inst {
            Inst::Bin { dst, op, a, b } => {
                let (mut a, mut b) = (*a, *b);
                if matches!(a, Operand::K(_)) && !matches!(b, Operand::K(_)) && op.commutative() {
                    core::mem::swap(&mut a, &mut b);
                }
                let rd = self.target(*dst);
                match op {
                    Alu::R(r) => {
                        let imm = match (r, b) {
                            (RegOp::Sub, Operand::K(k)) if (-k).abs() <= i128::from(Imm15::MAX) => {
                                Some(("ADDI".to_string(), -k))
                            }
                            (_, Operand::K(k)) if k.abs() <= i128::from(Imm15::MAX) => {
                                immediate_form(*r).map(|m| (m.to_string(), k))
                            }
                            _ => None,
                        };
                        let ra = self.read(a, "t4");
                        if let Some((m, k)) = imm {
                            self.line(format!("{m} {rd}, {ra}, {k}"));
                        } else {
                            let rb = self.read(b, "t5");
                            self.line(format!("{} {rd}, {ra}, {rb}", r.opcode().mnemonic()));
                        }
                    }
                    Alu::Div(_) | Alu::Rem(_) => {
                        let ra = self.read(a, "t4");
                        let rb = self.read(b, "t5");
                        self.line(format!("{} {rd}, {ra}, {rb}", op.mnemonic()));
                    }
                    Alu::Bmul(w) | Alu::Bmulh(w) => {
                        let ra = self.read(a, "t4");
                        let rb = self.read(b, "t5");
                        self.line(format!("{} {rd}, {ra}, {rb}, {}", op.mnemonic(), w.bits()));
                    }
                }
                self.written(*dst);
            }
            Inst::Wrap { dst, width, a } => {
                let rd = self.target(*dst);
                let ra = self.read(*a, "t4");
                let m = if width.is_signed() { "WRAPS" } else { "WRAPU" };
                self.line(format!("{m} {rd}, {ra}, {}", width.bits()));
                self.written(*dst);
            }
            Inst::Copy { dst, a } => {
                let rd = self.target(*dst);
                if self.f.reals.contains(dst) {
                    self.move_real(rd, *a);
                } else {
                    self.move_to(rd, *a);
                }
                self.written(*dst);
            }
            Inst::Addr { dst, sym, off } => {
                let rd = self.target(*dst);
                let x = match off {
                    0 => sym.clone(),
                    o if *o > 0 => format!("{sym} + {o}"),
                    o => format!("{sym} - {}", -o),
                };
                self.line(format!("LA {rd}, {x}"));
                self.written(*dst);
            }
            Inst::Frame { dst, slot, off } => {
                let rd = self.target(*dst);
                self.line(format!("ADDI {rd}, sp, {}", self.slots[*slot] + off));
                self.written(*dst);
            }
            Inst::Load { dst, op, base, off } => {
                let rd = self.target(*dst);
                let at = self.place(*base, *off);
                self.line(format!("{} {rd}, {at}", op.opcode().mnemonic()));
                self.written(*dst);
            }
            Inst::Store {
                op, val, base, off, ..
            } => {
                let rv = self.read(*val, "t4");
                let at = self.place(*base, *off);
                self.line(format!("{} {rv}, {at}", op.opcode().mnemonic()));
            }
            Inst::Param { dst, index } => {
                let rd = self.target(*dst);
                if *index < 6 {
                    if rd != ARGS[*index] {
                        self.line(format!("MV {rd}, {}", ARGS[*index]));
                    }
                } else {
                    let off = self.frame + 3 * (*index as i64 - 6);
                    self.line(format!("LW {rd}, {off}(sp)"));
                }
                self.written(*dst);
            }
            Inst::VaBase { dst } => {
                let rd = self.target(*dst);
                self.line(format!("ADDI {rd}, sp, {}", self.frame - 18));
                self.written(*dst);
            }
            Inst::ThreadPointer { dst } => {
                let rd = self.target(*dst);
                self.line(format!("MV {rd}, tp"));
                self.written(*dst);
            }
            Inst::Real { .. }
            | Inst::Fcmp { .. }
            | Inst::Ftow { .. }
            | Inst::Wtof { .. }
            | Inst::LoadReal { .. }
            | Inst::StoreReal { .. }
            | Inst::ParamReal { .. } => self.real(inst),
            Inst::Call {
                dsts,
                callee,
                args,
                reals,
                stack,
                ..
            } => {
                for s in stack {
                    let at = 3 * s.word;
                    if let Some(format) = s.format {
                        let r = self.read_real(s.val, "f12");
                        self.line(format!("{} {r}, {at}(sp)", store(format)));
                    } else {
                        let r = self.read(s.val, "t4");
                        self.line(format!("SW {r}, {at}(sp)"));
                    }
                }
                for (i, a) in args.iter().enumerate() {
                    self.move_to(ARGS[i], *a);
                }
                for (i, a) in reals.iter().enumerate() {
                    self.move_real(REAL_ARGS[i], *a);
                }
                match callee {
                    Callee::Direct(s) => self.line(format!("CALL {s}")),
                    Callee::Indirect(o) => {
                        let r = self.read(*o, "t5");
                        self.line(format!("JALR ra, {r}, 0"));
                    }
                }
                if let [d] = dsts[..]
                    && self.f.reals.contains(&d)
                {
                    match self.loc.get(&d).copied() {
                        Some(Loc::Reg("f1")) | None => {}
                        Some(Loc::Reg(r)) => self.line(format!("FMV {r}, f1")),
                        Some(Loc::Spill(off)) => self.line(format!("FSD f1, {off}(sp)")),
                    }
                    return;
                }
                for (i, d) in dsts.iter().enumerate() {
                    match self.loc.get(d).copied() {
                        Some(Loc::Reg(r)) if r == ARGS[i] => {}
                        Some(Loc::Reg(r)) => self.line(format!("MV {r}, {}", ARGS[i])),
                        Some(Loc::Spill(off)) => self.line(format!("SW {}, {off}(sp)", ARGS[i])),
                        None => {}
                    }
                }
            }
        }
    }

    /// The instructions of extension "F" (spec §13.5, §13.6).
    fn real(&mut self, inst: &Inst) {
        match inst {
            Inst::Real {
                dst,
                op,
                format,
                a,
                b,
            } => {
                let rd = self.target(*dst);
                let ra = self.read_real(*a, "f12");
                let rb = self.read_real(*b, "f13");
                let name = op.opcode().mnemonic();
                self.line(format!("{name}{} {rd}, {ra}, {rb}", format.suffix()));
                self.written(*dst);
            }
            Inst::Fcmp { dst, a, b } => {
                let rd = self.target(*dst);
                let ra = self.read_real(*a, "f12");
                let rb = self.read_real(*b, "f13");
                self.line(format!("FCMP {rd}, {ra}, {rb}"));
                self.written(*dst);
            }
            Inst::Ftow { dst, a } => {
                let rd = self.target(*dst);
                let ra = self.read_real(*a, "f12");
                self.line(format!("FTOW {rd}, {ra}"));
                self.written(*dst);
            }
            Inst::Wtof { dst, format, a } => {
                let rd = self.target(*dst);
                let ra = self.read(*a, "t4");
                self.line(format!("WTOF{} {rd}, {ra}", format.suffix()));
                self.written(*dst);
            }
            Inst::LoadReal {
                dst,
                format,
                base,
                off,
            } => {
                let rd = self.target(*dst);
                let at = self.place(*base, *off);
                self.line(format!("{} {rd}, {at}", load(*format)));
                self.written(*dst);
            }
            Inst::StoreReal {
                format,
                val,
                base,
                off,
                ..
            } => {
                let rv = self.read_real(*val, "f12");
                let at = self.place(*base, *off);
                self.line(format!("{} {rv}, {at}", store(*format)));
            }
            Inst::ParamReal { dst, place } => {
                let rd = self.target(*dst);
                match place {
                    RealPlace::Register(i) => {
                        if rd != REAL_ARGS[*i] {
                            self.line(format!("FMV {rd}, {}", REAL_ARGS[*i]));
                        }
                    }
                    RealPlace::Stack(word, format) => {
                        let off = self.frame + 3 * word;
                        self.line(format!("{} {rd}, {off}(sp)", load(*format)));
                    }
                }
                self.written(*dst);
            }
            _ => unreachable!("not of reals"),
        }
    }

    fn term(&mut self, t: &Term, next: Option<B>) {
        match t {
            Term::Jump(b) => {
                if Some(*b) != next {
                    let l = self.labels[b].clone();
                    self.line(format!("J {l}"));
                }
            }
            Term::Branch { a, b, targets } => {
                let (ra, rb) = match (*a, *b) {
                    (x, Operand::K(k)) if k != 0 && k.abs() <= i128::from(Imm15::MAX) => {
                        let r = self.read(x, "t4");
                        self.line(format!("CMPI t5, {r}, {k}"));
                        ("t5", "zero")
                    }
                    (Operand::K(k), y) if k != 0 && k.abs() <= i128::from(Imm15::MAX) => {
                        let r = self.read(y, "t4");
                        self.line(format!("CMPI t5, {r}, {k}"));
                        ("zero", "t5")
                    }
                    (x, y) => (self.read(x, "t4"), self.read(y, "t5")),
                };
                let targets = targets.map(|b| self.labels[&b].clone());
                let next = next.map(|b| self.labels[&b].clone());
                self.items.push(Item::Branch {
                    a: ra.into(),
                    b: rb.into(),
                    targets,
                    next,
                });
            }
            Term::Ret(words) => {
                for (i, w) in words.iter().enumerate() {
                    if self.f.is_real(*w) {
                        self.move_real(REAL_ARGS[i], *w);
                    } else {
                        self.move_to(ARGS[i], *w);
                    }
                }
                self.epilogue();
            }
        }
    }

    /// Lays out the branches, short where every target is within reach of
    /// a `B3` offset, and writes the text.
    fn finish(self) -> String {
        let long = |targets: &[String; 3], next: &Option<String>| -> Vec<String> {
            let mut v: Vec<String> = Vec::new();
            for t in targets {
                if Some(t) != next.as_ref() && !v.contains(t) {
                    v.push(t.clone());
                }
            }
            v
        };
        // Addresses with every branch in its long form; shortening a branch
        // only brings others closer to their targets.
        let mut addr = HashMap::new();
        let mut at = 0;
        let mut item_addr = Vec::new();
        for item in &self.items {
            item_addr.push(at);
            match item {
                Item::Label(l) => {
                    addr.insert(l.clone(), at);
                }
                Item::Raw(_) => {}
                Item::Line(_, w) => at += w,
                Item::Branch { targets, next, .. } => at += 1 + long(targets, next).len() as i64,
            }
        }
        let mut s = String::new();
        for (i, item) in self.items.iter().enumerate() {
            match item {
                Item::Raw(text) => s.push_str(text),
                Item::Label(l) => {
                    let _ = writeln!(s, "{l}:");
                }
                Item::Line(text, _) => {
                    let _ = writeln!(s, "        {text}");
                }
                Item::Branch {
                    a,
                    b,
                    targets,
                    next,
                } => {
                    let here = item_addr[i];
                    let short = targets.iter().all(|t| {
                        addr.get(t)
                            .is_some_and(|x: &i64| (x - here).abs() <= B3_REACH)
                    });
                    if short {
                        let _ = writeln!(
                            s,
                            "        B3 {a}, {b}, {}, {}, {}",
                            targets[0], targets[1], targets[2]
                        );
                    } else {
                        let stubs = long(targets, next);
                        let off = |t: &String| -> i64 {
                            stubs
                                .iter()
                                .position(|x| x == t)
                                .map_or(stubs.len() as i64 + 1, |p| p as i64 + 1)
                        };
                        let _ = writeln!(
                            s,
                            "        B3 {a}, {b}, +{}, +{}, +{}",
                            off(&targets[0]),
                            off(&targets[1]),
                            off(&targets[2])
                        );
                        for t in stubs {
                            let _ = writeln!(s, "        J {t}");
                        }
                    }
                }
            }
        }
        s
    }
}

/// The load of a real of a format.
const fn load(f: Format) -> &'static str {
    match f {
        Format::F27 => "FLW",
        Format::F54 => "FLD",
    }
}

/// The store of a real of a format.
const fn store(f: Format) -> &'static str {
    match f {
        Format::F27 => "FSW",
        Format::F54 => "FSD",
    }
}

/// The immediate form of a register operation, if it has one (spec §5.2, §6.4).
fn immediate_form(op: RegOp) -> Option<&'static str> {
    Some(match op {
        RegOp::Add => "ADDI",
        RegOp::Cmp => "CMPI",
        RegOp::Sh => "SHI",
        RegOp::Tmin => "TMINI",
        RegOp::Tmax => "TMAXI",
        RegOp::Tmul => "TMULI",
        RegOp::Tsum => "TSUMI",
        RegOp::Tcons => "TCONSI",
        RegOp::Band => "BANDI",
        RegOp::Bor => "BORI",
        RegOp::Bxor => "BXORI",
        RegOp::Bsh => "BSHI",
        _ => return None,
    })
}
