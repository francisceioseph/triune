//! The syntax tree of a module (`tobjc/language.md`).

use crate::diag::Pos;

/// A module: one `.to` file.
#[derive(Clone, Debug, Default)]
pub struct Module {
    /// The name after `module`.
    pub name: String,
    /// The headers of `cimport`, as written with their quotes.
    pub cimports: Vec<String>,
    /// The modules of `import`, in order.
    pub imports: Vec<Import>,
    /// The declarations, in order.
    pub items: Vec<Item>,
}

/// `import M;` or `import M { A, B };` (§1).
#[derive(Clone, Debug)]
pub struct Import {
    /// The module.
    pub module: String,
    /// The names imported, `None` for all the public ones.
    pub names: Option<Vec<String>>,
    /// Where `import` is.
    pub pos: Pos,
}

/// A declaration at the top level.
#[derive(Clone, Debug)]
pub enum Item {
    /// A class.
    Class(Class),
    /// An extension of a class or a protocol (§4.4).
    Extension(Extension),
    /// A protocol (§4.4).
    Protocol(Protocol),
    /// A function.
    Func(Func),
    /// A variable.
    Var(VarDecl),
}

/// A type as written: a C type, a class name, `id`, `SEL` or `Class`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ty {
    /// The words before the stars, such as `unsigned long` or `Animal`.
    pub words: Vec<String>,
    /// The type arguments, as in `TOArray<TOString>` (ADR-0035).
    pub args: Vec<Ty>,
    /// The number of `*`.
    pub stars: usize,
    /// `T?`: an object type that may hold `nil` (§2.2).
    pub optional: bool,
    /// Where the type starts.
    pub pos: Pos,
}

/// How a variable or property holds an object (ADR-0034).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ref {
    /// Counted: the object lives while it is held.
    #[default]
    Strong,
    /// `weak`: not counted, and set to `nil` when the object is freed.
    Weak,
    /// `unowned`: not counted, and left as it is.
    Unowned,
}

impl Ref {
    /// The keyword, with a space after it; empty for a strong reference.
    #[must_use]
    pub fn keyword(self) -> &'static str {
        match self {
            Ref::Strong => "",
            Ref::Weak => "weak ",
            Ref::Unowned => "unowned ",
        }
    }
}

/// What a class promises to threads (ADR-0115).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sharing {
    /// Nothing: one thread at a time may have its objects.
    #[default]
    None,
    /// `frozen class`: its objects never change once they are made.
    Frozen,
    /// `actor`: the methods of an object run one at a time.
    Actor,
}

/// A class declaration (§4).
#[derive(Clone, Debug)]
pub struct Class {
    /// The class's name.
    pub name: String,
    /// `frozen class` or `actor`.
    pub sharing: Sharing,
    /// Its type parameters, as in `TOArray<Element>`: only the
    /// Foundation's collections have them (ADR-0035).
    pub params: Vec<String>,
    /// The superclass named after the colon: the first name, if it is not
    /// a protocol, which the parser cannot tell.
    pub superclass: Option<String>,
    /// The protocols named after the superclass.
    pub protocols: Vec<String>,
    /// Properties and fields, in order.
    pub fields: Vec<Field>,
    /// Methods, in order.
    pub methods: Vec<Method>,
    /// `public`: in the module's interface.
    pub public: bool,
    /// Where `class` is.
    pub pos: Pos,
}

/// An extension: methods added to a class, or default methods of a
/// protocol (§4.4).
#[derive(Clone, Debug)]
pub struct Extension {
    /// The class or protocol extended.
    pub class: String,
    /// The protocols that it makes the class adopt.
    pub protocols: Vec<String>,
    /// The methods added.
    pub methods: Vec<Method>,
    /// `public`: in the module's interface.
    pub public: bool,
    /// Where `extension` is.
    pub pos: Pos,
}

/// A protocol (§4.4): methods without bodies.
#[derive(Clone, Debug)]
pub struct Protocol {
    /// Its name.
    pub name: String,
    /// The protocols it inherits.
    pub parents: Vec<String>,
    /// Its methods.
    pub methods: Vec<Method>,
    /// `public`: in the module's interface.
    pub public: bool,
    /// Where `protocol` is.
    pub pos: Pos,
}

/// A property or a field (§4.2).
#[derive(Clone, Debug)]
pub struct Field {
    /// Its type.
    pub ty: Ty,
    /// `weak` or `unowned`: how it holds its object (ADR-0034).
    pub reference: Ref,
    /// Its name.
    pub name: String,
    /// `readonly`: no setter.
    pub readonly: bool,
    /// `private`: a field without accessors.
    pub private: bool,
    /// `public`: its accessors are in the module's interface.
    pub public: bool,
    /// Where it is declared.
    pub pos: Pos,
}

/// What kind of method.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MethodKind {
    /// `func`.
    Instance,
    /// `class func`.
    Class,
    /// `init`.
    Init,
}

