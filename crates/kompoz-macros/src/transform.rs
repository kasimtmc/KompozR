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
//!   the last parameter (Kotlin's trailing lambda);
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

/// The identifiers a closure or async block uses that it doesn't bind itself: candidates for its captures. A name
/// bound inside it hides an outer one only after its binding and within its scope (`let w = w.get();` uses the
/// outer `w`, then hides it below). Inside macros (`format!`, `vec!`) every identifier counts, and the `{name}` of a
/// format string.
struct FreeNames {
    used: HashSet<String>,
    /// Where each was first used (what an error about its capture points at).
    spans: std::collections::HashMap<String, proc_macro2::Span>,
    /// The names bound inside it, by scope (innermost last), as the walk reaches them.
    scopes: Vec<HashSet<String>>,
    /// Names only seen as what is called (`f(…)`): functions, not captures, where locals aren't known.
    called: HashSet<String>,
    /// Inside macros whose arguments aren't expressions: every identifier.
    raw: HashSet<String>,
}

impl FreeNames {
    fn new() -> FreeNames {
        FreeNames {
            used: HashSet::new(),
            spans: Default::default(),
            scopes: vec![HashSet::new()],
            called: HashSet::new(),
            raw: HashSet::new(),
        }
    }

    fn bound(&self, name: &str) -> bool {
        self.scopes.iter().any(|s| s.contains(name))
    }

    /// `name`, used here: free unless bound in a scope around this use.
    fn use_name(&mut self, name: String, span: Option<proc_macro2::Span>) {
        if self.bound(&name) {
            return;
        }
        if let Some(span) = span {
            self.spans.entry(name.clone()).or_insert(span);
        }
        self.used.insert(name);
    }

    fn bind_pattern(&mut self, p: &Pat) {
        let mut names = Vec::new();
        pattern_names(p, &mut names);
        self.scopes.last_mut().unwrap().extend(names);
    }

    /// An `if`'s or `while`'s condition, in the scope its `let`s bind into: each `let`'s value read before its
    /// pattern binds, left to right through `&&`.
    fn condition(&mut self, e: &Expr) {
        match e {
            Expr::Let(l) => {
                self.visit_expr(&l.expr);
                self.bind_pattern(&l.pat);
            }
            Expr::Binary(b) if matches!(b.op, BinOp::And(_)) => {
                self.condition(&b.left);
                self.condition(&b.right);
            }
            Expr::Paren(p) => self.condition(&p.expr),
            _ => self.visit_expr(e),
        }
    }

    /// Walks `f` in a scope of its own, `names` bound in it.
    fn scoped(&mut self, names: Vec<String>, f: impl FnOnce(&mut Self)) {
        self.scopes.push(names.into_iter().collect());
        f(self);
        self.scopes.pop();
    }
}

