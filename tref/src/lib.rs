//! # tref: the TRIUNE reference model
//!
//! A second implementation of the TISA base instruction set (spec chapter
//! 5), deliberately slow and simple: every value is a vector of trits, and
//! every computation works trit by trit with the tables of the foundations
//! chapter, never with host integer arithmetic. It exists to be a test
//! oracle for TVM, which computes on host integers for speed
//! ([ADR-0004](https://github.com/francisceioseph/triune/blob/main/docs/adr/0004-emulator-value-representation.md)).
//!
//! | Module | Role |
//! |--------|------|
//! | [`trits`] | exact balanced-ternary integers: add, multiply, compare, shift, wrap |
//! | [`alu`] | the computations of §5.3–§5.6: arithmetic, division, comparison, tritwise logic, shifts |
//! | [`real`] | real numbers (spec chapter 13): exact results, and what is left after a cut |
//! | [`machine`] | registers, `pc` and memory as trits; one instruction per step |
//!
//! Extension "B" (spec chapter 6) and the privileged architecture (spec
//! chapter 7) are not modelled: their instructions stop the model with
//! [`Exception::NotModelled`](machine::Exception::NotModelled).
//!
//! ```
//! use tisa::{Instruction, Reg, Word};
//! use tisa::instruction::{Imm15, ImmOp};
//! use tref::machine::Machine;
//!
//! // ADDI a0, zero, 42 at address 0h1000 (= 19683).
//! let base = Word::new(19_683).unwrap();
//! let mut m = Machine::new(base, 3, base);
//! let addi = Instruction::Imm { op: ImmOp::Addi, rd: Reg::A0, rs1: Reg::ZERO, imm: Imm15::new(42).unwrap() };
//! for (i, t) in addi.encode().to_trytes().into_iter().enumerate() {
//!     m.write(base.wrapping_add(i as i64), t);
//! }
//! m.step().unwrap();
//! assert_eq!(m.reg(Reg::A0), Word::new(42).unwrap());
//! ```

pub mod alu;
pub mod machine;
pub mod real;
pub mod trits;
