//! The two-pass assembler (spec §10.3–§10.9).
//!
//! The source first goes through [`crate::source`], which expands macros and
//! inclusions. Then:
//!
//! **Pass 1** reads every line, defines labels and constants, expands
//! pseudo-instructions and advances the location counter of the current
//! section. Every statement's size is known here, because the values that
//! decide a size (`LI`, `.space`, `.align`, `.org`) must be absolute and
//! known on that line.
//!
//! **Pass 2** evaluates every expression. An absolute value is encoded at
//! once; a relocatable one becomes a relocation for the linker, unless the
//! assembler can compute it, as for a branch within one section.
//!
//! The result is a TRIUNE object (spec chapter 12). An image is that object
//! linked alone by `tld`.
//!
//! Errors do not stop either pass: every error of the program is reported,
//! each with its file and line.

use core::fmt;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;
use std::rc::Rc;

use tisa::image::Image;
use tisa::instruction::{
    CsrOp, DivMode, DivOp, Imm, Imm15, ImmOp, LoadOp, Offset, RealOp, RegOp, StoreOp, UpperOp,
    Width,
};
use tisa::notation::Hept;
use tisa::object::{
    self, Binding, Entry, MAX_ALIGN, Object, Reloc, RelocKind, Section, SectionKind, SectionName,
    Symbol, SymbolValue, Target,
};
use tisa::privileged::Csr;
use tisa::real::{self, F54, Format};
use tisa::ternary::{split, wrap};
use tisa::{FReg, Instruction, Reg, Tryte, Word};

use crate::source::{self, Reader, SourceLine};
use crate::syntax::{Expr, Operand, Statement, parse_line};

/// The address of `.text` in an image: the start of RAM, `0h1000` (spec §12.4).
pub const ORIGIN: i64 = 19_683;

/// An error in the source, with its file and line when it has them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// The included file of the error, or `None` for the main file.
    pub file: Option<String>,
    /// The line of the error, or `None` for an error about the whole program.
    pub line: Option<usize>,
    /// What is wrong.
    pub message: String,
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (&self.file, self.line) {
            (Some(file), Some(line)) => write!(f, "{file}:{line}: {}", self.message),
            (None, Some(line)) => write!(f, "line {line}: {}", self.message),
            (Some(file), None) => write!(f, "{file}: {}", self.message),
            (None, None) => f.write_str(&self.message),
        }
    }
}

impl std::error::Error for Diagnostic {}

/// The output of one statement, or of one instruction of a pseudo-instruction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// The address of the first tryte.
    pub addr: Word,
    /// The source line.
    pub line: usize,
    /// The trytes emitted, after linking.
    pub trytes: Vec<Tryte>,
    /// The instruction, if the item is one.
    pub instruction: Option<Instruction>,
}

/// An assembled and linked program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assembly {
    /// The entry point.
    pub entry: Word,
    /// Every item that is in the image, sorted by address.
    pub items: Vec<Item>,
    image: Image,
}

/// Evaluates an absolute expression that must be known on its line.
type Konst<'a> = &'a dyn Fn(&Expr) -> Result<i128, String>;

/// A value whose meaning may depend on labels.
#[derive(Clone, Debug)]
enum Val {
    /// An operand as written.
    Expr(Expr),
    /// Half of `LA`: the high or low part of wrap27(x − anchor), where
    /// `anchor` is the offset of the `AUIPC`.
    PcRel { high: bool, x: Expr, anchor: i128 },
}

/// An instruction whose immediates may still name labels.
#[derive(Clone, Debug)]
enum Proto {
    Ready(Instruction),
    Imm {
        op: ImmOp,
        rd: Reg,
        rs1: Reg,
        value: Val,
    },
    Load {
        op: LoadOp,
        rd: Reg,
        rs1: Reg,
        offset: Val,
    },
    Store {
        op: StoreOp,
        rs2: Reg,
        rs1: Reg,
        offset: Val,
    },
    LoadReal {
        format: Format,
        fd: FReg,
        rs1: Reg,
        offset: Val,
    },
    StoreReal {
        format: Format,
        fs2: FReg,
        rs1: Reg,
        offset: Val,
    },
    Jalr {
        rd: Reg,
        rs1: Reg,
        value: Val,
    },
    Upper {
        op: UpperOp,
        rd: Reg,
        value: Val,
    },
    Jal {
        rd: Reg,
        target: Expr,
    },
    B3 {
        rs1: Reg,
        rs2: Reg,
        targets: [Expr; 3],
    },
}

/// What a data directive emits per value.
#[derive(Clone, Copy, Debug)]
enum Unit {
    Tryte,
    Word,
    Octets(u8),
}

impl Unit {
    const fn size(self) -> usize {
        match self {
            Self::Tryte => 1,
            Self::Word => 3,
            Self::Octets(n) => n as usize,
        }
    }
}

#[derive(Clone, Debug)]
enum Content {
    Instruction(Proto),
    Values(Unit, Vec<Expr>),
    Trytes(Vec<Tryte>),
}

#[derive(Clone, Debug)]
struct Pending {
    offset: i128,
    /// Index of the source line.
    at: usize,
    content: Content,
    /// The line that a `.loc` said: a file and a number, 0 for none.
    place: Option<(usize, u32)>,
}

/// What a name stands for.
#[derive(Clone, Debug)]
enum Sym {
    /// A label: a section and an offset.
    Label(SectionName, i128),
    /// A constant defined by `.equ`.
    Const(i128),
}

/// What an expression evaluates to (spec §10.4).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Value {
    /// A number.
    Abs(i128),
    /// A target plus a number.
    Rel(Target, i128),
}

/// How a field is filled: now, or by the linker.
#[derive(Clone, Debug)]
enum Fill {
    Num(i128),
    Reloc(RelocKind, Target, i128),
}

/// `(%hi(x), %lo(x))`: x = h × 3⁹ + l (spec §10.4).
fn halves(x: i128) -> Result<(i128, i128), String> {
    if Word::new(x).is_none() {
        return Err(format!("{x} is not a word"));
    }
    Ok(split(x, 9))
}

fn fit<const N: u32>(v: i128, what: &str) -> Result<Imm<N>, String> {
    i64::try_from(v)
        .ok()
        .and_then(Imm::<N>::new)
        .ok_or_else(|| format!("{what} {v} is out of range (±{})", Imm::<N>::MAX))
}

fn arith(op: char, a: i128, b: i128) -> Result<i128, String> {
    let r = match op {
        '+' => a.checked_add(b),
        '-' => a.checked_sub(b),
        '*' => a.checked_mul(b),
        '/' | '%' if b == 0 => return Err("division by zero".to_owned()),
        '/' => a.checked_div(b),
        _ => a.checked_rem(b),
    };
    r.ok_or_else(|| "the value is too large".to_owned())
}

/// What is wrong with a real number where an integer goes.
fn not_an_integer(text: &str) -> String {
    format!("{text} is not an integer; only .tfloat and .tdouble take it")
}

/// The value of an operand of `.tfloat` or `.tdouble` (spec §10.7).
fn real_value(e: &Expr, format: Format) -> Result<F54, String> {
    match e {
        Expr::Real(text) => Ok(real::parse(text, format).expect("checked when it was read")),
        Expr::Number(n) => {
            let v = real::parse(&n.unsigned_abs().to_string(), format).expect("digits");
            Ok(if *n < 0 { -v } else { v })
        }
        Expr::Neg(x) => Ok(-real_value(x, format)?),
        Expr::Symbol(name) if name == "inf" => Ok(F54::INFINITY),
        Expr::Symbol(name) if name == "nan" => Ok(F54::NAN),
        _ => Err("expected a number, inf or nan".to_owned()),
    }
}

/// Evaluates an absolute expression whose constants are already defined.
fn konst(e: &Expr, symbols: &HashMap<String, Sym>) -> Result<i128, String> {
    match e {
        Expr::Number(n) => Ok(*n),
        Expr::Real(text) => Err(not_an_integer(text)),
        Expr::Symbol(name) => match symbols.get(name) {
            Some(Sym::Const(v)) => Ok(*v),
            _ => Err(format!(
                "{name} is not a constant defined on an earlier line"
            )),
        },
        Expr::Neg(x) => Ok(-konst(x, symbols)?),
        Expr::Binary(op, a, b) => arith(*op, konst(a, symbols)?, konst(b, symbols)?),
        Expr::Hi(x) => Ok(halves(konst(x, symbols)?)?.0),
        Expr::Lo(x) => Ok(halves(konst(x, symbols)?)?.1),
    }
}

/// Typed access to a statement's operands.
struct Ops<'a> {
    name: &'a str,
    operands: &'a [Operand],
    konst: Konst<'a>,
}

