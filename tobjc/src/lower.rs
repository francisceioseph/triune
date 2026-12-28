//! Lowering: a checked [`Module`] to Tri-C (ADR-0031, `tobjc/language.md`).
//!
//! Every object is an `id` in the generated C, `self` included. A class's
//! own instance variables are a structure, `struct <M>_<C>_ivars`, which
//! the runtime places in an instance after its superclass's, at the offset
//! `ivar_base` of the class (ADR-0032). A message is a call of
//! `to_msgSend` cast to the method's type, found from the receiver's
//! static type.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;

use crate::ast::{
    Arg, Catch, Class, Closure, Declarator, Expr, ExprKind, Extension, Func, Init, Item, Method,
    MethodKind, Module, Part, Protocol, Ref, Sharing, Stmt, TryKind, VarDecl,
};
use crate::classes::{
    ACTOR, ClassInfo, Classes, Ivar, ProtocolInfo, ROOT, Sig, Type, capitalized, selector,
};
use crate::diag::{Diag, Pos};
use crate::interface;
use crate::lex::literal_len;
use crate::{FOUNDATION, selector_symbol};

type Result<T> = std::result::Result<T, Diag>;

/// The generated C of a module.
#[derive(Clone, Debug)]
pub struct Output {
    /// The C text.
    pub c: String,
    /// Every selector the module sends or implements.
    pub selectors: BTreeSet<String>,
    /// The selectors the module names outside its methods: in functions,
    /// in the bodies `tobjc` writes itself and in initializers
    /// (ADR-0040).
    pub mentions: BTreeSet<String>,
    /// The selectors each method's body names, by the method's selector,
    /// joined over the classes and extensions that implement it.
    pub method_mentions: BTreeMap<String, BTreeSet<String>>,
    /// The module's interface, the text of its `.toi` (ADR-0032).
    pub interface: String,
    /// The modules it imports directly.
    pub imports: Vec<String>,
    /// Its extensions of classes of other modules, which the program
    /// module lists (ADR-0032).
    pub extensions: Vec<ExtensionRef>,
}

/// An extension that a module defines, for the program module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionRef {
    /// Its symbol, `TO_ext_<M>_<C>` or `TO_cext_<M>_<C>`.
    pub symbol: String,
    /// The symbol of the class or metaclass it extends.
    pub class: String,
    /// The selectors it gives.
    pub selectors: Vec<String>,
}

/// A value whose C type the compiler does not follow.
fn unknown() -> Type {
    Type::C(String::new())
}

/// The selector of a declared method.
fn method_selector(m: &Method) -> String {
    let labels: Vec<Option<&str>> = m.params.iter().map(|p| p.label.as_deref()).collect();
    selector(&m.base, &labels)
}

/// The C name of selector `sel` inside a symbol.
fn mangled(sel: &str) -> String {
    sel.replace(':', "_")
}

/// What the interfaces a module imports declare.
#[derive(Default)]
struct Imported {
    /// Their classes and protocols, with the Foundation's.
    classes: Classes,
    /// Their visible functions and variables, by name.
    globals: HashMap<String, Type>,
    /// The parameters' types of their visible functions.
    funcs: HashMap<String, Vec<Type>>,
    /// The C symbol of each of their visible functions (ADR-0051).
    symbols: HashMap<String, String>,
    /// Their visible functions that throw (ADR-0037).
    throwing: HashSet<String>,
    /// The C declarations of those functions and variables.
    externs: String,
    /// Their `cimport` headers, in order, each once.
    cimports: Vec<String>,
}

/// Lowers module `m`, read from `file`, which imports `interfaces`.
///
/// # Errors
///
/// Returns the first error.
pub fn lower(m: &Module, file: &str, interfaces: &[Module]) -> Result<Output> {
    lower_keeping(m, file, interfaces, None)
}

/// As [`lower`], with only the methods whose selectors are in `keep`, if
/// given, in the tables of methods (ADR-0040). The others are still
/// lowered and checked, but nothing refers to them.
///
/// # Errors
///
/// As [`lower`].
#[expect(
    clippy::too_many_lines,
    reason = "the module's protocols, classes, extensions and globals, in order"
)]
pub fn lower_keeping(
    m: &Module,
    file: &str,
    interfaces: &[Module],
    keep: Option<&BTreeSet<String>>,
) -> Result<Output> {
    let Imported {
        mut classes,
        mut globals,
        mut funcs,
        mut symbols,
        mut throwing,
        externs,
        mut cimports,
    } = import(m, interfaces)?;

    // The module's protocols are named first, so that any type can name
    // them; their methods' types are read once the classes are known.
    for item in &m.items {
        if let Item::Protocol(p) = item {
            if classes.protocol(&p.name).is_some() || classes.get(&p.name).is_some() {
                return Err(Diag::new(p.pos, format!("`{}` is declared twice", p.name)));
            }
            classes.add_protocol(ProtocolInfo {
                name: p.name.clone(),
                module: m.name.clone(),
                parents: p.parents.clone(),
                methods: BTreeMap::new(),
                defaults: Vec::new(),
                visible: true,
            });
        }
    }
    let mut m = merge_extensions(m, &classes);
    for item in &mut m.items {
        if let Item::Class(c) = item
            && let Some(first) = &c.superclass
            && classes.protocol(first).is_some()
        {
            let first = c.superclass.take().expect("checked");
            c.protocols.insert(0, first);
        }
    }
    classes.coming = class_names(&m);
    for item in &m.items {
        if let Item::Class(c) = item {
            let sup = add_class(&mut classes, &m.name, c, false)?;
            add_methods(&mut classes, &c.name, &sup, &c.methods, false, false)?;
        }
    }
    for item in &m.items {
        match item {
            Item::Protocol(p) => protocol_methods(&mut classes, p, false)?,
            Item::Extension(e) if classes.protocol(&e.class).is_some() => {
                let proto = classes.protocol_mut(&e.class).expect("checked");
                if proto.module != m.name {
                    return Err(Diag::new(
                        e.pos,
                        format!(
                            "the default methods of `{}` belong in its module, `{}`",
                            e.class, proto.module
                        ),
                    ));
                }
                proto.defaults.extend(e.methods.iter().cloned());
            }
            Item::Extension(e) => {
                if classes.visible(&e.class).is_none() {
                    return Err(Diag::new(e.pos, format!("unknown class `{}`", e.class)));
                }
                add_methods(&mut classes, &e.class, &e.class, &e.methods, false, true)?;
            }
            _ => {}
        }
    }
    conform(&mut classes, &mut m)?;
    for item in &m.items {
        if let Item::Class(c) = item
            && c.sharing == Sharing::Frozen
        {
            check_frozen(&classes, c)?;
        }
    }
    let interface_text = interface::write(&m);
    for item in &m.items {
        match item {
            Item::Var(d) => {
                let base = classes.resolve(&d.ty)?;
                for v in &d.vars {
                    globals.insert(v.name.clone(), declared_type(&base, v)?);
                }
            }
            Item::Func(f) => {
                let ret = f
                    .ret
                    .as_ref()
                    .map_or(Ok(Type::Void), |t| classes.resolve(t))?;
                globals.insert(f.name.clone(), ret);
                symbols.insert(f.name.clone(), function_symbol(&m.name, &f.name));
                if f.throws {
                    throwing.insert(f.name.clone());
                }
                let mut types = Vec::new();
                for p in &f.params {
                    types.push(classes.resolve(&p.ty)?);
                }
                funcs.insert(f.name.clone(), types);
            }
            Item::Class(_) | Item::Extension(_) | Item::Protocol(_) => {}
        }
    }
    for h in &m.cimports {
        if !cimports.contains(h) {
            cimports.push(h.clone());
        }
    }
    let mut g = Gen {
        module: m.name.clone(),
        file: file.to_owned(),
        classes,
        globals,
        selectors: BTreeSet::new(),
        mentions: BTreeSet::new(),
        method_mentions: BTreeMap::new(),
        keep: keep.cloned(),
        strings: Vec::new(),
        extensions: Vec::new(),
        bracket: false,
        optional_send: false,
        funcs,
        symbols,
        throwing,
        tried: None,
        closures: String::new(),
        closure_count: 0,
        f: FnCtx::default(),
    };
    let mut out = g.module(&m, &cimports, &externs)?;
    out.interface = interface_text;
    out.imports = m.imports.iter().map(|i| i.module.clone()).collect();
    Ok(out)
}

/// Reads what `interfaces` declare into the compiler's tables, and checks
/// the names that `m`'s imports list.
#[expect(clippy::too_many_lines, reason = "one branch per kind of declaration")]
fn import(m: &Module, interfaces: &[Module]) -> Result<Imported> {
    let mut out = Imported::default();
    let classes = &mut out.classes;
    for im in interfaces {
        let import = m.imports.iter().find(|i| i.module == im.name);
        // Every module sees the Foundation's classes (ADR-0035).
        let foundation = im.name == "Foundation";
        let visible = |name: &str| {
            foundation
                || import
                    .is_some_and(|i| i.names.as_ref().is_none_or(|n| n.iter().any(|x| x == name)))
        };
        for h in &im.cimports {
            if !out.cimports.contains(h) {
                out.cimports.push(h.clone());
            }
        }
        for item in &im.items {
            if let Item::Protocol(p) = item {
                classes.add_protocol(ProtocolInfo {
                    name: p.name.clone(),
                    module: im.name.clone(),
                    parents: p.parents.clone(),
                    methods: BTreeMap::new(),
                    defaults: Vec::new(),
                    visible: visible(&p.name),
                });
            }
        }
        // Every class first, so that any method's type can name any of
        // them.
        classes.coming = class_names(im);
        for item in &im.items {
            if let Item::Class(c) = item {
                let mut c = c.clone();
                if let Some(first) = &c.superclass
                    && classes.protocol(first).is_some()
                {
                    let first = c.superclass.take().expect("checked");
                    c.protocols.insert(0, first);
                }
                add_class(classes, &im.name, &c, true)?;
                classes.get_mut(&c.name).expect("added").visible = visible(&c.name);
            }
        }
        for item in &im.items {
            match item {
                Item::Class(c) => {
                    let sup = classes
                        .get(&c.name)
                        .and_then(|i| i.superclass.clone())
                        .unwrap_or_else(|| ROOT.to_owned());
                    add_methods(classes, &c.name, &sup, &c.methods, true, false)?;
                }
                Item::Protocol(p) => protocol_methods(classes, p, true)?,
                Item::Extension(e) if classes.protocol(&e.class).is_some() => {
                    let proto = classes.protocol_mut(&e.class).expect("checked");
                    proto.defaults.extend(e.methods.iter().cloned());
                }
                Item::Extension(e) => {
                    add_methods(classes, &e.class, &e.class, &e.methods, true, true)?;
                    if let Some(c) = classes.get_mut(&e.class) {
                        c.protocols.extend(e.protocols.iter().cloned());
                    }
                }
                Item::Func(f) if visible(&f.name) => {
                    let ret = f
                        .ret
                        .as_ref()
                        .map_or(Ok(Type::Void), |t| classes.resolve(t))?;
                    let mut params = Vec::new();
                    let mut types = Vec::new();
                    for p in &f.params {
                        let t = classes.resolve(&p.ty)?;
                        params.push(t.c());
                        types.push(t);
                    }
                    out.funcs.insert(f.name.clone(), types);
                    let symbol = function_symbol(&im.name, &f.name);
                    out.symbols.insert(f.name.clone(), symbol.clone());
                    if f.throws {
                        out.throwing.insert(f.name.clone());
                    }
                    if params.is_empty() {
                        params.push("void".into());
                    }
                    let _ = writeln!(out.externs, "{} {symbol}({});", ret.c(), params.join(", "));
                    out.globals.insert(f.name.clone(), ret);
                }
                Item::Var(d) => {
                    let base = classes.resolve_in(&d.ty, true)?;
                    for v in d.vars.iter().filter(|v| visible(&v.name)) {
                        out.globals.insert(v.name.clone(), declared_type(&base, v)?);
                        let _ = writeln!(
                            out.externs,
                            "extern {} {}{}{};",
                            base.c(),
                            "*".repeat(v.stars),
                            v.name,
                            "[]".repeat(v.dims.len())
                        );
                    }
                }
                Item::Func(_) => {}
            }
        }
    }
    for i in &m.imports {
        let Some(im) = interfaces.iter().find(|x| x.name == i.module) else {
            continue;
        };
        for name in i.names.iter().flatten() {
            if !im
                .items
                .iter()
                .any(|item| item_name(item) == Some(name.as_str()))
            {
                return Err(Diag::new(
                    i.pos,
                    format!("module `{}` has no public `{name}`", i.module),
                ));
            }
        }
    }
    Ok(out)
}

/// Reads the types of the methods of protocol `p` (§4.4).
fn protocol_methods(classes: &mut Classes, p: &Protocol, iface: bool) -> Result<()> {
    for parent in &p.parents {
        if classes.protocol(parent).is_none() {
            return Err(Diag::new(p.pos, format!("unknown protocol `{parent}`")));
        }
    }
    let mut methods = BTreeMap::new();
    for m in &p.methods {
        if m.kind != MethodKind::Instance {
            return Err(Diag::new(
                m.pos,
                "a protocol declares instance methods only",
            ));
        }
        let mut params = Vec::new();
        for q in &m.params {
            params.push(classes.resolve_in(&q.ty, iface)?);
        }
        let ret = match &m.ret {
            Some(t) => classes.resolve_in(t, iface)?,
            None => Type::Void,
        };
        let sel = method_selector(m);
        if methods
            .insert(
                sel.clone(),
                (
                    Sig {
                        params,
                        ret,
                        throws: m.throws,
                    },
                    m.optional,
                ),
            )
            .is_some()
        {
            return Err(Diag::new(
                m.pos,
                format!("`{sel}` is declared twice in `{}`", p.name),
            ));
        }
    }
    classes.protocol_mut(&p.name).expect("added").methods = methods;
    Ok(())
}

/// Checks that each class and extension of `m` implements the methods of
/// the protocols it adopts, and copies into it the default methods it
/// lacks (ADR-0032).
fn conform(classes: &mut Classes, m: &mut Module) -> Result<()> {
    for item in &mut m.items {
        let (class, protocols, methods, inherited_from, extension, pos) = match item {
            Item::Class(c) => {
                let sup = c.superclass.clone().unwrap_or_else(|| ROOT.to_owned());
                (
                    c.name.clone(),
                    c.protocols.clone(),
                    &mut c.methods,
                    sup,
                    false,
                    c.pos,
                )
            }
            Item::Extension(e) if classes.protocol(&e.class).is_none() => (
                e.class.clone(),
                e.protocols.clone(),
                &mut e.methods,
                e.class.clone(),
                true,
                e.pos,
            ),
            _ => continue,
        };
        let mut added: Vec<Method> = Vec::new();
        for name in &protocols {
            if classes.protocol(name).is_none() {
                return Err(Diag::new(pos, format!("unknown protocol `{name}`")));
            }
            for p in classes.protocol_chain(name) {
                for d in &p.defaults {
                    let sel = method_selector(d);
                    if classes.instance_method(&class, &sel).is_none()
                        && !added.iter().any(|a| method_selector(a) == sel)
                    {
                        let mut d = d.clone();
                        d.public = true;
                        added.push(d);
                    }
                }
            }
        }
        add_methods(classes, &class, &inherited_from, &added, false, extension)?;
        for name in &protocols {
            for p in classes.protocol_chain(name) {
                for (sel, (sig, optional)) in &p.methods {
                    match classes.instance_method(&class, sel) {
                        Some(have) if !have.same_c(sig) || have.throws != sig.throws => {
                            return Err(Diag::new(
                                pos,
                                format!(
                                    "`{class}` implements `{sel}` of `{}` with another type",
                                    p.name
                                ),
                            ));
                        }
                        None if !optional => {
                            return Err(Diag::new(
                                pos,
                                format!("`{class}` does not implement `{sel}` of `{}`", p.name),
                            ));
                        }
                        _ => {}
                    }
                }
            }
        }
        methods.extend(added);
        classes
            .get_mut(&class)
            .expect("known")
            .protocols
            .extend(protocols);
    }
    Ok(())
}

/// The name a top-level declaration makes public, for `import M { … }`.
fn item_name(item: &Item) -> Option<&str> {
    match item {
        Item::Class(c) => Some(&c.name),
        Item::Protocol(p) => Some(&p.name),
        Item::Func(f) => Some(&f.name),
        Item::Var(d) => d.vars.first().map(|v| v.name.as_str()),
        Item::Extension(_) => None,
    }
}

/// Module `m` with the extensions of its own classes merged into them, and
/// the extensions of each other class merged into one, where the first is.
/// Extensions of protocols stay as they are.
fn merge_extensions(m: &Module, classes: &Classes) -> Module {
    let own: Vec<&str> = m
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Class(c) => Some(c.name.as_str()),
            _ => None,
        })
        .collect();
    let mut out = Module {
        items: Vec::new(),
        ..m.clone()
    };
    let mut added: HashMap<String, (Vec<Method>, Vec<String>)> = HashMap::new();
    for item in &m.items {
        if let Item::Extension(e) = item
            && own.contains(&e.class.as_str())
        {
            let entry = added.entry(e.class.clone()).or_default();
            entry.0.extend(e.methods.iter().cloned());
            entry.1.extend(e.protocols.iter().cloned());
        }
    }
    for item in &m.items {
        match item {
            Item::Class(c) => {
                let mut c = c.clone();
                let (methods, protocols) = added.remove(&c.name).unwrap_or_default();
                c.methods.extend(methods);
                c.protocols.extend(protocols);
                out.items.push(Item::Class(c));
            }
            Item::Extension(e) if own.contains(&e.class.as_str()) => {}
            Item::Extension(e) if classes.protocol(&e.class).is_some() => {
                out.items.push(item.clone());
            }
            Item::Extension(e) => {
                let first = out.items.iter_mut().find_map(|i| match i {
                    Item::Extension(x) if x.class == e.class => Some(x),
                    _ => None,
                });
                match first {
                    Some(x) => {
                        x.methods.extend(e.methods.iter().cloned());
                        x.protocols.extend(e.protocols.iter().cloned());
                    }
                    None => out.items.push(item.clone()),
                }
            }
            _ => out.items.push(item.clone()),
        }
    }
    out
}

/// The names of the classes that `m` declares.
fn class_names(m: &Module) -> Vec<String> {
    m.items
        .iter()
        .filter_map(|i| match i {
            Item::Class(c) => Some(c.name.clone()),
            _ => None,
        })
        .collect()
}

