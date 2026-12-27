//! The intermediate representation (ADR-0022).
//!
//! A function is a control-flow graph of basic blocks. Every value is one
//! word and has one definition: the IR is in static single assignment (SSA)
//! form until [`crate::opt::leave_ssa`] replaces the φ functions by copies.
//! A 64-bit C value is two IR values, its low and high halves (spec §11.4).
//! A ternary real is one value too, of another **class**: it lives in the
//! registers of real numbers, always as an `F54` (spec §13.4).
//!
//! The operations are close to TISA's, so that instruction selection is a
//! one-to-one choice between a register and an immediate form. The text form
//! printed by `--emit=ir` is described in `tricc/README.md`.

use core::fmt::{self, Write as _};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use tisa::instruction::{DivMode, LoadOp, RealOp, RegOp, StoreOp, Width};
use tisa::real::{F54, Format};

/// A virtual register: the number of an IR value.
pub type V = u32;
/// The number of a basic block.
pub type B = usize;

/// An operand: a value, or a constant word.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Operand {
    /// A value.
    V(V),
    /// A constant, within the range of a word.
    K(i128),
    /// The address of a stack slot plus an offset in trytes. It is known
    /// when the frame is laid out, so it takes no register.
    F(usize, i64),
    /// A real constant.
    R(F54),
}

impl fmt::Display for Operand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::V(v) => write!(f, "%{v}"),
            Self::K(k) => write!(f, "{k}"),
            Self::F(slot, off) => write!(f, "frame {slot}{off:+}"),
            Self::R(x) => {
                let (high, low) = x.to_words();
                write!(f, "real {high}:{low}")
            }
        }
    }
}

/// A computation on two words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Alu {
    /// A register–register operation of TISA (spec §5.3–§5.6, §6.5–§6.6).
    R(RegOp),
    /// `DIV` in a rounding mode.
    Div(DivMode),
    /// `REM` in a rounding mode.
    Rem(DivMode),
    /// `BMULU` or `BMULS` (spec §6.8).
    Bmul(Width),
    /// `BMULH` by 2ⁿ.
    Bmulh(Width),
}

impl Alu {
    /// The mnemonic, as TAS writes it.
    #[must_use]
    pub fn mnemonic(self) -> String {
        match self {
            Self::R(op) => op.opcode().mnemonic().to_string(),
            Self::Div(m) => format!("DIV{}", m.suffix()),
            Self::Rem(m) => format!("REM{}", m.suffix()),
            Self::Bmul(w) => format!("BMUL{}", if w.is_signed() { 'S' } else { 'U' }),
            Self::Bmulh(_) => "BMULH".into(),
        }
    }

    /// Whether `a op b = b op a`.
    #[must_use]
    pub const fn commutative(self) -> bool {
        matches!(
            self,
            Self::R(
                RegOp::Add
                    | RegOp::Mul
                    | RegOp::Tmin
                    | RegOp::Tmax
                    | RegOp::Tmul
                    | RegOp::Tsum
                    | RegOp::Tcons
                    | RegOp::Band
                    | RegOp::Bor
                    | RegOp::Bxor
            ) | Self::Bmul(_)
                | Self::Bmulh(_)
        )
    }
}

/// What a call calls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Callee {
    /// A symbol.
    Direct(String),
    /// An address held in a value.
    Indirect(Operand),
}

/// A stack argument (spec §11.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StackArg {
    /// Which word of the stack arguments it begins at.
    pub word: i64,
    /// The value.
    pub val: Operand,
    /// For a real, the format it has there.
    pub format: Option<Format>,
}

impl StackArg {
    /// The words it takes.
    #[must_use]
    pub const fn words(&self) -> i64 {
        match self.format {
            Some(Format::F54) => 2,
            _ => 1,
        }
    }
}