impl<'ast> Visit<'ast> for FreeNames {
    fn visit_expr_path(&mut self, p: &'ast ExprPath) {
        if p.qself.is_none()
            && p.path.leading_colon.is_none()
            && let Some(i) = p.path.get_ident()
        {
            self.use_name(i.to_string(), Some(i.span()));
        }
        visit::visit_expr_path(self, p);
    }
    fn visit_block(&mut self, b: &'ast Block) {
        self.scoped(Vec::new(), |me| {
            for stmt in &b.stmts {
                match stmt {
                    // The initializer sees the names around it; the pattern binds after it.
                    Stmt::Local(l) => {
                        if let Some(init) = &l.init {
                            me.visit_expr(&init.expr);
                            if let Some((_, diverge)) = &init.diverge {
                                me.visit_expr(diverge);
                            }
                        }
                        me.bind_pattern(&l.pat);
                    }
                    Stmt::Item(_) => {}
                    _ => me.visit_stmt(stmt),
                }
            }
        });
    }
    fn visit_expr_closure(&mut self, c: &'ast ExprClosure) {
        let mut names = Vec::new();
        for p in &c.inputs {
            pattern_names(p, &mut names);
        }
        self.scoped(names, |me| me.visit_expr(&c.body));
    }
    fn visit_arm(&mut self, a: &'ast Arm) {
        let mut names = Vec::new();
        pattern_names(&a.pat, &mut names);
        self.scoped(names, |me| {
            me.visit_pat(&a.pat); // (a guard is in the pattern)
            me.visit_expr(&a.body);
        });
    }
    fn visit_expr_for_loop(&mut self, f: &'ast ExprForLoop) {
        self.visit_expr(&f.expr);
        let mut names = Vec::new();
        pattern_names(&f.pat, &mut names);
        self.scoped(names, |me| me.visit_block(&f.body));
    }
    fn visit_expr_if(&mut self, i: &'ast ExprIf) {
        // (the condition's `let`s bind for what follows them in it and for the then branch — not for their own
        // values: `if let Some(a) = a` uses the outer `a`)
        self.scoped(Vec::new(), |me| {
            me.condition(&i.cond);
            me.visit_block(&i.then_branch);
        });
        if let Some((_, e)) = &i.else_branch {
            self.visit_expr(e);
        }
    }
    fn visit_expr_while(&mut self, w: &'ast ExprWhile) {
        self.scoped(Vec::new(), |me| {
            me.condition(&w.cond);
            me.visit_block(&w.body);
        });
    }
    fn visit_expr_let(&mut self, l: &'ast ExprLet) {
        // (its pattern's names are bound by the `if`/`while` around it)
        self.visit_expr(&l.expr);
    }
    fn visit_expr_call(&mut self, c: &'ast ExprCall) {
        if let Expr::Path(p) = &*c.func
            && let Some(i) = p.path.get_ident()
        {
            if !self.bound(&i.to_string()) {
                self.called.insert(i.to_string());
            }
        } else {
            self.visit_expr(&c.func);
        }
        for a in &c.args {
            // (`name = value`: the name is a parameter's, not a local)
            self.visit_expr(named_arg(a).map_or(a, |(_, v)| v));
        }
    }
    fn visit_expr_method_call(&mut self, m: &'ast ExprMethodCall) {
        self.visit_expr(&m.receiver);
        for a in &m.args {
            self.visit_expr(named_arg(a).map_or(a, |(_, v)| v));
        }
    }
    fn visit_macro(&mut self, m: &'ast Macro) {
        match Punctuated::<Expr, Token![,]>::parse_terminated.parse2(m.tokens.clone()) {
            Ok(args) => {
                for a in &args {
                    if let Expr::Lit(ExprLit { lit: Lit::Str(s), .. }) = a {
                        let mut names = HashSet::new();
                        format_names(&format!("{:?}", s.value()), &mut names);
                        for n in names {
                            self.use_name(n, None);
                        }
                    }
                    self.visit_expr(a);
                }
            }
            Err(_) => {
                let mut names = HashSet::new();
                tokens_names(m.tokens.clone(), &mut names);
                for n in names {
                    if !self.bound(&n) {
                        self.raw.insert(n);
                    }
                }
            }
        }
    }
    fn visit_expr_struct(&mut self, s: &'ast ExprStruct) {
        // `Point { x, y }`: the shorthand fields use locals.
        for f in &s.fields {
            if let (Member::Named(n), None) = (&f.member, &f.colon_token) {
                self.use_name(n.to_string(), Some(n.span()));
            }
        }
        visit::visit_expr_struct(self, s);
    }
}

fn tokens_names(tokens: Ts, out: &mut HashSet<String>) {
    for t in tokens {
        match t {
            TokenTree::Ident(i) => {
                out.insert(i.to_string());
            }
            TokenTree::Group(g) => tokens_names(g.stream(), out),
            TokenTree::Literal(l) => format_names(&l.to_string(), out),
            TokenTree::Punct(_) => {}
        }
    }
}

/// The `{name}` and `{name:…}` of a format string.
fn format_names(literal: &str, out: &mut HashSet<String>) {
    if !literal.ends_with('"') {
        return;
    }
    let chars: Vec<char> = literal.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '{' {
            if chars.get(i + 1) == Some(&'{') {
                i += 2;
                continue;
            }
            let start = i + 1;
            let mut j = start;
            while j < chars.len() && (chars[j].is_alphanumeric() || chars[j] == '_') {
                j += 1;
            }
            if j > start && matches!(chars.get(j), Some('}') | Some(':')) && !chars[start].is_ascii_digit() {
                out.insert(chars[start..j].iter().collect());
            }
            i = j;
        } else {
            i += 1;
        }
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
    /// one; `.__kz_some_name(Some(…))`, … for one written `Some(…)`).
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
                None if some_call(v) => {
                    let twin = format_ident!("__kz_some_{}", setter, span = setter.span());
                    quote_spanned!(a.span()=> .#twin(#v))
                }
                None => quote_spanned!(a.span()=> .#setter(#v)),
            });
        }
        out
    }
}

