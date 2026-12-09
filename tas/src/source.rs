//! Macros and inclusion (spec §10.8): turns a source file into the lines
//! the assembler reads.
//!
//! Both are textual. A macro's body is copied in place of the statement that
//! expands it, with its parameters replaced; an included file is copied in
//! place of `.include`. Every line keeps the file and line where the
//! programmer wrote the statement, so that errors point there.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::assembler::{Diagnostic, is_mnemonic};
use crate::syntax::{code, head, is_label, split_args, string_operand};

/// How the assembler reads an included file.
pub type Reader<'a> = &'a dyn Fn(&Path) -> std::io::Result<String>;

/// One line for the assembler, with where it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceLine {
    /// The text to assemble.
    pub text: String,
    /// The included file it came from, or `None` for the main file.
    pub file: Option<String>,
    /// The line, from 1, in that file.
    pub line: usize,
}

struct Macro {
    params: Vec<String>,
    body: Vec<String>,
}

/// The file and line a statement is reported at.
#[derive(Clone)]
struct At {
    file: Option<String>,
    line: usize,
}

struct Expander<'a> {
    read: Reader<'a>,
    macros: HashMap<String, Macro>,
    lines: Vec<SourceLine>,
    errors: Vec<Diagnostic>,
    expansions: usize,
    including: Vec<PathBuf>,
    expanding: Vec<String>,
}

impl Expander<'_> {
    fn error(&mut self, at: &At, message: String) {
        self.errors.push(Diagnostic {
            file: at.file.clone(),
            line: Some(at.line),
            message,
        });
    }

    fn emit(&mut self, at: &At, text: String) {
        self.lines.push(SourceLine {
            text,
            file: at.file.clone(),
            line: at.line,
        });
    }

    /// Reads a whole file: its macro definitions and its other lines.
    fn file(&mut self, text: &str, file: Option<&str>, dir: &Path) {
        let mut lines = text.lines().enumerate();
        while let Some((index, raw)) = lines.next() {
            let at = At {
                file: file.map(str::to_owned),
                line: index + 1,
            };
            let (labels, name, rest) = head(code(raw));
            if name.is_some_and(|n| n.eq_ignore_ascii_case(".macro")) {
                if !labels.is_empty() {
                    self.error(&at, "a label cannot precede .macro".to_owned());
                }
                let mut body = Vec::new();
                let mut closed = false;
                for (_, raw) in lines.by_ref() {
                    match head(code(raw)).1 {
                        Some(n) if n.eq_ignore_ascii_case(".endm") => {
                            closed = true;
                            break;
                        }
                        Some(n) if n.eq_ignore_ascii_case(".macro") => {
                            self.error(&at, "a macro body cannot contain .macro".to_owned());
                        }
                        _ => body.push(raw.to_owned()),
                    }
                }
                if !closed {
                    self.error(&at, ".macro without .endm".to_owned());
                }
                self.define(&at, rest, body);
            } else {
                self.line(raw, &at, dir);
            }
        }
    }

    fn define(&mut self, at: &At, header: &str, body: Vec<String>) {
        let header = header.trim();
        let (name, params) = header
            .split_once(char::is_whitespace)
            .unwrap_or((header, ""));
        let params = split_args(params);
        if !is_label(name) {
            return self.error(at, format!("{name:?} is not a valid macro name"));
        }
        if let Some(p) = params.iter().find(|p| !is_label(p)) {
            return self.error(at, format!("{p:?} is not a valid parameter name"));
        }
        let key = name.to_ascii_uppercase();
        if is_mnemonic(&key) {
            return self.error(at, format!("macro {name} has the name of an instruction"));
        }
        if self.macros.contains_key(&key) {
            return self.error(at, format!("macro {name} is defined twice"));
        }
        self.macros.insert(key, Macro { params, body });
    }

    /// Handles one line that is not a macro definition.
    fn line(&mut self, raw: &str, at: &At, dir: &Path) {
        let (labels, name, rest) = head(code(raw));
        let Some(name) = name else {
            return self.emit(at, raw.to_owned());
        };
        let upper = name.to_ascii_uppercase();
        let labels: String = labels.iter().map(|l| [l, ": "].concat()).collect();
        if upper == ".ENDM" {
            return self.error(at, ".endm without .macro".to_owned());
        }
        if upper == ".INCLUDE" {
            if !labels.is_empty() {
                self.emit(at, labels);
            }
            return self.include(rest, at, dir);
        }
        if self.macros.contains_key(&upper) {
            if !labels.is_empty() {
                self.emit(at, labels);
            }
            return self.expand(&upper, name, rest, at, dir);
        }
        self.emit(at, raw.to_owned());
    }

    fn include(&mut self, operand: &str, at: &At, dir: &Path) {
        let path = match string_operand(operand).map(String::from_utf8) {
            Ok(Ok(path)) => dir.join(path),
            Ok(Err(_)) => return self.error(at, "the file name is not UTF-8".to_owned()),
            Err(message) => return self.error(at, format!(".include: {message}")),
        };
        if self.including.contains(&path) {
            return self.error(at, format!("{} includes itself", path.display()));
        }
        let text = match (self.read)(&path) {
            Ok(text) => text,
            Err(e) => return self.error(at, format!("cannot read {}: {e}", path.display())),
        };
        let name = path.display().to_string();
        let parent = path.parent().unwrap_or(Path::new("")).to_path_buf();
        self.including.push(path);
        self.file(&text, Some(&name), &parent);
        self.including.pop();
    }

    fn expand(&mut self, key: &str, name: &str, args: &str, at: &At, dir: &Path) {
        if self.expanding.iter().any(|k| k == key) {
            return self.error(at, format!("macro {name} expands itself"));
        }
        let args = split_args(args);
        let m = &self.macros[key];
        if args.len() != m.params.len() {
            let message = format!(
                "macro {name} takes {} arguments, found {}",
                m.params.len(),
                args.len()
            );
            return self.error(at, message);
        }
        self.expansions += 1;
        let unique = self.expansions.to_string();
        let body: Vec<String> = m
            .body
            .iter()
            .map(|line| substitute(line, &m.params, &args, &unique))
            .collect();
        self.expanding.push(key.to_owned());
        for line in body {
            self.line(&line, at, dir);
        }
        self.expanding.pop();
    }
}

