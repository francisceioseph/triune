//! IR generation: the typed AST to SSA form.
//!
//! SSA is built directly from the AST with the algorithm of Braun et al.,
//! "Simple and Efficient Construction of Static Single Assignment Form"
//! (CC 2013), as ADR-0022 decides: each scalar local whose address is not
//! taken is a variable; writing it records its current value in the block,
//! and reading it looks the value up through the predecessors, creating φ
//! functions where control merges. Blocks are *sealed* once all their
//! predecessors are known. Trivial φ functions are removed by
//! [`crate::opt`].
//!
//! The C types are lowered here, following spec chapters 6 and 11: binary
//! values are wrapped to their width after each operation, 64-bit values
//! become pairs of 32-bit halves (spec §6.11), and memory accesses use the
//! octet layout of spec §11.1 and §11.2. A ternary real is one value, of the
//! class of the registers for them.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use tisa::instruction::{DivMode, LoadOp, RealOp, RegOp, StoreOp, Width};
use tisa::real::{F54, Format};

use crate::ast::{BinOp, Const, Expr, ExprKind, FuncDef, Init, Stmt, Storage, UnOp, Unit};
use crate::diag::{Diagnostic, Pos, Result};
use crate::ir::{
    Alu, At, B, Block, Callee, Data, Function, Inst, Module, Operand, Phi, RealPlace, Slot,
    StackArg, Term, V,
};
use crate::parse::string_label;
use crate::types::{Bits, Ty, Type, all_binary};

/// Lowers a translation unit to IR.
///
/// # Errors
///
/// Returns an error for a construct the code generator does not support.
pub fn lower(unit: &Unit) -> Result<Module> {
    let mut m = Module::default();
    for f in &unit.funcs {
        m.funcs.push(Gen::function(f)?);
    }
    for (i, s) in unit.strings.iter().enumerate() {
        m.data.push(Data {
            label: string_label(i),
            is_static: true,
            section: ".rodata",
            align: 1,
            size: s.len() as i64,
            items: vec![(
                0,
                s.len() as i64,
                format!(".ascii {}", crate::lex::quote(s)),
            )],
        });
    }
    for g in &unit.globals {
        let section = match (&g.init, g.is_const) {
            (None, _) => ".bss",
            (Some(_), true) => ".rodata",
            (Some(_), false) => ".data",
        };
        let mut items = Vec::new();
        for (off, ty, c) in g.init.iter().flatten() {
            items.push((*off, ty.size(), data_directive(ty, c)));
        }
        items.sort_by_key(|i| i.0);
        m.data.push(Data {
            label: g.label.clone(),
            is_static: g.is_static,
            section,
            align: g.ty.align(),
            size: g.ty.size(),
            items,
        });
    }
    Ok(m)
}

/// The directive that emits a constant of type `ty`.
fn data_directive(ty: &Type, c: &Const) -> String {
    let v = match c {
        Const::Int(v) => v.to_string(),
        Const::Addr(l, 0) => l.clone(),
        Const::Addr(l, o) if *o > 0 => format!("{l} + {o}"),
        Const::Addr(l, o) => format!("{l} - {}", -o),
        Const::Ternary(v) => {
            if ty.real_format() == Some(Format::F27) {
                return format!(".word {}", v.to_f27());
            }
            let (high, low) = v.to_words();
            return format!(".word {low}, {high}");
        }
    };
    let d = if ty.is_ternary() {
        if matches!(ty, Type::Tword) {
            ".word"
        } else {
            ".tryte"
        }
    } else {
        match ty.size() {
            1 => ".octet",
            2 => ".o16",
            4 => ".o32",
            _ => ".o64",
        }
    };
    format!("{d} {v}")
}

/// How the arguments of a function are given places (spec §11.5).
#[derive(Default)]
struct Places {
    words: usize,
    reals: usize,
    stack: i64,
}

impl Places {
    /// The place of the next word: 0 … 5 are `a0` … `a5`, then the stack.
    /// A variadic argument after one on the stack is there too, so that a
    /// `va_list` finds them all in a row.
    fn word(&mut self, variadic: bool) -> usize {
        if self.words < 6 && !(variadic && self.stack > 0) {
            self.words += 1;
            return self.words - 1;
        }
        self.stack += 1;
        5 + usize::try_from(self.stack).expect("counted from 0")
    }

    fn real(&mut self, format: Format) -> RealPlace {
        if self.reals < 6 {
            self.reals += 1;
            return RealPlace::Register(self.reals - 1);
        }
        let word = self.stack;
        self.stack += match format {
            Format::F27 => 1,
            Format::F54 => 2,
        };
        RealPlace::Stack(word, format)
    }
}

/// The arguments of a call, in their places.
#[derive(Default)]
struct Args {
    places: Places,
    words: Vec<Operand>,
    reals: Vec<Operand>,
    stack: Vec<StackArg>,
}

impl Args {
    fn word(&mut self, val: Operand, variadic: bool) {
        match self.places.word(variadic) {
            0..=5 => self.words.push(val),
            i => self.stack.push(StackArg {
                word: i as i64 - 6,
                val,
                format: None,
            }),
        }
    }

    fn real(&mut self, val: Operand, format: Format) {
        match self.places.real(format) {
            RealPlace::Register(_) => self.reals.push(val),
            RealPlace::Stack(word, format) => self.stack.push(StackArg {
                word,
                val,
                format: Some(format),
            }),
        }
    }
}

/// A C value in IR terms.
#[derive(Clone, Copy, Debug)]
enum Val {
    /// No value (`void`).
    None,
    /// One word, or a ternary real.
    W(Operand),
    /// A 64-bit value: low and high halves.
    P(Operand, Operand),
    /// A structure: its address.
    M(Operand),
}

impl Val {
    fn w(self) -> Operand {
        match self {
            Self::W(o) | Self::M(o) => o,
            Self::P(lo, _) => lo,
            Self::None => Operand::K(0),
        }
    }

    fn p(self) -> (Operand, Operand) {
        match self {
            Self::P(lo, hi) => (lo, hi),
            Self::W(o) | Self::M(o) => (o, Operand::K(0)),
            Self::None => (Operand::K(0), Operand::K(0)),
        }
    }
}

/// Where a local variable lives.
#[derive(Clone, Debug)]
enum Loc {
    /// In SSA variables: one, or two for a 64-bit value.
    Ssa(Vec<usize>),
    /// In a stack slot.
    Slot(usize),
    /// In memory at an address held in a value (a structure passed by reference).
    Indirect(Operand),
}

/// An lvalue.
#[derive(Clone, Debug)]
enum Place {
    Ssa(Vec<usize>),
    Mem(Operand, i64),
    /// Bits of the storage unit at an address and offset.
    Bits(Operand, i64, Bits),
}

const K0: Operand = Operand::K(0);
const R0: Operand = Operand::R(F54::ZERO);

fn width(bits: u8, signed: bool) -> Width {
    if signed {
        Width::signed(bits)
    } else {
        Width::unsigned(bits)
    }
    .expect("1 … 32 bits")
}

/// The constant `v` of a 64-bit type, as halves (spec §6.11).
const fn pair_const(v: i128) -> (Operand, Operand) {
    (
        Operand::K(v.rem_euclid(1 << 32)),
        Operand::K(v.div_euclid(1 << 32)),
    )
}

struct Gen {
    f: Function,
    cur: B,
    done: Vec<bool>,
    sealed: Vec<bool>,
    preds: Vec<Vec<B>>,
    defs: HashMap<(usize, B), Operand>,
    incomplete: HashMap<B, Vec<(usize, V)>>,
    vars: usize,
    real_vars: HashSet<usize>,
    locs: Vec<Loc>,
    breaks: Vec<B>,
    continues: Vec<B>,
    labels: HashMap<String, B>,
    cases: Vec<HashMap<usize, B>>,
    ret: Ty,
    hidden: Option<Operand>,
    /// Where the first variadic argument is, from the saved `a0`, in words.
    named_words: usize,
    /// The source line of what is lowered now.
    at: At,
}

impl Gen {
    fn function(fd: &FuncDef) -> Result<Function> {
        let ft = fd.ty.func().expect("a function");
        let mut g = Self {
            f: Function {
                name: fd.label.clone(),
                is_static: fd.is_static,
                variadic: ft.variadic,
                blocks: Vec::new(),
                slots: Vec::new(),
                values: 0,
                reals: HashSet::new(),
                places: Vec::new(),
                lines: HashMap::new(),
            },
            at: At::default(),
            cur: 0,
            done: Vec::new(),
            sealed: Vec::new(),
            preds: Vec::new(),
            defs: HashMap::new(),
            incomplete: HashMap::new(),
            vars: 0,
            real_vars: HashSet::new(),
            locs: Vec::new(),
            breaks: Vec::new(),
            continues: Vec::new(),
            labels: HashMap::new(),
            cases: Vec::new(),
            ret: ft.ret.clone(),
            hidden: None,
            named_words: 0,
        };
        g.go_to(&fd.pos);
        let entry = g.new_block();
        g.seal(entry);
        g.cur = entry;
        for v in &fd.locals {
            let loc = if v.in_memory() {
                Loc::Slot(g.slot(v.ty.size().max(1), v.ty.align()))
            } else {
                Loc::Ssa(g.vars_for(&v.ty))
            };
            g.locs.push(loc);
        }
        g.params(fd);
        for s in &fd.body {
            g.stmt(s)?;
        }
        if !g.done[g.cur] {
            // Falling off the end returns 0: C requires it of main (C11
            // §5.1.2.2.3), and for other functions the value is unspecified.
            let zeros = g.zeros();
            g.terminate(Term::Ret(zeros));
        }
        for b in 0..g.f.blocks.len() {
            if !g.sealed[b] {
                g.seal(b);
            }
        }
        Ok(g.f)
    }

    // ----- blocks and SSA construction -----

