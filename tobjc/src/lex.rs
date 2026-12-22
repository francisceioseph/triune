//! Tokens of Triune Objective-C (`tobjc/language.md` §1).
//!
//! Literals keep their source text, which the generated C repeats, so that
//! `0t` and `0h` literals, suffixes and escapes reach `tricc` unchanged.

use crate::diag::{Diag, Pos};

/// A kind of token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// An identifier or keyword.
    Ident(String),
    /// A number or character literal, as written.
    Number(String),
    /// A string literal, `"…"`, as written with its quotes.
    Str(String),
    /// A C string literal, `c"…"`, as written without the `c`.
    CStr(String),
    /// An operator or punctuator.
    Punct(&'static str),
    /// The end of the file.
    Eof,
}

/// A token and where it starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    /// What the token is.
    pub kind: Kind,
    /// Its position.
    pub pos: Pos,
}

/// Punctuators, longest first.
const PUNCTS: &[&str] = &[
    "<=>", "&&&", "|||", "~~~", "<<=", ">>=", "...", "->", "??", "?.", "++", "--", "<<", ">>",
    "<=", ">=", "==", "!=", "&&", "||", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "{", "}",
    "[", "]", "(", ")", ";", ":", ",", ".", "?", "~", "!", "#", "+", "-", "*", "/", "%", "<", ">",
    "=", "&", "|", "^",
];

/// Splits `text` into tokens, ending with [`Kind::Eof`].
///
/// # Errors
///
/// Returns a diagnostic for a character that starts no token, or for an
/// unterminated comment or literal.
#[expect(clippy::too_many_lines, reason = "one branch per kind of token")]
pub fn tokens(text: &str) -> Result<Vec<Token>, Diag> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let (mut line, mut col) = (1, 1);
    let advance = |i: &mut usize, line: &mut u32, col: &mut u32, n: usize| {
        for _ in 0..n {
            if chars[*i] == '\n' {
                *line += 1;
                *col = 1;
            } else {
                *col += 1;
            }
            *i += 1;
        }
    };
    while i < chars.len() {
        let c = chars[i];
        let pos = Pos { line, col };
        let next = chars.get(i + 1).copied();
        if c.is_whitespace() {
            advance(&mut i, &mut line, &mut col, 1);
        } else if c == '/' && next == Some('/') {
            while i < chars.len() && chars[i] != '\n' {
                advance(&mut i, &mut line, &mut col, 1);
            }
        } else if c == '/' && next == Some('*') {
            // Comments nest.
            let mut depth = 0;
            loop {
                if i >= chars.len() {
                    return Err(Diag::new(pos, "unterminated comment"));
                }
                if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
                    depth += 1;
                    advance(&mut i, &mut line, &mut col, 2);
                } else if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    advance(&mut i, &mut line, &mut col, 2);
                    if depth == 0 {
                        break;
                    }
                } else {
                    advance(&mut i, &mut line, &mut col, 1);
                }
            }
        } else if c == 'c' && next == Some('"') {
            let end =
                quoted(&chars, i + 1, '"').ok_or_else(|| Diag::new(pos, "unterminated string"))?;
            let text: String = chars[i + 1..end].iter().collect();
            out.push(Token {
                kind: Kind::CStr(text),
                pos,
            });
            let n = end - i;
            advance(&mut i, &mut line, &mut col, n);
        } else if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                advance(&mut i, &mut line, &mut col, 1);
            }
            out.push(Token {
                kind: Kind::Ident(chars[start..i].iter().collect()),
                pos,
            });
        } else if c.is_ascii_digit() {
            let n = number(&chars[i..]);
            let start = i;
            advance(&mut i, &mut line, &mut col, n);
            out.push(Token {
                kind: Kind::Number(chars[start..i].iter().collect()),
                pos,
            });
        } else if c == '\'' || c == '"' {
            let end = quoted(&chars, i, c).ok_or_else(|| Diag::new(pos, "unterminated literal"))?;
            let text: String = chars[i..end].iter().collect();
            out.push(Token {
                kind: if c == '"' {
                    Kind::Str(text)
                } else {
                    Kind::Number(text)
                },
                pos,
            });
            let n = end - i;
            advance(&mut i, &mut line, &mut col, n);
        } else {
            let rest: String = chars[i..chars.len().min(i + 3)].iter().collect();
            let Some(p) = PUNCTS.iter().find(|p| rest.starts_with(**p)) else {
                return Err(Diag::new(pos, format!("unexpected character `{c}`")));
            };
            out.push(Token {
                kind: Kind::Punct(p),
                pos,
            });
            advance(&mut i, &mut line, &mut col, p.len());
        }
    }
    out.push(Token {
        kind: Kind::Eof,
        pos: Pos { line, col },
    });
    Ok(out)
}

