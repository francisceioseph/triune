//! Lexical and syntactic structure of one source line (spec §10.1–§10.4).
//!
//! A line becomes a [`Line`]: its labels and at most one [`Statement`]. Names
//! are not looked up here; the assembler decides what a mnemonic means.

use tisa::Reg;
use tisa::notation::parse_int;
use tisa::real::{self, Format};

/// A token of a source line.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    /// A name: mnemonic, directive, register or label.
    Ident(String),
    /// A number in any notation of §1.4.
    Number(i128),
    /// A number with a point or an exponent, as written.
    Real(String),
    /// The octets of a string literal.
    Str(Vec<u8>),
    /// `%hi` or `%lo`, lower-cased.
    Percent(String),
    /// An arithmetic operator: `+`, `-`, `*`, `/` or `%`.
    Op(char),
    Comma,
    Colon,
    LParen,
    RParen,
}

const fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || c == '.'
}

const fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '.'
}

/// Splits a line into tokens, dropping the comment.
fn tokenize(line: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(&c) = chars.peek() {
        match c {
            ';' => break,
            c if c.is_whitespace() => {
                chars.next();
            }
            ',' | ':' | '(' | ')' => {
                chars.next();
                tokens.push(match c {
                    ',' => Token::Comma,
                    ':' => Token::Colon,
                    '(' => Token::LParen,
                    _ => Token::RParen,
                });
            }
            '"' => {
                chars.next();
                tokens.push(Token::Str(string(&mut chars, '"')?));
            }
            '\'' => {
                chars.next();
                let octets = string(&mut chars, '\'')?;
                let [octet] = octets[..] else {
                    return Err("a character literal must be one octet".to_owned());
                };
                tokens.push(Token::Number(octet.into()));
            }
            '%' => {
                chars.next();
                if chars.peek().is_some_and(|&c| is_ident_start(c)) {
                    let name: String = take_while(&mut chars, is_ident_char);
                    tokens.push(Token::Percent(name.to_ascii_lowercase()));
                } else {
                    tokens.push(Token::Op('%'));
                }
            }
            '+' | '-' | '*' | '/' => {
                chars.next();
                tokens.push(Token::Op(c));
            }
            '0'..='9' => {
                let text = number(&mut chars);
                tokens.push(match parse_int(&text) {
                    Ok(value) => Token::Number(value),
                    // The precision is that of the directive (spec §10.7).
                    Err(_) if real::parse(&text, Format::F54).is_some() => Token::Real(text),
                    Err(e) => return Err(format!("invalid number {text:?}: {e}")),
                });
            }
            c if is_ident_start(c) => {
                tokens.push(Token::Ident(take_while(&mut chars, is_ident_char)));
            }
            c => return Err(format!("unexpected character {c:?}")),
        }
    }
    Ok(tokens)
}

/// The text of a number, with a point and the sign of an exponent if it has them.
fn number(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    let part = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut text = take_while(chars, part);
    if text.starts_with("0h") {
        return text;
    }
    if chars.peek() == Some(&'.') {
        chars.next();
        text.push('.');
        text += &take_while(chars, part);
    }
    let marks = if text.starts_with("0t") {
        ['p', 'P']
    } else {
        ['e', 'E']
    };
    if text.ends_with(marks) && chars.peek().is_some_and(|&c| c == '+' || c == '-') {
        text.extend(chars.next());
        text += &take_while(chars, part);
    }
    text
}

fn take_while(
    chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
    f: impl Fn(char) -> bool,
) -> String {
    let mut s = String::new();
    while let Some(&c) = chars.peek() {
        if !f(c) {
            break;
        }
        s.push(c);
        chars.next();
    }
    s
}

