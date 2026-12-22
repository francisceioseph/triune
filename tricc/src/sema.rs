//! Semantic analysis: the types of expressions, implicit conversions and
//! constant folding (C11 §6.3 and §6.5, with the Tri-C rules of spec §11.7).
//!
//! The parser calls these functions as it builds each expression, because C
//! needs types while it parses (`sizeof`, array sizes, `case` labels).

use tisa::real::{self, F54, Format};

use crate::ast::{BinOp, Const, Expr, ExprKind, Storage, UnOp};
use crate::diag::{Diagnostic, Pos, Result};
use crate::parse::Parser;
use crate::types::{Ty, Type, basic, qualify, same, unqual};

/// `v` reduced to the range of the integer or pointer type `ty`, as a
/// conversion to it does (C11 §6.3.1.3, spec §11.7).
#[must_use]
pub fn wrap(v: i128, ty: &Type) -> i128 {
    if ty.is_ternary() {
        tisa::ternary::wrap(v, ty.trits())
    } else if matches!(ty, Type::Bool) {
        i128::from(v != 0)
    } else if ty.is_binary() {
        let n = u32::from(ty.bits());
        let m = v.rem_euclid(1 << n);
        if ty.is_signed() && m >= 1 << (n - 1) {
            m - (1 << n)
        } else {
            m
        }
    } else {
        tisa::ternary::wrap(v, 27)
    }
}

/// The bits of `v` in the real type `ty`: those of a `float`, or of a
/// `double`. There is one NaN.
#[must_use]
pub fn real_bits(v: f64, ty: &Type) -> u64 {
    if matches!(ty, Type::Float) {
        if v.is_nan() {
            return 0x7fc0_0000;
        }
        #[allow(clippy::cast_possible_truncation)]
        return (v as f32).to_bits().into();
    }
    if v.is_nan() {
        0x7ff8 << 48
    } else {
        v.to_bits()
    }
}

/// A constant converted between arithmetic types, one of them real
/// (C11 §6.3.1.4 and §6.3.1.5). Values outside the target give the nearest
/// ones, as the runtime does.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::float_cmp
)]
fn convert_real(kind: &ExprKind, to: &Type) -> Option<ExprKind> {
    let v = match *kind {
        ExprKind::Real(v) => v,
        ExprKind::Int(v) if matches!(to, Type::Float) => {
            return Some(ExprKind::Real((v as f32).into()));
        }
        ExprKind::Int(v) => return Some(ExprKind::Real(v as f64)),
        _ => return None,
    };
    Some(match to {
        Type::Float => ExprKind::Real((v as f32).into()),
        Type::Double => ExprKind::Real(v),
        Type::Bool => ExprKind::Int((v != 0.0).into()),
        _ => {
            // As a 64-bit integer first, then wrapped to the type.
            let unsigned = matches!(to, Type::ULong | Type::ULongLong);
            let whole = match (v.is_nan(), unsigned) {
                (true, true) => u64::MAX.into(),
                (true, false) => i64::MAX.into(),
                (false, true) => (v as u64).into(),
                (false, false) => i128::from(v as i64),
            };
            ExprKind::Int(wrap(whole, to))
        }
    })
}

/// A constant converted between arithmetic types, one of them a ternary real.
/// What a type cannot hold gives the nearest that it can, as at run time.
fn convert_ternary(kind: &ExprKind, to: &Type) -> Option<ExprKind> {
    let format = to.real_format();
    let v = match (kind, format) {
        (ExprKind::Int(v), Some(f)) => {
            return Some(ExprKind::Ternary(real::from_integer(*v, f)));
        }
        (ExprKind::Real(v), Some(f)) => {
            return Some(ExprKind::Ternary(real::from_f64(*v).cut(f)));
        }
        (ExprKind::Ternary(v), Some(f)) => return Some(ExprKind::Ternary(v.cut(f))),
        (ExprKind::Ternary(v), None) => *v,
        _ => return None,
    };
    Some(match to {
        Type::Float => ExprKind::Real(real::to_f32(v).into()),
        Type::Double => ExprKind::Real(real::to_f64(v)),
        _ => {
            // To a word, or to 64 bits, and then wrapped to the type.
            let (least, most) = if to.is_pair() {
                to.range()
            } else {
                Type::Tword.range()
            };
            let whole = real::to_integer(v).unwrap_or(most).clamp(least, most);
            ExprKind::Int(wrap(whole, to))
        }
    })
}

/// Whether `e` is an integer constant that the ternary real type `ty` holds.
fn is_held(e: &Expr, ty: &Type) -> bool {
    let (Some(v), Some(f)) = (e.int(), ty.real_format()) else {
        return false;
    };
    real::to_integer(real::from_integer(v, f)) == Some(v)
}