impl Ops<'_> {
    fn arity(&self, signature: &str) -> Result<(), String> {
        let expected = if signature.is_empty() {
            0
        } else {
            signature.split(", ").count()
        };
        if self.operands.len() == expected {
            Ok(())
        } else if expected == 0 {
            Err(format!("{} takes no operands", self.name))
        } else {
            Err(format!(
                "{} takes {expected} operands ({signature}), found {}",
                self.name,
                self.operands.len()
            ))
        }
    }

    fn wrong(&self, i: usize, expected: &str) -> String {
        format!(
            "operand {} of {} must be {expected}, not {}",
            i + 1,
            self.name,
            self.operands[i].kind()
        )
    }

    fn reg(&self, i: usize) -> Result<Reg, String> {
        match &self.operands[i] {
            Operand::Reg(r) => Ok(*r),
            _ => Err(self.wrong(i, "a register")),
        }
    }

    /// A register of real numbers. Its name is no word of the language elsewhere, so
    /// that a label can be `f1` (spec §10.5).
    fn freg(&self, i: usize) -> Result<FReg, String> {
        match &self.operands[i] {
            Operand::Value(Expr::Symbol(name)) => name.to_ascii_lowercase().parse().ok(),
            _ => None,
        }
        .ok_or_else(|| self.wrong(i, "a register of real numbers"))
    }

    fn value(&self, i: usize) -> Result<Expr, String> {
        match &self.operands[i] {
            Operand::Value(e) => Ok(e.clone()),
            _ => Err(self.wrong(i, "a value")),
        }
    }

    /// An absolute value known on this line.
    fn number(&self, i: usize) -> Result<i128, String> {
        match &self.operands[i] {
            Operand::Value(e) => (self.konst)(e),
            _ => Err(self.wrong(i, "a number")),
        }
    }

    fn memory(&self, i: usize) -> Result<(Val, Reg), String> {
        match &self.operands[i] {
            Operand::Memory(offset, base) => {
                Ok((Val::Expr(offset.clone().unwrap_or(Expr::Number(0))), *base))
            }
            _ => Err(self.wrong(i, "a memory operand imm(rs1)")),
        }
    }

    /// The address operand `(rs1)` of `LR.W` and `SC.W`, which take no
    /// offset; `0(rs1)` is accepted too (spec §10.5).
    fn address(&self, i: usize) -> Result<Reg, String> {
        match &self.operands[i] {
            Operand::Memory(None, base) => Ok(*base),
            Operand::Memory(Some(offset), base) => {
                if (self.konst)(offset)? == 0 {
                    Ok(*base)
                } else {
                    Err(format!("{} takes no offset: write ({base})", self.name))
                }
            }
            _ => Err(self.wrong(i, "an address (rs1)")),
        }
    }

    /// A CSR: its name in lower case, or its number (spec §10.5).
    fn csr(&self, i: usize) -> Result<Csr, String> {
        if let Operand::Value(Expr::Symbol(name)) = &self.operands[i] {
            if let Some(csr) = Csr::from_name(name) {
                return Ok(csr);
            }
        }
        let n = self.number(i)?;
        i64::try_from(n)
            .ok()
            .and_then(Csr::from_number)
            .ok_or_else(|| format!("{n} is not the number of a CSR"))
    }

    fn width(&self, i: usize, signed: bool) -> Result<Width, String> {
        let n = self.number(i)?;
        u8::try_from(n)
            .ok()
            .and_then(|n| {
                if signed {
                    Width::signed(n)
                } else {
                    Width::unsigned(n)
                }
            })
            .ok_or_else(|| format!("width {n} is not in 1 … 32"))
    }
}

fn find<T: Copy>(all: &[T], name: &str, mnemonic: impl Fn(T) -> &'static str) -> Option<T> {
    all.iter().copied().find(|&op| mnemonic(op) == name)
}

/// The pseudo-instructions of §5.11, §6.12, §7.8, §10.6 and §13.8.
const PSEUDO: [&str; 33] = [
    "NOP", "MV", "NEG", "SIGN", "SHL", "SHR", "BSHL", "BSHR", "BNOT", "ZEXT8", "SEXT8", "ZEXT16",
    "SEXT16", "ZEXT32", "SEXT32", "J", "CALL", "RET", "BEQ", "BNE", "BLT", "BLE", "BGT", "BGE",
    "LI", "LA", "CSRR", "CSRW", "CSRS", "CSRC", "FMV", "FNEG", "FCUT",
];

/// Whether `name` (upper case) is a mnemonic or a pseudo-instruction, which
/// a macro must not shadow (spec §10.8).
pub(crate) fn is_mnemonic(name: &str) -> bool {
    let base = name
        .strip_suffix(".N")
        .or_else(|| name.strip_suffix(".F"))
        .or_else(|| name.strip_suffix(".D"))
        .or_else(|| name.strip_suffix(".W"))
        .unwrap_or(name);
    tisa::Opcode::ALL
        .iter()
        .any(|op| op.mnemonic() == name || op.mnemonic() == base)
        || PSEUDO.contains(&name)
        || matches!(
            name,
            "WRAPU" | "WRAPS" | "BMULU" | "BMULS" | "BMULH" | "ECALL" | "EBREAK"
        )
}

/// The instructions of extension "F" (spec chapter 13): `None` if `name` is none.
fn expand_real(name: &str, o: &Ops<'_>) -> Result<Option<Proto>, String> {
    if let Some(base) = name.strip_suffix(".D") {
        expand_formatted(base, Format::F54, o)
    } else if let Some(base) = name.strip_suffix(".W") {
        expand_formatted(base, Format::F27, o)
    } else {
        expand_other_real(name, o)
    }
}

/// Those whose name ends with the format of the result.
fn expand_formatted(base: &str, format: Format, o: &Ops<'_>) -> Result<Option<Proto>, String> {
    let instruction = if let Some(op) = find(RealOp::ALL, base, |op| op.opcode().mnemonic()) {
        o.arity("fd, fs1, fs2")?;
        Instruction::Real {
            op,
            format,
            fd: o.freg(0)?,
            fs1: o.freg(1)?,
            fs2: o.freg(2)?,
        }
    } else {
        match base {
            "FMA" => {
                o.arity("fd, fs1, fs2, fs3")?;
                Instruction::Fma {
                    format,
                    fd: o.freg(0)?,
                    fs1: o.freg(1)?,
                    fs2: o.freg(2)?,
                    fs3: o.freg(3)?,
                }
            }
            "FSQRT" => {
                o.arity("fd, fs1")?;
                Instruction::Fsqrt {
                    format,
                    fd: o.freg(0)?,
                    fs1: o.freg(1)?,
                }
            }
            "WTOF" => {
                o.arity("fd, rs1")?;
                Instruction::Wtof {
                    format,
                    fd: o.freg(0)?,
                    rs1: o.reg(1)?,
                }
            }
            _ => return Ok(None),
        }
    };
    Ok(Some(Proto::Ready(instruction)))
}

/// Those with one form, loads and stores, and the pseudo-instructions of §13.8.
fn expand_other_real(name: &str, o: &Ops<'_>) -> Result<Option<Proto>, String> {
    let ready = |i| Ok(Some(Proto::Ready(i)));
    let size = if name.ends_with('D') {
        Format::F54
    } else {
        Format::F27
    };
    match name {
        "FCMP" => {
            o.arity("rd, fs1, fs2")?;
            ready(Instruction::Fcmp {
                rd: o.reg(0)?,
                fs1: o.freg(1)?,
                fs2: o.freg(2)?,
            })
        }
        "FTOW" | "FTOW.N" | "FTOW.F" => {
            o.arity("rd, fs1")?;
            ready(Instruction::Ftow {
                mode: match name {
                    "FTOW" => DivMode::Truncate,
                    "FTOW.N" => DivMode::Nearest,
                    _ => DivMode::Floor,
                },
                rd: o.reg(0)?,
                fs1: o.freg(1)?,
            })
        }
        "FLW" | "FLD" => {
            o.arity("fd, imm(rs1)")?;
            let (offset, rs1) = o.memory(1)?;
            Ok(Some(Proto::LoadReal {
                format: size,
                fd: o.freg(0)?,
                rs1,
                offset,
            }))
        }
        "FSW" | "FSD" => {
            o.arity("fs2, imm(rs1)")?;
            let (offset, rs1) = o.memory(1)?;
            Ok(Some(Proto::StoreReal {
                format: size,
                fs2: o.freg(0)?,
                rs1,
                offset,
            }))
        }
        "FMV" | "FNEG" | "FCUT" => {
            o.arity("fd, fs")?;
            let (fd, fs) = (o.freg(0)?, o.freg(1)?);
            let (op, format, fs1, fs2) = match name {
                "FMV" => (RealOp::Fadd, Format::F54, fs, FReg::ZERO),
                "FNEG" => (RealOp::Fsub, Format::F54, FReg::ZERO, fs),
                _ => (RealOp::Fadd, Format::F27, fs, FReg::ZERO),
            };
            ready(Instruction::Real {
                op,
                format,
                fd,
                fs1,
                fs2,
            })
        }
        _ => Ok(None),
    }
}