/// Reads a string or character literal after its opening quote (spec §10.2).
fn string(
    chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
    quote: char,
) -> Result<Vec<u8>, String> {
    let mut octets = Vec::new();
    loop {
        let c = chars.next().ok_or("unterminated literal")?;
        match c {
            c if c == quote => return Ok(octets),
            '\\' => {
                let e = chars.next().ok_or("unterminated literal")?;
                octets.push(match e {
                    'n' => b'\n',
                    't' => b'\t',
                    'r' => b'\r',
                    '0' => 0,
                    '\\' => b'\\',
                    '"' => b'"',
                    '\'' => b'\'',
                    'x' => {
                        let hex: String = chars.by_ref().take(2).collect();
                        u8::from_str_radix(&hex, 16)
                            .ok()
                            .filter(|_| hex.len() == 2)
                            .ok_or_else(|| format!("invalid escape \\x{hex}"))?
                    }
                    other => return Err(format!("unknown escape \\{other}")),
                });
            }
            c => {
                let mut buf = [0; 4];
                octets.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            }
        }
    }
}

/// A value operand: an expression (spec §10.4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expr {
    /// A number or a character literal.
    Number(i128),
    /// A real number, as written: only for `.tfloat` and `.tdouble`.
    Real(String),
    /// A label or a constant, by name.
    Symbol(String),
    /// `-e`.
    Neg(Box<Expr>),
    /// `a op b`, with `op` one of `+ - * / %`.
    Binary(char, Box<Expr>, Box<Expr>),
    /// `%hi(x)`: the high 18 trits of `x`.
    Hi(Box<Expr>),
    /// `%lo(x)`: the low 9 trits of `x`.
    Lo(Box<Expr>),
}

/// One operand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operand {
    /// A register.
    Reg(Reg),
    /// A value: number, label, `%hi` or `%lo`.
    Value(Expr),
    /// `imm(rs1)`; `imm` may be omitted.
    Memory(Option<Expr>, Reg),
    /// A string literal's octets.
    Str(Vec<u8>),
}

impl Operand {
    /// How the operand is described in error messages.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Reg(_) => "a register",
            Self::Value(_) => "a value",
            Self::Memory(..) => "a memory operand",
            Self::Str(_) => "a string",
        }
    }
}

/// An instruction or directive with its operands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statement {
    /// The mnemonic or directive, upper-cased (directives keep their dot).
    pub name: String,
    /// The operands, in order.
    pub operands: Vec<Operand>,
}

/// A parsed source line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    /// Labels defined on this line.
    pub labels: Vec<String>,
    /// The statement, if any.
    pub statement: Option<Statement>,
}

/// The register a name denotes, in any case.
#[must_use]
pub fn register(name: &str) -> Option<Reg> {
    name.to_ascii_lowercase().parse().ok()
}