/// Adds what the compiler knows of class `c` of `module` before its
/// methods: its instance variables and accessors. In an interface
/// (`iface`), only public properties have accessors that other modules may
/// name. Returns the superclass's name.
#[expect(
    clippy::too_many_lines,
    reason = "each step adds one part of the class, in order"
)]
fn add_class(classes: &mut Classes, module: &str, c: &Class, iface: bool) -> Result<String> {
    if let Some(other) = classes.get(&c.name) {
        return Err(Diag::new(
            c.pos,
            format!(
                "class `{}` is declared twice, in modules `{}` and `{module}`",
                c.name, other.module
            ),
        ));
    }
    if !c.params.is_empty() && module != FOUNDATION {
        return Err(Diag::new(
            c.pos,
            format!(
                "class `{}` declares type parameters: only the Foundation's collections are generic for now; generic classes in other modules come later (ADR-0035)",
                c.name
            ),
        ));
    }
    let root = if c.sharing == Sharing::Actor {
        ACTOR
    } else {
        ROOT
    };
    let superclass = c.superclass.clone().unwrap_or_else(|| root.to_owned());
    let known = if iface {
        classes.get(&superclass)
    } else {
        classes.visible(&superclass)
    };
    if known.is_none() {
        return Err(Diag::new(
            c.pos,
            format!(
                "unknown superclass `{superclass}`: a class must be declared before its subclasses"
            ),
        ));
    }
    let above = known.expect("checked").sharing;
    let why = match (c.sharing, above) {
        (Sharing::Actor, _) if c.superclass.is_some() => {
            Some("an actor has no superclass: name only the protocols that it adopts")
        }
        (Sharing::None | Sharing::Frozen, Sharing::Actor) => {
            Some("a class cannot inherit from an actor")
        }
        (Sharing::None, Sharing::Frozen) => {
            Some("a class that inherits from a frozen class must be frozen: write `frozen class`")
        }
        (Sharing::Frozen, Sharing::None) if superclass != ROOT => {
            Some("a frozen class inherits only from a frozen class: another may change")
        }
        _ => None,
    };
    if let Some(why) = why {
        return Err(Diag::new(c.pos, format!("{why} (ADR-0115)")));
    }
    let info = ClassInfo {
        name: c.name.clone(),
        module: module.to_owned(),
        superclass: Some(superclass),
        struct_name: format!("struct {module}_{}_ivars", c.name),
        methods: std::collections::BTreeMap::new(),
        class_methods: std::collections::BTreeMap::new(),
        ivars: Vec::new(),
        visible: true,
        protocols: c.protocols.clone(),
        params: c.params.clone(),
        sharing: c.sharing,
    };
    let sup = info.superclass.clone().unwrap_or_else(|| ROOT.to_owned());
    // The class is known before its fields' types are read, so that a
    // field may hold an instance of its own class.
    classes.add(info);
    let mut types = Vec::new();
    classes.scope.clone_from(&c.params);
    for f in &c.fields {
        let t = classes.resolve_in(&f.ty, iface);
        if t.is_err() {
            classes.scope.clear();
        }
        types.push(t?);
    }
    classes.scope.clear();
    let info = classes.get_mut(&c.name).expect("added");
    for (f, ty) in c.fields.iter().zip(types) {
        check_reference(f.reference, &ty, &f.name, f.pos)?;
        // An interface lists public properties only, for their accessors:
        // another module never sees where they are stored.
        if iface {
            if f.public && !f.private {
                add_accessors(info, f, ty);
            }
            continue;
        }
        if f.private {
            info.ivars.push(Ivar {
                name: f.name.clone(),
                ty,
                reference: f.reference,
            });
            continue;
        }
        info.ivars.push(Ivar {
            name: format!("_{}", f.name),
            ty: ty.clone(),
            reference: f.reference,
        });
        add_accessors(info, f, ty);
    }
    Ok(sup)
}

/// An error if a field of the frozen class `c` could change, or holds what could
/// (ADR-0115).
fn check_frozen(classes: &Classes, c: &Class) -> Result<()> {
    for f in &c.fields {
        let ty = classes.resolve(&f.ty)?;
        let why = if !f.readonly && !f.private {
            "has a setter: declare it `readonly` or `private`".to_owned()
        } else if f.reference != Ref::Strong {
            format!("is `{}`, so it may change", f.reference.keyword().trim())
        } else if !classes.shareable(&ty) {
            format!("is a `{}`, which may change", ty.name())
        } else {
            continue;
        };
        return Err(Diag::new(
            f.pos,
            format!(
                "`{}` of the frozen class `{}` {why} (ADR-0115)",
                f.name, c.name
            ),
        ));
    }
    Ok(())
}

/// An error if `weak` or `unowned` is given to a type it does not fit
/// (ADR-0034).
fn check_reference(r: Ref, ty: &Type, name: &str, pos: Pos) -> Result<()> {
    if r != Ref::Strong && !counted(ty) {
        return Err(Diag::new(
            pos,
            format!(
                "`{name}` is `{}`, so it holds an object",
                r.keyword().trim()
            ),
        ));
    }
    if r == Ref::Weak && !ty.is_nullable() {
        return Err(Diag::new(
            pos,
            format!(
                "`{name}` is `weak`, so it becomes nil when its object is freed: declare it `{}?`",
                ty.name()
            ),
        ));
    }
    Ok(())
}

/// The getter of property `f`, of type `ty`, and its setter unless it is
/// `readonly`.
fn add_accessors(info: &mut ClassInfo, f: &crate::ast::Field, ty: Type) {
    info.methods.insert(
        f.name.clone(),
        Sig {
            params: vec![],
            ret: ty.clone(),
            throws: false,
        },
    );
    if !f.readonly {
        info.methods.insert(
            format!("set{}:", capitalized(&f.name)),
            Sig {
                params: vec![ty],
                ret: Type::Void,
                throws: false,
            },
        );
    }
}

/// Adds `methods` to class `class`, checking each against the method of
/// the same selector that `inherited_from` and its superclasses have: the
/// superclass for a class's own methods, the class itself for an extension
/// (`extension`), whose methods replace the class's.
fn add_methods(
    classes: &mut Classes,
    class: &str,
    inherited_from: &str,
    methods: &[Method],
    iface: bool,
    extension: bool,
) -> Result<()> {
    let mut seen = BTreeSet::new();
    let scope = classes
        .get(class)
        .map(|c| c.params.clone())
        .unwrap_or_default();
    for m in methods {
        let sel = method_selector(m);
        classes.scope.clone_from(&scope);
        let types = method_types(classes, class, m, iface);
        classes.scope.clear();
        let (params, ret) = types?;
        if sel == "dealloc" && (m.kind != MethodKind::Instance || !params.is_empty()) {
            return Err(Diag::new(
                m.pos,
                "`dealloc` is an instance method without parameters",
            ));
        }
        if extension && sel == "dealloc" {
            return Err(Diag::new(m.pos, "an extension cannot declare `dealloc`"));
        }
        let sig = Sig {
            params,
            ret,
            throws: m.throws,
        };
        let inherited = if m.kind == MethodKind::Class {
            classes.class_method(inherited_from, &sel)
        } else {
            classes.instance_method(inherited_from, &sel)
        };
        if let Some(old) = inherited
            && (!old.same_c(&sig) || old.throws != sig.throws)
            && m.kind != MethodKind::Init
        {
            let what = if extension { "replaces" } else { "overrides" };
            return Err(Diag::new(
                m.pos,
                format!("`{sel}` {what} a method of another type"),
            ));
        }
        let info = classes.get_mut(class).expect("added before its methods");
        let table = if m.kind == MethodKind::Class {
            &mut info.class_methods
        } else {
            &mut info.methods
        };
        let again = !seen.insert((m.kind == MethodKind::Class, sel.clone()));
        if again || table.insert(sel.clone(), sig).is_some() && !extension {
            return Err(Diag::new(
                m.pos,
                format!("`{sel}` is declared twice in `{class}`"),
            ));
        }
    }
    Ok(())
}

/// The type of declarator `v` of a declaration of type `base`.
fn declared_type(base: &Type, v: &Declarator) -> Result<Type> {
    if v.stars == 0 && v.dims.is_empty() {
        return Ok(base.clone());
    }
    if base.is_object() {
        return Err(Diag::new(
            v.pos,
            "an object type is already a reference: write it without `*`",
        ));
    }
    // A C array is followed as the pointer it decays to, so that its
    // elements have a type (ADR-0051).
    match base {
        Type::C(c) if !c.is_empty() => Ok(Type::C(format!(
            "{c} {}",
            "*".repeat(v.stars + v.dims.len())
        ))),
        _ => Ok(unknown()),
    }
}

/// The type of what a C pointer of type `t` points to, if the compiler
/// follows it: `int` for `int *` (ADR-0051).
fn pointee(t: &Type) -> Type {
    match t {
        Type::C(c) if c.ends_with('*') => {
            let inner = c[..c.len() - 1].trim_end();
            if inner.is_empty() || inner == "void" {
                unknown()
            } else {
                Type::C(inner.to_owned())
            }
        }
        _ => unknown(),
    }
}

/// The instance variable `name` of class `c`, in `self`: in `c`'s own
/// structure, at `c`'s `ivar_base` (ADR-0032).
fn ivar_path(c: &ClassInfo, name: &str) -> String {
    format!(
        "(({} *)((char *)self + {}.ivar_base))->{name}",
        c.struct_name,
        c.cls_symbol()
    )
}

/// Whether a block ends by leaving its scope, as the `else` of `guard`
/// must.
fn leaves(body: &[Stmt]) -> bool {
    match body.last() {
        Some(Stmt::Return(..) | Stmt::Break | Stmt::Continue | Stmt::Goto(_) | Stmt::Throw(..)) => {
            true
        }
        Some(Stmt::Block(b)) => leaves(b),
        Some(Stmt::Expr(Expr {
            kind: ExprKind::Call(f, _),
            ..
        })) => matches!(&f.kind, ExprKind::Ident(n) if n == "abort" || n == "exit"),
        _ => false,
    }
}

/// An error for a result that a function which throws cannot give: on an
/// error it returns zero, which a structure has no literal of.
fn check_throwing_result(ret: &Type, pos: Pos) -> Result<()> {
    if let Type::C(c) = ret
        && c.starts_with("struct")
        && !c.contains('*')
    {
        return Err(Diag::new(
            pos,
            "a function that throws gives no structure: return a pointer or an object",
        ));
    }
    Ok(())
}

/// The `try` at the head of statement `s`, where one may stand: the value
/// of a declaration of one variable, of an assignment, of `return` or of
/// `guard let` (ADR-0037). `try e;` alone is handled apart.
fn leading_try(s: &Stmt) -> Option<(TryKind, &Expr, Pos)> {
    let e = match s {
        Stmt::Expr(Expr {
            kind: ExprKind::Binary("=", _, rhs),
            ..
        }) => rhs,
        Stmt::Decl(d) if d.vars.len() == 1 => match &d.vars[0].init {
            Some(Init::Expr(e)) => e,
            _ => return None,
        },
        Stmt::Return(Some(e), _) | Stmt::Guard(_, e, _, _) => e,
        _ => return None,
    };
    match &e.kind {
        ExprKind::Try(kind, inner) => Some((*kind, inner, e.pos)),
        _ => None,
    }
}

/// The types of the parameters and result of method `m` of `class`.
fn method_types(
    classes: &Classes,
    class: &str,
    m: &Method,
    iface: bool,
) -> Result<(Vec<Type>, Type)> {
    let mut params = Vec::new();
    for p in &m.params {
        params.push(classes.resolve_in(&p.ty, iface)?);
    }
    let ret = match (&m.ret, m.kind) {
        (_, MethodKind::Init) => Type::of(class),
        (Some(t), _) => classes.resolve_in(t, iface)?,
        (None, _) => Type::Void,
    };
    Ok((params, ret))
}

/// The type argument that a collection literal infers from its elements'
/// types: their class if they all have the same, else `id` (ADR-0035).
fn common(types: &[Type]) -> Type {
    match types.first() {
        Some(t @ Type::Obj(Some(_), _)) if types.iter().all(|u| u == t) => t.clone(),
        _ => Type::id(),
    }
}

/// The C that releases the strong instance variables of class `info`
/// itself, in `dealloc` (ADR-0034).
fn ivar_clears(info: &ClassInfo) -> String {
    let mut out = String::new();
    for v in info.ivars.iter().filter(|v| counted(&v.ty)) {
        if let Some(c) = release(v.reference, &ivar_path(info, &v.name)) {
            let _ = writeln!(out, "    {c};");
        }
    }
    out
}

/// The C that lets go of a place of kind `r` that holds an object, `place`:
/// a strong one is released, a weak one unregistered; an unowned one
/// needs nothing.
fn release(r: Ref, place: &str) -> Option<String> {
    match r {
        Ref::Strong => Some(format!("to_clear(&{place})")),
        Ref::Weak => Some(format!("to_weak_store(&{place}, 0)")),
        Ref::Unowned => None,
    }
}

/// As [`release`], for the local variable `name`, which its scope's end
/// leaves unused: a strong one is not set to `nil`, so that it needs no
/// address and can stay in a register (ADR-0053).
fn release_local(r: Ref, name: &str) -> Option<String> {
    if r == Ref::Strong {
        return Some(format!("to_release({name})"));
    }
    release(r, name)
}

/// What may go from one thread to another, for the errors.
const SHAREABLE: &str = "give it a number, a `TOString`, a `TOFrozenArray`, an object of a frozen class, an actor or an `async` closure (ADR-0115)";

/// Whether values of type `t` are counted by ARC (ADR-0034): objects, but
/// not classes, which are never freed.
fn counted(t: &Type) -> bool {
    t.is_object() && !matches!(t.nonnull(), Type::Class)
}

/// A variable that a closure captures (ADR-0052).
struct Capture {
    /// Its name, or `self`.
    name: String,
    ty: Type,
    reference: Ref,
    /// Its C type in the closure.
    c_type: String,
}

/// The declarations that begin the function of the closure `name`: its
/// captures, and `self` if it captured it strongly.
fn closure_head(name: &str, captures: &[Capture]) -> String {
    if captures.is_empty() {
        return String::new();
    }
    let mut out = format!("    struct {name} *TO_e = (struct {name} *)TO_c;\n");
    if let Some(x) = captures
        .iter()
        .find(|x| x.name == "self" && x.reference != Ref::Weak)
    {
        let _ = writeln!(out, "    {} self = TO_e->self;", x.c_type);
    }
    out
}

/// The structure of the closure `name`, which must precede its function,
/// and the functions that make one and let go of what it captured, which
/// follow it.
fn closure_object(name: &str, captures: &[Capture]) -> (String, String) {
    let mut fields = String::new();
    let mut stores = String::new();
    let mut drops = String::new();
    let mut params = Vec::new();
    for x in captures {
        let (n, c) = (&x.name, &x.c_type);
        params.push(format!("{c} {n}"));
        let _ = writeln!(fields, "    {c} {n};");
        let _ = match x.reference {
            Ref::Weak => writeln!(stores, "    to_weak_store(&TO_e->{n}, {n});"),
            Ref::Strong if counted(&x.ty) => {
                writeln!(stores, "    TO_e->{n} = to_retain({n});")
            }
            _ => writeln!(stores, "    TO_e->{n} = {n};"),
        };
        if counted(&x.ty)
            && let Some(d) = release(x.reference, &format!("TO_e->{n}"))
        {
            let _ = writeln!(drops, "    {d};");
        }
    }
    let layout = format!("\nstruct {name} {{\n    struct TOClosure TO_head;\n{fields}}};\n");
    let open = format!("    struct {name} *TO_e = (struct {name} *)TO_c;\n");
    let mut out = String::new();
    let drop = if drops.is_empty() {
        "NULL".to_owned()
    } else {
        let _ = write!(
            out,
            "\nstatic void {name}_drop(id TO_c) {{\n{open}{drops}}}\n"
        );
        format!("{name}_drop")
    };
    let _ = write!(
        out,
        "\nstatic id {name}_new({}) {{\n    id TO_c = to_closure((void *){name}_fn, {drop}, sizeof(struct {name}));\n{open}{stores}    return TO_c;\n}}\n",
        params.join(", ")
    );
    (layout, out)
}

/// The C type in which a closure keeps its copy of a variable of type `t`,
/// without the words that say where or how a variable is kept; `None` if
/// the compiler does not follow the type (ADR-0052).
fn capture_type(t: &Type) -> Option<String> {
    let c = t.c();
    let pointer = c.contains('*');
    let words: Vec<&str> = c
        .split_whitespace()
        .filter(|w| !["static", "register", "extern"].contains(w))
        .filter(|w| pointer || !["const", "volatile"].contains(w))
        .collect();
    (!words.is_empty() && *t != Type::Void).then(|| words.join(" "))
}

/// Whether `sel` is of the `init` family, whose result is the receiver
/// itself, borrowed (ADR-0034).
fn init_family(sel: &str) -> bool {
    sel.strip_prefix("init").is_some_and(|r| {
        r.is_empty() || r.starts_with(|c: char| c.is_ascii_uppercase() || c == ':')
    })
}

/// A lowered expression: its C, its type, and whether the value is owned,
/// so that whoever takes it must release it once (ADR-0034).
#[derive(Clone, Debug)]
struct Val {
    code: String,
    ty: Type,
    owned: bool,
    /// Whether it is the result of a call that may throw (ADR-0037).
    throws: bool,
}

impl Val {
    /// A borrowed value.
    fn new(code: impl Into<String>, ty: Type) -> Val {
        Val {
            code: code.into(),
            ty,
            owned: false,
            throws: false,
        }
    }

    /// An owned value.
    fn owned(code: impl Into<String>, ty: Type) -> Val {
        Val {
            code: code.into(),
            ty,
            owned: true,
            throws: false,
        }
    }
}

/// What a scope of a function is, for `break` and `continue`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FrameKind {
    /// A block.
    Block,
    /// The body of a loop.
    Loop,
    /// The body of a `switch`.
    Switch,
    /// The cases of the `branch` at a position, which end by themselves.
    Branch(Pos),
    /// The body of the `defer` at a position, which cannot be left.
    Defer(Pos),
    /// The body of the `do`/`catch` numbered `n`, whose errors go to
    /// `TO_catch_<n>` (ADR-0037).
    Do(usize),
}

/// What leaving a scope must do, for something declared in it.
#[derive(Clone, Debug)]
enum Exit {
    /// Release a strong local: the C expression that does it.
    Release(String),
    /// Run the body of a `defer`: its C statements, lowered at depth 1,
    /// with [`COPY`] in its labels.
    Defer(String),
}

/// Ends the number of each label in the body of a `defer`, until the body is
/// emitted: each copy of it puts a number of its own there, as C wants labels
/// that differ.
const COPY: char = '\u{1}';

impl Exit {
    /// The C of this exit, indented by `ind`.
    fn emit(&self, ind: &str, out: &mut String) {
        match self {
            Exit::Release(v) => {
                let _ = writeln!(out, "{ind}{v};");
            }
            Exit::Defer(body) => {
                let _ = writeln!(out, "{ind}{{");
                for line in body.lines() {
                    let _ = writeln!(out, "{ind}{line}");
                }
                let _ = writeln!(out, "{ind}}}");
            }
        }
    }
}

/// A scope, with what leaving it must do, in order of declaration: release
/// its strong locals and run its `defer` bodies (ADR-0034, ADR-0037).
#[derive(Clone, Debug)]
struct Frame {
    kind: FrameKind,
    exits: Vec<Exit>,
    /// The locals that the exits name: what is declared inside must not hide
    /// them (ADR-0110).
    needs: Vec<String>,
}

