//! What the compiler knows of classes: their methods' types, their instance
//! variables, and the rule that names selectors (`tobjc/language.md` §4).

use std::collections::BTreeMap;

use crate::ast::{Method, Sharing, Ty};
use crate::diag::Diag;

/// The type of a value, as far as the compiler follows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Type {
    /// No value.
    Void,
    /// An object: of a class, or any (`id`) for `None`; with the type
    /// arguments of a generic class, none meaning `id` for each (ADR-0035).
    Obj(Option<String>, Vec<Type>),
    /// A type parameter of the class whose methods are being read, such as
    /// `Element`: an `id` in C (ADR-0035).
    Param(String),
    /// A class, `Class`.
    Class,
    /// An object of a class that adopts a protocol (§4.4).
    Proto(String),
    /// An object, class or protocol type that may hold `nil`, `T?` (§2.2).
    Nullable(Box<Type>),
    /// A Kleene truth value, `tribool`: `false` = −1, `unknown` = 0,
    /// `true` = 1 (ADR-0035). It is a `__trit` in C, but not a `trit`.
    Tribool,
    /// Any C type, spelled as in C.
    C(String),
    /// A closure: the types of its parameters and its result (ADR-0052), and
    /// whether it is `async`, so that any thread may run it (ADR-0115). It is
    /// an object, an `id` in C.
    Closure(Vec<Type>, Box<Type>, bool),
    /// The task of an `async` declaration: the type of its result, and
    /// whether it may throw (ADR-0115). Only `await` takes it.
    Task(Box<Type>, bool),
}

impl Type {
    /// The type in the generated C: every object is an `id`.
    #[must_use]
    pub fn c(&self) -> String {
        match self {
            Type::Void => "void".into(),
            Type::Obj(..) | Type::Proto(_) | Type::Param(_) | Type::Closure(..) => "id".into(),
            Type::Class => "Class".into(),
            Type::Nullable(t) => t.c(),
            Type::Tribool => "__trit".into(),
            Type::Task(..) => "struct TOWork *".into(),
            Type::C(s) => s.clone(),
        }
    }

    /// Whether the value is an object or a class, which can receive
    /// messages.
    #[must_use]
    pub fn is_object(&self) -> bool {
        match self {
            Type::Obj(..) | Type::Class | Type::Proto(_) | Type::Param(_) | Type::Closure(..) => {
                true
            }
            Type::Nullable(t) => t.is_object(),
            _ => false,
        }
    }

    /// Whether the value may be `nil`.
    #[must_use]
    pub fn is_nullable(&self) -> bool {
        matches!(self, Type::Nullable(_))
    }

    /// The type without `?`.
    #[must_use]
    pub fn nonnull(&self) -> &Type {
        match self {
            Type::Nullable(t) => t,
            t => t,
        }
    }

    /// The type as written in the language.
    #[must_use]
    pub fn name(&self) -> String {
        match self {
            Type::Void => "void".into(),
            Type::Obj(None, _) => "id".into(),
            Type::Obj(Some(c), args) if args.is_empty() => c.clone(),
            Type::Obj(Some(c), args) => {
                let args: Vec<String> = args.iter().map(Type::name).collect();
                format!("{c}<{}>", args.join(", "))
            }
            Type::Proto(c) | Type::Param(c) => c.clone(),
            Type::Class => "Class".into(),
            Type::Nullable(t) if matches!(**t, Type::Closure(..)) => format!("({})?", t.name()),
            Type::Nullable(t) => format!("{}?", t.name()),
            Type::Tribool => "tribool".into(),
            Type::C(s) if s == "__trit" => "trit".into(),
            Type::C(s) if s == "_Bool" => "bool".into(),
            Type::C(s) => s.clone(),
            Type::Closure(params, ret, apart) => {
                let params: Vec<String> = params.iter().map(Type::name).collect();
                let word = if *apart { "async " } else { "" };
                format!("{word}({}) -> {}", params.join(", "), ret.name())
            }
            Type::Task(t, _) => format!("async {}", t.name()),
        }
    }