/// Expands one instruction or pseudo-instruction at offset `pc` of its
/// section (spec §10.5, §10.6). `konst` evaluates the absolute expressions
/// that must be known now.
#[expect(clippy::too_many_lines, reason = "a flat table of mnemonics")]
fn expand(stmt: &Statement, pc: i128, konst: Konst<'_>) -> Result<Vec<Proto>, String> {
    // Where the target of a branch pseudo-instruction goes in the B3 expansion.
    const L: Option<()> = Some(());
    const F: Option<()> = None;
    let name = stmt.name.as_str();
    let o = Ops {
        name,
        operands: &stmt.operands,
        konst,
    };
    let reg3 = |op: RegOp, rd, rs1, rs2| Proto::Ready(Instruction::Reg { op, rd, rs1, rs2 });
    let imm = |op: ImmOp, rd, rs1, v: i128| Proto::Imm {
        op,
        rd,
        rs1,
        value: Val::Expr(Expr::Number(v)),
    };
    let b3 = |o: &Ops<'_>, pattern: [Option<()>; 3]| -> Result<Vec<Proto>, String> {
        o.arity("rs1, rs2, target")?;
        let t = o.value(2)?;
        let pick = |p: Option<()>| {
            if p.is_some() {
                t.clone()
            } else {
                Expr::Number(1)
            }
        };
        Ok(vec![Proto::B3 {
            rs1: o.reg(0)?,
            rs2: o.reg(1)?,
            targets: pattern.map(pick),
        }])
    };
    let wrap = |o: &Ops<'_>, bits: u8, signed: bool| -> Result<Vec<Proto>, String> {
        o.arity("rd, rs")?;
        let width = if signed {
            Width::signed(bits)
        } else {
            Width::unsigned(bits)
        }
        .expect("8, 16 or 32");
        Ok(vec![Proto::Ready(Instruction::Wrap {
            width,
            rd: o.reg(0)?,
            rs1: o.reg(1)?,
        })])
    };

    if let Some(op) = find(RegOp::ALL, name, |op| op.opcode().mnemonic()) {
        o.arity("rd, rs1, rs2")?;
        return Ok(vec![reg3(op, o.reg(0)?, o.reg(1)?, o.reg(2)?)]);
    }
    if let Some(op) = find(ImmOp::ALL, name, |op| op.opcode().mnemonic()) {
        o.arity("rd, rs1, value")?;
        return Ok(vec![Proto::Imm {
            op,
            rd: o.reg(0)?,
            rs1: o.reg(1)?,
            value: Val::Expr(o.value(2)?),
        }]);
    }
    if let Some(op) = find(LoadOp::ALL, name, |op| op.opcode().mnemonic()) {
        o.arity("rd, imm(rs1)")?;
        let (offset, rs1) = o.memory(1)?;
        return Ok(vec![Proto::Load {
            op,
            rd: o.reg(0)?,
            rs1,
            offset,
        }]);
    }
    if let Some(op) = find(StoreOp::ALL, name, |op| op.opcode().mnemonic()) {
        o.arity("rs2, imm(rs1)")?;
        let (offset, rs1) = o.memory(1)?;
        return Ok(vec![Proto::Store {
            op,
            rs2: o.reg(0)?,
            rs1,
            offset,
        }]);
    }
    if let Some(op) = find(CsrOp::ALL, name, |op| op.opcode().mnemonic()) {
        o.arity("rd, csr, rs1")?;
        return Ok(vec![Proto::Ready(Instruction::Csr {
            op,
            rd: o.reg(0)?,
            csr: o.csr(1)?,
            rs1: o.reg(2)?,
        })]);
    }
    if let Some(op) = find(UpperOp::ALL, name, |op| op.opcode().mnemonic()) {
        o.arity("rd, value")?;
        return Ok(vec![Proto::Upper {
            op,
            rd: o.reg(0)?,
            value: Val::Expr(o.value(1)?),
        }]);
    }
    for op in DivOp::ALL {
        for mode in [DivMode::Truncate, DivMode::Nearest, DivMode::Floor] {
            if name.strip_suffix(mode.suffix()) == Some(op.opcode().mnemonic()) {
                o.arity("rd, rs1, rs2")?;
                let (rd, rs1, rs2) = (o.reg(0)?, o.reg(1)?, o.reg(2)?);
                return Ok(vec![Proto::Ready(Instruction::Div {
                    op: *op,
                    mode,
                    rd,
                    rs1,
                    rs2,
                })]);
            }
        }
    }

    if let Some(proto) = expand_real(name, &o)? {
        return Ok(vec![proto]);
    }

    Ok(match name {
        "WRAPU" | "WRAPS" => {
            o.arity("rd, rs1, n")?;
            let width = o.width(2, name == "WRAPS")?;
            vec![Proto::Ready(Instruction::Wrap {
                width,
                rd: o.reg(0)?,
                rs1: o.reg(1)?,
            })]
        }
        "BMULU" | "BMULS" | "BMULH" => {
            o.arity("rd, rs1, rs2, n")?;
            let width = o.width(3, name == "BMULS")?;
            let (rd, rs1, rs2) = (o.reg(0)?, o.reg(1)?, o.reg(2)?);
            vec![Proto::Ready(if name == "BMULH" {
                Instruction::Bmulh {
                    width,
                    rd,
                    rs1,
                    rs2,
                }
            } else {
                Instruction::Bmul {
                    width,
                    rd,
                    rs1,
                    rs2,
                }
            })]
        }
        "JAL" => {
            o.arity("rd, target")?;
            vec![Proto::Jal {
                rd: o.reg(0)?,
                target: o.value(1)?,
            }]
        }
        "JALR" => {
            o.arity("rd, rs1, value")?;
            vec![Proto::Jalr {
                rd: o.reg(0)?,
                rs1: o.reg(1)?,
                value: Val::Expr(o.value(2)?),
            }]
        }
        "B3" => {
            o.arity("rs1, rs2, offN, offZ, offP")?;
            vec![Proto::B3 {
                rs1: o.reg(0)?,
                rs2: o.reg(1)?,
                targets: [o.value(2)?, o.value(3)?, o.value(4)?],
            }]
        }
        "LR.W" => {
            o.arity("rd, (rs1)")?;
            vec![Proto::Ready(Instruction::LrW {
                rd: o.reg(0)?,
                rs1: o.address(1)?,
            })]
        }
        "SC.W" => {
            o.arity("rd, rs2, (rs1)")?;
            vec![Proto::Ready(Instruction::ScW {
                rd: o.reg(0)?,
                rs2: o.reg(1)?,
                rs1: o.address(2)?,
            })]
        }
        "SFENCE.VMA" => {
            o.arity("rs1")?;
            vec![Proto::Ready(Instruction::SfenceVma { rs1: o.reg(0)? })]
        }
        "ECALL" | "EBREAK" | "SRET" | "MRET" | "WFI" => {
            o.arity("")?;
            vec![Proto::Ready(match name {
                "ECALL" => Instruction::Ecall,
                "EBREAK" => Instruction::Ebreak,
                "SRET" => Instruction::Sret,
                "MRET" => Instruction::Mret,
                _ => Instruction::Wfi,
            })]
        }
        // Pseudo-instructions of §7.8.
        "CSRR" => {
            o.arity("rd, csr")?;
            vec![Proto::Ready(Instruction::Csr {
                op: CsrOp::Csrrs,
                rd: o.reg(0)?,
                csr: o.csr(1)?,
                rs1: Reg::ZERO,
            })]
        }
        "CSRW" | "CSRS" | "CSRC" => {
            o.arity("csr, rs")?;
            let op = match name {
                "CSRW" => CsrOp::Csrrw,
                "CSRS" => CsrOp::Csrrs,
                _ => CsrOp::Csrrc,
            };
            vec![Proto::Ready(Instruction::Csr {
                op,
                rd: Reg::ZERO,
                csr: o.csr(0)?,
                rs1: o.reg(1)?,
            })]
        }
        // Pseudo-instructions of §5.11, §6.12 and §10.6.
        "NOP" => {
            o.arity("")?;
            vec![imm(ImmOp::Addi, Reg::ZERO, Reg::ZERO, 0)]
        }
        "MV" => {
            o.arity("rd, rs")?;
            vec![imm(ImmOp::Addi, o.reg(0)?, o.reg(1)?, 0)]
        }
        "NEG" => {
            o.arity("rd, rs")?;
            vec![reg3(RegOp::Sub, o.reg(0)?, Reg::ZERO, o.reg(1)?)]
        }
        "SIGN" => {
            o.arity("rd, rs")?;
            vec![reg3(RegOp::Cmp, o.reg(0)?, o.reg(1)?, Reg::ZERO)]
        }
        "SHL" | "SHR" | "BSHL" | "BSHR" => {
            o.arity("rd, rs, n")?;
            let n = o.number(2)?;
            let op = if name.starts_with('B') {
                ImmOp::Bshi
            } else {
                ImmOp::Shi
            };
            vec![imm(
                op,
                o.reg(0)?,
                o.reg(1)?,
                if name.ends_with('L') { n } else { -n },
            )]
        }
        "BNOT" => {
            o.arity("rd, rs")?;
            vec![imm(ImmOp::Bxori, o.reg(0)?, o.reg(1)?, -1)]
        }
        "ZEXT8" => wrap(&o, 8, false)?,
        "SEXT8" => wrap(&o, 8, true)?,
        "ZEXT16" => wrap(&o, 16, false)?,
        "SEXT16" => wrap(&o, 16, true)?,
        "ZEXT32" => wrap(&o, 32, false)?,
        "SEXT32" => wrap(&o, 32, true)?,
        "J" | "CALL" => {
            o.arity("target")?;
            let rd = if name == "J" { Reg::ZERO } else { Reg::RA };
            vec![Proto::Jal {
                rd,
                target: o.value(0)?,
            }]
        }
        "RET" => {
            o.arity("")?;
            vec![Proto::Ready(Instruction::Jalr {
                rd: Reg::ZERO,
                rs1: Reg::RA,
                imm: Imm15::new(0).expect("0"),
            })]
        }
        "BEQ" => b3(&o, [F, L, F])?,
        "BNE" => b3(&o, [L, F, L])?,
        "BLT" => b3(&o, [L, F, F])?,
        "BLE" => b3(&o, [L, L, F])?,
        "BGT" => b3(&o, [F, F, L])?,
        "BGE" => b3(&o, [F, L, L])?,
        "LI" => {
            o.arity("rd, number")?;
            let (rd, v) = (o.reg(0)?, o.number(1)?);
            if v.abs() <= i128::from(Imm15::MAX) {
                vec![imm(ImmOp::Addi, rd, Reg::ZERO, v)]
            } else {
                let (h, l) = halves(v).map_err(|_| format!("LI: {v} does not fit a word"))?;
                vec![
                    Proto::Upper {
                        op: UpperOp::Lui,
                        rd,
                        value: Val::Expr(Expr::Number(h)),
                    },
                    imm(ImmOp::Addi, rd, rd, l),
                ]
            }
        }
        "LA" => {
            o.arity("rd, value")?;
            let (rd, x) = (o.reg(0)?, o.value(1)?);
            if let Ok(v) = konst(&x) {
                // An absolute value does not depend on pc (spec §10.6).
                let (h, l) = halves(v).map_err(|_| format!("LA: {v} does not fit a word"))?;
                return Ok(vec![
                    Proto::Upper {
                        op: UpperOp::Lui,
                        rd,
                        value: Val::Expr(Expr::Number(h)),
                    },
                    imm(ImmOp::Addi, rd, rd, l),
                ]);
            }
            vec![
                Proto::Upper {
                    op: UpperOp::Auipc,
                    rd,
                    value: Val::PcRel {
                        high: true,
                        x: x.clone(),
                        anchor: pc,
                    },
                },
                Proto::Imm {
                    op: ImmOp::Addi,
                    rd,
                    rs1: rd,
                    value: Val::PcRel {
                        high: false,
                        x,
                        anchor: pc,
                    },
                },
            ]
        }
        _ => return Err(format!("unknown instruction {name}")),
    })
}