/// Whether `name` is a valid label: a letter or `_`, then letters, digits
/// and `_`, and not a register name (spec §10.2).
#[must_use]
pub fn is_label(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && register(name).is_none()
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Token> {
        let t = self.tokens.get(self.pos).cloned();
        self.pos += 1;
        t
    }

    fn expect(&mut self, token: &Token, what: &str) -> Result<(), String> {
        if self.next().as_ref() == Some(token) {
            Ok(())
        } else {
            Err(format!("expected {what}"))
        }
    }

    fn base_register(&mut self) -> Result<Reg, String> {
        let reg = match self.next() {
            Some(Token::Ident(name)) => {
                register(&name).ok_or_else(|| format!("{name:?} is not a register"))
            }
            _ => Err("expected a base register".to_owned()),
        }?;
        self.expect(&Token::RParen, "\")\"")?;
        Ok(reg)
    }

    /// `primary := number | name | %op(expr) | (expr)`
    fn primary(&mut self) -> Result<Expr, String> {
        match self.next() {
            Some(Token::Number(n)) => Ok(Expr::Number(n)),
            Some(Token::Real(text)) => Ok(Expr::Real(text)),
            Some(Token::Ident(name)) => {
                if register(&name).is_some() {
                    Err(format!("register {name} in an expression"))
                } else {
                    Ok(Expr::Symbol(name))
                }
            }
            Some(Token::Percent(op)) => {
                self.expect(&Token::LParen, "\"(\" after %")?;
                let inner = Box::new(self.expr()?);
                self.expect(&Token::RParen, "\")\"")?;
                match op.as_str() {
                    "hi" => Ok(Expr::Hi(inner)),
                    "lo" => Ok(Expr::Lo(inner)),
                    _ => Err(format!("unknown operator %{op}")),
                }
            }
            Some(Token::LParen) => {
                let e = self.expr()?;
                self.expect(&Token::RParen, "\")\"")?;
                Ok(e)
            }
            _ => Err("expected a value".to_owned()),
        }
    }

    /// `unary := (+|-) unary | primary`
    fn unary(&mut self) -> Result<Expr, String> {
        match self.peek() {
            Some(Token::Op('+')) => {
                self.next();
                self.unary()
            }
            Some(Token::Op('-')) => {
                self.next();
                Ok(match self.unary()? {
                    Expr::Number(n) => Expr::Number(-n),
                    e => Expr::Neg(Box::new(e)),
                })
            }
            _ => self.primary(),
        }
    }

    /// One level of left-associative binary operators.
    fn binary(
        &mut self,
        ops: &[char],
        operand: fn(&mut Self) -> Result<Expr, String>,
    ) -> Result<Expr, String> {
        let mut e = operand(self)?;
        while let Some(Token::Op(op)) = self.peek() {
            let op = *op;
            if !ops.contains(&op) {
                break;
            }
            self.next();
            e = Expr::Binary(op, Box::new(e), Box::new(operand(self)?));
        }
        Ok(e)
    }

    /// `expr := term ((+|-) term)*`, `term := unary ((*|/|%) unary)*`
    fn expr(&mut self) -> Result<Expr, String> {
        self.binary(&['+', '-'], |p| p.binary(&['*', '/', '%'], Self::unary))
    }

    fn operand(&mut self) -> Result<Operand, String> {
        match (self.peek(), self.tokens.get(self.pos + 1)) {
            (Some(Token::Str(_)), _) => {
                let Some(Token::Str(octets)) = self.next() else {
                    unreachable!()
                };
                return Ok(Operand::Str(octets));
            }
            (Some(Token::Ident(name)), next)
                if matches!(next, None | Some(Token::Comma)) && register(name).is_some() =>
            {
                let reg = register(name).expect("checked");
                self.next();
                return Ok(Operand::Reg(reg));
            }
            (Some(Token::LParen), Some(Token::Ident(name)))
                if register(name).is_some()
                    && self.tokens.get(self.pos + 2) == Some(&Token::RParen) =>
            {
                self.next();
                return Ok(Operand::Memory(None, self.base_register()?));
            }
            _ => {}
        }
        let expr = self.expr()?;
        if self.peek() == Some(&Token::LParen) {
            self.next();
            return Ok(Operand::Memory(Some(expr), self.base_register()?));
        }
        Ok(Operand::Value(expr))
    }
}

/// The code of a line: the text before a `;` that is outside string and
/// character literals (spec §10.1).
#[must_use]
pub fn code(line: &str) -> &str {
    let mut quote = None;
    let mut escaped = false;
    for (i, c) in line.char_indices() {
        match quote {
            Some(q) => {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == q {
                    quote = None;
                }
            }
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == ';' => return &line[..i],
            None => {}
        }
    }
    line
}

/// The labels and statement name at the start of a line's code, and the text
/// after the name. Used before a line is parsed, to find macros (spec §10.8).
#[must_use]
pub fn head(code: &str) -> (Vec<&str>, Option<&str>, &str) {
    let mut labels = Vec::new();
    let mut rest = code.trim_start();
    loop {
        let end = rest
            .char_indices()
            .find(|&(i, c)| !(is_ident_char(c) && (i > 0 || is_ident_start(c))))
            .map_or(rest.len(), |(i, _)| i);
        if end == 0 {
            return (labels, None, rest);
        }
        let (name, after) = rest.split_at(end);
        let after_space = after.trim_start();
        if let Some(next) = after_space.strip_prefix(':') {
            labels.push(name);
            rest = next.trim_start();
        } else {
            return (labels, Some(name), after);
        }
    }
}