impl Transformer {
    /// Macros whose arguments are expressions (`format!`, `vec!`, …): what is in them is a body too.
    fn transform_macro(&mut self, mac: &mut Macro) {
        let name = mac.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default();
        let exprs = [
            "vec",
            "format",
            "println",
            "print",
            "eprintln",
            "eprint",
            "write",
            "writeln",
            "panic",
            "assert",
            "assert_eq",
            "assert_ne",
            "debug_assert",
            "dbg",
            // (the runtime's macros of a value: `mutable_state_of!(TextFieldValue(text, range))`)
            "mutable_state_of",
            "remember_updated_state",
        ];
        // (the kt shims' macros the Kotlin syntax writes — `kt::safe!(a, |it| …)`, `kt::flatten!(…)`,
        // `kt::template!(…)` —: of expressions, whose calls are a composable body's as any)
        let segments: Vec<String> = mac.path.segments.iter().map(|s| s.ident.to_string()).collect();
        let kt = segments.len() >= 2
            && segments[segments.len() - 2] == "kt"
            && matches!(name.as_str(), "safe" | "flatten" | "template");
        if !exprs.contains(&name.as_str()) && !kt && !FORMAT_MACROS.contains(&name.as_str()) {
            return;
        }
        if let Ok(mut items) = Punctuated::<Expr, Token![,]>::parse_terminated.parse2(mac.tokens.clone()) {
            // (a format string's `{count}` of a state variable: its value, as a named argument)
            if !self.plain && FORMAT_MACROS.contains(&name.as_str()) {
                let given: HashSet<String> =
                    items.iter().filter_map(|a| named_arg(a).map(|(n, _)| n.to_string())).collect();
                let format = items.iter().find_map(|a| match a {
                    Expr::Lit(ExprLit { lit: Lit::Str(s), .. }) => Some(s.clone()),
                    _ => None,
                });
                if let Some(f) = format {
                    let mut names = HashSet::new();
                    format_names(&format!("{:?}", f.value()), &mut names);
                    let mut names: Vec<String> =
                        names.into_iter().filter(|n| self.is_state(n) && !given.contains(n)).collect();
                    names.sort();
                    for n in names {
                        let i = name_ident(&n, f.span());
                        items.push(parse_quote_spanned!(f.span()=> #i = #i));
                    }
                }
            }
            for i in items.iter_mut() {
                // (`name = value`: the name is the format's, not a local)
                match named_arg_mut(i) {
                    Some(v) => self.visit_expr_mut(v),
                    None => self.visit_expr_mut(i),
                }
            }
            mac.tokens = quote!(#items);
        }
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

/// Macros of a format string (its `{name}`s name locals).
const FORMAT_MACROS: &[&str] = &[
    "format",
    "print",
    "println",
    "eprint",
    "eprintln",
    "write",
    "writeln",
    "panic",
    "format_args",
    "todo",
    "unimplemented",
    "unreachable",
    "assert",
    "assert_eq",
    "assert_ne",
    "debug_assert",
    "debug_assert_eq",
    "debug_assert_ne",
];

/// Macros of statements (giving `()`): a lambda giving `()` takes one as its body (`on_click = println!("…")`).
const STATEMENT_MACROS: &[&str] = &[
    "print",
    "println",
    "eprint",
    "eprintln",
    "panic",
    "todo",
    "unimplemented",
    "unreachable",
    "assert",
    "assert_eq",
    "assert_ne",
    "debug_assert",
    "debug_assert_eq",
    "debug_assert_ne",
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

/// A block whose value is a closure or an async block (`{ let c = c.clone(); move || c.go() }`): a lambda as it is
/// (what was written before the braces were a lambda's body; a lambda can't usefully give one).
fn block_of_lambda(b: &Block) -> bool {
    matches!(b.stmts.last(), Some(Stmt::Expr(e, None)) if capturing(e))
}

/// The last name of a macro's path.
fn macro_name(m: &Macro) -> String {
    m.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default()
}

/// What an argument given to a parameter taking a lambda is.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Form {
    /// The value it is: a closure, an async block, a path (`on_click = handler`), a block giving a closure, or (for
    /// a lambda giving `()`) a call — Kotlin's rule: a call is its value unless in braces.
    Value,
    /// A call's value given to a lambda giving `()`: its value, checked not to be `()` (the braces left out).
    Checked,
    /// The lambda's body: a block (Kotlin's `{ … }`), an assignment (`count += 1`), a statement's macro or loop
    /// for a lambda giving `()`, and anything but a value of the forms above for a calculation (a free function's
    /// closure of no parameters giving a value: `remember(mutable_state_of(0))`).
    Body,
}

/// What `e` is given to a lambda of `shape`; `calculation`: a free function's (not a method's), where a closure of
/// no parameters giving a value takes any expression as its body.
fn form(e: &Expr, shape: LambdaShape, calculation: bool) -> Form {
    match e {
        Expr::Closure(_) | Expr::Async(_) | Expr::Path(_) => Form::Value,
        Expr::Block(b) if block_of_lambda(&b.block) => Form::Value,
        // (a block giving a name or a clone of one, `{ let c = on_click.clone(); c }`: a lambda giving `()` can't
        // usefully end so — it is the value it was before)
        Expr::Block(b)
            if matches!(shape, LambdaShape::Unit(_))
                && matches!(b.block.stmts.last(), Some(Stmt::Expr(t, None)) if matches!(t, Expr::Path(_)) || lambda_like(t)) =>
        {
            Form::Value
        }
        Expr::Block(_) | Expr::Assign(_) => Form::Body,
        Expr::Binary(b) if compound(&b.op) => Form::Body,
        Expr::Paren(p) => form(&p.expr, shape, calculation),
        _ => match shape {
            LambdaShape::Value(0) if calculation && !lambda_like(e) => Form::Body,
            LambdaShape::Unit(_) => match e {
                Expr::Macro(m) if STATEMENT_MACROS.contains(&macro_name(&m.mac).as_str()) => Form::Body,
                Expr::ForLoop(_) | Expr::While(_) | Expr::Loop(_) => Form::Body,
                // (a call given a closure makes one: `on_click = remember_lambda(|| …)`, a value as it is)
                Expr::Call(c) if !c.args.iter().any(capturing) => Form::Checked,
                Expr::MethodCall(m) if !m.args.iter().any(capturing) => Form::Checked,
                _ => Form::Value,
            },
            _ => Form::Value,
        },
    }
}

/// What is likely a lambda already, given to a calculation (whose value may be anything: `KompozitionLocalProvider`'s
/// content, `key`'s): a reference (`&*content`, a `&F` is a closure), a field (`self.content`), a clone or a
/// borrow of one (`content.clone()`, `Rc::clone(&c)`, `c.as_ref()`) — given as it is, not made a lambda giving it.
fn lambda_like(e: &Expr) -> bool {
    match e {
        Expr::Reference(_) | Expr::Field(_) | Expr::Unary(ExprUnary { op: UnOp::Deref(_), .. }) => true,
        Expr::MethodCall(m) => {
            matches!(m.method.to_string().as_str(), "clone" | "as_ref" | "borrow" | "to_owned" | "as_deref")
        }
        Expr::Call(c) => matches!(&*c.func, Expr::Path(p)
            if p.path.segments.last().is_some_and(|s| s.ident == "clone")),
        Expr::Paren(p) => lambda_like(&p.expr),
        _ => false,
    }
}

/// Whether `e` makes a state (`mutable_state_of(0)`, `mutable_int_state_of(0)`, `derived_state_of(…)`,
/// `remember(…)` of one, `flow.collect_as_state()`, `animate_float_as_state(…)`, `produce_state(…)`): what a
/// `let mut` binds as a state variable.
fn makes_state(e: &Expr) -> bool {
    fn maker(name: &str) -> bool {
        (name.starts_with("mutable_") && name.contains("state_of") && !name.contains("list") && !name.contains("map"))
            || name.starts_with("derived_state_of")
            || name.ends_with("_as_state")
            || name.starts_with("produce_state")
    }
    /// A lazily made state: `|| mutable_state_of(0)`, `{ …; mutable_state_of(0) }`, or the call itself.
    fn lazily(e: &Expr) -> bool {
        match e {
            Expr::Closure(c) => lazily(&c.body),
            Expr::Block(b) => matches!(b.block.stmts.last(), Some(Stmt::Expr(t, None)) if lazily(t)),
            Expr::Paren(p) => lazily(&p.expr),
            e => makes_state(e),
        }
    }
    match e {
        Expr::Call(c) => {
            let Expr::Path(p) = &*c.func else { return false };
            let Some(last) = p.path.segments.last() else { return false };
            let name = last.ident.to_string();
            maker(&name) || (name.starts_with("remember") && c.args.last().is_some_and(lazily))
        }
        Expr::MethodCall(m) => {
            let name = m.method.to_string();
            name.ends_with("_as_state") || (name.starts_with("remember") && m.args.last().is_some_and(lazily))
        }
        Expr::Macro(m) => macro_name(&m.mac) == "mutable_state_of",
        Expr::Paren(p) => makes_state(&p.expr),
        _ => false,
    }
}

/// `let mut name = <a state>` (no type written, no `else`): a state variable's name.
///
/// The `mut` written so in the source: code generated with spans of another text — the Kotlin syntax's, whose `var s
/// = remember { mutableStateOf(0) }` is the state object, `s.value` — makes no state variable. (Where the source's
/// text isn't known, as in an IDE's expansion, a `let mut` is taken as written.)
fn state_let(l: &Local) -> Option<String> {
    let Pat::Ident(pi) = &l.pat else { return None };
    let init = l.init.as_ref()?;
    let written = pi.mutability.is_some_and(|m| m.span.source_text().is_none_or(|t| t == "mut"));
    (written && pi.by_ref.is_none() && pi.subpat.is_none() && init.diverge.is_none() && makes_state(&init.expr))
        .then(|| pi.ident.to_string())
}

impl Transformer {
    /// A call's function as the index names it (and whether it is PascalCase): a name, or one on a path of
    /// modules; not a raw one, nor one `plain(…)` lists.
    fn call_name(&self, func: &Expr) -> Option<(String, bool)> {
        let Expr::Path(p) = func else { return None };
        if p.qself.is_some() || !module_path(&p.path) {
            return None;
        }
        let seg = p.path.segments.last()?;
        let name = seg.ident.to_string();
        if is_raw(&seg.ident) || self.left.contains(&name) {
            return None;
        }
        let pascal = is_pascal(&name) && !name.ends_with("_async");
        Some((name, pascal))
    }

    /// Kotlin's lambda forms in a call's arguments made closures (`on_click = { … }`, `on_click = count += 1`,
    /// `remember(mutable_state_of(0))`), by what the index says the parameters take; `trailing`: a builder's call,
    /// whose last positional lambda goes to the last parameter. Which arguments were made a lambda that is kept
    /// (`'static`: made `move`, its captures cloned, where the call isn't rewritten).
    fn sugar(
        &self,
        method: bool,
        name: &str,
        trailing: bool,
        heads: Option<&[String]>,
        args: &mut Punctuated<Expr, Token![,]>,
    ) -> Vec<bool> {
        let n = args.len();
        let args_positional = args.iter().filter(|a| named_arg(a).is_none()).count();
        let mut kept = vec![false; n];
        let mut position = 0;
        for (k, a) in args.iter_mut().enumerate() {
            let named = named_arg(a).map(|(n, _)| n.to_string());
            let found = match &named {
                Some(pname) => self.known.lambda_param(method, name, ArgOf::Named(pname), heads),
                None => {
                    // (a plain call of a `#[named]` function takes its parameters without a default)
                    let positional = args_positional;
                    let own = if trailing {
                        ArgOf::Position(position)
                    } else {
                        ArgOf::Position(self.known.plain_position(method, name, position, positional))
                    };
                    position += 1;
                    // (a builder's last positional lambda: the last parameter's, Kotlin's trailing lambda)
                    let last = (trailing && k + 1 == n)
                        .then(|| self.known.lambda_param(method, name, ArgOf::Last, heads))
                        .flatten()
                        .filter(|(shape, _)| form(a, *shape, !method) == Form::Body);
                    last.or_else(|| self.known.lambda_param(method, name, own, heads))
                }
            };
            let v = match named_arg_mut(a) {
                Some(v) => v,
                None => a,
            };
            let Some((shape, keep)) = found else { continue };
            match form(v, shape, !method) {
                Form::Value => {}
                // (only a named argument's: a positional call's value is too often what another function of the
                // name takes, `Label("hi".into())`, and its check would take the type it is inferred from)
                Form::Checked if named.is_none() => {}
                Form::Checked => {
                    let rt = &self.rt;
                    let span = v.span();
                    let call = std::mem::replace(v, parse_quote!(()));
                    *v = parse_quote_spanned!(span=> {
                        let __kz_lambda_arg = #call;
                        {
                            #[allow(unused_imports)]
                            use #rt::__private::{LambdaArgUnit as _, LambdaArgValue as _};
                            #rt::__private::lambda_arg_check((&#rt::__private::LambdaArg(&__kz_lambda_arg)).__kz_lambda_arg());
                        }
                        __kz_lambda_arg
                    });
                }
                Form::Body => {
                    let body = std::mem::replace(v, parse_quote!(()));
                    *v = self.lambda_of(body, shape);
                    kept[k] = keep;
                }
            }
        }
        kept
    }

    /// `body` (a block's statements, or an expression) made a lambda of `shape`.
    fn lambda_of(&self, body: Expr, shape: LambdaShape) -> Expr {
        let span = body.span();
        let mut block: Block = match body {
            Expr::Block(b) if b.label.is_none() && b.attrs.is_empty() => b.block,
            Expr::Paren(p) if matches!(&*p.expr, Expr::Block(_)) => return self.lambda_of(*p.expr, shape),
            e => Block { brace_token: Default::default(), stmts: vec![Stmt::Expr(e, None)] },
        };
        // (a lambda giving `()` gives it whatever its last expression is, as Kotlin's `Unit` lambdas do)
        if let LambdaShape::Unit(_) = shape {
            match block.stmts.last_mut() {
                Some(Stmt::Expr(_, semi @ None)) => *semi = Some(Default::default()),
                Some(Stmt::Macro(m)) if m.semi_token.is_none() => m.semi_token = Some(Default::default()),
                _ => {}
            }
        }
        let params = |n: usize| -> Option<Ts> {
            match n {
                0 => Some(quote_spanned!(span=> ||)),
                1 => Some(quote_spanned!(span=> |#[allow(unused_variables)] it|)),
                _ => None,
            }
        };
        let many = |n: usize| {
            error_at(
                span,
                &format!(
                    "kompoz: this lambda takes {n} parameters: name them, `|a, b| …` (braces alone are a lambda of none, or of one named `it`)"
                ),
            )
        };
        match shape {
            LambdaShape::Future => parse_quote_spanned!(span=> async #block),
            LambdaShape::Unit(n) | LambdaShape::Value(n) => match params(n) {
                Some(p) => parse_quote_spanned!(span=> #p #block),
                None => many(n),
            },
            // (a suspending lambda: a future made at each call, with clones of what it captures, as Kotlin's
            // coroutines share them)
            LambdaShape::Suspend(n) => match params(n) {
                Some(p) => {
                    let future: Expr = parse_quote_spanned!(span=> async move #block);
                    let (mut names, _) = self.captures(&future);
                    names.retain(|(n, _)| n != "it");
                    let made = self.wrap(future, &names);
                    parse_quote_spanned!(span=> #p #made)
                }
                None => many(n),
            },
        }
    }

    /// In a call that isn't rewritten, the lambdas made of Kotlin's forms that are kept: `move`, capturing clones
    /// (`derived_state_of(seconds.get() / 60)`, `scope.launch({ … })`), as a rewritten call's are.
    fn wrap_kept(&self, args: &Punctuated<Expr, Token![,]>, kept: &[bool], rewritten: bool, plan: &mut [Plan]) {
        if rewritten {
            return;
        }
        for ((a, k), p) in args.iter().zip(kept).zip(plan.iter_mut()) {
            if *k && matches!(p, Plan::Keep) {
                let v = named_arg(a).map_or(a, |(_, v)| v);
                *p = Plan::Wrap(self.captures(v).0);
            }
        }
    }

    /// A call's arguments: a named one's value (its name is the parameter's, not a local).
    fn visit_args(&mut self, args: &mut Punctuated<Expr, Token![,]>) {
        for a in args.iter_mut() {
            match named_arg_mut(a) {
                Some(v) => self.visit_expr_mut(v),
                None => self.visit_expr_mut(a),
            }
        }
    }

    /// `state!(name)` of a state variable: its handle's name.
    fn state_handle(&self, m: &Macro) -> Option<Ident> {
        if m.path.segments.len() != 1 || m.path.segments[0].ident != "state" {
            return None;
        }
        let i: Ident = syn::parse2(m.tokens.clone()).ok()?;
        self.is_state(&i.to_string()).then_some(i)
    }

    /// A state variable's reads and writes: `count` → `count.get()`, `count = v` → `count.set(v)`, `count += v` →
    /// `count.update(…)`, `state!(count)` → the handle; what can't be (`&mut count`, `count.x = v`) an error. Whether
    /// `e` was one (and is done).
    fn state_expr(&mut self, e: &mut Expr) -> bool {
        let span = e.span();
        match e {
            Expr::Path(_) => {
                let Some(i) = self.state_path(e) else { return false };
                *e = parse_quote_spanned!(span=> #i.get());
            }
            Expr::Macro(m) => {
                let Some(i) = self.state_handle(&m.mac) else { return false };
                *e = parse_quote_spanned!(span=> ::core::clone::Clone::clone(&#i));
            }
            Expr::Assign(a) => {
                if let Some(i) = self.state_path(&a.left) {
                    self.visit_expr_mut(&mut a.right);
                    let v = &a.right;
                    *e = parse_quote_spanned!(span=> #i.set(#v));
                } else if let Some(i) = self.state_base(&a.left) {
                    let msg = format!(
                        "kompoz: this would change a part of a copy of the state variable `{i}`'s value: `{i} = …` gives it a new value, `state!({i}).update(|v| …)` changes it in place"
                    );
                    *e = error_at(a.left.span(), &msg);
                } else {
                    return false;
                }
            }
            Expr::Binary(b) if compound(&b.op) => {
                if let Some(i) = self.state_path(&b.left) {
                    self.visit_expr_mut(&mut b.right);
                    let (op, v) = (&b.op, &b.right);
                    *e = parse_quote_spanned!(span=> {
                        let __kz_by = #v;
                        #i.update(move |__kz_value| *__kz_value #op __kz_by)
                    });
                } else if let Some(i) = self.state_base(&b.left) {
                    let msg = format!(
                        "kompoz: this would change a part of a copy of the state variable `{i}`'s value: `{i} = …` gives it a new value, `state!({i}).update(|v| …)` changes it in place"
                    );
                    *e = error_at(b.left.span(), &msg);
                } else {
                    return false;
                }
            }
            Expr::Reference(r) if r.mutability.is_some() => {
                let Some(i) = self.state_path(&r.expr).or_else(|| self.state_base(&r.expr)) else { return false };
                let msg = format!(
                    "kompoz: `&mut` of the state variable `{i}` would borrow a copy of its value: `state!({i}).update(|v| …)` changes it in place"
                );
                *e = error_at(span, &msg);
            }
            Expr::Struct(st) => {
                // (`Point { count }`: the field's value is the state variable's)
                for f in st.fields.iter_mut() {
                    if let (Member::Named(n), None) = (&f.member, &f.colon_token)
                        && self.is_state(&n.to_string())
                    {
                        f.colon_token = Some(Default::default());
                    }
                }
                return false;
            }
            _ => return false,
        }
        true
    }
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
                        let builder = if named {
                            let open = respanned(quote!(#rt::__private::named), span);
                            quote_spanned!(span=> #open((&&#probe(#path)).__kz_named()))
                        } else {
                            quote_spanned!(span=> (&&#probe(#path)).__kz_builder())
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