    fn new_block(&mut self) -> B {
        self.f.blocks.push(Block {
            phis: Vec::new(),
            insts: Vec::new(),
            term: Term::Ret(Vec::new()),
            at: At::default(),
        });
        self.done.push(false);
        self.sealed.push(false);
        self.preds.push(Vec::new());
        self.f.blocks.len() - 1
    }

    fn new_var(&mut self) -> usize {
        self.vars += 1;
        self.vars - 1
    }

    /// The variables that hold a scalar.
    fn vars_for(&mut self, ty: &Type) -> Vec<usize> {
        let n = if ty.is_pair() { 2 } else { 1 };
        let vars: Vec<usize> = (0..n).map(|_| self.new_var()).collect();
        if ty.is_ternary_real() {
            self.real_vars.extend(&vars);
        }
        vars
    }

    /// What a function returns when it ends without a value.
    fn zeros(&self) -> Vec<Operand> {
        if self.ret.is_void() {
            Vec::new()
        } else if self.ret.is_ternary_real() {
            vec![R0]
        } else {
            vec![K0; self.ret.words()]
        }
    }

    fn slot(&mut self, size: i64, align: i64) -> usize {
        self.f.slots.push(Slot { size, align });
        self.f.slots.len() - 1
    }

    /// Ends the current block with `t` and continues in a new, unreachable block.
    fn terminate(&mut self, t: Term) {
        if self.done[self.cur] {
            return;
        }
        for s in t.succs() {
            if !self.preds[s].contains(&self.cur) {
                self.preds[s].push(self.cur);
            }
        }
        self.f.blocks[self.cur].term = t;
        self.f.blocks[self.cur].at = self.at;
        self.done[self.cur] = true;
        let dead = self.new_block();
        self.seal(dead);
        self.cur = dead;
    }

    /// Jumps to `b` and continues there.
    fn jump_to(&mut self, b: B) {
        self.terminate(Term::Jump(b));
        self.cur = b;
    }

    fn write_var(&mut self, var: usize, b: B, v: Operand) {
        self.defs.insert((var, b), v);
    }

    fn read_var(&mut self, var: usize, b: B) -> Operand {
        if let Some(v) = self.defs.get(&(var, b)) {
            return *v;
        }
        let v = if !self.sealed[b] {
            let phi = self.new_phi(var, b);
            self.incomplete.entry(b).or_default().push((var, phi));
            Operand::V(phi)
        } else if self.preds[b].len() == 1 {
            let p = self.preds[b][0];
            self.read_var(var, p)
        } else if self.preds[b].is_empty() {
            // Read before any write: the value is unspecified.
            if self.real_vars.contains(&var) {
                R0
            } else {
                K0
            }
        } else {
            let phi = self.new_phi(var, b);
            self.write_var(var, b, Operand::V(phi));
            self.add_phi_operands(var, phi, b);
            Operand::V(phi)
        };
        self.write_var(var, b, v);
        v
    }

    fn new_phi(&mut self, var: usize, b: B) -> V {
        let dst = if self.real_vars.contains(&var) {
            self.f.new_real()
        } else {
            self.f.new_value()
        };
        self.f.blocks[b].phis.push(Phi {
            dst,
            args: Vec::new(),
        });
        dst
    }

    fn add_phi_operands(&mut self, var: usize, phi: V, b: B) {
        for p in self.preds[b].clone() {
            let o = self.read_var(var, p);
            let block = &mut self.f.blocks[b];
            let phi = block
                .phis
                .iter_mut()
                .find(|x| x.dst == phi)
                .expect("the phi");
            phi.args.push((p, o));
        }
    }

    fn seal(&mut self, b: B) {
        if self.sealed[b] {
            return;
        }
        for (var, phi) in self.incomplete.remove(&b).unwrap_or_default() {
            self.add_phi_operands(var, phi, b);
        }
        self.sealed[b] = true;
    }

    // ----- instructions -----

    /// Lowers what is at `pos` from now on. Returns where it was before.
    fn go_to(&mut self, pos: &Pos) -> At {
        let before = self.at;
        let same = |(file, line): &(Rc<str>, u32)| *line == pos.line && *file == pos.file;
        let places = &mut self.f.places;
        // Most often the last one, or one of those before it.
        let n = places.iter().rposition(same).unwrap_or_else(|| {
            places.push((pos.file.clone(), pos.line));
            places.len() - 1
        });
        self.at = At(n + 1);
        before
    }

    fn emit(&mut self, i: Inst) {
        if let Some(v) = i.dst() {
            self.f.lines.insert(v, self.at);
        }
        self.f.blocks[self.cur].insts.push(i);
    }

    fn value(&mut self, make: impl FnOnce(V) -> Inst) -> Operand {
        let v = self.f.new_value();
        self.emit(make(v));
        Operand::V(v)
    }

    fn real_value(&mut self, make: impl FnOnce(V) -> Inst) -> Operand {
        let v = self.f.new_real();
        self.emit(make(v));
        Operand::V(v)
    }

    fn real_op(&mut self, op: RealOp, format: Format, a: Operand, b: Operand) -> Operand {
        self.real_value(|dst| Inst::Real {
            dst,
            op,
            format,
            a,
            b,
        })
    }

    fn bin(&mut self, op: Alu, a: Operand, b: Operand) -> Operand {
        self.value(|dst| Inst::Bin { dst, op, a, b })
    }

    fn r(&mut self, op: RegOp, a: Operand, b: Operand) -> Operand {
        self.bin(Alu::R(op), a, b)
    }

    fn wrap(&mut self, a: Operand, bits: u8, signed: bool) -> Operand {
        let width = width(bits, signed);
        self.value(|dst| Inst::Wrap { dst, width, a })
    }

    fn load(&mut self, op: LoadOp, base: Operand, off: i64) -> Operand {
        self.value(|dst| Inst::Load { dst, op, base, off })
    }

    fn store(&mut self, op: StoreOp, val: Operand, base: Operand, off: i64) {
        let at = self.at;
        self.emit(Inst::Store {
            op,
            val,
            base,
            off,
            at,
        });
    }

    fn frame(&mut self, slot: usize) -> Operand {
        self.value(|dst| Inst::Frame { dst, slot, off: 0 })
    }

    fn call_words(&mut self, callee: Callee, args: Vec<Operand>, results: usize) -> Vec<Operand> {
        let dsts: Vec<V> = (0..results).map(|_| self.f.new_value()).collect();
        let mut placed = Args::default();
        for a in args {
            placed.word(a, false);
        }
        self.call_placed(callee, placed, dsts)
    }

    fn call_placed(&mut self, callee: Callee, args: Args, dsts: Vec<V>) -> Vec<Operand> {
        let at = self.at;
        self.emit(Inst::Call {
            dsts: dsts.clone(),
            callee,
            args: args.words,
            reals: args.reals,
            stack: args.stack,
            at,
        });
        dsts.into_iter().map(Operand::V).collect()
    }

    /// `a + off` as an address.
    fn offset(&mut self, a: Operand, off: i64) -> Operand {
        if off == 0 {
            a
        } else {
            self.r(RegOp::Add, a, Operand::K(off.into()))
        }
    }

    // ----- types -----

    /// Wraps a binary value to the range of `ty` (spec §11.1).
    fn wrap_binary(&mut self, v: Operand, ty: &Type) -> Operand {
        if matches!(ty, Type::Bool) {
            return self.nonzero(v);
        }
        self.wrap(v, ty.bits(), ty.is_signed())
    }

    /// Wraps a ternary value to the width of `ty` (spec §11.7).
    fn wrap_ternary(&mut self, v: Operand, ty: &Type) -> Operand {
        let n = ty.trits();
        if n == 27 {
            return v;
        }
        let k = i128::from(27 - n);
        let up = self.r(RegOp::Sh, v, Operand::K(k));
        self.r(RegOp::Sh, up, Operand::K(-k))
    }

    /// 1 if `v` is not 0, else 0.
    fn nonzero(&mut self, v: Operand) -> Operand {
        let c = self.r(RegOp::Cmp, v, K0);
        self.r(RegOp::Tmul, c, c)
    }

    /// The word of a scalar used as a truth value: 0 means false.
    fn truth(&mut self, v: Val) -> Operand {
        match v {
            Val::P(lo, hi) => self.r(RegOp::Bor, lo, hi),
            v => v.w(),
        }
    }

    /// A pointer index or count as one word.
    fn index_word(&mut self, v: Val) -> Operand {
        match v {
            Val::P(lo, hi) => {
                let h = self.r(RegOp::Bsh, hi, Operand::K(32));
                self.r(RegOp::Add, h, lo)
            }
            v => v.w(),
        }
    }

    /// Splits a word holding an integer into 64-bit halves of a type that is
    /// signed or not.
    fn word_to_pair(&mut self, v: Operand, signed: bool, nonneg: bool) -> Val {
        if nonneg {
            return Val::P(v, K0);
        }
        let lo = self.wrap(v, 32, false);
        let hi = self.r(RegOp::Bsh, v, Operand::K(-32));
        let hi = if signed { hi } else { self.wrap(hi, 32, false) };
        Val::P(lo, hi)
    }

