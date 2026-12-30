//! The parser: tokens to the typed AST (C11 §6.5–§6.9).
//!
//! It is a recursive-descent parser. It keeps the scopes of C's ordinary
//! identifiers and tags, because C cannot be parsed without them (a
//! typedef name changes what `(a)*b` means), and it calls the semantic
//! functions of [`crate::sema`] as it builds each expression.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use tisa::real::F54;

use crate::ast::{
    BinOp, Const, Expr, ExprKind, Field, FuncDef, GlobalDef, Init, InitItem, Stmt, Storage, UnOp,
    Unit, Var,
};
use crate::diag::{Diagnostic, Pos, Result};
use crate::lex::{Kind, Token};
use crate::sema::{const_value, wrap};
use crate::types::{
    Bits, FuncType, Member, MemberDecl, StructType, Ty, Type, basic, layout, qualify, same, unqual,
};

/// The label of string literal number `i`.
#[must_use]
pub fn string_label(i: usize) -> String {
    format!("__str{i}")
}

/// The type of an integer literal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LitType {
    /// `int`.
    Int,
    /// `unsigned int`.
    UInt,
    /// `long`.
    Long,
    /// `unsigned long`.
    ULong,
    /// `long long`.
    LongLong,
    /// `unsigned long long`.
    ULongLong,
    /// `__tword`, for `0t` and `0h` literals (spec §11.7).
    Tword,
}

/// The value and type of an integer literal (C11 §6.4.4.1, spec §11.7).
///
/// # Errors
///
/// Returns a message if the text is not an integer literal, or its value
/// fits no type.
pub fn integer_literal(s: &str) -> core::result::Result<(i128, LitType), String> {
    use LitType::{Int, Long, LongLong, UInt, ULong, ULongLong};
    if s.starts_with("0t") || s.starts_with("0h") {
        let v = tisa::notation::parse_int(s).map_err(|e| format!("bad literal {s}: {e}"))?;
        if v.abs() > tisa::ternary::max_value(27) {
            return Err(format!("{s} does not fit __tword"));
        }
        return Ok((v, LitType::Tword));
    }
    let lower = s.to_ascii_lowercase();
    let digits_end = lower.find(['u', 'l']).unwrap_or(lower.len());
    let (digits, suffix) = lower.split_at(digits_end);
    let (radix, body) = if let Some(h) = digits.strip_prefix("0x") {
        (16, h)
    } else if digits.len() > 1 && digits.starts_with('0') {
        (8, &digits[1..])
    } else {
        (10, digits)
    };
    if body.is_empty() || digits.contains(['.', 'e', 'p']) && radix != 16 {
        return Err(format!("{s}: floating-point constants are not supported"));
    }
    let v = u128::from_str_radix(body, radix).map_err(|_| format!("bad number {s}"))?;
    let unsigned = suffix.contains('u');
    let longs = suffix.matches('l').count();
    if !["", "u", "l", "ul", "lu", "ll", "ull", "llu"].contains(&suffix) {
        return Err(format!("bad suffix on {s}"));
    }
    let decimal = radix == 10;
    let fits = |t: LitType| -> bool {
        let max: u128 = match t {
            LitType::Int => i32::MAX as u128,
            LitType::UInt => u32::MAX.into(),
            LitType::Long | LitType::LongLong => i64::MAX as u128,
            _ => u64::MAX.into(),
        };
        v <= max
    };
    let candidates: &[LitType] = match (unsigned, longs, decimal) {
        (false, 0, true) => &[Int, Long, LongLong],
        (false, 0, false) => &[Int, UInt, Long, ULong, LongLong, ULongLong],
        (true, 0, _) => &[UInt, ULong, ULongLong],
        (false, 1, true) => &[Long, LongLong],
        (false, 1, false) => &[Long, ULong, LongLong, ULongLong],
        (true, 1, _) => &[ULong, ULongLong],
        (false, _, true) => &[LongLong],
        (false, _, false) => &[LongLong, ULongLong],
        (true, _, _) => &[ULongLong],
    };
    candidates
        .iter()
        .find(|t| fits(**t))
        .map(|t| (v as i128, *t))
        .ok_or_else(|| format!("{s} is too large for any integer type"))
}

/// The value and type of a ternary real constant (spec §11.7): `0.1t`, `0.1tf`,
/// `0t1.T` or `0t1p-3f`; `None` if `s` is another number.
fn ternary_real_literal(s: &str) -> Option<core::result::Result<(F54, Ty), String>> {
    let lower = s.to_ascii_lowercase();
    let (digits, ty) = if s.starts_with("0t") {
        if !lower.contains(['.', 'p']) {
            return None;
        }
        // Here a T is a digit.
        s.strip_suffix(['f', 'F'])
            .map_or((s, basic::tdouble()), |d| (d, basic::tfloat()))
    } else {
        if lower.starts_with("0x") || lower.starts_with("0h") || !lower.contains(['.', 'e']) {
            return None;
        }
        if let Some(d) = lower.strip_suffix("tf") {
            (&s[..d.len()], basic::tfloat())
        } else {
            let d = lower.strip_suffix('t')?;
            (&s[..d.len()], basic::tdouble())
        }
    };
    let format = ty.real_format().expect("a ternary real type");
    // As in an integer, `_` may part the digits of a ternary literal only.
    let v =
        tisa::real::parse(digits, format).filter(|_| s.starts_with("0t") || !digits.contains('_'));
    Some(
        v.map(|v| (v, ty))
            .ok_or_else(|| format!("bad real constant {s}")),
    )
}

/// The value and type of a floating constant (C11 §6.4.4.2), or `None` if the
/// number is an integer.
fn real_literal(s: &str) -> Option<core::result::Result<(f64, Ty), String>> {
    if s.starts_with("0t") || s.starts_with("0h") {
        return None;
    }
    let lower = s.to_ascii_lowercase();
    let hex = lower.strip_prefix("0x");
    let exponent = if hex.is_some() { 'p' } else { 'e' };
    if !lower.contains('.') && !lower.contains(exponent) {
        return None;
    }
    let (digits, ty) = match lower.as_bytes().last() {
        Some(b'f') if hex.is_none() || lower.contains('p') => {
            (&lower[..lower.len() - 1], basic::float())
        }
        Some(b'l') => (&lower[..lower.len() - 1], basic::double()),
        _ => (&lower[..], basic::double()),
    };
    let is_float = matches!(*ty, Type::Float);
    let value = if hex.is_some() {
        hex_value(&digits[2..], if is_float { 24 } else { 53 })
    } else if !digits.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
        None
    } else if is_float {
        // Rounded once, from the digits.
        digits.parse::<f32>().ok().map(f64::from)
    } else {
        digits.parse::<f64>().ok()
    };
    Some(
        value
            .map(|v| (v, ty))
            .ok_or_else(|| format!("bad floating constant {s}")),
    )
}

/// The value of a hexadecimal floating constant without its `0x`, rounded to the
/// nearest number of `bits` bits, and of two to the even one (C11 §6.4.4.2).
fn hex_value(s: &str, bits: u32) -> Option<f64> {
    let (digits, exponent) = s.split_once('p')?;
    let mut e: i64 = exponent.parse().ok()?;
    let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
    if whole.len() + part.len() == 0 {
        return None;
    }
    // The first 60 bits that count, and whether anything after them is not 0.
    let (mut m, mut rest) = (0u64, false);
    e -= 4 * i64::try_from(part.len()).ok()?;
    for c in whole.chars().chain(part.chars()) {
        let digit = c.to_digit(16)?;
        if m >> 56 == 0 {
            m = m << 4 | u64::from(digit);
        } else {
            rest |= digit != 0;
            e += 4;
        }
    }
    if m == 0 {
        return Some(0.0);
    }
    // The smallest numbers have fewer bits.
    let least: i64 = if bits == 24 { -149 } else { -1074 };
    let length = 64 - i64::from(m.leading_zeros());
    let drop = (length - i64::from(bits)).max(least - e).max(0);
    if drop > 63 {
        return Some(0.0);
    }
    let half = if drop == 0 { 0 } else { 1u64 << (drop - 1) };
    let below = m & ((1u64 << drop) - 1);
    m >>= drop;
    if below > half || (drop > 0 && below == half && (rest || m & 1 == 1)) {
        m += 1;
    }
    e += drop;
    // Exact, and in two steps so that no power leaves the range alone.
    let e = i32::try_from(e.clamp(-1100, 1100)).ok()?;
    #[allow(clippy::cast_precision_loss)]
    let v = m as f64 * 2f64.powi(e / 2) * 2f64.powi(e - e / 2);
    Some(if bits == 24 && v > f64::from(f32::MAX) {
        f64::INFINITY
    } else {
        v
    })
}

/// What an ordinary identifier names in a scope.
#[derive(Clone, Debug)]
enum Ordinary {
    Var(Rc<Var>),
    Typedef(Ty),
    EnumConst(i128),
}

#[derive(Default, Debug)]
struct Scope {
    names: HashMap<String, Ordinary>,
    tags: HashMap<String, Ty>,
}

/// A storage-class specifier.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Class {
    #[default]
    None,
    Typedef,
    Static,
    Extern,
}

/// Storage-class specifiers and qualifiers.
#[derive(Clone, Copy, Debug, Default)]
struct Specs {
    class: Class,
    is_const: bool,
    is_volatile: bool,
}

impl Specs {
    fn typedef(self) -> bool {
        self.class == Class::Typedef
    }

    fn is_static(self) -> bool {
        self.class == Class::Static
    }

    fn is_extern(self) -> bool {
        self.class == Class::Extern
    }
}

/// A parsed declarator.
struct Declarator {
    name: Option<(String, Pos)>,
    ty: Ty,
    /// Whether what is declared is itself `const`.
    is_const: bool,
    /// For a pointer, whether the pointer itself is `volatile`.
    is_volatile: bool,
}

/// A parameter of a function declarator.
#[derive(Clone, Debug)]
struct Param {
    name: Option<(String, Pos)>,
    ty: Ty,
    is_const: bool,
}

/// Where an initializer goes: the type and place of an object, and its bits
/// if it is a bit-field.
#[derive(Clone, Debug)]
struct Spot {
    ty: Ty,
    offset: i64,
    bits: Option<Bits>,
}

impl Spot {
    /// The first bit, and the one after the last.
    fn extent(&self) -> (i64, i64) {
        let at = self.offset * 8;
        match self.bits {
            Some(b) => (
                at + i64::from(b.shift),
                at + i64::from(b.shift) + i64::from(b.width),
            ),
            None => (at, at + self.ty.size() * 8),
        }
    }
}

/// An array, structure or union that a braced list is filling, and the
/// number of the element or member that comes next.
#[derive(Debug)]
struct Level {
    ty: Ty,
    offset: i64,
    next: Option<i64>,
}

impl Level {
    fn new(ty: Ty, offset: i64) -> Self {
        let mut level = Self {
            ty,
            offset,
            next: None,
        };
        level.go_to(0);
        level
    }

    /// Makes `i` the next one, if there is such a one.
    fn go_to(&mut self, i: i64) {
        let some = match &*self.ty {
            Type::Array(_, n) => n.is_none_or(|n| i < n),
            // The last member may be an array without a length, which has no
            // initializer.
            _ => self.ty.struct_def().is_some_and(|d| {
                usize::try_from(i)
                    .ok()
                    .and_then(|i| d.members.get(i))
                    .is_some_and(|m| m.ty.is_complete())
            }),
        };
        self.next = some.then_some(i);
    }

    /// Goes on to the next one. Only one member of a union has a value.
    fn advance(&mut self) {
        if let Some(i) = self.next {
            if self.ty.struct_def().is_some_and(|d| d.is_union) {
                self.next = None;
            } else {
                self.go_to(i + 1);
            }
        }
    }

    /// The place of the next one.
    fn spot(&self) -> Option<Spot> {
        let i = self.next?;
        if let Type::Array(elem, _) = &*self.ty {
            return Some(Spot {
                ty: unqual(elem),
                offset: self.offset + i * elem.size(),
                bits: None,
            });
        }
        let m = self.ty.struct_def()?.members[usize::try_from(i).ok()?].clone();
        Some(Spot {
            ty: m.ty,
            offset: self.offset + m.offset,
            bits: m.bits,
        })
    }
}

/// What string literals hold.
enum Text {
    Octets(Vec<u8>),
    Wide(Vec<u32>),
}

/// Adds the characters of a string that is not wide to one that is. An octet
/// that is of no character stands for itself.
fn widen(octets: &[u8], wide: &mut Vec<u32>) {
    for part in octets.utf8_chunks() {
        wide.extend(part.valid().chars().map(u32::from));
        wide.extend(part.invalid().iter().map(|&o| u32::from(o)));
    }
}

