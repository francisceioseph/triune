//! General-purpose registers (spec §2.1) and their ABI names (spec §2.3).

use core::fmt;
use core::str::FromStr;

/// A general-purpose register, identified by the balanced value of its
/// 3-trit field: `r0` is 0, `p1` … `p13` are +1 … +13, `n1` … `n13` are −1 … −13.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Reg(i8);

/// ABI names indexed by field value + 13 (spec §2.3).
const ABI_NAMES: [&str; Reg::COUNT] = [
    "t5", "t4", "t3", "s9", "s8", "s7", "s6", "s5", "s4", "s3", "s2", "s1",
    "s0",   // n13 … n1
    "zero", // r0
    "ra", "sp", "gp", "tp", "a0", "a1", "a2", "a3", "a4", "a5", "t0", "t1",
    "t2", // p1 … p13
];

impl Reg {
    /// Number of general-purpose registers.
    pub const COUNT: usize = 27;

    /// `r0`, hard-wired to zero.
    pub const ZERO: Self = Self(0);
    /// `ra` = `p1`, return address.
    pub const RA: Self = Self(1);
    /// `sp` = `p2`, stack pointer.
    pub const SP: Self = Self(2);
    /// `gp` = `p3`, global pointer.
    pub const GP: Self = Self(3);
    /// `tp` = `p4`, thread pointer.
    pub const TP: Self = Self(4);
    /// `a0` = `p5`, first argument and return value.
    pub const A0: Self = Self(5);
    /// `a1` = `p6`.
    pub const A1: Self = Self(6);
    /// `a2` = `p7`.
    pub const A2: Self = Self(7);
    /// `a3` = `p8`.
    pub const A3: Self = Self(8);
    /// `a4` = `p9`.
    pub const A4: Self = Self(9);
    /// `a5` = `p10`; in the minimal environment, the `ECALL` service number.
    pub const A5: Self = Self(10);
    /// `t0` = `p11`.
    pub const T0: Self = Self(11);
    /// `t1` = `p12`.
    pub const T1: Self = Self(12);
    /// `t2` = `p13`.
    pub const T2: Self = Self(13);
    /// `s0` = `n1`, also the frame pointer.
    pub const S0: Self = Self(-1);

    /// The register selected by field value `field`, if it is in −13 … +13.
    #[must_use]
    pub const fn new(field: i8) -> Option<Self> {
        if field >= -13 && field <= 13 {
            Some(Self(field))
        } else {
            None
        }
    }

    /// The register's field value, in −13 … +13.
    #[must_use]
    #[inline]
    pub const fn field(self) -> i8 {
        self.0
    }

    /// A dense index in 0 … 26, for register files.
    #[must_use]
    #[inline]
    pub const fn index(self) -> usize {
        // field + 13 is in 0 … 26.
        (self.0 + 13) as usize
    }

    /// All 27 registers, from `n13` to `p13`.
    pub fn all() -> impl Iterator<Item = Self> {
        (-13..=13).map(Self)
    }

    /// The ABI name, such as `a0` (spec §2.3).
    #[must_use]
    pub const fn abi_name(self) -> &'static str {
        ABI_NAMES[self.index()]
    }
}

/// Displays the ABI name (`a0`); the alternate form `{:#}` displays the
/// architectural name (`p5`).
impl fmt::Display for Reg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if f.alternate() {
            match self.0 {
                0 => f.write_str("r0"),
                n if n > 0 => write!(f, "p{n}"),
                n => write!(f, "n{}", -n),
            }
        } else {
            f.write_str(self.abi_name())
        }
    }
}

/// A register name that does not name a register.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseRegError(pub String);

impl fmt::Display for ParseRegError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown register {:?}", self.0)
    }
}

impl std::error::Error for ParseRegError {}

/// Reads an architectural name (`r0`, `p5`, `n13`) or an ABI name (`zero`, `a0`).
impl FromStr for Reg {
    type Err = ParseRegError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let err = || ParseRegError(s.to_owned());
        if s == "r0" {
            return Ok(Self::ZERO);
        }
        if let Some(pos) = ABI_NAMES.iter().position(|n| *n == s) {
            return Ok(Self(pos as i8 - 13));
        }
        let (sign, digits) = match s.as_bytes().first() {
            Some(b'p') => (1, &s[1..]),
            Some(b'n') => (-1, &s[1..]),
            _ => return Err(err()),
        };
        if digits.starts_with('0') {
            return Err(err());
        }
        match digits.parse::<i8>() {
            Ok(n @ 1..=13) => Ok(Self(sign * n)),
            _ => Err(err()),
        }
    }
}

/// A register of real numbers, by the value of its field (spec §13.4): `f0` is
/// always 0, `f1` … `f13` are +1 … +13 and `g1` … `g13` are −1 … −13.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FReg(i8);

impl FReg {
    /// Number of registers of real numbers.
    pub const COUNT: usize = 27;

    /// `f0`, which is always 0.
    pub const ZERO: Self = Self(0);

    /// The register selected by `field`, if it is in −13 … +13.
    #[must_use]
    pub const fn new(field: i8) -> Option<Self> {
        if field >= -13 && field <= 13 {
            Some(Self(field))
        } else {
            None
        }
    }

    /// The register's field value, in −13 … +13.
    #[must_use]
    pub const fn field(self) -> i8 {
        self.0
    }

    /// A dense index in 0 … 26, for register files.
    #[must_use]
    pub const fn index(self) -> usize {
        (self.0 + 13) as usize
    }

    /// All 27 registers, from `g13` to `f13`.
    pub fn all() -> impl Iterator<Item = Self> {
        (-13..=13).map(Self)
    }
}

impl fmt::Display for FReg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0 < 0 {
            write!(f, "g{}", -self.0)
        } else {
            write!(f, "f{}", self.0)
        }
    }
}

/// Reads a name such as `f3` or `g13`.
impl FromStr for FReg {
    type Err = ParseRegError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::all()
            .find(|r| r.to_string() == s)
            .ok_or_else(|| ParseRegError(s.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abi_names_follow_spec() {
        assert_eq!(Reg::new(5).unwrap().abi_name(), "a0");
        assert_eq!(Reg::new(-1).unwrap().abi_name(), "s0");
        assert_eq!(Reg::new(-11).unwrap().abi_name(), "t3");
        assert_eq!(format!("{:#}", Reg::new(-13).unwrap()), "n13");
        assert_eq!(format!("{:#}", Reg::A0), "p5");
    }

    #[test]
    fn names_round_trip() {
        for r in Reg::all() {
            assert_eq!(r.to_string().parse::<Reg>(), Ok(r));
            assert_eq!(format!("{r:#}").parse::<Reg>(), Ok(r));
        }
        for r in FReg::all() {
            assert_eq!(r.to_string().parse::<FReg>(), Ok(r));
        }
        assert!("g0".parse::<FReg>().is_err());
        assert!("f14".parse::<FReg>().is_err());
        assert!("p14".parse::<Reg>().is_err());
        assert!("p05".parse::<Reg>().is_err());
        assert!("x1".parse::<Reg>().is_err());
    }
}
