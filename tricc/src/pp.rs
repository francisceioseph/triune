//! The preprocessor (C11 §6.10), in the subset of ADR-0022.
//!
//! Supported: `#include "…"` and `#include <…>`; object-like and
//! function-like `#define`, with `#`, `##` and `__VA_ARGS__`; `#undef`; `#if`, `#ifdef`,
//! `#ifndef`, `#elif`, `#else`, `#endif` with integer constant expressions
//! and `defined`; `#error`. Macro expansion follows C11 §6.10.3: arguments
//! are expanded before substitution, and the result is rescanned with the
//! macro's name hidden, using hide sets.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::diag::{Diagnostic, Pos, Result};
use crate::lex::{Kind, Token, tokenize};

/// The headers built into `tricc` (ADR-0022).
pub const BUILTIN_HEADERS: &[(&str, &str)] = &[
    ("stddef.h", include_str!("../include/stddef.h")),
    ("stdint.h", include_str!("../include/stdint.h")),
    ("stdbool.h", include_str!("../include/stdbool.h")),
    ("float.h", include_str!("../include/float.h")),
    ("limits.h", include_str!("../include/limits.h")),
    ("stdarg.h", include_str!("../include/stdarg.h")),
    ("triune.h", include_str!("../include/triune.h")),
];

/// The macros every translation unit starts with (spec §11.7, C11 §6.10.8).
const PREDEFINED: &[(&str, &str)] = &[
    ("__STDC__", "1"),
    ("__STDC_VERSION__", "201112L"),
    ("__STDC_HOSTED__", "0"),
    ("__triune__", "1"),
    ("__tric__", "1"),
    ("__LP64__", "1"),
    ("__CHAR_UNSIGNED__", "1"),
    ("__SIZEOF_SHORT__", "2"),
    ("__SIZEOF_INT__", "4"),
    ("__SIZEOF_LONG__", "8"),
    ("__SIZEOF_LONG_LONG__", "8"),
    ("__SIZEOF_POINTER__", "8"),
    ("__SIZEOF_SIZE_T__", "4"),
    ("__SIZEOF_PTRDIFF_T__", "4"),
];

/// How the preprocessor reads a file.
pub type Reader<'a> = &'a dyn Fn(&Path) -> std::io::Result<String>;

#[derive(Clone, Debug)]
struct Macro {
    /// The parameters of a function-like macro; `...` is `__VA_ARGS__`.
    params: Option<Vec<String>>,
    /// Whether the last parameter takes every argument left.
    variadic: bool,
    body: Vec<Token>,
}

/// One `#if` group being read.
#[derive(Debug)]
struct Cond {
    /// Whether some branch of the group has been taken.
    taken: bool,
    /// Whether `#else` has been seen.
    after_else: bool,
    pos: Pos,
}

/// The preprocessor's state for one translation unit.
struct Pp<'a> {
    macros: HashMap<String, Macro>,
    include_dirs: &'a [PathBuf],
    read: Reader<'a>,
    /// The tokens still to read, last first.
    input: Vec<Token>,
    conds: Vec<Cond>,
    /// The `#if` depth at the start of each file being read.
    file_depths: Vec<usize>,
    /// The directory of each file being read, for `#include "…"`.
    dirs: Vec<Option<PathBuf>>,
    out: Vec<Token>,
    /// What is known of each file read, for diagnostics.
    sources: Sources,
}

/// The files of a translation unit: for each, where it was included and
/// its text, so that a diagnostic can show the line and the chain of
/// `#include`s.
#[derive(Clone, Debug, Default)]
pub struct Sources {
    files: HashMap<Rc<str>, Source>,
}

/// Where a file was included, if it was, and its text, if it was read.
type Source = (Option<Pos>, Option<Rc<str>>);

impl Sources {
    /// Adds the include chain and the source line to `d`. A file known
    /// only by name, as `#line` gives one, is read with `read`.
    pub fn explain(&self, d: &mut Diagnostic, read: Reader<'_>) {
        let Some(pos) = d.pos.clone() else {
            return;
        };
        let text = if let Some((_, Some(text))) = self.files.get(&pos.file) {
            Some(text.to_string())
        } else {
            d.column_known = false;
            read(Path::new(&*pos.file)).ok()
        };
        d.source = text.and_then(|t| {
            t.lines()
                .nth(pos.line.saturating_sub(1) as usize)
                .map(str::to_owned)
        });
        let mut file = pos.file;
        while let Some((Some(at), _)) = self.files.get(&file) {
            if d.included_from.len() > 200 {
                break;
            }
            d.included_from.push(at.to_string());
            file = at.file.clone();
        }
    }
}

/// Preprocesses the file `name` with contents `text`.
///
/// # Errors
///
/// Returns the first lexical or preprocessing error.
pub fn preprocess(
    name: &str,
    text: &str,
    include_dirs: &[PathBuf],
    read: Reader<'_>,
) -> Result<Vec<Token>> {
    preprocess_sources(name, text, include_dirs, read).map(|(toks, _)| toks)
}