/// The method being lowered.
#[derive(Clone, Debug, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent facts gathered while lowering"
)]
struct FnCtx {
    /// The class, for a method.
    class: Option<String>,
    /// What kind of method; `None` in a function.
    kind: Option<MethodKind>,
    /// Whether it is `dealloc`.
    dealloc: bool,
    /// Local variables and parameters, innermost scope last; the first
    /// holds the parameters.
    scopes: Vec<HashMap<String, (Type, Ref)>>,
    /// The scopes of the body, innermost last, for ARC.
    frames: Vec<Frame>,
    /// Whether it sends to `super`.
    uses_super: bool,
    /// The result type, which `return` checks; `None` in an initializer.
    ret: Option<Type>,
    /// How many temporaries, `TO_tmp_<n>`, it needs.
    temps: usize,
    /// The temporaries that own a value until the end of the current
    /// statement.
    pending: Vec<usize>,
    /// The C types of the operands of each `<=>`, which keeps them in
    /// `TO_l_<n>` and `TO_r_<n>`.
    cmps: Vec<String>,
    /// Whether a condition needs `TO_cond`, to release temporaries after
    /// it is evaluated.
    cond: bool,
    /// Whether a `switch` needs `TO_switch` for the same.
    switch: bool,
    /// The C type of `TO_ret`, which holds a result while `return`
    /// releases.
    ret_var: Option<String>,
    /// Statements that must follow the current declaration, before its
    /// temporaries are released: the stores into `weak` variables.
    after: Vec<String>,
    /// Whether it has a `goto`.
    goto: bool,
    /// Whether it has a strong local variable or a `defer`.
    strong: bool,
    /// Whether it may throw (ADR-0037).
    throws: bool,
    /// Whether the call of a `try` is being lowered.
    in_try: bool,
    /// How many calls that may throw that `try` has.
    try_calls: usize,
    /// The C types of the results of `try`, kept in `TO_val_<n>` while
    /// the error is tested.
    vals: Vec<String>,
    /// How many `do`/`catch` it has.
    dos: usize,
    /// How many copies of `defer` bodies with labels it has.
    copies: Cell<usize>,
    /// The `do`/`catch` whose body has a `try` or `throw` that reaches
    /// their clauses.
    caught: HashSet<usize>,
    /// Whether it is a closure's: its first scope then holds what it may
    /// capture, and the second its parameters (ADR-0052).
    closure: bool,
    /// For a closure, whether `self` is captured weakly.
    weak_self: bool,
    /// Whether it is an `async` closure's, or that of a closure inside one,
    /// which any thread may run (ADR-0115).
    apart: bool,
    /// Whether an `await` is being lowered, and how many messages to actors
    /// it has.
    awaiting: bool,
    awaited: usize,
    /// For a closure, the names it captured so far, `self` included.
    used: RefCell<BTreeSet<String>>,
}

impl FnCtx {
    /// The declarations that begin the body: the temporaries, and the
    /// `struct TOSuper` that messages to `super` fill.
    fn head(&self) -> String {
        let mut out = String::new();
        if self.uses_super {
            out.push_str("    struct TOSuper TO_super;\n");
        }
        for i in 0..self.temps {
            let _ = writeln!(out, "    id TO_tmp_{i} = 0;");
        }
        if self.cond {
            out.push_str("    __tword TO_cond;\n");
        }
        if self.switch {
            out.push_str("    long TO_switch;\n");
        }
        for (i, t) in self.cmps.iter().enumerate() {
            let _ = writeln!(out, "    {t} TO_l_{i}, TO_r_{i};");
        }
        if let Some(t) = &self.ret_var {
            let _ = writeln!(out, "    {t} TO_ret;");
        }
        for (i, t) in self.vals.iter().enumerate() {
            let _ = writeln!(out, "    {t} TO_val_{i};");
        }
        out
    }

    /// The C of `exits`, last first, indented by `ind`.
    fn emit_exits(&self, exits: &[Exit], ind: &str) -> String {
        let mut out = String::new();
        for x in exits.iter().rev() {
            x.emit(ind, &mut out);
        }
        if !out.contains(COPY) {
            return out;
        }
        let k = self.copies.get();
        self.copies.set(k + 1);
        // Inside another `defer`, this copy will be copied too.
        out.replace(COPY, &format!("_{k}{}", self.label_end()))
    }

    /// What ends the number of a label here: [`COPY`] in a `defer`.
    fn label_end(&self) -> String {
        self.in_defer().map_or(String::new(), |_| COPY.to_string())
    }

    /// Whether an error thrown here runs a `defer` on its way to the
    /// innermost `do`, or out of the function.
    fn throws_past_defer(&self) -> bool {
        self.frames
            .iter()
            .rev()
            .take_while(|f| !matches!(f.kind, FrameKind::Do(_)))
            .any(|f| f.exits.iter().any(|x| matches!(x, Exit::Defer(_))))
    }

    /// The exits of the frames being left, down to, and not including,
    /// the first one that `stop` accepts; all of them when none does.
    fn leaving(&self, ind: &str, stop: impl Fn(FrameKind) -> bool) -> String {
        let mut out = String::new();
        for f in self.frames.iter().rev() {
            if stop(f.kind) {
                break;
            }
            out.push_str(&self.emit_exits(&f.exits, ind));
        }
        out
    }

    /// The `defer` whose body is being lowered, if any.
    fn in_defer(&self) -> Option<Pos> {
        self.frames.iter().rev().find_map(|f| match f.kind {
            FrameKind::Defer(pos) => Some(pos),
            _ => None,
        })
    }
}

struct Gen {
    module: String,
    file: String,
    classes: Classes,
    globals: HashMap<String, Type>,
    selectors: BTreeSet<String>,
    /// The selectors named outside methods so far, or, while a method is
    /// lowered, in it (ADR-0040).
    mentions: BTreeSet<String>,
    /// The selectors each method names, by its selector.
    method_mentions: BTreeMap<String, BTreeSet<String>>,
    /// The selectors whose methods go into the tables, or `None` for all.
    keep: Option<BTreeSet<String>>,
    /// String literals as written, numbered by position.
    strings: Vec<String>,
    /// The extensions of other modules' classes, as written.
    extensions: Vec<ExtensionRef>,
    /// Whether the message being sent is written in brackets, which may
    /// send an `optional` method of a protocol, and to a value that may be
    /// `nil`.
    bracket: bool,
    /// Whether the message being sent is written with `?.`.
    optional_send: bool,
    /// The parameters' types of the functions, by name.
    funcs: HashMap<String, Vec<Type>>,
    /// The C symbol of each function of `TObjC`, by name (ADR-0051).
    symbols: HashMap<String, String>,
    /// The functions that throw (ADR-0037).
    throwing: HashSet<String>,
    /// The result of the `try` that begins the statement being lowered,
    /// once its error is tested (ADR-0037).
    tried: Option<Val>,
    /// The C of the closures lowered so far, and how many (ADR-0052).
    closures: String,
    closure_count: usize,
    f: FnCtx,
}

impl Gen {
    fn module(&mut self, m: &Module, cimports: &[String], externs: &str) -> Result<Output> {
        let mut code = String::new();
        let mut protos = String::new();
        let mut globals = String::new();
        for item in &m.items {
            match item {
                Item::Var(d) => {
                    self.f = FnCtx::default();
                    let text = self.var_decl(d, "")?;
                    let storage = if d.private { "static " } else { "" };
                    let _ = writeln!(globals, "{storage}{text}");
                }
                Item::Func(f) => {
                    let (proto, body) = self.func(f)?;
                    let _ = writeln!(protos, "{proto};");
                    code.push_str(&body);
                }
                Item::Class(c) => code.push_str(&self.class(c)?),
                Item::Extension(e) if self.classes.protocol(&e.class).is_some() => {}
                Item::Extension(e) => code.push_str(&self.extension(e)?),
                Item::Protocol(_) => {}
            }
        }

        let mut out = format!(
            "/* Generated by tobjc from {}: module {} (ADR-0031). */\n#include <tobjc.h>\n",
            self.file, self.module
        );
        for h in cimports {
            let _ = writeln!(out, "#include <{}>", &h[1..h.len() - 1]);
        }
        out.push('\n');
        for sel in &self.selectors {
            let _ = writeln!(out, "extern const char {}[];", selector_symbol(sel));
        }
        out.push('\n');
        // Every class but the Foundation's, which tobjc.h declares, unless
        // this is the Foundation: the imported ones first, each after its
        // superclass.
        let own: Vec<&ClassInfo> = self
            .classes
            .all()
            .filter(|c| c.module != "Foundation" || self.module == "Foundation")
            .collect();
        for c in &own {
            let _ = writeln!(
                out,
                "extern struct TOClass {}, {};",
                c.cls_symbol(),
                c.meta_symbol()
            );
        }
        for c in own
            .iter()
            .filter(|c| c.module == self.module && !c.ivars.is_empty())
        {
            let _ = writeln!(out, "\n{} {{", c.struct_name);
            for v in &c.ivars {
                let _ = writeln!(out, "    {} {};", v.ty.c(), v.name);
            }
            out.push_str("};\n");
        }
        out.push('\n');
        out.push_str(externs);
        for (i, s) in self.strings.iter().enumerate() {
            let _ = writeln!(
                out,
                "static const struct TOString TO_str_{}_{i} = {{{{&TO_cls_Foundation_TOString, -0t1}}, {}, {s}}};",
                self.module,
                literal_len(s)
            );
        }
        out.push_str(&protos);
        out.push_str(&globals);
        out.push_str(&self.closures);
        out.push_str(&code);
        Ok(Output {
            c: out,
            selectors: std::mem::take(&mut self.selectors),
            mentions: std::mem::take(&mut self.mentions),
            method_mentions: std::mem::take(&mut self.method_mentions),
            interface: String::new(),
            imports: Vec::new(),
            extensions: std::mem::take(&mut self.extensions),
        })
    }

    /// A `#line` directive, so that `tricc` reports what it finds in the
    /// code that follows at the position of the `TObjC` source.
    fn line(&self, pos: Pos) -> String {
        if pos.line == 0 {
            return String::new();
        }
        format!("#line {} \"{}\"\n", pos.line, self.file.replace('\\', "/"))
    }

    /// The `#line` of a statement, if its position is known.
    fn stmt_line(&self, s: &Stmt) -> String {
        stmt_pos(s).map_or_else(String::new, |p| self.line(p))
    }

    // ---- functions and classes ----

    /// An error if the function has both a `goto` and strong locals.
    fn check_goto(&self, pos: Pos) -> Result<()> {
        if self.f.goto && self.f.strong {
            return Err(Diag::new(
                pos,
                "`goto` cannot be used where local variables hold objects or `defer` is used: the compiler could not tell what to release or run",
            ));
        }
        Ok(())
    }

    fn params(&mut self, params: &[crate::ast::Param]) -> Result<Vec<String>> {
        let mut out = Vec::new();
        for p in params {
            let t = self.classes.resolve(&p.ty)?;
            out.push(format!("{} {}", t.c(), p.name));
            self.f
                .scopes
                .last_mut()
                .expect("a scope")
                .insert(p.name.clone(), (t, Ref::Strong));
        }
        Ok(out)
    }

    fn func(&mut self, f: &Func) -> Result<(String, String)> {
        self.classes.scope.clear();
        self.f = FnCtx {
            scopes: vec![HashMap::new()],
            ..FnCtx::default()
        };
        let ret = f
            .ret
            .as_ref()
            .map_or(Ok(Type::Void), |t| self.classes.resolve(t))?;
        let params = self.params(&f.params)?;
        let params = if params.is_empty() {
            "void".to_owned()
        } else {
            params.join(", ")
        };
        let storage = if f.private { "static " } else { "" };
        let proto = format!(
            "{storage}{} {}({params})",
            ret.c(),
            function_symbol(&self.module, &f.name)
        );
        if f.throws && f.name == "main" {
            return Err(Diag::new(
                f.pos,
                "`main` cannot throw yet (ADR-0037): catch its errors with `do`/`catch`",
            ));
        }
        if f.throws {
            check_throwing_result(&ret, f.pos)?;
        }
        self.f.throws = f.throws;
        self.f.ret = Some(ret);
        let body = self.stmts(&f.body, 1)?;
        self.check_goto(f.pos)?;
        Ok((
            proto.clone(),
            format!(
                "\n{}{proto} {{\n{}{body}}}\n",
                self.line(f.pos),
                self.f.head()
            ),
        ))
    }

    fn class(&mut self, c: &Class) -> Result<String> {
        let info = self.classes.get(&c.name).expect("added").clone();
        let prefix = format!("{}_{}", self.module, c.name);
        let mut out = String::new();
        let mut table: Vec<(String, String)> = Vec::new();
        let mut ctable: Vec<(String, String)> = Vec::new();

        for f in c.fields.iter().filter(|f| !f.private) {
            let ty = self.classes.resolve(&f.ty)?;
            let t = ty.c();
            let getter = format!("TO_imp_{prefix}_{}", mangled(&f.name));
            let path = ivar_path(&info, &format!("_{}", f.name));
            // ARC: a getter returns its value owned, and a setter keeps its
            // own reference (ADR-0034).
            let (get, set) = if f.reference == Ref::Weak {
                (
                    format!("to_weak_load(&{path})"),
                    format!("to_weak_store(&{path}, value)"),
                )
            } else if f.reference == Ref::Unowned {
                (format!("to_retain({path})"), format!("{path} = value"))
            } else if counted(&ty) {
                (
                    format!("to_retain({path})"),
                    format!("to_store(&{path}, to_retain(value))"),
                )
            } else {
                (path.clone(), format!("{path} = value"))
            };
            let _ = write!(
                out,
                "\n{}static {t} {getter}(id self, SEL _cmd) {{\n    return {get};\n}}\n",
                self.line(f.pos),
            );
            table.push((f.name.clone(), getter));
            if !f.readonly {
                let sel = format!("set{}:", capitalized(&f.name));
                let setter = format!("TO_imp_{prefix}_{}", mangled(&sel));
                let _ = write!(
                    out,
                    "\nstatic void {setter}(id self, SEL _cmd, {t} value) {{\n    {set};\n}}\n",
                );
                table.push((sel, setter));
            }
        }

        for m in &c.methods {
            let (sel, name, text) = self.method(&info, &prefix, m)?;
            out.push_str(&text);
            if m.kind == MethodKind::Class {
                ctable.push((sel, name));
            } else {
                table.push((sel, name));
            }
        }
        Self::enter(&info, &mut table, &mut out);
        // A class that holds objects and declares no dealloc gets one, which
        // releases them.
        let clears = ivar_clears(&info);
        if !clears.is_empty() && !table.iter().any(|(s, _)| s == "dealloc") {
            let name = format!("TO_imp_{prefix}_dealloc");
            let _ = write!(
                out,
                "\nstatic void {name}(id self, SEL _cmd) {{\n    struct TOSuper TO_super;\n{clears}    ((void (*)(struct TOSuper *, SEL))to_msgSendSuper)(to_super(&TO_super, (id)self, {}.superclass), {});\n}}\n",
                info.cls_symbol(),
                self.sel("dealloc")
            );
            table.push(("dealloc".to_owned(), name));
        }

        let sup = self
            .classes
            .get(info.superclass.as_deref().unwrap_or(ROOT))
            .expect("checked")
            .clone();
        let table = self.kept(table);
        let ctable = self.kept(ctable);
        let methods = self.method_table(&mut out, &format!("TO_methods_{prefix}"), &table);
        let cmethods = self.method_table(&mut out, &format!("TO_cmethods_{prefix}"), &ctable);
        let _ = write!(
            out,
            "\nstruct TOClass {} = {{\n    &TO_meta_Foundation_TOObject, -0t1, &{}, \"{}\",\n    sizeof(struct TOClass), {}, {cmethods}, NULL, 0, 0, 0, 0, 0,\n}};\n",
            info.meta_symbol(),
            sup.meta_symbol(),
            c.name,
            ctable.len()
        );
        let _ = write!(
            out,
            "\nstruct TOClass {} = {{\n    &{}, -0t1, &{}, \"{}\",\n    0, {}, {methods}, NULL, 0, 0, 0, {}, 0,\n}};\n",
            info.cls_symbol(),
            info.meta_symbol(),
            sup.cls_symbol(),
            c.name,
            table.len(),
            if info.ivars.is_empty() {
                "0".to_owned()
            } else {
                format!("sizeof({})", info.struct_name)
            }
        );
        Ok(out)
    }

    /// If `info` is an actor, puts before each of its methods in `table` a
    /// function that waits until no other of the object runs (ADR-0115). So a
    /// message is safe also when it is sent to an `id`. An initializer needs
    /// none, since nobody else knows the object, nor has `dealloc`.
    fn enter(info: &ClassInfo, table: &mut [(String, String)], out: &mut String) {
        if info.sharing != Sharing::Actor {
            return;
        }
        for (sel, name) in table {
            if sel == "dealloc" || init_family(sel) {
                continue;
            }
            let sig = &info.methods[sel.as_str()];
            let ret = sig.ret.c();
            let entry = name.replacen("TO_imp_", "TO_act_", 1);
            let mut params = String::new();
            let mut args = String::new();
            for (i, p) in sig.params.iter().enumerate() {
                let _ = write!(params, ", {} a{i}", p.c());
                let _ = write!(args, ", a{i}");
            }
            let (keep, give) = if sig.ret == Type::Void {
                (String::new(), "")
            } else {
                (format!("{ret} r = "), "    return r;\n")
            };
            let _ = write!(
                out,
                "\nstatic {ret} {entry}(id self, SEL _cmd{params}) {{\n    id before = to_enter(self);\n    {keep}{name}(self, _cmd{args});\n    to_leave(self, before);\n{give}}}\n"
            );
            *name = entry;
        }
    }

    /// Method `m` of class `info`, with symbols prefixed by `prefix`:
    /// its selector, its symbol and its C.
    fn method(
        &mut self,
        info: &ClassInfo,
        prefix: &str,
        m: &Method,
    ) -> Result<(String, String, String)> {
        let sel = method_selector(m);
        let class_method = m.kind == MethodKind::Class;
        let sig = if class_method {
            info.class_methods[&sel].clone()
        } else {
            info.methods[&sel].clone()
        };
        let name = format!(
            "TO_{}imp_{prefix}_{}",
            if class_method { "c" } else { "" },
            mangled(&sel)
        );
        // The class's type parameters may be named in the body.
        self.classes.scope.clone_from(&info.params);
        self.f = FnCtx {
            class: Some(info.name.clone()),
            kind: Some(m.kind),
            dealloc: sel == "dealloc",
            scopes: vec![HashMap::new()],
            ret: (m.kind != MethodKind::Init).then(|| sig.ret.clone()),
            throws: sig.throws,
            ..FnCtx::default()
        };
        if sig.throws {
            check_throwing_result(&sig.ret, m.pos)?;
        }
        let receiver = if class_method {
            "Class self".to_owned()
        } else {
            "id self".to_owned()
        };
        // What the method names is its own, not the module's (ADR-0040).
        let outer = std::mem::take(&mut self.mentions);
        let lowered = self.method_body(info, m, &sig, receiver);
        let named = std::mem::replace(&mut self.mentions, outer);
        let (params, ret, head, body) = lowered?;
        self.method_mentions
            .entry(sel.clone())
            .or_default()
            .extend(named);
        let text = format!(
            "\n{}static {ret} {name}({}) {{\n{head}{body}}}\n",
            self.line(m.pos),
            params.join(", ")
        );
        self.record(&sel);
        Ok((sel, name, text))
    }