/// An instruction that is not a terminator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Inst {
    /// `dst ← a op b`.
    Bin {
        /// Result.
        dst: V,
        /// Operation.
        op: Alu,
        /// Left operand.
        a: Operand,
        /// Right operand.
        b: Operand,
    },
    /// `dst ← wrapU(a, n)` or `wrapS(a, n)` (spec §6.7).
    Wrap {
        /// Result.
        dst: V,
        /// Width.
        width: Width,
        /// Operand.
        a: Operand,
    },
    /// `dst ← a`.
    Copy {
        /// Result.
        dst: V,
        /// Operand.
        a: Operand,
    },
    /// `dst ← address of sym + off`.
    Addr {
        /// Result.
        dst: V,
        /// Symbol.
        sym: String,
        /// Offset in trytes.
        off: i64,
    },
    /// `dst ← address of stack slot + off`.
    Frame {
        /// Result.
        dst: V,
        /// Slot number.
        slot: usize,
        /// Offset in trytes.
        off: i64,
    },
    /// `dst ← memory at base + off`.
    Load {
        /// Result.
        dst: V,
        /// The load.
        op: LoadOp,
        /// Address.
        base: Operand,
        /// Offset in trytes.
        off: i64,
    },
    /// `memory at base + off ← val`.
    Store {
        /// The store.
        op: StoreOp,
        /// Value.
        val: Operand,
        /// Address.
        base: Operand,
        /// Offset in trytes.
        off: i64,
        /// Its source line.
        at: At,
    },
    /// A call: the arguments go to `a0` … `a5`, `f1` … `f6` and the stack (spec
    /// §11.5); the results come from `a0` and `a1`, or from `f1`.
    Call {
        /// Results, at most two.
        dsts: Vec<V>,
        /// Target.
        callee: Callee,
        /// The words in `a0` … `a5`.
        args: Vec<Operand>,
        /// The reals in `f1` … `f6`.
        reals: Vec<Operand>,
        /// The stack arguments.
        stack: Vec<StackArg>,
        /// Its source line.
        at: At,
    },
    /// `dst ←` incoming argument word `index`.
    Param {
        /// Result.
        dst: V,
        /// Word index: 0 … 5 are `a0` … `a5`, then the stack.
        index: usize,
    },
    /// `dst ←` the address where `a0` was saved by a variadic function: the
    /// first of its argument words in memory (spec §11.5).
    VaBase {
        /// Result.
        dst: V,
    },
    /// `dst ← tp`, the thread pointer.
    ThreadPointer {
        /// Result.
        dst: V,
    },
    /// `dst ← a op b` on reals, cut to a format (spec §13.5).
    Real {
        /// Result.
        dst: V,
        /// Operation.
        op: RealOp,
        /// The format of the result.
        format: Format,
        /// Left operand.
        a: Operand,
        /// Right operand.
        b: Operand,
    },
    /// `dst ←` the order of two reals: −1, 0, 1, or 2 with a NaN.
    Fcmp {
        /// Result, a word.
        dst: V,
        /// Left operand.
        a: Operand,
        /// Right operand.
        b: Operand,
    },
    /// `dst ←` the real `a` as a word, rounded toward 0.
    Ftow {
        /// Result, a word.
        dst: V,
        /// Operand.
        a: Operand,
    },
    /// `dst ←` the word `a` as a real.
    Wtof {
        /// Result.
        dst: V,
        /// The format of the result.
        format: Format,
        /// Operand, a word.
        a: Operand,
    },
    /// `dst ←` the real in memory at base + off.
    LoadReal {
        /// Result.
        dst: V,
        /// Its format there.
        format: Format,
        /// Address.
        base: Operand,
        /// Offset in trytes.
        off: i64,
    },
    /// `real in memory at base + off ← val`.
    StoreReal {
        /// Its format there.
        format: Format,
        /// Value.
        val: Operand,
        /// Address.
        base: Operand,
        /// Offset in trytes.
        off: i64,
        /// Its source line.
        at: At,
    },
    /// `dst ←` an incoming real argument.
    ParamReal {
        /// Result.
        dst: V,
        /// Where it is.
        place: RealPlace,
    },
}

/// Where a real argument is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RealPlace {
    /// The index of a register: 0 … 5 are `f1` … `f6`.
    Register(usize),
    /// A word of the stack arguments, and the format there.
    Stack(i64, Format),
}

impl Inst {
    /// The value the instruction defines, if one.
    #[must_use]
    pub fn dst(&self) -> Option<V> {
        match self {
            Self::Bin { dst, .. }
            | Self::Wrap { dst, .. }
            | Self::Copy { dst, .. }
            | Self::Addr { dst, .. }
            | Self::Frame { dst, .. }
            | Self::Load { dst, .. }
            | Self::Param { dst, .. }
            | Self::VaBase { dst }
            | Self::ThreadPointer { dst }
            | Self::Real { dst, .. }
            | Self::Fcmp { dst, .. }
            | Self::Ftow { dst, .. }
            | Self::Wtof { dst, .. }
            | Self::LoadReal { dst, .. }
            | Self::ParamReal { dst, .. } => Some(*dst),
            Self::Store { .. } | Self::StoreReal { .. } | Self::Call { .. } => None,
        }
    }

    /// Every value the instruction defines.
    #[must_use]
    pub fn defs(&self) -> Vec<V> {
        match self {
            Self::Call { dsts, .. } => dsts.clone(),
            _ => self.dst().into_iter().collect(),
        }
    }