/// Whether a value of `e` becomes one of the ternary real type `ty` without a
/// cast: it is an integer or a ternary real, and stays the same (spec §11.7).
fn becomes(e: &Expr, ty: &Type) -> bool {
    match &*e.ty {
        Type::TFloat => true,
        Type::TDouble => matches!(ty, Type::TDouble),
        t if t.is_pair() || matches!(t, Type::Tword) => {
            t.is_integer() && (matches!(ty, Type::TDouble) || is_held(e, ty))
        }
        t => t.is_integer(),
    }
}

/// The error for a conversion that can lose a value, to or from a ternary real.
fn needs_cast(from: &Type, to: &Type, pos: &Pos) -> Diagnostic {
    let hint = if matches!((from, to), (Type::TDouble, Type::TFloat)) {
        ", or the suffix tf for a constant"
    } else {
        ""
    };
    Diagnostic::error(
        pos,
        format!("{from} to {to} may lose its value: write a cast, ({to})x{hint}"),
    )
}

/// Whether `e` is a null pointer constant: an integer constant 0, or one
/// cast to `void *`.
fn is_null(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Int(0) => e.ty.is_integer() || matches!(&*e.ty, Type::Ptr(t) if t.is_void()),
        _ => false,
    }
}

impl Parser {
    /// The array-to-pointer and function-to-pointer conversions.
    pub(crate) fn decay(e: Expr) -> Expr {
        match &*e.ty {
            Type::Array(t, _) => {
                let ty = basic::ptr(qualify(t, e.is_const()));
                let pos = e.pos.clone();
                Expr::new(ExprKind::Decay(Box::new(e)), ty, pos)
            }
            Type::Func(_) => {
                let ty = basic::ptr(e.ty.clone());
                let pos = e.pos.clone();
                Expr::new(ExprKind::Decay(Box::new(e)), ty, pos)
            }
            _ => e,
        }
    }

    /// Converts `e` to `ty`, folding constants. The conversion is assumed to
    /// be allowed.
    pub(crate) fn convert(e: Expr, ty: &Ty) -> Expr {
        if same(&e.ty, ty) && !ty.is_struct() {
            return Expr::new(e.kind, ty.clone(), e.pos);
        }
        if ty.is_void() {
            let pos = e.pos.clone();
            return Expr::new(ExprKind::Cast(Box::new(e)), ty.clone(), pos);
        }
        if matches!(&**ty, Type::Bool) && (e.ty.is_real() || e.ty.is_ternary_real()) {
            return Self::convert(Self::truth(e), ty);
        }
        if ty.is_ternary_real() || e.ty.is_ternary_real() {
            let pos = e.pos.clone();
            let kind = convert_ternary(&e.kind, ty).unwrap_or_else(|| ExprKind::Cast(Box::new(e)));
            return Expr::new(kind, ty.clone(), pos);
        }
        if ty.is_real() || e.ty.is_real() {
            let pos = e.pos.clone();
            let kind = convert_real(&e.kind, ty).unwrap_or_else(|| ExprKind::Cast(Box::new(e)));
            return Expr::new(kind, ty.clone(), pos);
        }
        if let (Some(v), true) = (e.int(), ty.is_scalar()) {
            return Expr::new(ExprKind::Int(wrap(v, ty)), ty.clone(), e.pos);
        }
        let pos = e.pos.clone();
        Expr::new(ExprKind::Cast(Box::new(e)), ty.clone(), pos)
    }

    /// The integer promotions (C11 §6.3.1.1): binary types narrower than
    /// `int` become `int`. Ternary types are not promoted.
    pub(crate) fn promote(e: Expr) -> Expr {
        // A bit-field whose values all fit an `int` is one.
        if let (Some(b), true) = (e.bits(), e.ty.rank() <= Type::Int.rank()) {
            if e.ty.is_signed() || b.width < 32 {
                return Self::convert(e, &basic::int());
            }
        }
        if e.ty.is_binary() && e.ty.rank() < Type::Int.rank() {
            Self::convert(e, &basic::int())
        } else {
            e
        }
    }

    /// A scalar as a condition: a real one is compared with 0.
    pub(crate) fn truth(e: Expr) -> Expr {
        let zero = if e.ty.is_ternary_real() {
            ExprKind::Ternary(F54::ZERO)
        } else if e.ty.is_real() {
            ExprKind::Real(0.0)
        } else {
            return e;
        };
        let (ty, pos) = (e.ty.clone(), e.pos.clone());
        let zero = Expr::new(zero, ty, pos.clone());
        let kind = ExprKind::Binary(BinOp::Ne, Box::new(e), Box::new(zero));
        fold(Expr::new(kind, basic::int(), pos))
    }