/// The index just after the literal that opens with `quote` at `start`.
/// In a string, `\( … )` holds an expression, which may hold literals of
/// its own (ADR-0038).
fn quoted(chars: &[char], start: usize, quote: char) -> Option<usize> {
    let mut i = start + 1;
    while i < chars.len() {
        match chars[i] {
            '\\' if quote == '"' && chars.get(i + 1) == Some(&'(') => {
                i = interpolated(chars, i + 2)?;
            }
            '\\' => i += 2,
            '\n' => return None,
            c if c == quote => return Some(i + 1),
            _ => i += 1,
        }
    }
    None
}

/// The index just after the `)` that closes the expression of `\(` which
/// starts at `start`.
fn interpolated(chars: &[char], start: usize) -> Option<usize> {
    let mut depth = 1;
    let mut i = start;
    while i < chars.len() {
        match chars[i] {
            '"' | '\'' => i = quoted(chars, i, chars[i])?,
            '(' => {
                depth += 1;
                i += 1;
            }
            ')' => {
                depth -= 1;
                i += 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            '\n' => return None,
            _ => i += 1,
        }
    }
    None
}

/// A part of a string literal (ADR-0038).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    /// Text, as written, without quotes.
    Text(String),
    /// The source of an interpolated expression, and how many characters
    /// into the literal it starts.
    Expr(String, usize),
}

/// The parts of string literal `text`, written with its quotes; `None` if
/// it holds no `\( … )`.
#[must_use]
pub fn pieces(text: &str) -> Option<Vec<Piece>> {
    let chars: Vec<char> = text.chars().collect();
    let inner = chars.len() - 1;
    let mut out = Vec::new();
    let mut lit = String::new();
    let mut i = 1;
    while i < inner {
        if chars[i] == '\\' && chars.get(i + 1) == Some(&'(') {
            let end = interpolated(&chars, i + 2)?;
            out.push(Piece::Text(std::mem::take(&mut lit)));
            out.push(Piece::Expr(chars[i + 2..end - 1].iter().collect(), i + 2));
            i = end;
        } else if chars[i] == '\\' {
            lit.push(chars[i]);
            if let Some(c) = chars.get(i + 1) {
                lit.push(*c);
            }
            i += 2;
        } else {
            lit.push(chars[i]);
            i += 1;
        }
    }
    if out.is_empty() {
        return None;
    }
    out.push(Piece::Text(lit));
    out.retain(|p| *p != Piece::Text(String::new()));
    Some(out)
}

/// The number of octets of the string literal `text`, quotes included, once
/// its escapes are read, without the final NUL.
#[must_use]
pub fn literal_len(text: &str) -> usize {
    let bytes = text.as_bytes();
    let inner = &bytes[1..bytes.len() - 1];
    let mut n = 0;
    let mut i = 0;
    while i < inner.len() {
        if inner[i] == b'\\' && i + 1 < inner.len() {
            i += 1;
            match inner[i] {
                b'x' => {
                    i += 1;
                    while i < inner.len() && inner[i].is_ascii_hexdigit() {
                        i += 1;
                    }
                }
                b'0'..=b'7' => {
                    let start = i;
                    while i < inner.len() && i < start + 3 && (b'0'..=b'7').contains(&inner[i]) {
                        i += 1;
                    }
                }
                _ => i += 1,
            }
        } else {
            i += 1;
        }
        n += 1;
    }
    n
}

