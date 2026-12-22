//! C types and their layout under the LP64 data model of spec §11.1
//! (ADR-0015), with the ternary types of Tri-C.

use core::cell::RefCell;
use core::fmt;
use std::rc::Rc;

use tisa::real::Format;

/// A shared, immutable type.
pub type Ty = Rc<Type>;

/// A C type.
#[derive(Debug, PartialEq, Eq)]
pub enum Type {
    /// `void`.
    Void,
    /// `_Bool`.
    Bool,
    /// Plain `char`, which is unsigned (spec §11.1).
    Char,
    /// `signed char`.
    SChar,
    /// `unsigned char`.
    UChar,
    /// `short`.
    Short,
    /// `unsigned short`.
    UShort,
    /// `int`, and every enumerated type.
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
    /// `float`: binary32 of IEEE 754.
    Float,
    /// `double` and `long double`: binary64.
    Double,
    /// `__tfloat`: the ternary real format of a word, `F27` (spec §13.1).
    TFloat,
    /// `__tdouble`: that of a doubleword, `F54`.
    TDouble,
    /// `__trit`: one trit, stored in a tryte.
    Trit,
    /// `__tryte`: 9 trits.
    Tryte,
    /// `__tword`: 27 trits, a word.
    Tword,
    /// A pointer.
    Ptr(Ty),
    /// An array, with its length if known.
    Array(Ty, Option<i64>),
    /// A function.
    Func(FuncType),
    /// A structure or a union.
    Struct(Rc<StructType>),
    /// A `const` type, as what a pointer points to, or the elements of an
    /// array. The `const` of an object or a member is kept beside its type,
    /// and the type of an expression is never `const`.
    Const(Ty),
}

/// The type of a function.
#[derive(Debug, PartialEq, Eq)]
pub struct FuncType {
    /// The return type.
    pub ret: Ty,
    /// The parameter types, after adjustment (arrays and functions become pointers).
    pub params: Vec<Ty>,
    /// Whether the parameter list ends in `...`.
    pub variadic: bool,
    /// Whether the type has a prototype (`f(void)` has one, `f()` has not).
    pub proto: bool,
}

/// A structure or union type. Two of them are the same only if they are the
/// same declaration.
#[derive(Debug)]
pub struct StructType {
    /// Whether it is a union.
    pub is_union: bool,
    /// The tag, if any.
    pub tag: Option<String>,
    /// The members and layout, once the structure is complete.
    pub def: RefCell<Option<StructDef>>,
}

impl PartialEq for StructType {
    fn eq(&self, other: &Self) -> bool {
        core::ptr::eq(self, other)
    }
}

impl Eq for StructType {}

/// The layout of a complete structure or union (spec §11.3).
#[derive(Clone, Debug)]
pub struct StructDef {
    /// Whether it is a union.
    pub is_union: bool,
    /// The members, in order. Bit-fields without a name are not members.
    pub members: Vec<Member>,
    /// The size in trytes.
    pub size: i64,
    /// The alignment: the least common multiple of the members' alignments.
    pub align: i64,
}

/// The bits of its storage unit that a bit-field takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bits {
    /// The number of its lowest bit.
    pub shift: u8,
    /// How many there are.
    pub width: u8,
}

/// A member of a structure or union.
#[derive(Clone, Debug)]
pub struct Member {
    /// The name; empty for an anonymous structure or union (C11 §6.7.2.1p13).
    pub name: String,
    /// The type.
    pub ty: Ty,
    /// Whether it is `const`.
    pub is_const: bool,
    /// The offset in trytes; for a bit-field, that of its storage unit.
    pub offset: i64,
    /// The bits, for a bit-field.
    pub bits: Option<Bits>,
}

impl StructDef {
    /// The member called `name`, looked for in anonymous members too, with
    /// its offset in this structure.
    #[must_use]
    pub fn find(&self, name: &str) -> Option<Member> {
        self.members.iter().find_map(|m| {
            if m.name == name {
                return Some(m.clone());
            }
            if !m.name.is_empty() {
                return None;
            }
            let mut inner = m.ty.struct_def()?.find(name)?;
            inner.offset += m.offset;
            inner.is_const |= m.is_const;
            Some(inner)
        })
    }
}

/// A member as it is declared.
#[derive(Clone, Debug)]
pub struct MemberDecl {
    /// The name; empty for an anonymous member, or a bit-field without one.
    pub name: String,
    /// The type.
    pub ty: Ty,
    /// Whether it is `const`.
    pub is_const: bool,
    /// The width of a bit-field.
    pub width: Option<u8>,
}

