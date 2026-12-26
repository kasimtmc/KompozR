//! What a `#[kompozable]` body goes through: calls with named arguments (and every PascalCase call) rewritten into
//! the callee's builder, closures and async blocks passed to calls made to capture clones of the locals they use
//! (Kotlin's lambdas share what they capture; Rust's `move` would take it away), and closures passed to rewritten
//! calls memoized by what they capture (Compose's strong skipping).
//!
//! ```text
//! Column(modifier = m, || Text(format!("{count}")))
//!   →  { (&&Probe(Column)).__kz_builder() }.modifier(m)
//!        .__kz_memo___last(|| (key(&count), ()), { let count = capture(&count); move || … }).__call()
//! ```
//!
//! - every call of a PascalCase path goes through `Probe`, which picks the builder of a `#[kompozable]` function
//!   (its marker) and falls back to a positional call for anything else (a tuple struct, a `#[named]` function
//!   called with the parameters it has without a default) — but the prelude's `Some(…)`, `Ok(…)` and `Err(…)`, kept
//!   as written so that their argument coerces to the type wanted where they go (an argument written `Some(…)` goes
//!   to the setter's twin `__kz_some_x`, which takes the parameter's type itself); a PascalCase `#[named]` function
//!   that isn't a composable is reached through its type (`TextStyle::__kz_builder()`; a `#[named(dyn)]` one, named
//!   as the trait it makes objects of, through the trait's object: `<dyn BottomAppBarState>::__kz_builder()`) when
//!   called with named arguments or more positional ones than its parameters without a default, as the API index or
//!   the body's own items tell;
//! - a lowercase path call or a method call is rewritten when an argument is named (`name = value`), or when it
//!   gives more positional arguments than the callee's parameters without a default (and no more than all), or
//!   when the callee has a `#[memoized]` parameter and the arguments fill its parameters (its closure gets its
//!   identity: `LocalX.provides_computed(|s| …)`), the callee known from the API index (`known`) or the body's own
//!   items (`color.copy(0.5)`, `top_app_bar_colors(red)`). A function's name counts only on a path of modules (`f(…)`, `module::f(…)`), not a
//!   type's (`Type::f(…)`). A raw name keeps a call as written (`x.r#copy(1)`, `r#Font(a, b)`; not a keyword's,
//!   `scope.r#async(start = …, …)`, which Rust can't write otherwise), and so do the
//!   names `#[kompozable(plain(copy, …))]` lists: methods of other types with the name of an indexed one;
//! - positional arguments fill the parameters in order, except a last unnamed closure or async block, which goes to
//!   the parameter Kotlin's trailing lambda goes to (`__last`: (stage 20) the last one when it may take a function,
//!   else the last taking a closure as written — `trailing.rs`); (stage 20) a positional call of what isn't a builder
//!   takes each argument as the callee's parameter's type (`Probe::<_, N>`), an argument written `None` goes to the
//!   setter's twin taking the parameter's type (`__kz_none_x`: its own `None`), and one written `Some(Rc::new(<closure>))`
//!   is memoized by what the closure captures (`memo_value`);
//! - a closure or async block passed to a rewritten call is made `move` and captures clones of the locals it uses
//!   (they must be `Clone`: states and `Rc`s share what they hold), as Kotlin's lambdas share what they capture;
//!   so does a `move` one passed to any call inside another closure (`on_click = || scope.launch(async move { … })`:
//!   moving would take the value away from a closure that runs again). Written `move` at the top of the body, a
//!   closure moves what it captures, as in plain Rust (to hand over what can't be cloned);
//! - a closure passed to a rewritten call is memoized by the values it captures: each one's key (`KeyProbe`: by
//!   `==`, by instance for an `Rc`/`Arc` without `==`, else never equal) goes with it to the setter's twin
//!   (`__kz_memo_x(keys, closure)`), which, where the parameter keeps the closure, gives it an identity that stays
//!   while the keys are equal (Compose 2's strong skipping: a lambda remembered by its captures). A closure given
//!   through a function of it alone (`measure_policy(move |…| …)`) counts as that closure; a restartable
//!   composable's closure parameter passed on (`Child(on_click)`) or captured keeps its own identity. A closure that
//!   uses `self`, or (in `kompozable_lambda!`) a macro whose names can't be told, is never equal.
//!
//! (stage 18) Kotlin's lambda forms and state variables, before the rest (no type is known: the API index says
//! which parameters take a lambda — `lambdas` lines —, the rest is the syntax):
//!
//! - to a parameter taking a lambda (`impl Fn…`, a generic `F: Fn…`, `impl Future`), a block is the lambda's body
//!   (`content = { Text("a"); }`, Kotlin's `{ … }`), and so is an assignment (`on_click = count += 1`); for a
//!   lambda giving `()` a statement's macro or a loop too (`on_click = println!("…")`), and the body gives `()`
//!   whatever its last expression is (Kotlin's `Unit` lambdas); for a free function's closure of no parameters
//!   giving a value (a calculation: `remember`, `derived_state_of`, `key`), any expression but a closure, an async
//!   block, a path or a block giving a closure (`remember(mutable_state_of(0))`);
//! - a closure, an async block, a path (`on_click = handler`) and a block giving a closure (`{ let c = …; move || …
//!   }`, what was written before) are given as they are; a call is its value (Kotlin's rule: a call is the lambda's
//!   body only in braces); given to a lambda giving `()` by name, its value is checked not to be `()` (the braces
//!   left out: `on_click = vm.save()` says to write `on_click = { vm.save() }`);
//! - the lambda made: `|| { … }`, `|it| { … }` for one of one parameter (Kotlin's `it`; more are named, `|a, b| …`,
//!   an error says so), `async { … }` for a future, `|it| { <clones>; async move { … } }` for a closure giving one;
//!   then it is what a closure written there is: through a builder made `move`, capturing clones, memoized; given
//!   to a plain call, made `move` capturing clones where the lambda is kept (`'static`: `derived_state_of`,
//!   `scope.launch`), else left borrowing (`remember`'s calculation runs in the call, as the expression would);
//! - a positional block given last to a builder's call goes to the last parameter when that takes a lambda
//!   (Kotlin's trailing lambda, as a closure there does); the plain call of a `#[named]` function takes its
//!   parameters without a default, in order;
//! - which function a call calls is known by its name: the index's lines of this crate's own target hide a
//!   library's of the name, a function of a name another of which takes no lambdas gets none of the forms, a
//!   body's own `#[kompozable]` and `#[named]` items are theirs; `r#name(…)` and `plain(name)` keep a call as
//!   written;
//! - `let mut count = <a state>` (no type written; a state: `mutable_state_of(…)` and its kinds,
//!   `derived_state_of(…)`, `remember…(…)` of one, `…_as_state(…)`, `produce_state(…)`) is a state variable,
//!   Kotlin's `var count by remember { mutableStateOf(0) }`: the handle is bound (without `mut`), a read of `count`
//!   is `count.get()` (in a lambda too, and a format string's `{count}`), `count = v` is `count.set(v)`, `count += v`
//!   (any compound assignment) `count.update(|c| *c += v)` (reading it once), `state!(count)` the handle (a clone
//!   of it: what a function taking the state is given); the handle's methods (`count.set(…)`), std's methods
//!   changing a value in place (`items.push(…)`), `&mut count` and an assignment to a part (`point.x = 1`) are
//!   errors saying what to write. `let count = …` without `mut` is the handle, as before. A `let`, a closure's
//!   parameter, a pattern of the name hides it in its scope.