    /// The parameters, the C result type, the declarations and the body of
    /// method `m`.
    fn method_body(
        &mut self,
        info: &ClassInfo,
        m: &Method,
        sig: &Sig,
        receiver: String,
    ) -> Result<(Vec<String>, String, String, String)> {
        let mut params = vec![receiver, "SEL _cmd".to_owned()];
        params.extend(self.params(&m.params)?);
        let ret = if m.kind == MethodKind::Init {
            "id".to_owned()
        } else {
            sig.ret.c()
        };
        let mut body = self.stmts(&m.body, 1)?;
        self.check_goto(m.pos)?;
        if m.kind == MethodKind::Init {
            body.push_str("    return (id)self;\n");
        }
        if self.f.dealloc {
            self.f.uses_super = true;
            let clears = ivar_clears(info);
            let _ = write!(
                body,
                "TO_dealloc_end:\n{clears}    ((void (*)(struct TOSuper *, SEL))to_msgSendSuper)(to_super(&TO_super, (id)self, {}.superclass), {});\n",
                info.cls_symbol(),
                self.sel("dealloc")
            );
        }
        let head = self.f.head();
        Ok((params, ret, head, body))
    }

    /// The rows of a table of methods whose selectors are kept (ADR-0040).
    fn kept(&self, rows: Vec<(String, String)>) -> Vec<(String, String)> {
        match &self.keep {
            Some(keep) => rows.into_iter().filter(|(s, _)| keep.contains(s)).collect(),
            None => rows,
        }
    }

    /// An extension of a class of another module (ADR-0032): its methods,
    /// and a `struct TOExtension` for the instance methods and one for the
    /// class methods, which the program module lists.
    fn extension(&mut self, e: &Extension) -> Result<String> {
        let info = self.classes.get(&e.class).expect("checked").clone();
        let prefix = format!("{}_{}", self.module, e.class);
        let mut out = String::new();
        let mut table: Vec<(String, String)> = Vec::new();
        let mut ctable: Vec<(String, String)> = Vec::new();
        for m in &e.methods {
            let (sel, name, text) = self.method(&info, &prefix, m)?;
            out.push_str(&text);
            if m.kind == MethodKind::Class {
                ctable.push((sel, name));
            } else {
                table.push((sel, name));
            }
        }
        Self::enter(&info, &mut table, &mut out);
        for (rows, kind, holder) in [
            (self.kept(table), "", info.cls_symbol()),
            (self.kept(ctable), "c", info.meta_symbol()),
        ] {
            if rows.is_empty() {
                continue;
            }
            let list = self.method_table(&mut out, &format!("TO_{kind}xmethods_{prefix}"), &rows);
            let symbol = format!("TO_{kind}ext_{prefix}");
            let _ = write!(
                out,
                "\nstruct TOExtension {symbol} = {{&{holder}, {}, {list}, NULL}};\n",
                rows.len()
            );
            self.extensions.push(ExtensionRef {
                symbol,
                class: holder,
                selectors: rows.into_iter().map(|(s, _)| s).collect(),
            });
        }
        Ok(out)
    }

    /// Writes a table of methods; returns its name, or `NULL` if empty.
    fn method_table(&mut self, out: &mut String, name: &str, rows: &[(String, String)]) -> String {
        if rows.is_empty() {
            return "NULL".into();
        }
        let _ = writeln!(out, "\nstatic const struct TOMethod {name}[] = {{");
        for (sel, imp) in rows {
            let s = self.record(sel);
            let _ = writeln!(out, "    {{{s}, (IMP){imp}}},");
        }
        out.push_str("};\n");
        name.to_owned()
    }

    /// Records selector `sel` as named by the code being lowered; returns
    /// its symbol.
    fn sel(&mut self, sel: &str) -> String {
        self.mentions.insert(sel.to_owned());
        self.record(sel)
    }

    /// Records selector `sel`, for the program module, without naming it:
    /// a method's own selector, or a row of a table; returns its symbol.
    fn record(&mut self, sel: &str) -> String {
        self.selectors.insert(sel.to_owned());
        selector_symbol(sel)
    }

    // ---- ARC ----

    /// A new temporary of the function, `TO_tmp_<n>`.
    fn temp(&mut self) -> usize {
        let i = self.f.temps;
        self.f.temps += 1;
        i
    }

    /// `v`, borrowed: an owned value goes into a temporary, which the end of
    /// the statement releases.
    fn hold(&mut self, v: Val) -> Val {
        if !v.owned {
            return v;
        }
        let i = self.temp();
        self.f.pending.push(i);
        Val::new(format!("(TO_tmp_{i} = {})", v.code), v.ty)
    }

    /// `e`, lowered and borrowed.
    fn value(&mut self, e: &Expr) -> Result<Val> {
        let v = self.expr(e)?;
        Ok(self.hold(v))
    }

    /// The C of `v` owned, to be kept in a place of type `target`: a
    /// borrowed object is retained.
    fn owning(v: Val, target: &Type) -> String {
        if v.owned || !counted(target) || v.code == "((id)0)" {
            v.code
        } else {
            format!("to_retain({})", v.code)
        }
    }

    /// An expression used as a statement: an owned result is released.
    fn discard(v: Val) -> String {
        if v.owned {
            format!("to_release({})", v.code)
        } else {
            v.code
        }
    }

    /// The statements that follow a declaration.
    fn after(&mut self, ind: &str) -> String {
        let mut out = String::new();
        for s in std::mem::take(&mut self.f.after) {
            let _ = writeln!(out, "{ind}{s};");
        }
        out
    }

    /// Releases the temporaries of the statement, as statements.
    fn flush(&mut self, ind: &str) -> String {
        let mut out = String::new();
        for i in std::mem::take(&mut self.f.pending) {
            let _ = writeln!(out, "{ind}to_release(TO_tmp_{i}), TO_tmp_{i} = 0;");
        }
        out
    }

    /// Releases the temporaries of the statement, as operands of the comma
    /// operator.
    fn flush_comma(&mut self) -> String {
        let mut out = String::new();
        for i in std::mem::take(&mut self.f.pending) {
            let _ = write!(out, ", to_release(TO_tmp_{i}), TO_tmp_{i} = 0");
        }
        out
    }

    /// A condition: its temporaries are released once it is evaluated, and
    /// its value is kept in `TO_cond` meanwhile: whether it is nonzero. For
    /// a `switch`, the value itself is kept in `TO_switch`.
    fn cond(&mut self, e: &Expr, switch: bool) -> Result<String> {
        let v = self.value(e)?;
        if self.f.pending.is_empty() {
            return Ok(v.code);
        }
        let clears = self.flush_comma();
        Ok(if switch {
            self.f.switch = true;
            format!("(TO_switch = (long)({}){clears}, TO_switch)", v.code)
        } else {
            self.f.cond = true;
            format!("(TO_cond = ({}) != 0{clears}, TO_cond)", v.code)
        })
    }

    /// Refuses a local `name` that would hide one that leaving an outer scope
    /// still needs: a `return` in between names both in C (ADR-0110).
    fn check_hides(&self, name: &str, pos: Pos) -> Result<()> {
        if self
            .f
            .frames
            .iter()
            .any(|f| f.needs.iter().any(|n| n == name))
        {
            return Err(Diag::new(
                pos,
                format!(
                    "`{name}` would hide a variable that is still needed when its scope is left: give it another name"
                ),
            ));
        }
        Ok(())
    }

    /// Records the local `name`, of kind `r`, which leaving its scope lets
    /// go of.
    fn declare_held(&mut self, name: &str, r: Ref, pos: Pos) -> Result<()> {
        match release_local(r, name) {
            Some(c) => self.declare_exit(name, c, "holds an object", pos),
            None => Ok(()),
        }
    }

    /// Records that leaving its scope does `c` for the local `name`; `what`
    /// says why, for the error.
    fn declare_exit(&mut self, name: &str, c: String, what: &str, pos: Pos) -> Result<()> {
        let n = self.f.frames.len();
        if n >= 2
            && self.f.frames[n - 2].kind == FrameKind::Switch
            && self.f.frames[n - 1].kind == FrameKind::Block
        {
            return Err(Diag::new(
                pos,
                format!(
                    "`{name}` {what}, so a `case` could jump past it: declare it in a block of its own"
                ),
            ));
        }
        self.f.strong = true;
        if let Some(f) = self.f.frames.last_mut() {
            f.exits.push(Exit::Release(c));
            f.needs.push(name.to_owned());
        }
        Ok(())
    }

    /// `defer { … }`: its body, lowered here, runs whenever the scope is
    /// left (ADR-0037).
    fn defer_stmt(&mut self, body: &[Stmt], pos: Pos) -> Result<String> {
        let n = self.f.frames.len();
        if n >= 2
            && self.f.frames[n - 2].kind == FrameKind::Switch
            && self.f.frames[n - 1].kind == FrameKind::Block
        {
            return Err(Diag::new(
                pos,
                "a `case` could jump past this `defer`: put it in a block of its own",
            ));
        }
        self.f.frames.push(Frame {
            kind: FrameKind::Defer(pos),
            exits: Vec::new(),
            needs: Vec::new(),
        });
        let text = self.stmts(body, 1);
        self.f.frames.pop();
        let text = text?;
        self.f.strong = true;
        let needs: Vec<String> = text
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .filter(|w| self.f.scopes.iter().any(|s| s.contains_key(*w)))
            .map(str::to_owned)
            .collect();
        if let Some(f) = self.f.frames.last_mut() {
            f.needs.extend(needs);
            f.exits.push(Exit::Defer(text));
        }
        Ok(String::new())
    }

    // ---- tasks (ADR-0115) ----

    /// `async T name = e;`: starts a task whose closure is `work`. Leaving the
    /// scope ends it.
    fn async_stmt(&mut self, name: &str, work: &Closure, pos: Pos, depth: usize) -> Result<String> {
        let ind = "    ".repeat(depth);
        self.check_hides(name, pos)?;
        let v = self.closure(work)?;
        let Type::Closure(_, ret, _) = v.ty.clone() else {
            unreachable!("a closure's type");
        };
        let run = format!("TO_run_{}_{}", self.module, self.closure_count);
        let c = ret.c();
        let call = format!("(({c} (*)(id))((struct TOClosure *)TO_c)->fn)(TO_c)");
        let (keep, size) = if *ret == Type::Void {
            (String::new(), "0".to_owned())
        } else {
            (format!("*({c} *)TO_r = "), format!("sizeof({c})"))
        };
        let _ = write!(
            self.closures,
            "\nstatic void {run}(id TO_c, void *TO_r) {{\n    {keep}{call};\n}}\n"
        );
        self.declare_exit(name, format!("to_end({name})"), "is a task", pos)?;
        let held = u8::from(counted(&ret));
        let code = Self::owning(v, &Type::id());
        if let Some(scope) = self.f.scopes.last_mut() {
            scope.insert(name.to_owned(), (Type::Task(ret, work.throws), Ref::Strong));
        }
        Ok(format!(
            "{ind}struct TOWork *{name} = to_start({code}, {run}, {size}, {held});\n{}",
            self.flush(&ind)
        ))
    }

    /// `await e`: waits for the task that `e` names, or sends messages to
    /// actors.
    fn await_expr(&mut self, e: &Expr, pos: Pos) -> Result<Val> {
        let mut x = e;
        while let ExprKind::Paren(inner) = &x.kind {
            x = inner;
        }
        if let ExprKind::Ident(n) = &x.kind
            && let Some(Type::Task(t, throws)) = self.local(n)
        {
            if self.captured(n) {
                return Err(Diag::new(
                    pos,
                    format!(
                        "a closure cannot wait for the task `{n}`, whose scope may be left before: await it outside"
                    ),
                ));
            }
            if throws {
                self.mark_throwing(n, pos)?;
            }
            let c = t.c();
            let mut v = if *t == Type::Void {
                Val::new(format!("((void)to_await({n}))"), Type::Void)
            } else if counted(&t) {
                Val::owned(format!("to_retain(*(id *)to_await({n}))"), *t)
            } else {
                Val::new(format!("(*({c} *)to_await({n}))"), *t)
            };
            v.throws = throws;
            return Ok(v);
        }
        let before = (self.f.awaiting, self.f.awaited);
        self.f.awaiting = true;
        self.f.awaited = 0;
        let v = self.expr(e);
        let count = self.f.awaited;
        (self.f.awaiting, self.f.awaited) = before;
        let v = v?;
        if count == 0 {
            return Err(Diag::new(
                pos,
                "nothing here is waited for: `await` takes the name of a task, or a message to an actor",
            ));
        }
        Ok(v)
    }

    /// Checks the message `sel`, of type `sig`, that goes to the actor `class`
    /// from outside it: it is awaited, and what goes in and out can be shared.
    fn ask_actor(&mut self, class: &str, sel: &str, sig: &Sig, pos: Pos) -> Result<()> {
        if !self.f.awaiting {
            return Err(Diag::new(
                pos,
                format!(
                    "`{sel}` goes to the actor `{class}`, which may be busy: write `await` before it"
                ),
            ));
        }
        self.f.awaited += 1;
        self.crosses(class, sel, sig, true, pos)
    }

    /// An error if an argument, or the result, of `sel` could be changed by two
    /// threads at once.
    fn crosses(&self, class: &str, sel: &str, sig: &Sig, result: bool, pos: Pos) -> Result<()> {
        let given = sig.params.iter().map(|t| (t, "takes"));
        let given = given.chain(result.then_some((&sig.ret, "gives")));
        for (t, verb) in given {
            if !self.classes.shareable(t) {
                return Err(Diag::new(
                    pos,
                    format!(
                        "`{sel}` of the actor `{class}` {verb} a `{}`, which two threads could change at once: {SHAREABLE}",
                        t.name()
                    ),
                ));
            }
        }
        Ok(())
    }

    // ---- statements ----

    fn stmts(&mut self, stmts: &[Stmt], depth: usize) -> Result<String> {
        self.stmts_bound(stmts, depth, None)
    }

    /// Statements in a scope of their own which begins with `bind`, a
    /// strong local and its type, released when the scope is left.
    fn stmts_bound(
        &mut self,
        stmts: &[Stmt],
        depth: usize,
        bind: Option<(&str, Type)>,
    ) -> Result<String> {
        let mut scope = HashMap::new();
        let mut exits = Vec::new();
        let bind_name = bind.as_ref().map(|(name, _)| (*name).to_owned());
        if let Some((name, t)) = bind {
            scope.insert(name.to_owned(), (t, Ref::Strong));
            exits.push(Exit::Release(format!("to_release({name})")));
            self.f.strong = true;
        }
        self.f.scopes.push(scope);
        self.f.frames.push(Frame {
            kind: FrameKind::Block,
            exits,
            needs: bind_name.into_iter().collect(),
        });
        let mut out = String::new();
        for s in stmts {
            out.push_str(&self.stmt_line(s));
            match self.stmt(s, depth) {
                Ok(t) => out.push_str(&t),
                Err(e) => {
                    self.f.frames.pop();
                    self.f.scopes.pop();
                    return Err(e);
                }
            }
        }
        let frame = self.f.frames.pop().expect("pushed");
        if !matches!(
            stmts.last(),
            Some(Stmt::Return(..) | Stmt::Break | Stmt::Continue | Stmt::Goto(_) | Stmt::Throw(..))
        ) {
            let ind = "    ".repeat(depth);
            out.push_str(&self.f.emit_exits(&frame.exits, &ind));
        }
        self.f.scopes.pop();
        Ok(out)
    }

    /// The body of a loop or a `switch`.
    fn body(&mut self, s: &Stmt, depth: usize, kind: FrameKind) -> Result<String> {
        self.f.frames.push(Frame {
            kind,
            exits: Vec::new(),
            needs: Vec::new(),
        });
        let out = self.sub(s, depth);
        self.f.frames.pop();
        out
    }

    fn stmt(&mut self, s: &Stmt, depth: usize) -> Result<String> {
        if let Some(parts) = split_conditional_try(s)? {
            let mut out = String::new();
            for p in &parts {
                out.push_str(&self.stmt(p, depth)?);
            }
            return Ok(out);
        }
        let ind = "    ".repeat(depth);
        if let Stmt::Expr(Expr {
            kind: ExprKind::Try(kind, inner),
            pos,
        }) = s
        {
            let text = self.tried(*kind, inner, *pos, depth, true)?;
            return Ok(format!("{text}{}", self.flush(&ind)));
        }
        if let Some((kind, inner, pos)) = leading_try(s) {
            let text = self.tried(kind, inner, pos, depth, false)?;
            let rest = self.plain_stmt(s, depth);
            self.tried = None;
            return Ok(text + &rest?);
        }
        self.plain_stmt(s, depth)
    }

    /// A statement whose `try`, if it begins with one, is lowered.
    fn plain_stmt(&mut self, s: &Stmt, depth: usize) -> Result<String> {
        let ind = "    ".repeat(depth);
        Ok(match s {
            Stmt::Expr(e) => {
                let v = self.expr_stmt(e)?;
                let code = Self::discard(v);
                format!("{ind}{code};\n{}", self.flush(&ind))
            }
            Stmt::Decl(d) => {
                let text = self.var_decl(d, "")?;
                let after = self.after(&ind);
                format!("{ind}{text}\n{after}{}", self.flush(&ind))
            }
            Stmt::If(c, t, e) => {
                let c = self.cond(c, false)?;
                let mut out = format!("{ind}if ({c})\n{}", self.sub(t, depth)?);
                if let Some(e) = e {
                    let _ = write!(out, "{ind}else\n{}", self.sub(e, depth)?);
                }
                out
            }
            Stmt::While(c, b) => {
                let c = self.cond(c, false)?;
                format!(
                    "{ind}while ({c})\n{}",
                    self.body(b, depth, FrameKind::Loop)?
                )
            }
            Stmt::Do(b, c) => {
                let body = self.body(b, depth, FrameKind::Loop)?;
                format!("{ind}do\n{body}{ind}while ({});\n", self.cond(c, false)?)
            }
            Stmt::For(init, cond, step, body) => {
                self.for_stmt(init.as_deref(), cond.as_ref(), step.as_ref(), body, depth)?
            }
            Stmt::Switch(e, b) => {
                let e = self.cond(e, true)?;
                format!(
                    "{ind}switch ({e})\n{}",
                    self.body(b, depth, FrameKind::Switch)?
                )
            }
            Stmt::Case(e) => format!("{ind}case {}:\n", self.value(e)?.code),
            Stmt::Default => format!("{ind}default:\n"),
            Stmt::Break => self.break_stmt(&ind)?,
            Stmt::Branch(e, cases, pos) => self.branch(e, cases, *pos, depth)?,
            Stmt::Continue => self.continue_stmt(&ind)?,
            Stmt::Goto(l) => {
                if let Some(pos) = self.f.in_defer() {
                    return Err(Diag::new(pos, "the body of `defer` cannot use `goto`"));
                }
                self.f.goto = true;
                format!("{ind}goto {l};\n")
            }
            Stmt::Label(l, s) => {
                if let Some(pos) = self.f.in_defer() {
                    return Err(Diag::new(pos, "the body of `defer` cannot hold a label"));
                }
                format!("{l}:\n{}", self.stmt(s, depth)?)
            }
            Stmt::Defer(body, pos) => self.defer_stmt(body, *pos)?,
            Stmt::Async { name, work, pos } => self.async_stmt(name, work, *pos, depth)?,
            Stmt::Throw(e, pos) => self.throw_stmt(e, *pos, depth)?,
            Stmt::DoCatch(body, clauses, pos) => self.do_catch(body, clauses, *pos, depth)?,
            Stmt::Block(_) => self.sub(s, depth)?,
            Stmt::Empty => format!("{ind};\n"),
            Stmt::Guard(name, e, body, pos) => {
                let v = self.expr(e)?;
                if !v.ty.is_object() {
                    return Err(Diag::new(e.pos, "`guard let` binds an object"));
                }
                if !leaves(body) {
                    return Err(Diag::new(
                        *pos,
                        "the `else` of `guard` must leave the scope: end it with `return`, `break`, `continue`, `goto`, `abort()` or `exit()`",
                    ));
                }
                let t = v.ty.clone();
                let init = Self::owning(v, &t);
                let clears = self.flush(&ind);
                self.check_hides(name, *pos)?;
                if counted(&t) {
                    self.declare_held(name, Ref::Strong, *pos)?;
                }
                let els = self.stmts(body, depth + 1)?;
                if let Some(scope) = self.f.scopes.last_mut() {
                    scope.insert(name.clone(), (t.nonnull().clone(), Ref::Strong));
                }
                format!(
                    "{ind}{} {name} = {init};\n{clears}{ind}if (!{name})\n{ind}{{\n{els}{ind}}}\n",
                    t.c()
                )
            }
            Stmt::Return(e, pos) => self.return_stmt(e.as_ref(), *pos, depth)?,
        })
    }