    /// The common type of two arithmetic operands (C11 §6.3.1.8), and the
    /// operands converted to it. When one operand is ternary, the result is
    /// ternary: a binary operand converts to it if it is a constant that
    /// fits, or if it has at most 32 bits, and then the result is at least
    /// `__tword`, which holds every such value (spec §11.7, ADR-0049).
    pub(crate) fn usual(a: Expr, b: Expr, pos: &Pos) -> Result<(Expr, Expr, Ty)> {
        if !a.ty.is_arithmetic() || !b.ty.is_arithmetic() {
            return Err(Diagnostic::error(pos, "operands must have arithmetic type"));
        }
        if a.ty.is_ternary_real() || b.ty.is_ternary_real() {
            if a.ty.is_real() || b.ty.is_real() {
                return Err(no_mix(&a.ty, &b.ty, pos));
            }
            let is_double = |e: &Expr| matches!(*e.ty, Type::TDouble);
            let ty = if is_double(&a) || is_double(&b) {
                basic::tdouble()
            } else {
                basic::tfloat()
            };
            for e in [&a, &b] {
                if !becomes(e, &ty) {
                    return Err(needs_cast(&e.ty, &ty, &e.pos));
                }
            }
            return Ok((Self::convert(a, &ty), Self::convert(b, &ty), ty));
        }
        if a.ty.is_real() || b.ty.is_real() {
            if a.ty.is_ternary() || b.ty.is_ternary() {
                return Err(no_mix(&a.ty, &b.ty, pos));
            }
            let is_double = |e: &Expr| matches!(*e.ty, Type::Double);
            let ty = if is_double(&a) || is_double(&b) {
                basic::double()
            } else {
                basic::float()
            };
            return Ok((Self::convert(a, &ty), Self::convert(b, &ty), ty));
        }
        if a.ty.is_ternary() || b.ty.is_ternary() {
            let mut ty = match (a.ty.is_ternary(), b.ty.is_ternary()) {
                (true, true) => {
                    if a.ty.rank() >= b.ty.rank() {
                        a.ty.clone()
                    } else {
                        b.ty.clone()
                    }
                }
                (true, false) => a.ty.clone(),
                _ => b.ty.clone(),
            };
            let widens = |e: &Expr| !e.ty.is_ternary() && e.int().is_none() && fits_word(&e.ty);
            if widens(&a) || widens(&b) {
                ty = basic::tword();
            }
            let a = Self::to_ternary(a, &ty)?;
            let b = Self::to_ternary(b, &ty)?;
            return Ok((a, b, ty));
        }
        let a = Self::promote(a);
        let b = Self::promote(b);
        let ty = common_binary(&a.ty, &b.ty);
        Ok((Self::convert(a, &ty), Self::convert(b, &ty), ty))
    }

    /// Converts an operand to the ternary type `ty`: a ternary operand
    /// directly; a binary one if it is a constant that fits, or if it has
    /// at most 32 bits and `ty` is `__tword` (ADR-0049).
    fn to_ternary(e: Expr, ty: &Ty) -> Result<Expr> {
        if e.ty.is_ternary() {
            return Ok(Self::convert(e, ty));
        }
        match e.int() {
            Some(v) if v >= ty.range().0 && v <= ty.range().1 => Ok(Self::convert(e, ty)),
            Some(v) => Err(Diagnostic::error(
                &e.pos,
                format!("the constant {v} does not fit {ty}"),
            )),
            None if fits_word(&e.ty) && matches!(**ty, Type::Tword) => Ok(Self::convert(e, ty)),
            None if fits_word(&e.ty) => Err(Diagnostic::error(
                &e.pos,
                format!("{} to {ty} may not fit: write a cast", e.ty),
            )),
            None => Err(Diagnostic::error(
                &e.pos,
                format!(
                    "{} to {ty} may not fit: write a cast, such as ({ty})x",
                    e.ty
                ),
            )),
        }
    }

    /// Converts a choice between constants (`is_choice`) to the ternary type
    /// `ty`, which each of the constants must fit (ADR-0060).
    fn choice_to_ternary(e: Expr, ty: &Ty) -> Result<Expr> {
        match e.kind {
            ExprKind::Cond(c, a, b) => {
                let a = Self::choice_to_ternary(*a, ty)?;
                let b = Self::choice_to_ternary(*b, ty)?;
                let kind = ExprKind::Cond(c, Box::new(a), Box::new(b));
                Ok(Expr::new(kind, ty.clone(), e.pos))
            }
            _ => Self::to_ternary(e, ty),
        }
    }