/// Splits macro arguments at the commas that are outside parentheses and
/// literals, trimming each (spec §10.8).
#[must_use]
pub fn split_args(text: &str) -> Vec<String> {
    let text = text.trim();
    if text.is_empty() {
        return Vec::new();
    }
    let mut args = Vec::new();
    let (mut depth, mut quote, mut escaped, mut start) = (0_i32, None, false, 0);
    for (i, c) in text.char_indices() {
        match quote {
            Some(q) => {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == q {
                    quote = None;
                }
            }
            None => match c {
                '"' | '\'' => quote = Some(c),
                '(' => depth += 1,
                ')' => depth -= 1,
                ',' if depth == 0 => {
                    args.push(text[start..i].trim().to_owned());
                    start = i + 1;
                }
                _ => {}
            },
        }
    }
    args.push(text[start..].trim().to_owned());
    args
}

/// The octets of the one string literal in `text`.
///
/// # Errors
///
/// Returns a message if `text` is not exactly one string literal.
pub fn string_operand(text: &str) -> Result<Vec<u8>, String> {
    match &tokenize(text)?[..] {
        [Token::Str(octets)] => Ok(octets.clone()),
        _ => Err("expected one string".to_owned()),
    }
}

/// Parses one source line.
///
/// # Errors
///
/// Returns a message describing the first syntax error.
pub fn parse_line(text: &str) -> Result<Line, String> {
    let mut p = Parser {
        tokens: tokenize(text)?,
        pos: 0,
    };
    let mut line = Line::default();
    while let (Some(Token::Ident(name)), Some(Token::Colon)) =
        (p.tokens.get(p.pos), p.tokens.get(p.pos + 1))
    {
        if !is_label(name) {
            return Err(format!("{name:?} is not a valid label name"));
        }
        line.labels.push(name.clone());
        p.pos += 2;
    }
    let name = match p.next() {
        None => return Ok(line),
        Some(Token::Ident(name)) => name.to_ascii_uppercase(),
        Some(_) => return Err("expected an instruction or a directive".to_owned()),
    };
    let mut operands = Vec::new();
    if p.peek().is_some() {
        loop {
            operands.push(p.operand()?);
            match p.next() {
                None => break,
                Some(Token::Comma) => {}
                Some(_) => return Err("expected \",\" between operands".to_owned()),
            }
        }
    }
    line.statement = Some(Statement { name, operands });
    Ok(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stmt(text: &str) -> Statement {
        parse_line(text).unwrap().statement.unwrap()
    }

    #[test]
    fn parses_labels_and_operands() {
        let line = parse_line("loop: B3 a0, zero, done, done, +1 ; comment").unwrap();
        assert_eq!(line.labels, ["loop"]);
        let s = line.statement.unwrap();
        assert_eq!(s.name, "B3");
        assert_eq!(s.operands[0], Operand::Reg(Reg::A0));
        assert_eq!(s.operands[2], Operand::Value(Expr::Symbol("done".into())));
        assert_eq!(s.operands[4], Operand::Value(Expr::Number(1)));
    }

    #[test]
    fn scans_heads_and_arguments() {
        assert_eq!(code("x: .ascii \"a;b\" ; c"), "x: .ascii \"a;b\" ");
        assert_eq!(code("LI a0, ';' ; c"), "LI a0, ';' ");
        assert_eq!(
            head(" a: b : push a0, 3"),
            (vec!["a", "b"], Some("push"), " a0, 3")
        );
        assert_eq!(head(".macro m x"), (vec![], Some(".macro"), " m x"));
        assert_eq!(head("   "), (vec![], None, ""));
        assert_eq!(
            split_args(" a0, 4(sp) , \"x,y\", f(1,2)"),
            ["a0", "4(sp)", "\"x,y\"", "f(1,2)"]
        );
        assert_eq!(split_args("  "), Vec::<String>::new());
        assert_eq!(string_operand(" \"lib.s\" "), Ok(b"lib.s".to_vec()));
    }

    #[test]
    fn expressions_follow_precedence() {
        let e = |text: &str| match &stmt(&format!(".word {text}")).operands[0] {
            Operand::Value(e) => e.clone(),
            other => panic!("{other:?}"),
        };
        let n = |v| Box::new(Expr::Number(v));
        assert_eq!(
            e("1 + 2 * 3"),
            Expr::Binary('+', n(1), Box::new(Expr::Binary('*', n(2), n(3))))
        );
        assert_eq!(
            e("10 - 2 - 3"),
            Expr::Binary('-', Box::new(Expr::Binary('-', n(10), n(2))), n(3))
        );
        assert_eq!(e("-(x)"), Expr::Neg(Box::new(Expr::Symbol("x".into()))));
        assert_eq!(e("7 % 2"), Expr::Binary('%', n(7), n(2)));
        assert_eq!(e("'A'"), Expr::Number(65));
        assert_eq!(e("'\\n'"), Expr::Number(10));
        assert_eq!(e("'\\''"), Expr::Number(39));
        assert!(parse_line(".word 'é'").is_err(), "two octets");
        let s = stmt("LW t0, table + 3(a0)");
        assert_eq!(
            s.operands[1],
            Operand::Memory(
                Some(Expr::Binary(
                    '+',
                    Box::new(Expr::Symbol("table".into())),
                    n(3)
                )),
                Reg::A0
            )
        );
        let s = stmt("ADDI a0, a0, %lo(x + 1)");
        assert!(matches!(&s.operands[2], Operand::Value(Expr::Lo(_))));
    }

    #[test]
    fn case_rules() {
        let s = stmt("addi A0, Zero, 0h1y");
        assert_eq!(s.name, "ADDI");
        assert_eq!(
            s.operands[..2],
            [Operand::Reg(Reg::A0), Operand::Reg(Reg::ZERO)]
        );
        assert_eq!(s.operands[2], Operand::Value(Expr::Number(25)));
        assert_eq!(stmt("x: div.n a0, a0, a1").name, "DIV.N");
    }

    #[test]
    fn memory_operands_and_relocations() {
        let s = stmt("LW t0, -3(sp)");
        assert_eq!(
            s.operands[1],
            Operand::Memory(Some(Expr::Number(-3)), Reg::SP)
        );
        let s = stmt("SW t0, (sp)");
        assert_eq!(s.operands[1], Operand::Memory(None, Reg::SP));
        let s = stmt("LUI t0, %HI(table)");
        assert_eq!(
            s.operands[1],
            Operand::Value(Expr::Hi(Box::new(Expr::Symbol("table".into()))))
        );
    }

    #[test]
    fn strings_and_escapes() {
        let s = stmt(r#".ascii "a;b\n\x41\"""#);
        assert_eq!(s.operands[0], Operand::Str(b"a;b\nA\"".to_vec()));
        assert_eq!(
            stmt(".ascii \"é\"").operands[0],
            Operand::Str("é".as_bytes().to_vec())
        );
    }

    #[test]
    fn rejects_bad_syntax() {
        assert!(
            parse_line("a0: NOP").is_err(),
            "label spelled like a register"
        );
        assert!(parse_line("ADD a0 a1").is_err());
        assert!(parse_line(".ascii \"open").is_err());
        assert!(parse_line("LW t0, 3(x)").is_err());
        assert!(parse_line("ADDI a0, a0, 0t12").is_err());
        assert_eq!(parse_line("   ; only a comment").unwrap(), Line::default());
    }
}