/// Greatest common divisor.
#[must_use]
pub const fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Least common multiple.
#[must_use]
pub const fn lcm(a: i64, b: i64) -> i64 {
    a / gcd(a, b) * b
}

/// Rounds `v` up to a multiple of `align`.
#[must_use]
pub const fn align_to(v: i64, align: i64) -> i64 {
    (v + align - 1) / align * align
}

/// Lays out a structure or union from its members (spec §11.3). Positions are
/// counted in bits, eight to a tryte.
#[must_use]
pub fn layout(decls: Vec<MemberDecl>, is_union: bool) -> StructDef {
    let (mut at, mut end, mut align) = (0, 0, 1);
    let mut members = Vec::new();
    for d in decls {
        if is_union {
            at = 0;
        }
        let unit = d.ty.align() * 8;
        let bits = d.width.map(|width| {
            let last = at + i64::from(width) - 1;
            if width == 0 || at / unit != last / unit {
                at = align_to(at, unit);
            }
            Bits {
                shift: u8::try_from(at % unit).expect("a unit has at most 64 bits"),
                width,
            }
        });
        if bits.is_none() {
            at = align_to(at, unit);
        }
        let offset = at / unit * d.ty.align();
        at += bits.map_or(d.ty.size() * 8, |b| b.width.into());
        end = end.max(at);
        if bits.is_some() && d.name.is_empty() {
            continue;
        }
        align = lcm(align, d.ty.align());
        members.push(Member {
            name: d.name,
            ty: d.ty,
            is_const: d.is_const,
            offset,
            bits,
        });
    }
    StructDef {
        is_union,
        members,
        size: align_to(align_to(end, 8) / 8, align),
        align,
    }
}

/// Shorthands for the basic types.
pub mod basic {
    use super::{Ty, Type};
    use std::rc::Rc;

    macro_rules! ctor {
        ($($f:ident => $v:ident),* $(,)?) => {
            $(
                #[doc = concat!("A new `", stringify!($v), "` type.")]
                #[must_use]
                pub fn $f() -> Ty {
                    Rc::new(Type::$v)
                }
            )*
        };
    }

    ctor! {
        void => Void, bool_ => Bool, char_ => Char, schar => SChar, uchar => UChar,
        short => Short, ushort => UShort, int => Int, uint => UInt, long => Long,
        ulong => ULong, llong => LongLong, ullong => ULongLong, float => Float,
        double => Double, tfloat => TFloat, tdouble => TDouble, trit => Trit,
        tryte => Tryte, tword => Tword,
    }

    /// A pointer to `t`.
    #[must_use]
    pub fn ptr(t: Ty) -> Ty {
        Rc::new(Type::Ptr(t))
    }

    /// An array of `n` elements of type `t`.
    #[must_use]
    pub fn array(t: Ty, n: Option<i64>) -> Ty {
        Rc::new(Type::Array(t, n))
    }
}

/// `ty` without a `const` around it.
#[must_use]
pub fn unqual(ty: &Ty) -> Ty {
    match &**ty {
        Type::Const(t) => unqual(t),
        _ => ty.clone(),
    }
}

/// `ty` made `const`, if `is_const`. The `const` of an array is that of its
/// elements (C11 §6.7.3p9), and a function has none.
#[must_use]
pub fn qualify(ty: &Ty, is_const: bool) -> Ty {
    match &**ty {
        Type::Array(t, n) if is_const => basic::array(qualify(t, true), *n),
        Type::Const(_) | Type::Func(_) => ty.clone(),
        _ if is_const => Rc::new(Type::Const(ty.clone())),
        _ => ty.clone(),
    }
}

impl Type {
    /// The type without a `const` around it.
    #[must_use]
    pub fn plain(&self) -> &Self {
        match self {
            Self::Const(t) => t.plain(),
            _ => self,
        }
    }

    /// Whether the type is `const`, or an array whose elements are.
    #[must_use]
    pub fn is_const(&self) -> bool {
        match self {
            Self::Const(_) => true,
            Self::Array(t, _) => t.is_const(),
            _ => false,
        }
    }

    /// Whether the type is a structure or union with a `const` member, so
    /// that an object of it cannot be assigned to (C11 §6.3.2.1p1).
    #[must_use]
    pub fn has_const_member(&self) -> bool {
        self.struct_def().is_some_and(|d| {
            d.members
                .iter()
                .any(|m| m.is_const || m.ty.is_const() || m.ty.has_const_member())
        })
    }

