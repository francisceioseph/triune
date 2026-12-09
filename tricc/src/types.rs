//! C types and their layout under the LP64 data model of spec §11.1
//! (ADR-0015), with the ternary types of Tri-C.

use core::cell::RefCell;
use core::fmt;
use std::rc::Rc;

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
    /// A structure.
    Struct(Rc<StructType>),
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

/// A structure type. Two structure types are the same only if they are the
/// same declaration.
#[derive(Debug)]
pub struct StructType {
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

/// The layout of a complete structure (spec §11.3).
#[derive(Clone, Debug)]
pub struct StructDef {
    /// The members, in order.
    pub members: Vec<Member>,
    /// The size in trytes.
    pub size: i64,
    /// The alignment: the least common multiple of the members' alignments.
    pub align: i64,
}

/// A member of a structure.
#[derive(Clone, Debug)]
pub struct Member {
    /// The name.
    pub name: String,
    /// The type.
    pub ty: Ty,
    /// The offset in trytes.
    pub offset: i64,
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

/// Lays out a structure from its members' names and types (spec §11.3).
#[must_use]
pub fn layout(members: Vec<(String, Ty)>) -> StructDef {
    let mut offset = 0;
    let mut align = 1;
    let mut out = Vec::new();
    for (name, ty) in members {
        let a = ty.align();
        offset = align_to(offset, a);
        out.push(Member {
            name,
            ty: ty.clone(),
            offset,
        });
        offset += ty.size();
        align = lcm(align, a);
    }
    StructDef {
        members: out,
        size: align_to(offset, align),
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
        ulong => ULong, llong => LongLong, ullong => ULongLong, trit => Trit,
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

impl Type {
    /// The size in trytes (`sizeof`). Incomplete types and functions have size 0.
    #[must_use]
    pub fn size(&self) -> i64 {
        match self {
            Self::Void | Self::Func(_) => 0,
            Self::Bool | Self::Char | Self::SChar | Self::UChar | Self::Trit | Self::Tryte => 1,
            Self::Short | Self::UShort => 2,
            Self::Int | Self::UInt => 4,
            Self::Tword => 3,
            Self::Long | Self::ULong | Self::LongLong | Self::ULongLong | Self::Ptr(_) => 8,
            Self::Array(t, n) => t.size() * n.unwrap_or(0),
            Self::Struct(s) => s.def.borrow().as_ref().map_or(0, |d| d.size),
        }
    }

    /// The alignment (`_Alignof`).
    #[must_use]
    pub fn align(&self) -> i64 {
        match self {
            Self::Array(t, _) => t.align(),
            Self::Struct(s) => s.def.borrow().as_ref().map_or(1, |d| d.align),
            Self::Void | Self::Func(_) => 1,
            _ => self.size(),
        }
    }

    /// Whether the type is complete: its size is known.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        match self {
            Self::Void => false,
            Self::Array(t, n) => n.is_some() && t.is_complete(),
            Self::Struct(s) => s.def.borrow().is_some(),
            _ => true,
        }
    }

    /// Whether the type is a binary integer type (including `_Bool` and enums).
    #[must_use]
    pub const fn is_binary(&self) -> bool {
        matches!(
            self,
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
    pub const fn is_ternary(&self) -> bool {
        matches!(self, Self::Trit | Self::Tryte | Self::Tword)
    }

    /// Whether the type is an integer type, binary or ternary.
    #[must_use]
    pub const fn is_integer(&self) -> bool {
        self.is_binary() || self.is_ternary()
    }

    /// Whether the type is a scalar: an integer or a pointer.
    #[must_use]
    pub const fn is_scalar(&self) -> bool {
        self.is_integer() || matches!(self, Self::Ptr(_))
    }

    /// Whether the type is a pointer.
    #[must_use]
    pub const fn is_ptr(&self) -> bool {
        matches!(self, Self::Ptr(_))
    }

    /// Whether the type is a structure.
    #[must_use]
    pub const fn is_struct(&self) -> bool {
        matches!(self, Self::Struct(_))
    }

    /// Whether the type is `void`.
    #[must_use]
    pub const fn is_void(&self) -> bool {
        matches!(self, Self::Void)
    }

    /// Whether a binary integer type is signed.
    #[must_use]
    pub const fn is_signed(&self) -> bool {
        matches!(
            self,
            Self::SChar | Self::Short | Self::Int | Self::Long | Self::LongLong
        )
    }

    /// Whether values of the type are held in a register pair (spec §11.4).
    #[must_use]
    pub const fn is_pair(&self) -> bool {
        matches!(
            self,
            Self::Long | Self::ULong | Self::LongLong | Self::ULongLong
        )
    }

    /// The width in bits of a binary integer type.
    #[must_use]
    pub const fn bits(&self) -> u8 {
        match self {
            Self::Bool => 1,
            Self::Char | Self::SChar | Self::UChar => 8,
            Self::Short | Self::UShort => 16,
            Self::Int | Self::UInt => 32,
            _ => 64,
        }
    }

    /// The width in trits of a ternary type.
    #[must_use]
    pub const fn trits(&self) -> u32 {
        match self {
            Self::Trit => 1,
            Self::Tryte => 9,
            _ => 27,
        }
    }

    /// The integer conversion rank (C11 §6.3.1.1), for binary types; for
    /// ternary types, their width order.
    #[must_use]
    pub const fn rank(&self) -> u8 {
        match self {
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
        if matches!(self, Self::Bool) {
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
        match self {
            Self::Ptr(t) | Self::Array(t, _) => Some(t),
            _ => None,
        }
    }

    /// The function type, if this is one.
    #[must_use]
    pub const fn func(&self) -> Option<&FuncType> {
        match self {
            Self::Func(f) => Some(f),
            _ => None,
        }
    }

    /// The members of a complete structure.
    #[must_use]
    pub fn struct_def(&self) -> Option<StructDef> {
        match self {
            Self::Struct(s) => s.def.borrow().clone(),
            _ => None,
        }
    }

    /// The number of argument registers a value of the type takes (spec §11.5):
    /// 2 for a 64-bit value, 1 for another scalar, and for a structure 1 or 2
    /// if it is passed in registers, else 1 (a pointer to a copy).
    #[must_use]
    pub fn words(&self) -> usize {
        if self.is_pair() {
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
        match self {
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
            Self::Trit => Self::Trit,
            Self::Tryte => Self::Tryte,
            Self::Tword => Self::Tword,
            _ => unreachable!("only basic types are copied"),
        }
    }
}

/// Whether every scalar inside `t` is binary: integers, pointers (stored as
/// octets, spec §11.2), and structures and arrays of them.
#[must_use]
pub fn all_binary(t: &Type) -> bool {
    match t {
        Type::Struct(_) => t
            .struct_def()
            .is_some_and(|d| d.members.iter().all(|m| all_binary(&m.ty))),
        Type::Array(e, _) => all_binary(e),
        _ => t.is_binary() || t.is_ptr(),
    }
}

/// Whether two types are the same type (structures by identity).
#[must_use]
pub fn same(a: &Type, b: &Type) -> bool {
    match (a, b) {
        (Type::Ptr(x), Type::Ptr(y)) => same(x, y),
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
            Self::Struct(s) => match &s.tag {
                Some(t) => write!(f, "struct {t}"),
                None => f.write_str("struct <anonymous>"),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::basic::*;
    use super::*;

    #[test]
    fn the_layout_example_of_section_11_3() {
        let d = layout(vec![
            ("c".into(), char_()),
            ("i".into(), int()),
            ("w".into(), tword()),
        ]);
        let offsets: Vec<i64> = d.members.iter().map(|m| m.offset).collect();
        assert_eq!(offsets, [0, 4, 9]);
        assert_eq!((d.size, d.align), (12, 12));
        let d = layout(vec![("l".into(), long()), ("w".into(), tword())]);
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