    /// The C that takes an error where it goes from here: through the
    /// exits of the scopes it leaves, to the `catch` of the innermost
    /// `do`, or out of the function, which returns zero (ADR-0037).
    fn propagate(&mut self, ind: &str, pos: Pos) -> Result<String> {
        let mut target = None;
        for f in self.f.frames.iter().rev() {
            match f.kind {
                FrameKind::Defer(_) => {
                    return Err(Diag::new(
                        pos,
                        "an error cannot leave the body of `defer`: use `try?`, or catch it there with `do`/`catch`",
                    ));
                }
                FrameKind::Do(n) => {
                    target = Some(n);
                    break;
                }
                _ => {}
            }
        }
        let is_do = |k| matches!(k, FrameKind::Do(_));
        // The body of a `defer` may catch errors of its own, so this one is
        // out of the slot while it runs.
        let leave = if self.f.throws_past_defer() {
            let inner = format!("{ind}    ");
            let exits = self.f.leaving(&inner, is_do);
            format!(
                "{ind}{{\n{inner}id TO_thrown = to_caught();\n{exits}{inner}to_throw(TO_thrown);\n{ind}}}\n"
            )
        } else {
            self.f.leaving(ind, is_do)
        };
        match target {
            Some(n) => {
                self.f.caught.insert(n);
                let end = self.f.label_end();
                Ok(format!("{leave}{ind}goto TO_catch_{n}{end};\n"))
            }
            None if self.f.throws => {
                let zero = match &self.f.ret {
                    Some(Type::Void) | None => "",
                    Some(_) => " 0",
                };
                Ok(format!("{leave}{ind}return{zero};\n"))
            }
            None if self.f.kind == Some(MethodKind::Init) => Err(Diag::new(
                pos,
                "an initializer cannot throw yet (ADR-0037): catch the error here with `do`/`catch`",
            )),
            None => Err(Diag::new(
                pos,
                "this error is not caught: catch it with `do`/`catch`, or declare the function `throws`",
            )),
        }
    }

    /// The temporaries of the statement released, as statements, without
    /// forgetting them: the code that goes on still releases them.
    fn flush_kept(&self, ind: &str) -> String {
        let mut out = String::new();
        for i in &self.f.pending {
            let _ = writeln!(out, "{ind}to_release(TO_tmp_{i}), TO_tmp_{i} = 0;");
        }
        out
    }

    /// The `try` that begins a statement: its call, kept in a temporary,
    /// then the test of the error (ADR-0037). The statement then takes the
    /// result from [`Gen::tried`]; `discard` drops it, for `try e;`.
    fn tried(
        &mut self,
        kind: TryKind,
        inner: &Expr,
        pos: Pos,
        depth: usize,
        discard: bool,
    ) -> Result<String> {
        let ind = "    ".repeat(depth);
        let word = kind.keyword();
        self.f.in_try = true;
        self.f.try_calls = 0;
        let v = self.expr(inner);
        self.f.in_try = false;
        let v = v?;
        if self.f.try_calls == 0 {
            return Err(Diag::new(
                pos,
                format!("nothing in this `{word}` throws: remove `{word}`"),
            ));
        }
        if self.f.try_calls > 1 || !v.throws {
            return Err(Diag::new(
                pos,
                format!(
                    "only the outermost call of a `{word}` may throw: split it into two statements"
                ),
            ));
        }
        let mut out = String::new();
        let mut val = None;
        if discard || v.ty == Type::Void {
            let _ = writeln!(out, "{ind}{};", Self::discard(v));
        } else if counted(&v.ty) {
            let i = self.temp();
            let _ = writeln!(out, "{ind}TO_tmp_{i} = {};", v.code);
            val = Some(Val {
                code: format!("TO_tmp_{i}"),
                ..v
            });
        } else {
            let c = v.ty.c();
            if c.is_empty() {
                return Err(Diag::new(
                    inner.pos,
                    "the result of this call has a type that the compiler does not follow: cast it",
                ));
            }
            let i = self.f.vals.len();
            self.f.vals.push(c);
            let _ = writeln!(out, "{ind}TO_val_{i} = {};", v.code);
            val = Some(Val::new(format!("TO_val_{i}"), v.ty));
        }
        let inner_ind = format!("{ind}    ");
        match kind {
            TryKind::Plain => {
                let clears = self.flush_kept(&inner_ind);
                let jump = self.propagate(&inner_ind, pos)?;
                let _ = write!(out, "{ind}if (to_error)\n{ind}{{\n{clears}{jump}{ind}}}\n");
            }
            TryKind::Optional => {
                if let Some(v) = &mut val {
                    if !v.ty.is_object() {
                        return Err(Diag::new(
                            pos,
                            "`try?` gives nil on an error, so its call must give an object",
                        ));
                    }
                    v.ty = v.ty.clone().nullable();
                }
                let _ = write!(
                    out,
                    "{ind}if (to_error)\n{inner_ind}to_release(to_caught());\n"
                );
            }
            TryKind::Force => {
                let _ = write!(out, "{ind}if (to_error)\n{inner_ind}to_fatal_error();\n");
            }
        }
        if let Some(v) = &mut val {
            v.throws = false;
        }
        self.tried = val;
        Ok(out)
    }

    /// `throw e;`: the error goes into the runtime's slot, and then where
    /// an error goes (ADR-0037).
    fn throw_stmt(&mut self, e: &Expr, pos: Pos, depth: usize) -> Result<String> {
        let ind = "    ".repeat(depth);
        let v = self.expr(e)?;
        if v.ty.is_nullable() {
            return Err(Diag::new(
                e.pos,
                format!(
                    "this `{}` may be nil: bind it with `guard let` before throwing it",
                    v.ty.name()
                ),
            ));
        }
        if !self.is_error(&v.ty) {
            return Err(Diag::new(
                e.pos,
                format!(
                    "`throw` takes a `TOError` or an instance of a subclass, not a `{}`",
                    v.ty.name()
                ),
            ));
        }
        let t = v.ty.clone();
        let code = Self::owning(v, &t);
        let clears = self.flush(&ind);
        let jump = self.propagate(&ind, pos)?;
        Ok(format!("{ind}to_throw({code});\n{clears}{jump}"))
    }

    /// Whether values of type `t` are errors: of class `TOError` or a
    /// subclass.
    fn is_error(&self, t: &Type) -> bool {
        match t.nonnull() {
            Type::Obj(Some(c), _) => self.classes.chain(c).iter().any(|x| x.name == "TOError"),
            _ => false,
        }
    }

    /// `do { … } catch …`: an error in the body goes to `TO_catch_<n>`,
    /// where the clauses are tried in order; one that none catches goes on
    /// (ADR-0037).
    fn do_catch(
        &mut self,
        body: &[Stmt],
        clauses: &[Catch],
        pos: Pos,
        depth: usize,
    ) -> Result<String> {
        let ind = "    ".repeat(depth);
        let inner = format!("{ind}    ");
        let n = self.f.dos;
        self.f.dos += 1;
        self.f.frames.push(Frame {
            kind: FrameKind::Do(n),
            exits: Vec::new(),
            needs: Vec::new(),
        });
        let body_c = self.stmts(body, depth + 1);
        self.f.frames.pop();
        let body_c = body_c?;
        if !self.f.caught.contains(&n) {
            return Err(Diag::new(
                pos,
                "nothing in the body of this `do` throws, so its `catch` clauses never run: remove the `do`",
            ));
        }
        let end = self.f.label_end();
        let mut out = format!(
            "{ind}{{\n{body_c}{ind}}}\n{ind}goto TO_done_{n}{end};\nTO_catch_{n}{end}:\n{ind}{{\n{inner}id TO_err = to_caught();\n"
        );
        let mut all = false;
        for (i, c) in clauses.iter().enumerate() {
            if all {
                return Err(Diag::new(
                    c.pos,
                    "this `catch` is never reached: an earlier one catches every error",
                ));
            }
            let class = self.catch_class(c)?;
            all |= class.is_none();
            let kind_test = class
                .as_ref()
                .map(|info| format!("to_is_kind(TO_err, &{})", info.cls_symbol()));
            match (kind_test, i) {
                (Some(t), 0) => {
                    let _ = writeln!(out, "{inner}if ({t})");
                }
                (Some(t), _) => {
                    let _ = writeln!(out, "{inner}else if ({t})");
                }
                (None, 0) => {}
                (None, _) => {
                    let _ = writeln!(out, "{inner}else");
                }
            }
            let t = Type::of(class.as_ref().map_or("TOError", |info| info.name.as_str()));
            let deeper = format!("{inner}    ");
            if let Some(name) = &c.name {
                self.check_hides(name, c.pos)?;
            }
            let (head, bind) = match &c.name {
                Some(name) => (
                    format!("{deeper}{} {name} = TO_err;\n", t.c()),
                    Some((name.as_str(), t)),
                ),
                None => (format!("{deeper}to_release(TO_err);\n"), None),
            };
            let text = self.stmts_bound(&c.body, depth + 2, bind)?;
            let _ = write!(out, "{inner}{{\n{head}{text}{inner}}}\n");
        }
        if !all {
            let deeper = format!("{inner}    ");
            let jump = self.propagate(&deeper, pos)?;
            let _ = write!(
                out,
                "{inner}else\n{inner}{{\n{deeper}to_throw(TO_err);\n{jump}{inner}}}\n"
            );
        }
        let _ = write!(out, "{ind}}}\nTO_done_{n}{end}:\n{ind};\n");
        Ok(out)
    }

    /// The class that clause `c` takes, `None` for any error.
    fn catch_class(&self, c: &Catch) -> Result<Option<ClassInfo>> {
        let Some(name) = &c.class else {
            return Ok(None);
        };
        let Some(info) = self.classes.visible(name).cloned() else {
            return Err(Diag::new(c.pos, format!("unknown class `{name}`")));
        };
        if !self.is_error(&Type::of(name)) {
            return Err(Diag::new(
                c.pos,
                format!("`{name}` is not an error: a `catch` takes `TOError` or a subclass"),
            ));
        }
        Ok(Some(info))
    }

    /// `continue`, which releases the locals of the scopes it leaves.
    fn continue_stmt(&self, ind: &str) -> Result<String> {
        if let Some(pos) = self.leaves_defer(|k| k == FrameKind::Loop) {
            return Err(Diag::new(
                pos,
                "`continue` cannot leave the body of `defer`",
            ));
        }
        Ok(format!(
            "{}{ind}continue;\n",
            self.f.leaving(ind, |k| k == FrameKind::Loop)
        ))
    }

    /// The `defer` that a jump would leave: the first `defer` body met,
    /// from the innermost frame, before one that `stop` accepts.
    fn leaves_defer(&self, stop: impl Fn(FrameKind) -> bool) -> Option<Pos> {
        for f in self.f.frames.iter().rev() {
            if let FrameKind::Defer(pos) = f.kind {
                return Some(pos);
            }
            if stop(f.kind) {
                return None;
            }
        }
        None
    }

    /// `break`, which releases the locals of the scopes it leaves; it may
    /// not leave a case of `branch`.
    fn break_stmt(&self, ind: &str) -> Result<String> {
        let stop = |k: FrameKind| !matches!(k, FrameKind::Block | FrameKind::Do(_));
        if let Some(pos) = self.leaves_defer(stop) {
            return Err(Diag::new(pos, "`break` cannot leave the body of `defer`"));
        }
        if let Some(FrameKind::Branch(pos)) = self
            .f
            .frames
            .iter()
            .rev()
            .map(|f| f.kind)
            .find(|k| stop(*k))
        {
            return Err(Diag::new(
                pos,
                "each case of this `branch` ends by itself: remove its `break`",
            ));
        }
        Ok(format!("{}{ind}break;\n", self.f.leaving(ind, stop)))
    }

    /// The value of a case of `branch` on a `tribool` or a `trit`, or
    /// `None` if it is not one of the three.
    fn case_value(c: &Expr, tribool: bool) -> Option<i8> {
        match (&c.kind, tribool) {
            (ExprKind::Bool(b), true) => Some(if *b { 1 } else { -1 }),
            (ExprKind::Unknown, true) => Some(0),
            (ExprKind::Number(n), false) => match n.as_str() {
                "0" | "0t0" => Some(0),
                "1" | "0t1" => Some(1),
                "0tT" => Some(-1),
                _ => None,
            },
            (ExprKind::Unary("-", x), false) if matches!(&x.kind, ExprKind::Number(n) if n == "1") => {
                Some(-1)
            }
            _ => None,
        }
    }

    /// `branch (e) { case v: … }`: a `switch` on the value, which `tricc`
    /// lowers to one comparison and a `B3` (ADR-0035).
    fn branch(
        &mut self,
        e: &Expr,
        cases: &[(Expr, Vec<Stmt>)],
        pos: Pos,
        depth: usize,
    ) -> Result<String> {
        let ind = "    ".repeat(depth);
        let v = self.value(e)?;
        let tribool = match &v.ty {
            Type::Tribool => true,
            Type::C(c) if c == "__trit" => false,
            t => {
                return Err(Diag::new(
                    e.pos,
                    format!(
                        "`branch` chooses by a `trit` or a `tribool`, not a `{}`",
                        t.name()
                    ),
                ));
            }
        };
        let names = if tribool {
            ["false", "unknown", "true"]
        } else {
            ["-1", "0", "1"]
        };
        let mut seen: Vec<i8> = Vec::new();
        for (c, _) in cases {
            let Some(value) = Self::case_value(c, tribool) else {
                return Err(Diag::new(
                    c.pos,
                    format!(
                        "a case of a `{}` is {}, {} or {}",
                        v.ty.name(),
                        names[0],
                        names[1],
                        names[2]
                    ),
                ));
            };
            if seen.contains(&value) {
                return Err(Diag::new(
                    c.pos,
                    format!(
                        "case {} is repeated",
                        names[usize::try_from(value + 1).expect("in range")]
                    ),
                ));
            }
            seen.push(value);
        }
        let missing: Vec<&str> = (-1i8..=1)
            .filter(|x| !seen.contains(x))
            .map(|x| names[usize::try_from(x + 1).expect("in range")])
            .collect();
        if !missing.is_empty() {
            return Err(Diag::new(
                pos,
                format!(
                    "`branch` needs a case for each value: {} is missing",
                    missing.join(" and ")
                ),
            ));
        }
        let scrutinee = if self.f.pending.is_empty() {
            format!("(long)({})", v.code)
        } else {
            self.f.cond = true;
            let clears = self.flush_comma();
            format!("(TO_cond = (__tword)({}){clears}, TO_cond)", v.code)
        };
        let mut out = format!("{ind}switch ({scrutinee})\n{ind}{{\n");
        self.f.frames.push(Frame {
            kind: FrameKind::Branch(pos),
            exits: Vec::new(),
            needs: Vec::new(),
        });
        for ((_, body), value) in cases.iter().zip(&seen) {
            let text = self.stmts(body, depth + 2);
            let text = match text {
                Ok(t) => t,
                Err(e) => {
                    self.f.frames.pop();
                    return Err(e);
                }
            };
            let _ = write!(
                out,
                "{ind}case {value}:\n{ind}    {{\n{text}{ind}    }}\n{ind}    break;\n"
            );
        }
        self.f.frames.pop();
        let _ = writeln!(out, "{ind}}}");
        Ok(out)
    }

    /// `for`. A first clause that declares objects, or that needs
    /// temporaries, goes before the loop, in a block of its own.
    fn for_stmt(
        &mut self,
        init: Option<&Stmt>,
        cond: Option<&Expr>,
        step: Option<&Expr>,
        body: &Stmt,
        depth: usize,
    ) -> Result<String> {
        let ind = "    ".repeat(depth);
        let inner = "    ".repeat(depth + 1);
        self.f.scopes.push(HashMap::new());
        self.f.frames.push(Frame {
            kind: FrameKind::Block,
            exits: Vec::new(),
            needs: Vec::new(),
        });
        let init = match init {
            None => String::new(),
            Some(Stmt::Decl(d)) => {
                let t = self.var_decl(d, "")?;
                t[..t.len() - 1].to_owned()
            }
            Some(Stmt::Expr(e)) => {
                let v = self.expr_stmt(e)?;
                Self::discard(v)
            }
            Some(_) => unreachable!("the parser makes a declaration or an expression"),
        };
        let init_clears = self.after(&inner) + &self.flush(&inner);
        let exits = self.f.frames.last().expect("pushed").exits.clone();
        let wrapped = !init_clears.is_empty() || !exits.is_empty();
        let cond = cond.map(|c| self.cond(c, false)).transpose()?;
        let step = match step {
            None => String::new(),
            Some(s) => {
                let v = self.expr_stmt(s)?;
                let code = Self::discard(v);
                let clears = self.flush_comma();
                if clears.is_empty() {
                    code
                } else {
                    format!("({code}{clears})")
                }
            }
        };
        let body = self.body(
            body,
            if wrapped { depth + 1 } else { depth },
            FrameKind::Loop,
        )?;
        self.f.frames.pop();
        self.f.scopes.pop();
        let cond = cond.unwrap_or_default();
        if !wrapped {
            return Ok(format!("{ind}for ({init}; {cond}; {step})\n{body}"));
        }
        let mut out =
            format!("{ind}{{\n{inner}{init};\n{init_clears}{inner}for (; {cond}; {step})\n{body}");
        out.push_str(&self.f.emit_exits(&exits, &inner));
        let _ = writeln!(out, "{ind}}}");
        Ok(out)
    }

