//! `tdb`, a debugger for Triune OS on TVM that goes back in time (ADR-0120).
//!
//! | Module | Holds |
//! |--------|-------|
//! | [`debugger`] | the commands |
//! | [`session`] | the machine, and any moment of its past |
//! | [`eval`] | expressions of C over its memory |
//! | [`view`] | which program a hart runs, its names, and who called whom |

pub mod debugger;
pub mod eval;
pub mod session;
pub mod view;