    /// Converts `e` as by assignment to an object of type `ty` (C11 §6.5.16.1),
    /// or reports why it cannot be. `what` names the context in errors.
    pub(crate) fn assign_convert(&mut self, e: Expr, ty: &Ty, what: &str) -> Result<Expr> {
        let e = Self::decay(e);
        let pos = e.pos.clone();
        if ty.is_arithmetic()
            && e.ty.is_arithmetic()
            && (ty.is_ternary_real() || e.ty.is_ternary_real())
        {
            if ty.is_real() || e.ty.is_real() {
                return Err(no_mix(&e.ty, ty, &pos));
            }
            if !ty.is_ternary_real() || !becomes(&e, ty) {
                return Err(needs_cast(&e.ty, ty, &pos));
            }
            return Ok(Self::convert(e, ty));
        }
        if ty.is_arithmetic() && e.ty.is_arithmetic() && (ty.is_real() || e.ty.is_real()) {
            if ty.is_ternary() || e.ty.is_ternary() {
                return Err(no_mix(&e.ty, ty, &pos));
            }
            return Ok(Self::convert(e, ty));
        }
        if ty.is_integer() && e.ty.is_integer() {
            if ty.is_ternary() != e.ty.is_ternary() {
                if ty.is_ternary() {
                    return if is_choice(&e) {
                        Self::choice_to_ternary(e, ty)
                    } else {
                        Self::to_ternary(e, ty)
                    };
                }
                if e.int().is_none() {
                    return Err(Diagnostic::error(
                        &pos,
                        format!(
                            "{what}: {} to {ty} may lose its value: write a cast, ({ty})x",
                            e.ty
                        ),
                    ));
                }
            }
            return Ok(Self::convert(e, ty));
        }
        if matches!(&**ty, Type::Bool) && e.ty.is_ptr() {
            return Ok(Self::convert(e, ty));
        }
        if let Type::Ptr(target) = &**ty {
            if is_null(&e) {
                return Ok(Self::convert(e, ty));
            }
            if let Type::Ptr(source) = &*e.ty {
                let (to, from) = (unqual(target), unqual(source));
                if !(to.is_void() || from.is_void() || same(&to, &from)) {
                    self.warnings.push(Diagnostic::warning(
                        &pos,
                        format!("{what}: converting {} to {ty}", e.ty),
                    ));
                } else if source.is_const() && !target.is_const() {
                    self.warnings.push(Diagnostic::warning(
                        &pos,
                        format!("{what}: converting {} to {ty} loses const", e.ty),
                    ));
                }
                return Ok(Self::convert(e, ty));
            }
            return Err(Diagnostic::error(
                &pos,
                format!("{what}: cannot convert {} to {ty}", e.ty),
            ));
        }
        if ty.is_struct() && same(ty, &e.ty) {
            return Ok(e);
        }
        Err(Diagnostic::error(
            &pos,
            format!("{what}: cannot convert {} to {ty}", e.ty),
        ))
    }

    /// An explicit cast (C11 §6.5.4).
    pub(crate) fn cast(e: Expr, ty: &Ty, pos: &Pos) -> Result<Expr> {
        let e = Self::decay(e);
        if ty.is_void() {
            return Ok(Expr::new(
                ExprKind::Cast(Box::new(e)),
                ty.clone(),
                pos.clone(),
            ));
        }
        if !ty.is_scalar() || !e.ty.is_scalar() {
            return Err(Diagnostic::error(
                pos,
                format!("cannot cast {} to {ty}", e.ty),
            ));
        }
        let is_real = |t: &Ty| t.is_real() || t.is_ternary_real();
        if ty.is_ptr() && is_real(&e.ty) || is_real(ty) && e.ty.is_ptr() {
            return Err(Diagnostic::error(
                pos,
                format!("cannot cast {} to {ty}", e.ty),
            ));
        }
        // A pointer is an address, one word: it converts to and from
        // `__tword` unchanged (spec §11.7), but not to a narrower ternary type.
        let word = |t: &Ty| matches!(**t, Type::Tword);
        if ty.is_ptr() && e.ty.is_ternary() && !word(&e.ty)
            || ty.is_ternary() && !word(ty) && e.ty.is_ptr()
        {
            return Err(Diagnostic::error(
                pos,
                format!("cannot cast {} to {ty}: cast through an integer type", e.ty),
            ));
        }
        let mut e = Self::convert(e, ty);
        e.pos = pos.clone();
        // An address that is a number, as in `offsetof`, is a constant.
        if let (true, Some(Const::Int(v))) = (ty.is_integer(), const_value(&e)) {
            e.kind = ExprKind::Int(v);
        }
        Ok(e)
    }

