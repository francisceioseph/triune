//! Expressions of C over a machine that stands still: `proc[2].state`,
//! `harts[0].thread->proc->name`, `*(word *)0h2000`.
//!
//! The compiler reads them. An expression is put into a function at the end of a
//! source file, so that it sees the types and the global variables that the file
//! does, and what `tricc` makes of it is walked here. Local variables have no
//! place that is known, so an expression cannot name them (ADR-0119).

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use tisa::instruction::RegOp;
use tisa::notation::Hept;
use tisa::{Tryte, Word, semantics};
use tricc::ast::{BinOp, Expr, ExprKind, Stmt, Storage, UnOp};
use tricc::types::{Bits, Ty, Type};

type Result<T> = core::result::Result<T, String>;

/// What an expression reads: the memory of a machine, and where the names are.
pub trait Memory {
    /// The tryte at `addr`, if something is there.
    fn tryte(&self, addr: i128) -> Option<Tryte>;
    /// Where the variable or function called `label` is, as the source file `file`
    /// means it.
    fn address(&self, label: &str, file: &str) -> Option<i128>;
    /// The name of what is at `addr`, for a pointer.
    fn name(&self, addr: i128) -> Option<String>;
}

/// An expression that the compiler has read.
#[derive(Clone, Debug)]
pub struct Parsed {
    expr: Expr,
    /// Whether `expr` is the address of what was asked for.
    address: bool,
    /// The file whose names it uses.
    file: String,
}

/// The name of the function that holds an expression.
const HOLDER: &str = "__tdb_expression";

/// Reads `text` as the source file `file` would, whose contents are `source`.
///
/// # Errors
///
/// Returns the compiler's message, about the expression or the file.
pub fn parse(text: &str, file: &Path, source: &str, include: &[PathBuf]) -> Result<Parsed> {
    let name = file.display().to_string();
    // The address of it, if it has one, so that arrays and structures are seen
    // whole; else its value.
    let mut error = String::new();
    for operator in ["&", ""] {
        let all = format!(
            "{source}\n#line 1 \"expression\"\nvoid {HOLDER}(void) {{ {operator}({text}); }}\n"
        );
        let read = |p: &Path| std::fs::read_to_string(p);
        let unit = tricc::pp::preprocess(&name, &all, include, &read)
            .and_then(|tokens| tricc::parse::parse(tokens, &name));
        match unit {
            Ok((mut unit, _)) => {
                let body = unit.funcs.pop().map(|f| f.body).unwrap_or_default();
                let Some(Stmt::Expr(expr)) = body.into_iter().next() else {
                    return Err(format!("{text:?} is not an expression"));
                };
                return Ok(Parsed {
                    expr,
                    address: !operator.is_empty(),
                    file: name,
                });
            }
            Err(e) => error = e.message,
        }
    }
    Err(error)
}

/// A value, or where one is.
#[derive(Clone, Debug)]
pub struct Value {
    /// Its type.
    pub ty: Ty,
    /// Its address, if it is in memory.
    pub addr: Option<i128>,
    held: Held,
}

#[derive(Clone, Copy, Debug)]
enum Held {
    Int(i128),
    Real(f64),
    /// In memory, at the address; of a bit-field, some bits of it.
    There(Option<Bits>),
}

/// `v` as a value of the type `ty`.
fn wrap(ty: &Type, v: i128) -> i128 {
    let (low, high) = match ty.plain() {
        Type::Bool => return (v != 0).into(),
        Type::Ptr(_) | Type::Func(_) => (Word::MIN.into(), Word::MAX.into()),
        _ => ty.range(),
    };
    low + v.wrapping_sub(low).rem_euclid(high - low + 1)
}

impl Parsed {
    /// What the expression is in `memory`.
    ///
    /// # Errors
    ///
    /// Returns why it has no value: it reads where nothing is, changes something,
    /// or calls a function.
    pub fn value(&self, memory: &dyn Memory) -> Result<Value> {
        let walk = Walk {
            memory,
            parsed: self,
        };
        if self.address {
            let addr = walk.int(&self.expr)?;
            let ty = self.expr.ty.base().ok_or("it has no type")?;
            return Ok(Value {
                ty: ty.clone(),
                addr: Some(addr),
                held: Held::There(None),
            });
        }
        walk.value(&self.expr)
    }
}