    /// The operands the instruction reads.
    pub fn operands_mut(&mut self) -> Vec<&mut Operand> {
        match self {
            Self::Bin { a, b, .. } | Self::Real { a, b, .. } | Self::Fcmp { a, b, .. } => {
                vec![a, b]
            }
            Self::Wrap { a, .. }
            | Self::Copy { a, .. }
            | Self::Ftow { a, .. }
            | Self::Wtof { a, .. } => vec![a],
            Self::Load { base, .. } | Self::LoadReal { base, .. } => vec![base],
            Self::Store { val, base, .. } | Self::StoreReal { val, base, .. } => vec![val, base],
            Self::Call {
                callee,
                args,
                reals,
                stack,
                ..
            } => {
                let mut v: Vec<&mut Operand> = args.iter_mut().collect();
                v.extend(stack.iter_mut().map(|s| &mut s.val));
                v.extend(reals.iter_mut());
                if let Callee::Indirect(o) = callee {
                    v.push(o);
                }
                v
            }
            Self::Addr { .. }
            | Self::Frame { .. }
            | Self::Param { .. }
            | Self::ParamReal { .. }
            | Self::VaBase { .. }
            | Self::ThreadPointer { .. } => Vec::new(),
        }
    }

    /// The values the instruction reads.
    #[must_use]
    pub fn uses(&self) -> Vec<V> {
        let mut c = self.clone();
        c.operands_mut()
            .into_iter()
            .filter_map(|o| match o {
                Operand::V(v) => Some(*v),
                Operand::K(_) | Operand::F(..) | Operand::R(_) => None,
            })
            .collect()
    }

    /// Whether removing the instruction, when its results are unused, changes
    /// nothing a C program can rely on. A load is never removed: it may read
    /// a device register through a `volatile` pointer, and it may fault.
    #[must_use]
    pub const fn is_pure(&self) -> bool {
        !matches!(
            self,
            Self::Store { .. }
                | Self::StoreReal { .. }
                | Self::Call { .. }
                | Self::Load { .. }
                | Self::LoadReal { .. }
        )
    }
}

/// A φ function: `dst` is the argument of the predecessor control came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Phi {
    /// Result.
    pub dst: V,
    /// One argument per predecessor.
    pub args: Vec<(B, Operand)>,
}

/// A source line: a number from 1 into [`Function::places`], or 0 if it is
/// not known.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct At(pub usize);

/// How a block ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Term {
    /// Go to a block.
    Jump(B),
    /// `B3`: go to `targets[0]`, `[1]` or `[2]` when `a` is less than, equal
    /// to or greater than `b` (spec §5.8).
    Branch {
        /// Left operand.
        a: Operand,
        /// Right operand.
        b: Operand,
        /// The targets for less, equal and greater.
        targets: [B; 3],
    },
    /// Return these words in `a0` and `a1`, or this real in `f1`.
    Ret(Vec<Operand>),
}

impl Term {
    /// The distinct successors, in order.
    #[must_use]
    pub fn succs(&self) -> Vec<B> {
        match self {
            Self::Jump(b) => vec![*b],
            Self::Branch { targets, .. } => {
                let mut v = Vec::new();
                for t in targets {
                    if !v.contains(t) {
                        v.push(*t);
                    }
                }
                v
            }
            Self::Ret(_) => Vec::new(),
        }
    }

    /// The operands the terminator reads.
    pub fn operands_mut(&mut self) -> Vec<&mut Operand> {
        match self {
            Self::Jump(_) => Vec::new(),
            Self::Branch { a, b, .. } => vec![a, b],
            Self::Ret(v) => v.iter_mut().collect(),
        }
    }

    /// Replaces successor `from` by `to`.
    pub fn retarget(&mut self, from: B, to: B) {
        match self {
            Self::Jump(b) if *b == from => *b = to,
            Self::Branch { targets, .. } => {
                for t in targets.iter_mut() {
                    if *t == from {
                        *t = to;
                    }
                }
            }
            _ => {}
        }
    }
}

/// A basic block.
#[derive(Clone, Debug)]
pub struct Block {
    /// φ functions, at the start of the block.
    pub phis: Vec<Phi>,
    /// Instructions.
    pub insts: Vec<Inst>,
    /// The terminator.
    pub term: Term,
    /// The source line of the terminator.
    pub at: At,
}

/// A stack slot of a function: a local object in memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    /// Size in trytes.
    pub size: i64,
    /// Alignment.
    pub align: i64,
}