/// The values that an initializer has given so far.
#[derive(Debug, Default)]
struct Items {
    list: Vec<InitItem>,
    /// The bit after the last one that has a value.
    end: i64,
    /// The member in use of each union, by its offset and type.
    unions: Vec<(i64, Ty, i64)>,
}

impl Items {
    /// Takes away the values inside `spot`, which is to have others
    /// (C11 §6.7.9p19).
    fn clear(&mut self, spot: &Spot) {
        let (from, to) = spot.extent();
        if from < self.end {
            self.list.retain(|i| {
                let (a, b) = i.spot().extent();
                a < from || b > to
            });
        }
    }

    /// Empties the object at `spot` for a braced list: what the list does not
    /// name is 0, also when a structure value gave it something else.
    fn empty(&mut self, spot: &Spot, pos: &Pos) {
        self.clear(spot);
        let (from, to) = spot.extent();
        let inside = |i: &InitItem| {
            let (a, b) = i.spot().extent();
            a <= from && b >= to
        };
        if from < self.end && self.list.iter().any(inside) {
            for i in 0..spot.ty.size() {
                let ty = basic::tryte();
                let place = Spot {
                    ty: ty.clone(),
                    offset: spot.offset + i,
                    bits: None,
                };
                self.put(&place, Expr::new(ExprKind::Int(0), ty, pos.clone()));
            }
        }
    }

    fn put(&mut self, spot: &Spot, value: Expr) {
        self.clear(spot);
        self.end = self.end.max(spot.extent().1);
        self.list.push(InitItem {
            offset: spot.offset,
            bits: spot.bits,
            value,
        });
    }

    /// Notes that member `i` of the union at `offset` gets a value: those of
    /// another member go away.
    fn choose(&mut self, ty: &Ty, offset: i64, i: i64) {
        let old = self
            .unions
            .iter_mut()
            .find(|(o, t, _)| *o == offset && same(t, ty));
        match old {
            Some((_, _, member)) if *member == i => {}
            Some((_, _, member)) => {
                *member = i;
                self.clear(&Spot {
                    ty: ty.clone(),
                    offset,
                    bits: None,
                });
            }
            None => self.unions.push((offset, ty.clone(), i)),
        }
    }
}

impl InitItem {
    fn spot(&self) -> Spot {
        Spot {
            ty: self.value.ty.clone(),
            offset: self.offset,
            bits: self.bits,
        }
    }
}

/// The state of a `switch` being parsed.
#[derive(Debug)]
struct SwitchCtx {
    ty: Ty,
    cases: Vec<(i128, usize)>,
    default: Option<usize>,
    next: usize,
}

/// The state of the function being parsed.
#[derive(Debug)]
struct FnCtx {
    locals: Vec<Rc<Var>>,
    ret: Ty,
    variadic: bool,
    labels: HashSet<String>,
    gotos: Vec<(String, Pos)>,
    switches: Vec<SwitchCtx>,
    loops: usize,
    breakable: usize,
    last_param: Option<String>,
}

/// The parser. Its fields are shared with [`crate::sema`].
#[derive(Debug)]
pub struct Parser {
    toks: Vec<Token>,
    at: usize,
    scopes: Vec<Scope>,
    pub(crate) unit: Unit,
    pub(crate) warnings: Vec<Diagnostic>,
    func: Option<FnCtx>,
    /// The parameters of the last function declarator read.
    last_params: Option<Vec<Param>>,
    statics: usize,
    literals: usize,
    /// Index in `unit.globals` of each object defined at file scope.
    defined: HashMap<String, usize>,
    /// Whether each global object has an explicit initializer.
    initialized: HashSet<String>,
    defined_funcs: HashSet<String>,
    eof: Pos,
}

/// Parses a preprocessed translation unit.
///
/// # Errors
///
/// Returns the first syntax or semantic error.
pub fn parse(toks: Vec<Token>, file: &str) -> Result<(Unit, Vec<Diagnostic>)> {
    let toks = without_attributes(toks)?;
    let eof = toks.last().map_or_else(
        || Pos {
            file: file.into(),
            line: 1,
            col: 1,
        },
        |t| t.pos.clone(),
    );
    let mut p = Parser {
        toks,
        at: 0,
        scopes: vec![Scope::default()],
        unit: Unit::default(),
        warnings: Vec::new(),
        func: None,
        last_params: None,
        statics: 0,
        literals: 0,
        defined: HashMap::new(),
        initialized: HashSet::new(),
        defined_funcs: HashSet::new(),
        eof,
    };
    // `__builtin_va_list` is a typedef for a pointer to argument words (spec §11.7).
    p.scopes[0].names.insert(
        "__builtin_va_list".into(),
        Ordinary::Typedef(basic::ptr(basic::tword())),
    );
    while p.at < p.toks.len() {
        p.external()?;
    }
    Ok((p.unit, p.warnings))
}

/// The assignment operators and the operation each one applies.
const ASSIGN_OPS: &[(&str, Option<BinOp>)] = &[
    ("=", None),
    ("+=", Some(BinOp::Add)),
    ("-=", Some(BinOp::Sub)),
    ("*=", Some(BinOp::Mul)),
    ("/=", Some(BinOp::Div)),
    ("%=", Some(BinOp::Rem)),
    ("<<=", Some(BinOp::Shl)),
    (">>=", Some(BinOp::Shr)),
    ("&=", Some(BinOp::And)),
    ("|=", Some(BinOp::Or)),
    ("^=", Some(BinOp::Xor)),
];

const TYPE_WORDS: &[&str] = &[
    "void",
    "_Bool",
    "char",
    "short",
    "int",
    "long",
    "signed",
    "unsigned",
    "struct",
    "union",
    "enum",
    "const",
    "volatile",
    "restrict",
    "typedef",
    "static",
    "extern",
    "inline",
    "_Noreturn",
    "auto",
    "register",
    "__trit",
    "__tryte",
    "__tword",
    "__tfloat",
    "__tdouble",
    "float",
    "double",
    "_Alignas",
];

impl Parser {
    // ----- tokens -----

    fn peek(&self) -> Option<&Token> {
        self.toks.get(self.at)
    }

    fn pos(&self) -> Pos {
        self.peek()
            .map_or_else(|| self.eof.clone(), |t| t.pos.clone())
    }

    fn is(&self, p: &str) -> bool {
        self.peek().is_some_and(|t| t.is(p) || t.ident() == Some(p))
    }

    fn is_at(&self, k: usize, p: &str) -> bool {
        self.toks
            .get(self.at + k)
            .is_some_and(|t| t.is(p) || t.ident() == Some(p))
    }

    fn eat(&mut self, p: &str) -> bool {
        if self.is(p) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, p: &str) -> Result<()> {
        if self.eat(p) {
            Ok(())
        } else {
            Err(self.unexpected(&format!("'{p}'")))
        }
    }

    fn unexpected(&self, wanted: &str) -> Diagnostic {
        match self.peek() {
            Some(t) => Diagnostic::error(
                &t.pos,
                format!("expected {wanted}, found '{}'", t.spelling()),
            ),
            None => Diagnostic::error(&self.eof, format!("expected {wanted} at end of file")),
        }
    }

    fn ident(&mut self) -> Result<(String, Pos)> {
        match self.peek() {
            Some(t) if t.ident().is_some_and(|s| !is_keyword(s)) => {
                let r = (t.ident().expect("checked").to_string(), t.pos.clone());
                self.at += 1;
                Ok(r)
            }
            _ => Err(self.unexpected("an identifier")),
        }
    }

    // ----- scopes -----

    fn enter(&mut self) {
        self.scopes.push(Scope::default());
    }

    fn leave(&mut self) {
        self.scopes.pop();
    }

    fn lookup(&self, name: &str) -> Option<&Ordinary> {
        self.scopes.iter().rev().find_map(|s| s.names.get(name))
    }

    fn lookup_tag(&self, name: &str) -> Option<&Ty> {
        self.scopes.iter().rev().find_map(|s| s.tags.get(name))
    }

    fn declare(&mut self, name: &str, o: Ordinary, pos: &Pos) -> Result<()> {
        let scope = self.scopes.last_mut().expect("a scope");
        if let Some(old) = scope.names.get(name) {
            let ok = match (old, &o) {
                (Ordinary::Typedef(a), Ordinary::Typedef(b)) => same(a, b),
                (Ordinary::Var(a), Ordinary::Var(b)) => {
                    matches!(a.storage, Storage::Global(_)) && same(&a.ty, &b.ty)
                }
                _ => false,
            };
            if !ok {
                return Err(Diagnostic::error(
                    pos,
                    format!("{name} redeclared differently"),
                ));
            }
        }
        scope.names.insert(name.to_string(), o);
        Ok(())
    }

    fn is_typename(&self, k: usize) -> bool {
        let Some(t) = self.toks.get(self.at + k) else {
            return false;
        };
        let Some(id) = t.ident() else {
            return false;
        };
        TYPE_WORDS.contains(&id) || matches!(self.lookup(id), Some(Ordinary::Typedef(_)))
    }

    // ----- declarations -----

    fn external(&mut self) -> Result<()> {
        if self.eat(";") {
            return Ok(());
        }
        if self.is("_Static_assert") {
            return self.static_assert();
        }
        let pos = self.pos();
        let (base, specs) = self.specifiers()?;
        if self.eat(";") {
            return Ok(());
        }
        let mut first = true;
        loop {
            let d = self.declarator(base.clone(), specs.is_const)?;
            let params = self.last_params.take();
            let Some((name, npos)) = d.name.clone() else {
                return Err(Diagnostic::error(&pos, "a declaration needs a name"));
            };
            if specs.typedef() {
                self.declare(&name, Ordinary::Typedef(qualify(&d.ty, d.is_const)), &npos)?;
            } else if d.ty.func().is_some() {
                if first && self.is("{") {
                    return self.function(&name, &npos, &d.ty, params, specs);
                }
                self.declare_global(&name, &npos, &d.ty, d.is_const)?;
            } else {
                self.global_object(&name, &npos, d.ty, d.is_const, specs)?;
            }
            first = false;
            if !self.eat(",") {
                break;
            }
        }
        self.expect(";")
    }

    fn static_assert(&mut self) -> Result<()> {
        let pos = self.pos();
        self.expect("_Static_assert")?;
        self.expect("(")?;
        let e = self.conditional()?;
        let v = Self::const_int(&e)?;
        self.expect(",")?;
        let msg = match self.peek().map(|t| t.kind.clone()) {
            Some(Kind::Str(s)) => {
                self.at += 1;
                String::from_utf8_lossy(&s).into_owned()
            }
            _ => return Err(self.unexpected("a string")),
        };
        self.expect(")")?;
        self.expect(";")?;
        if v == 0 {
            return Err(Diagnostic::error(
                &pos,
                format!("static assertion failed: {msg}"),
            ));
        }
        Ok(())
    }

    fn check_symbol(name: &str, pos: &Pos) -> Result<()> {
        if tas::syntax::register(name).is_some() {
            return Err(Diagnostic::error(
                pos,
                format!("{name} cannot name a symbol: it is spelled like a register (spec §10.2)"),
            ));
        }
        Ok(())
    }

    fn declare_global(
        &mut self,
        name: &str,
        pos: &Pos,
        ty: &Ty,
        is_const: bool,
    ) -> Result<Rc<Var>> {
        Self::check_symbol(name, pos)?;
        if let Some(Ordinary::Var(v)) = self.scopes[0].names.get(name) {
            if !same(&v.ty, ty) {
                return Err(Diagnostic::error(
                    pos,
                    format!("{name} redeclared with type {ty}"),
                ));
            }
            if v.ty.is_complete() || !ty.is_complete() {
                return Ok(v.clone());
            }
        }
        let v = Rc::new(Var {
            name: name.to_string(),
            ty: ty.clone(),
            storage: Storage::Global(name.to_string()),
            is_const,
            addr_taken: false.into(),
        });
        self.scopes[0]
            .names
            .insert(name.to_string(), Ordinary::Var(v.clone()));
        if self.scopes.len() > 1 {
            self.scopes
                .last_mut()
                .expect("a scope")
                .names
                .insert(name.to_string(), Ordinary::Var(v.clone()));
        }
        Ok(v)
    }