/// As [`preprocess`], also returning the files read. An error comes with
/// its source line and include chain.
///
/// # Errors
///
/// Returns the first lexical or preprocessing error.
pub fn preprocess_sources(
    name: &str,
    text: &str,
    include_dirs: &[PathBuf],
    read: Reader<'_>,
) -> Result<(Vec<Token>, Sources)> {
    let mut pp = Pp {
        macros: HashMap::new(),
        include_dirs,
        read,
        input: Vec::new(),
        conds: Vec::new(),
        file_depths: Vec::new(),
        dirs: Vec::new(),
        out: Vec::new(),
        sources: Sources::default(),
    };
    let builtin: Rc<str> = "<built-in>".into();
    for (n, v) in PREDEFINED {
        let body = tokenize(&builtin, v)?;
        pp.macros.insert(
            (*n).to_string(),
            Macro {
                params: None,
                variadic: false,
                body: body[..body.len() - 1].to_vec(),
            },
        );
    }
    let dir = Path::new(name).parent().map(Path::to_path_buf);
    let done = pp.push_file(name, text, dir, None).and_then(|()| pp.run());
    if let Err(mut d) = done {
        pp.sources.explain(&mut d, read);
        return Err(d);
    }
    Ok((pp.out, pp.sources))
}

impl Pp<'_> {
    fn push_file(
        &mut self,
        name: &str,
        text: &str,
        dir: Option<PathBuf>,
        at: Option<&Pos>,
    ) -> Result<()> {
        if self.dirs.len() > 200 {
            return Err(Diagnostic::general(format!(
                "{name}: #include nested too deeply"
            )));
        }
        let file: Rc<str> = name.into();
        self.sources
            .files
            .insert(file.clone(), (at.cloned(), Some(text.into())));
        let toks = tokenize(&file, text)?;
        self.input.extend(toks.into_iter().rev());
        self.file_depths.push(self.conds.len());
        self.dirs.push(dir);
        Ok(())
    }

    fn next(&mut self) -> Option<Token> {
        self.input.pop()
    }

    fn peek(&self) -> Option<&Token> {
        self.input.last()
    }

    /// The rest of the current line, after a directive name.
    fn line(&mut self) -> Vec<Token> {
        let mut toks = Vec::new();
        while let Some(t) = self.peek() {
            if t.bol {
                break;
            }
            toks.push(self.next().expect("peeked"));
        }
        toks
    }

    fn run(&mut self) -> Result<()> {
        while let Some(tok) = self.next() {
            if tok.kind == Kind::FileEnd {
                let depth = self.file_depths.pop().expect("a file is open");
                self.dirs.pop();
                if self.conds.len() > depth {
                    let c = self.conds.pop().expect("deeper");
                    return Err(Diagnostic::error(&c.pos, "unterminated #if"));
                }
                continue;
            }
            if tok.is("#") && tok.bol {
                self.directive(&tok)?;
                continue;
            }
            let mut input = core::mem::take(&mut self.input);
            let expanded = self.expand(&tok, &mut input);
            self.input = input;
            if let Some(expanded) = expanded? {
                self.input.extend(expanded.into_iter().rev());
                continue;
            }
            self.out.push(tok);
        }
        Ok(())
    }

    fn directive(&mut self, hash: &Token) -> Result<()> {
        let Some(name_tok) = self.peek().filter(|t| !t.bol).cloned() else {
            return Ok(()); // the null directive
        };
        self.next();
        let name = name_tok.ident().unwrap_or("").to_string();
        match name.as_str() {
            "include" => self.include(&name_tok),
            "define" => self.define(&name_tok),
            "undef" => {
                let line = self.line();
                let id = single_ident(&line, &name_tok, "#undef")?;
                self.macros.remove(&id);
                Ok(())
            }
            "if" => {
                let line = self.line();
                let v = self.condition(&line, &name_tok)?;
                self.open_group(v, hash)
            }
            "ifdef" | "ifndef" => {
                let line = self.line();
                let id = single_ident(&line, &name_tok, &format!("#{name}"))?;
                let defined = self.macros.contains_key(&id);
                self.open_group(defined == (name == "ifdef"), hash)
            }
            "elif" | "else" => {
                let line = self.line();
                let Some(c) = self.conds.last_mut() else {
                    return Err(Diagnostic::error(
                        &name_tok.pos,
                        format!("#{name} without #if"),
                    ));
                };
                if c.after_else {
                    return Err(Diagnostic::error(
                        &name_tok.pos,
                        format!("#{name} after #else"),
                    ));
                }
                if name == "else" {
                    if !line.is_empty() {
                        return Err(Diagnostic::error(&line[0].pos, "extra tokens after #else"));
                    }
                    c.after_else = true;
                }
                // The previous branch was taken, since we were reading it.
                c.taken = true;
                self.skip(hash)
            }
            "endif" => {
                let line = self.line();
                if !line.is_empty() {
                    return Err(Diagnostic::error(&line[0].pos, "extra tokens after #endif"));
                }
                if self.conds.len() <= *self.file_depths.last().expect("a file is open") {
                    return Err(Diagnostic::error(&name_tok.pos, "#endif without #if"));
                }
                self.conds.pop();
                Ok(())
            }
            "error" => {
                let line = self.line();
                let text: Vec<String> = line.iter().map(Token::spelling).collect();
                Err(Diagnostic::error(
                    &hash.pos,
                    format!("#error {}", text.join(" ")),
                ))
            }
            "line" => self.line_directive(&name_tok),
            // None is known here, and one that is not known is ignored
            // (C11 §6.10.6).
            "pragma" => {
                self.line();
                Ok(())
            }
            _ => Err(Diagnostic::error(
                &name_tok.pos,
                format!("unknown directive #{}", name_tok.spelling()),
            )),
        }
    }

    fn open_group(&mut self, take: bool, hash: &Token) -> Result<()> {
        self.conds.push(Cond {
            taken: take,
            after_else: false,
            pos: hash.pos.clone(),
        });
        if take { Ok(()) } else { self.skip(hash) }
    }

    /// Skips the lines of a group that is not taken, up to the `#elif`,
    /// `#else` or `#endif` that ends it, and handles that directive.
    fn skip(&mut self, start: &Token) -> Result<()> {
        let mut depth = 0;
        loop {
            let Some(tok) = self.next() else {
                return Err(Diagnostic::error(&start.pos, "unterminated #if"));
            };
            if tok.kind == Kind::FileEnd {
                return Err(Diagnostic::error(&start.pos, "unterminated #if"));
            }
            if !(tok.is("#") && tok.bol) {
                continue;
            }
            let Some(name_tok) = self.peek().filter(|t| !t.bol).cloned() else {
                continue;
            };
            let name = name_tok.ident().unwrap_or("").to_string();
            match name.as_str() {
                "if" | "ifdef" | "ifndef" => depth += 1,
                "endif" if depth > 0 => depth -= 1,
                "endif" => {
                    self.next();
                    let line = self.line();
                    if !line.is_empty() {
                        return Err(Diagnostic::error(&line[0].pos, "extra tokens after #endif"));
                    }
                    self.conds.pop();
                    return Ok(());
                }
                "elif" | "else" if depth == 0 => {
                    self.next();
                    let line = self.line();
                    let c = self.conds.last_mut().expect("inside a group");
                    if c.after_else {
                        return Err(Diagnostic::error(
                            &name_tok.pos,
                            format!("#{name} after #else"),
                        ));
                    }
                    let take = if name == "else" {
                        if !line.is_empty() {
                            return Err(Diagnostic::error(
                                &line[0].pos,
                                "extra tokens after #else",
                            ));
                        }
                        c.after_else = true;
                        !c.taken
                    } else if c.taken {
                        false
                    } else {
                        self.condition(&line, &name_tok)?
                    };
                    if take {
                        self.conds.last_mut().expect("inside a group").taken = true;
                        return Ok(());
                    }
                }
                _ => {}
            }
            // Skip the rest of the directive's line.
            self.line();
        }
    }

    /// `#line N` or `#line N "file"` (C11 §6.10.4): the next line of the
    /// file is line N, of the file named. The tokens still to read from this
    /// file get the new positions.
    fn line_directive(&mut self, at: &Token) -> Result<()> {
        let line = self.line();
        let (n, name) = match line.as_slice() {
            [n] => (n, None),
            [n, s] => match &s.kind {
                Kind::Str(s) => (n, Some(String::from_utf8_lossy(s).into_owned())),
                _ => {
                    return Err(Diagnostic::error(
                        &at.pos,
                        "#line expects a number and a \"file\"",
                    ));
                }
            },
            _ => {
                return Err(Diagnostic::error(
                    &at.pos,
                    "#line expects a number and a \"file\"",
                ));
            }
        };
        let number = match &n.kind {
            Kind::Number(s) => s.parse::<u32>().ok().filter(|&v| v > 0),
            _ => None,
        };
        let Some(number) = number else {
            return Err(Diagnostic::error(
                &n.pos,
                "#line expects a line number from 1",
            ));
        };
        let here = at.pos.file.clone();
        let file: Rc<str> = match name {
            Some(name) => {
                let file: Rc<str> = name.into();
                self.sources
                    .files
                    .entry(file.clone())
                    .or_insert((None, None));
                file
            }
            None => here.clone(),
        };
        // The directive's own line is `at.pos.line`; the next one becomes
        // `number`.
        let delta = i64::from(number) - i64::from(at.pos.line) - 1;
        for t in self.input.iter_mut().rev() {
            if t.kind == Kind::FileEnd {
                break;
            }
            if Rc::ptr_eq(&t.pos.file, &here) {
                t.pos.line = u32::try_from(i64::from(t.pos.line) + delta).unwrap_or(1);
                t.pos.file = file.clone();
            }
        }
        Ok(())
    }

    fn include(&mut self, at: &Token) -> Result<()> {
        let line = self.line();
        let (name, angled) = match line.as_slice() {
            [t] if matches!(t.kind, Kind::Str(_)) => {
                let Kind::Str(s) = &t.kind else {
                    unreachable!()
                };
                (String::from_utf8_lossy(s).into_owned(), false)
            }
            [first, rest @ ..] if first.is("<") && rest.last().is_some_and(|t| t.is(">")) => {
                let inner = &rest[..rest.len() - 1];
                let mut s = String::new();
                for t in inner {
                    if t.space && !s.is_empty() {
                        s.push(' ');
                    }
                    s.push_str(&t.spelling());
                }
                (s, true)
            }
            _ => {
                return Err(Diagnostic::error(
                    &at.pos,
                    "#include expects \"file\" or <file>",
                ));
            }
        };
        let mut candidates: Vec<PathBuf> = Vec::new();
        if !angled {
            let dir = self.dirs.last().cloned().flatten().unwrap_or_default();
            candidates.push(dir.join(&name));
        }
        candidates.extend(self.include_dirs.iter().map(|d| d.join(&name)));
        for path in &candidates {
            if let Ok(text) = (self.read)(path) {
                let shown = path.to_string_lossy().into_owned();
                return self.push_file(
                    &shown,
                    &text,
                    path.parent().map(Path::to_path_buf),
                    Some(&at.pos),
                );
            }
        }
        if let Some((_, text)) = BUILTIN_HEADERS.iter().find(|(n, _)| *n == name) {
            return self.push_file(&format!("<{name}>"), text, None, Some(&at.pos));
        }
        Err(Diagnostic::error(
            &at.pos,
            format!("cannot find include file \"{name}\""),
        ))
    }

    fn define(&mut self, at: &Token) -> Result<()> {
        let line = self.line();
        let Some(first) = line.first() else {
            return Err(Diagnostic::error(&at.pos, "#define needs a name"));
        };
        let Some(name) = first.ident().map(str::to_string) else {
            return Err(Diagnostic::error(
                &first.pos,
                "a macro name must be an identifier",
            ));
        };
        if name == "defined" {
            return Err(Diagnostic::error(
                &first.pos,
                "\"defined\" cannot be a macro name",
            ));
        }
        if name == "__VA_ARGS__" {
            return Err(Diagnostic::error(
                &first.pos,
                "\"__VA_ARGS__\" cannot be a macro name",
            ));
        }
        let mut variadic = false;
        let mut rest = &line[1..];
        let params = if rest.first().is_some_and(|t| t.is("(") && !t.space) {
            let mut params = Vec::new();
            let mut i = 1;
            if rest.get(1).is_some_and(|t| t.is(")")) {
                i = 2;
            } else {
                loop {
                    let Some(t) = rest.get(i) else {
                        return Err(Diagnostic::error(&first.pos, "unterminated parameter list"));
                    };
                    if t.is("...") {
                        if !rest.get(i + 1).is_some_and(|t| t.is(")")) {
                            return Err(Diagnostic::error(&t.pos, "expected ')' after '...'"));
                        }
                        variadic = true;
                        params.push("__VA_ARGS__".to_owned());
                        i += 2;
                        break;
                    }
                    let Some(p) = t.ident() else {
                        return Err(Diagnostic::error(&t.pos, "expected a parameter name"));
                    };
                    if p == "__VA_ARGS__" {
                        return Err(Diagnostic::error(
                            &t.pos,
                            "__VA_ARGS__ stands for the arguments of '...'",
                        ));
                    }
                    if params.iter().any(|q| q == p) {
                        return Err(Diagnostic::error(
                            &t.pos,
                            format!("duplicate parameter {p}"),
                        ));
                    }
                    params.push(p.to_string());
                    match rest.get(i + 1) {
                        Some(t) if t.is(",") => i += 2,
                        Some(t) if t.is(")") => {
                            i += 2;
                            break;
                        }
                        _ => {
                            return Err(Diagnostic::error(&t.pos, "expected ',' or ')'"));
                        }
                    }
                }
            }
            rest = &rest[i..];
            Some(params)
        } else {
            None
        };
        check_body(rest, params.as_deref(), variadic)?;
        let new = Macro {
            params,
            variadic,
            body: rest.to_vec(),
        };
        if let Some(old) = self.macros.get(&name) {
            if !same_macro(old, &new) {
                return Err(Diagnostic::error(
                    &first.pos,
                    format!("macro {name} redefined"),
                ));
            }
        }
        self.macros.insert(name, new);
        Ok(())
    }

    /// Evaluates the expression of `#if` or `#elif`.
    fn condition(&mut self, line: &[Token], at: &Token) -> Result<bool> {
        if line.is_empty() {
            return Err(Diagnostic::error(&at.pos, "#if needs an expression"));
        }
        // `defined` is replaced before macro expansion (C11 §6.10.1p4).
        let mut toks = Vec::new();
        let mut i = 0;
        while i < line.len() {
            let t = &line[i];
            if t.ident() == Some("defined") {
                let (name, len) = match (line.get(i + 1), line.get(i + 2), line.get(i + 3)) {
                    (Some(n), _, _) if n.ident().is_some() => (n.ident().map(str::to_string), 2),
                    (Some(l), Some(n), Some(r)) if l.is("(") && r.is(")") => {
                        (n.ident().map(str::to_string), 4)
                    }
                    _ => (None, 0),
                };
                let Some(name) = name else {
                    return Err(Diagnostic::error(&t.pos, "\"defined\" needs a macro name"));
                };
                let mut one = t.clone();
                one.kind = Kind::Number(
                    if self.macros.contains_key(&name) {
                        "1"
                    } else {
                        "0"
                    }
                    .into(),
                );
                toks.push(one);
                i += len;
            } else {
                toks.push(t.clone());
                i += 1;
            }
        }
        let toks = self.expand_all(toks)?;
        let mut e = Eval {
            toks: &toks,
            at: 0,
            pos: &at.pos,
        };
        let v = e.expr()?;
        if let Some(t) = toks.get(e.at) {
            return Err(Diagnostic::error(&t.pos, "extra tokens in #if expression"));
        }
        Ok(v != 0)
    }

    /// Expands every macro in `toks`, as the rescanning of C11 §6.10.3.4
    /// does, without reading past them.
    fn expand_all(&self, toks: Vec<Token>) -> Result<Vec<Token>> {
        let mut stack: Vec<Token> = toks.into_iter().rev().collect();
        let mut out = Vec::new();
        while let Some(tok) = stack.pop() {
            if let Some(expanded) = self.expand(&tok, &mut stack)? {
                stack.extend(expanded.into_iter().rev());
            } else {
                out.push(tok);
            }
        }
        Ok(out)
    }

    /// If `tok` names a macro that may expand here, removes its arguments
    /// from `src` and returns the expansion.
    fn expand(&self, tok: &Token, src: &mut Vec<Token>) -> Result<Option<Vec<Token>>> {
        let Some(name) = tok.ident() else {
            return Ok(None);
        };
        if tok.hide.contains(name) {
            return Ok(None);
        }
        if name == "__LINE__" || name == "__FILE__" {
            let mut t = tok.clone();
            t.kind = if name == "__LINE__" {
                Kind::Number(tok.pos.line.to_string())
            } else {
                Kind::Str(tok.pos.file.as_bytes().to_vec())
            };
            return Ok(Some(vec![t]));
        }
        let Some(m) = self.macros.get(name) else {
            return Ok(None);
        };
        let Some(params) = &m.params else {
            let mut hide = (*tok.hide).clone();
            hide.insert(name.to_string());
            return substitute(&m.body, tok, &Rc::new(hide), None).map(Some);
        };
        if !src.last().is_some_and(|t| t.is("(")) {
            return Ok(None);
        }
        src.pop();
        let mut args: Vec<Vec<Token>> = vec![Vec::new()];
        let mut depth = 0;
        let rparen = loop {
            let Some(t) = src.pop() else {
                return Err(Diagnostic::error(
                    &tok.pos,
                    format!("unterminated call of macro {name}"),
                ));
            };
            if t.kind == Kind::FileEnd {
                return Err(Diagnostic::error(
                    &tok.pos,
                    format!("unterminated call of macro {name}"),
                ));
            }
            if t.is("(") {
                depth += 1;
            } else if t.is(")") {
                if depth == 0 {
                    break t;
                }
                depth -= 1;
            } else if t.is(",") && depth == 0 && !(m.variadic && args.len() == params.len()) {
                args.push(Vec::new());
                continue;
            }
            args.last_mut().expect("one argument at least").push(t);
        };
        if params.is_empty() && args.len() == 1 && args[0].is_empty() {
            args.clear();
        }
        // `f(a, ...)` called as `f(x)`, which C23 allows and C11 does not.
        if m.variadic && args.len() + 1 == params.len() {
            args.push(Vec::new());
        }
        if args.len() != params.len() {
            return Err(Diagnostic::error(
                &tok.pos,
                format!(
                    "macro {name} takes {} argument(s), {} given",
                    params.len(),
                    args.len()
                ),
            ));
        }
        let mut expanded = Vec::with_capacity(args.len());
        for a in &args {
            expanded.push(self.expand_all(a.clone())?);
        }
        let mut hide: BTreeSet<String> = tok.hide.intersection(&rparen.hide).cloned().collect();
        hide.insert(name.to_string());
        let args = Args {
            params,
            written: &args,
            expanded: &expanded,
        };
        substitute(&m.body, tok, &Rc::new(hide), Some(&args)).map(Some)
    }
}

