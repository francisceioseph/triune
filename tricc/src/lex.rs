//! The lexer: source text to preprocessing tokens (C11 §6.4).
//!
//! Lines ending in a backslash are joined first (C11 §5.1.1.2). Comments
//! become white space. Character constants and string literals are decoded
//! here, to their octets; numbers stay as text until the parser reads them,
//! because the preprocessor may not need their values.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::rc::Rc;

use crate::diag::{Diagnostic, Pos, Result};

/// The punctuators, longest first, so that the first match is the longest.
const PUNCTUATORS: &[&str] = &[
    "...", "<<=", ">>=", "->", "++", "--", "<<", ">>", "<=", ">=", "==", "!=", "&&", "||", "*=",
    "/=", "%=", "+=", "-=", "&=", "^=", "|=", "##", "[", "]", "(", ")", "{", "}", ".", "&", "*",
    "+", "-", "~", "!", "/", "%", "<", ">", "^", "|", "?", ":", ";", "=", ",", "#",
];

/// What a token is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// An identifier or a keyword.
    Ident(String),
    /// A preprocessing number, as written: `42`, `0x1Fu`, `0t1T0`.
    Number(String),
    /// A character constant: the value of its octet.
    Char(i64),
    /// A string literal: its octets, without the terminating 0.
    Str(Vec<u8>),
    /// A punctuator.
    Punct(&'static str),
    /// The end of a file (used by the preprocessor to check `#if` nesting).
    FileEnd,
}

/// A preprocessing token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    /// What it is.
    pub kind: Kind,
    /// Where it starts.
    pub pos: Pos,
    /// Whether it is the first token on its line.
    pub bol: bool,
    /// Whether white space comes before it.
    pub space: bool,
    /// The macros that must not expand this token again (C11 §6.10.3.4).
    pub hide: Rc<BTreeSet<String>>,
    /// A character constant or a string literal as the source writes it,
    /// which `#` needs (C11 §6.10.3.2).
    pub raw: Option<Rc<str>>,
}

impl Token {
    /// Whether the token is the punctuator `p`.
    #[must_use]
    pub fn is(&self, p: &str) -> bool {
        matches!(&self.kind, Kind::Punct(q) if *q == p)
    }

    /// The identifier, if the token is one.
    #[must_use]
    pub fn ident(&self) -> Option<&str> {
        match &self.kind {
            Kind::Ident(s) => Some(s),
            _ => None,
        }
    }

    /// The token as it could be written in source.
    #[must_use]
    pub fn spelling(&self) -> String {
        match &self.kind {
            Kind::Ident(s) | Kind::Number(s) => s.clone(),
            Kind::Char(v) => format!("'\\x{v:02x}'"),
            Kind::Str(octets) => quote(octets),
            Kind::Punct(p) => (*p).to_string(),
            Kind::FileEnd => String::new(),
        }
    }

    /// The token as the source writes it.
    #[must_use]
    pub fn written(&self) -> String {
        self.raw
            .as_ref()
            .map_or_else(|| self.spelling(), ToString::to_string)
    }
}

/// `octets` as a C string literal.
#[must_use]
pub fn quote(octets: &[u8]) -> String {
    let mut s = String::from("\"");
    for &o in octets {
        match o {
            b'"' => s.push_str("\\\""),
            b'\\' => s.push_str("\\\\"),
            b'\n' => s.push_str("\\n"),
            b'\t' => s.push_str("\\t"),
            0x20..=0x7e => s.push(char::from(o)),
            _ => {
                let _ = write!(s, "\\x{o:02x}");
            }
        }
    }
    s.push('"');
    s
}

/// The characters of a file after lines are joined, with their positions.
struct Chars {
    items: Vec<(char, u32, u32)>,
    at: usize,
    file: Rc<str>,
}