    /// Converts `v` from type `from` to type `to` (C11 §6.3, spec §11.2, §11.7).
    fn convert(&mut self, v: Val, from: &Type, to: &Type) -> Val {
        if to.is_void() {
            return Val::None;
        }
        if to.is_struct() || from.is_struct() {
            return v;
        }
        if to.is_ternary_real() || from.is_ternary_real() {
            return self.convert_ternary(v, from, to);
        }
        if to.is_real() || from.is_real() {
            return self.convert_real(v, from, to);
        }
        if let Val::W(Operand::K(k)) = v {
            if !from.is_pair() {
                let c = crate::sema::wrap(k, to);
                return if to.is_pair() {
                    let (lo, hi) = pair_const(c);
                    Val::P(lo, hi)
                } else {
                    Val::W(Operand::K(c))
                };
            }
        }
        if matches!(to, Type::Bool) {
            let t = self.truth(v);
            return Val::W(self.nonzero(t));
        }
        let from_ptr = from.is_ptr() || matches!(from, Type::Func(_) | Type::Array(..));
        if to.is_ptr() {
            return Val::W(self.index_word(v));
        }
        if to.is_pair() {
            return match v {
                Val::P(lo, hi) => {
                    let hi = if from.is_signed() == to.is_signed() {
                        hi
                    } else {
                        self.wrap(hi, 32, to.is_signed())
                    };
                    Val::P(lo, hi)
                }
                v => {
                    let nonneg = from.is_binary() && !from.is_signed();
                    self.word_to_pair(v.w(), to.is_signed(), nonneg)
                }
            };
        }
        if to.is_ternary() {
            let w = self.index_word(v);
            let (lo, hi) = if from_ptr {
                // An address is a word, so it needs no wrapping into one.
                Type::Tword.range()
            } else {
                from_range(from)
            };
            let (tlo, thi) = to.range();
            return Val::W(if lo >= tlo && hi <= thi {
                w
            } else {
                self.wrap_ternary(w, to)
            });
        }
        // To a binary type of at most 32 bits.
        let w = v.w();
        if from.is_pair() || from_ptr {
            return Val::W(self.wrap_binary(w, to));
        }
        let (lo, hi) = from_range(from);
        let (tlo, thi) = to.range();
        Val::W(if lo >= tlo && hi <= thi {
            w
        } else {
            self.wrap_binary(w, to)
        })
    }

    // ----- reals: their bits, and functions of the runtime (ADR-0095) -----

    fn call_pair(&mut self, name: &str, args: Vec<Operand>) -> Val {
        let r = self.call_words(Callee::Direct(name.into()), args, 2);
        Val::P(r[0], r[1])
    }

    fn call_word(&mut self, name: &str, args: Vec<Operand>) -> Val {
        Val::W(self.call_words(Callee::Direct(name.into()), args, 1)[0])
    }

    /// Converts between arithmetic types of which one at least is real.
    fn convert_real(&mut self, v: Val, from: &Type, to: &Type) -> Val {
        let (lo, hi) = v.p();
        match (from, to) {
            (Type::Float, Type::Float) | (Type::Double, Type::Double) => v,
            (Type::Float, Type::Double) => self.call_pair("__extendsfdf2", vec![lo]),
            (Type::Double, Type::Float) => self.call_word("__truncdfsf2", vec![lo, hi]),
            (_, Type::Float | Type::Double) => {
                let unsigned = matches!(from, Type::ULong | Type::ULongLong);
                let whole = if unsigned { Type::ULong } else { Type::Long };
                let (lo, hi) = self.convert(v, from, &whole).p();
                match (to, unsigned) {
                    (Type::Double, false) => self.call_pair("__floatdidf", vec![lo, hi]),
                    (Type::Double, true) => self.call_pair("__floatundidf", vec![lo, hi]),
                    (_, false) => self.call_word("__floatdisf", vec![lo, hi]),
                    (_, true) => self.call_word("__floatundisf", vec![lo, hi]),
                }
            }
            (Type::Float, _) => {
                let v = self.convert_real(v, from, &Type::Double);
                self.convert_real(v, &Type::Double, to)
            }
            (_, Type::ULong | Type::ULongLong) => self.call_pair("__fixunsdfdi", vec![lo, hi]),
            _ => {
                let v = self.call_pair("__fixdfdi", vec![lo, hi]);
                let (lo, hi) = v.p();
                let hi = self.wrap(hi, 32, true);
                self.convert(Val::P(lo, hi), &Type::Long, to)
            }
        }
    }

    // ----- ternary reals: the instructions of extension "F" -----

    /// Converts between arithmetic types of which one at least is a ternary real.
    /// One conversion through a `__tdouble`, which is exact or cut there, gives
    /// what a single cut would.
    fn convert_ternary(&mut self, v: Val, from: &Type, to: &Type) -> Val {
        const FULL: Format = Format::F54;
        let Some(format) = to.real_format() else {
            return self.ternary_to(v.w(), to);
        };
        let x = if from.is_ternary_real() {
            if matches!((from, to), (Type::TDouble, Type::TFloat)) {
                return Val::W(self.real_op(RealOp::Fadd, format, v.w(), R0));
            }
            return v;
        } else if from.is_real() {
            let (lo, hi) = self.convert_real(v, from, &Type::Double).p();
            let mut args = Args::default();
            args.word(lo, false);
            args.word(hi, false);
            let dst = self.f.new_real();
            let callee = Callee::Direct("__tricc_double_to_real".into());
            self.call_placed(callee, args, vec![dst])[0]
        } else if let Val::P(lo, hi) = v {
            let hi = self.real_value(|dst| Inst::Wtof {
                dst,
                format: FULL,
                a: hi,
            });
            let lo = self.real_value(|dst| Inst::Wtof {
                dst,
                format: FULL,
                a: lo,
            });
            let two32 = Operand::R(tisa::real::from_integer(1 << 32, FULL));
            let hi = self.real_op(RealOp::Fmul, FULL, hi, two32);
            return Val::W(self.real_op(RealOp::Fadd, format, hi, lo));
        } else {
            let a = v.w();
            return Val::W(self.real_value(|dst| Inst::Wtof { dst, format, a }));
        };
        Val::W(if format == FULL {
            x
        } else {
            self.real_op(RealOp::Fadd, format, x, R0)
        })
    }

    /// A ternary real as a value of another type: toward 0, and to an integer
    /// type of at most 32 bits or a ternary one by way of a word.
    fn ternary_to(&mut self, x: Operand, to: &Type) -> Val {
        let (name, results) = match to {
            Type::Float => ("__tricc_real_to_float", 1),
            Type::Double => ("__tricc_real_to_double", 2),
            Type::ULong | Type::ULongLong => ("__tricc_real_to_ulong", 2),
            _ if to.is_pair() => ("__tricc_real_to_long", 2),
            _ => {
                let w = self.value(|dst| Inst::Ftow { dst, a: x });
                return self.convert(Val::W(w), &Type::Tword, to);
            }
        };
        let mut args = Args::default();
        args.real(x, Format::F54);
        let dsts = (0..results).map(|_| self.f.new_value()).collect();
        let r = self.call_placed(Callee::Direct(name.into()), args, dsts);
        if results == 2 {
            Val::P(r[0], r[1])
        } else {
            Val::W(r[0])
        }
    }

    /// An operator on two reals of type `ty`. Those on floats are done as
    /// doubles, which loses nothing: a double has more than twice the bits,
    /// so rounding twice gives what rounding once does.
    fn real(&mut self, op: BinOp, ty: &Type, a: Val, b: Val) -> Val {
        if matches!(ty, Type::Float) {
            let a = self.convert_real(a, ty, &Type::Double);
            let b = self.convert_real(b, ty, &Type::Double);
            let r = self.real(op, &Type::Double, a, b);
            return self.convert_real(r, &Type::Double, ty);
        }
        let name = match op {
            BinOp::Add => "__adddf3",
            BinOp::Sub => "__subdf3",
            BinOp::Mul => "__muldf3",
            BinOp::Div => "__divdf3",
            _ => unreachable!("not of reals: {op:?}"),
        };
        let ((alo, ahi), (blo, bhi)) = (a.p(), b.p());
        self.call_pair(name, vec![alo, ahi, blo, bhi])
    }

    /// Two words whose order answers `op` on `a` and `b` of type `ty`, and
    /// the operator to use on them. A value that is not a number is after
    /// every other one, so `>` and `>=` exchange their operands.
    fn compare(&mut self, op: BinOp, ty: &Type, a: Val, b: Val) -> (BinOp, Operand, Operand) {
        if !ty.is_real() && !ty.is_ternary_real() {
            let (x, y) = self.compare_operands(a, b);
            return (op, x, y);
        }
        let (op, a, b) = match op {
            BinOp::Gt => (BinOp::Lt, b, a),
            BinOp::Ge => (BinOp::Le, b, a),
            _ => (op, a, b),
        };
        if ty.is_ternary_real() {
            let (a, b) = (a.w(), b.w());
            return (op, self.value(|dst| Inst::Fcmp { dst, a, b }), K0);
        }
        let c = if matches!(ty, Type::Float) {
            self.call_word("__cmpsf2", vec![a.w(), b.w()])
        } else {
            let ((alo, ahi), (blo, bhi)) = (a.p(), b.p());
            self.call_word("__cmpdf2", vec![alo, ahi, blo, bhi])
        };
        (op, c.w(), K0)
    }

    // ----- memory -----

    fn load_scalar(&mut self, a: Operand, off: i64, ty: &Type) -> Val {
        if let Some(format) = ty.real_format() {
            return Val::W(self.real_value(|dst| Inst::LoadReal {
                dst,
                format,
                base: a,
                off,
            }));
        }
        match ty {
            Type::Bool | Type::Char | Type::UChar => Val::W(self.load(LoadOp::Lo8u, a, off)),
            Type::SChar => Val::W(self.load(LoadOp::Lo8s, a, off)),
            Type::Short => Val::W(self.load(LoadOp::Lo16s, a, off)),
            Type::UShort => Val::W(self.load(LoadOp::Lo16u, a, off)),
            Type::Int => Val::W(self.load(LoadOp::Lo32s, a, off)),
            Type::UInt | Type::Float => Val::W(self.load(LoadOp::Lo32u, a, off)),
            Type::Trit | Type::Tryte => Val::W(self.load(LoadOp::Lt, a, off)),
            Type::Tword => Val::W(self.load(LoadOp::Lw, a, off)),
            Type::Ptr(_) => {
                let lo = self.load(LoadOp::Lo32u, a, off);
                let hi = self.load(LoadOp::Lo32s, a, off + 4);
                Val::W(self.index_word(Val::P(lo, hi)))
            }
            _ if ty.is_pair() => {
                let lo = self.load(LoadOp::Lo32u, a, off);
                let op = if ty.is_signed() {
                    LoadOp::Lo32s
                } else {
                    LoadOp::Lo32u
                };
                let hi = self.load(op, a, off + 4);
                Val::P(lo, hi)
            }
            _ => unreachable!("not a scalar: {ty}"),
        }
    }

