//! The abstract syntax tree, after semantic analysis.
//!
//! Every expression carries its type. Implicit conversions are explicit
//! [`ExprKind::Cast`] nodes, arrays and functions used as values are
//! [`ExprKind::Decay`] nodes, and pointer arithmetic is separate from integer
//! arithmetic, so the IR generator needs no knowledge of C's typing rules.

use core::cell::Cell;
use core::fmt::Write as _;
use std::rc::Rc;

use tisa::real::F54;

use crate::diag::{Diagnostic, Pos, Result};
use crate::types::{Bits, Ty, Type};

/// Where an object lives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Storage {
    /// A local variable or parameter of the function being compiled,
    /// numbered within it.
    Local(usize),
    /// An object or function with a symbol: its label.
    Global(String),
}

/// A named object or function.
#[derive(Debug)]
pub struct Var {
    /// The name in the source.
    pub name: String,
    /// The type.
    pub ty: Ty,
    /// Where it lives.
    pub storage: Storage,
    /// Whether it is `const`.
    pub is_const: bool,
    /// Whether its address is taken, so it must live in memory.
    pub addr_taken: Cell<bool>,
}

impl Var {
    /// Whether the variable must live in memory rather than in SSA values.
    #[must_use]
    pub fn in_memory(&self) -> bool {
        self.addr_taken.get() || !self.ty.is_scalar() || matches!(self.storage, Storage::Global(_))
    }
}

/// Unary operators on values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    /// `-a`.
    Neg,
    /// `~a`: bitwise NOT on binary types, negation of every trit on ternary ones.
    Not,
    /// `!a`: 1 if `a` is 0, else 0; the type is `int`.
    LogNot,
}

/// Binary operators on two operands of the same arithmetic type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    /// `+`.
    Add,
    /// `-`.
    Sub,
    /// `*`.
    Mul,
    /// `/`, truncating.
    Div,
    /// `%`, with the sign of the dividend.
    Rem,
    /// `<<`. The right operand may have any integer type.
    Shl,
    /// `>>`. The right operand may have any integer type.
    Shr,
    /// `&`: binary AND, or tritwise minimum.
    And,
    /// `|`: binary OR, or tritwise maximum.
    Or,
    /// `^`: binary XOR, or tritwise sum.
    Xor,
    /// `__builtin_tmul`.
    Tmul,
    /// `__builtin_tcons`.
    Tcons,
    /// `<`, with an `int` result.
    Lt,
    /// `<=`.
    Le,
    /// `>`.
    Gt,
    /// `>=`.
    Ge,
    /// `==`.
    Eq,
    /// `!=`.
    Ne,
}

impl BinOp {
    /// Whether the operator compares, giving an `int`.
    #[must_use]
    pub const fn is_comparison(self) -> bool {
        matches!(
            self,
            Self::Lt | Self::Le | Self::Gt | Self::Ge | Self::Eq | Self::Ne
        )
    }

    /// The operator as written in C.
    #[must_use]
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
            Self::Rem => "%",
            Self::Shl => "<<",
            Self::Shr => ">>",
            Self::And => "&",
            Self::Or => "|",
            Self::Xor => "^",
            Self::Tmul => "tmul",
            Self::Tcons => "tcons",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
            Self::Eq => "==",
            Self::Ne => "!=",
        }
    }
}

/// The member that an expression names.
#[derive(Clone, Copy, Debug)]
pub struct Field {
    /// Its offset in trytes; for a bit-field, that of its storage unit.
    pub offset: i64,
    /// Its bits, for a bit-field.
    pub bits: Option<Bits>,
    /// Whether it is `const`.
    pub is_const: bool,
}

/// A typed expression.
#[derive(Clone, Debug)]
pub struct Expr {
    /// What it computes.
    pub kind: ExprKind,
    /// Its type.
    pub ty: Ty,
    /// Where it is.
    pub pos: Pos,
}

