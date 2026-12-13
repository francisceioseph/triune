//! Diagnostics: a position and a message.

use std::fmt;

/// A position in a source file, counted from 1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pos {
    /// The line.
    pub line: u32,
    /// The column, in characters.
    pub col: u32,
}

/// An error in a module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diag {
    /// Where.
    pub pos: Pos,
    /// What.
    pub message: String,
}

impl Diag {
    /// A diagnostic at `pos`.
    pub fn new(pos: Pos, message: impl Into<String>) -> Self {
        Diag {
            pos,
            message: message.into(),
        }
    }

    /// The diagnostic as `file:line:col: error: message`, followed by the
    /// line of `text` it is about, with a `^` under the column.
    #[must_use]
    pub fn render(&self, file: &str, text: &str) -> String {
        let head = format!(
            "{file}:{}:{}: error: {}",
            self.pos.line, self.pos.col, self.message
        );
        match text.lines().nth(self.pos.line.saturating_sub(1) as usize) {
            Some(line) if self.pos.line > 0 => format!("{head}\n{}", caret(line, self.pos)),
            _ => head,
        }
    }
}

impl fmt::Display for Diag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.pos.line, self.pos.col, self.message)
    }
}

/// `line` with a `^` under the column of `pos`, as `tricc` shows it.
fn caret(line: &str, pos: Pos) -> String {
    let number = pos.line.to_string();
    let gutter = " ".repeat(number.len().max(4));
    let pad: String = line
        .chars()
        .take(pos.col.saturating_sub(1) as usize)
        .map(|c| if c == '\t' { '\t' } else { ' ' })
        .collect();
    format!("{number:>4} | {line}\n{gutter} | {pad}^")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_caret_marks_the_column() {
        let d = Diag::new(Pos { line: 2, col: 5 }, "no");
        assert_eq!(
            d.render("m.to", "module M;\nfunc f() {}\n"),
            "m.to:2:5: error: no\n   2 | func f() {}\n     |     ^"
        );
    }
}