/// A method (§4.3).
#[derive(Clone, Debug)]
pub struct Method {
    /// Instance, class or initializer.
    pub kind: MethodKind,
    /// The base name: `init` for an initializer.
    pub base: String,
    /// The parameters.
    pub params: Vec<Param>,
    /// The result type, `None` for none.
    pub ret: Option<Ty>,
    /// `throws`: it may throw an error (ADR-0037).
    pub throws: bool,
    /// The body; empty in an interface and in a protocol.
    pub body: Vec<Stmt>,
    /// The body's source, its tokens separated by spaces, for interfaces,
    /// which repeat the default methods of protocols; empty without one.
    pub source: String,
    /// `optional`, in a protocol.
    pub optional: bool,
    /// `public`: in the module's interface.
    pub public: bool,
    /// Where the method starts.
    pub pos: Pos,
}

/// A parameter: `label name: T`.
#[derive(Clone, Debug)]
pub struct Param {
    /// The label, `None` for `_`.
    pub label: Option<String>,
    /// The name inside the body.
    pub name: String,
    /// The type.
    pub ty: Ty,
}

/// A function at the top level (§3).
#[derive(Clone, Debug)]
pub struct Func {
    /// Its name.
    pub name: String,
    /// The parameters; labels are ignored.
    pub params: Vec<Param>,
    /// The result type.
    pub ret: Option<Ty>,
    /// `throws`: it may throw an error (ADR-0037).
    pub throws: bool,
    /// The body.
    pub body: Vec<Stmt>,
    /// `private`: local to the file.
    pub private: bool,
    /// `public`: in the module's interface.
    pub public: bool,
    /// Where it starts.
    pub pos: Pos,
}

/// A declaration of variables, `T a = e, b;`.
#[derive(Clone, Debug)]
pub struct VarDecl {
    /// The base type.
    pub ty: Ty,
    /// `weak` or `unowned`: how its variables hold their objects.
    pub reference: Ref,
    /// Each declarator.
    pub vars: Vec<Declarator>,
    /// `private` at the top level.
    pub private: bool,
    /// `public` at the top level: in the module's interface.
    pub public: bool,
}

/// One variable of a declaration.
#[derive(Clone, Debug)]
pub struct Declarator {
    /// Stars beyond the base type's.
    pub stars: usize,
    /// The name.
    pub name: String,
    /// Array dimensions, as expressions; `None` for `[]`.
    pub dims: Vec<Option<Expr>>,
    /// The initializer.
    pub init: Option<Init>,
    /// Where the name is.
    pub pos: Pos,
}

/// An initializer: an expression or a braced list.
#[derive(Clone, Debug)]
pub enum Init {
    /// `= e`.
    Expr(Expr),
    /// `= { … }`.
    List(Vec<Init>),
}

/// A statement (§6).
#[derive(Clone, Debug)]
pub enum Stmt {
    /// `e;`.
    Expr(Expr),
    /// A declaration.
    Decl(VarDecl),
    /// `if`.
    If(Expr, Box<Stmt>, Option<Box<Stmt>>),
    /// `while`.
    While(Expr, Box<Stmt>),
    /// `do … while`.
    Do(Box<Stmt>, Expr),
    /// `for (init; cond; step)`.
    For(Option<Box<Stmt>>, Option<Expr>, Option<Expr>, Box<Stmt>),
    /// `switch`.
    Switch(Expr, Box<Stmt>),
    /// `branch (e) { case v: … }`, with each case's value and statements
    /// (ADR-0035).
    Branch(Expr, Vec<(Expr, Vec<Stmt>)>, Pos),
    /// `case e:`.
    Case(Expr),
    /// `default:`.
    Default,
    /// `break;`.
    Break,
    /// `continue;`.
    Continue,
    /// `return e;`, at a position.
    Return(Option<Expr>, Pos),
    /// `goto l;`.
    Goto(String),
    /// `l: s`.
    Label(String, Box<Stmt>),
    /// `{ … }`.
    Block(Vec<Stmt>),
    /// `guard let x = e else { … }`, at a position (§2.2).
    Guard(String, Expr, Vec<Stmt>, Pos),
    /// `defer { … }`, at a position (ADR-0037).
    Defer(Vec<Stmt>, Pos),
    /// `throw e;`, at a position (ADR-0037).
    Throw(Expr, Pos),
    /// `do { … } catch …`, at a position (ADR-0037).
    DoCatch(Vec<Stmt>, Vec<Catch>, Pos),
    /// `async T x = e;`: a task that computes `e`, whose result has type `T`; it
    /// throws if `e` begins with `try` (ADR-0115).
    Async {
        /// The name of the task.
        name: String,
        /// `{ () -> T in return e; }`.
        work: Box<Closure>,
        /// Where the name is.
        pos: Pos,
    },
    /// `;`.
    Empty,
}

/// A clause of `do`/`catch`: `catch let e as C { … }`, `catch let e { … }`
/// or `catch { … }` (ADR-0037).
#[derive(Clone, Debug)]
pub struct Catch {
    /// The name bound to the error, `None` for none.
    pub name: Option<String>,
    /// The class after `as`, `None` for any error.
    pub class: Option<String>,
    /// The body.
    pub body: Vec<Stmt>,
    /// Where `catch` is.
    pub pos: Pos,
}