    fn global_object(
        &mut self,
        name: &str,
        pos: &Pos,
        ty: Ty,
        is_const: bool,
        specs: Specs,
    ) -> Result<()> {
        let has_init = self.is("=");
        let mut ty = ty;
        let mut init = None;
        if has_init {
            self.at += 1;
            // The name may be in its own initializer (C11 §6.2.1p7).
            self.declare_global(name, pos, &ty, is_const)?;
            let (items, t) = self.initializer(&ty)?;
            ty = t;
            init = Some(self.static_init(&items)?);
        }
        let v = self.declare_global(name, pos, &ty, is_const)?;
        if specs.is_extern() && !has_init {
            return Ok(());
        }
        if !ty.is_complete() {
            // An incomplete array is completed with one element (C11 §6.9.2p2).
            if let Type::Array(e, None) = &*ty {
                ty = basic::array(e.clone(), Some(1));
            } else {
                return Err(Diagnostic::error(
                    pos,
                    format!("{name} has incomplete type {ty}"),
                ));
            }
        }
        let _ = v;
        if has_init && !self.initialized.insert(name.to_string()) {
            return Err(Diagnostic::error(
                pos,
                format!("{name} is initialized twice"),
            ));
        }
        let def = GlobalDef {
            label: name.to_string(),
            is_const: is_const || ty.is_const(),
            ty,
            init,
            is_static: specs.is_static(),
        };
        if let Some(&i) = self.defined.get(name) {
            if has_init {
                self.unit.globals[i] = def;
            }
        } else {
            self.defined
                .insert(name.to_string(), self.unit.globals.len());
            self.unit.globals.push(def);
        }
        Ok(())
    }

    fn static_init(&self, items: &[InitItem]) -> Result<Vec<(i64, Ty, Const)>> {
        let mut out = Vec::new();
        // Bit-fields share octets: these gather what each octet holds.
        let mut octets: BTreeMap<i64, u8> = BTreeMap::new();
        // Where the last structure given by a literal is.
        let mut literal = (0, 0);
        for it in items {
            let (ty, pos) = (&it.value.ty, &it.value.pos);
            let (from, to) = it.spot().extent();
            if from < literal.1 && to > literal.0 {
                return Err(Diagnostic::error(
                    pos,
                    "a static object cannot change part of a structure value",
                ));
            }
            if ty.is_struct() {
                // Only a literal, as in GNU C: its values are ours.
                let values = match &it.value.kind {
                    ExprKind::Compound(_, init) => self.static_init(&init.items)?,
                    ExprKind::Var(v) if v.name.starts_with("__C") => {
                        let literal = self.unit.globals.iter().find(|g| g.label == v.name);
                        literal.and_then(|g| g.init.clone()).unwrap_or_default()
                    }
                    _ => {
                        return Err(Diagnostic::error(
                            pos,
                            "a structure value cannot initialize a static object",
                        ));
                    }
                };
                literal = (from, to);
                out.extend(values.into_iter().map(|(o, t, c)| (it.offset + o, t, c)));
                continue;
            }
            let value = const_value(&it.value);
            match (value, it.bits) {
                (Some(c), None) => out.push((it.offset, ty.clone(), c)),
                (Some(Const::Int(v)), Some(bits)) => {
                    for k in 0..i64::from(bits.width) {
                        let at = i64::from(bits.shift) + k;
                        let bit = u8::try_from(v >> k & 1).expect("a bit");
                        *octets.entry(it.offset + at / 8).or_default() |= bit << (at % 8);
                    }
                }
                _ => {
                    return Err(Diagnostic::error(
                        pos,
                        "a static initializer must be a constant",
                    ));
                }
            }
        }
        for (offset, v) in octets {
            out.push((offset, basic::uchar(), Const::Int(v.into())));
        }
        Ok(out)
    }

    fn function(
        &mut self,
        name: &str,
        pos: &Pos,
        ty: &Ty,
        params: Option<Vec<Param>>,
        specs: Specs,
    ) -> Result<()> {
        let v = self.declare_global(name, pos, ty, false)?;
        let _ = v;
        if !self.defined_funcs.insert(name.to_string()) {
            return Err(Diagnostic::error(pos, format!("{name} is defined twice")));
        }
        let ft = ty.func().expect("a function type");
        if !ft.ret.is_void() && !ft.ret.is_complete() {
            return Err(Diagnostic::error(
                pos,
                format!("{name} returns incomplete {}", ft.ret),
            ));
        }
        self.func = Some(FnCtx {
            locals: Vec::new(),
            ret: ft.ret.clone(),
            variadic: ft.variadic,
            labels: HashSet::new(),
            gotos: Vec::new(),
            switches: Vec::new(),
            loops: 0,
            breakable: 0,
            last_param: None,
        });
        self.enter();
        let mut vars = Vec::new();
        for p in params.unwrap_or_default() {
            let Some((param_name, param_pos)) = p.name else {
                return Err(Diagnostic::error(
                    pos,
                    "a parameter of a function definition needs a name",
                ));
            };
            if !p.ty.is_complete() {
                return Err(Diagnostic::error(
                    &param_pos,
                    format!("parameter {param_name} has incomplete type"),
                ));
            }
            let var = self.local(&param_name, &param_pos, p.ty, p.is_const)?;
            vars.push(var);
            self.func.as_mut().expect("in a function").last_param = Some(param_name);
        }
        let body = self.compound_body()?;
        self.leave();
        let ctx = self.func.take().expect("in a function");
        for (label, gpos) in &ctx.gotos {
            if !ctx.labels.contains(label) {
                return Err(Diagnostic::error(
                    gpos,
                    format!("label {label} is not defined"),
                ));
            }
        }
        self.unit.funcs.push(FuncDef {
            label: name.to_string(),
            ty: ty.clone(),
            params: vars,
            locals: ctx.locals,
            body,
            is_static: specs.is_static(),
            pos: pos.clone(),
        });
        Ok(())
    }

    fn local(&mut self, name: &str, pos: &Pos, ty: Ty, is_const: bool) -> Result<Rc<Var>> {
        let f = self.func.as_mut().expect("in a function");
        let v = Rc::new(Var {
            name: name.to_string(),
            ty,
            storage: Storage::Local(f.locals.len()),
            is_const,
            addr_taken: false.into(),
        });
        f.locals.push(v.clone());
        if self
            .scopes
            .last()
            .expect("a scope")
            .names
            .contains_key(name)
        {
            return Err(Diagnostic::error(
                pos,
                format!("{name} is declared twice in this scope"),
            ));
        }
        self.declare(name, Ordinary::Var(v.clone()), pos)?;
        Ok(v)
    }

    /// Declaration specifiers: the base type and the storage class.
    #[allow(clippy::too_many_lines)]
    fn specifiers(&mut self) -> Result<(Ty, Specs)> {
        let pos = self.pos();
        let mut specs = Specs::default();
        let mut counts: HashMap<&'static str, u32> = HashMap::new();
        let mut named: Option<Ty> = None;
        while let Some(id) = self.peek().and_then(Token::ident).map(str::to_string) {
            let Some(&word) = TYPE_WORDS.iter().find(|w| **w == id) else {
                if named.is_none() && counts.is_empty() {
                    if let Some(Ordinary::Typedef(t)) = self.lookup(&id) {
                        specs.is_const |= matches!(**t, Type::Const(_));
                        named = Some(unqual(t));
                        self.at += 1;
                        continue;
                    }
                }
                break;
            };
            let wpos = self.pos();
            self.at += 1;
            match word {
                "typedef" | "static" | "extern" => {
                    let class = match word {
                        "typedef" => Class::Typedef,
                        "static" => Class::Static,
                        _ => Class::Extern,
                    };
                    if specs.class != Class::None && specs.class != class {
                        return Err(Diagnostic::error(&wpos, "more than one storage class"));
                    }
                    specs.class = class;
                }
                "const" => specs.is_const = true,
                "volatile" => specs.is_volatile = true,
                "restrict" | "inline" | "_Noreturn" | "auto" | "register" => {}
                "struct" | "union" | "enum" => {
                    if named.is_some() || !counts.is_empty() {
                        return Err(Diagnostic::error(&wpos, "too many type specifiers"));
                    }
                    named = Some(match word {
                        "enum" => self.enum_spec()?,
                        w => self.struct_spec(w == "union")?,
                    });
                }
                "_Alignas" => {
                    return Err(Diagnostic::error(
                        &wpos,
                        "_Alignas is not supported by this version of tricc",
                    ));
                }
                w => {
                    if named.is_some() {
                        return Err(Diagnostic::error(&wpos, "too many type specifiers"));
                    }
                    *counts.entry(w).or_default() += 1;
                }
            }
        }
        if let Some(t) = named {
            return Ok((t, specs));
        }
        let c = |w: &str| counts.get(w).copied().unwrap_or(0);
        let total: u32 = counts.values().sum();
        let signed = c("signed") > 0;
        let unsigned = c("unsigned") > 0;
        let bad = || Diagnostic::error(&pos, "invalid combination of type specifiers");
        if signed && unsigned || c("signed") > 1 || c("unsigned") > 1 {
            return Err(bad());
        }
        let sign_words = c("signed") + c("unsigned");
        let ty = if total == 0 {
            if specs.typedef() || specs.is_static() || specs.is_extern() || specs.is_const {
                self.warnings
                    .push(Diagnostic::warning(&pos, "type defaults to int"));
                basic::int()
            } else {
                return Err(self.unexpected("a declaration"));
            }
        } else if c("void") == 1 && total == 1 {
            basic::void()
        } else if c("_Bool") == 1 && total == 1 {
            basic::bool_()
        } else if c("float") == 1 && total == 1 {
            basic::float()
        } else if c("double") == 1 && total == 1 + c("long") && c("long") <= 1 {
            // `long double` is a double too (spec §11.1).
            basic::double()
        } else if c("__trit") == 1 && total == 1 {
            basic::trit()
        } else if c("__tryte") == 1 && total == 1 {
            basic::tryte()
        } else if c("__tword") == 1 && total == 1 {
            basic::tword()
        } else if c("__tfloat") == 1 && total == 1 {
            basic::tfloat()
        } else if c("__tdouble") == 1 && total == 1 {
            basic::tdouble()
        } else if c("char") == 1 && total == 1 + sign_words {
            if signed {
                basic::schar()
            } else if unsigned {
                basic::uchar()
            } else {
                basic::char_()
            }
        } else if c("short") == 1 && total == 1 + sign_words + c("int") && c("int") <= 1 {
            if unsigned {
                basic::ushort()
            } else {
                basic::short()
            }
        } else if c("long") == 1 && total == 1 + sign_words + c("int") && c("int") <= 1 {
            if unsigned {
                basic::ulong()
            } else {
                basic::long()
            }
        } else if c("long") == 2 && total == 2 + sign_words + c("int") && c("int") <= 1 {
            if unsigned {
                basic::ullong()
            } else {
                basic::llong()
            }
        } else if c("int") <= 1 && total == sign_words + c("int") {
            if unsigned {
                basic::uint()
            } else {
                basic::int()
            }
        } else {
            return Err(bad());
        };
        Ok((ty, specs))
    }

    /// A structure or union specifier, after its keyword (C11 §6.7.2.1).
    fn struct_spec(&mut self, is_union: bool) -> Result<Ty> {
        let word = if is_union { "union" } else { "struct" };
        let tag = if self
            .peek()
            .and_then(Token::ident)
            .is_some_and(|s| !is_keyword(s))
        {
            Some(self.ident()?)
        } else {
            None
        };
        let is_ours = |t: &Ty| matches!(&**t, Type::Struct(s) if s.is_union == is_union);
        if !self.is("{") {
            let Some((tag, tpos)) = tag else {
                return Err(self.unexpected("a tag or '{'"));
            };
            // `struct tag;` alone declares a tag of this scope (§6.7.2.3p7).
            let known = if self.is(";") {
                self.scopes.last().expect("a scope").tags.get(&tag)
            } else {
                self.lookup_tag(&tag)
            };
            if let Some(t) = known {
                if !is_ours(t) {
                    return Err(Diagnostic::error(
                        &tpos,
                        format!("{tag} is not the tag of a {word}"),
                    ));
                }
                return Ok(t.clone());
            }
            let t = new_struct(Some(tag.clone()), is_union);
            self.scopes
                .last_mut()
                .expect("a scope")
                .tags
                .insert(tag, t.clone());
            return Ok(t);
        }
        self.at += 1;
        // Reuse a forward declaration in this scope, or make a new type.
        let ty = match &tag {
            Some((name, tpos)) => match self.scopes.last().expect("a scope").tags.get(name) {
                Some(t) if is_ours(t) && !t.is_complete() => t.clone(),
                Some(_) => return Err(Diagnostic::error(tpos, format!("{word} {name} redefined"))),
                None => {
                    let t = new_struct(Some(name.clone()), is_union);
                    self.scopes
                        .last_mut()
                        .expect("a scope")
                        .tags
                        .insert(name.clone(), t.clone());
                    t
                }
            },
            None => new_struct(None, is_union),
        };
        let mut members: Vec<MemberDecl> = Vec::new();
        while !self.eat("}") {
            if self.is("_Static_assert") {
                self.static_assert()?;
                continue;
            }
            self.member_decl(&mut members, is_union)?;
        }
        let def = layout(members, is_union);
        if def.members.is_empty() {
            return Err(Diagnostic::error(
                &self.pos(),
                format!("a {word} needs at least one member"),
            ));
        }
        let mut names = HashSet::new();
        member_names(&def.members, &mut names)
            .map_err(|name| Diagnostic::error(&self.pos(), format!("duplicate member {name}")))?;
        let Type::Struct(s) = &*ty else {
            unreachable!()
        };
        *s.def.borrow_mut() = Some(def);
        Ok(ty)
    }