    /// A unary operator applied to `e`.
    pub(crate) fn unary(op: UnOp, e: Expr, pos: &Pos) -> Result<Expr> {
        let e = Self::decay(e);
        if op == UnOp::LogNot {
            if !e.ty.is_scalar() {
                return Err(Diagnostic::error(pos, "! needs a scalar operand"));
            }
            let e = Self::truth(e);
            if let Some(v) = e.int() {
                return Ok(Expr::new(
                    ExprKind::Int(i128::from(v == 0)),
                    basic::int(),
                    pos.clone(),
                ));
            }
            return Ok(Expr::new(
                ExprKind::Unary(op, Box::new(e)),
                basic::int(),
                pos.clone(),
            ));
        }
        if op == UnOp::Neg && (e.ty.is_real() || e.ty.is_ternary_real()) {
            let ty = e.ty.clone();
            let kind = match e.kind {
                ExprKind::Real(v) => ExprKind::Real(-v),
                ExprKind::Ternary(v) => ExprKind::Ternary(real::sub(F54::ZERO, v, Format::F54)),
                _ => ExprKind::Unary(op, Box::new(e)),
            };
            return Ok(Expr::new(kind, ty, pos.clone()));
        }
        if !e.ty.is_integer() {
            return Err(Diagnostic::error(pos, "operand must have integer type"));
        }
        let e = Self::promote(e);
        let ty = e.ty.clone();
        if let Some(v) = e.int() {
            let r = match op {
                UnOp::Neg => -v,
                _ if ty.is_ternary() => -v,
                _ => !v,
            };
            return Ok(Expr::new(ExprKind::Int(wrap(r, &ty)), ty, pos.clone()));
        }
        Ok(Expr::new(ExprKind::Unary(op, Box::new(e)), ty, pos.clone()))
    }

    /// A binary operator applied to `a` and `b`, including pointer
    /// arithmetic and comparisons.
    pub(crate) fn binary(&mut self, op: BinOp, a: Expr, b: Expr, pos: &Pos) -> Result<Expr> {
        let a = Self::decay(a);
        let b = Self::decay(b);
        match op {
            BinOp::Add | BinOp::Sub if a.ty.is_ptr() || b.ty.is_ptr() => {
                return Self::pointer_arith(op, a, b, pos);
            }
            BinOp::Shl | BinOp::Shr => {
                if !a.ty.is_integer() || !b.ty.is_integer() {
                    return Err(Diagnostic::error(pos, "shift operands must be integers"));
                }
                let a = Self::promote(a);
                let b = Self::promote(b);
                let ty = a.ty.clone();
                return Ok(fold(Expr::new(
                    ExprKind::Binary(op, Box::new(a), Box::new(b)),
                    ty,
                    pos.clone(),
                )));
            }
            _ if op.is_comparison() && (a.ty.is_ptr() || b.ty.is_ptr()) => {
                let (a, b) = if a.ty.is_ptr() && b.ty.is_ptr() {
                    let (Type::Ptr(x), Type::Ptr(y)) = (&*a.ty, &*b.ty) else {
                        unreachable!()
                    };
                    if !(x.is_void() || y.is_void() || same(&unqual(x), &unqual(y))) {
                        self.warnings.push(Diagnostic::warning(
                            pos,
                            format!("comparing {} with {}", a.ty, b.ty),
                        ));
                    }
                    let ty = a.ty.clone();
                    (a, Self::convert(b, &ty))
                } else if a.ty.is_ptr() && is_null(&b) {
                    let ty = a.ty.clone();
                    (a, Self::convert(b, &ty))
                } else if b.ty.is_ptr() && is_null(&a) {
                    let ty = b.ty.clone();
                    (Self::convert(a, &ty), b)
                } else {
                    return Err(Diagnostic::error(
                        pos,
                        format!("cannot compare {} with {}", a.ty, b.ty),
                    ));
                };
                return Ok(Expr::new(
                    ExprKind::Binary(op, Box::new(a), Box::new(b)),
                    basic::int(),
                    pos.clone(),
                ));
            }
            _ => {}
        }
        if matches!(op, BinOp::And | BinOp::Or | BinOp::Xor)
            && a.ty.is_integer()
            && b.ty.is_integer()
            && a.ty.is_ternary() != b.ty.is_ternary()
            && (if a.ty.is_ternary() { &b } else { &a }).int().is_none()
        {
            let sym = match op {
                BinOp::And => "&",
                BinOp::Or => "|",
                _ => "^",
            };
            return Err(Diagnostic::error(
                pos,
                format!(
                    "{sym} means one thing for binary values and another for ternary ones, and {} mixes with {}: cast one side, to (__tword) for the tritwise operation or to (int) for the bitwise one",
                    a.ty, b.ty
                ),
            ));
        }
        let (a, b, ty) = Self::usual(a, b, pos)?;
        let of_reals = matches!(op, BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div);
        if (ty.is_real() || ty.is_ternary_real()) && !of_reals && !op.is_comparison() {
            return Err(Diagnostic::error(
                pos,
                format!("{} needs integers, not {ty}", op.symbol()),
            ));
        }
        if matches!(op, BinOp::Tmul | BinOp::Tcons) && !ty.is_ternary() {
            return Err(Diagnostic::error(
                pos,
                "this built-in needs ternary operands",
            ));
        }
        let result = if op.is_comparison() { basic::int() } else { ty };
        if matches!(op, BinOp::Div | BinOp::Rem) && b.int() == Some(0) {
            self.warnings
                .push(Diagnostic::warning(pos, "division by zero"));
            return Ok(Expr::new(
                ExprKind::Binary(op, Box::new(a), Box::new(b)),
                result,
                pos.clone(),
            ));
        }
        Ok(fold(Expr::new(
            ExprKind::Binary(op, Box::new(a), Box::new(b)),
            result,
            pos.clone(),
        )))
    }