    /// The size in trytes (`sizeof`). Incomplete types and functions have size 0.
    #[must_use]
    pub fn size(&self) -> i64 {
        match self.plain() {
            Self::Void | Self::Func(_) => 0,
            Self::Bool | Self::Char | Self::SChar | Self::UChar | Self::Trit | Self::Tryte => 1,
            Self::Short | Self::UShort => 2,
            Self::Int | Self::UInt | Self::Float => 4,
            Self::Tword | Self::TFloat => 3,
            Self::TDouble => 6,
            Self::Long
            | Self::ULong
            | Self::LongLong
            | Self::ULongLong
            | Self::Double
            | Self::Ptr(_) => 8,
            Self::Array(t, n) => t.size() * n.unwrap_or(0),
            Self::Const(t) => t.size(),
            Self::Struct(s) => s.def.borrow().as_ref().map_or(0, |d| d.size),
        }
    }

    /// The alignment (`_Alignof`).
    #[must_use]
    pub fn align(&self) -> i64 {
        match self.plain() {
            Self::Array(t, _) => t.align(),
            Self::Struct(s) => s.def.borrow().as_ref().map_or(1, |d| d.align),
            Self::Void | Self::Func(_) => 1,
            Self::TDouble => 3,
            _ => self.size(),
        }
    }