    /// One declaration inside a structure or union.
    fn member_decl(&mut self, members: &mut Vec<MemberDecl>, is_union: bool) -> Result<()> {
        let (base, specs) = self.specifiers()?;
        if specs.typedef() || specs.is_static() || specs.is_extern() {
            return Err(self.unexpected("a member declaration"));
        }
        // An anonymous structure or union: its members are ours (§6.7.2.1p13).
        if self.is(";") && matches!(&*base, Type::Struct(s) if s.tag.is_none()) {
            self.at += 1;
            members.push(MemberDecl {
                name: String::new(),
                ty: base,
                is_const: specs.is_const,
                width: None,
            });
            return Ok(());
        }
        loop {
            let mpos = self.pos();
            let d = self.declarator(base.clone(), specs.is_const)?;
            let width = if self.eat(":") {
                Some(self.bit_width(&d, &mpos)?)
            } else {
                None
            };
            let name = match d.name {
                Some((name, _)) => name,
                None if width.is_some() => String::new(),
                None => return Err(Diagnostic::error(&mpos, "a member needs a name")),
            };
            // An array without a length, of any number of elements: the last
            // member, and not the only one (§6.7.2.1p18).
            let flexible = matches!(&*d.ty, Type::Array(_, None))
                && !is_union
                && !members.is_empty()
                && self.is(";")
                && self.is_at(1, "}");
            if !d.ty.is_complete() && !flexible || d.ty.func().is_some() {
                return Err(Diagnostic::error(
                    &mpos,
                    format!("member {name} has incomplete type {}", d.ty),
                ));
            }
            members.push(MemberDecl {
                name,
                ty: d.ty,
                is_const: d.is_const,
                width,
            });
            if !self.eat(",") {
                break;
            }
        }
        self.expect(";")
    }

    /// The width of a bit-field, after its colon.
    fn bit_width(&mut self, d: &Declarator, pos: &Pos) -> Result<u8> {
        let e = self.conditional()?;
        let n = Self::const_int(&e)?;
        if !d.ty.is_binary() {
            return Err(Diagnostic::error(
                pos,
                format!("a bit-field needs a binary integer type, not {}", d.ty),
            ));
        }
        if n < 0 || n > d.ty.bits().into() || n == 0 && d.name.is_some() {
            return Err(Diagnostic::error(
                pos,
                format!("a bit-field of {n} bits in {}", d.ty),
            ));
        }
        Ok(u8::try_from(n).expect("at most 64"))
    }

    fn enum_spec(&mut self) -> Result<Ty> {
        let tag = if self
            .peek()
            .and_then(Token::ident)
            .is_some_and(|s| !is_keyword(s))
        {
            Some(self.ident()?)
        } else {
            None
        };
        if !self.is("{") {
            let Some((tag, tpos)) = tag else {
                return Err(self.unexpected("an enumeration tag or '{'"));
            };
            return match self.lookup_tag(&tag) {
                Some(t) if matches!(**t, Type::Int) => Ok(t.clone()),
                Some(_) => Err(Diagnostic::error(
                    &tpos,
                    format!("{tag} is not an enumeration tag"),
                )),
                None => Err(Diagnostic::error(
                    &tpos,
                    format!("unknown enumeration {tag}"),
                )),
            };
        }
        self.at += 1;
        let mut next: i128 = 0;
        loop {
            let (name, npos) = self.ident()?;
            if self.eat("=") {
                let e = self.conditional()?;
                next = Self::const_int(&e)?;
            }
            if next < i128::from(i32::MIN) || next > i128::from(i32::MAX) {
                return Err(Diagnostic::error(
                    &npos,
                    format!("{name} = {next} does not fit int"),
                ));
            }
            self.declare(&name, Ordinary::EnumConst(next), &npos)?;
            next += 1;
            if !self.eat(",") || self.is("}") {
                break;
            }
        }
        self.expect("}")?;
        let ty = basic::int();
        if let Some((tag, _)) = tag {
            self.scopes
                .last_mut()
                .expect("a scope")
                .tags
                .insert(tag, ty.clone());
        }
        Ok(ty)
    }

    /// The qualifiers of a pointer: whether `const` and `volatile` are there.
    fn qualifiers(&mut self) -> (bool, bool) {
        let (mut is_const, mut is_volatile) = (false, false);
        loop {
            if self.eat("volatile") {
                is_volatile = true;
            } else if self.eat("const") {
                is_const = true;
            } else if !self.eat("restrict") {
                return (is_const, is_volatile);
            }
        }
    }

    /// A declarator, possibly abstract (C11 §6.7.6), of the type `ty`, which
    /// is `const` or not.
    fn declarator(&mut self, mut ty: Ty, mut is_const: bool) -> Result<Declarator> {
        let mut is_volatile = false;
        while self.eat("*") {
            ty = basic::ptr(qualify(&ty, is_const));
            (is_const, is_volatile) = self.qualifiers();
        }
        let nested = self.is("(")
            && (self.is_at(1, "*")
                || self.is_at(1, "(")
                || self
                    .toks
                    .get(self.at + 1)
                    .and_then(Token::ident)
                    .is_some_and(|s| {
                        !is_keyword(s) && !matches!(self.lookup(s), Some(Ordinary::Typedef(_)))
                    }));
        if nested {
            let start = self.at;
            self.skip_parens()?;
            let ty = self.suffix(ty, is_const)?;
            let is_const = is_const && ty.func().is_none();
            let end = self.at;
            let saved = self.last_params.take();
            self.at = start + 1;
            let d = self.declarator(ty, is_const)?;
            self.expect(")")?;
            self.at = end;
            if self.last_params.is_none() {
                self.last_params = saved;
            }
            return Ok(d);
        }
        let name = match self.peek() {
            Some(t) if t.ident().is_some_and(|s| !is_keyword(s)) => Some(self.ident()?),
            _ => None,
        };
        let ty = self.suffix(ty, is_const)?;
        Ok(Declarator {
            name,
            is_const: is_const && ty.func().is_none(),
            ty,
            is_volatile,
        })
    }

    fn skip_parens(&mut self) -> Result<()> {
        let mut depth = 0;
        loop {
            if self.at >= self.toks.len() {
                return Err(self.unexpected("')'"));
            }
            if self.is("(") {
                depth += 1;
            } else if self.is(")") {
                depth -= 1;
                if depth == 0 {
                    self.at += 1;
                    return Ok(());
                }
            }
            self.at += 1;
        }
    }

    /// Array and function suffixes of a declarator.
    fn suffix(&mut self, ty: Ty, is_const: bool) -> Result<Ty> {
        if self.eat("[") {
            self.qualifiers();
            let pos = self.pos();
            let len = if self.eat("]") {
                None
            } else {
                let e = self.conditional()?;
                let n = Self::const_int(&e)?;
                self.expect("]")?;
                if n < 0 {
                    return Err(Diagnostic::error(
                        &pos,
                        "an array length must not be negative",
                    ));
                }
                Some(i64::try_from(n).map_err(|_| Diagnostic::error(&pos, "array too large"))?)
            };
            let elem = self.suffix(ty, is_const)?;
            if !elem.is_complete() || elem.func().is_some() {
                return Err(Diagnostic::error(
                    &pos,
                    format!("array of incomplete type {elem}"),
                ));
            }
            return Ok(basic::array(qualify(&elem, is_const), len));
        }
        if self.eat("(") {
            let pos = self.pos();
            let mut params = Vec::new();
            let mut variadic = false;
            let proto;
            if self.eat(")") {
                proto = false;
            } else if self.is("void") && self.is_at(1, ")") {
                self.at += 2;
                proto = true;
            } else {
                proto = true;
                loop {
                    if self.eat("...") {
                        variadic = true;
                        break;
                    }
                    let (base, specs) = self.specifiers()?;
                    let d = self.declarator(base, specs.is_const)?;
                    let ty = match &*d.ty {
                        Type::Array(e, _) => basic::ptr(e.clone()),
                        Type::Func(_) => basic::ptr(d.ty.clone()),
                        _ => d.ty.clone(),
                    };
                    if ty.is_void() {
                        return Err(Diagnostic::error(&pos, "a parameter cannot have type void"));
                    }
                    params.push(Param {
                        name: d.name,
                        is_const: d.is_const && same(&d.ty, &ty),
                        ty,
                    });
                    if !self.eat(",") {
                        break;
                    }
                }
                self.expect(")")?;
            }
            if ty.func().is_some() || matches!(&*ty, Type::Array(..)) {
                return Err(Diagnostic::error(
                    &pos,
                    "a function cannot return a function or an array",
                ));
            }
            let ft = FuncType {
                ret: ty,
                params: params.iter().map(|p| p.ty.clone()).collect(),
                variadic,
                proto,
            };
            self.last_params = Some(params);
            return Ok(Rc::new(Type::Func(ft)));
        }
        Ok(ty)
    }

    /// A type name, as in casts and `sizeof` (C11 §6.7.7).
    fn type_name(&mut self) -> Result<Declarator> {
        let (base, specs) = self.specifiers()?;
        if specs.typedef() || specs.is_static() || specs.is_extern() {
            return Err(self.unexpected("a type name"));
        }
        let saved = self.last_params.take();
        let d = self.declarator(base, specs.is_const)?;
        self.last_params = saved;
        if let Some((n, p)) = &d.name {
            return Err(Diagnostic::error(
                p,
                format!("unexpected name {n} in a type name"),
            ));
        }
        Ok(d)
    }

    /// An initializer for an object of type `ty`: the items to store, and
    /// the type completed if it was an array of unknown length
    /// (C11 §6.7.9).
    fn initializer(&mut self, ty: &Ty) -> Result<(Vec<InitItem>, Ty)> {
        let mut items = Items::default();
        let spot = Spot {
            ty: unqual(ty),
            offset: 0,
            bits: None,
        };
        let count = if self.is("{") || self.starts_string(&spot.ty) {
            self.init_object(&spot, &mut items)?
        } else if matches!(*spot.ty, Type::Array(..)) {
            return Err(self.unexpected("'{' to initialize an array"));
        } else {
            let e = self.assign()?;
            let e = self.assign_convert(e, &spot.ty, "initialization")?;
            items.put(&spot, e);
            1
        };
        let ty = match &**ty {
            Type::Array(e, None) => basic::array(e.clone(), Some(count)),
            _ => ty.clone(),
        };
        Ok((items.list, ty))
    }

    /// Whether a string literal comes next, and initializes an object of type
    /// `ty`: an array of characters, or of wide ones.
    fn starts_string(&self, ty: &Type) -> bool {
        let Type::Array(e, _) = ty else {
            return false;
        };
        match self.peek().map(|t| &t.kind) {
            Some(Kind::Str(_)) => matches!(e.plain(), Type::Char | Type::SChar | Type::UChar),
            Some(Kind::Wide(_)) => matches!(e.plain(), Type::Int),
            _ => false,
        }
    }

    /// Reads a braced list, or a string, for the object at `spot`. For an
    /// array, returns the number of elements that it gives.
    fn init_object(&mut self, spot: &Spot, items: &mut Items) -> Result<i64> {
        items.empty(spot, &self.pos());
        if self.starts_string(&spot.ty) {
            return self.init_string(spot, items);
        }
        if !spot.ty.is_struct() && !matches!(*spot.ty, Type::Array(..)) {
            self.expect("{")?;
            let e = self.assign()?;
            let e = self.assign_convert(e, &spot.ty, "initialization")?;
            items.put(spot, e);
            self.eat(",");
            self.expect("}")?;
            return Ok(1);
        }
        self.expect("{")?;
        if self.starts_string(&spot.ty) {
            let n = self.init_string(spot, items)?;
            self.eat(",");
            self.expect("}")?;
            return Ok(n);
        }
        // From the object of the braces to the one that holds the next value.
        let mut path = vec![Level::new(spot.ty.clone(), spot.offset)];
        let mut count = 0;
        while !self.is("}") {
            if self.is(".") || self.is("[") {
                path.truncate(1);
                self.designators(&mut path)?;
            }
            while path.last().is_some_and(|l| l.next.is_none()) {
                path.pop();
                match path.last_mut() {
                    Some(outer) => outer.advance(),
                    None => {
                        return Err(Diagnostic::error(&self.pos(), "too many initializers"));
                    }
                }
            }
            self.init_item(&mut path, items)?;
            count = count.max(path[0].next.map_or(0, |i| i + 1));
            path.last_mut().expect("a level").advance();
            if !self.eat(",") {
                break;
            }
        }
        self.expect("}")?;
        Ok(count)
    }