    fn store_scalar(&mut self, a: Operand, off: i64, ty: &Type, v: Val) {
        if let Some(format) = ty.real_format() {
            let at = self.at;
            self.emit(Inst::StoreReal {
                format,
                val: v.w(),
                base: a,
                off,
                at,
            });
            return;
        }
        match ty {
            Type::Trit | Type::Tryte => self.store(StoreOp::St, v.w(), a, off),
            Type::Tword => self.store(StoreOp::Sw, v.w(), a, off),
            Type::Ptr(_) => {
                let w = v.w();
                self.store(StoreOp::So32, w, a, off);
                let hi = self.r(RegOp::Bsh, w, Operand::K(-32));
                self.store(StoreOp::So32, hi, a, off + 4);
            }
            _ if ty.is_pair() => {
                let (lo, hi) = v.p();
                self.store(StoreOp::So32, lo, a, off);
                self.store(StoreOp::So32, hi, a, off + 4);
            }
            _ => {
                let op = match ty.size() {
                    1 => StoreOp::So8,
                    2 => StoreOp::So16,
                    _ => StoreOp::So32,
                };
                self.store(op, v.w(), a, off);
            }
        }
    }

    /// Loads `n` bits, at most 32, that begin at bit `at` from `a`, eight to a
    /// tryte. They are in at most 5 octets, which fit a word.
    fn load_bits(&mut self, a: Operand, at: i64, n: u8, signed: bool) -> Operand {
        let (off, shift) = (at.div_euclid(8), at.rem_euclid(8));
        let octets = (shift + i64::from(n) + 7) / 8;
        let first = match octets {
            1 => LoadOp::Lo8u,
            2 | 3 => LoadOp::Lo16u,
            _ => LoadOp::Lo32u,
        };
        let mut v = self.load(first, a, off);
        if octets == 3 || octets == 5 {
            let last = self.load(LoadOp::Lo8u, a, off + octets - 1);
            let last = self.r(RegOp::Bsh, last, Operand::K((8 * (octets - 1)).into()));
            v = self.r(RegOp::Add, last, v);
        }
        if shift > 0 {
            v = self.r(RegOp::Bsh, v, Operand::K((-shift).into()));
        }
        if signed || shift + i64::from(n) < 8 * octets {
            v = self.wrap(v, n, signed);
        }
        v
    }

    /// Stores the low `n` bits, at most 32, of `v` at bit `at` from `a`. An
    /// octet that keeps other bits is read as a tryte, for it may not have
    /// been written yet, and be no octet (spec §6.9).
    fn store_bits(&mut self, a: Operand, at: i64, n: u8, v: Operand) {
        let (off, shift) = (at.div_euclid(8), at.rem_euclid(8));
        let end = shift + i64::from(n);
        if shift == 0 && n == 32 {
            self.store(StoreOp::So32, v, a, off);
            return;
        }
        for i in 0..(end + 7) / 8 {
            // The bits of this octet: from `lo` to before `hi`.
            let (lo, hi) = ((shift - 8 * i).max(0), (end - 8 * i).min(8));
            let mut part = if shift == 8 * i {
                v
            } else {
                self.r(RegOp::Bsh, v, Operand::K((shift - 8 * i).into()))
            };
            if hi - lo < 8 {
                let mask = (1i128 << hi) - (1i128 << lo);
                part = self.r(RegOp::Band, part, Operand::K(mask));
                let old = self.load(LoadOp::Lt, a, off + i);
                let kept = self.r(RegOp::Band, old, Operand::K(255 - mask));
                part = self.r(RegOp::Bor, kept, part);
            }
            self.store(StoreOp::So8, part, a, off + i);
        }
    }

    /// Splits a bit-field into pieces of at most 32 bits: how many are in the
    /// first, and in the second.
    fn halves(b: Bits) -> (u8, u8) {
        (b.width.min(32), b.width.saturating_sub(32))
    }

    fn load_field(&mut self, a: Operand, off: i64, b: Bits, ty: &Type) -> Val {
        let at = off * 8 + i64::from(b.shift);
        let (low, high) = Self::halves(b);
        let signed = ty.is_signed();
        if high > 0 {
            let lo = self.load_bits(a, at, low, false);
            let hi = self.load_bits(a, at + 32, high, signed);
            return Val::P(lo, hi);
        }
        let v = self.load_bits(a, at, low, signed);
        if ty.is_pair() {
            self.word_to_pair(v, signed, !signed)
        } else {
            Val::W(v)
        }
    }

    /// Stores into a bit-field, and returns the value that it then has.
    fn store_field(&mut self, a: Operand, off: i64, b: Bits, ty: &Type, v: Val) -> Val {
        let at = off * 8 + i64::from(b.shift);
        let (low, high) = Self::halves(b);
        let signed = ty.is_signed();
        let (lo, hi) = v.p();
        self.store_bits(a, at, low, lo);
        if high > 0 {
            self.store_bits(a, at + 32, high, hi);
            let hi = self.wrap(hi, high, signed);
            return Val::P(lo, hi);
        }
        if matches!(ty, Type::Bool) {
            return v;
        }
        let v = self.wrap(lo, low, signed);
        if ty.is_pair() {
            self.word_to_pair(v, signed, !signed)
        } else {
            Val::W(v)
        }
    }

    /// Copies `size` trytes with `LT` and `ST`, which copy any tryte (spec §11.1).
    fn copy(&mut self, dst: Operand, src: Operand, size: i64) {
        if size <= 24 {
            for i in 0..size {
                let t = self.load(LoadOp::Lt, src, i);
                self.store(StoreOp::St, t, dst, i);
            }
        } else {
            self.call_words(
                Callee::Direct("__tricc_copy".into()),
                vec![dst, src, Operand::K(size.into())],
                0,
            );
        }
    }

    fn zero(&mut self, dst: Operand, size: i64) {
        if size <= 24 {
            for i in 0..size {
                self.store(StoreOp::St, K0, dst, i);
            }
        } else {
            self.call_words(
                Callee::Direct("__tricc_zero".into()),
                vec![dst, Operand::K(size.into())],
                0,
            );
        }
    }

    /// The words of a structure passed in registers: its octets as an
    /// unsigned integer, with padding taken as 0 (spec §11.5).
    fn struct_words(&mut self, addr: Operand, ty: &Type) -> Vec<Operand> {
        let size = ty.size();
        let data = data_octets(ty);
        let mut words = Vec::new();
        for start in (0..size).step_by(4) {
            let n = (size - start).min(4);
            let mut w = K0;
            for o in start..start + n {
                if !data[o as usize] {
                    continue;
                }
                // A tryte that nobody wrote may be no octet, and a structure
                // is a value all the same (C11 §6.2.6.1p6): `LO8U` would fault.
                let t = self.load(LoadOp::Lt, addr, o);
                let b = self.r(RegOp::Band, t, Operand::K(255));
                let b = self.r(RegOp::Bsh, b, Operand::K(i128::from(8 * (o - start))));
                w = self.r(RegOp::Add, w, b);
            }
            words.push(w);
        }
        words
    }

    /// Stores the words of a structure passed in registers into memory.
    fn words_to_struct(&mut self, addr: Operand, ty: &Type, words: &[Operand]) {
        let size = ty.size();
        let data = data_octets(ty);
        for (k, start) in (0..size).step_by(4).enumerate() {
            let n = (size - start).min(4);
            let w = words[k];
            if n == 4 && (start..start + 4).all(|o| data[o as usize]) {
                self.store(StoreOp::So32, w, addr, start);
                continue;
            }
            for o in start..start + n {
                if data[o as usize] {
                    let b = self.r(RegOp::Bsh, w, Operand::K(-i128::from(8 * (o - start))));
                    self.store(StoreOp::So8, b, addr, o);
                }
            }
        }
    }

    // ----- places -----

    fn place(&mut self, e: &Expr) -> Result<Place> {
        Ok(match &e.kind {
            ExprKind::Var(v) => match &v.storage {
                Storage::Local(i) => match self.locs[*i].clone() {
                    Loc::Ssa(vars) => Place::Ssa(vars),
                    Loc::Slot(s) => Place::Mem(self.frame(s), 0),
                    Loc::Indirect(a) => Place::Mem(a, 0),
                },
                Storage::Global(l) => {
                    let sym = l.clone();
                    Place::Mem(self.value(|dst| Inst::Addr { dst, sym, off: 0 }), 0)
                }
            },
            ExprKind::Str(i) => {
                let sym = string_label(*i);
                Place::Mem(self.value(|dst| Inst::Addr { dst, sym, off: 0 }), 0)
            }
            ExprKind::Deref(p) => {
                if let ExprKind::PtrAdd(q, i, scale) = &p.kind {
                    if let Some(k) = i.int() {
                        let base = self.expr(q)?.w();
                        let off = i64::try_from(k).ok().and_then(|k| k.checked_mul(*scale));
                        if let Some(off) = off.filter(|o| o.abs() < 1 << 20) {
                            return Ok(Place::Mem(base, off));
                        }
                    }
                }
                Place::Mem(self.expr(p)?.w(), 0)
            }
            ExprKind::Member(s, f) => {
                let (a, off) = if s.is_lvalue() {
                    match self.place(s)? {
                        Place::Mem(a, o) => (a, o + f.offset),
                        _ => unreachable!("structures live in memory"),
                    }
                } else {
                    (self.expr(s)?.w(), f.offset)
                };
                match f.bits {
                    Some(b) => Place::Bits(a, off, b),
                    None => Place::Mem(a, off),
                }
            }
            ExprKind::Compound(v, init) => {
                self.init(v, init)?;
                let Storage::Local(i) = v.storage else {
                    unreachable!("those of the file are variables")
                };
                match self.locs[i].clone() {
                    Loc::Ssa(vars) => Place::Ssa(vars),
                    Loc::Slot(s) => Place::Mem(self.frame(s), 0),
                    Loc::Indirect(a) => Place::Mem(a, 0),
                }
            }
            _ => return Err(Diagnostic::error(&e.pos, "internal error: not an lvalue")),
        })
    }