use crate::api_index::LambdaShape;
use crate::known::{ArgOf, Known};
use proc_macro2::{TokenStream as Ts, TokenTree};
use quote::{format_ident, quote, quote_spanned};
use std::collections::HashSet;
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::visit_mut::{self, VisitMut};
use syn::*;

mod free_names;
mod lambdas;
mod macros;

use free_names::*;
use lambdas::*;

/// `Rc::new(p)` (any path ending `Rc::new`) of the bare name `p`: `p`.
fn rc_new_of(c: &ExprCall) -> Option<String> {
    let Expr::Path(f) = &*c.func else { return None };
    let segs = &f.path.segments;
    if f.qself.is_some()
        || segs.len() < 2
        || segs[segs.len() - 1].ident != "new"
        || !segs[segs.len() - 1].arguments.is_none()
        || segs[segs.len() - 2].ident != "Rc"
        || c.args.len() != 1
    {
        return None;
    }
    let Some(Expr::Path(a)) = c.args.first() else { return None };
    if a.qself.is_some() {
        return None;
    }
    a.path.get_ident().map(|i| i.to_string())
}

pub(crate) fn is_pascal(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_uppercase())
}

/// `name = value`
pub(crate) fn named_arg(e: &Expr) -> Option<(&Ident, &Expr)> {
    if let Expr::Assign(a) = e
        && let Expr::Path(p) = &*a.left
        && let Some(i) = p.path.get_ident()
    {
        return Some((i, &a.right));
    }
    None
}

fn named_arg_mut(e: &mut Expr) -> Option<&mut Expr> {
    if let Expr::Assign(a) = e
        && let Expr::Path(p) = &*a.left
        && p.path.get_ident().is_some()
    {
        return Some(&mut a.right);
    }
    None
}

/// The names a pattern binds.
pub(crate) fn pattern_names(p: &Pat, out: &mut Vec<String>) {
    struct Names<'a>(&'a mut Vec<String>);
    impl<'ast> Visit<'ast> for Names<'_> {
        fn visit_pat_ident(&mut self, i: &'ast PatIdent) {
            self.0.push(i.ident.to_string());
            visit::visit_pat_ident(self, i);
        }
    }
    Names(out).visit_pat(p);
}

/// The names `let`s in an `if`/`while` condition bind.
fn condition_names(e: &Expr, out: &mut Vec<String>) {
    match e {
        Expr::Let(l) => pattern_names(&l.pat, out),
        Expr::Binary(b) => {
            condition_names(&b.left, out);
            condition_names(&b.right, out);
        }
        Expr::Paren(p) => condition_names(&p.expr, out),
        _ => {}
    }
}

/// A closure or async block (what captures).
fn capturing(e: &Expr) -> bool {
    matches!(e, Expr::Closure(_) | Expr::Async(_))
}

fn is_move(e: &Expr) -> bool {
    match e {
        Expr::Closure(c) => c.capture.is_some(),
        Expr::Async(a) => a.capture.is_some(),
        _ => false,
    }
}

fn make_move(e: &mut Expr) {
    match e {
        Expr::Closure(c) if c.capture.is_none() => c.capture = Some(Default::default()),
        Expr::Async(a) if a.capture.is_none() => a.capture = Some(Default::default()),
        _ => {}
    }
}

/// A name as collected (`Ident::to_string`: a raw one with its `r#`, `r#type`, `r#box`) as an identifier again. (WP8:
/// a Kotlin parameter named `type` is Rust's `r#type`; WP9: a local named `box`.)
fn name_ident(n: &str, span: proc_macro2::Span) -> Ident {
    match n.strip_prefix("r#") {
        Some(raw) => Ident::new_raw(raw, span),
        None => Ident::new(n, span),
    }
}

/// Whether a name is written raw (`r#copy`): a call of it is left as written. Not a keyword's (`r#async`, Kotlin's
/// `async`): Rust can't write that one otherwise, so it says nothing about the call.
fn is_raw(i: &Ident) -> bool {
    i.to_string().strip_prefix("r#").is_some_and(|name| !KEYWORDS.contains(&name))
}

/// A function's path as the index's names count on it: a name, or one in a module (`kompoz_graphics::Font`), not
/// an associated function of a type (`Constraints::fixed`).
fn module_path(p: &Path) -> bool {
    let n = p.segments.len();
    n == 1 || !is_pascal(&p.segments[n - 2].ident.to_string())
}

/// How a call is rewritten.
#[derive(Clone, Copy, PartialEq)]
enum Route {
    /// As written.
    Keep,
    /// Through `Probe`: a composable's marker gives its builder, anything else a positional call. `named`: for
    /// named arguments (an error unless a builder).
    Probe { named: bool },
    /// Through its type: `path::__kz_builder()`.
    Type,
    /// As written, its closures planned as a rewritten call's: the prelude's `Some(…)`, `Ok(…)`, `Err(…)` (no
    /// composables), so that their argument is coerced to what the place they go to wants (`Some(Rc::new(|| …))`
    /// for an `Option<Rc<dyn Fn()>>`), as in plain Rust.
    Variant,
}