/// A part of an interpolated string (ADR-0038).
#[derive(Clone, Debug)]
pub enum Part {
    /// Text, as a string literal with its quotes.
    Text(String),
    /// An expression, which the string describes.
    Expr(Expr),
}

/// How `try` marks a call that may throw (ADR-0037).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TryKind {
    /// `try`: an error propagates.
    Plain,
    /// `try?`: an error gives `nil`.
    Optional,
    /// `try!`: an error ends the program.
    Force,
}

impl TryKind {
    /// The keyword as written.
    #[must_use]
    pub fn keyword(self) -> &'static str {
        match self {
            TryKind::Plain => "try",
            TryKind::Optional => "try?",
            TryKind::Force => "try!",
        }
    }
}

/// An argument of a call, with its label.
#[derive(Clone, Debug)]
pub struct Arg {
    /// `l:` before the value.
    pub label: Option<String>,
    /// The value.
    pub value: Expr,
}

/// An expression and where it starts.
#[derive(Clone, Debug)]
pub struct Expr {
    /// What it is.
    pub kind: ExprKind,
    /// Where it starts.
    pub pos: Pos,
}

/// The kinds of expression (§5).
#[derive(Clone, Debug)]
pub enum ExprKind {
    /// A name.
    Ident(String),
    /// A number or character literal.
    Number(String),
    /// A string literal: a `TOString`.
    Str(String),
    /// A C string literal.
    CStr(String),
    /// `nil`.
    Nil,
    /// `true` or `false`.
    Bool(bool),
    /// `unknown`, a `tribool` (ADR-0035).
    Unknown,
    /// `#42`, `#(e)`: a `TONumber` (ADR-0035).
    Boxed(Box<Expr>),
    /// `[a, b]`: a `TOArray`.
    ArrayLit(Vec<Expr>),
    /// `["k": v]`: a `TODictionary`, as pairs of key and value.
    DictLit(Vec<(Expr, Expr)>),
    /// `self`.
    SelfRef,
    /// `super`, only as a receiver.
    Super,
    /// `( e )`.
    Paren(Box<Expr>),
    /// A prefix operator.
    Unary(&'static str, Box<Expr>),
    /// A postfix `++` or `--`.
    Postfix(&'static str, Box<Expr>),
    /// A binary operator, assignments included.
    Binary(&'static str, Box<Expr>, Box<Expr>),
    /// `a ? b : c`.
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    /// `a ?? b`: `a` unless it is `nil`, else `b` (§2.2).
    Coalesce(Box<Expr>, Box<Expr>),
    /// `e?.name`: a message to `e`, or `nil` or 0 if `e` is `nil`.
    OptDot(Box<Expr>, String),
    /// `#selector(m(a:b:))`: a selector, by Swift's rule (§5.2).
    Selector(String),
    /// `(T)e`.
    Cast(Ty, Box<Expr>),
    /// `sizeof(T)`.
    SizeofTy(Ty),
    /// `sizeof e`.
    SizeofExpr(Box<Expr>),
    /// `f(args)`, `r.m(args)` or `C(args)`.
    Call(Box<Expr>, Vec<Arg>),
    /// `a[i]`.
    Index(Box<Expr>, Box<Expr>),
    /// `e.name`: a property or a C member.
    Dot(Box<Expr>, String),
    /// `e->name`.
    Arrow(Box<Expr>, String),
    /// `"a \(e) b"`: a `TOString` made of text and the descriptions of
    /// expressions (ADR-0038).
    Interp(Vec<Part>),
    /// `try e`, `try? e` or `try! e`: a call that may throw (ADR-0037).
    Try(TryKind, Box<Expr>),
    /// `await e`: the result of a task, or messages to actors (ADR-0115).
    Await(Box<Expr>),
    /// `[r sel: a …]`: the receiver and the parts of the selector with
    /// their arguments; one part without an argument for a unary selector.
    Message(Box<Expr>, Vec<(String, Option<Expr>)>),
    /// `{ (a: T) -> R in … }`: a closure (ADR-0052).
    Closure(Box<Closure>),
}

/// A closure literal (ADR-0052).
#[derive(Clone, Debug)]
pub struct Closure {
    /// The parameters; labels are ignored.
    pub params: Vec<Param>,
    /// The result type, `None` for none.
    pub ret: Option<Ty>,
    /// The body.
    pub body: Vec<Stmt>,
    /// The names its capture list makes weak: `[weak self, weak x]`.
    pub weak: Vec<String>,
    /// `async`: it may run in any thread, so what it captures can be shared
    /// (ADR-0115).
    pub apart: bool,
    /// Whether its body may throw: only that of an `async` declaration.
    pub throws: bool,
    /// Where it starts.
    pub pos: Pos,
}

/// The word that marks a function type, `(A, B) -> R`, in [`Ty::words`];
/// its [`Ty::args`] are the parameters' types and then the result's
/// (ADR-0052).
pub const FUNCTION_TYPE: &str = "->";

/// The same for `async (A, B) -> R` (ADR-0115).
pub const ASYNC_TYPE: &str = "async";