struct Walk<'a> {
    memory: &'a dyn Memory,
    parsed: &'a Parsed,
}

impl Walk<'_> {
    fn int(&self, e: &Expr) -> Result<i128> {
        let v = self.value(e)?;
        v.int(self.memory)
    }

    /// The value of `e`; one in memory is not read yet.
    fn value(&self, e: &Expr) -> Result<Value> {
        let ty = &e.ty;
        let int = |v: i128| Value {
            ty: ty.clone(),
            addr: None,
            held: Held::Int(wrap(ty, v)),
        };
        let there = |addr: i128, bits: Option<Bits>| Value {
            ty: ty.clone(),
            addr: Some(addr),
            held: Held::There(bits),
        };
        Ok(match &e.kind {
            ExprKind::Int(v) => int(*v),
            ExprKind::Real(v) => Value {
                ty: ty.clone(),
                addr: None,
                held: Held::Real(*v),
            },
            ExprKind::Var(var) => {
                let Storage::Global(label) = &var.storage else {
                    return Err(format!("{:?} is a local variable", var.name));
                };
                let found = self.memory.address(label, &self.parsed.file);
                there(
                    found.ok_or_else(|| format!("{label:?} is not in the program"))?,
                    None,
                )
            }
            ExprKind::Str(_) => return Err("a string of the expression has no address".into()),
            ExprKind::Decay(a) | ExprKind::Addr(a) => {
                let v = self.value(a)?;
                int(v.addr.ok_or("it has no address")?)
            }
            ExprKind::Deref(p) => there(self.int(p)?, None),
            ExprKind::Member(a, field) => {
                let v = self.value(a)?;
                let addr = v.addr.ok_or("it has no address")?;
                there(addr + i128::from(field.offset), field.bits)
            }
            ExprKind::Cast(a) if ty.is_void() => self.value(a)?,
            ExprKind::Cast(a) => {
                let v = self.value(a)?;
                if v.ty.is_ternary_real() || ty.is_ternary_real() {
                    return Err("conversions of ternary reals are not done here".into());
                }
                match (v.load(self.memory)?, ty.is_real()) {
                    (Held::Int(v), false) => int(v),
                    (Held::Real(v), false) => int(v as i128),
                    #[expect(clippy::cast_precision_loss, reason = "as C does it")]
                    (Held::Int(v), true) => Value {
                        ty: ty.clone(),
                        addr: None,
                        held: Held::Real(v as f64),
                    },
                    (held, _) => Value {
                        ty: ty.clone(),
                        addr: None,
                        held,
                    },
                }
            }
            ExprKind::Unary(op, a) => {
                let v = self.int(a)?;
                int(match op {
                    UnOp::Not if a.ty.is_binary() => -v - 1,
                    // The STI of a word is its negation.
                    UnOp::Neg | UnOp::Not => -v,
                    UnOp::LogNot => (v == 0).into(),
                })
            }
            ExprKind::Binary(op, a, b) => int(binary(*op, &a.ty, self.int(a)?, self.int(b)?)?),
            ExprKind::PtrAdd(p, i, size) => int(self.int(p)? + self.int(i)? * i128::from(*size)),
            ExprKind::PtrDiff(p, q, size) => int((self.int(p)? - self.int(q)?) / i128::from(*size)),
            ExprKind::LogAnd(a, b) => int((self.int(a)? != 0 && self.int(b)? != 0).into()),
            ExprKind::LogOr(a, b) => int((self.int(a)? != 0 || self.int(b)? != 0).into()),
            ExprKind::Cond(c, a, b) => {
                let chosen = if self.int(c)? != 0 { a } else { b };
                self.value(chosen)?
            }
            ExprKind::Comma(_, b) => self.value(b)?,
            ExprKind::Assign(..)
            | ExprKind::OpAssign { .. }
            | ExprKind::PtrOpAssign { .. }
            | ExprKind::IncDec { .. } => {
                return Err("an expression here changes nothing: the past is as it was".into());
            }
            ExprKind::Call(..) => return Err("an expression here cannot call a function".into()),
            _ => return Err("this kind of expression has no value here".into()),
        })
    }
}