    /// `return`: it releases the temporaries and every strong local first,
    /// keeping the result in `TO_ret` meanwhile.
    fn return_stmt(&mut self, e: Option<&Expr>, pos: Pos, depth: usize) -> Result<String> {
        if let Some(pos) = self.f.in_defer() {
            return Err(Diag::new(pos, "`return` cannot leave the body of `defer`"));
        }
        let ind = "    ".repeat(depth);
        let init = self.f.kind == Some(MethodKind::Init);
        let leave = self.f.leaving(&ind, |_| false);
        Ok(match e {
            _ if self.f.dealloc && e.is_none() => format!("{leave}{ind}goto TO_dealloc_end;\n"),
            None if init => format!("{leave}{ind}return (id)self;\n"),
            Some(_) if init || self.f.dealloc => {
                return Err(Diag::new(pos, "this method returns no value"));
            }
            None => format!("{leave}{ind}return;\n"),
            Some(e) => {
                let v = self.expr(e)?;
                if let Some(r) = &self.f.ret
                    && let Some(why) = self.classes.mismatch(r, &v.ty)
                {
                    return Err(Diag::new(e.pos, why));
                }
                let ret = self.f.ret.clone().unwrap_or(Type::Void);
                let code = if counted(&ret) {
                    Self::owning(v, &ret)
                } else {
                    let v = self.hold(v);
                    Self::convert(&ret, v).code
                };
                let inner = format!("{ind}    ");
                let clears = self.flush(&inner);
                if clears.is_empty() && leave.is_empty() {
                    format!("{ind}return {code};\n")
                } else {
                    self.f.ret_var = Some(ret.c());
                    let leave = self.f.leaving(&inner, |_| false);
                    format!(
                        "{ind}{{\n{inner}TO_ret = {code};\n{clears}{leave}{inner}return TO_ret;\n{ind}}}\n"
                    )
                }
            }
        })
    }

    /// A statement nested in another, as a block.
    fn sub(&mut self, s: &Stmt, depth: usize) -> Result<String> {
        let ind = "    ".repeat(depth);
        match s {
            Stmt::Block(b) => Ok(format!("{ind}{{\n{}{ind}}}\n", self.stmts(b, depth + 1)?)),
            s => {
                let line = self.stmt_line(s);
                let inner = self.stmt(s, depth + 1)?;
                Ok(format!("{ind}{{\n{line}{inner}{ind}}}\n"))
            }
        }
    }

    /// An expression used as a statement: a property assignment sends the
    /// setter here.
    fn expr_stmt(&mut self, e: &Expr) -> Result<Val> {
        if let ExprKind::Binary("=", lhs, rhs) = &e.kind
            && let ExprKind::Dot(recv, name) = &lhs.kind
            && self.is_receiver(recv)?
        {
            let sel = format!("set{}:", capitalized(name));
            return self.send(recv, &sel, &[(**rhs).clone()], e.pos);
        }
        self.expr(e)
    }

    fn var_decl(&mut self, d: &VarDecl, ind: &str) -> Result<String> {
        let base = self.classes.resolve(&d.ty)?;
        let local = !self.f.scopes.is_empty();
        let r = d.reference;
        let mut parts = Vec::new();
        for v in &d.vars {
            let t = declared_type(&base, v)?;
            check_reference(r, &t, &v.name, v.pos)?;
            self.check_hides(&v.name, v.pos)?;
            if r != Ref::Strong && !local {
                return Err(Diag::new(
                    v.pos,
                    format!(
                        "`{}` is `{}`: only local variables and properties can be",
                        v.name,
                        r.keyword().trim()
                    ),
                ));
            }
            // A pointer or an array of objects is left to the program.
            let held = local && counted(&t) && v.stars == 0 && v.dims.is_empty();
            let strong = held && r == Ref::Strong;
            let weak = held && r == Ref::Weak;
            let mut text = format!("{}{}", "*".repeat(v.stars), v.name);
            for dim in &v.dims {
                match dim {
                    Some(e) => {
                        let _ = write!(text, "[{}]", self.value(e)?.code);
                    }
                    None => text.push_str("[]"),
                }
            }
            match &v.init {
                Some(Init::Expr(e)) => {
                    let val = self.expr(e)?;
                    // A global is set before the program runs, as in C,
                    // so only a constant may be stored in it.
                    if !local && counted(&t) && !matches!(e.kind, ExprKind::Nil | ExprKind::Str(_))
                    {
                        return Err(Diag::new(
                            e.pos,
                            format!(
                                "a global object starts as `nil` or a string literal: set `{}` in a function",
                                v.name
                            ),
                        ));
                    }
                    if let Some(why) = self.classes.mismatch(&t, &val.ty) {
                        return Err(Diag::new(e.pos, why));
                    }
                    let val = Self::convert(&t, val);
                    let code = if strong {
                        Self::owning(val, &t)
                    } else if weak {
                        // A weak variable is registered once it exists.
                        let val = self.hold(val);
                        self.f
                            .after
                            .push(format!("to_weak_store(&{}, {})", v.name, val.code));
                        "0".to_owned()
                    } else {
                        self.hold(val).code
                    };
                    let _ = write!(text, " = {code}");
                }
                Some(init) => {
                    let _ = write!(text, " = {}", self.init(init)?);
                }
                None if t.is_object() && !t.is_nullable() => {
                    return Err(Diag::new(
                        v.pos,
                        format!(
                            "`{}` cannot hold nil, so it needs a value; or declare it `{}?`",
                            v.name,
                            t.name()
                        ),
                    ));
                }
                None if strong || weak => text.push_str(" = 0"),
                None => {}
            }
            if held {
                self.declare_held(&v.name, r, v.pos)?;
            }
            parts.push(text);
            if let Some(scope) = self.f.scopes.last_mut() {
                scope.insert(v.name.clone(), (t, d.reference));
            }
        }
        Ok(format!("{ind}{} {};", base.c(), parts.join(", ")))
    }

    fn init(&mut self, i: &Init) -> Result<String> {
        match i {
            Init::Expr(e) => Ok(self.value(e)?.code),
            Init::List(l) => {
                let mut parts = Vec::new();
                for i in l {
                    parts.push(self.init(i)?);
                }
                Ok(format!("{{{}}}", parts.join(", ")))
            }
        }
    }

    // ---- expressions ----

    fn local(&self, name: &str) -> Option<Type> {
        self.f
            .scopes
            .iter()
            .rev()
            .find_map(|s| s.get(name))
            .map(|(t, _)| t.clone())
    }

    /// How the local `name` holds its object.
    fn local_ref(&self, name: &str) -> Ref {
        self.f
            .scopes
            .iter()
            .rev()
            .find_map(|s| s.get(name))
            .map_or(Ref::Strong, |(_, r)| *r)
    }

    /// The instance variable `name` of the current class or a superclass, as
    /// a C path from `self`.
    fn ivar(&self, name: &str) -> Option<(String, Type, Ref)> {
        if self.f.weak_self || self.outside_actor() {
            return None;
        }
        self.ivar_of_class(name)
    }

    /// Whether `self` is an actor that others may use now: in an `async`
    /// closure of one of its methods (ADR-0115).
    fn outside_actor(&self) -> bool {
        self.f.apart
            && self
                .f
                .class
                .as_deref()
                .is_some_and(|c| self.classes.is_actor(c))
    }

    /// As [`Gen::ivar`], even in a closure whose `self` is weak.
    fn ivar_of_class(&self, name: &str) -> Option<(String, Type, Ref)> {
        if matches!(self.f.kind, None | Some(MethodKind::Class)) {
            return None;
        }
        let class = self.f.class.as_deref()?;
        for c in self.classes.chain(class) {
            // Another module's instance variables are not named here.
            if c.module != self.module {
                continue;
            }
            if let Some(v) = c.ivars.iter().find(|v| v.name == name) {
                self.f.used.borrow_mut().insert("self".to_owned());
                return Some((ivar_path(c, name), v.ty.clone(), v.reference));
            }
        }
        None
    }

    /// The local variable or instance variable `name`: its C, its type and
    /// how it holds its object.
    fn place(&self, name: &str) -> Option<(String, Type, Ref)> {
        if let Some(t) = self.local(name) {
            let place = if self.captured(name) {
                self.f.used.borrow_mut().insert(name.to_owned());
                format!("TO_e->{name}")
            } else {
                name.to_owned()
            };
            return Some((place, t, self.local_ref(name)));
        }
        self.ivar(name)
    }

    /// Whether `name` is a class here, not hidden by a variable.
    fn class_named(&self, name: &str) -> Option<ClassInfo> {
        if self.local(name).is_some() || self.globals.contains_key(name) {
            return None;
        }
        self.classes.visible(name).cloned()
    }

    /// Whether `e` is something messages are sent to. Finding its type
    /// lowers it, so what that records is undone.
    fn is_receiver(&mut self, e: &Expr) -> Result<bool> {
        Ok(match &e.kind {
            ExprKind::SelfRef | ExprKind::Super => true,
            ExprKind::Ident(n) if self.class_named(n).is_some() => true,
            _ => {
                let (strings, selectors) = (self.strings.len(), self.selectors.clone());
                let mentions = self.mentions.clone();
                let closures = (self.closures.len(), self.closure_count);
                let f = self.f.clone();
                let object = self.expr(e)?.ty.is_object();
                self.strings.truncate(strings);
                self.selectors = selectors;
                self.mentions = mentions;
                self.closures.truncate(closures.0);
                self.closure_count = closures.1;
                self.f = f;
                object
            }
        })
    }

    /// Whether `name` is a parameter of the function, not hidden by a local.
    fn is_param(&self, name: &str) -> bool {
        self.f
            .scopes
            .iter()
            .rposition(|s| s.contains_key(name))
            .is_some_and(|i| i == usize::from(self.f.closure))
    }

    /// Whether `name` is a variable that the closure being lowered
    /// captures (ADR-0052).
    fn captured(&self, name: &str) -> bool {
        self.f.closure
            && self
                .f
                .scopes
                .iter()
                .rposition(|s| s.contains_key(name))
                .is_some_and(|i| i == 0)
    }

    /// An error if `e`, which is to be changed or have its address taken,
    /// is a captured variable or a member of one: the closure holds a copy
    /// (ADR-0052).
    fn check_captured(&self, e: &Expr) -> Result<()> {
        match &e.kind {
            ExprKind::Ident(n)
                if (self.f.kind != Some(MethodKind::Init) || self.f.closure)
                    && self.local(n).is_none()
                    && self.ivar(n).is_some()
                    && self.f.class.as_deref().is_some_and(|c| {
                        self.classes
                            .chain(c)
                            .iter()
                            .any(|c| c.sharing == Sharing::Frozen)
                    }) =>
            {
                Err(Diag::new(
                    e.pos,
                    format!(
                        "`{n}` belongs to a frozen class, so only an initializer sets it (ADR-0115)"
                    ),
                ))
            }
            ExprKind::Ident(n) if self.captured(n) => Err(Diag::new(
                e.pos,
                format!(
                    "`{n}` is captured by value, so the closure cannot change it: copy it into a local variable"
                ),
            )),
            ExprKind::Paren(x) | ExprKind::Dot(x, _) => self.check_captured(x),
            _ => Ok(()),
        }
    }

    /// A closure literal (ADR-0052). Its body is a C function whose first
    /// parameter is the closure; what it captures follows the
    /// `struct TOClosure` of the object. One that captures nothing is a
    /// static object.
    fn closure(&mut self, c: &Closure) -> Result<Val> {
        if self.f.scopes.is_empty() {
            return Err(Diag::new(
                c.pos,
                "a closure is written inside a function or a method",
            ));
        }
        let n = self.closure_count;
        self.closure_count += 1;
        let name = format!("TO_cl_{}_{n}", self.module);
        let visible = self.capturable(c)?;
        let mut weak_self = self.f.weak_self;
        if c.weak.iter().any(|w| w == "self") {
            if !matches!(self.f.kind, Some(MethodKind::Instance | MethodKind::Init)) {
                return Err(Diag::new(
                    c.pos,
                    "`[weak self]` is for the closures of instance methods",
                ));
            }
            weak_self = true;
        }

        let inner = FnCtx {
            class: self.f.class.clone(),
            // `return` acts as in a function, even inside an initializer.
            kind: self.f.kind.map(|k| match k {
                MethodKind::Init => MethodKind::Instance,
                k => k,
            }),
            scopes: vec![visible.clone(), HashMap::new()],
            closure: true,
            weak_self,
            apart: self.f.apart || c.apart,
            throws: c.throws,
            ..FnCtx::default()
        };
        let outer = std::mem::replace(&mut self.f, inner);
        let tried = self.tried.take();
        let lowered = self.closure_body(c);
        self.tried = tried;
        let inner = std::mem::replace(&mut self.f, outer);
        let (params, ret, body) = lowered?;

        let mut used = inner.used.take();
        used.extend(c.weak.iter().cloned());
        if used.contains("self") && !weak_self && self.f.dealloc {
            return Err(Diag::new(
                c.pos,
                "a closure in `dealloc` cannot capture `self`, which is being freed",
            ));
        }
        let captures = self.captures(used, &visible, weak_self, c.pos)?;
        if c.apart {
            self.check_shared(&captures, c.pos)?;
        }
        let mut actuals = Vec::new();
        for x in &captures {
            let kind = if x.name == "self" {
                ExprKind::SelfRef
            } else {
                ExprKind::Ident(x.name.clone())
            };
            actuals.push(self.value(&Expr { kind, pos: c.pos })?.code);
        }

        let list: Vec<String> = std::iter::once("id TO_c".to_owned())
            .chain(
                params
                    .iter()
                    .zip(&c.params)
                    .map(|(t, p)| format!("{} {}", t.c(), p.name)),
            )
            .collect();
        let function = format!(
            "\n{}static {} {name}_fn({}) {{\n{}{}{body}}}\n",
            self.line(c.pos),
            ret.c(),
            list.join(", "),
            closure_head(&name, &captures),
            inner.head(),
        );
        let ty = Type::Closure(params, Box::new(ret), c.apart);
        if captures.is_empty() {
            let _ = writeln!(
                self.closures,
                "{function}\nstatic struct TOClosure {name} = {{{{&TO_cls_Foundation_TOClosure, -0t1}}, (void *){name}_fn, NULL}};"
            );
            return Ok(Val::new(format!("((id)&{name})"), ty));
        }
        let (layout, maker) = closure_object(&name, &captures);
        let _ = write!(self.closures, "{layout}{function}{maker}");
        Ok(Val::owned(
            format!("{name}_new({})", actuals.join(", ")),
            ty,
        ))
    }

    /// An error if an `async` closure captures what two threads cannot have at
    /// once (ADR-0115).
    fn check_shared(&self, captures: &[Capture], pos: Pos) -> Result<()> {
        for x in captures {
            let t = if x.name == "self" && self.f.kind != Some(MethodKind::Class) {
                Type::of(self.f.class.as_deref().unwrap_or(ROOT))
            } else {
                x.ty.clone()
            };
            if !self.classes.shareable(&t) {
                return Err(Diag::new(
                    pos,
                    format!(
                        "`{}` is a `{}`, which this task and the code around it could change at once: {SHAREABLE}",
                        x.name,
                        t.name()
                    ),
                ));
            }
        }
        Ok(())
    }

    /// The captures of a closure that uses the names `used`, of the
    /// variables `visible` where it is written.
    fn captures(
        &self,
        used: BTreeSet<String>,
        visible: &HashMap<String, (Type, Ref)>,
        weak_self: bool,
        pos: Pos,
    ) -> Result<Vec<Capture>> {
        let mut captures = Vec::new();
        for x in used {
            let (ty, reference) = if x == "self" {
                let class = self.f.kind == Some(MethodKind::Class);
                (
                    if class { Type::Class } else { Type::id() },
                    if weak_self { Ref::Weak } else { Ref::Strong },
                )
            } else {
                visible[&x].clone()
            };
            let Some(c_type) = capture_type(&ty) else {
                return Err(Diag::new(
                    pos,
                    format!(
                        "the compiler does not follow the type of `{x}`, so a closure cannot capture it"
                    ),
                ));
            };
            captures.push(Capture {
                name: x,
                ty,
                reference,
                c_type,
            });
        }
        Ok(captures)
    }

    /// The local variables that closure `c` may capture. One that is
    /// already weak, or is in the closure's list, is captured weakly.
    fn capturable(&self, c: &Closure) -> Result<HashMap<String, (Type, Ref)>> {
        let mut visible = HashMap::new();
        for scope in &self.f.scopes {
            visible.extend(scope.iter().map(|(n, v)| (n.clone(), v.clone())));
        }
        for w in c.weak.iter().filter(|w| *w != "self") {
            match visible.get_mut(w) {
                Some((t, r)) if counted(t) => {
                    *t = t.clone().nullable();
                    *r = Ref::Weak;
                }
                Some(_) => {
                    return Err(Diag::new(
                        c.pos,
                        format!("`{w}` is not an object, so it cannot be captured `weak`"),
                    ));
                }
                None => {
                    return Err(Diag::new(
                        c.pos,
                        format!("the capture list names `{w}`, which is not a local variable here"),
                    ));
                }
            }
        }
        Ok(visible)
    }

    /// The parameters, the result and the C body of closure `c`, whose
    /// context is in place.
    fn closure_body(&mut self, c: &Closure) -> Result<(Vec<Type>, Type, String)> {
        let ret = c
            .ret
            .as_ref()
            .map_or(Ok(Type::Void), |t| self.classes.resolve(t))?;
        self.params(&c.params)?;
        let mut params = Vec::new();
        for p in &c.params {
            params.push(self.classes.resolve(&p.ty)?);
        }
        self.f.ret = Some(ret.clone());
        let body = self.stmts(&c.body, 1)?;
        self.check_goto(c.pos)?;
        Ok((params, ret, body))
    }

    /// Calls the closure `v` with `args` (ADR-0052).
    fn call_closure(&mut self, v: Val, args: &[Expr], pos: Pos) -> Result<Val> {
        if v.ty.is_nullable() {
            return Err(Diag::new(
                pos,
                format!(
                    "this `{}` may be nil: bind it with `guard let` before calling it",
                    v.ty.name()
                ),
            ));
        }
        let Type::Closure(params, ret, _) = v.ty.clone() else {
            unreachable!("the caller checked the type");
        };
        if args.len() != params.len() {
            return Err(Diag::new(
                pos,
                format!(
                    "this closure takes {} arguments, but {} are given",
                    params.len(),
                    args.len()
                ),
            ));
        }
        // The closure is named twice, so it is evaluated once before.
        let plain = v
            .code
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_->".contains(c));
        let (first, f) = if plain {
            (String::new(), v.code)
        } else {
            let i = self.temp();
            if v.owned {
                self.f.pending.push(i);
            }
            (format!("TO_tmp_{i} = {}, ", v.code), format!("TO_tmp_{i}"))
        };
        let mut types = vec!["id".to_owned()];
        let mut parts = vec![f.clone()];
        for (a, p) in args.iter().zip(&params) {
            let v = self.value(a)?;
            if let Some(why) = self.classes.mismatch(p, &v.ty) {
                return Err(Diag::new(a.pos, why));
            }
            types.push(p.c());
            parts.push(Self::convert(p, v).code);
        }
        let code = format!(
            "({first}(({} (*)({}))((struct TOClosure *){f})->fn)({}))",
            ret.c(),
            types.join(", "),
            parts.join(", ")
        );
        Ok(if counted(&ret) {
            Val::owned(code, *ret)
        } else {
            Val::new(code, *ret)
        })
    }