/// The arguments of a call of a function-like macro.
struct Args<'m> {
    params: &'m [String],
    /// Each argument as written, for `#` and `##`.
    written: &'m [Vec<Token>],
    /// Each argument with its macros expanded, for everything else.
    expanded: &'m [Vec<Token>],
}

impl Args<'_> {
    /// Which parameter `t` names.
    fn index(&self, t: &Token) -> Option<usize> {
        let n = t.ident()?;
        self.params.iter().position(|p| p == n)
    }
}

/// Checks the operators in the body of a macro (C11 §6.10.3.2, §6.10.3.3),
/// and that only one with `...` names `__VA_ARGS__`.
fn check_body(body: &[Token], params: Option<&[String]>, variadic: bool) -> Result<()> {
    if let Some(t) = body.iter().find(|t| t.ident() == Some("__VA_ARGS__")) {
        if !variadic {
            return Err(Diagnostic::error(
                &t.pos,
                "__VA_ARGS__ needs a macro with '...'",
            ));
        }
    }
    for (i, t) in body.iter().enumerate() {
        if t.is("##") && (i == 0 || i + 1 == body.len()) {
            return Err(Diagnostic::error(
                &t.pos,
                "## must stand between two tokens",
            ));
        }
        let Some(params) = params else {
            continue;
        };
        let named = |t: &Token| t.ident().is_some_and(|n| params.iter().any(|p| p == n));
        if t.is("#") && !body.get(i + 1).is_some_and(named) {
            return Err(Diagnostic::error(&t.pos, "# must come before a parameter"));
        }
    }
    Ok(())
}