/// The kinds of expression.
#[derive(Clone, Debug)]
pub enum ExprKind {
    /// An integer constant of the expression's type (binary or ternary).
    Int(i128),
    /// A constant of the type `float` or `double`.
    Real(f64),
    /// A constant of the type `__tfloat` or `__tdouble`.
    Ternary(F54),
    /// A string literal: its index in [`Unit::strings`]. An array lvalue.
    Str(usize),
    /// A variable or function. An lvalue (a function designator for functions).
    Var(Rc<Var>),
    /// The address of an array or function: the array-to-pointer and
    /// function-to-pointer conversions.
    Decay(Box<Expr>),
    /// `&a`.
    Addr(Box<Expr>),
    /// `*p`. An lvalue.
    Deref(Box<Expr>),
    /// A member of a structure or union, lvalue or value. An lvalue if the
    /// structure is one.
    Member(Box<Expr>, Field),
    /// A compound literal in a function: an object without a name, given its
    /// value when control gets here. An lvalue.
    Compound(Rc<Var>, Init),
    /// A conversion of the operand to the expression's type.
    Cast(Box<Expr>),
    /// A unary operator.
    Unary(UnOp, Box<Expr>),
    /// A binary operator. For comparisons the operands share a type and the
    /// result is `int`; otherwise both have the expression's type, except
    /// the right operand of a shift.
    Binary(BinOp, Box<Expr>, Box<Expr>),
    /// `p + i × size`: a pointer plus a `long` index, scaled by the size of
    /// the pointed-to type.
    PtrAdd(Box<Expr>, Box<Expr>, i64),
    /// `(p − q) / size`, as a `long`.
    PtrDiff(Box<Expr>, Box<Expr>, i64),
    /// `a && b`, an `int`.
    LogAnd(Box<Expr>, Box<Expr>),
    /// `a || b`, an `int`.
    LogOr(Box<Expr>, Box<Expr>),
    /// `c ? a : b`. `c` is a scalar; `a` and `b` have the expression's type.
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    /// `a, b`.
    Comma(Box<Expr>, Box<Expr>),
    /// `lhs = rhs`, with `rhs` converted to the type of `lhs`.
    Assign(Box<Expr>, Box<Expr>),
    /// `lhs op= rhs`: the left operand is converted to `common`, combined with
    /// `rhs` (already of type `common`, or of any integer type for shifts),
    /// and converted back.
    OpAssign {
        /// The operator.
        op: BinOp,
        /// The object.
        lhs: Box<Expr>,
        /// The operand.
        rhs: Box<Expr>,
        /// The type the operation is done in.
        common: Ty,
    },
    /// `lhs += rhs` or `lhs -= rhs` on a pointer: `rhs` is a `long` and is
    /// scaled by the element size (negated for `-=`).
    PtrOpAssign {
        /// The pointer object.
        lhs: Box<Expr>,
        /// The `long` operand.
        rhs: Box<Expr>,
        /// The signed element size.
        scale: i64,
    },
    /// `++` or `--`, before or after: adds `delta` (the element size for a
    /// pointer, ±1 otherwise).
    IncDec {
        /// The object.
        lhs: Box<Expr>,
        /// What is added.
        delta: i64,
        /// Whether the value is the one before the change (`a++`).
        post: bool,
    },
    /// A call. The callee is a pointer to a function. The arguments are
    /// converted, and default-promoted after the named parameters.
    Call(Box<Expr>, Vec<Expr>),
    /// `__builtin_va_start(ap, last)`: sets `ap` to the address of the first
    /// variadic argument word.
    VaStart(Box<Expr>),
    /// `__builtin_va_arg(ap, type)`: reads the next argument.
    VaArg(Box<Expr>),
    /// `__builtin_thread_pointer()`: what `tp` holds.
    ThreadPointer,
    /// The result of a statement expression is not supported; this node is
    /// a no-op of type `void` (`__builtin_va_end`).
    Nop,
}

impl Expr {
    /// A new expression.
    #[must_use]
    pub const fn new(kind: ExprKind, ty: Ty, pos: Pos) -> Self {
        Self { kind, ty, pos }
    }

    /// The integer value, if the expression is a constant.
    #[must_use]
    pub const fn int(&self) -> Option<i128> {
        match self.kind {
            ExprKind::Int(v) => Some(v),
            _ => None,
        }
    }

    /// The value of a constant of a real type.
    #[must_use]
    pub const fn real(&self) -> Option<f64> {
        match self.kind {
            ExprKind::Real(v) => Some(v),
            _ => None,
        }
    }

    /// The value of a constant of a ternary real type.
    #[must_use]
    pub const fn ternary(&self) -> Option<F54> {
        match self.kind {
            ExprKind::Ternary(v) => Some(v),
            _ => None,
        }
    }