    /// The designators before a value, `.name` and `[index]`, and their `=`:
    /// leaves in `path` the way to the object they name.
    fn designators(&mut self, path: &mut Vec<Level>) -> Result<()> {
        loop {
            let pos = self.pos();
            let level = path.last_mut().expect("a level");
            if self.eat("[") {
                let e = self.conditional()?;
                let i = Self::const_int(&e)?;
                self.expect("]")?;
                if !matches!(*level.ty, Type::Array(..)) {
                    return Err(Diagnostic::error(
                        &pos,
                        format!("an index into {}, which is not an array", level.ty),
                    ));
                }
                level.next = None;
                if let Ok(i @ 0..) = i64::try_from(i) {
                    level.go_to(i);
                }
                if level.next.is_none() {
                    return Err(Diagnostic::error(
                        &pos,
                        format!("index {i} is outside {}", level.ty),
                    ));
                }
            } else {
                self.expect(".")?;
                let (name, npos) = self.ident()?;
                Self::go_to_member(path, &name, &npos)?;
            }
            if self.eat("=") {
                return Ok(());
            }
            let spot = path.last().and_then(Level::spot).expect("just found");
            path.push(Level::new(spot.ty, spot.offset));
        }
    }

    /// Makes the member `name` the next one of the last level of `path`,
    /// going into anonymous members that have it.
    fn go_to_member(path: &mut Vec<Level>, name: &str, pos: &Pos) -> Result<()> {
        loop {
            let level = path.last_mut().expect("a level");
            let def = level.ty.struct_def();
            let found = def.as_ref().and_then(|d| {
                d.members.iter().position(|m| {
                    m.name == name
                        || m.name.is_empty()
                            && m.ty.struct_def().is_some_and(|d| d.find(name).is_some())
                })
            });
            let (Some(def), Some(i)) = (def, found) else {
                return Err(Diagnostic::error(
                    pos,
                    format!("{} has no member {name}", level.ty),
                ));
            };
            let index = i64::try_from(i).expect("few members");
            level.go_to(index);
            let Some(spot) = level.spot() else {
                return Err(Diagnostic::error(
                    pos,
                    format!("{name} has no length, and cannot be initialized"),
                ));
            };
            if !def.members[i].name.is_empty() {
                return Ok(());
            }
            path.push(Level::new(spot.ty, spot.offset));
        }
    }

    /// Reads one value of a braced list, for the next object of `path` or,
    /// when the braces of an inner one are left out, for its first scalar
    /// (C11 §6.7.9p20).
    fn init_item(&mut self, path: &mut Vec<Level>, items: &mut Items) -> Result<()> {
        let mut value: Option<Expr> = None;
        loop {
            let level = path.last().expect("a level");
            let Some(spot) = level.spot() else {
                return Err(Diagnostic::error(
                    &self.pos(),
                    format!("{} has no place for a value", level.ty),
                ));
            };
            for l in path.iter() {
                if let (Some(i), true) = (l.next, l.ty.struct_def().is_some_and(|d| d.is_union)) {
                    items.choose(&l.ty, l.offset, i);
                }
            }
            if value.is_none() && (self.is("{") || self.starts_string(&spot.ty)) {
                self.init_object(&spot, items)?;
                return Ok(());
            }
            let is_array = matches!(*spot.ty, Type::Array(..));
            let string = matches!(
                self.peek().map(|t| &t.kind),
                Some(Kind::Str(_) | Kind::Wide(_))
            );
            if value.is_none() && !is_array && !(spot.ty.is_struct() && string) {
                value = Some(self.assign()?);
            }
            if let Some(v) =
                value.take_if(|v| !is_array && !spot.ty.is_struct() || same(&v.ty, &spot.ty))
            {
                let v = self.assign_convert(v, &spot.ty, "initialization")?;
                items.put(&spot, v);
                return Ok(());
            }
            path.push(Level::new(spot.ty, spot.offset));
        }
    }

    /// A string that initializes the array of characters at `spot`.
    fn init_string(&mut self, spot: &Spot, items: &mut Items) -> Result<i64> {
        let pos = self.pos();
        let s = match self.string() {
            Text::Octets(s) => s.into_iter().map(u32::from).collect(),
            Text::Wide(s) => s,
        };
        let Type::Array(elem, len) = &*spot.ty else {
            unreachable!("checked")
        };
        let n = len.unwrap_or(s.len() as i64 + 1);
        if s.len() as i64 > n {
            return Err(Diagnostic::error(&pos, "string too long for the array"));
        }
        let ty = unqual(elem);
        let size = ty.size();
        for (i, &o) in s.iter().enumerate() {
            let spot = Spot {
                ty: ty.clone(),
                offset: spot.offset + size * i as i64,
                bits: None,
            };
            let value = Expr::new(ExprKind::Int(o.into()), ty.clone(), pos.clone());
            items.put(&spot, value);
        }
        Ok(n)
    }

    /// The initializer of a local object of type `ty`, from its values.
    fn local_init(items: Vec<InitItem>, ty: &Ty) -> Init {
        let whole = items.len() == 1
            && items[0].offset == 0
            && items[0].bits.is_none()
            && same(&items[0].value.ty, ty);
        Init {
            zero: !whole,
            items,
        }
    }

    /// A compound literal, `(T){ ... }`, from its `{` (C11 §6.5.2.5): an
    /// object without a name, of the function or of the file.
    fn compound_literal(&mut self, d: &Declarator, pos: &Pos) -> Result<Expr> {
        let (items, ty) = self.initializer(&d.ty)?;
        if !ty.is_complete() {
            return Err(Diagnostic::error(
                pos,
                format!("a literal of incomplete type {ty}"),
            ));
        }
        self.literals += 1;
        let name = format!("__C{}", self.literals);
        let init = if self.func.is_some() {
            Some(Self::local_init(items, &ty))
        } else {
            self.unit.globals.push(GlobalDef {
                label: name.clone(),
                is_const: d.is_const || ty.is_const(),
                ty: ty.clone(),
                init: Some(self.static_init(&items)?),
                is_static: true,
            });
            None
        };
        let storage = match &self.func {
            Some(f) => Storage::Local(f.locals.len()),
            None => Storage::Global(name.clone()),
        };
        let v = Rc::new(Var {
            name,
            ty: ty.clone(),
            storage,
            is_const: d.is_const,
            addr_taken: false.into(),
        });
        let kind = match init {
            Some(init) => {
                self.ctx().locals.push(v.clone());
                ExprKind::Compound(v, init)
            }
            None => ExprKind::Var(v),
        };
        Ok(Expr::new(kind, ty, pos.clone()))
    }

    /// String literals, one after another: they are one, which is wide if any
    /// is (C11 §6.4.5).
    fn string(&mut self) -> Text {
        let mut octets = Vec::new();
        let mut wide = None;
        loop {
            match self.peek().map(|t| t.kind.clone()) {
                Some(Kind::Str(part)) => match &mut wide {
                    Some(wide) => widen(&part, wide),
                    None => octets.extend_from_slice(&part),
                },
                Some(Kind::Wide(part)) => {
                    let wide = wide.get_or_insert_with(|| {
                        let mut before = Vec::new();
                        widen(&octets, &mut before);
                        before
                    });
                    wide.extend_from_slice(&part);
                }
                _ => break,
            }
            self.at += 1;
        }
        match wide {
            Some(wide) => Text::Wide(wide),
            None => Text::Octets(octets),
        }
    }

    /// A wide string outside an initializer: a static array without a name.
    fn wide_string(&mut self, chars: &[u32], pos: &Pos) -> Result<Expr> {
        let ty = basic::array(basic::int(), Some(chars.len() as i64 + 1));
        let mut items = Items::default();
        for (i, &c) in chars.iter().chain([&0]).enumerate() {
            let spot = Spot {
                ty: basic::int(),
                offset: 4 * i as i64,
                bits: None,
            };
            let value = Expr::new(ExprKind::Int(c.into()), basic::int(), pos.clone());
            items.put(&spot, value);
        }
        self.literals += 1;
        let name = format!("__C{}", self.literals);
        self.unit.globals.push(GlobalDef {
            label: name.clone(),
            is_const: true,
            ty: ty.clone(),
            init: Some(self.static_init(&items.list)?),
            is_static: true,
        });
        let v = Rc::new(Var {
            storage: Storage::Global(name.clone()),
            name,
            ty: ty.clone(),
            is_const: false,
            addr_taken: false.into(),
        });
        Ok(Expr::new(ExprKind::Var(v), ty, pos.clone()))
    }

    // ----- statements -----

    fn ctx(&mut self) -> &mut FnCtx {
        self.func.as_mut().expect("in a function")
    }

    fn compound_body(&mut self) -> Result<Vec<Stmt>> {
        self.expect("{")?;
        let mut out = Vec::new();
        while !self.eat("}") {
            if self.at >= self.toks.len() {
                return Err(self.unexpected("'}'"));
            }
            self.block_item(&mut out)?;
        }
        Ok(out)
    }

    fn block_item(&mut self, out: &mut Vec<Stmt>) -> Result<()> {
        if self.is("_Static_assert") {
            return self.static_assert();
        }
        let label_ahead = self.is_at(1, ":") && self.peek().and_then(Token::ident).is_some();
        if self.is_typename(0) && !label_ahead {
            return self.local_decl(out);
        }
        out.push(self.statement()?);
        Ok(())
    }

    fn local_decl(&mut self, out: &mut Vec<Stmt>) -> Result<()> {
        let pos = self.pos();
        let (base, specs) = self.specifiers()?;
        if self.eat(";") {
            return Ok(());
        }
        loop {
            let d = self.declarator(base.clone(), specs.is_const)?;
            self.last_params = None;
            let Some((name, npos)) = d.name else {
                return Err(Diagnostic::error(&pos, "a declaration needs a name"));
            };
            if specs.typedef() {
                self.declare(&name, Ordinary::Typedef(qualify(&d.ty, d.is_const)), &npos)?;
            } else if d.ty.func().is_some() || specs.is_extern() {
                if self.is("=") {
                    return Err(Diagnostic::error(
                        &npos,
                        "a block-scope extern cannot be initialized",
                    ));
                }
                self.declare_global(&name, &npos, &d.ty, d.is_const)?;
            } else if specs.is_static() {
                self.static_local(&name, &npos, d.ty, d.is_const)?;
            } else {
                let mut ty = d.ty;
                let mut init = None;
                // The name may be in its own initializer, as in
                // `T *p = malloc(sizeof *p)` (C11 §6.2.1p7). Not that of an
                // array which the initializer completes.
                let mut early = None;
                if self.eat("=") {
                    if ty.is_complete() {
                        early = Some(self.local(&name, &npos, ty.clone(), d.is_const)?);
                    }
                    let (items, t) = self.initializer(&ty)?;
                    ty = t;
                    init = Some(Self::local_init(items, &ty));
                }
                if !ty.is_complete() {
                    return Err(Diagnostic::error(
                        &npos,
                        format!("{name} has incomplete type {ty}"),
                    ));
                }
                let volatile = if ty.is_ptr() {
                    d.is_volatile
                } else {
                    specs.is_volatile
                };
                let v = match early {
                    Some(v) => v,
                    None => self.local(&name, &npos, ty, d.is_const)?,
                };
                // In memory, where its value outlives a `longjmp`
                // (C11 §7.13.2.1) and every access is one (§6.7.3).
                if volatile {
                    v.addr_taken.set(true);
                }
                out.push(Stmt::Decl(v, init));
            }
            if !self.eat(",") {
                break;
            }
        }
        self.expect(";")
    }