/// The body of a macro with parameters replaced by their arguments and the
/// operators `#` and `##` applied, each token given `hide` and the position
/// of the macro's use. `args` is `None` for an object-like macro.
fn substitute(
    body: &[Token],
    at: &Token,
    hide: &Rc<BTreeSet<String>>,
    args: Option<&Args<'_>>,
) -> Result<Vec<Token>> {
    let mut out: Vec<Token> = Vec::new();
    let mut i = 0;
    while i < body.len() {
        let space = if i == 0 { at.space } else { body[i].space };
        let pasted = |k: usize| body.get(k).is_some_and(|t| t.is("##"));
        let (mut toks, mut next) = operand(
            body,
            i,
            at,
            args,
            !pasted(i + usize::from(body[i].is("#") && args.is_some()) + 1),
        );
        while pasted(next) {
            let (right, after) = operand(body, next + 1, at, args, false);
            toks = paste(toks, right, &body[next].pos)?;
            next = after;
        }
        for (k, mut t) in toks.into_iter().enumerate() {
            let mut h = (*t.hide).clone();
            h.extend(hide.iter().cloned());
            t.hide = Rc::new(h);
            if k == 0 {
                t.space = space;
                t.bol = false;
            }
            out.push(t);
        }
        i = next;
    }
    Ok(out)
}