/// One section being assembled.
#[derive(Debug)]
struct SectionState {
    lc: i128,
    align: u32,
    pending: Vec<Pending>,
    used: bool,
}

impl SectionState {
    const fn new() -> Self {
        Self {
            lc: 0,
            align: 1,
            pending: Vec::new(),
            used: false,
        }
    }
}

const fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

const fn lcm(a: u32, b: u32) -> u32 {
    a / gcd(a, b) * b
}

/// The program being assembled: pass 1's state.
struct Pass1 {
    current: SectionName,
    sections: HashMap<SectionName, SectionState>,
    /// The sections, in the order they first appear.
    order: Vec<SectionName>,
    /// Shared with the statement at hand, which reads it: a copy for each statement
    /// would make a long file slow.
    symbols: Rc<HashMap<String, Sym>>,
    globals: Vec<(String, usize)>,
    entry: Option<(Expr, usize)>,
    /// The files that `.loc` named, and the line that holds now.
    files: Vec<String>,
    place: Option<(usize, u32)>,
}

impl Pass1 {
    fn section(&mut self) -> &mut SectionState {
        self.sections
            .get_mut(&self.current)
            .expect("every section exists")
    }

    /// Continues in section `name`, which starts empty the first time.
    fn switch(&mut self, name: SectionName) {
        if !self.sections.contains_key(&name) {
            self.sections.insert(name.clone(), SectionState::new());
            self.order.push(name.clone());
        }
        self.current = name;
    }

    fn emit(&mut self, at: usize, content: Content, size: usize) {
        let place = self.place;
        let s = self.section();
        s.used = true;
        s.pending.push(Pending {
            offset: s.lc,
            at,
            content,
            place,
        });
        s.lc += size as i128;
    }

    /// Advances the location counter by `n` zero trytes.
    fn zeros(&mut self, at: usize, n: usize) {
        if n == 0 {
            return;
        }
        if self.current.kind == SectionKind::Bss {
            let s = self.section();
            s.used = true;
            s.lc += n as i128;
        } else {
            self.emit(at, Content::Trytes(vec![Tryte::ZERO; n]), n);
        }
    }

    /// The number of a source file.
    fn file(&mut self, name: &str) -> usize {
        let known = self.files.iter().rposition(|f| f == name);
        known.unwrap_or_else(|| {
            self.files.push(name.to_owned());
            self.files.len() - 1
        })
    }

    fn define(&mut self, name: &str, sym: Sym) -> Result<(), String> {
        if Rc::make_mut(&mut self.symbols)
            .insert(name.to_owned(), sym)
            .is_some()
        {
            return Err(format!("{name:?} is defined twice"));
        }
        Ok(())
    }

    fn no_bss(&self, what: &str) -> Result<(), String> {
        if self.current.kind == SectionKind::Bss {
            Err(format!(
                "{what} in {}, which holds only space",
                self.current
            ))
        } else {
            Ok(())
        }
    }

    #[expect(clippy::too_many_lines, reason = "a flat table of directives")]
    fn statement(&mut self, at: usize, stmt: &Statement) -> Result<(), String> {
        let name = stmt.name.as_str();
        let symbols = Rc::clone(&self.symbols);
        let k = move |e: &Expr| konst(e, &symbols);
        let o = Ops {
            name,
            operands: &stmt.operands,
            konst: &k,
        };
        if !name.starts_with('.') {
            self.no_bss("an instruction")?;
            let lc = self.section().lc;
            if lc.rem_euclid(3) != 0 {
                return Err(format!(
                    "instruction at offset {lc} of {} is not at a multiple of 3; use .align",
                    self.current
                ));
            }
            let s = self.section();
            s.align = lcm(s.align, 3);
            for proto in expand(stmt, lc, &k)? {
                self.emit(at, Content::Instruction(proto), Word::TRYTES);
            }
            return Ok(());
        }
        let values = |o: &Ops<'_>| -> Result<Vec<Expr>, String> {
            if o.operands.is_empty() {
                return Err(format!("{name} needs at least one value"));
            }
            (0..o.operands.len()).map(|i| o.value(i)).collect()
        };
        let symbol = |o: &Ops<'_>, i: usize| match o.value(i)? {
            Expr::Symbol(s) if crate::syntax::is_label(&s) => Ok(s),
            _ => Err(o.wrong(i, "a name")),
        };
        if let Some(kind) = SectionKind::parse(&name.to_ascii_lowercase()) {
            o.arity("")?;
            self.switch(kind.into());
            return Ok(());
        }
        match name {
            ".SECTION" => {
                o.arity("v")?;
                let section = match o.value(0)? {
                    Expr::Symbol(s) => {
                        SectionName::parse(&s).ok_or_else(|| format!("unknown section {s:?}"))?
                    }
                    _ => return Err(o.wrong(0, "a section name")),
                };
                self.switch(section);
            }
            ".GLOBAL" | ".GLOBL" => {
                if o.operands.is_empty() {
                    return Err(format!("{name} needs at least one name"));
                }
                for i in 0..o.operands.len() {
                    self.globals.push((symbol(&o, i)?, at));
                }
            }
            ".EQU" => {
                o.arity("name, value")?;
                let (sym, v) = (symbol(&o, 0)?, o.number(1)?);
                self.define(&sym, Sym::Const(v))?;
            }
            ".ORG" => {
                o.arity("offset")?;
                let n = o.number(0)?;
                let lc = self.section().lc;
                if n < lc {
                    return Err(format!(".org {n} is below the location counter, {lc}"));
                }
                self.zeros(
                    at,
                    usize::try_from(n - lc).map_err(|_| "too far".to_owned())?,
                );
            }
            ".ALIGN" => {
                let n = if o.operands.is_empty() {
                    3
                } else {
                    o.arity("n")?;
                    o.number(0)?
                };
                let n = u32::try_from(n)
                    .ok()
                    .filter(|&n| n > 0 && MAX_ALIGN % n == 0)
                    .ok_or_else(|| format!(".align {n}: the alignment must divide 24"))?;
                let s = self.section();
                s.align = lcm(s.align, n);
                let pad = (i128::from(n) - s.lc.rem_euclid(n.into())) % i128::from(n);
                self.zeros(at, pad as usize);
            }
            ".SPACE" => {
                o.arity("count")?;
                let n = usize::try_from(o.number(0)?)
                    .map_err(|_| "the count must be a non-negative number".to_owned())?;
                if i128::try_from(n).is_ok_and(|n| self.section().lc + n > i128::from(Word::MAX)) {
                    return Err("the space runs past the end of the address space".to_owned());
                }
                self.zeros(at, n);
            }
            ".TRYTE" | ".WORD" | ".OCTET" | ".O16" | ".O32" | ".O64" => {
                self.no_bss("data")?;
                let unit = match name {
                    ".TRYTE" => Unit::Tryte,
                    ".WORD" => Unit::Word,
                    ".OCTET" => Unit::Octets(1),
                    ".O16" => Unit::Octets(2),
                    ".O32" => Unit::Octets(4),
                    _ => Unit::Octets(8),
                };
                let values = values(&o)?;
                let n = values.len() * unit.size();
                self.emit(at, Content::Values(unit, values), n);
            }
            ".TFLOAT" | ".TDOUBLE" => {
                self.no_bss("data")?;
                let format = if name == ".TFLOAT" {
                    Format::F27
                } else {
                    Format::F54
                };
                let mut trytes = Vec::new();
                for e in values(&o)? {
                    let v = real_value(&e, format)?;
                    if format == Format::F27 {
                        trytes.extend(v.to_f27().to_trytes());
                    } else {
                        let (high, low) = v.to_words();
                        trytes.extend(low.to_trytes().into_iter().chain(high.to_trytes()));
                    }
                }
                let n = trytes.len();
                self.emit(at, Content::Trytes(trytes), n);
            }
            ".ASCII" | ".ASCIZ" => {
                self.no_bss("data")?;
                if o.operands.is_empty() {
                    return Err(format!("{name} needs at least one string"));
                }
                let mut trytes = Vec::new();
                for (i, operand) in stmt.operands.iter().enumerate() {
                    let Operand::Str(octets) = operand else {
                        return Err(o.wrong(i, "a string"));
                    };
                    trytes.extend(
                        octets
                            .iter()
                            .map(|&b| Tryte::new(b.into()).expect("an octet fits a tryte")),
                    );
                    if name == ".ASCIZ" {
                        trytes.push(Tryte::ZERO);
                    }
                }
                let n = trytes.len();
                self.emit(at, Content::Trytes(trytes), n);
            }
            ".LOC" => {
                if o.operands.len() != 1 {
                    o.arity("line, file")?;
                }
                let line = u32::try_from(o.number(0)?)
                    .map_err(|_| "the line must be a non-negative number".to_owned())?;
                let file = match (stmt.operands.get(1), self.place) {
                    (Some(Operand::Str(name)), _) => {
                        let name = String::from_utf8(name.clone())
                            .map_err(|_| "the name of the file is not UTF-8".to_owned())?;
                        self.file(&name)
                    }
                    (Some(_), _) => return Err(o.wrong(1, "a string")),
                    (None, Some((file, _))) => file,
                    (None, None) => return Err("the first .loc needs a file".to_owned()),
                };
                self.place = Some((file, line));
            }
            ".ENTRY" => {
                o.arity("address")?;
                if self.entry.is_some() {
                    return Err("a second .entry".to_owned());
                }
                self.entry = Some((o.value(0)?, at));
            }
            _ => return Err(format!("unknown directive {}", name.to_ascii_lowercase())),
        }
        Ok(())
    }
}