    /// Whether the type is complete: its size is known.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        match self.plain() {
            Self::Void => false,
            Self::Array(t, n) => n.is_some() && t.is_complete(),
            Self::Struct(s) => s.def.borrow().is_some(),
            _ => true,
        }
    }

    /// Whether the type is a binary integer type (including `_Bool` and enums).
    #[must_use]
    pub fn is_binary(&self) -> bool {
        matches!(
            self.plain(),
            Self::Bool
                | Self::Char
                | Self::SChar
                | Self::UChar
                | Self::Short
                | Self::UShort
                | Self::Int
                | Self::UInt
                | Self::Long
                | Self::ULong
                | Self::LongLong
                | Self::ULongLong
        )
    }

    /// Whether the type is `__trit`, `__tryte` or `__tword`.
    #[must_use]
    pub fn is_ternary(&self) -> bool {
        matches!(self.plain(), Self::Trit | Self::Tryte | Self::Tword)
    }

    /// Whether the type is an integer type, binary or ternary.
    #[must_use]
    pub fn is_integer(&self) -> bool {
        self.is_binary() || self.is_ternary()
    }

    /// Whether the type is `float` or `double`.
    #[must_use]
    pub fn is_real(&self) -> bool {
        matches!(self.plain(), Self::Float | Self::Double)
    }

    /// Whether the type is `__tfloat` or `__tdouble`.
    #[must_use]
    pub fn is_ternary_real(&self) -> bool {
        self.real_format().is_some()
    }

    /// The format of a ternary real type.
    #[must_use]
    pub fn real_format(&self) -> Option<Format> {
        match self.plain() {
            Self::TFloat => Some(Format::F27),
            Self::TDouble => Some(Format::F54),
            _ => None,
        }
    }

    /// Whether the type is an arithmetic type: an integer or a real one.
    #[must_use]
    pub fn is_arithmetic(&self) -> bool {
        self.is_integer() || self.is_real() || self.is_ternary_real()
    }

    /// Whether the type is a scalar: an arithmetic type or a pointer.
    #[must_use]
    pub fn is_scalar(&self) -> bool {
        self.is_arithmetic() || matches!(self.plain(), Self::Ptr(_))
    }

    /// Whether the type is a pointer.
    #[must_use]
    pub fn is_ptr(&self) -> bool {
        matches!(self.plain(), Self::Ptr(_))
    }

    /// Whether the type is a structure.
    #[must_use]
    pub fn is_struct(&self) -> bool {
        matches!(self.plain(), Self::Struct(_))
    }

    /// Whether the type is `void`.
    #[must_use]
    pub fn is_void(&self) -> bool {
        matches!(self.plain(), Self::Void)
    }

    /// Whether a binary integer type is signed.
    #[must_use]
    pub fn is_signed(&self) -> bool {
        matches!(
            self.plain(),
            Self::SChar | Self::Short | Self::Int | Self::Long | Self::LongLong
        )
    }

    /// Whether values of the type are held in a register pair (spec §11.4).
    #[must_use]
    pub fn is_pair(&self) -> bool {
        matches!(
            self.plain(),
            Self::Long | Self::ULong | Self::LongLong | Self::ULongLong | Self::Double
        )
    }

    /// The width in bits of a binary integer type.
    #[must_use]
    pub fn bits(&self) -> u8 {
        match self.plain() {
            Self::Bool => 1,
            Self::Char | Self::SChar | Self::UChar => 8,
            Self::Short | Self::UShort => 16,
            Self::Int | Self::UInt => 32,
            _ => 64,
        }
    }

    /// The width in trits of a ternary type.
    #[must_use]
    pub fn trits(&self) -> u32 {
        match self.plain() {
            Self::Trit => 1,
            Self::Tryte => 9,
            _ => 27,
        }
    }

    /// The integer conversion rank (C11 §6.3.1.1), for binary types; for
    /// ternary types, their width order.
    #[must_use]
    pub fn rank(&self) -> u8 {
        match self.plain() {
            Self::Char | Self::SChar | Self::UChar | Self::Trit => 1,
            Self::Short | Self::UShort | Self::Tryte => 2,
            Self::Int | Self::UInt | Self::Tword => 3,
            Self::Long | Self::ULong => 4,
            Self::LongLong | Self::ULongLong => 5,
            _ => 0,
        }
    }

    /// The smallest and largest value of an integer type.
    #[must_use]
    pub fn range(&self) -> (i128, i128) {
        if self.is_ternary() {
            let m = tisa::ternary::max_value(self.trits());
            return (-m, m);
        }
        if matches!(self.plain(), Self::Bool) {
            return (0, 1);
        }
        let n = u32::from(self.bits());
        if self.is_signed() {
            (-(1 << (n - 1)), (1 << (n - 1)) - 1)
        } else {
            (0, (1 << n) - 1)
        }
    }

    /// The type a pointer points to, or an array holds.
    #[must_use]
    pub fn base(&self) -> Option<&Ty> {
        match self.plain() {
            Self::Ptr(t) | Self::Array(t, _) => Some(t),
            _ => None,
        }
    }

    /// The function type, if this is one.
    #[must_use]
    pub fn func(&self) -> Option<&FuncType> {
        match self.plain() {
            Self::Func(f) => Some(f),
            _ => None,
        }
    }

    /// The members of a complete structure.
    #[must_use]
    pub fn struct_def(&self) -> Option<StructDef> {
        match self.plain() {
            Self::Struct(s) => s.def.borrow().clone(),
            _ => None,
        }
    }

    /// The number of argument registers a value of the type takes (spec §11.5):
    /// 2 for a 64-bit value, 1 for another scalar, and for a structure 1 or 2
    /// if it is passed in registers, else 1 (a pointer to a copy). For a ternary
    /// real, the words of memory it takes.
    #[must_use]
    pub fn words(&self) -> usize {
        if self.is_pair() || matches!(self.plain(), Self::TDouble) {
            2
        } else {
            self.struct_in_registers().unwrap_or(1)
        }
    }

    /// For a structure passed in registers (spec §11.5: at most 8 octets,
    /// every member binary), the number of registers; otherwise `None`.
    #[must_use]
    pub fn struct_in_registers(&self) -> Option<usize> {
        let def = self.struct_def()?;
        if def.size > 8 || !all_binary(self) {
            return None;
        }
        Some(if def.size <= 4 { 1 } else { 2 })
    }

    /// The unsigned type of the same rank as a signed binary type.
    #[must_use]
    pub fn to_unsigned(&self) -> Ty {
        Rc::new(match self {
            Self::SChar | Self::Char => Self::UChar,
            Self::Short => Self::UShort,
            Self::Int => Self::UInt,
            Self::Long => Self::ULong,
            Self::LongLong => Self::ULongLong,
            other => return Rc::new(other.clone_basic()),
        })
    }

    /// A copy of a type without children.
    fn clone_basic(&self) -> Self {
        match self.plain() {
            Self::Void => Self::Void,
            Self::Bool => Self::Bool,
            Self::Char => Self::Char,
            Self::SChar => Self::SChar,
            Self::UChar => Self::UChar,
            Self::Short => Self::Short,
            Self::UShort => Self::UShort,
            Self::Int => Self::Int,
            Self::UInt => Self::UInt,
            Self::Long => Self::Long,
            Self::ULong => Self::ULong,
            Self::LongLong => Self::LongLong,
            Self::ULongLong => Self::ULongLong,
            Self::Float => Self::Float,
            Self::Double => Self::Double,
            Self::TFloat => Self::TFloat,
            Self::TDouble => Self::TDouble,
            Self::Trit => Self::Trit,
            Self::Tryte => Self::Tryte,
            Self::Tword => Self::Tword,
            _ => unreachable!("only basic types are copied"),
        }
    }
}