/// What the part of a macro's body at `i` gives, and where the next part is:
/// an argument, expanded or as written, the string that `#` makes, or the
/// token itself.
fn operand(
    body: &[Token],
    i: usize,
    at: &Token,
    args: Option<&Args<'_>>,
    expanded: bool,
) -> (Vec<Token>, usize) {
    if let Some(args) = args {
        if body[i].is("#") {
            let k = args.index(&body[i + 1]).expect("checked by check_body");
            return (vec![stringize(&args.written[k], at)], i + 2);
        }
        if let Some(k) = args.index(&body[i]) {
            let from = if expanded {
                args.expanded
            } else {
                args.written
            };
            return (from[k].clone(), i + 1);
        }
    }
    let mut t = body[i].clone();
    t.pos = at.pos.clone();
    t.hide = Rc::default();
    (vec![t], i + 1)
}

/// The string literal of the operator `#`: the tokens as written, with one
/// space where there was white space between them.
fn stringize(toks: &[Token], at: &Token) -> Token {
    let mut text = String::new();
    for (i, t) in toks.iter().enumerate() {
        if i > 0 && (t.space || t.bol) {
            text.push(' ');
        }
        text.push_str(&t.written());
    }
    let mut t = at.clone();
    t.raw = Some(crate::lex::quote(text.as_bytes()).into());
    t.kind = Kind::Str(text.into_bytes());
    t.hide = Rc::default();
    t
}