/// `a op b`, for operands of the type `ty`.
fn binary(op: BinOp, ty: &Type, a: i128, b: i128) -> Result<i128> {
    let ternary = !ty.is_binary();
    let trits = |op: RegOp| {
        let word = |v: i128| Word::new(v).ok_or("it does not fit a word");
        Ok::<_, String>(i128::from(semantics::alu(op, word(a)?, word(b)?)))
    };
    Ok(match op {
        BinOp::Add => a + b,
        BinOp::Sub => a - b,
        BinOp::Mul => a.wrapping_mul(b),
        BinOp::Div | BinOp::Rem if b == 0 => return Err("it divides by zero".into()),
        BinOp::Div => a / b,
        BinOp::Rem => a % b,
        BinOp::Shl | BinOp::Shr => {
            let n = u32::try_from(b).ok().filter(|n| *n < 64);
            let n = n.ok_or("it shifts by too much")?;
            let by = if ternary {
                3_i128.checked_pow(n)
            } else {
                Some(1 << n)
            };
            match (op, by) {
                (_, None) => 0,
                (BinOp::Shl, Some(by)) => a.wrapping_mul(by),
                // To the nearest, as trits are dropped, or down, as bits are.
                (_, Some(by)) if ternary => (a + (by - 1) / 2).div_euclid(by),
                (_, Some(by)) => a.div_euclid(by),
            }
        }
        BinOp::And if ternary => trits(RegOp::Tmin)?,
        BinOp::Or if ternary => trits(RegOp::Tmax)?,
        BinOp::Xor if ternary => trits(RegOp::Tsum)?,
        BinOp::And => a & b,
        BinOp::Or => a | b,
        BinOp::Xor => a ^ b,
        BinOp::Tmul => trits(RegOp::Tmul)?,
        BinOp::Tcons => trits(RegOp::Tcons)?,
        BinOp::Lt => (a < b).into(),
        BinOp::Le => (a <= b).into(),
        BinOp::Gt => (a > b).into(),
        BinOp::Ge => (a >= b).into(),
        BinOp::Eq => (a == b).into(),
        BinOp::Ne => (a != b).into(),
    })
}

/// The most elements of an array that are shown.
const ELEMENTS: usize = 81;

/// The integer of `size` trytes at `addr`: digits of 3⁹ if `ternary`, else octets.
fn digits(memory: &dyn Memory, addr: i128, size: i64, ternary: bool) -> Result<i128> {
    let base = if ternary { 19_683 } else { 256 };
    let mut v = 0;
    for i in (0..i128::from(size)).rev() {
        let t = memory
            .tryte(addr + i)
            .ok_or_else(|| format!("nothing is at {}", Hept(addr + i)))?;
        v = v * base + i128::from(t.value());
    }
    Ok(v)
}

impl Value {
    fn load(&self, memory: &dyn Memory) -> Result<Held> {
        let (Held::There(bits), Some(addr)) = (self.held, self.addr) else {
            return Ok(self.held);
        };
        let ty = self.ty.plain();
        if !ty.is_scalar() {
            return Err(format!("{ty} is not one value"));
        }
        if ty.is_ternary_real() {
            return Err("a ternary real is not read here".into());
        }
        // A pointer is kept in 8 octets, as a signed number (spec §11.1).
        let far = matches!(ty, Type::Ptr(_));
        let ternary = !ty.is_binary() && !ty.is_real() && !far;
        let raw = digits(memory, addr, ty.size(), ternary)?;
        let raw = if far { i128::from(raw as i64) } else { raw };
        Ok(match (bits, ty) {
            (Some(b), _) => Held::Int(wrap_bits(ty, raw >> b.shift, b.width)),
            (None, Type::Float) => Held::Real(f32::from_bits(raw as u32).into()),
            (None, Type::Double) => Held::Real(f64::from_bits(raw as u64)),
            (None, _) => Held::Int(wrap(ty, raw)),
        })
    }

    /// The value as an integer.
    ///
    /// # Errors
    ///
    /// Returns why it is not one.
    pub fn int(&self, memory: &dyn Memory) -> Result<i128> {
        match self.load(memory)? {
            Held::Int(v) => Ok(v),
            Held::Real(_) | Held::There(_) => Err("a real number is not an integer".into()),
        }
    }