    /// The type with `?`, if it is an object's.
    #[must_use]
    pub fn nullable(self) -> Type {
        match self {
            Type::Obj(..) | Type::Class | Type::Proto(_) | Type::Param(_) | Type::Closure(..) => {
                Type::Nullable(Box::new(self))
            }
            t => t,
        }
    }

    /// `id`.
    #[must_use]
    pub fn id() -> Type {
        Type::Obj(None, Vec::new())
    }

    /// An object of class `name`, without type arguments.
    #[must_use]
    pub fn of(name: &str) -> Type {
        Type::Obj(Some(name.to_owned()), Vec::new())
    }

    /// The type with each parameter of `params` replaced by the argument at
    /// its place in `args`, or by `id` if there is none (ADR-0035).
    #[must_use]
    pub fn substitute(&self, params: &[String], args: &[Type]) -> Type {
        match self {
            Type::Param(p) => params
                .iter()
                .position(|q| q == p)
                .and_then(|i| args.get(i))
                .cloned()
                .unwrap_or_else(Type::id),
            Type::Obj(c, a) => Type::Obj(
                c.clone(),
                a.iter().map(|t| t.substitute(params, args)).collect(),
            ),
            Type::Nullable(t) => t.substitute(params, args).nullable(),
            Type::Closure(p, r, apart) => Type::Closure(
                p.iter().map(|t| t.substitute(params, args)).collect(),
                Box::new(r.substitute(params, args)),
                *apart,
            ),
            t => t.clone(),
        }
    }
}

/// The type of a method: its parameters and result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sig {
    /// The parameters after the receiver and the selector.
    pub params: Vec<Type>,
    /// The result.
    pub ret: Type,
    /// Whether it may throw an error (ADR-0037).
    pub throws: bool,
}

impl Sig {
    /// The C type of a pointer to the implementation, with `receiver` as
    /// the first parameter's type.
    #[must_use]
    pub fn c_pointer(&self, receiver: &str) -> String {
        let mut params = vec![receiver.to_owned(), "SEL".to_owned()];
        params.extend(self.params.iter().map(Type::c));
        format!("{} (*)({})", self.ret.c(), params.join(", "))
    }

    /// The signature with the parameters `params` replaced by `args`, and
    /// any other parameter by `id` (ADR-0035).
    #[must_use]
    pub fn substitute(&self, params: &[String], args: &[Type]) -> Sig {
        Sig {
            params: self
                .params
                .iter()
                .map(|t| t.substitute(params, args))
                .collect(),
            ret: self.ret.substitute(params, args),
            throws: self.throws,
        }
    }

    /// Whether two methods have the same types in C.
    #[must_use]
    pub fn same_c(&self, other: &Sig) -> bool {
        self.ret.c() == other.ret.c()
            && self.params.len() == other.params.len()
            && self
                .params
                .iter()
                .zip(&other.params)
                .all(|(a, b)| a.c() == b.c())
    }
}

/// An instance variable.
#[derive(Clone, Debug)]
pub struct Ivar {
    /// Its name in C and in methods.
    pub name: String,
    /// Its type.
    pub ty: Type,
    /// How it holds its object.
    pub reference: crate::ast::Ref,
}

/// A class the compiler knows.
#[derive(Clone, Debug)]
pub struct ClassInfo {
    /// The class's name.
    pub name: String,
    /// Its module.
    pub module: String,
    /// The superclass, `None` for the root.
    pub superclass: Option<String>,
    /// The instance structure, such as `struct Zoo_Dog`.
    pub struct_name: String,
    /// Instance methods by selector.
    pub methods: BTreeMap<String, Sig>,
    /// Class methods by selector.
    pub class_methods: BTreeMap<String, Sig>,
    /// The class's own instance variables, in order.
    pub ivars: Vec<Ivar>,
    /// Whether its name can be written here: false for a class of a module
    /// imported only by another, or left out of `import M { … }`.
    pub visible: bool,
    /// The protocols it adopts, its own and its extensions'.
    pub protocols: Vec<String>,
    /// Its type parameters, as `Element` in `TOArray<Element>` (ADR-0035).
    pub params: Vec<String>,
    /// `frozen class` or `actor` (ADR-0115).
    pub sharing: Sharing,
}

