//! The two-pass assembler (spec §10.3–§10.8).
//!
//! **Pass 1** reads every line, defines labels, expands pseudo-instructions
//! and advances the location counter. Every statement's size is known here,
//! because `LI` accepts only numbers and `LA` is always two words.
//!
//! **Pass 2** resolves labels, checks that every value fits its field and
//! encodes the words.
//!
//! Errors do not stop either pass: every error of the program is reported,
//! each with its line.

use core::fmt;
use std::collections::HashMap;
use std::fmt::Write as _;

use tisa::image::{Image, Segment};
use tisa::instruction::{
    DivMode, DivOp, Imm, Imm15, ImmOp, LoadOp, Offset, RegOp, StoreOp, UpperOp, Width,
};
use tisa::notation::Hept;
use tisa::ternary::{split, wrap};
use tisa::{Instruction, Reg, Tryte, Word};

use crate::syntax::{Expr, Operand, Statement, parse_line};

/// The location counter's initial value: the start of RAM, `0h1000` (spec §10.3).
pub const ORIGIN: i64 = 19_683;

/// An error in the source, with its line (from 1) when it has one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// The line of the error, or `None` for an error about the whole program.
    pub line: Option<usize>,
    /// What is wrong.
    pub message: String,
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "line {line}: {}", self.message),
            None => f.write_str(&self.message),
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
    /// The trytes emitted.
    pub trytes: Vec<Tryte>,
    /// The instruction, if the item is one.
    pub instruction: Option<Instruction>,
}

/// An assembled program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assembly {
    /// The entry point.
    pub entry: Word,
    /// Every item, sorted by address; no two overlap.
    pub items: Vec<Item>,
}

/// A value whose meaning may depend on labels.
#[derive(Clone, Debug)]
enum Val {
    /// An operand as written.
    Expr(Expr),
    /// Half of `LA`: the high or low part of wrap27(x − anchor).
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

#[derive(Clone, Debug)]
enum Content {
    Instruction(Proto),
    Values(Unit, Vec<Expr>),
    Trytes(Vec<Tryte>),
}

#[derive(Clone, Debug)]
struct Pending {
    addr: i128,
    line: usize,
    content: Content,
}

/// Labels and their addresses.
struct Symbols(HashMap<String, i128>);

impl Symbols {
    fn eval(&self, e: &Expr) -> Result<i128, String> {
        match e {
            Expr::Number(n) => Ok(*n),
            Expr::Symbol(name) => self
                .0
                .get(name)
                .copied()
                .ok_or_else(|| format!("undefined label {name:?}")),
            Expr::Hi(x) => Ok(halves(self.eval(x)?)?.0),
            Expr::Lo(x) => Ok(halves(self.eval(x)?)?.1),
        }
    }

    fn val(&self, v: &Val) -> Result<i128, String> {
        match v {
            Val::Expr(e) => self.eval(e),
            Val::PcRel { high, x, anchor } => {
                let (h, l) = halves(wrap(self.eval(x)? - anchor, Word::TRITS))?;
                Ok(if *high { h } else { l })
            }
        }
    }

    /// The offset in instructions from `pc` to a target (spec §10.4).
    fn target(&self, e: &Expr, pc: i128) -> Result<i128, String> {
        match e {
            Expr::Number(n) => Ok(*n),
            Expr::Symbol(name) => {
                let addr = self.eval(e)?;
                if addr.rem_euclid(3) != 0 {
                    return Err(format!(
                        "label {name:?} at {} is not a multiple of 3",
                        Hept(addr)
                    ));
                }
                Ok((addr - pc) / 3)
            }
            Expr::Hi(_) | Expr::Lo(_) => Err("a target must be a number or a label".to_owned()),
        }
    }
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

/// Typed access to a statement's operands.
struct Ops<'a> {
    name: &'a str,
    operands: &'a [Operand],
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

