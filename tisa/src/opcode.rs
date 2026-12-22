//! The opcode map (spec §5.2, §6.4, §7.8, §8.10 and §8.11).
//!
//! The whole map is declared once, in the `opcodes!` table below. Every
//! other piece of code (decoder, encoder, disassembler) derives from it, so an
//! opcode value can only be wrong in one place, and that place is tested
//! against the heptavintimal values printed in the specification.

use crate::ternary::{max_value, split};

/// Instruction formats (spec §4.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Format {
    /// Register–register: `fn`, C, B, A, `op`.
    R,
    /// Register–immediate, loads, `JALR`: `imm15`, B, A, `op`.
    I,
    /// Stores: `imm15`, B (base), A (value), `op`.
    S,
    /// Upper immediates: `imm18`, A, `op`.
    U,
    /// Jump: `imm18`, A, `op`.
    J,
    /// Three-way branch: `offP`, `offZ`, `offN`, B, A, `op`.
    B3,
}

/// Declares the [`Opcode`] enum and its lookup tables from one table.
macro_rules! opcodes {
    ($($(#[$meta:meta])* $name:ident = $value:literal $hept:literal, $mnemonic:literal, $format:ident;)*) => {
        /// A major opcode: the 6-trit `op` field (spec §5.2, §6.4).
        ///
        /// The discriminant is the opcode's balanced value.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[repr(i16)]
        pub enum Opcode {
            $(
                #[doc = concat!("`", $mnemonic, "`, opcode `", $hept, "`.")]
                $(#[$meta])*
                $name = $value,
            )*
        }

        impl Opcode {
            /// Every assigned opcode.
            pub const ALL: &'static [Self] = &[$(Self::$name),*];

            /// The opcode's mnemonic. `WRAP` and `BMUL` stand for the
            /// unsigned and signed forms selected by the width code.
            #[must_use]
            pub const fn mnemonic(self) -> &'static str {
                match self { $(Self::$name => $mnemonic,)* }
            }

            /// The instruction format.
            #[must_use]
            pub const fn format(self) -> Format {
                match self { $(Self::$name => Format::$format,)* }
            }

            /// The opcode as written in the specification, e.g. `0h11`.
            #[must_use]
            pub const fn hept(self) -> &'static str {
                match self { $(Self::$name => $hept,)* }
            }
        }
    };
}

opcodes! {
    // Class 1 / Z: arithmetic.
    Add = 28 "0h11", "ADD", R;
    Sub = 29 "0h12", "SUB", R;
    Mul = 30 "0h13", "MUL", R;
    Mulh = 31 "0h14", "MULH", R;
    Div = 32 "0h15", "DIV", R;
    Rem = 33 "0h16", "REM", R;
    Cmp = 34 "0h17", "CMP", R;
    Sh = 35 "0h18", "SH", R;
    Addi = -26 "0hZ1", "ADDI", I;
    Cmpi = -20 "0hZ7", "CMPI", I;
    Shi = -19 "0hZ8", "SHI", I;
    // Class 2 / Y: tritwise logic.
    Tmin = 55 "0h21", "TMIN", R;
    Tmax = 56 "0h22", "TMAX", R;
    Tmul = 57 "0h23", "TMUL", R;
    Tsum = 58 "0h24", "TSUM", R;
    Tcons = 59 "0h25", "TCONS", R;
    Tmini = -53 "0hY1", "TMINI", I;
    Tmaxi = -52 "0hY2", "TMAXI", I;
    Tmuli = -51 "0hY3", "TMULI", I;
    Tsumi = -50 "0hY4", "TSUMI", I;
    Tconsi = -49 "0hY5", "TCONSI", I;
    // Class 3 / X: loads and stores.
    Lt = 82 "0h31", "LT", I;
    Lw = 84 "0h33", "LW", I;
    St = -80 "0hX1", "ST", S;
    Sw = -78 "0hX3", "SW", S;
    // Class 4: control transfer.
    Jal = 109 "0h41", "JAL", J;
    Jalr = 110 "0h42", "JALR", I;
    B3 = 111 "0h43", "B3", B3;
    // Class 5: upper immediates.
    Lui = 136 "0h51", "LUI", U;
    Auipc = 137 "0h52", "AUIPC", U;
    // Class 6 / U: extension "B" computation.
    Band = 163 "0h61", "BAND", R;
    Bor = 164 "0h62", "BOR", R;
    Bxor = 165 "0h63", "BXOR", R;
    Bsh = 166 "0h64", "BSH", R;
    Wrap = 167 "0h65", "WRAP", R;
    Bmul = 168 "0h66", "BMUL", R;
    Bmulh = 169 "0h67", "BMULH", R;
    Bandi = -161 "0hU1", "BANDI", I;
    Bori = -160 "0hU2", "BORI", I;
    Bxori = -159 "0hU3", "BXORI", I;
    Bshi = -158 "0hU4", "BSHI", I;
    // Class 7 / S: extension "B" octet loads and stores.
    Lo8u = 190 "0h71", "LO8U", I;
    Lo16u = 191 "0h72", "LO16U", I;
    Lo32u = 193 "0h74", "LO32U", I;
    Lo8s = 188 "0h7Z", "LO8S", I;
    Lo16s = 187 "0h7Y", "LO16S", I;
    Lo32s = 185 "0h7W", "LO32S", I;
    So8 = -188 "0hS1", "SO8", S;
    So16 = -187 "0hS2", "SO16", S;
    So32 = -185 "0hS4", "SO32", S;
    // Class 8 / R: atomic access (spec §8.11).
    LrW = 219 "0h83", "LR.W", R;
    ScW = -213 "0hR3", "SC.W", R;
    // Class 9: system.
    Ecall = 244 "0h91", "ECALL", R;
    Ebreak = 245 "0h92", "EBREAK", R;
    // Class 9: privileged (spec §7.8).
    Csrrw = 246 "0h93", "CSRRW", I;
    Csrrs = 247 "0h94", "CSRRS", I;
    Csrrc = 248 "0h95", "CSRRC", I;
    Sret = 249 "0h96", "SRET", R;
    Mret = 250 "0h97", "MRET", R;
    Wfi = 251 "0h98", "WFI", R;
    // Class 9: privileged (spec §8.10).
    SfenceVma = 252 "0h99", "SFENCE.VMA", R;
    // Class A: extension "F" computation (spec §13.5).
    Fadd = 271 "0hA1", "FADD", R;
    Fsub = 272 "0hA2", "FSUB", R;
    Fmul = 273 "0hA3", "FMUL", R;
    Fma = 274 "0hA4", "FMA", R;
    Fdiv = 275 "0hA5", "FDIV", R;
    Fsqrt = 276 "0hA6", "FSQRT", R;
    Fcmp = 277 "0hA7", "FCMP", R;
    Ftow = 278 "0hA8", "FTOW", R;
    Wtof = 279 "0hA9", "WTOF", R;
    // Class B / N: extension "F" loads and stores (spec §13.6).
    Flw = 300 "0hB3", "FLW", I;
    Fld = 303 "0hB6", "FLD", I;
    Fsw = -294 "0hN3", "FSW", S;
    Fsd = -291 "0hN6", "FSD", S;
}

/// Number of trits in the `op` field.
pub const OP_TRITS: u32 = 6;

/// Index of each 6-trit opcode value (offset by 364) to its `Opcode`.
const TABLE_SIZE: usize = 729;
const TABLE: [Option<Opcode>; TABLE_SIZE] = {
    let mut table = [None; TABLE_SIZE];
    let mut i = 0;
    while i < Opcode::ALL.len() {
        let op = Opcode::ALL[i];
        table[(op as i16 + max_value(OP_TRITS) as i16) as usize] = Some(op);
        i += 1;
    }
    table
};

impl Opcode {
    /// The opcode with balanced value `value`, if it is assigned.
    #[must_use]
    pub const fn from_value(value: i16) -> Option<Self> {
        let index = value as i32 + max_value(OP_TRITS) as i32;
        if index < 0 || index >= TABLE_SIZE as i32 {
            None
        } else {
            TABLE[index as usize]
        }
    }

    /// The opcode's balanced value.
    #[must_use]
    pub const fn value(self) -> i16 {
        self as i16
    }

    /// The class digit (trits t3–t5), in −13 … +13.
    #[must_use]
    pub const fn class(self) -> i8 {
        split(self as i16 as i128, 3).0 as i8
    }

    /// Whether the opcode is one of the privileged instructions of spec §7.8
    /// and §8.10.
    #[must_use]
    pub const fn is_privileged(self) -> bool {
        matches!(
            self,
            Self::Csrrw
                | Self::Csrrs
                | Self::Csrrc
                | Self::Sret
                | Self::Mret
                | Self::Wfi
                | Self::SfenceVma
        )
    }

    /// Whether the opcode belongs to extension "B" (classes ±6 and ±7).
    #[must_use]
    pub const fn is_extension_b(self) -> bool {
        matches!(self.class(), 6 | -6 | 7 | -7)
    }

    /// Whether the opcode belongs to extension "F" (classes 10 and ±11).
    #[must_use]
    pub const fn is_extension_f(self) -> bool {
        matches!(self.class(), 10 | 11 | -11)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notation::parse_int;

    #[test]
    fn values_match_heptavintimal_in_spec() {
        for &op in Opcode::ALL {
            assert_eq!(parse_int(op.hept()), Ok(i128::from(op.value())), "{op:?}");
        }
    }

    #[test]
    fn lookup_is_exact() {
        let mut assigned = 0;
        for v in -364..=364 {
            if let Some(op) = Opcode::from_value(v) {
                assert_eq!(op.value(), v);
                assigned += 1;
            }
        }
        assert_eq!(assigned, Opcode::ALL.len());
        assert_eq!(Opcode::from_value(0), None, "opcode 0h00 is illegal");
        assert_eq!(Opcode::from_value(365), None);
    }

    #[test]
    fn negated_class_gives_immediate_or_store_form() {
        assert_eq!(Opcode::Addi.class(), -Opcode::Add.class());
        assert_eq!(Opcode::Sw.class(), -Opcode::Lw.class());
        assert_eq!(Opcode::So8.class(), -Opcode::Lo8u.class());
        assert_eq!(Opcode::ScW.class(), -Opcode::LrW.class());
        assert!(Opcode::Lo32s.is_extension_b());
        assert!(!Opcode::Lw.is_extension_b());
        assert_eq!(Opcode::Fsd.class(), -Opcode::Fld.class());
        for op in [Opcode::Fadd, Opcode::Wtof, Opcode::Flw, Opcode::Fsw] {
            assert!(op.is_extension_f() && !op.is_extension_b());
        }
    }
}