    /// Whether the expression designates an object.
    #[must_use]
    pub fn is_lvalue(&self) -> bool {
        match &self.kind {
            ExprKind::Var(v) => v.ty.func().is_none(),
            ExprKind::Deref(_) | ExprKind::Str(_) | ExprKind::Compound(..) => true,
            ExprKind::Member(s, _) => s.is_lvalue(),
            _ => false,
        }
    }

    /// Whether the object that an lvalue designates is `const`.
    #[must_use]
    pub fn is_const(&self) -> bool {
        match &self.kind {
            ExprKind::Var(v) | ExprKind::Compound(v, _) => v.is_const,
            ExprKind::Deref(p) => matches!(&*p.ty, Type::Ptr(t) if t.is_const()),
            ExprKind::Member(s, f) => f.is_const || s.is_const(),
            _ => false,
        }
    }

    /// The bits of the expression, if it is a bit-field.
    #[must_use]
    pub const fn bits(&self) -> Option<Bits> {
        match &self.kind {
            ExprKind::Member(_, f) => f.bits,
            _ => None,
        }
    }

    /// Checks that the lvalue may be assigned to (C11 §6.3.2.1p1).
    ///
    /// # Errors
    ///
    /// If it is `const`, or has a member that is.
    pub fn check_modifiable(&self, pos: &Pos) -> Result<()> {
        if self.is_const() || self.ty.has_const_member() {
            return Err(Diagnostic::error(pos, "a const object cannot be changed"));
        }
        Ok(())
    }

    /// Checks that the expression is not a bit-field, which `what` cannot have.
    ///
    /// # Errors
    ///
    /// If it is one.
    pub fn check_no_bits(&self, what: &str, pos: &Pos) -> Result<()> {
        if self.bits().is_some() {
            return Err(Diagnostic::error(
                pos,
                format!("{what} cannot have a bit-field as its operand"),
            ));
        }
        Ok(())
    }
}

/// One scalar or structure stored by an initializer, at an offset in the object.
#[derive(Clone, Debug)]
pub struct InitItem {
    /// Offset in trytes.
    pub offset: i64,
    /// The bits, if the place is a bit-field.
    pub bits: Option<Bits>,
    /// The value, converted to the type of the place it initializes.
    pub value: Expr,
}

/// An initializer of a local object.
#[derive(Clone, Debug)]
pub struct Init {
    /// Whether the whole object is first set to zero (for brace lists and strings).
    pub zero: bool,
    /// The values stored, in order.
    pub items: Vec<InitItem>,
}

/// A statement.
#[derive(Clone, Debug)]
pub enum Stmt {
    /// An expression evaluated for its effects.
    Expr(Expr),
    /// A local declaration, with its initializer.
    Decl(Rc<Var>, Option<Init>),
    /// `if`.
    If(Expr, Box<Stmt>, Option<Box<Stmt>>),
    /// `while`.
    While(Expr, Box<Stmt>),
    /// `do … while`.
    DoWhile(Box<Stmt>, Expr),
    /// `for`: initializer, condition, step and body.
    For(Option<Box<Stmt>>, Option<Expr>, Option<Expr>, Box<Stmt>),
    /// `{ … }`.
    Block(Vec<Stmt>),
    /// `return`, with the value converted to the return type.
    Return(Option<Expr>, Pos),
    /// `break`.
    Break,
    /// `continue`.
    Continue,
    /// `goto label`.
    Goto(String, Pos),
    /// `label: statement`.
    Label(String, Box<Stmt>),
    /// `switch`: the controlling expression (promoted), the body, the case
    /// values with their numbers, and whether there is a `default`.
    Switch {
        /// The value switched on.
        value: Expr,
        /// The body.
        body: Box<Stmt>,
        /// The `case` values, each with the number of its [`Stmt::Case`].
        cases: Vec<(i128, usize)>,
        /// The number of the `default` label's [`Stmt::Case`], if there is one.
        default: Option<usize>,
    },
    /// A `case` or `default` label, numbered within its `switch`.
    Case(usize, Box<Stmt>),
    /// `;`.
    Null,
}

/// A constant value in a static initializer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Const {
    /// An integer.
    Int(i128),
    /// The address of a symbol plus an offset.
    Addr(String, i64),
    /// A ternary real.
    Ternary(F54),
}