/// The operator `##`: the last token of `a` and the first of `b` become one.
/// With nothing on a side, the other side is the result.
fn paste(mut a: Vec<Token>, b: Vec<Token>, pos: &Pos) -> Result<Vec<Token>> {
    let (Some(x), Some(y)) = (a.last(), b.first()) else {
        a.extend(b);
        return Ok(a);
    };
    let text = format!("{}{}", x.written(), y.written());
    let made = tokenize(&x.pos.file, &text).ok().filter(|t| t.len() == 2);
    let Some(mut t) = made.and_then(|t| t.into_iter().next()) else {
        return Err(Diagnostic::error(
            pos,
            format!(
                "'{}' and '{}' do not make one token with ##",
                x.written(),
                y.written()
            ),
        ));
    };
    t.pos = x.pos.clone();
    t.bol = x.bol;
    t.space = x.space;
    t.hide = Rc::new(x.hide.intersection(&y.hide).cloned().collect());
    a.pop();
    a.push(t);
    a.extend(b.into_iter().skip(1));
    Ok(a)
}

fn same_macro(a: &Macro, b: &Macro) -> bool {
    a.params == b.params
        && a.variadic == b.variadic
        && a.body.len() == b.body.len()
        && a.body
            .iter()
            .zip(&b.body)
            .enumerate()
            .all(|(i, (x, y))| x.kind == y.kind && (i == 0 || x.space == y.space))
}

fn single_ident(line: &[Token], at: &Token, what: &str) -> Result<String> {
    match line {
        [t] if t.ident().is_some() => Ok(t.ident().expect("checked").to_string()),
        _ => Err(Diagnostic::error(
            &at.pos,
            format!("{what} needs one macro name"),
        )),
    }
}

/// Evaluates a `#if` expression, after macro expansion (C11 §6.10.1).
/// Identifiers that remain are 0. Arithmetic is on 128-bit integers.
struct Eval<'t> {
    toks: &'t [Token],
    at: usize,
    pos: &'t Pos,
}