    fn pointer_arith(op: BinOp, a: Expr, b: Expr, pos: &Pos) -> Result<Expr> {
        let elem = |t: &Ty| -> Result<i64> {
            let base = t.base().expect("a pointer");
            if !base.is_complete() && !base.is_void() {
                return Err(Diagnostic::error(
                    pos,
                    format!("arithmetic on a pointer to incomplete {base}"),
                ));
            }
            // GNU C lets void * count in trytes; so does tricc.
            Ok(base.size().max(1))
        };
        if a.ty.is_ptr() && b.ty.is_ptr() {
            if op != BinOp::Sub {
                return Err(Diagnostic::error(pos, "cannot add two pointers"));
            }
            let size = elem(&a.ty)?;
            return Ok(Expr::new(
                ExprKind::PtrDiff(Box::new(a), Box::new(b), size),
                // `ptrdiff_t` is `int` (spec §11.1, ADR-0050).
                basic::int(),
                pos.clone(),
            ));
        }
        let (p, i) = if a.ty.is_ptr() { (a, b) } else { (b, a) };
        if !i.ty.is_integer() {
            return Err(Diagnostic::error(
                pos,
                "a pointer can only be offset by an integer",
            ));
        }
        if op == BinOp::Sub && !p.ty.is_ptr() {
            return Err(Diagnostic::error(
                pos,
                "cannot subtract a pointer from an integer",
            ));
        }
        let size = elem(&p.ty)?;
        let scale = if op == BinOp::Sub { -size } else { size };
        let ty = p.ty.clone();
        Ok(Expr::new(
            ExprKind::PtrAdd(Box::new(p), Box::new(i), scale),
            ty,
            pos.clone(),
        ))
    }

    /// The type of `c ? a : b` and its operands converted to it.
    pub(crate) fn cond_expr(c: Expr, a: Expr, b: Expr, pos: &Pos) -> Result<Expr> {
        let c = Self::decay(c);
        if !c.ty.is_scalar() {
            return Err(Diagnostic::error(&c.pos, "the condition must be a scalar"));
        }
        let c = Self::truth(c);
        let a = Self::decay(a);
        let b = Self::decay(b);
        let (a, b, ty) = if a.ty.is_arithmetic() && b.ty.is_arithmetic() {
            Self::usual(a, b, pos)?
        } else if a.ty.is_void() && b.ty.is_void() {
            let ty = a.ty.clone();
            (a, b, ty)
        } else if a.ty.is_ptr() && (b.ty.is_ptr() || is_null(&b)) {
            let ty = if matches!(&*b.ty, Type::Ptr(t) if t.is_void()) && !is_null(&b) {
                b.ty.clone()
            } else {
                a.ty.clone()
            };
            // It points to const if either does (C11 §6.5.15p6).
            let points_to_const = |e: &Expr| e.ty.base().is_some_and(|t| t.is_const());
            let is_const = points_to_const(&a) || points_to_const(&b);
            let ty = basic::ptr(qualify(ty.base().expect("a pointer"), is_const));
            (Self::convert(a, &ty), Self::convert(b, &ty), ty)
        } else if b.ty.is_ptr() && is_null(&a) {
            let ty = b.ty.clone();
            (Self::convert(a, &ty), b, ty)
        } else if a.ty.is_struct() && same(&a.ty, &b.ty) {
            let ty = a.ty.clone();
            (a, b, ty)
        } else {
            return Err(Diagnostic::error(
                pos,
                format!("the branches have types {} and {}", a.ty, b.ty),
            ));
        };
        if let Some(v) = c.int() {
            let constant =
                |e: &Expr| e.int().is_some() || e.real().is_some() || e.ternary().is_some();
            if constant(&a) && constant(&b) {
                return Ok(if v != 0 { a } else { b });
            }
        }
        Ok(Expr::new(
            ExprKind::Cond(Box::new(c), Box::new(a), Box::new(b)),
            ty,
            pos.clone(),
        ))
    }

    /// Evaluates an integer constant expression.
    pub(crate) fn const_int(e: &Expr) -> Result<i128> {
        match const_value(e) {
            Some(Const::Int(v)) if e.ty.is_integer() => Ok(v),
            _ => Err(Diagnostic::error(
                &e.pos,
                "expected an integer constant expression",
            )),
        }
    }
}