    fn static_local(&mut self, name: &str, pos: &Pos, ty: Ty, is_const: bool) -> Result<()> {
        self.statics += 1;
        let label = format!("__S{}_{name}", self.statics);
        let var = |ty: &Ty| {
            Ordinary::Var(Rc::new(Var {
                name: name.to_string(),
                ty: ty.clone(),
                storage: Storage::Global(label.clone()),
                is_const,
                addr_taken: false.into(),
            }))
        };
        let mut ty = ty;
        let mut init = None;
        let early = ty.is_complete();
        if early {
            self.declare(name, var(&ty), pos)?;
        }
        if self.eat("=") {
            let (items, t) = self.initializer(&ty)?;
            ty = t;
            init = Some(self.static_init(&items)?);
        }
        if !ty.is_complete() {
            return Err(Diagnostic::error(
                pos,
                format!("{name} has incomplete type {ty}"),
            ));
        }
        if !early {
            self.declare(name, var(&ty), pos)?;
        }
        self.unit.globals.push(GlobalDef {
            label,
            is_const: is_const || ty.is_const(),
            ty,
            init,
            is_static: true,
        });
        Ok(())
    }

    fn condition(&mut self) -> Result<Expr> {
        self.expect("(")?;
        let e = Self::decay(self.expr()?);
        self.expect(")")?;
        if !e.ty.is_scalar() {
            return Err(Diagnostic::error(&e.pos, "a condition must be a scalar"));
        }
        Ok(Self::truth(e))
    }

    #[allow(clippy::too_many_lines)]
    fn statement(&mut self) -> Result<Stmt> {
        let pos = self.pos();
        if self.is("{") {
            self.enter();
            let r = self.compound_body();
            self.leave();
            return Ok(Stmt::Block(r?));
        }
        if self.eat(";") {
            return Ok(Stmt::Null);
        }
        if self.eat("if") {
            let c = self.condition()?;
            let a = self.statement()?;
            let b = if self.eat("else") {
                Some(Box::new(self.statement()?))
            } else {
                None
            };
            return Ok(Stmt::If(c, Box::new(a), b));
        }
        if self.eat("while") {
            let c = self.condition()?;
            let body = self.loop_body()?;
            return Ok(Stmt::While(c, Box::new(body)));
        }
        if self.eat("do") {
            let body = self.loop_body()?;
            self.expect("while")?;
            let c = self.condition()?;
            self.expect(";")?;
            return Ok(Stmt::DoWhile(Box::new(body), c));
        }
        if self.eat("for") {
            self.expect("(")?;
            self.enter();
            let r = self.for_rest();
            self.leave();
            return r;
        }
        if self.eat("switch") {
            self.expect("(")?;
            let v = self.expr()?;
            self.expect(")")?;
            if !v.ty.is_integer() {
                return Err(Diagnostic::error(&v.pos, "switch needs an integer"));
            }
            let v = Self::promote(v);
            self.ctx().switches.push(SwitchCtx {
                ty: v.ty.clone(),
                cases: Vec::new(),
                default: None,
                next: 0,
            });
            self.ctx().breakable += 1;
            let body = self.statement();
            self.ctx().breakable -= 1;
            let sw = self.ctx().switches.pop().expect("pushed");
            return Ok(Stmt::Switch {
                value: v,
                body: Box::new(body?),
                cases: sw.cases,
                default: sw.default,
            });
        }
        if self.eat("case") {
            let e = self.conditional()?;
            let v = Self::const_int(&e)?;
            self.expect(":")?;
            let Some(sw) = self.ctx().switches.last_mut() else {
                return Err(Diagnostic::error(&pos, "case outside a switch"));
            };
            let v = wrap(v, &sw.ty);
            if sw.cases.iter().any(|(c, _)| *c == v) {
                return Err(Diagnostic::error(&pos, format!("duplicate case {v}")));
            }
            let n = sw.next;
            sw.next += 1;
            sw.cases.push((v, n));
            let body = self.statement()?;
            return Ok(Stmt::Case(n, Box::new(body)));
        }
        if self.eat("default") {
            self.expect(":")?;
            let Some(sw) = self.ctx().switches.last_mut() else {
                return Err(Diagnostic::error(&pos, "default outside a switch"));
            };
            if sw.default.is_some() {
                return Err(Diagnostic::error(&pos, "duplicate default"));
            }
            let n = sw.next;
            sw.next += 1;
            sw.default = Some(n);
            let body = self.statement()?;
            return Ok(Stmt::Case(n, Box::new(body)));
        }
        if self.eat("break") {
            self.expect(";")?;
            if self.ctx().breakable == 0 {
                return Err(Diagnostic::error(&pos, "break outside a loop or switch"));
            }
            return Ok(Stmt::Break);
        }
        if self.eat("continue") {
            self.expect(";")?;
            if self.ctx().loops == 0 {
                return Err(Diagnostic::error(&pos, "continue outside a loop"));
            }
            return Ok(Stmt::Continue);
        }
        if self.eat("goto") {
            let (l, lpos) = self.ident()?;
            self.expect(";")?;
            self.ctx().gotos.push((l.clone(), lpos.clone()));
            return Ok(Stmt::Goto(l, lpos));
        }
        if self.eat("return") {
            let ret = self.ctx().ret.clone();
            if self.eat(";") {
                if !ret.is_void() {
                    self.warnings
                        .push(Diagnostic::warning(&pos, "return without a value"));
                }
                return Ok(Stmt::Return(None, pos));
            }
            let e = self.expr()?;
            self.expect(";")?;
            if ret.is_void() {
                if !e.ty.is_void() {
                    return Err(Diagnostic::error(
                        &e.pos,
                        "a void function cannot return a value",
                    ));
                }
                return Ok(Stmt::Return(Some(e), pos));
            }
            let e = self.assign_convert(e, &ret, "return")?;
            return Ok(Stmt::Return(Some(e), pos));
        }
        if self
            .peek()
            .and_then(Token::ident)
            .is_some_and(|s| !is_keyword(s))
            && self.is_at(1, ":")
        {
            let (l, lpos) = self.ident()?;
            self.at += 1;
            if !self.ctx().labels.insert(l.clone()) {
                return Err(Diagnostic::error(&lpos, format!("label {l} defined twice")));
            }
            let body = if self.is("}") {
                Stmt::Null
            } else {
                self.statement()?
            };
            return Ok(Stmt::Label(l, Box::new(body)));
        }
        let e = self.expr()?;
        self.expect(";")?;
        Ok(Stmt::Expr(e))
    }

    fn loop_body(&mut self) -> Result<Stmt> {
        self.ctx().loops += 1;
        self.ctx().breakable += 1;
        let r = self.statement();
        self.ctx().loops -= 1;
        self.ctx().breakable -= 1;
        r
    }

    fn for_rest(&mut self) -> Result<Stmt> {
        let init = if self.eat(";") {
            None
        } else if self.is_typename(0) {
            let mut v = Vec::new();
            self.local_decl(&mut v)?;
            Some(Box::new(Stmt::Block(v)))
        } else {
            let e = self.expr()?;
            self.expect(";")?;
            Some(Box::new(Stmt::Expr(e)))
        };
        let cond = if self.is(";") {
            None
        } else {
            let c = Self::decay(self.expr()?);
            if !c.ty.is_scalar() {
                return Err(Diagnostic::error(&c.pos, "a condition must be a scalar"));
            }
            Some(Self::truth(c))
        };
        self.expect(";")?;
        let step = if self.is(")") {
            None
        } else {
            Some(self.expr()?)
        };
        self.expect(")")?;
        let body = self.loop_body()?;
        Ok(Stmt::For(init, cond, step, Box::new(body)))
    }

    // ----- expressions -----

    pub(crate) fn expr(&mut self) -> Result<Expr> {
        let mut e = self.assign()?;
        while self.is(",") {
            let pos = self.pos();
            self.at += 1;
            let b = Self::decay(self.assign()?);
            let ty = b.ty.clone();
            e = Expr::new(ExprKind::Comma(Box::new(e), Box::new(b)), ty, pos);
        }
        Ok(e)
    }

    fn assign(&mut self) -> Result<Expr> {
        let lhs = self.conditional()?;

        let Some(&(sym, op)) = ASSIGN_OPS
            .iter()
            .find(|(s, _)| self.peek().is_some_and(|t| t.is(s)))
        else {
            return Ok(lhs);
        };
        let pos = self.pos();
        self.at += 1;
        let rhs = self.assign()?;
        if !lhs.is_lvalue() || matches!(&*lhs.ty, Type::Array(..)) {
            return Err(Diagnostic::error(
                &pos,
                format!("the left side of {sym} must be a modifiable lvalue"),
            ));
        }
        lhs.check_modifiable(&pos)?;
        let ty = lhs.ty.clone();
        let Some(op) = op else {
            let rhs = self.assign_convert(rhs, &ty, "assignment")?;
            return Ok(Expr::new(
                ExprKind::Assign(Box::new(lhs), Box::new(rhs)),
                ty,
                pos,
            ));
        };
        if ty.is_ptr() && matches!(op, BinOp::Add | BinOp::Sub) {
            let rhs = Self::decay(rhs);
            if !rhs.ty.is_integer() {
                return Err(Diagnostic::error(
                    &pos,
                    "a pointer can only be offset by an integer",
                ));
            }
            let size = ty.base().expect("pointer").size().max(1);
            let scale = if op == BinOp::Sub { -size } else { size };
            return Ok(Expr::new(
                ExprKind::PtrOpAssign {
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                    scale,
                },
                ty,
                pos,
            ));
        }
        // Type the operation as `lhs op rhs` would be, on a copy of the lhs.
        let probe = self.binary(op, lhs.clone(), rhs, &pos)?;
        let (common, rhs) = match probe.kind {
            ExprKind::Binary(_, a, b) => (a.ty.clone(), *b),
            ExprKind::Int(_) | ExprKind::Real(_) | ExprKind::Ternary(_) => {
                return Err(Diagnostic::error(
                    &pos,
                    format!("the left side of {sym} must be a modifiable lvalue"),
                ));
            }
            _ => {
                return Err(Diagnostic::error(
                    &pos,
                    format!("invalid operands to {sym}"),
                ));
            }
        };
        if common.is_ternary_real() && !same(&ty, &common) {
            return Err(Diagnostic::error(
                &pos,
                format!(
                    "{sym}: {common} to {ty} may lose its value: write the operator and a cast"
                ),
            ));
        }
        if ty.is_ternary() != common.is_ternary() && !common.is_ternary_real()
            || !ty.is_arithmetic()
        {
            return Err(Diagnostic::error(
                &pos,
                format!("invalid operands to {sym}"),
            ));
        }
        Ok(Expr::new(
            ExprKind::OpAssign {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                common,
            },
            ty,
            pos,
        ))
    }

    fn conditional(&mut self) -> Result<Expr> {
        let c = self.log_or()?;
        if !self.is("?") {
            return Ok(c);
        }
        let pos = self.pos();
        self.at += 1;
        let a = self.expr()?;
        self.expect(":")?;
        let b = self.conditional()?;
        Self::cond_expr(c, a, b, &pos)
    }

    fn log_or(&mut self) -> Result<Expr> {
        let mut a = self.log_and()?;
        while self.is("||") {
            let pos = self.pos();
            self.at += 1;
            let b = self.log_and()?;
            a = Self::logical(false, a, b, &pos)?;
        }
        Ok(a)
    }

    fn log_and(&mut self) -> Result<Expr> {
        let mut a = self.binary_level(0)?;
        while self.is("&&") {
            let pos = self.pos();
            self.at += 1;
            let b = self.binary_level(0)?;
            a = Self::logical(true, a, b, &pos)?;
        }
        Ok(a)
    }

    fn logical(and: bool, a: Expr, b: Expr, pos: &Pos) -> Result<Expr> {
        let a = Self::decay(a);
        let b = Self::decay(b);
        if !a.ty.is_scalar() || !b.ty.is_scalar() {
            return Err(Diagnostic::error(pos, "logical operands must be scalars"));
        }
        let (a, b) = (Self::truth(a), Self::truth(b));
        if let (Some(x), Some(y)) = (a.int(), b.int()) {
            let v = if and {
                x != 0 && y != 0
            } else {
                x != 0 || y != 0
            };
            return Ok(Expr::new(
                ExprKind::Int(v.into()),
                basic::int(),
                pos.clone(),
            ));
        }
        let kind = if and {
            ExprKind::LogAnd(Box::new(a), Box::new(b))
        } else {
            ExprKind::LogOr(Box::new(a), Box::new(b))
        };
        Ok(Expr::new(kind, basic::int(), pos.clone()))
    }