/// A protocol the compiler knows (ADR-0032).
#[derive(Clone, Debug)]
pub struct ProtocolInfo {
    /// Its name.
    pub name: String,
    /// Its module.
    pub module: String,
    /// The protocols it inherits.
    pub parents: Vec<String>,
    /// Its methods by selector, and whether each is `optional`.
    pub methods: BTreeMap<String, (Sig, bool)>,
    /// The default methods of `extension P { … }`, which the compiler
    /// copies into the classes that adopt it.
    pub defaults: Vec<Method>,
    /// Whether its name can be written here.
    pub visible: bool,
}

impl ClassInfo {
    /// The symbol of the class: `TO_cls_<M>_<C>` (ADR-0031).
    #[must_use]
    pub fn cls_symbol(&self) -> String {
        format!("TO_cls_{}_{}", self.module, self.name)
    }

    /// The symbol of the metaclass.
    #[must_use]
    pub fn meta_symbol(&self) -> String {
        format!("TO_meta_{}_{}", self.module, self.name)
    }
}

/// The root class.
pub const ROOT: &str = "TOObject";

/// The superclass of every actor (ADR-0115).
pub const ACTOR: &str = "TOActor";

/// Classes of the Foundation that never change, though the compiler could not
/// tell it from how they are written.
const FROZEN: &[&str] = &["TOFrozenArray"];

/// Every class the compiler knows, the Foundation's first.
#[derive(Clone, Debug)]
pub struct Classes {
    list: Vec<ClassInfo>,
    protocols: Vec<ProtocolInfo>,
    /// The type parameters that a type may name here: those of the class
    /// whose fields or methods are being read (ADR-0035).
    pub scope: Vec<String>,
    /// The classes of the module being read, which its fields and methods may
    /// name before they are declared.
    pub coming: Vec<String>,
}

impl Default for Classes {
    fn default() -> Self {
        Self::foundation()
    }
}

impl Classes {
    /// The classes of `libtobjc` (§8).
    #[must_use]
    pub fn foundation() -> Self {
        let obj = |c: Option<&str>| Type::Obj(c.map(str::to_owned), Vec::new());
        let maybe = |c: Option<&str>| obj(c).nullable();
        let c = |s: &str| Type::C(s.to_owned());
        let sig = |params: Vec<Type>, ret: Type| Sig {
            params,
            ret,
            throws: false,
        };
        let object = ClassInfo {
            name: ROOT.into(),
            module: "Foundation".into(),
            superclass: None,
            struct_name: "struct TOObject".into(),
            methods: BTreeMap::from([
                ("init".into(), sig(vec![], obj(None))),
                ("retain".into(), sig(vec![], obj(None))),
                ("release".into(), sig(vec![], Type::Void)),
                ("dealloc".into(), sig(vec![], Type::Void)),
                ("class".into(), sig(vec![], Type::Class)),
                ("respondsTo:".into(), sig(vec![c("SEL")], c("_Bool"))),
                ("description".into(), sig(vec![], obj(Some("TOString")))),
            ]),
            class_methods: BTreeMap::from([("alloc".into(), sig(vec![], maybe(None)))]),
            ivars: Vec::new(),
            visible: true,
            protocols: Vec::new(),
            params: Vec::new(),
            sharing: Sharing::None,
        };
        let string = ClassInfo {
            name: "TOString".into(),
            module: "Foundation".into(),
            superclass: Some(ROOT.into()),
            struct_name: "struct TOString".into(),
            methods: BTreeMap::from([
                (
                    "initWithCString:".into(),
                    sig(vec![c("const char *")], obj(Some("TOString"))),
                ),
                (
                    "initWithOctets:count:".into(),
                    sig(vec![c("const char *"), c("int")], obj(Some("TOString"))),
                ),
                (
                    "initWithJoining:with:".into(),
                    sig(
                        vec![obj(Some("TOString")), obj(Some("TOString"))],
                        obj(Some("TOString")),
                    ),
                ),
                ("length".into(), sig(vec![], c("int"))),
                ("cString".into(), sig(vec![], c("const char *"))),
                ("print".into(), sig(vec![], Type::Void)),
            ]),
            class_methods: BTreeMap::new(),
            ivars: Vec::new(),
            visible: true,
            protocols: Vec::new(),
            params: Vec::new(),
            sharing: Sharing::Frozen,
        };
        let actor = ClassInfo {
            name: ACTOR.into(),
            struct_name: "struct TOActor".into(),
            superclass: Some(ROOT.into()),
            methods: BTreeMap::new(),
            class_methods: BTreeMap::new(),
            sharing: Sharing::Actor,
            ..object.clone()
        };
        Classes {
            list: vec![object, string, actor],
            protocols: Vec::new(),
            scope: Vec::new(),
            coming: Vec::new(),
        }
    }