/// Whether every scalar inside `t` is binary: integers, reals, pointers (stored as
/// octets, spec §11.2), and structures and arrays of them.
#[must_use]
pub fn all_binary(t: &Type) -> bool {
    match t.plain() {
        Type::Struct(_) => t
            .struct_def()
            .is_some_and(|d| d.members.iter().all(|m| all_binary(&m.ty))),
        Type::Array(e, _) => all_binary(e),
        _ => t.is_binary() || t.is_real() || t.is_ptr(),
    }
}

/// Whether two types are the same type (structures by identity).
#[must_use]
pub fn same(a: &Type, b: &Type) -> bool {
    match (a, b) {
        (Type::Ptr(x), Type::Ptr(y)) | (Type::Const(x), Type::Const(y)) => same(x, y),
        (Type::Array(x, n), Type::Array(y, m)) => {
            same(x, y) && (n == m || n.is_none() || m.is_none())
        }
        (Type::Func(f), Type::Func(g)) => {
            same(&f.ret, &g.ret)
                && (!f.proto
                    || !g.proto
                    || (f.variadic == g.variadic
                        && f.params.len() == g.params.len()
                        && f.params.iter().zip(&g.params).all(|(p, q)| same(p, q))))
        }
        (Type::Struct(x), Type::Struct(y)) => Rc::ptr_eq(x, y),
        _ => core::mem::discriminant(a) == core::mem::discriminant(b),
    }
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Void => f.write_str("void"),
            Self::Bool => f.write_str("_Bool"),
            Self::Char => f.write_str("char"),
            Self::SChar => f.write_str("signed char"),
            Self::UChar => f.write_str("unsigned char"),
            Self::Short => f.write_str("short"),
            Self::UShort => f.write_str("unsigned short"),
            Self::Int => f.write_str("int"),
            Self::UInt => f.write_str("unsigned int"),
            Self::Long => f.write_str("long"),
            Self::ULong => f.write_str("unsigned long"),
            Self::LongLong => f.write_str("long long"),
            Self::ULongLong => f.write_str("unsigned long long"),
            Self::Float => f.write_str("float"),
            Self::Double => f.write_str("double"),
            Self::TFloat => f.write_str("__tfloat"),
            Self::TDouble => f.write_str("__tdouble"),
            Self::Trit => f.write_str("__trit"),
            Self::Tryte => f.write_str("__tryte"),
            Self::Tword => f.write_str("__tword"),
            Self::Ptr(t) => write!(f, "{t} *"),
            Self::Array(t, Some(n)) => write!(f, "{t} [{n}]"),
            Self::Array(t, None) => write!(f, "{t} []"),
            Self::Func(ft) => {
                write!(f, "{} (", ft.ret)?;
                for (i, p) in ft.params.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{p}")?;
                }
                if ft.variadic {
                    f.write_str(", ...")?;
                }
                f.write_str(")")
            }
            Self::Struct(s) => {
                let word = if s.is_union { "union" } else { "struct" };
                write!(f, "{word} {}", s.tag.as_deref().unwrap_or("<anonymous>"))
            }
            Self::Const(t) if t.is_ptr() => write!(f, "{t}const"),
            Self::Const(t) => write!(f, "const {t}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::basic::*;
    use super::*;

    #[test]
    fn the_layout_example_of_section_11_3() {
        let of = |members: &[(&str, Ty)]| {
            let decls = members.iter().map(|(name, ty)| MemberDecl {
                name: (*name).into(),
                ty: ty.clone(),
                is_const: false,
                width: None,
            });
            layout(decls.collect(), false)
        };
        let d = of(&[("c", char_()), ("i", int()), ("w", tword())]);
        let offsets: Vec<i64> = d.members.iter().map(|m| m.offset).collect();
        assert_eq!(offsets, [0, 4, 9]);
        assert_eq!((d.size, d.align), (12, 12));
        let d = of(&[("l", long()), ("w", tword())]);
        assert_eq!((d.size, d.align), (24, 24));
    }

    #[test]
    fn sizes_and_ranges() {
        assert_eq!(
            [
                int().size(),
                long().size(),
                ptr(int()).size(),
                tword().size()
            ],
            [4, 8, 8, 3]
        );
        assert_eq!(tword().align(), 3);
        assert_eq!(tryte().range(), (-9841, 9841));
        assert_eq!(uint().range(), (0, 4_294_967_295));
        assert_eq!(schar().range(), (-128, 127));
    }
}