/// A function definition.
#[derive(Debug)]
pub struct FuncDef {
    /// Its symbol.
    pub label: String,
    /// Its type.
    pub ty: Ty,
    /// The parameters, in order.
    pub params: Vec<Rc<Var>>,
    /// Every local variable, parameters included, indexed by [`Storage::Local`].
    pub locals: Vec<Rc<Var>>,
    /// The body.
    pub body: Vec<Stmt>,
    /// Whether the symbol is local to the file (`static`).
    pub is_static: bool,
    /// Where it is defined.
    pub pos: Pos,
}

/// An object with static storage duration.
#[derive(Debug)]
pub struct GlobalDef {
    /// Its symbol.
    pub label: String,
    /// Its type.
    pub ty: Ty,
    /// Its initial contents: values at offsets, each with the type stored.
    /// `None` means all zeros.
    pub init: Option<Vec<(i64, Ty, Const)>>,
    /// Whether the symbol is local to the file.
    pub is_static: bool,
    /// Whether it is `const`, so it can go in `.rodata`.
    pub is_const: bool,
}

/// A translation unit after analysis.
#[derive(Debug, Default)]
pub struct Unit {
    /// Function definitions, in source order.
    pub funcs: Vec<FuncDef>,
    /// Object definitions, in source order.
    pub globals: Vec<GlobalDef>,
    /// String literals, by index; each is stored with a final 0.
    pub strings: Vec<Vec<u8>>,
}

impl Unit {
    /// The tree as indented text, for `--emit=ast`.
    #[must_use]
    pub fn dump(&self) -> String {
        let mut s = String::new();
        for (i, octets) in self.strings.iter().enumerate() {
            let _ = writeln!(s, "string {i} = {}", crate::lex::quote(octets));
        }
        for g in &self.globals {
            let _ = write!(s, "global {}: {}", g.label, g.ty);
            if let Some(init) = &g.init {
                s.push_str(" =");
                for (off, ty, c) in init {
                    let _ = match c {
                        Const::Int(v) => write!(s, " [{off}] ({ty}) {v}"),
                        Const::Addr(l, o) => write!(s, " [{off}] ({ty}) &{l}{o:+}"),
                        Const::Ternary(v) => write!(s, " [{off}] ({ty}) {}", v.integer()),
                    };
                }
            }
            s.push('\n');
        }
        for f in &self.funcs {
            let _ = writeln!(s, "function {}: {}", f.label, f.ty);
            for st in &f.body {
                stmt(&mut s, st, 1);
            }
        }
        s
    }
}

fn indent(s: &mut String, depth: usize) {
    for _ in 0..depth {
        s.push_str("  ");
    }
}

fn stmt(s: &mut String, st: &Stmt, d: usize) {
    indent(s, d);
    match st {
        Stmt::Expr(e) => {
            let _ = writeln!(s, "expr {}", expr(e));
        }
        Stmt::Decl(v, init) => {
            let _ = write!(s, "decl {}: {}", v.name, v.ty);
            if let Some(init) = init {
                s.push_str(if init.zero { " = zero" } else { " =" });
                s.push_str(&items(init));
            }
            s.push('\n');
        }
        Stmt::If(c, a, b) => {
            let _ = writeln!(s, "if {}", expr(c));
            stmt(s, a, d + 1);
            if let Some(b) = b {
                indent(s, d);
                s.push_str("else\n");
                stmt(s, b, d + 1);
            }
        }
        Stmt::While(c, b) => {
            let _ = writeln!(s, "while {}", expr(c));
            stmt(s, b, d + 1);
        }
        Stmt::DoWhile(b, c) => {
            s.push_str("do\n");
            stmt(s, b, d + 1);
            indent(s, d);
            let _ = writeln!(s, "while {}", expr(c));
        }
        Stmt::For(i, c, st, b) => {
            let opt = |e: &Option<Expr>| e.as_ref().map_or(String::new(), expr);
            let _ = writeln!(s, "for ; {} ; {}", opt(c), opt(st));
            if let Some(i) = i {
                stmt(s, i, d + 2);
            }
            stmt(s, b, d + 1);
        }
        Stmt::Block(v) => {
            s.push_str("{\n");
            for st in v {
                stmt(s, st, d + 1);
            }
            indent(s, d);
            s.push_str("}\n");
        }
        Stmt::Return(e, _) => {
            let _ = writeln!(s, "return {}", e.as_ref().map_or(String::new(), expr));
        }
        Stmt::Break => s.push_str("break\n"),
        Stmt::Continue => s.push_str("continue\n"),
        Stmt::Goto(l, _) => {
            let _ = writeln!(s, "goto {l}");
        }
        Stmt::Label(l, b) => {
            let _ = writeln!(s, "label {l}");
            stmt(s, b, d + 1);
        }
        Stmt::Switch {
            value,
            body,
            cases,
            default,
        } => {
            let _ = write!(s, "switch {}", expr(value));
            for (v, n) in cases {
                let _ = write!(s, " {v}->#{n}");
            }
            if let Some(n) = default {
                let _ = write!(s, " default->#{n}");
            }
            s.push('\n');
            stmt(s, body, d + 1);
        }
        Stmt::Case(n, b) => {
            let _ = writeln!(s, "case #{n}");
            stmt(s, b, d + 1);
        }
        Stmt::Null => s.push_str(";\n"),
    }
}