    #[expect(
        clippy::too_many_lines,
        reason = "a flat dispatch over the kinds of expression"
    )]
    fn expr(&mut self, e: &Expr) -> Result<Val> {
        Ok(match &e.kind {
            ExprKind::Ident(n) => {
                if let Some((place, t, r)) = self.place(n) {
                    if let Type::Task(..) = t {
                        return Err(Diag::new(
                            e.pos,
                            format!("`{n}` is a task: `await {n}` gives its result (ADR-0115)"),
                        ));
                    }
                    // A read of a weak reference retains what it finds.
                    if r == Ref::Weak {
                        Val::owned(format!("to_weak_load(&{place})"), t)
                    } else {
                        Val::new(place, t)
                    }
                } else if self.f.weak_self && self.ivar_of_class(n).is_some() {
                    return Err(Diag::new(
                        e.pos,
                        format!(
                            "`{n}` is an instance variable of `self`, which is weak here: bind it with `guard let me = self`, and use a property of `me`"
                        ),
                    ));
                } else if self.outside_actor() && self.ivar_of_class(n).is_some() {
                    return Err(Diag::new(
                        e.pos,
                        format!(
                            "`{n}` belongs to the actor, and this closure runs outside it: send `self` a message, with `await`"
                        ),
                    ));
                } else if self.f.apart
                    && !self.funcs.contains_key(n)
                    && let Some(t) = self.globals.get(n)
                    && !matches!(t, Type::C(c) if c.starts_with("const ") && !c.contains('*'))
                {
                    return Err(Diag::new(
                        e.pos,
                        format!(
                            "`{n}` is a variable of the module, which this task and other code could change at once: copy it into a local variable before"
                        ),
                    ));
                } else if let Some(t) = self.globals.get(n) {
                    let code = self.symbols.get(n).unwrap_or(n);
                    Val::new(code.clone(), t.clone())
                } else if let Some(c) = self.class_named(n) {
                    Val::new(format!("((id)&{})", c.cls_symbol()), Type::Class)
                } else {
                    Val::new(n.clone(), unknown())
                }
            }
            ExprKind::Number(s) => {
                let ty = real_literal(s).map_or_else(unknown, |c| Type::C(c.into()));
                Val::new(s.clone(), ty)
            }
            ExprKind::Str(s) => {
                let i = self.strings.len();
                self.strings.push(s.clone());
                Val::new(
                    format!("((id)&TO_str_{}_{i})", self.module),
                    Type::of("TOString"),
                )
            }
            ExprKind::CStr(s) => Val::new(s.clone(), Type::C("const char *".into())),
            ExprKind::Nil => Val::new("((id)0)", Type::id().nullable()),
            ExprKind::Bool(b) => Val::new(if *b { "1" } else { "0" }, Type::C("_Bool".into())),
            ExprKind::Unknown => Val::new("0", Type::Tribool),
            ExprKind::Boxed(x) => {
                if matches!(&x.kind, ExprKind::Number(n) if real_literal(n).is_some()) {
                    return Err(Diag::new(x.pos, "a `TONumber` holds an integer"));
                }
                let class = self.foundation_class("TONumber", e.pos)?;
                self.create(&class, "initWithLong:", std::slice::from_ref(&**x), e.pos)?
            }
            ExprKind::ArrayLit(items) => {
                self.foundation_class("TOArray", e.pos)?;
                let mut parts = vec![items.len().to_string()];
                let mut types = Vec::new();
                for x in items {
                    let (code, ty) = self.element(x)?;
                    parts.push(code);
                    types.push(ty);
                }
                let args = if items.is_empty() {
                    Vec::new()
                } else {
                    vec![common(&types)]
                };
                Val::owned(
                    format!("to_array_literal({})", parts.join(", ")),
                    Type::Obj(Some("TOArray".into()), args),
                )
            }
            ExprKind::DictLit(pairs) => {
                self.foundation_class("TODictionary", e.pos)?;
                let mut parts = vec![pairs.len().to_string()];
                let (mut keys, mut values) = (Vec::new(), Vec::new());
                for (k, v) in pairs {
                    let (code, ty) = self.element(k)?;
                    parts.push(code);
                    keys.push(ty);
                    let (code, ty) = self.element(v)?;
                    parts.push(code);
                    values.push(ty);
                }
                let args = if pairs.is_empty() {
                    Vec::new()
                } else {
                    vec![common(&keys), common(&values)]
                };
                Val::owned(
                    format!("to_dictionary_literal({})", parts.join(", ")),
                    Type::Obj(Some("TODictionary".into()), args),
                )
            }
            ExprKind::Unary("~~~", x) => {
                let v = self.value(x)?;
                let v = Self::kleene(v, "~~~", x.pos)?;
                Val::new(format!("((__trit)-({}))", v.code), Type::Tribool)
            }
            ExprKind::SelfRef => match (&self.f.kind, &self.f.class) {
                (Some(MethodKind::Class), Some(_)) => {
                    self.f.used.borrow_mut().insert("self".to_owned());
                    Val::new("((id)self)", Type::Class)
                }
                (Some(_), Some(c)) => {
                    self.f.used.borrow_mut().insert("self".to_owned());
                    // Inside a generic class, `self` has its parameters as
                    // arguments (ADR-0035).
                    let params = self.classes.get(c).map(|i| i.params.clone());
                    let args = params
                        .unwrap_or_default()
                        .into_iter()
                        .map(Type::Param)
                        .collect();
                    let t = Type::Obj(Some(c.clone()), args);
                    if self.f.weak_self {
                        Val::owned("to_weak_load(&TO_e->self)", t.nullable())
                    } else {
                        Val::new("((id)self)", t)
                    }
                }
                _ => return Err(Diag::new(e.pos, "`self` outside a method")),
            },
            ExprKind::Super => {
                return Err(Diag::new(e.pos, "`super` can only receive a message"));
            }
            ExprKind::Paren(x) => {
                let v = self.expr(x)?;
                Val {
                    code: format!("({})", v.code),
                    ..v
                }
            }
            ExprKind::Closure(c) => self.closure(c)?,
            ExprKind::Unary(op, x) => {
                if ["++", "--", "&"].contains(op) {
                    self.check_captured(x)?;
                }
                let v = self.value(x)?;
                let t = match *op {
                    "!" => Type::C("_Bool".into()),
                    "-" | "+" | "~" | "++" | "--" => v.ty,
                    "*" => pointee(&v.ty),
                    _ => unknown(),
                };
                Val::new(format!("{op}({})", v.code), t)
            }
            ExprKind::Postfix(op, x) => {
                self.check_captured(x)?;
                let v = self.value(x)?;
                Val::new(format!("{}{op}", v.code), v.ty)
            }
            ExprKind::Binary(op, a, b) => self.binary(e, op, a, b)?,
            ExprKind::Cond(cond, yes, no) => {
                let c = self.value(cond)?;
                let a = self.value(yes)?;
                let b = self.value(no)?;
                let ty = if let Some(real) = common_real(&[a.ty.c(), b.ty.c()]) {
                    Type::C(real.into())
                } else if b.ty.is_nullable() {
                    a.ty.nullable()
                } else {
                    a.ty
                };
                Val::new(format!("({} ? {} : {})", c.code, a.code, b.code), ty)
            }
            ExprKind::Coalesce(a, b) => {
                if self.f.scopes.is_empty() {
                    return Err(Diag::new(
                        e.pos,
                        "`??` is used inside functions and methods only",
                    ));
                }
                let va = self.expr(a)?;
                if !va.ty.is_object() {
                    return Err(Diag::new(a.pos, "the left side of `??` is an object"));
                }
                let i = self.temp();
                // An owned left side stays in the temporary until the end
                // of the statement.
                if va.owned {
                    self.f.pending.push(i);
                }
                let vb = self.value(b)?;
                Val::new(
                    format!(
                        "((TO_tmp_{i} = {}) ? TO_tmp_{i} : (id)({}))",
                        va.code, vb.code
                    ),
                    vb.ty,
                )
            }
            ExprKind::Interp(parts) => self.interpolation(parts)?,
            ExprKind::Await(x) => self.await_expr(x, e.pos)?,
            ExprKind::Try(kind, _) => match self.tried.take() {
                Some(v) => v,
                None => {
                    return Err(Diag::new(
                        e.pos,
                        format!(
                            "`{}` must begin a statement: `try e;`, `T x = try e;`, `x = try e;`, `return try e;` or `guard let x = try e` (ADR-0037)",
                            kind.keyword()
                        ),
                    ));
                }
            },
            ExprKind::Selector(sel) => Val::new(self.sel(sel), Type::C("SEL".into())),
            ExprKind::OptDot(x, name) => {
                self.optional_send = true;
                self.send(x, name, &[], e.pos)?
            }
            ExprKind::Cast(ty, x) => {
                let t = self.classes.resolve(ty)?;
                let v = self.expr(x)?;
                // A cast to an object type keeps the value's ownership.
                let v = if counted(&t) { v } else { self.hold(v) };
                Val {
                    code: format!("(({}){})", t.c(), v.code),
                    ty: t,
                    owned: v.owned,
                    throws: false,
                }
            }
            ExprKind::SizeofTy(ty) => {
                let t = self.classes.resolve(ty)?;
                Val::new(format!("sizeof({})", t.c()), Type::C("size_t".into()))
            }
            ExprKind::SizeofExpr(x) => {
                let s = self.value(x)?.code;
                Val::new(format!("sizeof({s})"), Type::C("size_t".into()))
            }
            ExprKind::Index(a, i) => {
                let va = self.value(a)?;
                let si = self.value(i)?.code;
                Val::new(format!("{}[{si}]", va.code), pointee(&va.ty))
            }
            ExprKind::Arrow(x, name) => {
                let s = self.value(x)?.code;
                Val::new(format!("{s}->{name}"), unknown())
            }
            ExprKind::Dot(x, name) => {
                if self.is_receiver(x)? {
                    self.send(x, name, &[], e.pos)?
                } else {
                    let s = self.value(x)?.code;
                    Val::new(format!("{s}.{name}"), unknown())
                }
            }
            ExprKind::Message(recv, parts) => {
                let mut sel = String::new();
                let mut args = Vec::new();
                for (word, arg) in parts {
                    sel.push_str(word);
                    if let Some(a) = arg {
                        sel.push(':');
                        args.push(a.clone());
                    }
                }
                self.bracket = true;
                self.send(recv, &sel, &args, e.pos)?
            }
            ExprKind::Call(f, args) => self.call(f, args, e.pos)?,
        })
    }

    /// The Foundation's class `name`, for a literal.
    fn foundation_class(&self, name: &str, pos: Pos) -> Result<ClassInfo> {
        self.classes.get(name).cloned().ok_or_else(|| {
            Diag::new(
                pos,
                format!("this literal makes a `{name}`, which the Foundation module declares"),
            )
        })
    }

    /// An element, key or value of a collection literal: an object that is
    /// not nil, borrowed, since the collection retains it.
    fn element(&mut self, x: &Expr) -> Result<(String, Type)> {
        let v = self.value(x)?;
        if !v.ty.is_object() {
            return Err(Diag::new(
                x.pos,
                format!(
                    "a collection holds objects, not a `{}`: box a number with `#`",
                    v.ty.name()
                ),
            ));
        }
        if let Some(why) = self.classes.mismatch(&Type::id(), &v.ty) {
            return Err(Diag::new(x.pos, why));
        }
        Ok((v.code, v.ty))
    }

    /// `v` converted to `target`: a `bool` becomes a `tribool`, `true` 1
    /// and `false` −1 (ADR-0030).
    fn convert(target: &Type, v: Val) -> Val {
        if *target != Type::Tribool || v.ty != Type::C("_Bool".into()) {
            return v;
        }
        let code = match v.code.as_str() {
            "1" => "1".to_owned(),
            "0" => "-1".to_owned(),
            c => format!("((__trit)(({c}) ? 1 : -1))"),
        };
        Val::new(code, Type::Tribool)
    }

    /// An operand of a Kleene operator, `op`: a `tribool`, or a `bool`
    /// converted to one.
    fn kleene(v: Val, op: &str, pos: Pos) -> Result<Val> {
        match &v.ty {
            Type::Tribool => Ok(v),
            Type::C(c) if c == "_Bool" => Ok(Self::convert(&Type::Tribool, v)),
            // A constant, or a C function's result.
            Type::C(c) if c.is_empty() => Ok(Val::new(v.code, Type::Tribool)),
            t => Err(Diag::new(
                pos,
                format!("`{op}` takes `tribool` values, not a `{}`", t.name()),
            )),
        }
    }

    /// `a <=> b`: −1, 0 or 1, a `trit`, as `a` is less than, equal to or
    /// greater than `b`. Each operand is evaluated once, into a temporary:
    /// of a real type if either is a real number, so that an integer beside
    /// one becomes one, and not the other way.
    fn compare(&mut self, e: &Expr, a: &Expr, b: &Expr) -> Result<Val> {
        if self.f.scopes.is_empty() {
            return Err(Diag::new(
                e.pos,
                "`<=>` is used inside functions and methods only",
            ));
        }
        let va = self.value(a)?;
        let vb = self.value(b)?;
        for (v, x) in [(&va, a), (&vb, b)] {
            if v.ty.is_object() {
                return Err(Diag::new(x.pos, "`<=>` compares numbers, not objects"));
            }
        }
        let types = [va.ty.c(), vb.ty.c()];
        let c_type = common_real(&types)
            .or_else(|| types.iter().map(String::as_str).find(|c| !c.is_empty()))
            .unwrap_or("long")
            .to_owned();
        let i = self.f.cmps.len();
        self.f.cmps.push(c_type);
        Ok(Val::new(
            format!(
                "((__trit)((TO_l_{i} = {}), (TO_r_{i} = {}), (TO_l_{i} > TO_r_{i}) - (TO_l_{i} < TO_r_{i})))",
                va.code, vb.code
            ),
            Type::C("__trit".into()),
        ))
    }

    /// A binary operator. `=` into a place that holds an object stores
    /// through `to_store`, which releases the old value (ADR-0034).
    fn binary(&mut self, e: &Expr, op: &str, a: &Expr, b: &Expr) -> Result<Val> {
        if op == "&&&" || op == "|||" {
            let va = self.value(a)?;
            let va = Self::kleene(va, op, a.pos)?;
            let vb = self.value(b)?;
            let vb = Self::kleene(vb, op, b.pos)?;
            let f = if op == "&&&" { "tmin" } else { "tmax" };
            return Ok(Val::new(
                format!("__builtin_{f}({}, {})", va.code, vb.code),
                Type::Tribool,
            ));
        }
        if op == "<=>" {
            return self.compare(e, a, b);
        }
        if op == "="
            && let ExprKind::Dot(recv, _) = &a.kind
            && self.is_receiver(recv)?
        {
            return Err(Diag::new(
                e.pos,
                "a property assignment is a statement: it gives no value",
            ));
        }
        let assigns = op.ends_with('=') && !["==", "!=", "<=", ">="].contains(&op);
        if assigns {
            self.check_captured(a)?;
        }
        if op == "="
            && let ExprKind::Ident(n) = &a.kind
            && let Some((place, t, r)) = self.place(n)
            && r != Ref::Strong
        {
            let vb = self.expr(b)?;
            if let Some(why) = self.classes.mismatch(&t, &vb.ty) {
                return Err(Diag::new(b.pos, why));
            }
            let vb = self.hold(vb);
            return Ok(if r == Ref::Weak {
                Val::new(format!("to_weak_store(&{place}, {})", vb.code), t)
            } else {
                Val::new(format!("({place} = {})", vb.code), t)
            });
        }
        let va = if assigns {
            self.expr(a)?
        } else {
            self.value(a)?
        };
        if op == "="
            && counted(&va.ty)
            && let ExprKind::Ident(n) = &a.kind
            && self.is_param(n)
        {
            return Err(Diag::new(
                a.pos,
                format!(
                    "`{n}` is a parameter, which holds an object it does not own: copy it into a local variable"
                ),
            ));
        }
        let vb = self.expr(b)?;
        if op == "="
            && let Some(why) = self.classes.mismatch(&va.ty, &vb.ty)
        {
            return Err(Diag::new(b.pos, why));
        }
        if op == "=" && counted(&va.ty) && !self.f.scopes.is_empty() {
            let code = Self::owning(vb, &va.ty);
            // A local variable stays in its register: no address is taken.
            if let ExprKind::Ident(n) = &a.kind
                && self.local(n).is_some()
            {
                return Ok(Val::new(format!("({n} = to_swap({code}, {n}))"), va.ty));
            }
            return Ok(Val::new(format!("to_store(&{}, {code})", va.code), va.ty));
        }
        let vb = self.hold(vb);
        let vb = if op == "=" {
            Self::convert(&va.ty, vb)
        } else {
            vb
        };
        let t = if assigns {
            va.ty
        } else if ["+", "-", "*", "/", "%"].contains(&op) {
            // A real number on either side makes the result one, as in C.
            // An integer literal says nothing: the other side has the type.
            let literal = matches!(a.kind, ExprKind::Number(_));
            let own = if literal {
                vb.ty.clone()
            } else {
                va.ty.clone()
            };
            common_real(&[va.ty.c(), vb.ty.c()]).map_or(own, |c| Type::C(c.into()))
        } else {
            unknown()
        };
        Ok(Val::new(format!("({} {op} {})", va.code, vb.code), t))
    }

    fn call(&mut self, f: &Expr, args: &[Arg], pos: Pos) -> Result<Val> {
        let labels: Vec<Option<&str>> = args.iter().map(|a| a.label.as_deref()).collect();
        let values: Vec<Expr> = args.iter().map(|a| a.value.clone()).collect();
        if let ExprKind::Dot(recv, name) = &f.kind
            && self.is_receiver(recv)?
        {
            return self.send(recv, &selector(name, &labels), &values, pos);
        }
        if let ExprKind::OptDot(recv, name) = &f.kind {
            self.optional_send = true;
            return self.send(recv, &selector(name, &labels), &values, pos);
        }
        if let ExprKind::Ident(name) = &f.kind
            && let Some(class) = self.class_named(name)
        {
            return self.create(&class, &selector("init", &labels), &values, pos);
        }
        if let Some(l) = labels.iter().flatten().next() {
            return Err(Diag::new(
                pos,
                format!("a function call takes no labels, but `{l}:` is given"),
            ));
        }
        let vf = self.expr(f)?;
        if matches!(vf.ty.nonnull(), Type::Closure(..)) {
            return self.call_closure(vf, &values, pos);
        }
        let vf = self.hold(vf);
        // A function of TObjC returns its object owned (ADR-0034).
        let params = match &f.kind {
            ExprKind::Ident(n) if self.local(n).is_none() => self.funcs.get(n).cloned(),
            _ => None,
        };
        let mut parts = Vec::new();
        for (i, v) in values.iter().enumerate() {
            let a = self.value(v)?;
            let p = params.as_ref().and_then(|p| p.get(i));
            if let Some(p) = p
                && let Some(why) = self.classes.mismatch(p, &a.ty)
            {
                return Err(Diag::new(v.pos, why));
            }
            parts.push(match p {
                Some(p) => Self::convert(p, a).code,
                None => a.code,
            });
        }
        let t = if matches!(f.kind, ExprKind::Ident(_)) {
            vf.ty
        } else {
            unknown()
        };
        let code = format!("{}({})", vf.code, parts.join(", "));
        let throws = match &f.kind {
            ExprKind::Ident(n) if self.local(n).is_none() && self.throwing.contains(n) => {
                self.mark_throwing(n, pos)?;
                true
            }
            _ => false,
        };
        let mut v = if params.is_some() && counted(&t) {
            Val::owned(code, t)
        } else {
            Val::new(code, t)
        };
        v.throws = throws;
        Ok(v)
    }

    /// `C(…)`: `alloc`, then the initializer `init_sel`. The new object is
    /// owned.
    fn create(
        &mut self,
        class: &ClassInfo,
        init_sel: &str,
        args: &[Expr],
        pos: Pos,
    ) -> Result<Val> {
        let Some(sig) = self
            .classes
            .instance_method(&class.name, init_sel)
            .map(|s| s.substitute(&[], &[]))
        else {
            return Err(Diag::new(
                pos,
                format!("`{}` has no initializer `{init_sel}`", class.name),
            ));
        };
        if class.sharing == Sharing::Actor {
            self.crosses(&class.name, init_sel, &sig, false, pos)?;
        }
        let alloc = format!(
            "((id (*)(id, SEL))to_msgSend)((id)&{}, {})",
            class.cls_symbol(),
            self.sel("alloc")
        );
        let call = self.emit_send("to_msgSend", "id", &alloc, init_sel, &sig, args, pos)?;
        Ok(Val::owned(
            format!("to_created({call}, &{})", class.cls_symbol()),
            Type::of(&class.name),
        ))
    }

    /// The result of a message: owned if it is a counted object, except
    /// from the `init` family, which returns its receiver (ADR-0034).
    fn result(call: String, sel: &str, ret: Type) -> Val {
        if counted(&ret) && !init_family(sel) {
            Val::owned(call, ret)
        } else {
            Val::new(call, ret)
        }
    }

    /// Sends `sel` with `args` to `recv`.
    #[expect(
        clippy::too_many_lines,
        reason = "super, classes, and objects of each kind of type"
    )]
    fn send(&mut self, recv: &Expr, sel: &str, args: &[Expr], pos: Pos) -> Result<Val> {
        let bracket = std::mem::take(&mut self.bracket);
        let optional = std::mem::take(&mut self.optional_send);
        let not_found = |who: &str| Diag::new(pos, format!("{who} does not respond to `{sel}`"));
        if let ExprKind::Super = recv.kind {
            if self.f.closure {
                return Err(Diag::new(
                    recv.pos,
                    "`super` cannot be used in a closure: call a method of `self` that uses it",
                ));
            }
            let (Some(kind), Some(class)) = (self.f.kind, self.f.class.clone()) else {
                return Err(Diag::new(recv.pos, "`super` outside a method"));
            };
            let info = self.classes.get(&class).expect("known").clone();
            let sup = info.superclass.clone().unwrap_or_else(|| ROOT.to_owned());
            let (sig, holder) = if kind == MethodKind::Class {
                (self.classes.class_method(&sup, sel), info.meta_symbol())
            } else {
                (self.classes.instance_method(&sup, sel), info.cls_symbol())
            };
            let Some(sig) = sig.map(|s| s.substitute(&[], &[])) else {
                return Err(not_found(&format!("`super` of `{class}`")));
            };
            if self.f.dealloc && sel == "dealloc" {
                return Err(Diag::new(
                    pos,
                    "`dealloc` is sent to `super` by the compiler, after the body",
                ));
            }
            Self::counting(sel, pos)?;
            self.f.uses_super = true;
            let r = format!("to_super(&TO_super, (id)self, {holder}.superclass)");
            if sig.throws {
                self.mark_throwing(sel, pos)?;
            }
            let call = self.emit_send(
                "to_msgSendSuper",
                "struct TOSuper *",
                &r,
                sel,
                &sig,
                args,
                pos,
            )?;
            let mut v = Self::result(call, sel, sig.ret);
            v.throws = sig.throws;
            return Ok(v);
        }
        Self::counting(sel, pos)?;
        let (code, sig) = match &recv.kind {
            ExprKind::Ident(n) if self.class_named(n).is_some() => {
                let c = self.class_named(n).expect("checked");
                let Some(sig) = self.classes.class_method(&c.name, sel) else {
                    return Err(not_found(&format!("class `{}`", c.name)));
                };
                (
                    format!("((id)&{})", c.cls_symbol()),
                    sig.substitute(&[], &[]),
                )
            }
            ExprKind::SelfRef if self.f.kind == Some(MethodKind::Class) => {
                self.f.used.borrow_mut().insert("self".to_owned());
                let c = self.f.class.clone().expect("in a class");
                let Some(sig) = self.classes.class_method(&c, sel) else {
                    return Err(not_found(&format!("class `{c}`")));
                };
                ("((id)self)".to_owned(), sig.substitute(&[], &[]))
            }
            _ => {
                let Val { code, ty: t, .. } = self.value(recv)?;
                if t.is_nullable() && !optional {
                    return Err(Diag::new(
                        recv.pos,
                        format!(
                            "this `{}` may be nil: send `{sel}` with `?.`, or bind it with `guard let`",
                            t.name()
                        ),
                    ));
                }
                let mut sig = match t.nonnull() {
                    Type::Obj(Some(c), args) => match self.classes.instance_method(c, sel) {
                        // The receiver's type arguments take the place of
                        // the class's parameters (ADR-0035).
                        Some(s) => {
                            let params = &self.classes.get(c).expect("known").params;
                            s.substitute(params, args)
                        }
                        None => return Err(not_found(&format!("`{c}`"))),
                    },
                    // A type parameter is an `id` that the class does not
                    // know more about.
                    Type::Obj(None, _) | Type::Param(_) => {
                        Self::unique(&self.classes.any_instance_method(sel), sel, pos)?
                    }
                    // A closure answers what every object does.
                    Type::Closure(..) => match self.classes.instance_method(ROOT, sel) {
                        Some(s) => s.clone(),
                        None => {
                            return Err(not_found("a closure, which is called as `f(…)`,"));
                        }
                    },
                    Type::Class => Self::unique(&self.classes.any_class_method(sel), sel, pos)?,
                    Type::Proto(p) => match self.classes.protocol_method(p, sel) {
                        Some((_, true)) if !bracket && !optional => {
                            return Err(Diag::new(
                                pos,
                                format!(
                                    "`{sel}` is optional in `{p}`: send it in brackets, `[x {sel}]`, or with `?.`"
                                ),
                            ));
                        }
                        Some((s, _)) => s.clone(),
                        None => match self.classes.instance_method(ROOT, sel) {
                            Some(s) => s.clone(),
                            None => return Err(not_found(&format!("`{p}`"))),
                        },
                    },
                    _ => {
                        return Err(Diag::new(
                            recv.pos,
                            format!(
                                "`{sel}` is sent to a value that is not an object; cast it to `id`"
                            ),
                        ));
                    }
                };
                let inside = matches!(recv.kind, ExprKind::SelfRef) && !self.f.apart;
                if let Type::Obj(Some(c), _) = t.nonnull()
                    && self.classes.is_actor(c)
                    && !inside
                    && self.classes.instance_method(ROOT, sel).is_none()
                {
                    self.ask_actor(c, sel, &sig, pos)?;
                }
                // Without type arguments, a parameter is `id`.
                if !matches!(t.nonnull(), Type::Obj(Some(_), _)) {
                    sig = sig.substitute(&[], &[]);
                }
                // A message to a value that may be nil may give nil.
                if t.is_nullable() || optional {
                    sig.ret = sig.ret.nullable();
                }
                (code, sig)
            }
        };
        if sig.throws {
            self.mark_throwing(sel, pos)?;
        }
        let call = self.emit_send("to_msgSend", "id", &code, sel, &sig, args, pos)?;
        let mut v = Self::result(call, sel, sig.ret);
        v.throws = sig.throws;
        Ok(v)
    }

    /// `"a \(e) b"`: the runtime joins the text and the descriptions of
    /// the expressions into a new string (ADR-0038).
    fn interpolation(&mut self, parts: &[Part]) -> Result<Val> {
        let mut args = Vec::new();
        for p in parts {
            match p {
                Part::Text(t) => {
                    let i = self.strings.len();
                    self.strings.push(t.clone());
                    args.push(format!("((id)&TO_str_{}_{i})", self.module));
                }
                Part::Expr(x) => {
                    let v = self.expr(x)?;
                    let d = self.describe(v, x.pos)?;
                    args.push(self.hold(d).code);
                }
            }
        }
        Ok(Val::owned(
            format!("to_interpolate({}, {})", args.len(), args.join(", ")),
            Type::of("TOString"),
        ))
    }

    /// A string that describes `v`, owned: an object's `description`, an
    /// integer in decimal, a real number with the digits that tell it from
    /// the others (ADR-0095), a `bool` as `true` or `false`, a `tribool` as
    /// `true`, `unknown` or `false`, a C string's
    /// text (ADR-0038).
    fn describe(&mut self, v: Val, pos: Pos) -> Result<Val> {
        if v.ty.is_object() {
            let v = self.hold(v);
            let sel = self.sel("description");
            return Ok(Val::owned(
                format!("((id (*)(id, SEL))to_msgSend)({}, {sel})", v.code),
                Type::of("TOString"),
            ));
        }
        let c = v.ty.c();
        let v = self.hold(v);
        let words: Vec<&str> = c.split_whitespace().collect();
        let integer = !c.contains('*')
            && !words.is_empty()
            && words.iter().all(|w| {
                [
                    "const", "volatile", "signed", "unsigned", "char", "short", "int", "long",
                    "size_t", "ssize_t", "pid_t", "off_t", "__trit", "__tryte", "__tword", "trit",
                    "tryte", "tword",
                ]
                .contains(w)
            });
        let code = if v.ty == Type::Tribool {
            format!("to_string_of_tribool((long)({}))", v.code)
        } else if c == "_Bool" {
            format!("to_string_of_cstring(({}) ? \"true\" : \"false\")", v.code)
        } else if integer {
            format!("to_string_of_long((long)({}))", v.code)
        } else if !c.contains('*') && words.contains(&"__tdouble") {
            format!("to_string_of_tdouble({})", v.code)
        } else if !c.contains('*') && words.contains(&"__tfloat") {
            format!("to_string_of_tfloat({})", v.code)
        } else if !c.contains('*') && words.contains(&"double") {
            format!("to_string_of_double({})", v.code)
        } else if !c.contains('*') && words.contains(&"float") {
            format!("to_string_of_float({})", v.code)
        } else if c.matches('*').count() == 1 && words.contains(&"char") {
            format!("to_string_of_cstring({})", v.code)
        } else {
            let name = if c.is_empty() {
                "value whose type the compiler does not follow".to_owned()
            } else {
                format!("`{}`", v.ty.name())
            };
            return Err(Diag::new(
                pos,
                format!(
                    "a string describes an object, a number, a `bool`, a `tribool` or a C string, not a {name}: convert it"
                ),
            ));
        };
        Ok(Val::owned(code, Type::of("TOString")))
    }

    /// Counts a call of `what`, which may throw, in the `try` being
    /// lowered; an error outside one (ADR-0037).
    fn mark_throwing(&mut self, what: &str, pos: Pos) -> Result<()> {
        if !self.f.in_try {
            return Err(Diag::new(
                pos,
                format!("`{what}` may throw: mark the call with `try`, `try?` or `try!`"),
            ));
        }
        self.f.try_calls += 1;
        Ok(())
    }

    /// An error for the messages that ARC sends itself (ADR-0034).
    fn counting(sel: &str, pos: Pos) -> Result<()> {
        match sel {
            "retain" | "release" | "autorelease" | "dealloc" => Err(Diag::new(
                pos,
                format!("`{sel}` is sent by the compiler, which counts references (ARC)"),
            )),
            "alloc" => Err(Diag::new(
                pos,
                "`alloc` is sent by `C(…)`, which also initializes the object: create it with `C(…)`",
            )),
            _ => Ok(()),
        }
    }

    /// The one type of `sel` among `sigs`.
    fn unique(sigs: &[&Sig], sel: &str, pos: Pos) -> Result<Sig> {
        let Some(first) = sigs.first() else {
            return Err(Diag::new(pos, format!("no class declares `{sel}`")));
        };
        if sigs
            .iter()
            .any(|s| !s.same_c(first) || s.throws != first.throws)
        {
            return Err(Diag::new(
                pos,
                format!(
                    "classes declare `{sel}` with different types: give the receiver a class type"
                ),
            ));
        }
        Ok((*first).clone())
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_send(
        &mut self,
        entry: &str,
        receiver_type: &str,
        receiver: &str,
        sel: &str,
        sig: &Sig,
        args: &[Expr],
        pos: Pos,
    ) -> Result<String> {
        if args.len() != sig.params.len() {
            return Err(Diag::new(
                pos,
                format!(
                    "`{sel}` takes {} arguments, but {} are given",
                    sig.params.len(),
                    args.len()
                ),
            ));
        }
        let mut parts = vec![receiver.to_owned(), self.sel(sel)];
        for (a, p) in args.iter().zip(&sig.params) {
            let v = self.value(a)?;
            if let Some(why) = self.classes.mismatch(p, &v.ty) {
                return Err(Diag::new(a.pos, why));
            }
            parts.push(Self::convert(p, v).code);
        }
        // A message to nil gives 0, and here in a register of real numbers, which
        // `to_msgSend` leaves alone.
        let ret = sig.ret.c();
        let real = is_type(&ret, "__tfloat") || is_type(&ret, "__tdouble");
        let entry = if entry == "to_msgSend" && real {
            "to_msgSendReal"
        } else {
            entry
        };
        Ok(format!(
            "(({}){entry})({})",
            sig.c_pointer(receiver_type),
            parts.join(", ")
        ))
    }
}