/// Whether `func` is the prelude's `Some`, `Ok` or `Err` (`Option::Some`, `core::option::Option::Some`, …).
fn prelude_variant(func: &Expr) -> bool {
    let Expr::Path(p) = func else { return false };
    if p.qself.is_some() || p.path.segments.iter().any(|s| !s.arguments.is_none()) {
        return false;
    }
    let names: Vec<String> = p.path.segments.iter().map(|s| s.ident.to_string()).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let (prefix, last) = names.split_at(names.len() - 1);
    match last[0] {
        "Some" => matches!(prefix, [] | ["Option"] | ["core" | "std", "option", "Option"]),
        "Ok" | "Err" => matches!(prefix, [] | ["Result"] | ["core" | "std", "result", "Result"]),
        _ => false,
    }
}

/// Whether an argument is written `Some(…)`: given to the setter's twin taking the parameter's type itself, where
/// it coerces (`__kz_some_x`).
fn some_call(e: &Expr) -> bool {
    matches!(e, Expr::Call(c) if c.args.len() == 1 && prelude_variant(&c.func) && {
        let Expr::Path(p) = &*c.func else { unreachable!() };
        p.path.segments.last().unwrap().ident == "Some"
    })
}

/// (stage 20) An argument written `None` (the prelude's: `Option::None`, `core::option::Option::None`, …): given to
/// the setter's twin taking the parameter's type itself (`__kz_none_x`), so it is the parameter's own `None`.
fn none_path(e: &Expr) -> bool {
    let Expr::Path(p) = e else { return false };
    if p.qself.is_some() || p.path.segments.iter().any(|s| !s.arguments.is_none()) {
        return false;
    }
    let names: Vec<String> = p.path.segments.iter().map(|s| s.ident.to_string()).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    matches!(names.as_slice(), ["None"] | ["Option", "None"] | ["core" | "std", "option", "Option", "None"])
}

/// (stage 20) The closure of an argument written `Some(Rc::new(<closure>))` (`Arc::new` too): Kotlin's nullable
/// lambda, memoized by what it captures where a rewritten call is given it (`memo_value`).
fn shared_closure_in_some(e: &Expr) -> Option<&Expr> {
    let Expr::Call(some) = e else { return None };
    if !some_call(e) {
        return None;
    }
    let Some(Expr::Call(new)) = some.args.first() else { return None };
    let Expr::Path(f) = &*new.func else { return None };
    let segs = &f.path.segments;
    let shared = f.qself.is_none()
        && segs.len() >= 2
        && segs[segs.len() - 1].ident == "new"
        && segs.iter().all(|s| s.arguments.is_none())
        && ["Rc", "Arc"].iter().any(|n| segs[segs.len() - 2].ident == n);
    match new.args.first() {
        Some(c @ Expr::Closure(_)) if shared && new.args.len() == 1 => Some(c),
        _ => None,
    }
}

fn shared_closure_in_some_mut(e: &mut Expr) -> Option<&mut Expr> {
    shared_closure_in_some(e)?;
    let Expr::Call(some) = e else { unreachable!() };
    let Some(Expr::Call(new)) = some.args.first_mut() else { unreachable!() };
    new.args.first_mut()
}

/// (stage 20) An argument memoized by `memo_value` (`Some(Rc::new(<closure>))` given to a rewritten call): what it
/// was written as, `Some(…)`.
fn memo_value_of(e: &Expr) -> Option<&Expr> {
    let Expr::Call(c) = e else { return None };
    let Expr::Path(f) = &*c.func else { return None };
    (f.path.segments.last().is_some_and(|s| s.ident == "memo_value") && c.args.len() == 2).then(|| &c.args[1])
}

/// What is done with an argument of a call.
enum Plan {
    Keep,
    /// Made `move`, its captures cloned.
    Wrap(Vec<(String, proc_macro2::Span)>),
    /// Memoized: given with `keys` (the closure making its keys), and wrapped if `wrap`.
    Memo {
        wrap: Option<Vec<(String, proc_macro2::Span)>>,
        keys: Ts,
    },
    /// A kept closure parameter passed on: shared (a clone of it, as Kotlin passes a lambda), with its identity.
    PassOn(Ts),
    /// (stage 20) `Some(Rc::new(<closure>))`: the closure wrapped if `wrap`, the `Some` memoized by `keys` (the
    /// value of the closure's captures' keys).
    MemoValue {
        wrap: Option<Vec<(String, proc_macro2::Span)>>,
        keys: Ts,
    },
}

/// Rewrites a body: calls into builders, captures into clones, closures memoized. `rt` is the runtime's path.
pub(crate) struct Transformer {
    pub(crate) rt: Ts,
    scopes: Vec<HashSet<String>>,
    /// How many closures and async blocks this is inside.
    depth: usize,
    /// A lambda (`kompozable_lambda!`): the locals around it aren't known, so any lowercase name used as a value
    /// may be one.
    outer_unknown: bool,
    /// Plain code (`named_args!`): only calls with named arguments, or with more positional ones than the
    /// callee's parameters without a default, are rewritten; closures stay as written.
    plain: bool,
    /// The functions and methods with defaulted parameters the calls may call.
    known: Known,
    /// Names whose calls are left as written (`#[kompozable(plain(…))]`).
    left: HashSet<String>,
    /// A restartable composable's closure parameters: each kept with its identity, `__kz_id_<name>`.
    kept_closures: HashSet<String>,
    /// The types the macro sees of the bindings in scope, innermost last (`None`: a binding without a written type),
    /// as the names a method call on one reaches ([`receiver_heads`]).
    types: Vec<std::collections::HashMap<String, Option<Vec<String>>>>,
    /// The state variables each scope binds (`let mut count = remember(mutable_state_of(0))`: Kotlin's `var count
    /// by remember { mutableStateOf(0) }`), as `scopes`: a name bound later in a scope hides one.
    states: Vec<HashSet<String>>,
}

const KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false", "fn",
    "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "static",
    "struct", "super", "trait", "true", "type", "unsafe", "use", "where", "while", "yield",
];

impl Transformer {
    /// For a `#[kompozable]` function's body: `params` its parameters, `left` the names its calls of are left as
    /// written, `kept_closures` its closure parameters kept with their identities (a restartable composable's).
    pub(crate) fn new(
        rt: Ts,
        params: impl IntoIterator<Item = String>,
        known: Known,
        left: HashSet<String>,
        kept_closures: HashSet<String>,
    ) -> Self {
        Transformer {
            rt,
            scopes: vec![params.into_iter().collect()],
            depth: 0,
            outer_unknown: false,
            plain: false,
            known,
            left,
            kept_closures,
            types: vec![Default::default()],
            states: vec![HashSet::new()],
        }
    }