/// The values of an initializer, each after its offset and bits.
fn items(init: &Init) -> String {
    let mut s = String::new();
    for it in &init.items {
        let _ = write!(s, " [{}{}] {}", it.offset, bits(it.bits), expr(&it.value));
    }
    s
}

/// `:first+width` for a bit-field, else nothing.
fn bits(b: Option<Bits>) -> String {
    b.map_or(String::new(), |b| format!(":{}+{}", b.shift, b.width))
}

/// An expression as a compact S-expression with types.
#[must_use]
pub fn expr(e: &Expr) -> String {
    let inner = match &e.kind {
        ExprKind::Int(v) => return format!("{v}:{}", e.ty),
        ExprKind::Real(v) => return format!("{v:?}:{}", e.ty),
        ExprKind::Ternary(v) => return format!("real {}:{}", v.integer(), e.ty),
        ExprKind::Str(i) => format!("string {i}"),
        ExprKind::Var(v) => return v.name.clone(),
        ExprKind::Decay(a) => format!("decay {}", expr(a)),
        ExprKind::Addr(a) => format!("& {}", expr(a)),
        ExprKind::Deref(a) => format!("* {}", expr(a)),
        ExprKind::Member(a, f) => format!("member {} +{}{}", expr(a), f.offset, bits(f.bits)),
        ExprKind::Compound(v, init) => format!("literal {}{}", v.name, items(init)),
        ExprKind::Cast(a) => format!("cast {}", expr(a)),
        ExprKind::Unary(op, a) => format!("{op:?} {}", expr(a)),
        ExprKind::Binary(op, a, b) => format!("{} {} {}", op.symbol(), expr(a), expr(b)),
        ExprKind::PtrAdd(a, b, n) => format!("ptr+ {} {} *{n}", expr(a), expr(b)),
        ExprKind::PtrDiff(a, b, n) => format!("ptr- {} {} /{n}", expr(a), expr(b)),
        ExprKind::LogAnd(a, b) => format!("&& {} {}", expr(a), expr(b)),
        ExprKind::LogOr(a, b) => format!("|| {} {}", expr(a), expr(b)),
        ExprKind::Cond(c, a, b) => format!("? {} {} {}", expr(c), expr(a), expr(b)),
        ExprKind::Comma(a, b) => format!(", {} {}", expr(a), expr(b)),
        ExprKind::Assign(a, b) => format!("= {} {}", expr(a), expr(b)),
        ExprKind::OpAssign {
            op,
            lhs,
            rhs,
            common,
        } => {
            format!("{}= {} {} in {common}", op.symbol(), expr(lhs), expr(rhs))
        }
        ExprKind::PtrOpAssign { lhs, rhs, scale } => {
            format!("ptr+= {} {} *{scale}", expr(lhs), expr(rhs))
        }
        ExprKind::IncDec { lhs, delta, post } => {
            format!(
                "{} {} {delta:+}",
                if *post { "post" } else { "pre" },
                expr(lhs)
            )
        }
        ExprKind::Call(f, args) => {
            let args: Vec<String> = args.iter().map(expr).collect();
            format!("call {} {}", expr(f), args.join(" "))
        }
        ExprKind::VaStart(a) => format!("va_start {}", expr(a)),
        ExprKind::VaArg(a) => format!("va_arg {}", expr(a)),
        ExprKind::ThreadPointer => "thread pointer".into(),
        ExprKind::Nop => "nop".into(),
    };
    format!("({inner}):{}", e.ty)
}