/// The common type of two promoted binary integer types (C11 §6.3.1.8).
fn common_binary(a: &Ty, b: &Ty) -> Ty {
    if same(a, b) {
        return a.clone();
    }
    let (sa, sb) = (a.is_signed(), b.is_signed());
    if sa == sb {
        return if a.rank() >= b.rank() {
            a.clone()
        } else {
            b.clone()
        };
    }
    let (s, u) = if sa { (a, b) } else { (b, a) };
    if u.rank() >= s.rank() {
        u.clone()
    } else if s.size() > u.size() {
        s.clone()
    } else {
        s.to_unsigned()
    }
}

/// Folds a binary operation whose operands are both constants.
fn fold(e: Expr) -> Expr {
    let ExprKind::Binary(op, a, b) = &e.kind else {
        return e;
    };
    if let (Some(x), Some(y)) = (a.real(), b.real()) {
        return match fold_real(*op, x, y, &a.ty) {
            Some(kind) => Expr::new(kind, e.ty, e.pos),
            None => e,
        };
    }
    if let (Some(x), Some(y)) = (a.ternary(), b.ternary()) {
        return match fold_ternary_real(*op, x, y, &a.ty) {
            Some(kind) => Expr::new(kind, e.ty, e.pos),
            None => e,
        };
    }
    let (Some(x), Some(y)) = (a.int(), b.int()) else {
        return e;
    };
    let ty = &a.ty;
    let v = if ty.is_ternary() {
        fold_ternary(*op, x, y)
    } else {
        fold_binary(*op, x, y, ty)
    };
    match v {
        Some(v) => {
            let v = if op.is_comparison() {
                v
            } else {
                wrap(v, &e.ty)
            };
            Expr::new(ExprKind::Int(v), e.ty, e.pos)
        }
        None => e,
    }
}

/// An operator on real constants, with one rounding to the type `ty`. The
/// double nearest to a sum, a product or a quotient of two floats rounds to
/// the float nearest to it, for it has more than twice the bits.
#[allow(clippy::cast_possible_truncation, clippy::float_cmp)]
fn fold_real(op: BinOp, x: f64, y: f64, ty: &Type) -> Option<ExprKind> {
    let v = match op {
        BinOp::Add => x + y,
        BinOp::Sub => x - y,
        BinOp::Mul => x * y,
        BinOp::Div => x / y,
        _ => {
            let yes = match op {
                BinOp::Lt => x < y,
                BinOp::Le => x <= y,
                BinOp::Gt => x > y,
                BinOp::Ge => x >= y,
                BinOp::Eq => x == y,
                BinOp::Ne => x != y,
                _ => return None,
            };
            return Some(ExprKind::Int(yes.into()));
        }
    };
    Some(ExprKind::Real(if matches!(ty, Type::Float) {
        (v as f32).into()
    } else {
        v
    }))
}

/// An operator on constants of the ternary real type `ty`, as the instructions do
/// it (spec §13.5).
fn fold_ternary_real(op: BinOp, x: F54, y: F54, ty: &Type) -> Option<ExprKind> {
    let format = ty.real_format()?;
    let v = match op {
        BinOp::Add => real::add(x, y, format),
        BinOp::Sub => real::sub(x, y, format),
        BinOp::Mul => real::mul(x, y, format),
        BinOp::Div => real::div(x, y, format),
        _ => {
            // 2 is no order, and only `!=` is true of it.
            let yes = match (op, real::compare(x, y).value()) {
                (BinOp::Ne, order) => order != 0,
                (_, 2) => false,
                (_, order) => return compare(op, order.into(), 0).map(ExprKind::Int),
            };
            return Some(ExprKind::Int(yes.into()));
        }
    };
    Some(ExprKind::Ternary(v))
}

/// The error for a ternary and a real type together (spec §11.7).
fn no_mix(a: &Type, b: &Type, pos: &Pos) -> Diagnostic {
    Diagnostic::error(pos, format!("{a} and {b} do not mix: write a cast"))
}

fn compare(op: BinOp, x: i128, y: i128) -> Option<i128> {
    Some(i128::from(match op {
        BinOp::Lt => x < y,
        BinOp::Le => x <= y,
        BinOp::Gt => x > y,
        BinOp::Ge => x >= y,
        BinOp::Eq => x == y,
        BinOp::Ne => x != y,
        _ => return None,
    }))
}

fn fold_binary(op: BinOp, x: i128, y: i128, ty: &Type) -> Option<i128> {
    let bits = i128::from(ty.bits());
    Some(match op {
        BinOp::Add => x + y,
        BinOp::Sub => x - y,
        BinOp::Mul => x * y,
        BinOp::Div if y != 0 => x / y,
        BinOp::Rem if y != 0 => x % y,
        BinOp::Shl if (0..bits).contains(&y) => x << y,
        BinOp::Shr if (0..bits).contains(&y) => x >> y,
        BinOp::And => x & y,
        BinOp::Or => x | y,
        BinOp::Xor => x ^ y,
        _ => return compare(op, x, y),
    })
}