    /// For a lambda: the names around it aren't known.
    pub(crate) fn lambda(rt: Ts, known: Known) -> Self {
        Transformer {
            rt,
            scopes: vec![HashSet::new()],
            depth: 0,
            outer_unknown: true,
            plain: false,
            known,
            left: HashSet::new(),
            kept_closures: HashSet::new(),
            types: vec![Default::default()],
            states: vec![HashSet::new()],
        }
    }

    /// For plain code (`named_args!`).
    pub(crate) fn plain(rt: Ts, known: Known) -> Self {
        Transformer { plain: true, ..Transformer::lambda(rt, known) }
    }

    /// A lambda: its body is a composable's (its own closures nested in it, not it in itself).
    pub(crate) fn transform_lambda(&mut self, e: &mut Expr) {
        match e {
            Expr::Closure(c) => {
                self.push_scope([]);
                for p in &c.inputs {
                    self.bind_typed(p);
                }
                self.visit_expr_mut(&mut c.body);
                self.pop_scope();
            }
            _ => self.visit_expr_mut(e),
        }
    }

    fn visible(&self, name: &str) -> bool {
        if name == "self" || KEYWORDS.contains(&name) {
            return false;
        }
        self.scopes.iter().any(|s| s.contains(name))
            || (self.outer_unknown && name.starts_with(|c: char| c.is_ascii_lowercase() || c == '_') && name != "_")
    }

    /// Whether `name` here is a kept closure parameter (not a local hiding it).
    fn kept_closure(&self, name: &str) -> bool {
        self.kept_closures.contains(name) && !self.scopes[1..].iter().any(|s| s.contains(name))
    }

    fn bind(&mut self, names: Vec<String>) {
        let states = self.states.last_mut().unwrap();
        for n in &names {
            states.remove(n);
        }
        let types = self.types.last_mut().unwrap();
        for n in &names {
            types.insert(n.clone(), None);
        }
        self.scopes.last_mut().unwrap().extend(names);
    }

    /// The bindings `pat` makes, with the type it writes for a name (`s: &dyn StyleScope`), into the innermost scope.
    fn bind_typed(&mut self, pat: &Pat) {
        if let Pat::Type(pt) = pat
            && let Pat::Ident(i) = &*pt.pat
        {
            let name = i.ident.to_string();
            self.states.last_mut().unwrap().remove(&name);
            self.scopes.last_mut().unwrap().insert(name.clone());
            self.types.last_mut().unwrap().insert(name, Some(receiver_heads(&pt.ty)));
            return;
        }
        let mut names = Vec::new();
        pattern_names(pat, &mut names);
        self.bind(names);
    }

    /// The parameters' written types (a `#[kompozable]` function's), as [`bind_typed`] keeps them.
    pub(crate) fn with_parameter_types(mut self, sig: &Signature) -> Self {
        for arg in &sig.inputs {
            if let FnArg::Typed(pt) = arg
                && let Pat::Ident(i) = &*pt.pat
                && !matches!(&*pt.ty, Type::ImplTrait(_))
            {
                self.types[0].insert(i.ident.to_string(), Some(receiver_heads(&pt.ty)));
            }
        }
        self
    }

    /// The names a method call on the binding `name` reaches, when its type is written where it is bound.
    fn binding_heads(&self, name: &str) -> Option<&Vec<String>> {
        for (scope, types) in self.scopes.iter().zip(&self.types).rev() {
            if let Some(t) = types.get(name) {
                return t.as_ref();
            }
            if scope.contains(name) {
                return None;
            }
        }
        None
    }

