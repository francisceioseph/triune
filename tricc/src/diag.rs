//! Source positions and diagnostics.
//!
//! `tricc` stops at the first error in a file (ADR-0022) and reports it as
//! `file:line:column: error: message`.

use core::fmt;
use std::rc::Rc;

/// A position in a source file: 1-based line and column.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Pos {
    /// The file, as it was named when it was opened.
    pub file: Rc<str>,
    /// The line, from 1.
    pub line: u32,
    /// The column, from 1, counted in characters.
    pub col: u32,
}

impl fmt::Display for Pos {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}:{}", self.file, self.line, self.col)
    }
}

/// An error, or a warning, found in a program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// Where it is, if it is about one place.
    pub pos: Option<Pos>,
    /// Whether it is only a warning.
    pub warning: bool,
    /// What is wrong.
    pub message: String,
}

impl Diagnostic {
    /// An error at `pos`.
    pub fn error(pos: &Pos, message: impl Into<String>) -> Self {
        Self {
            pos: Some(pos.clone()),
            warning: false,
            message: message.into(),
        }
    }

    /// An error about no one place, such as a missing file.
    pub fn general(message: impl Into<String>) -> Self {
        Self {
            pos: None,
            warning: false,
            message: message.into(),
        }
    }

    /// A warning at `pos`.
    pub fn warning(pos: &Pos, message: impl Into<String>) -> Self {
        Self {
            pos: Some(pos.clone()),
            warning: true,
            message: message.into(),
        }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = if self.warning { "warning" } else { "error" };
        match &self.pos {
            Some(pos) => write!(f, "{pos}: {kind}: {}", self.message),
            None => write!(f, "{kind}: {}", self.message),
        }
    }
}

impl std::error::Error for Diagnostic {}

/// The result of a stage that stops at the first error.
pub type Result<T> = core::result::Result<T, Diagnostic>;
