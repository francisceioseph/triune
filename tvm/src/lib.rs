//! # TVM: the TRIUNE virtual machine
//!
//! An emulator for the balanced-ternary TISA, running programs in the minimal
//! environment or on the full platform of spec chapter 9. The architecture itself (values, encoding,
//! semantics) lives in the [`tisa`] crate; this crate adds state and I/O.
//!
//! The layers, from the bottom up:
//!
//! | Module | Role |
//! |--------|------|
//! | [`bus`] | tryte-addressed memory: the [`Bus`](bus::Bus) trait and [`Ram`](bus::Ram) |
//! | [`access`] | multi-tryte loads and stores with alignment and fault order |
//! | [`trap`] | exceptions and what TVM reports about them |
//! | [`csr`] | control and status registers and their views (spec chapter 7) |
//! | [`hart`] | registers, `pc`, mode, the fetch–decode–execute step, traps and interrupts |
//! | [`block`] | basic blocks: decoded instructions that run without going back to `step` |
//! | [`env`](mod@env) | `ECALL` services: the [`Environment`](env::Environment) trait |
//! | [`image`] | the `TRIUNE-IMAGE 1` program format |
//! | [`machine`] | a hart, RAM and an environment, reset from an image |
//! | [`device`] | the console, timer and power controller of the full platform (spec §9.8) |
//! | [`platform`] | the full platform: RAM and devices on one bus, started from firmware and a kernel |
//! | [`screen`] | the screen, its blitter and cursor, and the pointer (spec §9.8) |
//!
//! ```
//! use tvm::env::MinimalEnv;
//! use tvm::image::Image;
//! use tvm::machine::{Config, Machine, Stop};
//!
//! // ADDI a5, zero, 1; ADDI a0, zero, 0; ECALL: exit with status 0.
//! let image: Image = "TRIUNE-IMAGE 1\nentry 0h1000\nsegment 0h1000\nw 0h10AZ1 0h5Z1 0h91\n"
//!     .parse()
//!     .unwrap();
//! let env = MinimalEnv::new(&b""[..], Vec::new(), Vec::new());
//! let mut machine = Machine::boot(Config::default(), &image, env).unwrap();
//! assert_eq!(machine.run(None).unwrap(), Stop::Exit(0));
//! ```

pub mod access;
pub mod block;
pub mod bus;
pub mod csr;
pub mod device;
pub mod env;
pub mod hart;
pub mod image;
pub mod machine;
pub mod network;
pub mod platform;
pub mod screen;
pub mod trap;