    fn push_scope(&mut self, names: impl IntoIterator<Item = String>) {
        let names: HashSet<String> = names.into_iter().collect();
        self.types.push(names.iter().map(|n| (n.clone(), None)).collect());
        self.scopes.push(names);
        self.states.push(HashSet::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
        self.types.pop();
        self.states.pop();
    }

    /// Whether `name` here is a state variable (not a binding hiding one).
    fn is_state(&self, name: &str) -> bool {
        for (scope, states) in self.scopes.iter().zip(&self.states).rev() {
            if states.contains(name) {
                return true;
            }
            if scope.contains(name) {
                return false;
            }
        }
        false
    }

    /// A path that is a state variable here: its name.
    fn state_path(&self, e: &Expr) -> Option<Ident> {
        let Expr::Path(p) = e else { return None };
        let i = p.path.get_ident()?;
        (p.qself.is_none() && p.attrs.is_empty() && self.is_state(&i.to_string())).then(|| i.clone())
    }

    /// The state variable a place's chain starts at (`count.x`, `count[0].y`), with the place's span.
    fn state_base(&self, e: &Expr) -> Option<Ident> {
        match e {
            Expr::Field(f) => self.state_path(&f.base).or_else(|| self.state_base(&f.base)),
            Expr::Index(i) => self.state_path(&i.expr).or_else(|| self.state_base(&i.expr)),
            Expr::Paren(p) => self.state_base(&p.expr),
            _ => None,
        }
    }

    /// The locals a closure or async block captures, with where each is used; and whether it uses what its keys
    /// can't tell (`self`; in a lambda, the names of a macro whose arguments aren't expressions).
    fn captures(&self, e: &Expr) -> (Vec<(String, proc_macro2::Span)>, bool) {
        let mut free = FreeNames::new();
        free.visit_expr(e);
        let uncertain = free.used.contains("self") || (self.outer_unknown && !free.raw.is_empty());
        if !self.outer_unknown {
            // (where the locals are known, a name in a macro's tokens is one only if it is one)
            free.used.extend(free.raw.iter().cloned());
            free.used.extend(free.called.iter().cloned());
        } else {
            // (WP8: where the outer locals aren't known, a name called is still a local closure when it is bound in
            // the block — `let items = items.clone(); Suite(content = move || items())` —: its identity is the
            // closure's, as it is in a function's body)
            let bound: Vec<String> =
                free.called.iter().filter(|n| self.scopes.iter().any(|s| s.contains(*n))).cloned().collect();
            free.used.extend(bound);
        }
        // (a kept closure's `Rc` goes with it: `Rc::new(p)` is it — see `visit_expr_mut`)
        let rcs: Vec<String> = free
            .used
            .iter()
            .filter(|n| self.kept_closure(n))
            .map(|n| format!("__kz_rc_{}", n.trim_start_matches("r#")))
            .collect();
        free.used.extend(rcs);
        let mut names: Vec<(String, proc_macro2::Span)> = free
            .used
            .into_iter()
            .filter(|n| self.visible(n))
            .map(|n| {
                let span = free.spans.get(&n).copied().unwrap_or_else(|| e.span());
                (n, span)
            })
            .collect();
        names.sort_by(|a, b| a.0.cmp(&b.0));
        (names, uncertain)
    }

    /// `{ let a = capture(&a); …; e }`
    fn wrap(&self, e: Expr, names: &[(String, proc_macro2::Span)]) -> Expr {
        if names.is_empty() {
            return e;
        }
        let rt = &self.rt;
        let lets = names.iter().map(|(n, span)| {
            let i = name_ident(n, *span);
            quote_spanned!(*span=> let #i = #rt::__private::capture(&#i);)
        });
        parse_quote!({ #(#lets)* #e })
    }

    /// The keys of a closure capturing `names` (a list, `(k1, (k2, ()))`), never equal if `uncertain`.
    fn keys(&self, names: &[(String, proc_macro2::Span)], uncertain: bool) -> Ts {
        let rt = &self.rt;
        let mut list = if uncertain { quote!((#rt::__private::Unequal, ())) } else { quote!(()) };
        for (n, span) in names.iter().rev() {
            let key = if self.kept_closure(n) {
                let id = format_ident!("__kz_id_{}", n.strip_prefix("r#").unwrap_or(n));
                quote!(#rt::__private::IdKey(#id))
            } else {
                let i = name_ident(n, *span);
                quote_spanned!(*span=> {
                    #[allow(unused_imports)]
                    use #rt::__private::{KeyViaPartialEq as _, KeyViaInstance as _, KeyFallback as _};
                    (&&&#rt::__private::KeyProbe(&#i)).__kz_key()
                })
            };
            list = quote!((#key, #list));
        }
        list
    }

    /// How a call of `func` with `args` is rewritten.
    fn route(&self, func: &Expr, args: &Punctuated<Expr, Token![,]>) -> Route {
        let Expr::Path(p) = func else { return Route::Keep };
        if p.qself.is_some() {
            return Route::Keep;
        }
        let seg = p.path.segments.last().unwrap();
        let name = seg.ident.to_string();
        if is_raw(&seg.ident) || self.left.contains(&name) {
            return Route::Keep;
        }
        let named = args.iter().any(|a| named_arg(a).is_some());
        if !named && !self.plain && prelude_variant(func) {
            return Route::Variant;
        }
        let by_builder = !named
            && seg.arguments.is_none()
            && module_path(&p.path)
            && self.known.function_rewritten(&name, args.len(), args.last().is_some_and(last_is_closure));
        // (a PascalCase function's suspending twin, `PathData_async` — what the Kotlin syntax calls where the lambda
        // of Kotlin's inline function suspends —, is no composable: its async closure is given as it is)
        if is_pascal(&name) && !name.ends_with("_async") {
            if named || by_builder {
                if self.known.is_plain_function(&name) { Route::Type } else { Route::Probe { named } }
            } else if self.plain {
                Route::Keep
            } else {
                Route::Probe { named: false }
            }
        } else if named || by_builder {
            Route::Type
        } else {
            Route::Keep
        }
    }

    /// Whether a method call is rewritten.
    fn method_rewritten(&self, m: &ExprMethodCall) -> bool {
        let name = m.method.to_string();
        if is_raw(&m.method) || self.left.contains(&name) {
            return false;
        }
        if m.args.iter().any(|a| named_arg(a).is_some()) {
            return true;
        }
        // (a receiver of a type written where it is bound — `s: &dyn StyleScope`, `let c: Constraints = …` — that
        // owns no `#[named]` method of that name, nor has a supertype that does: its plain method)
        if let Expr::Path(p) = &*m.receiver
            && let Some(i) = p.path.get_ident()
            && let Some(heads) = self.binding_heads(&i.to_string())
            && !self.known.may_own(&name, heads)
        {
            return false;
        }
        m.args.iter().any(|a| named_arg(a).is_some())
            || (m.turbofish.is_none()
                && self.known.method_rewritten(&name, m.args.len(), m.args.last().is_some_and(last_is_closure)))
    }

    /// What is done with each of `args` (a rewritten call's if `rewritten`).
    fn plan(&self, args: &Punctuated<Expr, Token![,]>, rewritten: bool) -> Vec<Plan> {
        if self.plain {
            return args.iter().map(|_| Plan::Keep).collect();
        }
        args.iter()
            .map(|a| {
                let v = named_arg(a).map_or(a, |(_, v)| v);
                match v {
                    Expr::Closure(_) if rewritten => {
                        let (names, uncertain) = self.captures(v);
                        let keys = self.keys(&names, uncertain);
                        if is_move(v) && self.depth == 0 {
                            // (it moves what it captures: the keys are taken first)
                            Plan::Memo { wrap: None, keys: quote!({ let __kz_keys = #keys; move || __kz_keys }) }
                        } else {
                            Plan::Memo { wrap: Some(names), keys: quote!(|| #keys) }
                        }
                    }
                    // (stage 20) Kotlin's nullable lambda: the `Some` kept while what the closure captures is the same
                    _ if rewritten && shared_closure_in_some(v).is_some() => {
                        let closure = shared_closure_in_some(v).expect("a closure in a `Some`");
                        let (names, uncertain) = self.captures(closure);
                        let keys = self.keys(&names, uncertain);
                        // (a `move` one at the top moves what it captures: the keys are taken first, the arguments
                        // evaluated in order)
                        let wrap = (!(is_move(closure) && self.depth == 0)).then_some(names);
                        Plan::MemoValue { wrap, keys }
                    }
                    _ if capturing(v) => {
                        if (rewritten && !(is_move(v) && self.depth == 0)) || (is_move(v) && self.depth > 0) {
                            Plan::Wrap(self.captures(v).0)
                        } else {
                            Plan::Keep
                        }
                    }
                    // A closure given through a function of it alone (`measure_policy(move |…| …)`).
                    Expr::Call(inner)
                        if rewritten
                            && inner.args.len() == 1
                            && matches!(inner.args.first(), Some(Expr::Closure(_)))
                            && self.route(&inner.func, &inner.args) == Route::Keep =>
                    {
                        let (names, uncertain) = self.captures(&inner.args[0]);
                        let keys = self.keys(&names, uncertain);
                        Plan::Memo { wrap: None, keys: quote!({ let __kz_keys = #keys; move || __kz_keys }) }
                    }
                    // A kept closure parameter passed on: its identity.
                    Expr::Path(p)
                        if rewritten
                            && p.qself.is_none()
                            && p.path.get_ident().is_some_and(|i| self.kept_closure(&i.to_string())) =>
                    {
                        let rt = &self.rt;
                        let id = format_ident!("__kz_id_{}", p.path.get_ident().unwrap());
                        Plan::PassOn(quote!(move || (#rt::__private::IdKey(#id), ())))
                    }
                    _ => Plan::Keep,
                }
            })
            .collect()
    }

    /// Wraps what `plan` says; the keys of the memoized arguments.
    fn apply(&self, args: &mut Punctuated<Expr, Token![,]>, plan: Vec<Plan>) -> Vec<Option<Ts>> {
        let mut keys = Vec::new();
        for (a, p) in args.iter_mut().zip(plan) {
            let (wrap, k) = match p {
                Plan::Keep => (None, None),
                Plan::Wrap(names) => (Some(names), None),
                Plan::Memo { wrap, keys } => (wrap, Some(keys)),
                Plan::MemoValue { wrap, keys: memo_keys } => {
                    keys.push(None);
                    let rt = &self.rt;
                    let v = match named_arg_mut(a) {
                        Some(v) => v,
                        None => a,
                    };
                    // (the closure as visiting left it: one already wrapped — a `move` one inside another closure,
                    // given its clones there — is kept so)
                    if let Some(names) = wrap
                        && let Some(c) = shared_closure_in_some_mut(v)
                    {
                        make_move(c);
                        let taken = std::mem::replace(c, parse_quote!(()));
                        *c = self.wrap(taken, &names);
                    }
                    let span = v.span();
                    let taken = std::mem::replace(v, parse_quote!(()));
                    *v = parse_quote_spanned!(span=> #rt::__private::memo_value(#memo_keys, #taken));
                    continue;
                }
                Plan::PassOn(k) => {
                    keys.push(Some(k));
                    let rt = &self.rt;
                    let v = match named_arg_mut(a) {
                        Some(v) => v,
                        None => a,
                    };
                    *v = parse_quote!(#rt::__private::capture(&#v));
                    continue;
                }
            };
            keys.push(k);
            let Some(names) = wrap else { continue };
            let v = match named_arg_mut(a) {
                Some(v) => v,
                None => a,
            };
            make_move(v);
            let taken = std::mem::replace(v, parse_quote!(()));
            *v = self.wrap(taken, &names);
        }
        keys
    }

    /// `.name(v)` / `.__argN(v)` / `.__last(v)` for each argument (`.__kz_memo_name(keys, v)`, … for a memoized
    /// one; `.__kz_some_name(Some(…))`, … for one written `Some(…)`, memoized too; (stage 20) `.__kz_none_name(None)`,
    /// … for one written `None`).
    fn chain(args: &Punctuated<Expr, Token![,]>, keys: &[Option<Ts>]) -> Vec<Ts> {
        let n = args.len();
        let mut out = Vec::new();
        let mut position: usize = 0;
        for (k, a) in args.iter().enumerate() {
            let (setter, v) = if let Some((name, v)) = named_arg(a) {
                (name.clone(), v)
            } else if k == n - 1 && last_is_closure(a) {
                (format_ident!("__last", span = a.span()), a)
            } else {
                position += 1;
                (format_ident!("__arg{}", position - 1, span = a.span()), a)
            };
            out.push(match &keys[k] {
                Some(keys) => {
                    let twin = format_ident!("__kz_memo_{}", setter, span = setter.span());
                    quote_spanned!(a.span()=> .#twin(#keys, #v))
                }
                None if some_call(v) || memo_value_of(v).is_some_and(some_call) => {
                    let twin = format_ident!("__kz_some_{}", setter, span = setter.span());
                    quote_spanned!(a.span()=> .#twin(#v))
                }
                None if none_path(v) => {
                    let twin = format_ident!("__kz_none_{}", setter, span = setter.span());
                    quote_spanned!(a.span()=> .#twin(#v))
                }
                None => quote_spanned!(a.span()=> .#setter(#v)),
            });
        }
        out
    }
}

/// The methods of a state's handle: on a state variable (its value), a mistake of the handle's habits.
const HANDLE_METHODS: &[&str] =
    &["get", "set", "update", "with", "value", "set_value", "peek", "peek_with", "component1", "component2"];

/// Methods changing a value in place (std's collections and strings): on a state variable they would change a copy.
const MUTATORS: &[&str] = &[
    "push",
    "push_str",
    "push_back",
    "push_front",
    "pop",
    "pop_back",
    "pop_front",
    "insert",
    "remove",
    "swap_remove",
    "clear",
    "extend",
    "extend_from_slice",
    "truncate",
    "retain",
    "retain_mut",
    "sort",
    "sort_by",
    "sort_by_key",
    "sort_unstable",
    "sort_unstable_by",
    "sort_unstable_by_key",
    "append",
    "drain",
    "swap",
    "reverse",
    "dedup",
    "dedup_by",
    "dedup_by_key",
    "resize",
    "resize_with",
    "fill",
    "iter_mut",
    "get_mut",
    "as_mut",
    "split_off",
    "entry",
    "or_insert",
    "take",
    "replace",
    "get_or_insert",
    "get_or_insert_with",
];

/// `compile_error!(msg)` at `span`, as an expression.
fn error_at(span: proc_macro2::Span, msg: &str) -> Expr {
    parse_quote_spanned!(span=> ::core::compile_error!(#msg))
}

/// A compound assignment's operator (`+=`, …).
fn compound(op: &BinOp) -> bool {
    matches!(
        op,
        BinOp::AddAssign(_)
            | BinOp::SubAssign(_)
            | BinOp::MulAssign(_)
            | BinOp::DivAssign(_)
            | BinOp::RemAssign(_)
            | BinOp::BitXorAssign(_)
            | BinOp::BitAndAssign(_)
            | BinOp::BitOrAssign(_)
            | BinOp::ShlAssign(_)
            | BinOp::ShrAssign(_)
    )
}

/// `tokens` with every span made `span`.
fn respanned(tokens: Ts, span: proc_macro2::Span) -> Ts {
    tokens
        .into_iter()
        .map(|t| match t {
            TokenTree::Group(g) => {
                let mut group = proc_macro2::Group::new(g.delimiter(), respanned(g.stream(), span));
                group.set_span(span);
                TokenTree::Group(group)
            }
            mut t => {
                t.set_span(span);
                t
            }
        })
        .collect()
}

/// The names a method call on a value of type `t` reaches: its type's (a path's last segment, a trait object's or
/// `impl Trait`'s traits), through references and the pointers method calls see through (`Rc`, `Arc`, `Box`, `Pin`):
/// `&dyn StyleScope` → `StyleScope`; `Rc<dyn DateRangePickerState>` → `Rc`, `DateRangePickerState`.
fn receiver_heads(t: &Type) -> Vec<String> {
    fn walk(t: &Type, out: &mut Vec<String>) {
        match t {
            Type::Reference(r) => walk(&r.elem, out),
            Type::Paren(p) => walk(&p.elem, out),
            Type::Group(g) => walk(&g.elem, out),
            Type::TraitObject(o) => bounds(&o.bounds, out),
            Type::ImplTrait(i) => bounds(&i.bounds, out),
            Type::Path(p) => {
                let Some(last) = p.path.segments.last() else { return };
                out.push(last.ident.to_string());
                if ["Rc", "Arc", "Box", "Pin"].contains(&last.ident.to_string().as_str())
                    && let PathArguments::AngleBracketed(a) = &last.arguments
                {
                    for g in &a.args {
                        if let GenericArgument::Type(inner) = g {
                            walk(inner, out);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    fn bounds(b: &Punctuated<TypeParamBound, Token![+]>, out: &mut Vec<String>) {
        for b in b {
            if let TypeParamBound::Trait(t) = b
                && let Some(s) = t.path.segments.last()
            {
                out.push(s.ident.to_string());
            }
        }
    }
    let mut out = Vec::new();
    walk(t, &mut out);
    out
}

/// A closure, or one wrapped with its captures.
fn last_is_closure(e: &Expr) -> bool {
    match e {
        // (an async block: a trailing suspend lambda, `scope.launch(start = …, async move { … })`)
        Expr::Closure(_) | Expr::Async(_) => true,
        Expr::Block(b) => matches!(b.block.stmts.last(), Some(Stmt::Expr(Expr::Closure(_), None))),
        _ => false,
    }
}

impl VisitMut for Transformer {
    fn visit_block_mut(&mut self, b: &mut Block) {
        self.push_scope([]);
        for stmt in &mut b.stmts {
            match stmt {
                Stmt::Local(l) => {
                    let state = if self.plain { None } else { state_let(l) };
                    if let Some(init) = &mut l.init {
                        self.visit_expr_mut(&mut init.expr);
                        if let Some((_, diverge)) = &mut init.diverge {
                            self.visit_expr_mut(diverge);
                        }
                    }
                    match state {
                        // (the handle bound as it is, without `mut`: a state variable is set through it)
                        Some(name) => {
                            if let Pat::Ident(pi) = &mut l.pat {
                                pi.mutability = None;
                            }
                            self.bind(vec![name.clone()]);
                            self.states.last_mut().unwrap().insert(name);
                        }
                        None => self.bind_typed(&l.pat),
                    }
                }
                Stmt::Item(_) => {}
                _ => self.visit_stmt_mut(stmt),
            }
        }
        self.pop_scope();
    }

    fn visit_expr_closure_mut(&mut self, c: &mut ExprClosure) {
        self.push_scope([]);
        for p in &c.inputs {
            self.bind_typed(p);
        }
        self.depth += 1;
        self.visit_expr_mut(&mut c.body);
        self.depth -= 1;
        self.pop_scope();
    }

    fn visit_expr_for_loop_mut(&mut self, f: &mut ExprForLoop) {
        self.visit_expr_mut(&mut f.expr);
        let mut names = Vec::new();
        pattern_names(&f.pat, &mut names);
        self.push_scope(names);
        self.visit_block_mut(&mut f.body);
        self.pop_scope();
    }

    fn visit_expr_if_mut(&mut self, i: &mut ExprIf) {
        self.visit_expr_mut(&mut i.cond);
        let mut names = Vec::new();
        condition_names(&i.cond, &mut names);
        self.push_scope(names);
        self.visit_block_mut(&mut i.then_branch);
        self.pop_scope();
        if let Some((_, e)) = &mut i.else_branch {
            self.visit_expr_mut(e);
        }
    }

    fn visit_expr_while_mut(&mut self, w: &mut ExprWhile) {
        self.visit_expr_mut(&mut w.cond);
        let mut names = Vec::new();
        condition_names(&w.cond, &mut names);
        self.push_scope(names);
        self.visit_block_mut(&mut w.body);
        self.pop_scope();
    }

    fn visit_arm_mut(&mut self, a: &mut Arm) {
        let mut names = Vec::new();
        pattern_names(&a.pat, &mut names);
        self.push_scope(names);
        self.visit_pat_mut(&mut a.pat); // (a guard is in the pattern)
        self.visit_expr_mut(&mut a.body);
        self.pop_scope();
    }

    fn visit_stmt_mut(&mut self, stmt: &mut Stmt) {
        // (`state!(count)` as a statement, a block's value: the handle)
        if !self.plain
            && let Stmt::Macro(m) = stmt
            && let Some(handle) = self.state_handle(&m.mac)
        {
            let semi = m.semi_token;
            *stmt = Stmt::Expr(parse_quote!(::core::clone::Clone::clone(&#handle)), semi);
            return;
        }
        visit_mut::visit_stmt_mut(self, stmt);
    }

    fn visit_stmt_macro_mut(&mut self, m: &mut StmtMacro) {
        self.transform_macro(&mut m.mac);
    }

    fn visit_item_mut(&mut self, _: &mut Item) {
        // (items inside a body are their own: a nested #[kompozable] fn is expanded on its own)
    }

    fn visit_expr_mut(&mut self, e: &mut Expr) {
        let rt = self.rt.clone();
        if !self.plain && self.state_expr(e) {
            return;
        }
        match e {
            // In a restartable composable's body, `Rc::new(p)` of a kept closure parameter `p` (`Rc::new(on_click) as
            // Rc<dyn Fn()>`, what a `remember_updated_state!` or a node is given) is the one `Rc` the composable keeps
            // it as while its identity stays the same (`__kz_rc_p`), as Compose's memoized lambda is one instance: a
            // fresh `Rc` at every run would be a change each time (a `remember_updated_state!` read where it is set
            // would compose again and again).
            Expr::Call(c) if rc_new_of(c).is_some_and(|p| self.kept_closure(&p)) => {
                let rc = format_ident!(
                    "__kz_rc_{}",
                    rc_new_of(c).unwrap().trim_start_matches("r#"),
                    span = c.args[0].span()
                );
                *e = parse_quote_spanned!(c.span()=> ::core::clone::Clone::clone(&#rc));
            }
            Expr::Call(c) => {
                let kept = match self.call_name(&c.func) {
                    Some((name, pascal)) if !self.plain => {
                        let n = c.args.len();
                        let trailing = pascal
                            || c.args.iter().any(|a| named_arg(a).is_some())
                            || self.known.function_rewritten(&name, n, true);
                        self.sugar(false, &name, trailing, None, &mut c.args)
                    }
                    _ => vec![false; c.args.len()],
                };
                let route = self.route(&c.func, &c.args);
                let mut plan = self.plan(&c.args, route != Route::Keep);
                self.wrap_kept(&c.args, &kept, route != Route::Keep, &mut plan);
                self.visit_expr_mut(&mut c.func);
                self.visit_args(&mut c.args);
                let keys = self.apply(&mut c.args, plan);
                if matches!(route, Route::Keep | Route::Variant) {
                    return;
                }
                let Expr::Path(p) = &*c.func else { unreachable!() };
                let span = c.span();
                let links = Self::chain(&c.args, &keys);
                let path = &p.path;
                let dyn_args = path.segments.last().and_then(|s| self.known.trait_object_args(&s.ident.to_string()));
                *e = match route {
                    Route::Probe { named } => {
                        // (the probe and `named` at the call, so what rustc says of them is said there)
                        let probe = respanned(quote!(#rt::__private::Probe), span);
                        // ((stage 20) with the call's count of arguments: a positional call's take its parameters'
                        // types)
                        let count = c.args.len();
                        let builder = if named {
                            let open = respanned(quote!(#rt::__private::named), span);
                            quote_spanned!(span=> #open((&&#probe::<_, #count>(#path)).__kz_named()))
                        } else {
                            quote_spanned!(span=> (&&#probe::<_, #count>(#path)).__kz_builder())
                        };
                        parse_quote_spanned!(span=> {
                            #[allow(unused_imports)]
                            use #rt::__private::{ViaBuilder as _, ViaFn as _};
                            #builder
                        } #(#links)* .__call())
                    }
                    // (a function named as the trait it makes objects of, `#[named(dyn)]`: its builder the trait
                    // object's, `Name::…` being the trait's own items)
                    _ if dyn_args.is_some() => {
                        let args = dyn_args.unwrap_or(0);
                        // (a generic trait's arguments inferred: its builder is one instance's, `dyn Source<()>`)
                        let mut path = path.clone();
                        let last = path.segments.last_mut().expect("a segment");
                        if args > 0 && last.arguments.is_none() {
                            let holes = (0..args).map(|_| quote_spanned!(span=> _));
                            last.arguments = PathArguments::AngleBracketed(parse_quote_spanned!(span=> <#(#holes),*>));
                        }
                        parse_quote_spanned!(span=> <dyn #path>::__kz_builder() #(#links)* .__call())
                    }
                    _ => parse_quote_spanned!(span=> #path::__kz_builder() #(#links)* .__call()),
                };
            }
            Expr::MethodCall(m)
                if !self.plain && self.state_path(&m.receiver).is_some() && {
                    let name = m.method.to_string();
                    HANDLE_METHODS.contains(&name.as_str()) || MUTATORS.contains(&name.as_str())
                } =>
            {
                let state = self.state_path(&m.receiver).unwrap();
                let name = m.method.to_string();
                let msg = if HANDLE_METHODS.contains(&name.as_str()) {
                    format!(
                        "kompoz: `{state}` is a state variable: it is its value (`{state}`), set with `{state} = …` or `{state} += …`; `state!({state}).{name}(…)` calls the state's own `{name}`"
                    )
                } else {
                    format!(
                        "kompoz: `{state}.{name}(…)` would change a copy of the state variable's value (no reader would be told): `state!({state}).update(|v| {{ v.{name}(…); }})` changes it in place, `{state} = …` gives it a new one"
                    )
                };
                *e = error_at(m.method.span(), &msg);
            }
            Expr::MethodCall(m) => {
                let kept = if self.plain || is_raw(&m.method) || self.left.contains(&m.method.to_string()) {
                    vec![false; m.args.len()]
                } else {
                    let name = m.method.to_string();
                    let n = m.args.len();
                    let trailing =
                        m.args.iter().any(|a| named_arg(a).is_some()) || self.known.method_rewritten(&name, n, true);
                    // (a receiver bound with a written type: its own type's overloads)
                    let heads = match &*m.receiver {
                        Expr::Path(p) => p.path.get_ident().and_then(|i| self.binding_heads(&i.to_string())).cloned(),
                        _ => None,
                    };
                    self.sugar(true, &name, trailing, heads.as_deref(), &mut m.args)
                };
                let rewritten = self.method_rewritten(m);
                let mut plan = self.plan(&m.args, rewritten);
                self.wrap_kept(&m.args, &kept, rewritten, &mut plan);
                self.visit_expr_mut(&mut m.receiver);
                self.visit_args(&mut m.args);
                let keys = self.apply(&mut m.args, plan);
                if !rewritten {
                    return;
                }
                let span = m.span();
                let links = Self::chain(&m.args, &keys);
                let recv = &m.receiver;
                let kz_name = format_ident!("__kz_{}", m.method, span = m.method.span());
                // (stage 13 WP3) the method's type arguments go to its builder's entry: `g.kompozable_of::<T>(deep_links = …)`
                let turbofish = &m.turbofish;
                *e = parse_quote_spanned!(span=> #recv.#kz_name #turbofish() #(#links)* .__call());
            }
            Expr::Async(a) => {
                self.push_scope([]);
                self.depth += 1;
                self.visit_block_mut(&mut a.block);
                self.depth -= 1;
                self.pop_scope();
            }
            Expr::Macro(m) => self.transform_macro(&mut m.mac),
            _ => visit_mut::visit_expr_mut(self, e),
        }
    }
}