    fn binary_level(&mut self, level: usize) -> Result<Expr> {
        const LEVELS: &[&[(&str, BinOp)]] = &[
            &[("|", BinOp::Or)],
            &[("^", BinOp::Xor)],
            &[("&", BinOp::And)],
            &[("==", BinOp::Eq), ("!=", BinOp::Ne)],
            &[
                ("<", BinOp::Lt),
                (">", BinOp::Gt),
                ("<=", BinOp::Le),
                (">=", BinOp::Ge),
            ],
            &[("<<", BinOp::Shl), (">>", BinOp::Shr)],
            &[("+", BinOp::Add), ("-", BinOp::Sub)],
            &[("*", BinOp::Mul), ("/", BinOp::Div), ("%", BinOp::Rem)],
        ];
        if level == LEVELS.len() {
            return self.cast_expr();
        }
        let mut a = self.binary_level(level + 1)?;
        loop {
            let Some(&(_, op)) = LEVELS[level]
                .iter()
                .find(|(s, _)| self.peek().is_some_and(|t| t.is(s)))
            else {
                return Ok(a);
            };
            let pos = self.pos();
            self.at += 1;
            let b = self.binary_level(level + 1)?;
            a = self.binary(op, a, b, &pos)?;
        }
    }

    fn cast_expr(&mut self) -> Result<Expr> {
        if self.is("(") && self.is_typename(1) {
            let pos = self.pos();
            self.at += 1;
            let d = self.type_name()?;
            self.expect(")")?;
            if self.is("{") {
                let e = self.compound_literal(&d, &pos)?;
                return self.postfix(e);
            }
            let e = self.cast_expr()?;
            return Self::cast(e, &d.ty, &pos);
        }
        self.unary_expr()
    }

    fn unary_expr(&mut self) -> Result<Expr> {
        let pos = self.pos();
        if self.eat("++") || self.eat("--") {
            let inc = self.toks[self.at - 1].is("++");
            let e = self.unary_expr()?;
            return Self::inc_dec(e, inc, false, &pos);
        }
        if self.eat("&") {
            let e = self.cast_expr()?;
            return Self::address_of(e, &pos);
        }
        if self.eat("*") {
            let e = Self::decay(self.cast_expr()?);
            return Self::deref(e, &pos);
        }
        if self.eat("+") {
            let e = Self::decay(self.cast_expr()?);
            if !e.ty.is_arithmetic() {
                return Err(Diagnostic::error(&pos, "operand must have arithmetic type"));
            }
            return Ok(Self::promote(e));
        }
        if self.eat("-") {
            let e = self.cast_expr()?;
            return Self::unary(UnOp::Neg, e, &pos);
        }
        if self.eat("~") {
            let e = self.cast_expr()?;
            return Self::unary(UnOp::Not, e, &pos);
        }
        if self.eat("!") {
            let e = self.cast_expr()?;
            return Self::unary(UnOp::LogNot, e, &pos);
        }
        if self.eat("sizeof") || self.eat("_Alignof") {
            let align = self.toks[self.at - 1].ident() == Some("_Alignof");
            let ty = if self.is("(") && self.is_typename(1) {
                self.at += 1;
                let d = self.type_name()?;
                self.expect(")")?;
                if self.is("{") {
                    let e = self.compound_literal(&d, &pos)?;
                    self.postfix(e)?.ty
                } else {
                    d.ty
                }
            } else {
                let e = self.unary_expr()?;
                e.check_no_bits("sizeof", &pos)?;
                e.ty
            };
            if !ty.is_complete() {
                return Err(Diagnostic::error(
                    &pos,
                    format!("sizeof of incomplete type {ty}"),
                ));
            }
            let v = if align { ty.align() } else { ty.size() };
            // `size_t` is `unsigned int` (spec §11.1, ADR-0050).
            return Ok(Expr::new(ExprKind::Int(v.into()), basic::uint(), pos));
        }
        let e = self.primary()?;
        self.postfix(e)
    }

    pub(crate) fn address_of(e: Expr, pos: &Pos) -> Result<Expr> {
        if let ExprKind::Deref(p) = e.kind {
            return Ok(*p);
        }
        let is_func = matches!(&e.kind, ExprKind::Var(v) if v.ty.func().is_some());
        if !e.is_lvalue() && !is_func {
            return Err(Diagnostic::error(pos, "& needs an lvalue"));
        }
        e.check_no_bits("&", pos)?;
        mark_addr_taken(&e);
        let ty = basic::ptr(qualify(&e.ty, e.is_const()));
        Ok(Expr::new(ExprKind::Addr(Box::new(e)), ty, pos.clone()))
    }

    fn deref(e: Expr, pos: &Pos) -> Result<Expr> {
        let Type::Ptr(t) = &*e.ty else {
            return Err(Diagnostic::error(
                pos,
                format!("cannot dereference {}", e.ty),
            ));
        };
        if t.is_void() {
            return Err(Diagnostic::error(pos, "cannot dereference void *"));
        }
        let t = unqual(t);
        if let ExprKind::Decay(inner) = &e.kind {
            if t.func().is_some() {
                return Ok((**inner).clone());
            }
        }
        Ok(Expr::new(ExprKind::Deref(Box::new(e)), t, pos.clone()))
    }

    fn inc_dec(e: Expr, inc: bool, post: bool, pos: &Pos) -> Result<Expr> {
        if !e.is_lvalue() || !e.ty.is_scalar() {
            return Err(Diagnostic::error(pos, "++ and -- need a scalar lvalue"));
        }
        e.check_modifiable(pos)?;
        let step = if e.ty.is_ptr() {
            let base = e.ty.base().expect("pointer");
            if !base.is_complete() && !base.is_void() {
                return Err(Diagnostic::error(
                    pos,
                    "arithmetic on a pointer to an incomplete type",
                ));
            }
            base.size().max(1)
        } else {
            1
        };
        let ty = e.ty.clone();
        Ok(Expr::new(
            ExprKind::IncDec {
                lhs: Box::new(e),
                delta: if inc { step } else { -step },
                post,
            },
            ty,
            pos.clone(),
        ))
    }

    /// The postfix operators after `e`.
    fn postfix(&mut self, mut e: Expr) -> Result<Expr> {
        loop {
            let pos = self.pos();
            if self.eat("[") {
                let i = self.expr()?;
                self.expect("]")?;
                let p = self.binary(BinOp::Add, e, i, &pos)?;
                e = Self::deref(p, &pos)?;
            } else if self.eat("(") {
                e = self.call(e, &pos)?;
            } else if self.eat(".") {
                let (name, npos) = self.ident()?;
                e = Self::member(e, &name, &npos)?;
            } else if self.eat("->") {
                let (name, npos) = self.ident()?;
                let p = Self::deref(Self::decay(e), &pos)?;
                e = Self::member(p, &name, &npos)?;
            } else if self.eat("++") || self.eat("--") {
                let inc = self.toks[self.at - 1].is("++");
                e = Self::inc_dec(e, inc, true, &pos)?;
            } else {
                return Ok(e);
            }
        }
    }

    fn member(e: Expr, name: &str, pos: &Pos) -> Result<Expr> {
        let Some(def) = e.ty.struct_def() else {
            return Err(Diagnostic::error(
                pos,
                format!("{} is not a complete structure or union", e.ty),
            ));
        };
        let Some(m) = def.find(name) else {
            return Err(Diagnostic::error(
                pos,
                format!("{} has no member {name}", e.ty),
            ));
        };
        Ok(Expr::new(
            ExprKind::Member(
                Box::new(e),
                Field {
                    offset: m.offset,
                    bits: m.bits,
                    is_const: m.is_const,
                },
            ),
            m.ty,
            pos.clone(),
        ))
    }

    fn args(&mut self) -> Result<Vec<Expr>> {
        let mut args = Vec::new();
        if !self.eat(")") {
            loop {
                args.push(self.assign()?);
                if !self.eat(",") {
                    break;
                }
            }
            self.expect(")")?;
        }
        Ok(args)
    }

    fn call(&mut self, callee: Expr, pos: &Pos) -> Result<Expr> {
        if let ExprKind::Var(v) = &callee.kind {
            if let Some(op) = tritwise_builtin(&v.name) {
                let args = self.args()?;
                let [a, b] = <[Expr; 2]>::try_from(args).map_err(|_| {
                    Diagnostic::error(pos, format!("{} takes two arguments", v.name))
                })?;
                let (a, b) = (Self::decay(a), Self::decay(b));
                if !a.ty.is_ternary() && !b.ty.is_ternary() {
                    return Err(Diagnostic::error(
                        pos,
                        format!("{} needs ternary arguments", v.name),
                    ));
                }
                return self.binary(op, a, b, pos);
            }
        }
        let f = Self::decay(callee);
        let ft = match &*f.ty {
            Type::Ptr(t) => t.func(),
            _ => None,
        };
        let Some(ft) = ft else {
            return Err(Diagnostic::error(
                pos,
                format!("{} is not a function", f.ty),
            ));
        };
        let ret = ft.ret.clone();
        let params = ft.params.clone();
        let (variadic, proto) = (ft.variadic, ft.proto);
        let args = self.args()?;
        if proto && (args.len() < params.len() || args.len() > params.len() && !variadic) {
            return Err(Diagnostic::error(
                pos,
                format!(
                    "the function takes {} argument(s), {} given",
                    params.len(),
                    args.len()
                ),
            ));
        }
        let mut out = Vec::new();
        for (i, a) in args.into_iter().enumerate() {
            let a = if let Some(t) = params.get(i).filter(|_| proto) {
                self.assign_convert(a, t, &format!("argument {}", i + 1))?
            } else {
                let mut a = Self::promote(Self::decay(a));
                // A `float` is passed as a `double` (C11 §6.5.2.2p6).
                if a.ty.is_real() {
                    a = Self::convert(a, &basic::double());
                } else if a.ty.is_ternary_real() {
                    a = Self::convert(a, &basic::tdouble());
                }
                if a.ty.is_void() {
                    return Err(Diagnostic::error(
                        &a.pos,
                        "a void value cannot be an argument",
                    ));
                }
                a
            };
            out.push(a);
        }
        if !ret.is_void() && !ret.is_complete() {
            return Err(Diagnostic::error(
                pos,
                format!("the call returns incomplete {ret}"),
            ));
        }
        Ok(Expr::new(
            ExprKind::Call(Box::new(f), out),
            ret,
            pos.clone(),
        ))
    }

    fn primary(&mut self) -> Result<Expr> {
        let pos = self.pos();
        let Some(tok) = self.peek().cloned() else {
            return Err(self.unexpected("an expression"));
        };
        match &tok.kind {
            Kind::Punct("(") => {
                self.at += 1;
                if self.is("{") {
                    return Err(Diagnostic::error(
                        &pos,
                        "statement expressions are not supported",
                    ));
                }
                let e = self.expr()?;
                self.expect(")")?;
                Ok(e)
            }
            Kind::Number(s) => {
                self.at += 1;
                if let Some(real) = ternary_real_literal(s) {
                    let (v, ty) = real.map_err(|m| Diagnostic::error(&pos, m))?;
                    return Ok(Expr::new(ExprKind::Ternary(v), ty, pos));
                }
                if let Some(real) = real_literal(s) {
                    let (v, ty) = real.map_err(|m| Diagnostic::error(&pos, m))?;
                    return Ok(Expr::new(ExprKind::Real(v), ty, pos));
                }
                let (v, t) = integer_literal(s).map_err(|m| Diagnostic::error(&pos, m))?;
                let ty = match t {
                    LitType::Int => basic::int(),
                    LitType::UInt => basic::uint(),
                    LitType::Long => basic::long(),
                    LitType::ULong => basic::ulong(),
                    LitType::LongLong => basic::llong(),
                    LitType::ULongLong => basic::ullong(),
                    LitType::Tword => basic::tword(),
                };
                Ok(Expr::new(ExprKind::Int(v), ty, pos))
            }
            Kind::Char(v) => {
                self.at += 1;
                Ok(Expr::new(ExprKind::Int((*v).into()), basic::int(), pos))
            }
            Kind::Str(_) | Kind::Wide(_) => {
                let mut s = match self.string() {
                    Text::Octets(s) => s,
                    Text::Wide(s) => return self.wide_string(&s, &pos),
                };
                let ty = basic::array(basic::char_(), Some(s.len() as i64 + 1));
                s.push(0);
                self.unit.strings.push(s);
                Ok(Expr::new(
                    ExprKind::Str(self.unit.strings.len() - 1),
                    ty,
                    pos,
                ))
            }
            Kind::Ident(name) => {
                if is_keyword(name) {
                    return Err(self.unexpected("an expression"));
                }
                self.at += 1;
                if let Some(e) = self.va_builtin(name, &pos)? {
                    return Ok(e);
                }
                match self.lookup(name).cloned() {
                    Some(Ordinary::Var(v)) => {
                        let ty = v.ty.clone();
                        Ok(Expr::new(ExprKind::Var(v), ty, pos))
                    }
                    Some(Ordinary::EnumConst(v)) => {
                        Ok(Expr::new(ExprKind::Int(v), basic::int(), pos))
                    }
                    Some(Ordinary::Typedef(_)) => Err(Diagnostic::error(
                        &pos,
                        format!("unexpected type name {name}"),
                    )),
                    None if tritwise_builtin(name).is_some() => {
                        // A built-in used without <triune.h>.
                        let v = Rc::new(Var {
                            name: name.clone(),
                            ty: basic::void(),
                            storage: Storage::Global(name.clone()),
                            is_const: false,
                            addr_taken: false.into(),
                        });
                        if !self.is("(") {
                            return Err(Diagnostic::error(&pos, format!("{name} must be called")));
                        }
                        Ok(Expr::new(ExprKind::Var(v), basic::void(), pos))
                    }
                    None => Err(Diagnostic::error(&pos, format!("{name} is not declared"))),
                }
            }
            _ => Err(self.unexpected("an expression")),
        }
    }