    /// The names of the known classes.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.list.iter().map(|c| c.name.as_str())
    }

    /// Adds a class.
    pub fn add(&mut self, class: ClassInfo) {
        self.list.push(class);
    }

    /// The class named `name`.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&ClassInfo> {
        self.list.iter().find(|c| c.name == name)
    }

    /// The class named `name`, if its name can be written here.
    #[must_use]
    pub fn visible(&self, name: &str) -> Option<&ClassInfo> {
        self.get(name).filter(|c| c.visible)
    }

    /// Every class, in the order they were added.
    pub fn all(&self) -> impl Iterator<Item = &ClassInfo> {
        self.list.iter()
    }

    /// Adds a protocol.
    pub fn add_protocol(&mut self, p: ProtocolInfo) {
        self.protocols.push(p);
    }

    /// The protocol named `name`.
    #[must_use]
    pub fn protocol(&self, name: &str) -> Option<&ProtocolInfo> {
        self.protocols.iter().find(|p| p.name == name)
    }

    /// The protocol named `name`, to change.
    pub fn protocol_mut(&mut self, name: &str) -> Option<&mut ProtocolInfo> {
        self.protocols.iter_mut().find(|p| p.name == name)
    }

    /// Protocol `name` and those it inherits, directly or not, each once.
    #[must_use]
    pub fn protocol_chain(&self, name: &str) -> Vec<&ProtocolInfo> {
        let mut out: Vec<&ProtocolInfo> = Vec::new();
        let mut todo = vec![name];
        while let Some(n) = todo.pop() {
            if let Some(p) = self.protocol(n)
                && !out.iter().any(|q| q.name == p.name)
            {
                out.push(p);
                todo.extend(p.parents.iter().rev().map(String::as_str));
            }
        }
        out
    }

    /// The method `sel` of protocol `name` or those it inherits, and
    /// whether it is optional.
    #[must_use]
    pub fn protocol_method(&self, name: &str, sel: &str) -> Option<&(Sig, bool)> {
        self.protocol_chain(name)
            .into_iter()
            .find_map(|p| p.methods.get(sel))
    }

    /// Whether class `class`, or a superclass, adopts protocol `proto`,
    /// directly or through the protocols it inherits.
    #[must_use]
    pub fn adopts(&self, class: &str, proto: &str) -> bool {
        self.chain(class).iter().any(|c| {
            c.protocols
                .iter()
                .any(|q| self.protocol_chain(q).iter().any(|p| p.name == proto))
        })
    }

    /// Why a value of type `from` cannot be stored where a `to` is
    /// expected (§2.2), or `None` if it can. C values are not checked.
    #[must_use]
    pub fn mismatch(&self, to: &Type, from: &Type) -> Option<String> {
        // A trit and a tribool are told apart (ADR-0035).
        let trit = Type::C("__trit".into());
        if (*to == Type::Tribool && *from == trit) || (*to == trit && *from == Type::Tribool) {
            return Some(format!(
                "a `{}` is given where a `{}` is expected: convert it with a cast",
                from.name(),
                to.name()
            ));
        }
        if !to.is_object() || !from.is_object() {
            return None;
        }
        if from.is_nullable() && !to.is_nullable() {
            return Some(format!(
                "a value of type `{}` may be nil, but `{}` cannot hold nil",
                from.name(),
                to.name()
            ));
        }
        let fits = match (to.nonnull(), from.nonnull()) {
            (Type::Obj(None, _), _) | (_, Type::Obj(None, _)) | (Type::Class, Type::Class) => true,
            (Type::Param(p), Type::Param(q)) => p == q,
            // Any thread may run an `async` closure, so also this one.
            (Type::Closure(.., true), Type::Closure(.., false)) => false,
            (Type::Closure(p, r, _), Type::Closure(q, s, _)) => {
                // Equal types; `id` matches any object that may be nil or
                // not as it does.
                let same = |a: &Type, b: &Type| {
                    a == b
                        || (a.is_object()
                            && b.is_object()
                            && a.is_nullable() == b.is_nullable()
                            && (*a.nonnull() == Type::id() || *b.nonnull() == Type::id()))
                };
                p.len() == q.len() && p.iter().zip(q).all(|(a, b)| same(a, b)) && same(r, s)
            }
            (Type::Obj(Some(c), wanted), Type::Obj(Some(d), given)) if c == d => {
                // Invariant in the arguments; `id`, or none, matches any.
                let id = Type::id();
                (0..wanted.len().max(given.len())).all(|i| {
                    let want = wanted.get(i).unwrap_or(&id);
                    let give = given.get(i).unwrap_or(&id);
                    want == give || *want == id || *give == id
                })
            }
            (Type::Obj(Some(c), _), Type::Obj(Some(d), _)) => {
                self.chain(d).iter().any(|x| x.name == *c)
            }
            (Type::Proto(p), Type::Obj(Some(d), _)) => self.adopts(d, p),
            (Type::Proto(p), Type::Proto(q)) => self.protocol_chain(q).iter().any(|x| x.name == *p),
            _ => false,
        };
        (!fits).then(|| {
            format!(
                "a value of type `{}` is given where a `{}` is expected",
                from.name(),
                to.name()
            )
        })
    }

    /// Whether class `name` is an actor (ADR-0115).
    #[must_use]
    pub fn is_actor(&self, name: &str) -> bool {
        self.get(name).is_some_and(|c| c.sharing == Sharing::Actor)
    }

    /// Whether two threads may have a value of type `t` at once (ADR-0115): a
    /// number, a class, an object that never changes, an actor or an `async`
    /// closure. What a C pointer points to may change, so it is none.
    #[must_use]
    pub fn shareable(&self, t: &Type) -> bool {
        match t {
            Type::Void | Type::Tribool | Type::Class => true,
            Type::Nullable(t) => self.shareable(t),
            Type::Closure(.., apart) => *apart,
            Type::C(c) => {
                !c.trim().is_empty()
                    && !c.contains('*')
                    && !c.split_whitespace().any(|w| w == "struct" || w == "union")
            }
            Type::Obj(Some(c), args) => {
                let frozen = FROZEN.contains(&c.as_str())
                    || self.get(c).is_some_and(|c| c.sharing != Sharing::None);
                let params = self.get(c).map_or(0, |c| c.params.len());
                frozen && args.len() == params && args.iter().all(|a| self.shareable(a))
            }
            Type::Obj(None, _) | Type::Proto(_) | Type::Param(_) | Type::Task(..) => false,
        }
    }

    /// The class named `name`, to change.
    pub fn get_mut(&mut self, name: &str) -> Option<&mut ClassInfo> {
        self.list.iter_mut().find(|c| c.name == name)
    }

    /// `name` and its superclasses, nearest first.
    #[must_use]
    pub fn chain(&self, name: &str) -> Vec<&ClassInfo> {
        let mut out = Vec::new();
        let mut next = self.get(name);
        while let Some(c) = next {
            out.push(c);
            next = c.superclass.as_deref().and_then(|s| self.get(s));
        }
        out
    }

    /// The instance method `sel` of `class` or a superclass.
    #[must_use]
    pub fn instance_method(&self, class: &str, sel: &str) -> Option<&Sig> {
        self.chain(class)
            .into_iter()
            .find_map(|c| c.methods.get(sel))
    }

    /// The class method `sel` of `class` or a superclass; then, as the root
    /// metaclass inherits from the root class, the root's instance methods
    /// (ADR-0031).
    #[must_use]
    pub fn class_method(&self, class: &str, sel: &str) -> Option<&Sig> {
        self.chain(class)
            .into_iter()
            .find_map(|c| c.class_methods.get(sel))
            .or_else(|| self.get(ROOT).and_then(|r| r.methods.get(sel)))
    }

    /// Every instance method named `sel`, in any class.
    #[must_use]
    pub fn any_instance_method(&self, sel: &str) -> Vec<&Sig> {
        self.list
            .iter()
            .filter_map(|c| c.methods.get(sel))
            .collect()
    }

    /// Every class method named `sel`, in any class, with the root's
    /// instance methods.
    #[must_use]
    pub fn any_class_method(&self, sel: &str) -> Vec<&Sig> {
        let mut out: Vec<&Sig> = self
            .list
            .iter()
            .filter_map(|c| c.class_methods.get(sel))
            .collect();
        out.extend(self.get(ROOT).and_then(|r| r.methods.get(sel)));
        out
    }

    /// The type that `ty` names.
    ///
    /// # Errors
    ///
    /// Returns an error for a class name followed by `*`: a class type is
    /// already a reference.
    pub fn resolve(&self, ty: &Ty) -> Result<Type, Diag> {
        self.resolve_in(ty, false)
    }

    /// The type that `ty` names; with `any`, a class need not be visible,
    /// as in an interface, which names the classes of the modules it
    /// imports.
    ///
    /// # Errors
    ///
    /// As [`Classes::resolve`].
    pub fn resolve_in(&self, ty: &Ty, any: bool) -> Result<Type, Diag> {
        let words: Vec<&str> = ty.words.iter().map(String::as_str).collect();
        if words == [crate::ast::FUNCTION_TYPE] || words == [crate::ast::ASYNC_TYPE] {
            let mut types = Vec::new();
            for a in &ty.args {
                types.push(self.resolve_in(a, any)?);
            }
            let ret = types.pop().unwrap_or(Type::Void);
            if types.contains(&Type::Void) {
                return Err(Diag::new(ty.pos, "a parameter cannot be `void`"));
            }
            let t = Type::Closure(types, Box::new(ret), words == [crate::ast::ASYNC_TYPE]);
            return Ok(if ty.optional { t.nullable() } else { t });
        }
        if let [name] = words.as_slice() {
            let named = match *name {
                n if self.scope.iter().any(|p| p == n) => Some(Type::Param(n.to_owned())),
                "id" => Some(Type::id()),
                "Class" => Some(Type::Class),
                n if self.get(n).is_some_and(|c| any || c.visible) => {
                    Some(Type::Obj(Some(n.to_owned()), self.arguments(ty, n, any)?))
                }
                n if self.get(n).is_none() && self.coming.iter().any(|c| c == n) => {
                    Some(Type::Obj(Some(n.to_owned()), Vec::new()))
                }
                n if let Some(p) = self.protocol(n).filter(|p| any || p.visible) => {
                    Some(Type::Proto(p.name.clone()))
                }
                n if let Some(p) = self.protocol(n) => {
                    return Err(Diag::new(
                        ty.pos,
                        format!(
                            "protocol `{n}` of module `{}` is not imported here",
                            p.module
                        ),
                    ));
                }
                n if let Some(c) = self.get(n) => {
                    return Err(Diag::new(
                        ty.pos,
                        format!("class `{n}` of module `{}` is not imported here", c.module),
                    ));
                }
                _ => None,
            };
            if let Some(t) = named {
                if !ty.args.is_empty() && !matches!(t, Type::Obj(Some(_), _)) {
                    return Err(Diag::new(
                        ty.pos,
                        format!("`{name}` takes no type arguments"),
                    ));
                }
                // `id *` is storage for objects, which a program manages
                // itself, as the Foundation's collections do.
                if *name == "id" && ty.stars > 0 && !ty.optional {
                    return Ok(Type::C(format!("id {}", "*".repeat(ty.stars))));
                }
                if ty.stars > 0 {
                    return Err(Diag::new(
                        ty.pos,
                        format!("`{name}` is already a reference: write it without `*`"),
                    ));
                }
                return Ok(if ty.optional { t.nullable() } else { t });
            }
        }
        if ty.optional {
            return Err(Diag::new(
                ty.pos,
                "only an object type may be optional, with `?`",
            ));
        }
        if !ty.args.is_empty() {
            return Err(Diag::new(
                ty.pos,
                "only a generic class takes type arguments",
            ));
        }
        if words == ["void"] && ty.stars == 0 {
            return Ok(Type::Void);
        }
        if words == ["tribool"] && ty.stars == 0 {
            return Ok(Type::Tribool);
        }
        let mut text: Vec<&str> = words
            .iter()
            .map(|w| match *w {
                "trit" | "tribool" => "__trit",
                "tryte" => "__tryte",
                "tword" => "__tword",
                "bool" => "_Bool",
                w => w,
            })
            .collect();
        let stars = "*".repeat(ty.stars);
        if !stars.is_empty() {
            text.push(&stars);
        }
        Ok(Type::C(text.join(" ")))
    }
}