    fn load_place(&mut self, p: &Place, ty: &Type) -> Val {
        match p {
            Place::Ssa(vars) => {
                let cur = self.cur;
                if vars.len() == 2 {
                    let lo = self.read_var(vars[0], cur);
                    let hi = self.read_var(vars[1], cur);
                    Val::P(lo, hi)
                } else {
                    Val::W(self.read_var(vars[0], cur))
                }
            }
            Place::Mem(a, off) => {
                if ty.is_struct() || matches!(ty, Type::Array(..)) {
                    Val::M(self.offset(*a, *off))
                } else {
                    self.load_scalar(*a, *off, ty)
                }
            }
            Place::Bits(a, off, b) => self.load_field(*a, *off, *b, ty),
        }
    }

    /// Stores `v`, and returns the value that the object then has.
    fn store_place(&mut self, p: &Place, ty: &Type, v: Val) -> Val {
        match p {
            Place::Ssa(vars) => {
                let cur = self.cur;
                if vars.len() == 2 {
                    let (lo, hi) = v.p();
                    self.write_var(vars[0], cur, lo);
                    self.write_var(vars[1], cur, hi);
                } else {
                    self.write_var(vars[0], cur, v.w());
                }
            }
            Place::Mem(a, off) => {
                if ty.is_struct() {
                    let dst = self.offset(*a, *off);
                    self.copy(dst, v.w(), ty.size());
                } else {
                    self.store_scalar(*a, *off, ty, v);
                }
            }
            Place::Bits(a, off, b) => return self.store_field(*a, *off, *b, ty, v),
        }
        v
    }

    fn address(&mut self, e: &Expr) -> Result<Operand> {
        if let ExprKind::Var(v) = &e.kind {
            if v.ty.func().is_some() {
                let Storage::Global(l) = &v.storage else {
                    unreachable!()
                };
                let sym = l.clone();
                return Ok(self.value(|dst| Inst::Addr { dst, sym, off: 0 }));
            }
        }
        match self.place(e)? {
            Place::Mem(a, off) => Ok(self.offset(a, off)),
            Place::Ssa(_) | Place::Bits(..) => Err(Diagnostic::error(
                &e.pos,
                "internal error: address of a register variable or a bit-field",
            )),
        }
    }

    // ----- expressions -----

    fn expr(&mut self, e: &Expr) -> Result<Val> {
        let before = self.go_to(&e.pos);
        let v = self.expr_here(e);
        self.at = before;
        v
    }

    #[expect(clippy::too_many_lines, reason = "one match arm per expression")]
    fn expr_here(&mut self, e: &Expr) -> Result<Val> {
        let ty = &e.ty;
        Ok(match &e.kind {
            ExprKind::Int(v) => {
                if ty.is_pair() {
                    let (lo, hi) = pair_const(*v);
                    Val::P(lo, hi)
                } else {
                    Val::W(Operand::K(*v))
                }
            }
            ExprKind::Real(v) => {
                let bits = crate::sema::real_bits(*v, ty).into();
                if ty.is_pair() {
                    let (lo, hi) = pair_const(bits);
                    Val::P(lo, hi)
                } else {
                    Val::W(Operand::K(bits))
                }
            }
            ExprKind::Ternary(v) => Val::W(Operand::R(*v)),
            ExprKind::Var(_)
            | ExprKind::Deref(_)
            | ExprKind::Member(..)
            | ExprKind::Compound(..)
            | ExprKind::Str(_) => {
                let p = self.place(e)?;
                self.load_place(&p, ty)
            }
            ExprKind::Decay(x) | ExprKind::Addr(x) => Val::W(self.address(x)?),
            ExprKind::Cast(x) => {
                let v = self.expr(x)?;
                self.convert(v, &x.ty, ty)
            }
            ExprKind::Unary(op, x) => {
                let v = self.expr(x)?;
                self.unary(*op, v, &x.ty)
            }
            ExprKind::Binary(op, a, b) => {
                if op.is_comparison() {
                    let av = self.expr(a)?;
                    let bv = self.expr(b)?;
                    let (op, x, y) = self.compare(*op, &a.ty, av, bv);
                    let c = self.r(RegOp::Cmp, x, y);
                    Val::W(self.bool_of(op, c))
                } else {
                    let av = self.expr(a)?;
                    let bv = self.expr(b)?;
                    self.arith(*op, ty, av, bv)
                }
            }
            ExprKind::PtrAdd(p, i, scale) => {
                let pv = self.expr(p)?.w();
                let iv = self.expr(i)?;
                Val::W(self.ptr_add(pv, iv, *scale))
            }
            ExprKind::PtrDiff(a, b, size) => {
                let x = self.expr(a)?.w();
                let y = self.expr(b)?.w();
                let d = self.r(RegOp::Sub, x, y);
                let q = if *size == 1 {
                    d
                } else {
                    self.bin(Alu::Div(DivMode::Truncate), d, Operand::K((*size).into()))
                };
                Val::W(self.wrap(q, 32, true))
            }
            ExprKind::LogAnd(..) | ExprKind::LogOr(..) => {
                let var = self.new_var();
                let (t, f, join) = (self.new_block(), self.new_block(), self.new_block());
                self.cond_branch(e, t, f)?;
                self.seal(t);
                self.seal(f);
                self.cur = t;
                let cur = self.cur;
                self.write_var(var, cur, Operand::K(1));
                self.jump_to(join);
                self.cur = f;
                let cur = self.cur;
                self.write_var(var, cur, K0);
                self.jump_to(join);
                self.seal(join);
                Val::W(self.read_var(var, join))
            }
            ExprKind::Cond(c, a, b) => {
                let vars = self.vars_for(ty);
                let (t, f, join) = (self.new_block(), self.new_block(), self.new_block());
                self.cond_branch(c, t, f)?;
                self.seal(t);
                self.seal(f);
                for (blk, x) in [(t, a), (f, b)] {
                    self.cur = blk;
                    let v = self.expr(x)?;
                    let cur = self.cur;
                    match v {
                        Val::P(lo, hi) => {
                            self.write_var(vars[0], cur, lo);
                            self.write_var(vars[1], cur, hi);
                        }
                        Val::None => {}
                        v => self.write_var(vars[0], cur, v.w()),
                    }
                    self.jump_to(join);
                }
                self.seal(join);
                if ty.is_void() {
                    Val::None
                } else if vars.len() == 2 {
                    Val::P(self.read_var(vars[0], join), self.read_var(vars[1], join))
                } else if ty.is_struct() {
                    Val::M(self.read_var(vars[0], join))
                } else {
                    Val::W(self.read_var(vars[0], join))
                }
            }
            ExprKind::Comma(a, b) => {
                self.expr(a)?;
                self.expr(b)?
            }
            ExprKind::Assign(lhs, rhs) => {
                let v = self.expr(rhs)?;
                if ty.is_void() {
                    // `__builtin_va_copy`.
                    let p = self.place(lhs)?;
                    self.store_place(&p, &lhs.ty, v);
                    return Ok(Val::None);
                }
                let p = self.place(lhs)?;
                let v = self.store_place(&p, ty, v);
                match p {
                    Place::Mem(a, off) if ty.is_struct() => Val::M(self.offset(a, off)),
                    _ => v,
                }
            }
            ExprKind::OpAssign {
                op,
                lhs,
                rhs,
                common,
            } => {
                let p = self.place(lhs)?;
                let old = self.load_place(&p, ty);
                let a = self.convert(old, ty, common);
                let b = self.expr(rhs)?;
                let r = self.arith(*op, common, a, b);
                let r = self.convert(r, common, ty);
                self.store_place(&p, ty, r)
            }
            ExprKind::PtrOpAssign { lhs, rhs, scale } => {
                let p = self.place(lhs)?;
                let old = self.load_place(&p, ty).w();
                let iv = self.expr(rhs)?;
                let new = Val::W(self.ptr_add(old, iv, *scale));
                self.store_place(&p, ty, new)
            }
            ExprKind::IncDec { lhs, delta, post } => {
                let p = self.place(lhs)?;
                let old = self.load_place(&p, ty);
                let new = self.add_delta(old, ty, *delta);
                let new = self.store_place(&p, ty, new);
                if *post { old } else { new }
            }
            ExprKind::Call(f, args) => self.call(f, args, ty)?,
            ExprKind::VaStart(ap) => {
                let base = self.value(|dst| Inst::VaBase { dst });
                let words = i64::try_from(self.named_words).expect("few parameters");
                let first = self.offset(base, 3 * words);
                let p = self.place(ap)?;
                self.store_place(&p, &ap.ty, Val::W(first));
                Val::None
            }
            ExprKind::VaArg(ap) => {
                let p = self.place(ap)?;
                let cur = self.load_place(&p, &ap.ty).w();
                let words = ty.words();
                let v = if ty.is_ternary_real() {
                    self.load_scalar(cur, 0, ty)
                } else if words == 2 {
                    let lo = self.load(LoadOp::Lw, cur, 0);
                    let hi = self.load(LoadOp::Lw, cur, 3);
                    Val::P(lo, hi)
                } else {
                    Val::W(self.load(LoadOp::Lw, cur, 0))
                };
                let next = self.offset(cur, 3 * words as i64);
                self.store_place(&p, &ap.ty, Val::W(next));
                v
            }
            ExprKind::ThreadPointer => Val::W(self.value(|dst| Inst::ThreadPointer { dst })),
            ExprKind::Nop => Val::None,
        })
    }