/// Replaces `\param` by its argument and `\@` by `unique`. A backslash
/// followed by anything else is kept, so that string escapes survive.
fn substitute(line: &str, params: &[String], args: &[String], unique: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(i) = rest.find('\\') {
        out += &rest[..i];
        let after = &rest[i + 1..];
        if let Some(tail) = after.strip_prefix('@') {
            out += unique;
            rest = tail;
            continue;
        }
        let len = after
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(after.len());
        match params.iter().position(|p| *p == after[..len]) {
            Some(k) if len > 0 => {
                out += &args[k];
                rest = &after[len..];
            }
            _ => {
                out.push('\\');
                rest = after;
            }
        }
    }
    out + rest
}

/// Expands the macros and inclusions of a source file.
///
/// `dir` is the directory that relative `.include` paths start from.
///
/// # Errors
///
/// Returns every macro and inclusion error found.
pub fn expand(
    text: &str,
    dir: &Path,
    read: Reader<'_>,
) -> Result<Vec<SourceLine>, Vec<Diagnostic>> {
    let mut e = Expander {
        read,
        macros: HashMap::new(),
        lines: Vec::new(),
        errors: Vec::new(),
        expansions: 0,
        including: Vec::new(),
        expanding: Vec::new(),
    };
    e.file(text, None, dir);
    if e.errors.is_empty() {
        Ok(e.lines)
    } else {
        Err(e.errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(name: &Path) -> std::io::Result<String> {
        match name.to_str() {
            Some("lib/regs.s") => Ok(".equ SIZE, 3\n.include \"more.s\"\n".into()),
            Some("lib/more.s") => Ok("NOP\n".into()),
            Some("loop.s") => Ok(".include \"loop.s\"\n".into()),
            _ => Err(std::io::Error::from(std::io::ErrorKind::NotFound)),
        }
    }

    fn lines(text: &str) -> Vec<(Option<String>, usize, String)> {
        expand(text, Path::new(""), &files)
            .unwrap_or_else(|e| panic!("{e:?}"))
            .into_iter()
            .map(|l| (l.file, l.line, l.text.trim().to_owned()))
            .collect()
    }

    fn errors(text: &str) -> Vec<String> {
        expand(text, Path::new(""), &files)
            .unwrap_err()
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    #[test]
    fn expands_macros_with_parameters_and_unique_labels() {
        let text = "\
.macro push reg
        ADDI sp, sp, -3
        SW \\reg, 0(sp)   ; \\reg is saved
.endm
.macro twice x
w\\@:    push \\x
        push \\x
.endm
start:  twice a0
        .ascii \"\\n\"";
        let got = lines(text);
        let texts: Vec<&str> = got.iter().map(|l| l.2.as_str()).collect();
        assert_eq!(
            texts,
            [
                "start:",
                "w1:",
                "ADDI sp, sp, -3",
                "SW a0, 0(sp)   ; a0 is saved",
                "ADDI sp, sp, -3",
                "SW a0, 0(sp)   ; a0 is saved",
                ".ascii \"\\n\""
            ]
        );
        // Every expanded line is reported at the statement that expanded it.
        assert!(got[1..6].iter().all(|l| l.1 == 9));
    }

    #[test]
    fn includes_files_relative_to_the_includer() {
        let got = lines("  .include \"lib/regs.s\"\nRET");
        assert_eq!(
            got,
            [
                (Some("lib/regs.s".into()), 1, ".equ SIZE, 3".into()),
                (Some("lib/more.s".into()), 1, "NOP".into()),
                (None, 2, "RET".into()),
            ]
        );
    }

    #[test]
    fn reports_macro_and_include_errors() {
        assert_eq!(errors(".macro m\nNOP"), ["line 1: .macro without .endm"]);
        assert_eq!(errors(".endm"), ["line 1: .endm without .macro"]);
        assert_eq!(
            errors(".macro m a\n.endm\nm"),
            ["line 3: macro m takes 1 arguments, found 0"]
        );
        assert_eq!(
            errors(".macro m\nm\n.endm\nm"),
            ["line 4: macro m expands itself"]
        );
        assert_eq!(
            errors(".macro add\n.endm"),
            ["line 1: macro add has the name of an instruction"]
        );
        assert_eq!(
            errors(".macro m\n.endm\n.macro M\n.endm"),
            ["line 3: macro M is defined twice"]
        );
        assert_eq!(
            errors(".include \"loop.s\""),
            ["loop.s:1: loop.s includes itself"]
        );
        assert_eq!(
            errors(".include \"none.s\"")[0],
            "line 1: cannot read none.s: entity not found"
        );
    }
}