/// Pass 2: evaluates expressions in the context of one section.
struct Pass2<'a> {
    symbols: &'a HashMap<String, Sym>,
    section: SectionName,
    /// Whether the output is an image, so that undefined labels are errors.
    image: bool,
}

impl Pass2<'_> {
    fn eval(&self, expr: &Expr) -> Result<Value, String> {
        Ok(match expr {
            Expr::Number(n) => Value::Abs(*n),
            Expr::Real(text) => return Err(not_an_integer(text)),
            Expr::Symbol(name) => match self.symbols.get(name) {
                Some(Sym::Label(s, offset)) => Value::Rel(Target::Section(s.clone()), *offset),
                Some(Sym::Const(v)) => Value::Abs(*v),
                None if self.image => return Err(format!("undefined label {name:?}")),
                None => Value::Rel(Target::Symbol(name.clone()), 0),
            },
            Expr::Neg(x) => match self.eval(x)? {
                Value::Abs(v) => Value::Abs(-v),
                Value::Rel(..) => return Err("a label cannot be negated".to_owned()),
            },
            Expr::Binary(op, a, b) => match (*op, self.eval(a)?, self.eval(b)?) {
                (op, Value::Abs(a), Value::Abs(b)) => Value::Abs(arith(op, a, b)?),
                ('+', Value::Rel(t, a), Value::Abs(b)) | ('+', Value::Abs(b), Value::Rel(t, a)) => {
                    Value::Rel(t, a + b)
                }
                ('-', Value::Rel(t, a), Value::Abs(b)) => Value::Rel(t, a - b),
                ('-', Value::Rel(t1, a), Value::Rel(t2, b)) if t1 == t2 => Value::Abs(a - b),
                ('-', Value::Rel(..), Value::Rel(..)) => {
                    return Err("the difference of labels in different sections".to_owned());
                }
                (op, ..) => return Err(format!("a label cannot be an operand of {op}")),
            },
            Expr::Hi(inner) | Expr::Lo(inner) => match self.eval(inner)? {
                Value::Abs(value) => {
                    let (high, low) = halves(value)?;
                    Value::Abs(if matches!(expr, Expr::Hi(_)) {
                        high
                    } else {
                        low
                    })
                }
                Value::Rel(..) => {
                    return Err("%hi or %lo of a label can only be a whole immediate".to_owned());
                }
            },
        })
    }

    /// How an immediate field of `trits` trits (15 or 18) is filled.
    fn immediate(&self, e: &Expr, trits: u32) -> Result<Fill, String> {
        let (plain, hi, lo) = if trits == 15 {
            (RelocKind::I15, None, Some(RelocKind::Lo))
        } else {
            (RelocKind::U18, Some(RelocKind::Hi), None)
        };
        let (inner, kind) = match e {
            Expr::Hi(x) => (x.as_ref(), hi),
            Expr::Lo(x) => (x.as_ref(), lo),
            _ => {
                return Ok(match self.eval(e)? {
                    Value::Abs(v) => Fill::Num(v),
                    Value::Rel(t, a) => Fill::Reloc(plain, t, a),
                });
            }
        };
        match (self.eval(inner)?, kind) {
            (Value::Abs(v), _) => {
                let (h, l) = halves(v)?;
                Ok(Fill::Num(if matches!(e, Expr::Hi(_)) { h } else { l }))
            }
            (Value::Rel(t, a), Some(kind)) => Ok(Fill::Reloc(kind, t, a)),
            (Value::Rel(..), None) => Err(format!(
                "{} of a label does not fit a {trits}-trit immediate",
                if matches!(e, Expr::Hi(_)) {
                    "%hi"
                } else {
                    "%lo"
                }
            )),
        }
    }

    /// The offset in instructions from `pc` to a target (spec §10.4).
    fn target(&self, e: &Expr, pc: i128, kind: RelocKind) -> Result<Fill, String> {
        match self.eval(e)? {
            Value::Abs(n) => Ok(Fill::Num(n)),
            Value::Rel(Target::Section(s), offset) if s == self.section => {
                if offset.rem_euclid(3) != 0 {
                    return Err(format!("the target {e:?} is not a multiple of 3")
                        .replace("Symbol(\"", "")
                        .replace("\")", ""));
                }
                Ok(Fill::Num((offset - pc) / 3))
            }
            Value::Rel(t, a) => Ok(Fill::Reloc(kind, t, a)),
        }
    }

    /// Half of `LA` (spec §10.6).
    fn pcrel(&self, x: &Expr, anchor: i128, high: bool) -> Result<Fill, String> {
        match self.eval(x)? {
            Value::Rel(Target::Section(s), offset) if s == self.section => {
                let (h, l) = halves(wrap(offset - anchor, Word::TRITS))?;
                Ok(Fill::Num(if high { h } else { l }))
            }
            Value::Rel(t, a) if high => Ok(Fill::Reloc(RelocKind::PcRel, t, a)),
            // The relocation on the AUIPC fills both instructions.
            Value::Rel(..) => Ok(Fill::Num(0)),
            Value::Abs(_) => Err(
                "LA of an absolute value must use constants defined on earlier lines".to_owned(),
            ),
        }
    }

    fn val(&self, v: &Val, trits: u32) -> Result<Fill, String> {
        match v {
            Val::Expr(e) => self.immediate(e, trits),
            Val::PcRel { high, x, anchor } => self.pcrel(x, *anchor, *high),
        }
    }
}

/// A relocation found by pass 2, before it is tied to its section.
type Found = (RelocKind, Target, i128, usize);