    fn ptr_add(&mut self, p: Operand, i: Val, scale: i64) -> Operand {
        let i = self.index_word(i);
        let d = match i {
            Operand::K(k) => Operand::K(tisa::ternary::wrap(k * i128::from(scale), 27)),
            _ if scale == 1 => i,
            Operand::V(_) | Operand::F(..) | Operand::R(_) => {
                self.r(RegOp::Mul, i, Operand::K(scale.into()))
            }
        };
        self.r(RegOp::Add, p, d)
    }

    fn add_delta(&mut self, v: Val, ty: &Type, delta: i64) -> Val {
        let d = Operand::K(delta.into());
        if ty.is_ptr() {
            return Val::W(self.r(RegOp::Add, v.w(), d));
        }
        if ty.is_ternary_real() {
            let d = Operand::R(tisa::real::from_integer(delta.into(), Format::F54));
            return self.arith(BinOp::Add, ty, v, Val::W(d));
        }
        if ty.is_real() {
            #[allow(clippy::cast_precision_loss)]
            let (lo, hi) = pair_const(crate::sema::real_bits(delta as f64, ty).into());
            let d = if ty.is_pair() {
                Val::P(lo, hi)
            } else {
                Val::W(lo)
            };
            return self.arith(BinOp::Add, ty, v, d);
        }
        if ty.is_pair() {
            let (lo, hi) = pair_const(crate::sema::wrap(delta.into(), ty));
            return self.arith(BinOp::Add, ty, v, Val::P(lo, hi));
        }
        if matches!(ty, Type::Bool) {
            let s = self.r(RegOp::Add, v.w(), d);
            return Val::W(self.nonzero(s));
        }
        if ty.is_ternary() {
            let s = self.r(RegOp::Add, v.w(), d);
            return Val::W(self.wrap_ternary(s, ty));
        }
        let s = self.r(RegOp::Add, v.w(), d);
        Val::W(self.wrap_binary(s, ty))
    }

    /// Two operands whose `CMP` orders the values (spec §6.11 for pairs).
    fn compare_operands(&mut self, a: Val, b: Val) -> (Operand, Operand) {
        match (a, b) {
            (Val::P(alo, ahi), Val::P(blo, bhi)) => {
                let ch = self.r(RegOp::Cmp, ahi, bhi);
                let cl = self.r(RegOp::Cmp, alo, blo);
                let h3 = self.r(RegOp::Sh, ch, Operand::K(1));
                (self.r(RegOp::Add, h3, cl), K0)
            }
            (a, b) => (a.w(), b.w()),
        }
    }

    /// The `int` result of a comparison, from the trit `c` = sign(a − b).
    fn bool_of(&mut self, op: BinOp, c: Operand) -> Operand {
        let one = Operand::K(1);
        match op {
            BinOp::Gt => self.r(RegOp::Tmax, c, K0),
            BinOp::Lt => {
                let n = self.r(RegOp::Sub, K0, c);
                self.r(RegOp::Tmax, n, K0)
            }
            BinOp::Le => {
                let g = self.r(RegOp::Tmax, c, K0);
                self.r(RegOp::Sub, one, g)
            }
            BinOp::Ge => {
                let n = self.r(RegOp::Sub, K0, c);
                let l = self.r(RegOp::Tmax, n, K0);
                self.r(RegOp::Sub, one, l)
            }
            BinOp::Ne => self.r(RegOp::Tmul, c, c),
            _ => {
                let sq = self.r(RegOp::Tmul, c, c);
                self.r(RegOp::Sub, one, sq)
            }
        }
    }

    fn unary(&mut self, op: UnOp, v: Val, ty: &Type) -> Val {
        match op {
            UnOp::LogNot => {
                let t = self.truth(v);
                let c = self.r(RegOp::Cmp, t, K0);
                Val::W(self.bool_of(BinOp::Eq, c))
            }
            _ if ty.is_ternary() => Val::W(self.r(RegOp::Sub, K0, v.w())),
            UnOp::Neg if ty.is_ternary_real() => {
                Val::W(self.real_op(RealOp::Fsub, Format::F54, R0, v.w()))
            }
            UnOp::Neg if ty.is_real() => {
                let sign = Operand::K(1 << 31);
                match v {
                    Val::P(lo, hi) => Val::P(lo, self.r(RegOp::Bxor, hi, sign)),
                    v => Val::W(self.r(RegOp::Bxor, v.w(), sign)),
                }
            }
            UnOp::Neg if ty.is_pair() => self.arith(BinOp::Sub, ty, Val::P(K0, K0), v),
            UnOp::Neg => {
                let n = self.r(RegOp::Sub, K0, v.w());
                Val::W(self.wrap_binary(n, ty))
            }
            UnOp::Not => {
                if let Val::P(lo, hi) = v {
                    let lo = self.r(RegOp::Bxor, lo, Operand::K(-1));
                    let lo = self.wrap(lo, 32, false);
                    let hi = self.r(RegOp::Bxor, hi, Operand::K(-1));
                    let hi = if ty.is_signed() {
                        hi
                    } else {
                        self.wrap(hi, 32, false)
                    };
                    return Val::P(lo, hi);
                }
                let n = self.r(RegOp::Bxor, v.w(), Operand::K(-1));
                Val::W(if ty.is_signed() {
                    n
                } else {
                    self.wrap_binary(n, ty)
                })
            }
        }
    }

    /// An arithmetic operator on values of type `ty` (the right operand of a
    /// shift has type `bty`).
    fn arith(&mut self, op: BinOp, ty: &Type, a: Val, b: Val) -> Val {
        if ty.is_ternary() {
            return Val::W(self.ternary(op, ty, a.w(), b));
        }
        if let Some(format) = ty.real_format() {
            let op = match op {
                BinOp::Add => RealOp::Fadd,
                BinOp::Sub => RealOp::Fsub,
                BinOp::Mul => RealOp::Fmul,
                BinOp::Div => RealOp::Fdiv,
                _ => unreachable!("not of reals: {op:?}"),
            };
            return Val::W(self.real_op(op, format, a.w(), b.w()));
        }
        if ty.is_real() {
            return self.real(op, ty, a, b);
        }
        if ty.is_pair() {
            return self.pair(op, ty, a, b);
        }
        let (x, y) = (a.w(), b.w());
        let signed = ty.is_signed();
        let w32 = width(32, signed);
        Val::W(match op {
            BinOp::Add | BinOp::Sub => {
                let r = self.r(
                    if op == BinOp::Add {
                        RegOp::Add
                    } else {
                        RegOp::Sub
                    },
                    x,
                    y,
                );
                self.wrap_binary(r, ty)
            }
            BinOp::Mul => self.bin(Alu::Bmul(w32), x, y),
            BinOp::Div => {
                let q = self.bin(Alu::Div(DivMode::Truncate), x, y);
                if signed { self.wrap(q, 32, true) } else { q }
            }
            BinOp::Rem => self.bin(Alu::Rem(DivMode::Truncate), x, y),
            BinOp::Shl => {
                let k = shift_count(b);
                let p = self.r(RegOp::Bsh, Operand::K(1), k);
                self.bin(Alu::Bmul(w32), x, p)
            }
            BinOp::Shr => {
                let k = shift_count(b);
                let n = self.r(RegOp::Sub, K0, k);
                self.r(RegOp::Bsh, x, n)
            }
            BinOp::And => self.r(RegOp::Band, x, y),
            BinOp::Or => self.r(RegOp::Bor, x, y),
            BinOp::Xor => self.r(RegOp::Bxor, x, y),
            _ => unreachable!("not arithmetic: {op:?}"),
        })
    }

    fn ternary(&mut self, op: BinOp, ty: &Type, x: Operand, b: Val) -> Operand {
        let y = b.w();
        let raw = match op {
            BinOp::Add => self.r(RegOp::Add, x, y),
            BinOp::Sub => self.r(RegOp::Sub, x, y),
            BinOp::Mul => self.r(RegOp::Mul, x, y),
            BinOp::Div => return self.bin(Alu::Div(DivMode::Truncate), x, y),
            BinOp::Rem => return self.bin(Alu::Rem(DivMode::Truncate), x, y),
            BinOp::Shl => {
                let k = shift_count(b);
                self.r(RegOp::Sh, x, k)
            }
            BinOp::Shr => {
                let k = shift_count(b);
                let n = self.r(RegOp::Sub, K0, k);
                return self.r(RegOp::Sh, x, n);
            }
            BinOp::And => return self.r(RegOp::Tmin, x, y),
            BinOp::Or => return self.r(RegOp::Tmax, x, y),
            BinOp::Xor => return self.r(RegOp::Tsum, x, y),
            BinOp::Tmul => return self.r(RegOp::Tmul, x, y),
            BinOp::Tcons => return self.r(RegOp::Tcons, x, y),
            _ => unreachable!("not arithmetic: {op:?}"),
        };
        self.wrap_ternary(raw, ty)
    }

