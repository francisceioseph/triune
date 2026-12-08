//! Lexical and syntactic structure of one source line (spec §10.1–§10.4).
//!
//! A line becomes a [`Line`]: its labels and at most one [`Statement`]. Names
//! are not looked up here; the assembler decides what a mnemonic means.

use tisa::Reg;
use tisa::notation::parse_int;

/// A token of a source line.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    /// A name: mnemonic, directive, register or label.
    Ident(String),
    /// A number in any notation of §1.4.
    Number(i128),
    /// The octets of a string literal.
    Str(Vec<u8>),
    /// `%hi` or `%lo`, lower-cased.
    Percent(String),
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
                tokens.push(Token::Str(string(&mut chars)?));
            }
            '%' => {
                chars.next();
                let name: String = take_while(&mut chars, is_ident_char);
                tokens.push(Token::Percent(name.to_ascii_lowercase()));
            }
            '+' | '-' | '0'..='9' => {
                let mut text = String::new();
                if c == '+' || c == '-' {
                    text.push(c);
                    chars.next();
                }
                text += &take_while(&mut chars, |c| c.is_ascii_alphanumeric() || c == '_');
                let value =
                    parse_int(&text).map_err(|e| format!("invalid number {text:?}: {e}"))?;
                tokens.push(Token::Number(value));
            }
            c if is_ident_start(c) => {
                tokens.push(Token::Ident(take_while(&mut chars, is_ident_char)));
            }
            c => return Err(format!("unexpected character {c:?}")),
        }
    }
    Ok(tokens)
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

/// Reads a string literal after its opening quote (spec §10.2).
fn string(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Result<Vec<u8>, String> {
    let mut octets = Vec::new();
    loop {
        let c = chars.next().ok_or("unterminated string")?;
        match c {
            '"' => return Ok(octets),
            '\\' => {
                let e = chars.next().ok_or("unterminated string")?;
                octets.push(match e {
                    'n' => b'\n',
                    't' => b'\t',
                    'r' => b'\r',
                    '0' => 0,
                    '\\' => b'\\',
                    '"' => b'"',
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

/// A value operand (spec §10.4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expr {
    /// A number.
    Number(i128),
    /// A label, by name.
    Symbol(String),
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

    fn atom(&mut self) -> Result<Expr, String> {
        match self.next() {
            Some(Token::Number(n)) => Ok(Expr::Number(n)),
            Some(Token::Ident(name)) => Ok(Expr::Symbol(name)),
            _ => Err("expected a number or a label".to_owned()),
        }
    }

    fn operand(&mut self) -> Result<Operand, String> {
        let expr = match self.next() {
            Some(Token::Str(octets)) => return Ok(Operand::Str(octets)),
            Some(Token::LParen) => return Ok(Operand::Memory(None, self.base_register()?)),
            Some(Token::Ident(name)) => match register(&name) {
                Some(reg) => return Ok(Operand::Reg(reg)),
                None => Expr::Symbol(name),
            },
            Some(Token::Number(n)) => Expr::Number(n),
            Some(Token::Percent(op)) => {
                self.expect(&Token::LParen, "\"(\" after %")?;
                let inner = Box::new(self.atom()?);
                self.expect(&Token::RParen, "\")\"")?;
                match op.as_str() {
                    "hi" => Expr::Hi(inner),
                    "lo" => Expr::Lo(inner),
                    _ => return Err(format!("unknown operator %{op}")),
                }
            }
            _ => return Err("expected an operand".to_owned()),
        };
        if self.peek() == Some(&Token::LParen) {
            self.next();
            return Ok(Operand::Memory(Some(expr), self.base_register()?));
        }
        Ok(Operand::Value(expr))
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