    /// The octets of an array of characters up to its 0, as text.
    #[must_use]
    pub fn text(&self, memory: &dyn Memory) -> Option<String> {
        let Type::Array(_, Some(n)) = self.ty.plain() else {
            return None;
        };
        let octets: Vec<u8> = (0..i128::from(*n))
            .map_while(|i| memory.tryte(self.addr? + i))
            .map_while(|t| u8::try_from(t.value()).ok().filter(|&o| o != 0))
            .collect();
        Some(String::from_utf8_lossy(&octets).into_owned())
    }

    /// The value as it is written in C, structures with the names of their
    /// members, and what a pointer points to if that has a name.
    ///
    /// # Errors
    ///
    /// Returns what could not be read.
    pub fn show(&self, memory: &dyn Memory) -> Result<String> {
        let ty = self.ty.plain();
        match ty {
            Type::Array(of, n) => self.show_array(memory, of, n.unwrap_or(0)),
            Type::Struct(_) => {
                let (Some(def), Some(addr)) = (ty.struct_def(), self.addr) else {
                    return Err(format!("the members of {ty} are not known"));
                };
                let mut out = String::from("{");
                for (i, m) in def.members.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    if !m.name.is_empty() {
                        let _ = write!(out, "{} = ", m.name);
                    }
                    let value = Self {
                        ty: m.ty.clone(),
                        addr: Some(addr + i128::from(m.offset)),
                        held: Held::There(m.bits),
                    };
                    out.push_str(&value.show(memory)?);
                }
                out.push('}');
                Ok(out)
            }
            Type::Func(_) => {
                let addr = self.addr.unwrap_or(0);
                Ok(pointer(memory, addr))
            }
            Type::TFloat | Type::TDouble => {
                let addr = self.addr.ok_or("a ternary real without a place")?;
                let words = (0..i128::from(ty.size()) / 3).rev();
                let words: Result<Vec<String>> = words
                    .map(|i| Ok(Hept(digits(memory, addr + 3 * i, 3, true)?).to_string()))
                    .collect();
                Ok(words?.join(":"))
            }
            _ => Ok(match self.load(memory)? {
                Held::Real(v) => format!("{v:?}"),
                Held::Int(v) => match ty {
                    Type::Ptr(_) => pointer(memory, v),
                    Type::Char => character(v),
                    _ => v.to_string(),
                },
                Held::There(_) => return Err("it was not read".into()),
            }),
        }
    }

    fn show_array(&self, memory: &dyn Memory, of: &Ty, n: i64) -> Result<String> {
        if matches!(of.plain(), Type::Char) {
            return Ok(format!("{:?}", self.text(memory).unwrap_or_default()));
        }
        let addr = self.addr.ok_or("an array without a place")?;
        let mut out = String::from("{");
        let mut shown: Vec<(String, usize)> = Vec::new();
        for i in 0..i128::from(n) {
            if shown.len() > ELEMENTS {
                break;
            }
            let value = Self {
                ty: of.clone(),
                addr: Some(addr + i * i128::from(of.size())),
                held: Held::There(None),
            };
            let text = value.show(memory)?;
            match shown.last_mut() {
                Some((last, times)) if *last == text => *times += 1,
                _ => shown.push((text, 1)),
            }
        }
        for (i, (text, times)) in shown.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            if i == ELEMENTS {
                out.push('…');
                break;
            }
            out.push_str(text);
            if *times > 1 {
                let _ = write!(out, " × {times}");
            }
        }
        out.push('}');
        Ok(out)
    }
}

/// The low `width` bits of `v`, as a bit-field of the type `ty`.
fn wrap_bits(ty: &Type, v: i128, width: u8) -> i128 {
    let size = 1_i128 << width;
    let v = v.rem_euclid(size);
    if ty.is_signed() && v >= size / 2 {
        v - size
    } else {
        v
    }
}

/// An address, with the name of what is there.
fn pointer(memory: &dyn Memory, addr: i128) -> String {
    match memory.name(addr) {
        _ if addr == 0 => "NULL".into(),
        Some(name) => format!("{} <{name}>", Hept(addr)),
        None => Hept(addr).to_string(),
    }
}

/// A character with its number.
fn character(v: i128) -> String {
    match u8::try_from(v) {
        Ok(o) if o.is_ascii_graphic() || o == b' ' => format!("{v} '{}'", char::from(o)),
        _ => v.to_string(),
    }
}