/// How long the number at the start of `s` is: letters and digits, a point,
/// and a sign after the `e` or the `p` of an exponent (ADR-0095). A point
/// before a letter is that of a message; but before a trit it belongs to a
/// literal in balanced ternary, as in `0t1.T` (ADR-0104).
fn number(s: &[char]) -> usize {
    let at = |i: usize| s.get(i).copied().unwrap_or(' ');
    let hex = at(0) == '0' && matches!(at(1), 'x' | 'X');
    let ternary = at(0) == '0' && at(1) == 't';
    let base27 = at(0) == '0' && at(1) == 'h';
    let exponent =
        |c: char| !base27 && matches!((hex || ternary, c), (false, 'e' | 'E') | (true, 'p' | 'P'));
    let ends = |c: char| {
        if ternary {
            return matches!(c, 'T' | '0' | '1');
        }
        (hex && (c.is_ascii_hexdigit() || c == 'p')) || !(c.is_alphabetic() || c == '.' || c == '_')
    };
    let mut n = 0;
    let mut point = base27;
    loop {
        let c = at(n);
        if c.is_ascii_alphanumeric() || c == '_' {
            n += 1;
            let signed = matches!(at(n), '+' | '-') && at(n + 1).is_ascii_digit();
            if exponent(c) && signed {
                n += 1;
            }
        } else if c == '.' && !point && ends(at(n + 1)) {
            point = true;
            n += 1;
        } else {
            return n;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str) -> Vec<Kind> {
        tokens(text).unwrap().into_iter().map(|t| t.kind).collect()
    }

    #[test]
    fn literals_keep_their_text() {
        assert_eq!(
            kinds("x = 0t1T0 + 'a'; c\"hi\\n\" \"ok\""),
            [
                Kind::Ident("x".into()),
                Kind::Punct("="),
                Kind::Number("0t1T0".into()),
                Kind::Punct("+"),
                Kind::Number("'a'".into()),
                Kind::Punct(";"),
                Kind::CStr("\"hi\\n\"".into()),
                Kind::Str("\"ok\"".into()),
                Kind::Eof,
            ]
        );
    }

    #[test]
    fn real_numbers_and_messages_to_none() {
        for text in [
            "1.5",
            "1.5e-3",
            "2e+10f",
            "0x1.8p-3",
            "0x.fp1",
            "1.",
            "3e8",
            "0.1t",
            "2.5tf",
            "0t1.T",
            "0t1.01p-3",
            "0t1p-3f",
            "0tT0.1p+2",
        ] {
            assert_eq!(
                kinds(text),
                [Kind::Number(text.into()), Kind::Eof],
                "{text}"
            );
        }
        for (text, n) in [
            ("0x1e+1", 4),
            ("0h1E+1", 4),
            ("x.y", 4),
            ("1..2", 5),
            ("0t1.x", 4),
            ("0t1.T.x", 4),
            ("0h1.T", 4),
        ] {
            assert_eq!(kinds(text).len(), n, "{text}: {:?}", kinds(text));
        }
    }

    #[test]
    fn comments_nest() {
        assert_eq!(
            kinds("/* a /* b */ c */ d // e"),
            [Kind::Ident("d".into()), Kind::Eof]
        );
    }

    #[test]
    fn strings_hold_expressions() {
        assert_eq!(
            kinds(r#""a \(f("b)")) c" x"#),
            [
                Kind::Str(r#""a \(f("b)")) c""#.into()),
                Kind::Ident("x".into()),
                Kind::Eof
            ]
        );
        assert_eq!(
            pieces(r#""n = \(n)\n""#),
            Some(vec![
                Piece::Text("n = ".into()),
                Piece::Expr("n".into(), 7),
                Piece::Text("\\n".into()),
            ])
        );
        assert_eq!(pieces(r#""\\(n)""#), None);
    }

    #[test]
    fn lengths_count_escapes_once() {
        assert_eq!(literal_len("\"Woof\""), 4);
        assert_eq!(literal_len("\"a\\n\\x41\\101\""), 4);
        assert_eq!(literal_len("\"é\""), 2);
    }
}