    /// The built-ins of spec §11.7 with a syntax of their own, if `name` is one:
    /// those of `va_list`, and the thread pointer.
    fn va_builtin(&mut self, name: &str, pos: &Pos) -> Result<Option<Expr>> {
        Ok(Some(match name {
            "__builtin_va_start" => self.va_start(pos)?,
            "__builtin_va_arg" => self.va_arg(pos)?,
            "__builtin_va_end" => {
                self.expect("(")?;
                let ap = self.assign()?;
                self.expect(")")?;
                Self::check_va_list(&ap)?;
                Expr::new(ExprKind::Nop, basic::void(), pos.clone())
            }
            "__builtin_thread_pointer" => {
                self.expect("(")?;
                self.expect(")")?;
                let ty = Rc::new(Type::Ptr(basic::void()));
                Expr::new(ExprKind::ThreadPointer, ty, pos.clone())
            }
            "__builtin_va_copy" => {
                self.expect("(")?;
                let d = self.assign()?;
                self.expect(",")?;
                let s = self.assign()?;
                self.expect(")")?;
                Self::check_va_list(&d)?;
                let s = self.assign_convert(s, &d.ty.clone(), "va_copy")?;
                Expr::new(
                    ExprKind::Assign(Box::new(d), Box::new(s)),
                    basic::void(),
                    pos.clone(),
                )
            }
            _ => return Ok(None),
        }))
    }

    fn check_va_list(ap: &Expr) -> Result<()> {
        let ok = ap.is_lvalue() && matches!(&*ap.ty, Type::Ptr(t) if matches!(**t, Type::Tword));
        if ok {
            Ok(())
        } else {
            Err(Diagnostic::error(&ap.pos, "expected a va_list object"))
        }
    }

    fn va_start(&mut self, pos: &Pos) -> Result<Expr> {
        self.expect("(")?;
        let ap = self.assign()?;
        self.expect(",")?;
        let (last, lpos) = self.ident()?;
        self.expect(")")?;
        Self::check_va_list(&ap)?;
        let Some(f) = &self.func else {
            return Err(Diagnostic::error(pos, "va_start outside a function"));
        };
        if !f.variadic {
            return Err(Diagnostic::error(
                pos,
                "va_start in a function that is not variadic",
            ));
        }
        if f.last_param.as_deref() != Some(last.as_str()) {
            return Err(Diagnostic::error(
                &lpos,
                "the second argument of va_start must be the last parameter",
            ));
        }
        Ok(Expr::new(
            ExprKind::VaStart(Box::new(ap)),
            basic::void(),
            pos.clone(),
        ))
    }

    fn va_arg(&mut self, pos: &Pos) -> Result<Expr> {
        self.expect("(")?;
        let ap = self.assign()?;
        self.expect(",")?;
        let ty = self.type_name()?.ty;
        self.expect(")")?;
        Self::check_va_list(&ap)?;
        if !ty.is_scalar() {
            return Err(Diagnostic::error(
                pos,
                "va_arg supports scalar types only in this version of tricc",
            ));
        }
        if matches!(*ty, Type::Float | Type::TFloat)
            || ty.is_binary() && ty.rank() < Type::Int.rank()
        {
            self.warnings.push(Diagnostic::warning(
                pos,
                format!("{ty} is promoted when passed through ..."),
            ));
        }
        Ok(Expr::new(ExprKind::VaArg(Box::new(ap)), ty, pos.clone()))
    }
}

/// The operator of a tritwise built-in function (spec §11.7).
fn tritwise_builtin(name: &str) -> Option<BinOp> {
    Some(match name {
        "__builtin_tmin" => BinOp::And,
        "__builtin_tmax" => BinOp::Or,
        "__builtin_tsum" => BinOp::Xor,
        "__builtin_tmul" => BinOp::Tmul,
        "__builtin_tcons" => BinOp::Tcons,
        _ => return None,
    })
}

/// Adds the names of `members`, with those of anonymous ones, to `names`, or
/// returns one that is there twice.
fn member_names(
    members: &[Member],
    names: &mut HashSet<String>,
) -> std::result::Result<(), String> {
    for m in members {
        if m.name.is_empty() {
            member_names(&m.ty.struct_def().expect("complete").members, names)?;
        } else if !names.insert(m.name.clone()) {
            return Err(m.name.clone());
        }
    }
    Ok(())
}

fn new_struct(tag: Option<String>, is_union: bool) -> Ty {
    Rc::new(Type::Struct(Rc::new(StructType {
        is_union,
        tag,
        def: None.into(),
    })))
}

/// Marks the variable under an lvalue as having its address taken.
fn mark_addr_taken(e: &Expr) {
    match &e.kind {
        ExprKind::Var(v) | ExprKind::Compound(v, _) => v.addr_taken.set(true),
        ExprKind::Member(s, _) => mark_addr_taken(s),
        _ => {}
    }
}

/// The attributes of GNU C that only advise a compiler, or ask for warnings.
const ADVICE: &[&str] = &[
    "always_inline",
    "cold",
    "const",
    "deprecated",
    "format",
    "hot",
    "malloc",
    "noinline",
    "nonnull",
    "noreturn",
    "pure",
    "unused",
    "used",
    "warn_unused_result",
];

/// The tokens without `__attribute__((…))`, which programs written for other
/// compilers use (ADR-0073). One that changes what a declaration means, such
/// as `packed`, is an error.
fn without_attributes(toks: Vec<Token>) -> Result<Vec<Token>> {
    if !toks.iter().any(|t| t.ident() == Some("__attribute__")) {
        return Ok(toks);
    }
    let mut out = Vec::with_capacity(toks.len());
    let mut it = toks.into_iter().peekable();
    while let Some(t) = it.next() {
        if t.ident() != Some("__attribute__") {
            out.push(t);
            continue;
        }
        let bad = || Diagnostic::error(&t.pos, "expected __attribute__((…))");
        let mut depth = 0;
        loop {
            let a = it.next().ok_or_else(bad)?;
            if a.is("(") {
                depth += 1;
            } else if a.is(")") {
                depth -= 1;
            } else if depth < 2 {
                return Err(bad());
            } else if depth == 2 {
                if let Some(name) = a.ident() {
                    let plain = name.trim_start_matches("__").trim_end_matches("__");
                    if !ADVICE.contains(&plain) {
                        return Err(Diagnostic::error(
                            &a.pos,
                            format!("the attribute {name} is not supported"),
                        ));
                    }
                }
            }
            if depth == 0 {
                break;
            }
        }
    }
    Ok(out)
}

/// Whether `s` is a keyword of Tri-C.
fn is_keyword(s: &str) -> bool {
    TYPE_WORDS.contains(&s)
        || matches!(
            s,
            "break"
                | "case"
                | "continue"
                | "default"
                | "do"
                | "else"
                | "for"
                | "goto"
                | "if"
                | "return"
                | "sizeof"
                | "switch"
                | "while"
                | "_Alignof"
                | "_Static_assert"
                | "_Generic"
                | "_Atomic"
                | "_Thread_local"
                | "_Complex"
                | "_Imaginary"
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_types() {
        assert_eq!(integer_literal("42"), Ok((42, LitType::Int)));
        assert_eq!(
            integer_literal("2147483648"),
            Ok((2_147_483_648, LitType::Long))
        );
        assert_eq!(
            integer_literal("0xFFFFFFFF"),
            Ok((4_294_967_295, LitType::UInt))
        );
        assert_eq!(integer_literal("10u"), Ok((10, LitType::UInt)));
        assert_eq!(integer_literal("010"), Ok((8, LitType::Int)));
        assert_eq!(integer_literal("1ULL"), Ok((1, LitType::ULongLong)));
        assert_eq!(integer_literal("0t1T0"), Ok((6, LitType::Tword)));
        assert_eq!(integer_literal("0h1Z"), Ok((26, LitType::Tword)));
        assert!(integer_literal("1.5").is_err());
        assert!(integer_literal("18446744073709551616").is_err());
        assert!(integer_literal("1lul").is_err());
    }

    fn ast(src: &str) -> Result<String> {
        let none = |_: &std::path::Path| Err(std::io::Error::from(std::io::ErrorKind::NotFound));
        let toks = crate::pp::preprocess("t.c", src, &[], &none)?;
        Ok(parse(toks, "t.c")?.0.dump())
    }

    #[test]
    fn a_small_program() {
        let src = "#include <stddef.h>\nstruct P { int x; __tword w; };\nint g = 3, *pg = &g;\nstatic char s[] = \"hi\";\nint f(struct P *p, int n) { int a[3] = {1, 2}; for (int i = 0; i < n; i++) a[i % 3] += p->x; return a[0] + (int)sizeof(struct P) + offsetof(struct P, w); }";
        let out = ast(src).unwrap();
        assert!(out.contains("global g: int = [0] (int) 3"), "{out}");
        assert!(out.contains("global pg: int * = [0] (int *) &g+0"), "{out}");
        assert!(out.contains("function f: int (struct P *, int)"), "{out}");
    }

    #[test]
    fn ternary_rules() {
        // A binary value of at most 32 bits becomes a word (ADR-0049).
        assert!(ast("__tword f(__tword a, int b) { return a + b; }").is_ok());
        assert!(ast("__tword f(__tword a, int b) { return a < b; }").is_ok());
        assert!(ast("__tword f(int c, int i, __tword w) { return c ? i : w; }").is_ok());
        assert!(ast("void f(__tword w, unsigned i) { w += i; }").is_ok());
        assert!(ast("__tword f(int i) { __tword w = i; return w; }").is_ok());
        assert!(ast("__tword f(__tryte t, int i) { return t + i; }").is_ok());
        assert!(ast("__tword f(__tword a) { return a + 5 + 0t1T; }").is_ok());
        // The other way, a long, a narrower ternary type and a mixed
        // bitwise operator still need a cast.
        assert!(ast("int f(__tword a) { return a; }").is_err());
        assert!(ast("void f(int i, __tword w) { i += w; }").is_err());
        assert!(ast("__tword f(long l) { return l; }").is_err());
        assert!(ast("__tryte f(int i) { __tryte t = i; return t; }").is_err());
        // A choice between constants that fit needs none (ADR-0060).
        assert!(ast("__trit f(int c) { return c ? -1 : 1; }").is_ok());
        assert!(ast("__trit f(int c, int d) { return c ? -1 : d ? 0 : 1; }").is_ok());
        assert!(ast("void g(__tryte t); void f(int c) { g(c ? 9841 : 0); }").is_ok());
        assert!(ast("__tword f(int c) { return c ? 1L : 2L; }").is_ok());
        let e = ast("__trit f(int c) { return c ? 2 : 1; }").unwrap_err();
        assert!(e.message.contains("constant 2"), "{}", e.message);
        assert!(ast("__trit f(int c) { return c ? -1 : 1u; }").is_err());
        assert!(ast("__trit f(int c, int i) { return c ? i : 1; }").is_err());
        let e = ast("__tword f(__tword w, int i) { return w & i; }").unwrap_err();
        assert!(e.message.contains("tritwise"), "{}", e.message);
        assert!(ast("__tword f(__tword w) { return w & 1; }").is_ok());
        assert!(ast("int f(__tword a) { return (int)a & 3; }").is_ok());
        assert!(ast("__tryte f(__tryte a, __trit t) { return a & t; }").is_ok());
    }

    #[test]
    fn errors_have_positions() {
        let e = ast("int f(void) {\n  return x;\n}").unwrap_err();
        assert_eq!(e.to_string(), "t.c:2:10: error: x is not declared");
        assert!(ast("int a0;").unwrap_err().message.contains("register"));
        assert!(ast("union U { int a; int a; };").is_err());
        assert!(ast("int f(void) { break; }").is_err());
    }
}