/// Encodes an instruction at offset `pc`, with zero in the fields that are
/// left to relocations. Each relocation is returned with the offset of its
/// field from the instruction (always 0).
fn resolve(proto: &Proto, pc: i128, p2: &Pass2<'_>) -> Result<(Instruction, Vec<Found>), String> {
    let mut relocs = Vec::new();
    let mut take = |fill: Fill| match fill {
        Fill::Num(v) => v,
        Fill::Reloc(kind, t, a) => {
            relocs.push((kind, t, a, 0));
            0
        }
    };
    let instruction = match proto {
        Proto::Ready(i) => *i,
        Proto::Imm { op, rd, rs1, value } => Instruction::Imm {
            op: *op,
            rd: *rd,
            rs1: *rs1,
            imm: fit::<15>(take(p2.val(value, 15)?), "immediate")?,
        },
        Proto::Load {
            op,
            rd,
            rs1,
            offset,
        } => Instruction::Load {
            op: *op,
            rd: *rd,
            rs1: *rs1,
            imm: fit::<15>(take(p2.val(offset, 15)?), "offset")?,
        },
        Proto::Store {
            op,
            rs2,
            rs1,
            offset,
        } => Instruction::Store {
            op: *op,
            rs2: *rs2,
            rs1: *rs1,
            imm: fit::<15>(take(p2.val(offset, 15)?), "offset")?,
        },
        Proto::LoadReal {
            format,
            fd,
            rs1,
            offset,
        } => Instruction::LoadReal {
            format: *format,
            fd: *fd,
            rs1: *rs1,
            imm: fit::<15>(take(p2.val(offset, 15)?), "offset")?,
        },
        Proto::StoreReal {
            format,
            fs2,
            rs1,
            offset,
        } => Instruction::StoreReal {
            format: *format,
            fs2: *fs2,
            rs1: *rs1,
            imm: fit::<15>(take(p2.val(offset, 15)?), "offset")?,
        },
        Proto::Jalr { rd, rs1, value } => Instruction::Jalr {
            rd: *rd,
            rs1: *rs1,
            imm: fit::<15>(take(p2.val(value, 15)?), "offset")?,
        },
        Proto::Upper { op, rd, value } => Instruction::Upper {
            op: *op,
            rd: *rd,
            imm: fit::<18>(take(p2.val(value, 18)?), "upper immediate")?,
        },
        Proto::Jal { rd, target } => Instruction::Jal {
            rd: *rd,
            imm: fit::<18>(take(p2.target(target, pc, RelocKind::Jal)?), "JAL offset")?,
        },
        Proto::B3 { rs1, rs2, targets } => {
            let kinds = [RelocKind::B3N, RelocKind::B3Z, RelocKind::B3P];
            let mut offs = [Offset::new(0).expect("0"); 3];
            for i in 0..3 {
                offs[i] = fit::<5>(take(p2.target(&targets[i], pc, kinds[i])?), "B3 offset")?;
            }
            Instruction::B3 {
                rs1: *rs1,
                rs2: *rs2,
                off_n: offs[0],
                off_z: offs[1],
                off_p: offs[2],
            }
        }
    };
    Ok((instruction, relocs))
}

/// Encodes data values (spec §10.7), with zeros where relocations go.
fn data(unit: Unit, values: &[Expr], p2: &Pass2<'_>) -> Result<(Vec<Tryte>, Vec<Found>), String> {
    let mut out = Vec::new();
    let mut relocs = Vec::new();
    for e in values {
        let v = match (p2.eval(e)?, unit) {
            (Value::Abs(v), _) => v,
            (Value::Rel(t, a), Unit::Word | Unit::Octets(4 | 8)) => {
                let kind = match unit {
                    Unit::Word => RelocKind::Word,
                    Unit::Octets(4) => RelocKind::O32,
                    _ => RelocKind::O64,
                };
                relocs.push((kind, t, a, out.len()));
                0
            }
            (Value::Rel(..), _) => {
                return Err("only .word, .o32 and .o64 accept a label".to_owned());
            }
        };
        match unit {
            Unit::Tryte => {
                out.push(Tryte::new(v).ok_or_else(|| format!("{v} does not fit a tryte (±9841)"))?);
            }
            Unit::Word => out.extend(
                Word::new(v)
                    .ok_or_else(|| format!("{v} does not fit a word"))?
                    .to_trytes(),
            ),
            Unit::Octets(n) => {
                let bits = 8 * u32::from(n);
                if v < -(1 << (bits - 1)) || v >= 1 << bits {
                    return Err(format!("{v} does not fit {bits} bits"));
                }
                let mut u = v.rem_euclid(1 << bits);
                for _ in 0..n {
                    out.push(Tryte::new(u % 256).expect("an octet fits a tryte"));
                    u /= 256;
                }
            }
        }
    }
    Ok((out, relocs))
}

/// One emitted statement, for the listing of an image.
#[derive(Clone, Debug)]
struct Listed {
    section: SectionName,
    offset: i128,
    len: usize,
    line: usize,
    instruction: bool,
}

/// An object and what is needed to list it once linked.
struct Translation {
    object: Object,
    listed: Vec<Listed>,
}

/// Reads files from the file system.
fn read_file(path: &Path) -> std::io::Result<String> {
    std::fs::read_to_string(path)
}

/// The diagnostic for source line `i`.
fn at(lines: &[SourceLine], i: usize, message: String) -> Diagnostic {
    Diagnostic {
        file: lines[i].file.clone(),
        line: Some(lines[i].line),
        message,
    }
}

/// Pass 1: defines labels and constants and sizes every statement.
fn pass1(lines: &[SourceLine], errors: &mut Vec<Diagnostic>) -> Pass1 {
    let mut p1 = Pass1 {
        current: SectionName::TEXT,
        sections: HashMap::new(),
        order: Vec::new(),
        symbols: Rc::new(HashMap::new()),
        globals: Vec::new(),
        entry: None,
        files: Vec::new(),
        place: None,
    };
    for kind in SectionKind::ALL {
        p1.switch(kind.into());
    }
    p1.switch(SectionName::TEXT);
    for (i, line) in lines.iter().enumerate() {
        let parsed = match parse_line(&line.text) {
            Ok(parsed) => parsed,
            Err(message) => {
                errors.push(at(lines, i, message));
                continue;
            }
        };
        for label in parsed.labels {
            let section = p1.current.clone();
            let s = p1.section();
            s.used = true;
            let sym = Sym::Label(section, s.lc);
            if let Err(message) = p1.define(&label, sym) {
                errors.push(at(lines, i, format!("label {message}")));
            }
        }
        if let Some(stmt) = parsed.statement {
            if let Err(message) = p1.statement(i, &stmt) {
                errors.push(at(lines, i, message));
            }
        }
    }

    p1
}

/// Pass 2: encodes every section, with relocations for what only the
/// linker can compute.
fn pass2(
    p1: &Pass1,
    lines: &[SourceLine],
    image: bool,
    debug: Option<&str>,
    errors: &mut Vec<Diagnostic>,
) -> (Object, Vec<Listed>) {
    let mut object = Object {
        files: p1.files.clone(),
        ..Object::default()
    };
    if let (Some(name), true) = (debug, object.files.is_empty()) {
        object.files.push(name.to_owned());
    }
    // The line of a statement in the files that were read, if that is asked for.
    let mut own_line = |i: usize| {
        let name = lines[i].file.as_deref().unwrap_or(debug?);
        let known = object.files.iter().rposition(|f| f == name);
        let file = known.unwrap_or_else(|| {
            object.files.push(name.to_owned());
            object.files.len() - 1
        });
        Some((file, u32::try_from(lines[i].line).unwrap_or(0)))
    };
    let mut listed = Vec::new();
    // Each kind's sections together, in the order they first appear.
    let names = SectionKind::ALL
        .into_iter()
        .flat_map(|kind| p1.order.iter().filter(move |n| n.kind == kind));
    for name in names {
        let state = &p1.sections[name];
        let p2 = Pass2 {
            symbols: &p1.symbols,
            section: name.clone(),
            image,
        };
        let mut contents = Vec::new();
        let mut told = None;
        for p in &state.pending {
            if let Content::Instruction(_) = p.content {
                let place = p.place.or_else(|| own_line(p.at));
                if let Some((file, line)) = place.filter(|_| place != told) {
                    object.lines.push(object::SourceLine {
                        section: name.clone(),
                        offset: p.offset as usize,
                        file,
                        line,
                    });
                }
                told = place;
            }
            let encoded = match &p.content {
                Content::Instruction(proto) => resolve(proto, p.offset, &p2)
                    .map(|(i, r)| (i.encode().to_trytes().to_vec(), r, true)),
                Content::Values(unit, values) => {
                    data(*unit, values, &p2).map(|(t, r)| (t, r, false))
                }
                Content::Trytes(trytes) => Ok((trytes.clone(), Vec::new(), false)),
            };
            match encoded {
                Ok((trytes, relocs, instruction)) => {
                    for (kind, target, addend, offset) in relocs {
                        object.relocs.push(Reloc {
                            section: name.clone(),
                            offset: (p.offset as usize) + offset,
                            kind,
                            target,
                            addend,
                        });
                    }
                    listed.push(Listed {
                        section: name.clone(),
                        offset: p.offset,
                        len: trytes.len(),
                        line: lines[p.at].line,
                        instruction,
                    });
                    contents.extend(trytes);
                }
                Err(message) => {
                    errors.push(at(lines, p.at, message));
                    contents.extend(std::iter::repeat_n(Tryte::ZERO, p.content_size()));
                }
            }
        }
        if state.used {
            object.sections.push(Section {
                name: name.clone(),
                size: state.lc as usize,
                align: state.align,
                data: contents,
            });
        }
    }

    (object, listed)
}