/// A function in IR form.
#[derive(Clone, Debug)]
pub struct Function {
    /// Its symbol.
    pub name: String,
    /// Whether the symbol is local to the file.
    pub is_static: bool,
    /// Whether it is variadic, so it saves `a0` … `a5` (spec §11.5).
    pub variadic: bool,
    /// Blocks; block 0 is the entry.
    pub blocks: Vec<Block>,
    /// Stack slots.
    pub slots: Vec<Slot>,
    /// The number of values: every value is below it.
    pub values: V,
    /// The values that are reals.
    pub reals: HashSet<V>,
    /// The source lines, each a file and a line, that an [`At`] names.
    pub places: Vec<(Rc<str>, u32)>,
    /// The source line of the instruction that defines a value.
    pub lines: HashMap<V, At>,
}

impl Function {
    /// The source line of an instruction, as far as it is known: what the
    /// optimizer makes has none.
    #[must_use]
    pub fn line_of(&self, inst: &Inst) -> At {
        match inst {
            Inst::Store { at, .. } | Inst::StoreReal { at, .. } | Inst::Call { at, .. } => *at,
            _ => inst
                .dst()
                .and_then(|v| self.lines.get(&v))
                .copied()
                .unwrap_or_default(),
        }
    }

    /// A new value.
    pub fn new_value(&mut self) -> V {
        self.values += 1;
        self.values - 1
    }

    /// A new value that is a real.
    pub fn new_real(&mut self) -> V {
        let v = self.new_value();
        self.reals.insert(v);
        v
    }

    /// A new value of the class of `v`.
    pub fn new_like(&mut self, v: V) -> V {
        if self.reals.contains(&v) {
            self.new_real()
        } else {
            self.new_value()
        }
    }

    /// Whether an operand is a real.
    #[must_use]
    pub fn is_real(&self, o: Operand) -> bool {
        match o {
            Operand::R(_) => true,
            Operand::V(v) => self.reals.contains(&v),
            Operand::K(_) | Operand::F(..) => false,
        }
    }

    /// The predecessors of every block, without duplicates.
    #[must_use]
    pub fn preds(&self) -> Vec<Vec<B>> {
        let mut p = vec![Vec::new(); self.blocks.len()];
        for (b, block) in self.blocks.iter().enumerate() {
            for s in block.term.succs() {
                if !p[s].contains(&b) {
                    p[s].push(b);
                }
            }
        }
        p
    }

    /// The blocks reachable from the entry, in reverse postorder.
    #[must_use]
    pub fn reverse_postorder(&self) -> Vec<B> {
        let mut seen = vec![false; self.blocks.len()];
        let mut order = Vec::new();
        // An explicit stack of (block, next successor index).
        let mut stack = vec![(0, 0)];
        seen[0] = true;
        while let Some(&mut (b, ref mut i)) = stack.last_mut() {
            let succs = self.blocks[b].term.succs();
            if let Some(&s) = succs.get(*i) {
                *i += 1;
                if !seen[s] {
                    seen[s] = true;
                    stack.push((s, 0));
                }
            } else {
                order.push(b);
                stack.pop();
            }
        }
        order.reverse();
        order
    }

    /// The function as text, for `--emit=ir`.
    #[must_use]
    pub fn dump(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(
            s,
            "function {}{}{}",
            self.name,
            if self.is_static { " static" } else { "" },
            if self.variadic { " variadic" } else { "" }
        );
        for (i, slot) in self.slots.iter().enumerate() {
            let _ = writeln!(s, "  slot {i}: size {} align {}", slot.size, slot.align);
        }
        for b in self.reverse_postorder() {
            let block = &self.blocks[b];
            let _ = writeln!(s, "b{b}:");
            for phi in &block.phis {
                let args: Vec<String> =
                    phi.args.iter().map(|(p, o)| format!("b{p}: {o}")).collect();
                let _ = writeln!(s, "  %{} = phi {}", phi.dst, args.join(", "));
            }
            for inst in &block.insts {
                let _ = writeln!(s, "  {}", inst_text(inst));
            }
            let _ = match &block.term {
                Term::Jump(t) => writeln!(s, "  jump b{t}"),
                Term::Branch { a, b, targets } => writeln!(
                    s,
                    "  b3 {a}, {b}, b{}, b{}, b{}",
                    targets[0], targets[1], targets[2]
                ),
                Term::Ret(v) => {
                    let v: Vec<String> = v.iter().map(ToString::to_string).collect();
                    writeln!(s, "  ret {}", v.join(", "))
                }
            };
        }
        s
    }
}

fn width_text(w: Width) -> String {
    format!("{}{}", if w.is_signed() { 's' } else { 'u' }, w.bits())
}

/// The last letter of a load or store of a format.
const fn letter(f: Format) -> char {
    match f {
        Format::F27 => 'w',
        Format::F54 => 'd',
    }
}