impl Classes {
    /// The type arguments of `ty`, which names the class `class`: as many
    /// as it has parameters, each an object type without `?` (ADR-0035).
    fn arguments(&self, ty: &Ty, class: &str, any: bool) -> Result<Vec<Type>, Diag> {
        if ty.args.is_empty() {
            return Ok(Vec::new());
        }
        let params = self.get(class).map_or(0, |c| c.params.len());
        if params == 0 {
            return Err(Diag::new(
                ty.pos,
                format!("class `{class}` is not generic: it takes no type arguments"),
            ));
        }
        if ty.args.len() != params {
            return Err(Diag::new(
                ty.pos,
                format!(
                    "class `{class}` takes {params} type argument{}, not {}",
                    if params == 1 { "" } else { "s" },
                    ty.args.len()
                ),
            ));
        }
        let mut out = Vec::new();
        for a in &ty.args {
            let t = self.resolve_in(a, any)?;
            if !t.is_object() || t.is_nullable() || t == Type::Class {
                return Err(Diag::new(
                    a.pos,
                    format!(
                        "a type argument is an object type without `?`, not `{}`",
                        t.name()
                    ),
                ));
            }
            out.push(t);
        }
        Ok(out)
    }
}

/// The selector of a method or message: Swift's rule (ADR-0030). `labels`
/// are the arguments' labels, `None` for none.
#[must_use]
pub fn selector(base: &str, labels: &[Option<&str>]) -> String {
    let mut out = base.to_owned();
    for (i, label) in labels.iter().enumerate() {
        match (i, label) {
            (0, Some(l)) => {
                out.push_str("With");
                out.push_str(&capitalized(l));
            }
            (_, Some(l)) => out.push_str(l),
            (_, None) => {}
        }
        out.push(':');
    }
    out
}

/// `name` with its first letter in upper case.
#[must_use]
pub fn capitalized(name: &str) -> String {
    let mut c = name.chars();
    c.next().map_or_else(String::new, |f| {
        f.to_uppercase().collect::<String>() + c.as_str()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selectors_follow_swift() {
        assert_eq!(selector("count", &[]), "count");
        assert_eq!(selector("add", &[None]), "add:");
        assert_eq!(
            selector("resize", &[Some("width"), Some("height"), Some("animated")]),
            "resizeWithWidth:height:animated:"
        );
        assert_eq!(
            selector("init", &[Some("name"), Some("legs")]),
            "initWithName:legs:"
        );
        assert_eq!(selector("respondsTo", &[None]), "respondsTo:");
        assert_eq!(selector("init", &[Some("cString")]), "initWithCString:");
    }

    #[test]
    fn classes_answer_the_root_s_instance_methods() {
        let c = Classes::foundation();
        assert!(c.class_method("TOString", "alloc").is_some());
        assert!(c.class_method("TOString", "retain").is_some());
        assert!(c.instance_method("TOString", "description").is_some());
        assert!(c.instance_method("TOObject", "length").is_none());
    }
}