impl Eval<'_> {
    fn peek_is(&self, p: &str) -> bool {
        self.toks.get(self.at).is_some_and(|t| t.is(p))
    }

    fn eat(&mut self, p: &str) -> bool {
        if self.peek_is(p) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn err(&self, msg: &str) -> Diagnostic {
        let pos = self.toks.get(self.at).map_or(self.pos, |t| &t.pos);
        Diagnostic::error(pos, msg)
    }

    fn expr(&mut self) -> Result<i128> {
        let c = self.binary(0)?;
        if self.eat("?") {
            let a = self.expr()?;
            if !self.eat(":") {
                return Err(self.err("expected ':'"));
            }
            let b = self.expr()?;
            return Ok(if c != 0 { a } else { b });
        }
        Ok(c)
    }

    fn binary(&mut self, min: u8) -> Result<i128> {
        const OPS: &[(&str, u8)] = &[
            ("||", 1),
            ("&&", 2),
            ("|", 3),
            ("^", 4),
            ("&", 5),
            ("==", 6),
            ("!=", 6),
            ("<", 7),
            (">", 7),
            ("<=", 7),
            (">=", 7),
            ("<<", 8),
            (">>", 8),
            ("+", 9),
            ("-", 9),
            ("*", 10),
            ("/", 10),
            ("%", 10),
        ];
        let mut a = self.unary()?;
        loop {
            let Some(&(op, prec)) = OPS.iter().find(|(op, p)| *p > min && self.peek_is(op)) else {
                return Ok(a);
            };
            self.at += 1;
            let b = self.binary(prec)?;
            a = match op {
                "||" => i128::from(a != 0 || b != 0),
                "&&" => i128::from(a != 0 && b != 0),
                "|" => a | b,
                "^" => a ^ b,
                "&" => a & b,
                "==" => i128::from(a == b),
                "!=" => i128::from(a != b),
                "<" => i128::from(a < b),
                ">" => i128::from(a > b),
                "<=" => i128::from(a <= b),
                ">=" => i128::from(a >= b),
                "<<" => a.checked_shl(u32::try_from(b).unwrap_or(128)).unwrap_or(0),
                ">>" => a >> u32::try_from(b).unwrap_or(127).min(127),
                "+" => a.wrapping_add(b),
                "-" => a.wrapping_sub(b),
                "*" => a.wrapping_mul(b),
                _ => {
                    if b == 0 {
                        return Err(self.err("division by zero in #if"));
                    }
                    if op == "/" {
                        a.wrapping_div(b)
                    } else {
                        a.wrapping_rem(b)
                    }
                }
            };
        }
    }

    fn unary(&mut self) -> Result<i128> {
        if self.eat("+") {
            return self.unary();
        }
        if self.eat("-") {
            return Ok(self.unary()?.wrapping_neg());
        }
        if self.eat("~") {
            return Ok(!self.unary()?);
        }
        if self.eat("!") {
            return Ok(i128::from(self.unary()? == 0));
        }
        if self.eat("(") {
            let v = self.expr()?;
            if !self.eat(")") {
                return Err(self.err("expected ')'"));
            }
            return Ok(v);
        }
        let Some(t) = self.toks.get(self.at) else {
            return Err(self.err("expected an expression"));
        };
        self.at += 1;
        match &t.kind {
            Kind::Number(s) => crate::parse::integer_literal(s)
                .map(|(v, _)| v)
                .map_err(|m| Diagnostic::error(&t.pos, m)),
            Kind::Char(v) => Ok((*v).into()),
            Kind::Ident(_) => Ok(0),
            _ => Err(Diagnostic::error(&t.pos, "expected an expression")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pp(text: &str) -> Result<String> {
        let none = |_: &Path| Err(std::io::Error::from(std::io::ErrorKind::NotFound));
        let toks = preprocess("t.c", text, &[], &none)?;
        Ok(toks
            .iter()
            .map(Token::spelling)
            .collect::<Vec<_>>()
            .join(" "))
    }

    #[test]
    fn object_and_function_macros() {
        assert_eq!(
            pp("#define N 3\n#define SQ(x) ((x)*(x))\nSQ(N+1)").unwrap(),
            "( ( 3 + 1 ) * ( 3 + 1 ) )"
        );
        assert_eq!(pp("#define f(a,b) a b\nf((1,2),x)").unwrap(), "( 1 , 2 ) x");
        assert_eq!(pp("#define f(x) x\nf").unwrap(), "f");
    }

    #[test]
    fn recursion_stops() {
        assert_eq!(pp("#define x x+1\nx").unwrap(), "x + 1");
        assert_eq!(pp("#define a b\n#define b a\na").unwrap(), "a");
        assert_eq!(
            pp("#define f(x) g(x)\n#define g(x) f(x)\nf(1)").unwrap(),
            "f ( 1 )"
        );
    }

    #[test]
    fn arguments_expand_first() {
        assert_eq!(
            pp("#define id(x) x\n#define two 2\nid(id(two))").unwrap(),
            "2"
        );
    }

    /// The examples of C11 §6.10.3.5, as their results are given there.
    #[test]
    fn the_examples_of_c11() {
        // Example 3.
        let defs = "#define x 3\n#define f(a) f(x * (a))\n#undef x\n#define x 2\n#define g f\n\
                    #define z z[0]\n#define h g(~\n#define m(a) a(w)\n#define w 0,1\n\
                    #define t(a) a\n#define p() int\n#define q(x) x\n#define r(x,y) x ## y\n\
                    #define str(x) # x\n";
        let same = |text: &str, want: &str| {
            let norm = |s: &str| pp(s).unwrap();
            assert_eq!(norm(&format!("{defs}{text}")), norm(want), "{text}");
        };
        same(
            "f(y+1) + f(f(z)) % t(t(g)(0) + t)(1);",
            "f(2 * (y+1)) + f(2 * (f(2 * (z[0])))) % f(2 * (0)) + t(1);",
        );
        same(
            "g(x+(3,4)-w) | h 5) & m\n(f)^m(m);",
            "f(2 * (2+(3,4)-0,1)) | f(2 * (~ 5)) & f(2 * (0,1))^m(0,1);",
        );
        same(
            "p() i[q()] = { q(1), r(2,3), r(4,), r(,5), r(,) };",
            "int i[] = { 1, 23, 4, 5, };",
        );
        same(
            "char c[2][6] = { str(hello), str() };",
            "char c[2][6] = { \"hello\", \"\" };",
        );
        // Example 4.
        let defs = "#define str(s) # s\n#define xstr(s) str(s)\n\
                    #define debug(s, t) printf(\"x\" # s \"= %d, x\" # t \"= %s\", x ## s, x ## t)\n\
                    #define INCFILE(n) vers ## n\n#define glue(a, b) a ## b\n\
                    #define xglue(a, b) glue(a, b)\n#define HIGHLOW \"hello\"\n\
                    #define LOW LOW \", world\"\n";
        let same = |text: &str, want: &str| {
            assert_eq!(
                pp(&format!("{defs}{text}")).unwrap(),
                pp(want).unwrap(),
                "{text}"
            );
        };
        same(
            "debug(1, 2);",
            "printf(\"x\" \"1\" \"= %d, x\" \"2\" \"= %s\", x1, x2);",
        );
        // Without its `str(: @\n)`: a `@` or `\` alone is an error to `tricc`.
        same(
            r#"fputs(str(strncmp("abc\0d", "abc", '\4') == 0), s);"#,
            r#"fputs("strncmp(\"abc\\0d\", \"abc\", '\\4') == 0", s);"#,
        );
        same("xstr(INCFILE(2).h)", "\"vers2.h\"");
        same("glue(HIGH, LOW);", "\"hello\";");
        same("xglue(HIGH, LOW)", "\"hello\" \", world\"");
        // Example 5.
        same(
            "#define t(x,y,z) x ## y ## z\nint j[] = { t(1,2,3), t(,4,5), t(6,,7), t(8,9,), t(10,,), t(,11,), t(,,12), t(,,) };",
            "int j[] = { 123, 45, 67, 89, 10, 11, 12, };",
        );
        // Example 7.
        let defs = "#define debug(...) fprintf(stderr, __VA_ARGS__)\n\
                    #define showlist(...) puts(#__VA_ARGS__)\n\
                    #define report(test, ...) ((test)?puts(#test):\\\n printf(__VA_ARGS__))\n";
        let same = |text: &str, want: &str| {
            assert_eq!(
                pp(&format!("{defs}{text}")).unwrap(),
                pp(want).unwrap(),
                "{text}"
            );
        };
        same("debug(\"Flag\");", "fprintf(stderr, \"Flag\");");
        same(
            "debug(\"X = %d\\n\", x);",
            "fprintf(stderr, \"X = %d\\n\", x);",
        );
        same(
            "showlist(The first, second, and third items.);",
            "puts(\"The first, second, and third items.\");",
        );
        same(
            "report(x>y, \"x is %d but y is %d\", x, y);",
            "((x>y)?puts(\"x>y\"): printf(\"x is %d but y is %d\", x, y));",
        );
    }

    #[test]
    fn conditionals() {
        let src = "#if defined(A) || 2 > 1\nyes\n#else\nno\n#endif\n#ifdef A\nA\n#elif 0\nB\n#elif 1+1 == 2\nC\n#endif";
        assert_eq!(pp(src).unwrap(), "yes C");
        assert_eq!(
            pp("#if 0\n#if 1\nx\n#endif\n#else\ny\n#endif").unwrap(),
            "y"
        );
        assert_eq!(
            pp("#define V 3\n#if V * 2 == 6 && __triune__\nok\n#endif").unwrap(),
            "ok"
        );
    }

    #[test]
    fn builtin_headers_are_found() {
        assert!(pp("#include <stddef.h>\n#include <stdint.h>\n#include <limits.h>\n#include <stdbool.h>\n#include <stdarg.h>\n#include <triune.h>\n").is_ok());
    }

    #[test]
    fn line_directives_renumber_and_rename() {
        let none = |_: &Path| Err(std::io::Error::from(std::io::ErrorKind::NotFound));
        let toks = preprocess("t.c", "a\n#line 40 \"x.to\"\nb\nc\n#line 7\nd", &[], &none).unwrap();
        let at: Vec<String> = toks
            .iter()
            .filter(|t| t.kind != Kind::FileEnd)
            .map(|t| t.pos.to_string())
            .collect();
        assert_eq!(at, ["t.c:1:1", "x.to:40:1", "x.to:41:1", "x.to:7:1"]);
        assert!(pp("#line 0\n").is_err());
        assert!(pp("#line x\n").is_err());
    }

    #[test]
    fn an_error_in_a_header_shows_where_it_was_included() {
        let read = |p: &Path| {
            if p.ends_with("h.h") {
                Ok("int x;\n#error in the header\n".to_owned())
            } else {
                Err(std::io::Error::from(std::io::ErrorKind::NotFound))
            }
        };
        let e = preprocess("t.c", "int a;\n#include \"h.h\"\n", &[], &read).unwrap_err();
        assert_eq!(
            e.to_string(),
            "in file included from t.c:2:2:\n\
             h.h:2:1: error: #error in the header\n   \
             2 | #error in the header\n     | ^"
        );
    }

    #[test]
    fn errors() {
        assert_eq!(
            pp("#error stop here").unwrap_err().to_string(),
            "t.c:1:1: error: #error stop here\n   1 | #error stop here\n     | ^"
        );
        assert!(pp("#if 1\n").is_err());
        assert!(pp("#endif\n").is_err());
        assert!(pp("#define s(x) #y\n").is_err());
        assert!(pp("#define s(x) ## x\n").is_err());
        assert!(pp("#define s(x) x ##\n").is_err());
        assert!(pp("#define s __VA_ARGS__\n").is_err());
        assert!(pp("#define s(..., x) x\n").is_err());
        assert!(pp("#define s(a, b, ...) a\ns(1)").is_err());
        assert_eq!(
            pp("#define c(a, b) a ## b\nc(+, /)").unwrap_err().message,
            "'+' and '/' do not make one token with ##"
        );
        assert_eq!(pp("#pragma once\na\n").unwrap(), "a");
        assert!(pp("#define f(a) a\nf(1,2)").is_err());
        assert!(pp("#include \"nothing.h\"").is_err());
    }
}