/// Adds the symbols, the entry point and the external symbols to `object`.
fn symbols(
    p1: &Pass1,
    lines: &[SourceLine],
    image: bool,
    object: &mut Object,
    errors: &mut Vec<Diagnostic>,
) {
    let globals: HashSet<&str> = p1.globals.iter().map(|(n, _)| n.as_str()).collect();
    for (name, i) in &p1.globals {
        if !p1.symbols.contains_key(name) {
            errors.push(at(
                lines,
                *i,
                format!(".global {name}: nothing of that name is defined here"),
            ));
        }
    }
    let mut names: Vec<&String> = p1.symbols.keys().collect();
    names.sort();
    for name in names {
        let global = globals.contains(name.as_str());
        let value = match &p1.symbols[name] {
            Sym::Label(s, offset) => SymbolValue::Section(s.clone(), *offset as usize),
            Sym::Const(v) if global => SymbolValue::Abs(*v),
            Sym::Const(_) => continue,
        };
        object.symbols.push(Symbol {
            name: name.clone(),
            binding: if global {
                Binding::Global
            } else {
                Binding::Local
            },
            value,
        });
    }
    let p2 = Pass2 {
        symbols: &p1.symbols,
        section: SectionName::TEXT,
        image,
    };
    object.entry = match &p1.entry {
        Some((e, i)) => match p2.eval(e) {
            Ok(Value::Abs(v)) if v.rem_euclid(3) != 0 => {
                errors.push(at(
                    lines,
                    *i,
                    format!("the entry point {} is not a multiple of 3", Hept(v)),
                ));
                None
            }
            Ok(Value::Abs(v)) => Some(Entry::Abs(v)),
            Ok(Value::Rel(Target::Section(s), off))
                if off.rem_euclid(3) != 0 && (image || p1.sections[&s].align % 3 == 0) =>
            {
                errors.push(at(
                    lines,
                    *i,
                    format!("the entry point, offset {off} of {s}, is not a multiple of 3"),
                ));
                None
            }
            Ok(Value::Rel(t, a)) => Some(Entry::Target(t, a)),
            Err(message) => {
                errors.push(at(lines, *i, message));
                None
            }
        },
        None => match p1.symbols.get("_start") {
            Some(Sym::Label(s, off)) => Some(Entry::Target(Target::Section(s.clone()), *off)),
            _ => None,
        },
    };
    let defined: BTreeSet<&String> = p1.symbols.keys().collect();
    let mut externs = BTreeSet::new();
    let entry_target = match &object.entry {
        Some(Entry::Target(t, _)) => Some(t),
        _ => None,
    };
    for t in object.relocs.iter().map(|r| &r.target).chain(entry_target) {
        if let Target::Symbol(name) = t {
            if !defined.contains(name) {
                externs.insert(name.clone());
            }
        }
    }
    object.externs = externs.into_iter().collect();
}

/// Assembles a source file into an object (spec §10.9).
///
/// `dir` is where relative `.include` paths start; `image` makes undefined
/// labels errors, as they are when the object will be linked alone.
fn translate(
    source: &str,
    dir: &Path,
    read: Reader<'_>,
    image: bool,
    debug: Option<&str>,
) -> Result<Translation, Vec<Diagnostic>> {
    let lines = source::expand(source, dir, read)?;
    let mut errors = Vec::new();
    let p1 = pass1(&lines, &mut errors);
    let (mut object, listed) = pass2(&p1, &lines, image, debug, &mut errors);
    symbols(&p1, &lines, image, &mut object, &mut errors);
    if image && object.entry.is_none() && errors.is_empty() {
        errors.push(Diagnostic {
            file: None,
            line: None,
            message: "no entry point: add .entry or a _start label".to_owned(),
        });
    }
    errors.sort_by_key(|d| (d.file.is_some(), d.line));
    if errors.is_empty() {
        Ok(Translation { object, listed })
    } else {
        Err(errors)
    }
}

impl Pending {
    /// How many trytes the statement occupies.
    fn content_size(&self) -> usize {
        match &self.content {
            Content::Instruction(_) => Word::TRYTES,
            Content::Values(unit, values) => unit.size() * values.len(),
            Content::Trytes(t) => t.len(),
        }
    }
}

/// Assembles a source file into a TRIUNE object (spec §10.9, chapter 12).
///
/// `dir` is the directory that relative `.include` paths start from.
///
/// # Errors
///
/// Returns every error found, in line order.
pub fn assemble_object(source: &str, dir: &Path) -> Result<Object, Vec<Diagnostic>> {
    translate(source, dir, &read_file, false, None).map(|t| t.object)
}

/// As [`assemble_object`], with the source line of every instruction: `name`
/// is the file of `source`. What a `.loc` says goes before it.
///
/// # Errors
///
/// Returns every error found, in line order.
pub fn assemble_object_debug(
    source: &str,
    name: &str,
    dir: &Path,
) -> Result<Object, Vec<Diagnostic>> {
    translate(source, dir, &read_file, false, Some(name)).map(|t| t.object)
}

/// Assembles a source file into a program image: its object linked alone
/// (spec §10.9). `.include` paths are relative to the current directory.
///
/// # Errors
///
/// Returns every error found, in line order.
pub fn assemble(source: &str) -> Result<Assembly, Vec<Diagnostic>> {
    assemble_in(source, Path::new(""), &read_file)
}

/// As [`assemble`], with relative `.include` paths starting at `dir` and
/// files read by `read`.
///
/// # Errors
///
/// Returns every error found, in line order.
pub fn assemble_in(
    source: &str,
    dir: &Path,
    read: Reader<'_>,
) -> Result<Assembly, Vec<Diagnostic>> {
    assemble_at(source, dir, read, ORIGIN.into())
}

/// As [`assemble_in`], with `.text` starting at `origin` (spec §12.4).
///
/// # Errors
///
/// Returns every error found, in line order.
pub fn assemble_at(
    source: &str,
    dir: &Path,
    read: Reader<'_>,
    origin: i128,
) -> Result<Assembly, Vec<Diagnostic>> {
    let t = translate(source, dir, read, true, None)?;
    let input = tld::Input {
        name: String::new(),
        object: t.object,
    };
    let linked = tld::link_at(&[input], origin).map_err(|errors| {
        errors
            .into_iter()
            .map(|e| Diagnostic {
                file: None,
                line: None,
                message: e.message,
            })
            .collect::<Vec<_>>()
    })?;
    let mut memory: HashMap<i128, Tryte> = HashMap::new();
    for segment in &linked.image.segments {
        for (i, t) in segment.data.iter().enumerate() {
            memory.insert(i128::from(segment.start) + i as i128, *t);
        }
    }
    let mut items: Vec<Item> = t
        .listed
        .iter()
        .filter(|l| l.len > 0 && l.section.kind != SectionKind::Bss)
        .map(|l| {
            let start = linked.bases[0][&l.section] + l.offset;
            let trytes: Vec<Tryte> = (0..l.len).map(|i| memory[&(start + i as i128)]).collect();
            let instruction = l.instruction.then(|| {
                Instruction::decode(Word::from_trytes([trytes[0], trytes[1], trytes[2]]))
                    .expect("the assembler and linker encode valid instructions")
            });
            Item {
                addr: Word::new(start).expect("linked inside the address space"),
                line: l.line,
                trytes,
                instruction,
            }
        })
        .collect();
    items.sort_by_key(|item| item.addr);
    Ok(Assembly {
        entry: linked.image.entry,
        items,
        image: linked.image,
    })
}

impl Assembly {
    /// The program image.
    #[must_use]
    pub fn image(&self) -> Image {
        self.image.clone()
    }