/// Whether `name` is a word of the C type `c`, which is no pointer.
fn is_type(c: &str, name: &str) -> bool {
    !c.contains('*') && c.split_whitespace().any(|w| w == name)
}

/// The type of an operation on two C types of which one is a real number: the
/// wider of them. Whether the two may meet is for `tricc` to say.
fn common_real(types: &[String; 2]) -> Option<&'static str> {
    ["__tdouble", "__tfloat", "double", "float"]
        .into_iter()
        .find(|name| types.iter().any(|c| is_type(c, name)))
}

/// The type of the literal `s` if it is a real number.
fn real_literal(s: &str) -> Option<&'static str> {
    if s.starts_with('\'') || s.starts_with("0h") {
        return None;
    }
    if s.starts_with("0t") {
        let single = s.ends_with(['f', 'F']);
        let name = if single { "__tfloat" } else { "__tdouble" };
        return s.contains(['.', 'p', 'P']).then_some(name);
    }
    if s.starts_with("0x") || s.starts_with("0X") {
        return s.contains(['.', 'p', 'P']).then_some("double");
    }
    s.contains(['.', 'e', 'E'])
        .then(|| match s.to_ascii_lowercase() {
            s if s.ends_with("tf") => "__tfloat",
            s if s.ends_with('t') => "__tdouble",
            s if s.ends_with('f') => "float",
            _ => "double",
        })
}

/// A statement whose value is `c ? a : b` with a `try` beginning a branch,
/// as the statements that run only the branch chosen (ADR-0051):
///
/// - `return c ? try a : b;` is `if (c) return try a; else return b;`;
/// - `x = c ? try a : b;` is `if (c) x = try a; else x = b;`;
/// - `T x = c ? try a : b;` is `T x = 0;` and then that `if`.
fn split_conditional_try(stmt: &Stmt) -> Result<Option<Vec<Stmt>>> {
    let is_try = |e: &Expr| matches!(e.kind, ExprKind::Try(..));
    let cond = |e: &Expr| match &e.kind {
        ExprKind::Cond(test, yes, no) if is_try(yes) || is_try(no) => {
            Some(((**test).clone(), (**yes).clone(), (**no).clone()))
        }
        _ => None,
    };
    let branch =
        |test: Expr, yes: Stmt, no: Stmt| Stmt::If(test, Box::new(yes), Some(Box::new(no)));
    let assign = |lhs: &Expr, value: Expr| {
        let pos = value.pos;
        Stmt::Expr(Expr {
            kind: ExprKind::Binary("=", Box::new(lhs.clone()), Box::new(value)),
            pos,
        })
    };
    match stmt {
        Stmt::Return(Some(value), pos) => Ok(cond(value).map(|(test, yes, no)| {
            vec![branch(
                test,
                Stmt::Return(Some(yes), *pos),
                Stmt::Return(Some(no), *pos),
            )]
        })),
        Stmt::Expr(Expr {
            kind: ExprKind::Binary("=", lhs, rhs),
            pos,
        }) => {
            let Some((test, yes, no)) = cond(rhs) else {
                return Ok(None);
            };
            if !matches!(lhs.kind, ExprKind::Ident(_) | ExprKind::Dot(..)) {
                return Err(Diag::new(
                    *pos,
                    "a `try` in a branch of `?:` needs a variable or a property on the left of `=`",
                ));
            }
            Ok(Some(vec![branch(test, assign(lhs, yes), assign(lhs, no))]))
        }
        Stmt::Decl(decl) if decl.vars.len() == 1 => {
            let var = &decl.vars[0];
            let Some(Init::Expr(value)) = &var.init else {
                return Ok(None);
            };
            let Some((test, yes, no)) = cond(value) else {
                return Ok(None);
            };
            // The variable starts at zero, a value that no branch sees.
            let mut first = decl.clone();
            first.vars[0].init = Some(Init::Expr(Expr {
                kind: ExprKind::Number("0".into()),
                pos: value.pos,
            }));
            let name = Expr {
                kind: ExprKind::Ident(var.name.clone()),
                pos: var.pos,
            };
            Ok(Some(vec![
                Stmt::Decl(first),
                branch(test, assign(&name, yes), assign(&name, no)),
            ]))
        }
        _ => Ok(None),
    }
}

/// The C symbol of function `name` of module `module`: `main` keeps its
/// name, and every other function is `TO_fn_<module>_<name>`, so that it
/// cannot clash with a function of C, such as `read` (ADR-0051).
fn function_symbol(module: &str, name: &str) -> String {
    if name == "main" {
        name.to_owned()
    } else {
        format!("TO_fn_{module}_{name}")
    }
}

/// Where a statement begins, when the tree records it.
fn stmt_pos(s: &Stmt) -> Option<Pos> {
    match s {
        Stmt::Expr(e)
        | Stmt::If(e, ..)
        | Stmt::While(e, _)
        | Stmt::Switch(e, _)
        | Stmt::Do(_, e)
        | Stmt::Case(e)
        | Stmt::For(_, Some(e), ..) => Some(e.pos),
        Stmt::Decl(d) => d.vars.first().map(|v| v.pos),
        Stmt::Branch(_, _, p)
        | Stmt::Return(_, p)
        | Stmt::Guard(.., p)
        | Stmt::Defer(_, p)
        | Stmt::Async { pos: p, .. }
        | Stmt::Throw(_, p)
        | Stmt::DoCatch(.., p) => Some(*p),
        Stmt::For(Some(init), None, ..) => stmt_pos(init),
        _ => None,
    }
}