    fn value(&self, i: usize) -> Result<Expr, String> {
        match &self.operands[i] {
            Operand::Value(e) => Ok(e.clone()),
            _ => Err(self.wrong(i, "a value")),
        }
    }

    fn number(&self, i: usize) -> Result<i128, String> {
        match &self.operands[i] {
            Operand::Value(Expr::Number(n)) => Ok(*n),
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

/// Expands one instruction or pseudo-instruction at address `pc` (spec §10.5, §10.6).
#[expect(clippy::too_many_lines, reason = "a flat table of mnemonics")]
fn expand(stmt: &Statement, pc: i128) -> Result<Vec<Proto>, String> {
    // Where the target of a branch pseudo-instruction goes in the B3 expansion.
    const L: Option<()> = Some(());
    const F: Option<()> = None;
    let name = stmt.name.as_str();
    let o = Ops {
        name,
        operands: &stmt.operands,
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
        "ECALL" | "EBREAK" => {
            o.arity("")?;
            vec![Proto::Ready(if name == "ECALL" {
                Instruction::Ecall
            } else {
                Instruction::Ebreak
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

/// Encodes an instruction at address `pc` once labels are known.
fn resolve(proto: &Proto, pc: i128, symbols: &Symbols) -> Result<Instruction, String> {
    let imm15 = |v: &Val, what| fit::<15>(symbols.val(v)?, what);
    let target = |e: &Expr| symbols.target(e, pc);
    Ok(match proto {
        Proto::Ready(i) => *i,
        Proto::Imm { op, rd, rs1, value } => Instruction::Imm {
            op: *op,
            rd: *rd,
            rs1: *rs1,
            imm: imm15(value, "immediate")?,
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
            imm: imm15(offset, "offset")?,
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
            imm: imm15(offset, "offset")?,
        },
        Proto::Jalr { rd, rs1, value } => Instruction::Jalr {
            rd: *rd,
            rs1: *rs1,
            imm: imm15(value, "offset")?,
        },
        Proto::Upper { op, rd, value } => Instruction::Upper {
            op: *op,
            rd: *rd,
            imm: fit::<18>(symbols.val(value)?, "upper immediate")?,
        },
        Proto::Jal { rd, target: t } => Instruction::Jal {
            rd: *rd,
            imm: fit::<18>(target(t)?, "JAL offset")?,
        },
        Proto::B3 { rs1, rs2, targets } => {
            let [n, z, p] =
                [0, 1, 2].map(|i| target(&targets[i]).and_then(|v| fit::<5>(v, "B3 offset")));
            let (off_n, off_z, off_p): (Offset, Offset, Offset) = (n?, z?, p?);
            Instruction::B3 {
                rs1: *rs1,
                rs2: *rs2,
                off_n,
                off_z,
                off_p,
            }
        }
    })
}

/// Encodes one data value (spec §10.7).
fn data(unit: Unit, v: i128, out: &mut Vec<Tryte>) -> Result<(), String> {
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
    Ok(())
}

/// The program being assembled: pass 1's state.
struct Pass1 {
    lc: i128,
    symbols: HashMap<String, i128>,
    pending: Vec<Pending>,
    entry: Option<(Expr, usize)>,
}

impl Pass1 {
    fn emit(&mut self, line: usize, content: Content, size: usize) {
        self.pending.push(Pending {
            addr: self.lc,
            line,
            content,
        });
        self.lc += size as i128;
    }

    fn statement(&mut self, line: usize, stmt: &Statement) -> Result<(), String> {
        let name = stmt.name.as_str();
        let o = Ops {
            name,
            operands: &stmt.operands,
        };
        if !name.starts_with('.') {
            if self.lc.rem_euclid(3) != 0 {
                return Err(format!(
                    "instruction at {} is not at a multiple of 3; use .align",
                    Hept(self.lc)
                ));
            }
            for proto in expand(stmt, self.lc)? {
                self.emit(line, Content::Instruction(proto), Word::TRYTES);
            }
            return Ok(());
        }
        let values = |o: &Ops<'_>| -> Result<Vec<Expr>, String> {
            if o.operands.is_empty() {
                return Err(format!("{name} needs at least one value"));
            }
            (0..o.operands.len()).map(|i| o.value(i)).collect()
        };
        match name {
            ".ORG" => {
                o.arity("address")?;
                let addr = o.number(0)?;
                Word::new(addr).ok_or_else(|| format!("{addr} is not an address"))?;
                self.lc = addr;
            }
            ".ALIGN" => {
                o.arity("")?;
                let pad = (3 - self.lc.rem_euclid(3)) % 3;
                if pad > 0 {
                    self.emit(
                        line,
                        Content::Trytes(vec![Tryte::ZERO; pad as usize]),
                        pad as usize,
                    );
                }
            }
            ".SPACE" => {
                o.arity("count")?;
                let n = usize::try_from(o.number(0)?)
                    .map_err(|_| "the count must be a non-negative number".to_owned())?;
                if i128::try_from(n).is_ok_and(|n| self.lc + n - 1 > i128::from(Word::MAX)) {
                    return Err("the space runs past the end of the address space".to_owned());
                }
                self.emit(line, Content::Trytes(vec![Tryte::ZERO; n]), n);
            }
            ".TRYTE" | ".WORD" | ".OCTET" | ".O16" | ".O32" => {
                let (unit, size) = match name {
                    ".TRYTE" => (Unit::Tryte, 1),
                    ".WORD" => (Unit::Word, 3),
                    ".OCTET" => (Unit::Octets(1), 1),
                    ".O16" => (Unit::Octets(2), 2),
                    _ => (Unit::Octets(4), 4),
                };
                let values = values(&o)?;
                let n = values.len() * size;
                self.emit(line, Content::Values(unit, values), n);
            }
            ".ASCII" | ".ASCIZ" => {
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
                self.emit(line, Content::Trytes(trytes), n);
            }
            ".ENTRY" => {
                o.arity("address")?;
                if self.entry.is_some() {
                    return Err("a second .entry".to_owned());
                }
                self.entry = Some((o.value(0)?, line));
            }
            _ => return Err(format!("unknown directive {}", name.to_ascii_lowercase())),
        }
        Ok(())
    }
}

/// The entry point: `.entry`, or else `_start` (spec §10.8).
fn entry_point(
    entry: Option<&(Expr, usize)>,
    symbols: &Symbols,
) -> Result<Word, (Option<usize>, String)> {
    let line = entry.map(|(_, line)| *line);
    let v = match entry {
        Some((e, _)) => symbols.eval(e).map_err(|m| (line, m))?,
        None => symbols.0.get("_start").copied().ok_or((
            None,
            "no entry point: add .entry or a _start label".to_owned(),
        ))?,
    };
    Word::new(v).filter(|w| w.is_aligned()).ok_or_else(|| {
        (
            line,
            format!("the entry point {} is not a multiple of 3", Hept(v)),
        )
    })
}

/// Assembles a source file.
///
/// # Errors
///
/// Returns every error found, in line order.
pub fn assemble(source: &str) -> Result<Assembly, Vec<Diagnostic>> {
    let mut errors = Vec::new();
    let mut p1 = Pass1 {
        lc: ORIGIN.into(),
        symbols: HashMap::new(),
        pending: Vec::new(),
        entry: None,
    };

    for (index, text) in source.lines().enumerate() {
        let line = index + 1;
        let mut error = |message| {
            errors.push(Diagnostic {
                line: Some(line),
                message,
            });
        };
        let parsed = match parse_line(text) {
            Ok(parsed) => parsed,
            Err(message) => {
                error(message);
                continue;
            }
        };
        for label in parsed.labels {
            if p1.symbols.insert(label.clone(), p1.lc).is_some() {
                error(format!("label {label:?} is defined twice"));
            }
        }
        if let Some(stmt) = parsed.statement {
            if let Err(message) = p1.statement(line, &stmt) {
                error(message);
            }
        }
    }

    // Pass 2.
    let symbols = Symbols(p1.symbols);
    let mut items = Vec::new();
    for p in &p1.pending {
        let encoded = match &p.content {
            Content::Instruction(proto) => {
                resolve(proto, p.addr, &symbols).map(|i| (i.encode().to_trytes().to_vec(), Some(i)))
            }
            Content::Values(unit, values) => {
                let mut trytes = Vec::new();
                values
                    .iter()
                    .try_for_each(|v| data(*unit, symbols.eval(v)?, &mut trytes))
                    .map(|()| (trytes, None))
            }
            Content::Trytes(trytes) => Ok((trytes.clone(), None)),
        };
        match encoded {
            Ok((trytes, _)) if trytes.is_empty() => {}
            Ok((trytes, instruction)) => {
                let last = p.addr + trytes.len() as i128 - 1;
                match (Word::new(p.addr), Word::new(last)) {
                    (Some(addr), Some(_)) => items.push(Item {
                        addr,
                        line: p.line,
                        trytes,
                        instruction,
                    }),
                    _ => errors.push(Diagnostic {
                        line: Some(p.line),
                        message: "output lies outside the address space".to_owned(),
                    }),
                }
            }
            Err(message) => errors.push(Diagnostic {
                line: Some(p.line),
                message,
            }),
        }
    }

    items.sort_by_key(|item| item.addr);
    for pair in items.windows(2) {
        let end = i128::from(pair[0].addr) + pair[0].trytes.len() as i128;
        if i128::from(pair[1].addr) < end {
            errors.push(Diagnostic {
                line: Some(pair[1].line),
                message: format!(
                    "output at {} overlaps the output of line {}",
                    Hept(pair[1].addr.into()),
                    pair[0].line
                ),
            });
        }
    }

    let entry = entry_point(p1.entry.as_ref(), &symbols)
        .map_err(|(line, message)| errors.push(Diagnostic { line, message }))
        .ok();

    errors.sort_by_key(|d| d.line);
    match entry {
        Some(entry) if errors.is_empty() => Ok(Assembly { entry, items }),
        _ => Err(errors),
    }
}

impl Assembly {
    /// The program as an image: one segment per run of consecutive trytes.
    #[must_use]
    pub fn image(&self) -> Image {
        let mut segments: Vec<Segment> = Vec::new();
        for item in &self.items {
            match segments.last_mut() {
                Some(s) if i128::from(s.start) + s.data.len() as i128 == i128::from(item.addr) => {
                    s.data.extend(&item.trytes);
                }
                _ => segments.push(Segment {
                    start: item.addr,
                    data: item.trytes.clone(),
                }),
            }
        }
        Image {
            entry: self.entry,
            segments,
        }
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
        let a = assemble("_start: .o32 -468965076\n.octet 255, -1\n.word 25\n.asciz \"A\"\n.align")
            .unwrap();
        let t: Vec<i16> = a.image().segments[0]
            .data
            .iter()
            .map(|t| t.value())
            .collect();
        assert_eq!(t, [44, 41, 12, 228, 255, 255, 25, 0, 0, 65, 0, 0]);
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
            ["line 2: instruction at 0h1001 is not at a multiple of 3; use .align"]
        );
        assert_eq!(
            errors("NOP"),
            ["no entry point: add .entry or a _start label"]
        );
        assert_eq!(
            errors(".org 0h1000\n_start: NOP\n.org 0h1000\nNOP"),
            ["line 4: output at 0h1000 overlaps the output of line 2"]
        );
        assert_eq!(
            errors("_start: .tryte 9842"),
            ["line 1: 9842 does not fit a tryte (±9841)"]
        );
        assert_eq!(
            errors(".entry y\n.tryte 1\ny: .tryte 0"),
            ["line 1: the entry point 0h1001 is not a multiple of 3"]
        );
    }
}