    /// 64-bit arithmetic on pairs (spec §6.11).
    fn pair(&mut self, op: BinOp, ty: &Type, a: Val, b: Val) -> Val {
        let signed = ty.is_signed();
        let (alo, ahi) = a.p();
        let (blo, bhi) = b.p();
        let fix_hi = |g: &mut Self, hi: Operand| g.wrap(hi, 32, signed);
        match op {
            BinOp::Add | BinOp::Sub => {
                let rop = if op == BinOp::Add {
                    RegOp::Add
                } else {
                    RegOp::Sub
                };
                let lo = self.r(rop, alo, blo);
                let carry = self.r(RegOp::Bsh, lo, Operand::K(-32));
                let lo = self.wrap(lo, 32, false);
                let hi = self.r(rop, ahi, bhi);
                let hi = self.r(RegOp::Add, hi, carry);
                Val::P(lo, fix_hi(self, hi))
            }
            BinOp::Mul => {
                let u32w = width(32, false);
                let lo = self.bin(Alu::Bmul(u32w), alo, blo);
                let mut s = self.bin(Alu::Bmulh(u32w), alo, blo);
                for (x, y) in [(alo, bhi), (ahi, blo)] {
                    // A 32-bit operand has a high half of 0.
                    if x != K0 && y != K0 {
                        let h = self.bin(Alu::Bmul(u32w), x, y);
                        s = self.r(RegOp::Add, s, h);
                    }
                }
                Val::P(lo, fix_hi(self, s))
            }
            BinOp::And | BinOp::Or | BinOp::Xor => {
                let rop = match op {
                    BinOp::And => RegOp::Band,
                    BinOp::Or => RegOp::Bor,
                    _ => RegOp::Bxor,
                };
                Val::P(self.r(rop, alo, blo), self.r(rop, ahi, bhi))
            }
            BinOp::Shl | BinOp::Shr if matches!(shift_count(b), Operand::K(k) if (1..64).contains(&k)) =>
            {
                let Operand::K(k) = shift_count(b) else {
                    unreachable!("checked")
                };
                let (lo, hi) = self.shift_pair(op == BinOp::Shl, alo, ahi, k);
                Val::P(lo, fix_hi(self, hi))
            }
            BinOp::Div | BinOp::Rem | BinOp::Shl | BinOp::Shr => {
                let (name, args) = match op {
                    BinOp::Div => (
                        if signed { "__divdi3" } else { "__udivdi3" },
                        vec![alo, ahi, blo, bhi],
                    ),
                    BinOp::Rem => (
                        if signed { "__moddi3" } else { "__umoddi3" },
                        vec![alo, ahi, blo, bhi],
                    ),
                    BinOp::Shl => ("__ashldi3", vec![alo, ahi, shift_count(b)]),
                    _ => (
                        if signed { "__ashrdi3" } else { "__lshrdi3" },
                        vec![alo, ahi, shift_count(b)],
                    ),
                };
                let r = self.call_words(Callee::Direct(name.into()), args, 2);
                Val::P(r[0], fix_hi(self, r[1]))
            }
            _ => unreachable!("not arithmetic: {op:?}"),
        }
    }

    /// A 64-bit value shifted by a constant `k` in 1 … 63, as the routines of
    /// the runtime do it for any. The high half is to be wrapped to its type,
    /// whose sign it has.
    fn shift_pair(&mut self, left: bool, lo: Operand, hi: Operand, k: i128) -> (Operand, Operand) {
        let u32w = width(32, false);
        let power = |k: i128| Operand::K(1 << k);
        match (left, k < 32) {
            (true, true) => {
                let up = self.r(RegOp::Bsh, lo, Operand::K(k - 32));
                let hi = self.bin(Alu::Bmul(u32w), hi, power(k));
                let lo = self.bin(Alu::Bmul(u32w), lo, power(k));
                (lo, self.r(RegOp::Add, hi, up))
            }
            (true, false) => {
                let hi = if k == 32 {
                    lo
                } else {
                    self.bin(Alu::Bmul(u32w), lo, power(k - 32))
                };
                (K0, hi)
            }
            (false, true) => {
                let down = self.bin(Alu::Bmul(u32w), hi, power(32 - k));
                let lo = self.r(RegOp::Bsh, lo, Operand::K(-k));
                let hi = self.r(RegOp::Bsh, hi, Operand::K(-k));
                (self.r(RegOp::Add, lo, down), hi)
            }
            (false, false) => {
                let lo = self.r(RegOp::Bsh, hi, Operand::K(32 - k));
                let lo = self.wrap(lo, 32, false);
                (lo, self.r(RegOp::Bsh, hi, Operand::K(-32)))
            }
        }
    }

    fn call(&mut self, f: &Expr, args: &[Expr], ret: &Ty) -> Result<Val> {
        let callee = match &f.kind {
            ExprKind::Decay(x) => match &x.kind {
                ExprKind::Var(v) if v.ty.func().is_some() => {
                    let Storage::Global(l) = &v.storage else {
                        unreachable!()
                    };
                    Callee::Direct(l.clone())
                }
                _ => Callee::Indirect(self.expr(f)?.w()),
            },
            _ => Callee::Indirect(self.expr(f)?.w()),
        };
        // Arguments after the named ones of a variadic function.
        let named = match &*f.ty {
            Type::Ptr(t) => t.func().filter(|t| t.variadic).map(|t| t.params.len()),
            _ => None,
        };
        let mut words = Args::default();
        let big_ret = ret.is_struct() && ret.struct_in_registers().is_none();
        let hidden = if big_ret {
            let s = self.slot(ret.size(), ret.align());
            let a = self.frame(s);
            words.word(a, false);
            Some(a)
        } else {
            None
        };
        for (i, a) in args.iter().enumerate() {
            let v = self.expr(a)?;
            let extra = named.is_some_and(|n| i >= n);
            if let Some(format) = a.ty.real_format() {
                if extra {
                    for w in self.real_words(v.w()) {
                        words.word(w, true);
                    }
                } else {
                    words.real(v.w(), format);
                }
                continue;
            }
            if a.ty.is_struct() {
                if a.ty.struct_in_registers().is_some() {
                    for w in self.struct_words(v.w(), &a.ty) {
                        words.word(w, extra);
                    }
                } else {
                    let s = self.slot(a.ty.size(), a.ty.align());
                    let tmp = self.frame(s);
                    self.copy(tmp, v.w(), a.ty.size());
                    words.word(tmp, extra);
                }
                continue;
            }
            match v {
                Val::P(lo, hi) => {
                    words.word(lo, extra);
                    words.word(hi, extra);
                }
                Val::None => {
                    return Err(Diagnostic::error(
                        &a.pos,
                        "a void value cannot be an argument",
                    ));
                }
                v => words.word(v.w(), extra),
            }
        }
        if ret.is_ternary_real() {
            let dst = self.f.new_real();
            return Ok(Val::W(self.call_placed(callee, words, vec![dst])[0]));
        }
        let results = if ret.is_void() {
            0
        } else if big_ret {
            1
        } else {
            ret.words()
        };
        let dsts = (0..results).map(|_| self.f.new_value()).collect();
        let r = self.call_placed(callee, words, dsts);
        Ok(if ret.is_void() {
            Val::None
        } else if let Some(h) = hidden {
            Val::M(h)
        } else if ret.is_struct() {
            let s = self.slot(ret.size(), ret.align());
            let tmp = self.frame(s);
            self.words_to_struct(tmp, ret, &r);
            Val::M(tmp)
        } else if ret.is_pair() {
            Val::P(r[0], r[1])
        } else {
            Val::W(r[0])
        })
    }

    /// The two words of a `__tdouble`, low first. No instruction moves them from
    /// one kind of register to the other, so they go by the stack.
    fn real_words(&mut self, x: Operand) -> [Operand; 2] {
        if let Operand::R(x) = x {
            let (high, low) = x.to_words();
            return [low, high].map(|w| Operand::K(w.into()));
        }
        let s = self.slot(6, 3);
        let base = self.frame(s);
        self.store_scalar(base, 0, &Type::TDouble, Val::W(x));
        [0, 3].map(|off| self.load(LoadOp::Lw, base, off))
    }

    /// Branches to `t` if `e` is true, else to `f`.
    fn cond_branch(&mut self, e: &Expr, t: B, f: B) -> Result<()> {
        let before = self.go_to(&e.pos);
        let done = self.cond_branch_here(e, t, f);
        self.at = before;
        done
    }

    fn cond_branch_here(&mut self, e: &Expr, t: B, f: B) -> Result<()> {
        match &e.kind {
            ExprKind::Int(v) => {
                self.terminate(Term::Jump(if *v != 0 { t } else { f }));
            }
            ExprKind::LogAnd(a, b) => {
                let mid = self.new_block();
                self.cond_branch(a, mid, f)?;
                self.seal(mid);
                self.cur = mid;
                self.cond_branch(b, t, f)?;
            }
            ExprKind::LogOr(a, b) => {
                let mid = self.new_block();
                self.cond_branch(a, t, mid)?;
                self.seal(mid);
                self.cur = mid;
                self.cond_branch(b, t, f)?;
            }
            ExprKind::Unary(UnOp::LogNot, a) => self.cond_branch(a, f, t)?,
            ExprKind::Binary(op, a, b) if op.is_comparison() => {
                let av = self.expr(a)?;
                let bv = self.expr(b)?;
                let (op, x, y) = self.compare(*op, &a.ty, av, bv);
                let targets = match op {
                    BinOp::Lt => [t, f, f],
                    BinOp::Le => [t, t, f],
                    BinOp::Gt => [f, f, t],
                    BinOp::Ge => [f, t, t],
                    BinOp::Eq => [f, t, f],
                    _ => [t, f, t],
                };
                self.terminate(Term::Branch {
                    a: x,
                    b: y,
                    targets,
                });
            }
            _ => {
                let v = self.expr(e)?;
                let x = self.truth(v);
                self.terminate(Term::Branch {
                    a: x,
                    b: K0,
                    targets: [t, f, t],
                });
            }
        }
        Ok(())
    }

    // ----- statements -----

    fn params(&mut self, fd: &FuncDef) {
        let ft = fd.ty.func().expect("a function");
        let mut places = Places::default();
        let param = |g: &mut Self, places: &mut Places| {
            let index = places.word(false);
            g.value(|dst| Inst::Param { dst, index })
        };
        if ft.ret.is_struct() && ft.ret.struct_in_registers().is_none() {
            self.hidden = Some(param(self, &mut places));
        }
        for v in &fd.params {
            let Storage::Local(i) = v.storage else {
                unreachable!()
            };
            let ty = &v.ty;
            if ty.is_struct() {
                if let Some(n) = ty.struct_in_registers() {
                    let ws: Vec<Operand> = (0..n).map(|_| param(self, &mut places)).collect();
                    let Loc::Slot(s) = self.locs[i] else {
                        unreachable!()
                    };
                    let a = self.frame(s);
                    self.words_to_struct(a, ty, &ws);
                } else {
                    self.locs[i] = Loc::Indirect(param(self, &mut places));
                }
                continue;
            }
            let val = if let Some(format) = ty.real_format() {
                let place = places.real(format);
                Val::W(self.real_value(|dst| Inst::ParamReal { dst, place }))
            } else if ty.is_pair() {
                let lo = param(self, &mut places);
                let hi = param(self, &mut places);
                Val::P(lo, hi)
            } else {
                Val::W(param(self, &mut places))
            };
            let place = match self.locs[i].clone() {
                Loc::Ssa(vars) => Place::Ssa(vars),
                Loc::Slot(s) => Place::Mem(self.frame(s), 0),
                Loc::Indirect(a) => Place::Mem(a, 0),
            };
            self.store_place(&place, ty, val);
        }
        self.named_words = if places.stack > 0 {
            6 + usize::try_from(places.stack).expect("counted from 0")
        } else {
            places.words
        };
    }