fn fold_ternary(op: BinOp, x: i128, y: i128) -> Option<i128> {
    use tisa::instruction::RegOp;
    use tisa::semantics::{alu, shift};
    let w = |v: i128| tisa::Word::new(v).expect("a ternary value fits a word");
    let tritwise = |r: RegOp| i128::from(alu(r, w(x), w(y)));
    Some(match op {
        BinOp::Add => x + y,
        BinOp::Sub => x - y,
        BinOp::Mul => x * y,
        BinOp::Div if y != 0 => x / y,
        BinOp::Rem if y != 0 => x % y,
        BinOp::Shl | BinOp::Shr => {
            let k = i64::try_from(y).ok()?;
            let k = if op == BinOp::Shl {
                k
            } else {
                k.checked_neg()?
            };
            i128::from(shift(w(x), k))
        }
        BinOp::And => tritwise(RegOp::Tmin),
        BinOp::Or => tritwise(RegOp::Tmax),
        BinOp::Xor => tritwise(RegOp::Tsum),
        BinOp::Tmul => tritwise(RegOp::Tmul),
        BinOp::Tcons => tritwise(RegOp::Tcons),
        _ => return compare(op, x, y),
    })
}

/// The value of a constant expression: an integer, or an address constant
/// (C11 §6.6), as a static initializer needs.
#[must_use]
pub fn const_value(e: &Expr) -> Option<Const> {
    match &e.kind {
        ExprKind::Int(v) => Some(Const::Int(*v)),
        ExprKind::Real(v) => Some(Const::Int(real_bits(*v, &e.ty).into())),
        ExprKind::Ternary(v) => Some(Const::Ternary(*v)),
        ExprKind::Decay(inner) | ExprKind::Addr(inner) => address(inner),
        ExprKind::Cast(inner) => {
            let v = const_value(inner)?;
            match v {
                _ if e.ty.is_real() || inner.ty.is_real() => None,
                Const::Int(v) if e.ty.is_scalar() => Some(Const::Int(wrap(v, &e.ty))),
                Const::Addr(..) if e.ty.is_ptr() || e.ty.size() == 8 => Some(v),
                _ => None,
            }
        }
        ExprKind::PtrAdd(p, i, scale) => match (const_value(p)?, const_value(i)?) {
            (Const::Addr(l, o), Const::Int(n)) => {
                Some(Const::Addr(l, o + i64::try_from(n).ok()? * scale))
            }
            (Const::Int(a), Const::Int(n)) => {
                Some(Const::Int(wrap(a + n * i128::from(*scale), &e.ty)))
            }
            _ => None,
        },
        ExprKind::Cond(c, a, b) => match const_value(c)? {
            Const::Int(0) => const_value(b),
            _ => const_value(a),
        },
        _ => None,
    }
}

/// The address of an lvalue, if it is a constant.
fn address(e: &Expr) -> Option<Const> {
    match &e.kind {
        ExprKind::Var(v) => match &v.storage {
            Storage::Global(l) => Some(Const::Addr(l.clone(), 0)),
            Storage::Local(_) => None,
        },
        ExprKind::Str(i) => Some(Const::Addr(crate::parse::string_label(*i), 0)),
        ExprKind::Member(s, f) => match address(s)? {
            Const::Addr(l, o) => Some(Const::Addr(l, o + f.offset)),
            Const::Int(a) => Some(Const::Int(a + i128::from(f.offset))),
            Const::Ternary(_) => None,
        },
        ExprKind::Deref(p) => const_value(p),
        _ => None,
    }
}

/// Whether every value of the binary integer type `t` fits a `__tword`:
/// the types of at most 32 bits (ADR-0049).
fn fits_word(t: &Type) -> bool {
    t.is_binary() && !t.is_pair()
}

/// Whether `e` is a conditional whose branches are integer constants, or
/// such conditionals themselves (ADR-0060).
fn is_choice(e: &Expr) -> bool {
    let constant = |b: &Expr| b.int().is_some() || is_choice(b);
    matches!(&e.kind, ExprKind::Cond(_, a, b) if constant(a) && constant(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapping_follows_the_type() {
        assert_eq!(wrap(300, &Type::UChar), 44);
        assert_eq!(wrap(200, &Type::SChar), -56);
        assert_eq!(wrap(-1, &Type::UInt), 4_294_967_295);
        assert_eq!(wrap(9842, &Type::Tryte), -9841);
        assert_eq!(wrap(2, &Type::Trit), -1);
        assert_eq!(wrap(5, &Type::Bool), 1);
    }

    #[test]
    fn common_types() {
        let t = |a: Ty, b: Ty| common_binary(&a, &b).to_string();
        assert_eq!(t(basic::int(), basic::uint()), "unsigned int");
        assert_eq!(t(basic::uint(), basic::long()), "long");
        assert_eq!(t(basic::long(), basic::ullong()), "unsigned long long");
        assert_eq!(t(basic::ulong(), basic::llong()), "unsigned long long");
    }
}