impl Chars {
    fn new(file: &Rc<str>, text: &str) -> Self {
        let mut chars = Vec::with_capacity(text.len());
        let (mut line, mut col) = (1, 1);
        let mut it = text.chars().peekable();
        while let Some(c) = it.next() {
            if c == '\\' && it.peek() == Some(&'\n') {
                it.next();
                line += 1;
                col = 1;
                continue;
            }
            if c == '\r' && it.peek() == Some(&'\n') {
                continue;
            }
            chars.push((c, line, col));
            if c == '\n' {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
        }
        Self {
            items: chars,
            at: 0,
            file: file.clone(),
        }
    }

    fn peek(&self, k: usize) -> Option<char> {
        self.items.get(self.at + k).map(|c| c.0)
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek(0);
        self.at += 1;
        c
    }

    fn pos(&self) -> Pos {
        let (line, col) = self
            .items
            .get(self.at)
            .or_else(|| self.items.last())
            .map_or((1, 1), |c| (c.1, c.2));
        Pos {
            file: self.file.clone(),
            line,
            col,
        }
    }

    fn starts_with(&self, s: &str) -> bool {
        s.chars().enumerate().all(|(i, c)| self.peek(i) == Some(c))
    }
}

/// Splits `text`, the contents of `file`, into tokens. The last token is
/// [`Kind::FileEnd`].
///
/// # Errors
///
/// Returns the first lexical error: an unterminated comment, character
/// constant or string, a bad escape, or a stray character.
pub fn tokenize(file: &Rc<str>, text: &str) -> Result<Vec<Token>> {
    let mut cs = Chars::new(file, text);
    let mut out = Vec::new();
    let mut bol = true;
    let mut space = false;
    while let Some(c) = cs.peek(0) {
        if c == '\n' {
            cs.bump();
            bol = true;
            space = false;
            continue;
        }
        if c.is_whitespace() {
            cs.bump();
            space = true;
            continue;
        }
        if cs.starts_with("//") {
            while cs.peek(0).is_some_and(|c| c != '\n') {
                cs.bump();
            }
            space = true;
            continue;
        }
        if cs.starts_with("/*") {
            let pos = cs.pos();
            cs.bump();
            cs.bump();
            loop {
                if cs.starts_with("*/") {
                    cs.bump();
                    cs.bump();
                    break;
                }
                if cs.bump().is_none() {
                    return Err(Diagnostic::error(&pos, "unterminated comment"));
                }
            }
            space = true;
            continue;
        }
        let pos = cs.pos();
        let start = cs.at;
        let kind =
            if c.is_ascii_digit() || (c == '.' && cs.peek(1).is_some_and(|d| d.is_ascii_digit())) {
                Kind::Number(number(&mut cs))
            } else if c.is_ascii_alphabetic() || c == '_' {
                let mut s = String::new();
                while let Some(c) = cs
                    .peek(0)
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                {
                    s.push(c);
                    cs.bump();
                }
                Kind::Ident(s)
            } else if c == '\'' {
                cs.bump();
                let octets = quoted(&mut cs, '\'', &pos)?;
                match octets.as_slice() {
                    [o] => Kind::Char(i64::from(*o)),
                    [] => return Err(Diagnostic::error(&pos, "empty character constant")),
                    _ => {
                        return Err(Diagnostic::error(
                            &pos,
                            "a character constant must be one octet",
                        ));
                    }
                }
            } else if c == '"' {
                cs.bump();
                Kind::Str(quoted(&mut cs, '"', &pos)?)
            } else if let Some(p) = PUNCTUATORS.iter().find(|p| cs.starts_with(p)) {
                for _ in 0..p.len() {
                    cs.bump();
                }
                Kind::Punct(p)
            } else {
                return Err(Diagnostic::error(&pos, format!("stray character '{c}'")));
            };
        let raw = matches!(kind, Kind::Char(_) | Kind::Str(_)).then(|| {
            let written: String = cs.items[start..cs.at].iter().map(|c| c.0).collect();
            written.into()
        });
        out.push(Token {
            kind,
            pos,
            bol,
            space,
            hide: Rc::default(),
            raw,
        });
        bol = false;
        space = false;
    }
    out.push(Token {
        kind: Kind::FileEnd,
        pos: cs.pos(),
        bol: true,
        space: false,
        hide: Rc::default(),
        raw: None,
    });
    Ok(out)
}

/// A preprocessing number (C11 §6.4.8).
fn number(cs: &mut Chars) -> String {
    let mut s = String::new();
    while let Some(c) = cs.peek(0) {
        let exponent = matches!(c, '+' | '-') && s.ends_with(['e', 'E', 'p', 'P']);
        if c.is_ascii_alphanumeric() || c == '_' || c == '.' || exponent {
            s.push(c);
            cs.bump();
        } else {
            break;
        }
    }
    s
}

/// The octets of a character constant or string, up to the closing `end`.
fn quoted(cs: &mut Chars, end: char, start: &Pos) -> Result<Vec<u8>> {
    let mut octets = Vec::new();
    loop {
        let pos = cs.pos();
        match cs.bump() {
            None | Some('\n') => {
                return Err(Diagnostic::error(
                    start,
                    if end == '"' {
                        "unterminated string"
                    } else {
                        "unterminated character constant"
                    },
                ));
            }
            Some(c) if c == end => return Ok(octets),
            Some('\\') => octets.push(escape(cs, &pos)?),
            Some(c) => {
                let mut buf = [0; 4];
                octets.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            }
        }
    }
}

/// One escape sequence after its backslash (C11 §6.4.4.4).
fn escape(cs: &mut Chars, pos: &Pos) -> Result<u8> {
    let c = cs
        .bump()
        .ok_or_else(|| Diagnostic::error(pos, "bad escape"))?;
    Ok(match c {
        'n' => b'\n',
        't' => b'\t',
        'r' => b'\r',
        'a' => 7,
        'b' => 8,
        'f' => 12,
        'v' => 11,
        'e' => 27,
        '\\' | '\'' | '"' | '?' => c as u8,
        'x' => {
            let mut v: u32 = 0;
            let mut n = 0;
            while let Some(d) = cs.peek(0).and_then(|d| d.to_digit(16)) {
                cs.bump();
                v = v.saturating_mul(16).saturating_add(d);
                n += 1;
            }
            if n == 0 || v > 255 {
                return Err(Diagnostic::error(pos, "a \\x escape needs one octet"));
            }
            v as u8
        }
        '0'..='7' => {
            let mut v = c.to_digit(8).expect("octal digit");
            for _ in 0..2 {
                match cs.peek(0).and_then(|d| d.to_digit(8)) {
                    Some(d) => {
                        cs.bump();
                        v = v * 8 + d;
                    }
                    None => break,
                }
            }
            if v > 255 {
                return Err(Diagnostic::error(
                    pos,
                    "an octal escape must be at most \\377",
                ));
            }
            v as u8
        }
        _ => return Err(Diagnostic::error(pos, format!("unknown escape '\\{c}'"))),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str) -> Vec<Kind> {
        let file: Rc<str> = "t.c".into();
        tokenize(&file, text)
            .unwrap()
            .into_iter()
            .map(|t| t.kind)
            .collect()
    }

    #[test]
    fn tokens_of_a_line() {
        assert_eq!(
            kinds("x+=0t1T0; // c\n'a' \"b\\n\" a->b"),
            [
                Kind::Ident("x".into()),
                Kind::Punct("+="),
                Kind::Number("0t1T0".into()),
                Kind::Punct(";"),
                Kind::Char(97),
                Kind::Str(b"b\n".to_vec()),
                Kind::Ident("a".into()),
                Kind::Punct("->"),
                Kind::Ident("b".into()),
                Kind::FileEnd,
            ]
        );
    }

    #[test]
    fn lines_are_joined_and_positions_kept() {
        let file: Rc<str> = "t.c".into();
        let toks = tokenize(&file, "a \\\n b\n  c /* x\n */ d").unwrap();
        let at: Vec<(u32, u32, bool)> = toks
            .iter()
            .map(|t| (t.pos.line, t.pos.col, t.bol))
            .collect();
        assert_eq!(
            at[..4],
            [(1, 1, true), (2, 2, false), (3, 3, true), (4, 5, false)]
        );
    }

    #[test]
    fn errors_are_reported() {
        let file: Rc<str> = "t.c".into();
        let e = tokenize(&file, "\n  'ab'").unwrap_err();
        assert_eq!(
            e.to_string(),
            "t.c:2:3: error: a character constant must be one octet"
        );
        assert!(tokenize(&file, "/* x").is_err());
        assert!(tokenize(&file, "\"x").is_err());
        assert!(tokenize(&file, "@").is_err());
    }
}
