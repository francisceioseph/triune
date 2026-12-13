//! Source positions and diagnostics.
//!
//! `tricc` stops at the first error in a file (ADR-0022) and reports it as
//! `file:line:column: error: message`. When the source is at hand, the
//! report also shows the line with a `^` under the column, and the chain of
//! `#include`s that led to the file.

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
    /// The `#include`s that led to the file, innermost first, as
    /// `file:line:column`.
    pub included_from: Vec<String>,
    /// The text of the line at `pos`, when it is known.
    pub source: Option<String>,
    /// Whether the column of `pos` is a column of `source`. It is not when
    /// `#line` names another file, such as the source in `TObjC` of generated C.
    pub column_known: bool,
}

impl Diagnostic {
    /// An error at `pos`.
    pub fn error(pos: &Pos, message: impl Into<String>) -> Self {
        Self {
            pos: Some(pos.clone()),
            warning: false,
            message: message.into(),
            included_from: Vec::new(),
            source: None,
            column_known: true,
        }
    }

    /// An error about no one place, such as a missing file.
    pub fn general(message: impl Into<String>) -> Self {
        Self {
            pos: None,
            warning: false,
            message: message.into(),
            included_from: Vec::new(),
            source: None,
            column_known: true,
        }
    }

    /// A warning at `pos`.
    pub fn warning(pos: &Pos, message: impl Into<String>) -> Self {
        Self {
            pos: Some(pos.clone()),
            warning: true,
            message: message.into(),
            included_from: Vec::new(),
            source: None,
            column_known: true,
        }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = if self.warning { "warning" } else { "error" };
        for at in &self.included_from {
            writeln!(f, "in file included from {at}:")?;
        }
        match &self.pos {
            Some(pos) => write!(f, "{pos}: {kind}: {}", self.message)?,
            None => write!(f, "{kind}: {}", self.message)?,
        }
        if let (Some(pos), Some(line)) = (&self.pos, &self.source) {
            if self.column_known {
                write!(f, "\n{}", caret(line, pos))?;
            } else {
                write!(f, "\n{:>4} | {line}", pos.line)?;
            }
        }
        Ok(())
    }
}

/// `line` with a `^` under the column of `pos`, numbered as compilers do:
///
/// ```text
///     3 |     return y;
///       |            ^
/// ```
#[must_use]
pub fn caret(line: &str, pos: &Pos) -> String {
    let number = pos.line.to_string();
    let gutter = " ".repeat(number.len().max(4));
    // A tab before the column stays a tab, so the `^` lines up.
    let pad: String = line
        .chars()
        .take(pos.col.saturating_sub(1) as usize)
        .map(|c| if c == '\t' { '\t' } else { ' ' })
        .collect();
    format!("{number:>4} | {line}\n{gutter} | {pad}^")
}

impl std::error::Error for Diagnostic {}

/// The result of a stage that stops at the first error.
pub type Result<T> = core::result::Result<T, Diagnostic>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_caret_marks_the_column() {
        let pos = Pos {
            file: "t.c".into(),
            line: 12,
            col: 9,
        };
        let mut d = Diagnostic::error(&pos, "y is not declared");
        d.source = Some("\treturn y;".into());
        d.included_from = vec!["main.c:3:1".into()];
        assert_eq!(
            d.to_string(),
            "in file included from main.c:3:1:\n\
             t.c:12:9: error: y is not declared\n  \
             12 | \treturn y;\n     | \t       ^"
        );
    }
}