/// One instruction as text.
#[must_use]
pub fn inst_text(inst: &Inst) -> String {
    match inst {
        Inst::Bin { dst, op, a, b } => {
            let extra = match op {
                Alu::Bmul(w) | Alu::Bmulh(w) => format!(" {}", w.bits()),
                _ => String::new(),
            };
            format!(
                "%{dst} = {} {a}, {b}{extra}",
                op.mnemonic().to_ascii_lowercase()
            )
        }
        Inst::Wrap { dst, width, a } => format!("%{dst} = wrap{} {a}", width_text(*width)),
        Inst::Copy { dst, a } => format!("%{dst} = {a}"),
        Inst::Addr { dst, sym, off } => format!("%{dst} = addr {sym}{off:+}"),
        Inst::Frame { dst, slot, off } => format!("%{dst} = frame {slot}{off:+}"),
        Inst::Load { dst, op, base, off } => format!(
            "%{dst} = {} {off}({base})",
            op.opcode().mnemonic().to_ascii_lowercase()
        ),
        Inst::Store {
            op, val, base, off, ..
        } => format!(
            "{} {val}, {off}({base})",
            op.opcode().mnemonic().to_ascii_lowercase()
        ),
        Inst::Call {
            dsts,
            callee,
            args,
            reals,
            stack,
            ..
        } => {
            let d: Vec<String> = dsts.iter().map(|v| format!("%{v}")).collect();
            let a: Vec<String> = args
                .iter()
                .chain(reals)
                .chain(stack.iter().map(|s| &s.val))
                .map(ToString::to_string)
                .collect();
            let c = match callee {
                Callee::Direct(s) => s.clone(),
                Callee::Indirect(o) => format!("*{o}"),
            };
            if d.is_empty() {
                format!("call {c}({})", a.join(", "))
            } else {
                format!("{} = call {c}({})", d.join(", "), a.join(", "))
            }
        }
        Inst::Param { dst, index } => format!("%{dst} = param {index}"),
        Inst::VaBase { dst } => format!("%{dst} = vabase"),
        Inst::ThreadPointer { dst } => format!("%{dst} = tp"),
        Inst::Real {
            dst,
            op,
            format,
            a,
            b,
        } => {
            let name = op.opcode().mnemonic().to_ascii_lowercase();
            let suffix = format.suffix().to_ascii_lowercase();
            format!("%{dst} = {name}{suffix} {a}, {b}")
        }
        Inst::Fcmp { dst, a, b } => format!("%{dst} = fcmp {a}, {b}"),
        Inst::Ftow { dst, a } => format!("%{dst} = ftow {a}"),
        Inst::Wtof { dst, format, a } => {
            format!("%{dst} = wtof{} {a}", format.suffix().to_ascii_lowercase())
        }
        Inst::LoadReal {
            dst,
            format,
            base,
            off,
        } => format!("%{dst} = fl{} {off}({base})", letter(*format)),
        Inst::StoreReal {
            format,
            val,
            base,
            off,
            ..
        } => format!("fs{} {val}, {off}({base})", letter(*format)),
        Inst::ParamReal { dst, place } => match place {
            RealPlace::Register(i) => format!("%{dst} = param real {i}"),
            RealPlace::Stack(word, format) => {
                format!("%{dst} = param stack {word} {}", letter(*format))
            }
        },
    }
}

/// An object with static storage, in assembly terms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Data {
    /// Its symbol.
    pub label: String,
    /// Whether the symbol is local to the file.
    pub is_static: bool,
    /// The section: `.data`, `.rodata` or `.bss`.
    pub section: &'static str,
    /// Alignment.
    pub align: i64,
    /// Size in trytes.
    pub size: i64,
    /// Directives that emit the contents, each with its offset and size;
    /// gaps are zeros.
    pub items: Vec<(i64, i64, String)>,
}

/// A translation unit in IR form.
#[derive(Clone, Debug, Default)]
pub struct Module {
    /// The functions.
    pub funcs: Vec<Function>,
    /// The objects.
    pub data: Vec<Data>,
}

impl Module {
    /// The module as text, for `--emit=ir`.
    #[must_use]
    pub fn dump(&self) -> String {
        let mut s = String::new();
        for d in &self.data {
            let _ = writeln!(
                s,
                "data {} {} size {} align {}",
                d.label, d.section, d.size, d.align
            );
            for (off, _, text) in &d.items {
                let _ = writeln!(s, "  [{off}] {text}");
            }
        }
        for f in &self.funcs {
            s.push_str(&f.dump());
        }
        s
    }
}