    /// The image as text, with each instruction as a `w` line followed by its
    /// disassembly and source line, and data as `t` lines.
    #[must_use]
    pub fn image_text(&self, source_name: &str) -> String {
        let mut out = String::new();
        let mut next: Option<i128> = None;
        writeln!(
            out,
            "TRIUNE-IMAGE 1\n# Assembled by tas from {source_name}."
        )
        .unwrap();
        writeln!(out, "entry {}", Hept(self.entry.into())).unwrap();
        for item in &self.items {
            if next != Some(item.addr.into()) {
                writeln!(out, "segment {}", Hept(item.addr.into())).unwrap();
            }
            next = Some(i128::from(item.addr) + item.trytes.len() as i128);
            if let Some(inst) = item.instruction {
                let word = Hept(inst.encode().into()).to_string();
                writeln!(out, "w {word:<12} # {:>4}  {inst}", item.line).unwrap();
            } else {
                for chunk in item.trytes.chunks(12) {
                    let values: Vec<String> = chunk.iter().map(ToString::to_string).collect();
                    writeln!(out, "t {}", values.join(" ")).unwrap();
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(source: &str) -> Vec<String> {
        let a = assemble(&format!("_start:\n{source}")).unwrap_or_else(|e| panic!("{e:?}"));
        a.items
            .iter()
            .filter_map(|i| i.instruction)
            .map(|i| i.to_string())
            .collect()
    }

    fn errors(source: &str) -> Vec<String> {
        assemble(source)
            .unwrap_err()
            .into_iter()
            .map(|d| d.to_string())
            .collect()
    }

    fn object(source: &str) -> Object {
        assemble_object(source, Path::new("")).unwrap_or_else(|e| panic!("{e:?}"))
    }

    #[test]
    fn lines_of_the_source() {
        let source = "\
f:      NOP
        .loc 7, \"a b.c\"
        NOP
        NOP
        .loc 8
        LI a0, 100000000
        .word 1
        .data
        .word 2
        .text
        .loc 7
        .loc 9, \"d.c\"
        NOP
        .loc 0
        NOP
";
        let lines = |o: &Object| -> Vec<(usize, usize, u32)> {
            o.lines.iter().map(|l| (l.offset, l.file, l.line)).collect()
        };
        let o = object(source);
        assert_eq!(o.files, ["a b.c", "d.c"]);
        assert_eq!(lines(&o), [(3, 0, 7), (9, 0, 8), (18, 1, 9), (21, 1, 0)]);
        assert_eq!(Object::parse(&o.to_text("")).unwrap(), o);
        // With the lines of the file itself, until a `.loc` says others.
        let o = assemble_object_debug(source, "x.s", Path::new("")).unwrap();
        assert_eq!(o.files, ["a b.c", "d.c", "x.s"]);
        assert_eq!(lines(&o)[..2], [(0, 2, 1), (3, 0, 7)]);
        // Lines change nothing else.
        let plain: Vec<&str> = source.lines().filter(|l| !l.contains(".loc")).collect();
        assert_eq!(o.sections, object(&plain.join("\n")).sections);
    }

    #[test]
    fn lines_that_are_wrong() {
        for (line, message) in [
            (".loc 7", "the first .loc needs a file"),
            (".loc -1, \"a\"", "the line must be a non-negative number"),
            (".loc 1, a", "a string"),
            (".loc", "operands"),
        ] {
            let found = errors(&format!("_start: NOP\n{line}\n"));
            assert!(found[0].contains(message), "{line}: {found:?}");
        }
    }

    #[test]
    fn pseudo_instructions_expand_as_specified() {
        assert_eq!(words("NOP"), ["ADDI zero, zero, 0"]);
        assert_eq!(words("MV a0, t0"), ["ADDI a0, t0, 0"]);
        assert_eq!(words("NEG a0, a1"), ["SUB a0, zero, a1"]);
        assert_eq!(words("RET"), ["JALR zero, ra, 0"]);
        assert_eq!(words("BNE a0, a1, -2"), ["B3 a0, a1, -2, +1, -2"]);
        assert_eq!(words("SHR a0, a0, 2"), ["SHI a0, a0, -2"]);
        assert_eq!(words("BNOT a0, a0"), ["BXORI a0, a0, -1"]);
        assert_eq!(words("SEXT16 a0, a1"), ["WRAPS a0, a1, 16"]);
    }

    #[test]
    fn li_takes_the_shortest_form() {
        assert_eq!(words("LI a0, 7174453"), ["ADDI a0, zero, 7174453"]);
        // 2 166 136 261 = 110 051 × 3⁹ + 2 428 (spec §6.13).
        assert_eq!(
            words("LI t0, 2166136261"),
            ["LUI t0, 110051", "ADDI t0, t0, 2428"]
        );
        assert_eq!(
            words("LUI t0, %hi(2166136261)\nADDI t0, t0, %lo(2166136261)"),
            words("LI t0, 2166136261")
        );
    }

    #[test]
    fn labels_become_instruction_offsets() {
        let w = words("loop: B3 a0, zero, done, done, +1\nADDI a0, a0, -1\nJ loop\ndone: RET");
        assert_eq!(
            w,
            [
                "B3 a0, zero, +3, +3, +1",
                "ADDI a0, a0, -1",
                "JAL zero, -2",
                "JALR zero, ra, 0"
            ]
        );
    }

    #[test]
    fn data_directives() {
        let a = assemble(
            "_start: .o32 -468965076\n.octet 255, -1\n.word 25\n.asciz \"A\"\n.align\n.o64 -19683",
        )
        .unwrap();
        let t: Vec<i16> = a.image().segments[0]
            .data
            .iter()
            .map(|t| t.value())
            .collect();
        assert_eq!(
            t,
            [
                44, 41, 12, 228, 255, 255, 25, 0, 0, 65, 0, 0, 29, 179, 255, 255, 255, 255, 255,
                255
            ]
        );
    }

    #[test]
    fn expressions_and_constants() {
        assert_eq!(
            words(".equ N, 4\n.equ M, N * 3 + 'A'\nLI a0, M\nLI a1, -(N - 10) / 4"),
            ["ADDI a0, zero, 77", "ADDI a1, zero, 1"]
        );
        // The difference of two labels in one section is absolute.
        let a = assemble("_start: .word end - _start, 7 % -2\nend:").unwrap();
        let t: Vec<i16> = a.image().segments[0]
            .data
            .iter()
            .map(|t| t.value())
            .collect();
        assert_eq!(t, [6, 0, 0, 1, 0, 0]);
    }

    #[test]
    fn sections_are_laid_out_in_order() {
        let source = "\
        .data
value:  .word 5
        .text
_start: LA a0, value
        LW a1, %lo(value)(zero)
        .bss
buffer: .space 10
        .rodata
        .align 8
table:  .o64 buffer";
        let a = assemble(source).unwrap();
        let image = a.image();
        // .text at 19 683 (2 + 1 instructions), .rodata at 19 704, .data at 19 728.
        let starts: Vec<i64> = image.segments.iter().map(|s| s.start.value()).collect();
        assert_eq!(starts, [19_683, 19_704, 19_728]);
        let w: Vec<String> = a
            .items
            .iter()
            .filter_map(|i| i.instruction)
            .map(|i| i.to_string())
            .collect();
        // value − the AUIPC = 19 728 − 19 683 = 45.
        assert_eq!(w[..2], ["AUIPC a0, 0", "ADDI a0, a0, 45"]);
        // %lo(19 728) = 45, since 19 728 = 3⁹ + 45.
        assert_eq!(w[2], "LW a1, 45(zero)");
        // buffer is at the first multiple of 24 after .data: 19 752.
        let o: Vec<i16> = image.segments[1].data.iter().map(|t| t.value()).collect();
        assert_eq!(o, [40, 77, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn objects_keep_relocations_for_the_linker() {
        let o = object(
            ".global main\nmain: CALL helper\nLA a0, msg\nJ main\n.data\nmsg: .word msg\n.global LIMIT\n.equ LIMIT, 9",
        );
        let relocs: Vec<String> = o
            .relocs
            .iter()
            .map(|r| {
                format!(
                    "{} {} {} {} {}",
                    r.section, r.offset, r.kind, r.target, r.addend
                )
            })
            .collect();
        assert_eq!(
            relocs,
            [
                ".text 0 jal helper 0",
                ".text 3 pcrel .data 0",
                ".data 0 word .data 0"
            ]
        );
        assert_eq!(o.externs, ["helper"]);
        assert!(
            o.symbols
                .iter()
                .any(|s| s.name == "LIMIT" && s.value == SymbolValue::Abs(9))
        );
        assert_eq!(o.entry, None);
        assert_eq!(Object::parse(&o.to_text("")).unwrap(), o);
    }

    #[test]
    fn reports_errors_with_lines() {
        assert_eq!(
            errors("_start: FOO a0"),
            ["line 1: unknown instruction FOO"]
        );
        assert_eq!(
            errors("_start: ADDI a0, a0"),
            ["line 1: ADDI takes 3 operands (rd, rs1, value), found 2"]
        );
        assert_eq!(
            errors("_start:\nx:\nx: NOP"),
            ["line 3: label \"x\" is defined twice"]
        );
        assert_eq!(
            errors("_start: J nowhere"),
            ["line 1: undefined label \"nowhere\""]
        );
        assert_eq!(
            errors("_start: ADDI a0, a0, 7174454"),
            ["line 1: immediate 7174454 is out of range (±7174453)"]
        );
        assert_eq!(
            errors("_start: B3 a0, a0, 122, 1, 1"),
            ["line 1: B3 offset 122 is out of range (±121)"]
        );
        assert_eq!(
            errors("_start: .tryte 1\nNOP"),
            ["line 2: instruction at offset 1 of .text is not at a multiple of 3; use .align"]
        );
        assert_eq!(
            errors("NOP"),
            ["no entry point: add .entry or a _start label"]
        );
        assert_eq!(
            errors("_start: NOP\n.org 2"),
            ["line 2: .org 2 is below the location counter, 3"]
        );
        assert_eq!(
            errors("_start: .tryte 9842"),
            ["line 1: 9842 does not fit a tryte (±9841)"]
        );
        assert_eq!(
            errors(".entry y\n.tryte 1\ny: .tryte 0"),
            ["line 1: the entry point, offset 1 of .text, is not a multiple of 3"]
        );
        assert_eq!(
            errors("_start: LI a0, N\n.equ N, 3"),
            ["line 1: N is not a constant defined on an earlier line"]
        );
        assert_eq!(
            errors(".bss\n_start: NOP"),
            ["line 2: an instruction in .bss, which holds only space"]
        );
        assert_eq!(
            errors(".section .bss.n\n_start: NOP"),
            ["line 2: an instruction in .bss.n, which holds only space"]
        );
        assert_eq!(
            errors("_start: NOP\n.section .code.f"),
            ["line 2: unknown section \".code.f\""]
        );
        assert_eq!(
            errors("_start: NOP\n.section .text.9"),
            ["line 2: unknown section \".text.9\""]
        );
        assert_eq!(
            errors("_start: .word _start + _start"),
            ["line 1: a label cannot be an operand of +"]
        );
        assert_eq!(
            errors("_start: .tryte _start"),
            ["line 1: only .word, .o32 and .o64 accept a label"]
        );
        assert_eq!(
            errors(".global x\n_start: NOP"),
            ["line 1: .global x: nothing of that name is defined here"]
        );
        assert_eq!(
            errors("_start: .align 5"),
            ["line 1: .align 5: the alignment must divide 24"]
        );
    }
}