    fn init(&mut self, v: &crate::ast::Var, init: &Init) -> Result<()> {
        let Storage::Local(i) = v.storage else {
            unreachable!()
        };
        let loc = self.locs[i].clone();
        if let Loc::Ssa(vars) = loc {
            let val = self.expr(&init.items[0].value)?;
            self.store_place(&Place::Ssa(vars), &v.ty, val);
            return Ok(());
        }
        let Loc::Slot(s) = loc else { unreachable!() };
        let base = self.frame(s);
        if init.zero {
            self.zero(base, v.ty.size());
        }
        for it in &init.items {
            let val = self.expr(&it.value)?;
            let place = match it.bits {
                Some(b) => Place::Bits(base, it.offset, b),
                None => Place::Mem(base, it.offset),
            };
            self.store_place(&place, &it.value.ty, val);
        }
        Ok(())
    }

    fn label_block(&mut self, name: &str) -> B {
        if let Some(b) = self.labels.get(name) {
            return *b;
        }
        let b = self.new_block();
        self.labels.insert(name.to_string(), b);
        b
    }

    #[allow(clippy::too_many_lines)]
    fn stmt(&mut self, s: &Stmt) -> Result<()> {
        match s {
            Stmt::Expr(e) => {
                self.go_to(&e.pos);
                self.expr(e)?;
            }
            Stmt::Decl(v, init) => {
                if let Some(init) = init {
                    if let Some(first) = init.items.first() {
                        self.go_to(&first.value.pos);
                    }
                    self.init(v, init)?;
                }
            }
            Stmt::If(c, a, b) => {
                self.go_to(&c.pos);
                let (t, join) = (self.new_block(), self.new_block());
                let f = if b.is_some() { self.new_block() } else { join };
                self.cond_branch(c, t, f)?;
                self.seal(t);
                self.cur = t;
                self.stmt(a)?;
                self.jump_to(join);
                if let Some(b) = b {
                    self.seal(f);
                    self.cur = f;
                    self.stmt(b)?;
                    self.jump_to(join);
                }
                self.seal(join);
            }
            Stmt::While(c, body) => {
                self.go_to(&c.pos);
                let (head, inner, exit) = (self.new_block(), self.new_block(), self.new_block());
                self.jump_to(head);
                self.cond_branch(c, inner, exit)?;
                self.seal(inner);
                self.cur = inner;
                self.loop_body(body, exit, head)?;
                self.go_to(&c.pos);
                self.jump_to(head);
                self.seal(head);
                self.seal(exit);
                self.cur = exit;
            }
            Stmt::DoWhile(body, c) => {
                let (inner, test, exit) = (self.new_block(), self.new_block(), self.new_block());
                self.jump_to(inner);
                self.loop_body(body, exit, test)?;
                self.jump_to(test);
                self.seal(test);
                self.cond_branch(c, inner, exit)?;
                self.seal(inner);
                self.seal(exit);
                self.cur = exit;
            }
            Stmt::For(init, c, step, body) => {
                if let Some(i) = init {
                    self.stmt(i)?;
                }
                let (head, inner, next, exit) = (
                    self.new_block(),
                    self.new_block(),
                    self.new_block(),
                    self.new_block(),
                );
                self.jump_to(head);
                match c {
                    Some(c) => self.cond_branch(c, inner, exit)?,
                    None => self.terminate(Term::Jump(inner)),
                }
                self.seal(inner);
                self.cur = inner;
                self.loop_body(body, exit, next)?;
                self.jump_to(next);
                self.seal(next);
                if let Some(st) = step {
                    self.expr(st)?;
                }
                self.jump_to(head);
                self.seal(head);
                self.seal(exit);
                self.cur = exit;
            }
            Stmt::Block(v) => {
                for s in v {
                    self.stmt(s)?;
                }
            }
            Stmt::Return(e, pos) => {
                self.go_to(pos);
                let words = match e {
                    None => self.zeros(),
                    Some(e) => {
                        let v = self.expr(e)?;
                        let ret = self.ret.clone();
                        if ret.is_void() {
                            Vec::new()
                        } else if let Some(h) = self.hidden {
                            self.copy(h, v.w(), ret.size());
                            vec![h]
                        } else if ret.is_struct() {
                            self.struct_words(v.w(), &ret)
                        } else {
                            match v {
                                Val::P(lo, hi) => vec![lo, hi],
                                v => vec![v.w()],
                            }
                        }
                    }
                };
                self.terminate(Term::Ret(words));
            }
            Stmt::Break => {
                let b = *self.breaks.last().expect("checked by the parser");
                self.terminate(Term::Jump(b));
            }
            Stmt::Continue => {
                let b = *self.continues.last().expect("checked by the parser");
                self.terminate(Term::Jump(b));
            }
            Stmt::Goto(l, pos) => {
                self.go_to(pos);
                let b = self.label_block(l);
                self.terminate(Term::Jump(b));
            }
            Stmt::Label(l, body) => {
                let b = self.label_block(l);
                self.jump_to(b);
                self.stmt(body)?;
            }
            Stmt::Switch {
                value,
                body,
                cases,
                default,
            } => {
                self.go_to(&value.pos);
                let v = self.expr(value)?;
                let exit = self.new_block();
                let mut blocks = HashMap::new();
                for (_, n) in cases {
                    blocks.insert(*n, self.new_block());
                }
                if let Some(n) = default {
                    blocks.insert(*n, self.new_block());
                }
                let fallback = default.map_or(exit, |n| blocks[&n]);
                let mut sorted: Vec<(i128, B)> =
                    cases.iter().map(|(c, n)| (*c, blocks[n])).collect();
                sorted.sort_by_key(|c| c.0);
                self.dispatch(v, value.ty.is_pair(), &sorted, fallback);
                self.cases.push(blocks.clone());
                self.breaks.push(exit);
                let r = self.stmt(body);
                self.breaks.pop();
                self.cases.pop();
                r?;
                self.jump_to(exit);
                for b in blocks.values() {
                    self.seal(*b);
                }
                self.seal(exit);
            }
            Stmt::Case(n, body) => {
                let b = self.cases.last().expect("inside a switch")[n];
                self.jump_to(b);
                self.stmt(body)?;
            }
            Stmt::Null => {}
        }
        Ok(())
    }

    fn loop_body(&mut self, body: &Stmt, exit: B, cont: B) -> Result<()> {
        self.breaks.push(exit);
        self.continues.push(cont);
        let r = self.stmt(body);
        self.breaks.pop();
        self.continues.pop();
        r
    }

    /// A balanced ternary search over the sorted `case` values: each `B3`
    /// splits the cases into those below, equal to and above one value.
    fn dispatch(&mut self, v: Val, pair: bool, cases: &[(i128, B)], fallback: B) {
        if cases.is_empty() {
            self.terminate(Term::Jump(fallback));
            return;
        }
        let mid = cases.len() / 2;
        let (k, hit) = cases[mid];
        let (x, y) = if pair {
            let (lo, hi) = pair_const(k);
            self.compare_operands(v, Val::P(lo, hi))
        } else {
            (v.w(), Operand::K(k))
        };
        let below = if mid == 0 { fallback } else { self.new_block() };
        let above = if mid + 1 == cases.len() {
            fallback
        } else {
            self.new_block()
        };
        self.terminate(Term::Branch {
            a: x,
            b: y,
            targets: [below, hit, above],
        });
        for (blk, range) in [(below, &cases[..mid]), (above, &cases[mid + 1..])] {
            if blk != fallback {
                self.seal(blk);
                self.cur = blk;
                self.dispatch(v, pair, range, fallback);
            }
        }
    }
}

/// The word holding a shift count: the low half of a 64-bit count.
fn shift_count(b: Val) -> Operand {
    match b {
        Val::P(lo, _) => lo,
        v => v.w(),
    }
}

/// The range of values of an integer type.
fn from_range(t: &Type) -> (i128, i128) {
    if t.is_integer() {
        t.range()
    } else {
        (i128::MIN, i128::MAX)
    }
}

/// For each tryte of `ty`, whether it holds data rather than padding.
fn data_octets(ty: &Type) -> Vec<bool> {
    fn mark(ty: &Type, off: i64, out: &mut [bool]) {
        match ty.plain() {
            Type::Struct(_) => {
                for m in ty.struct_def().expect("complete").members {
                    match m.bits {
                        Some(b) => {
                            let first = off + m.offset + i64::from(b.shift) / 8;
                            let last = off + m.offset + i64::from(b.shift + b.width - 1) / 8;
                            out[first as usize..=last as usize].fill(true);
                        }
                        None => mark(&m.ty, off + m.offset, out),
                    }
                }
            }
            Type::Array(e, Some(n)) => {
                for i in 0..*n {
                    mark(e, off + i * e.size(), out);
                }
            }
            _ => {
                for i in 0..ty.size() {
                    out[(off + i) as usize] = true;
                }
            }
        }
    }
    debug_assert!(all_binary(ty));
    let mut out = vec![false; ty.size() as usize];
    mark(ty, 0, &mut out);
    out
}
