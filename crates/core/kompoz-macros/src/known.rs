//! What a body's calls are known to call: the API index's items that count in the crate being compiled (see
//! `api_index`), and the `#[named]`/`#[kompozable]` items defined in the body itself.

use crate::api_index::{self, Entry, Kind, LambdaParam, LambdaShape, Scope};
use std::collections::HashMap;
use std::sync::OnceLock;
use syn::visit::{self, Visit};
use syn::*;

/// (stage 20 WP-IDX) The index: the fragments (`kompoz-index/macros.txt`) of the packages the crate being compiled
/// depends on (itself included, its dependencies' and theirs, third parties' too; kompoz-api-index's
/// `discover::current`), merged in the index's order, once per process. (stage 20) What it depends on, never more:
/// what a crate can call is in a package it depends on, and that is all its build can always tell (a downloaded
/// crate's build can't find the app it is built for, and one target directory may build it for several apps), so
/// a crate expands the same wherever and whenever it is compiled. A call of a method of an index's name the receiver
/// of which the macros can't tell goes through a builder (`.map({ it * it })`, `constraints.offset(…)`): a method
/// of that name without defaults in a package the caller depends on has one by its own package's fragment (its
/// `builder` lines, which `cargo xtask kotlin-index` writes from every package's names). A library's fragment changes
/// with its sources only, which rebuild what depends on it.
fn index() -> Result<&'static [Entry]> {
    static PARSED: OnceLock<std::result::Result<Vec<Entry>, String>> = OnceLock::new();
    // (stage 20) The graph's KompozR libraries declare the core they work with (`[package.metadata.kompoz] core`):
    // one this core (the macros' version is the core's) isn't is said once, at the crate's first expansion, before
    // the errors a library built for another core would bring.
    static VERSIONS: OnceLock<std::result::Result<(), String>> = OnceLock::new();
    static TOLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let versions = VERSIONS.get_or_init(|| match kompoz_api_index::discover::current() {
        Ok(found) => {
            let dirs: Vec<(String, std::path::PathBuf)> =
                found.iter().map(|f| (f.package.clone(), f.dir.clone())).collect();
            kompoz_api_index::compat::check_dirs(&dirs, env!("CARGO_PKG_VERSION"))
        }
        Err(_) => Ok(()),
    });
    if let Err(e) = versions
        && !TOLD.swap(true, std::sync::atomic::Ordering::Relaxed)
    {
        return Err(Error::new(proc_macro2::Span::call_site(), format!("kompoz: {e}")));
    }
    match PARSED.get_or_init(|| kompoz_api_index::discover::current().map_err(str::to_string).and_then(merged)) {
        Ok(entries) => Ok(entries),
        Err(e) => Err(Error::new(proc_macro2::Span::call_site(), format!("kompoz: {e}"))),
    }
}

/// The macros' fragments of `packages`, merged: sorted as one index's lines are, each once.
fn merged(packages: &[kompoz_api_index::discover::Found]) -> std::result::Result<Vec<Entry>, String> {
    let mut all = Vec::new();
    for p in packages {
        let Some(path) = p.fragment(kompoz_api_index::MACROS) else { continue };
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        all.extend(api_index::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?);
    }
    all.sort_by(|a, b| a.sort_key().cmp(&b.sort_key()));
    all.dedup();
    Ok(all)
}

/// Whether the index has a method named `name` (of any type, in any crate). The macros rewrite a method call by its
/// name (they don't know the receiver's type), so a method of that name without defaults gets a builder too: a call
/// of it rewritten for another type's method (a scope's `group.weight(modifier, 1.0)` beside foundation's
/// `Modifier.weight(weight, fill = true)`) goes through its own builder (where it is another package's name, its
/// package's fragment says so: a `builder` line).
pub(crate) fn indexed_method(name: &str) -> Result<bool> {
    Ok(index()?.iter().any(|e| matches!(e.kind, Kind::Method | Kind::Builder) && e.name == name))
}

/// A function's or method's parameters: what it is, whether each has a default, and whether one is `#[memoized]`.
#[derive(Clone)]
struct Shape {
    kind: Kind,
    defaults: Vec<bool>,
    memoized: bool,
    /// A method's owner: the type of its impl (`None` for a blanket impl, any type) and the trait of a
    /// `#[named(trait …)]` one.
    owner: Option<(Option<String>, Option<String>)>,
    /// (stage 20) The parameter a trailing closure goes to where it is one before the last (`trailing.rs`).
    trailing: Option<usize>,
}

impl Shape {
    /// Whether a call of it with `n` positional arguments goes through its builder: they are more than its
    /// parameters without a default (what its plain form takes), or it has a `#[memoized]` parameter (the builder
    /// gives a closure its identity), and they fill every one of those in its builder ([`Shape::fills`]).
    fn rewritten(&self, n: usize, last_closure: bool) -> bool {
        let required = self.defaults.iter().filter(|d| !**d).count();
        (n > required || (self.memoized && n > 0)) && self.fills(n, last_closure)
    }

    /// Whether `n` positional arguments (the last a closure, which goes to the trailing closure's parameter — the
    /// last one taking a closure, else the last —, if `last_closure`) fill every parameter without a default in its
    /// builder, each once, and are no more than its parameters.
    fn fills(&self, n: usize, last_closure: bool) -> bool {
        let total = self.defaults.len();
        if n > total {
            return false;
        }
        let mut given = vec![false; total];
        let in_order = if last_closure { n - 1 } else { n };
        given[..in_order].iter_mut().for_each(|g| *g = true);
        if last_closure {
            let at = self.trailing.unwrap_or(total - 1);
            if given[at] {
                return false;
            }
            given[at] = true;
        }
        self.defaults.iter().zip(&given).all(|(d, g)| *d || *g)
    }
}

/// The functions and methods with named, defaulted parameters a body's calls may call.
#[derive(Clone, Default)]
pub(crate) struct Known {
    functions: HashMap<String, Vec<Shape>>,
    methods: HashMap<String, Vec<Shape>>,
    /// The API's supertypes of each type (the index's `super` lines).
    supers: HashMap<String, Vec<String>>,
    /// The `#[named(dyn)]` functions: named as the trait they make objects of, their builders the trait object's
    /// (`<dyn BottomAppBarState>::__kz_builder()`), and how many type arguments the trait takes.
    of_trait_objects: HashMap<String, usize>,
    /// The functions' parameters that take lambdas (the index's `lambdas` lines, the body's own items): each
    /// overload's count of parameters and lambda parameters.
    fn_lambdas: HashMap<String, Vec<(usize, Vec<LambdaParam>)>>,
    /// The same for methods.
    /// Each with its owner (as [`Shape`]'s; `None`: a body's impl, any receiver), so a receiver of a known type picks
    /// its own type's overload.
    method_lambdas: HashMap<String, Vec<(usize, Vec<LambdaParam>, Option<(Option<String>, Option<String>)>)>>,
}

/// Which parameter of a call an argument goes to.
#[derive(Clone, Copy)]
pub(crate) enum ArgOf<'a> {
    /// `name = value`.
    Named(&'a str),
    /// The `n`th positional one (counted from 0).
    Position(usize),
    /// The last parameter (a builder's trailing lambda).
    Last,
}

impl Known {
    /// The index's items that count in the crate cargo is compiling (`CARGO_PKG_NAME`, `CARGO_CRATE_NAME`).
    pub(crate) fn for_crate() -> Result<Known> {
        let package = std::env::var("CARGO_PKG_NAME").unwrap_or_default();
        let krate = std::env::var("CARGO_CRATE_NAME").unwrap_or_default();
        // (made once a process for each crate — a crate's every expansion reads the same — and cloned)
        type Cache = std::sync::Mutex<HashMap<(String, String), Known>>;
        static CACHE: OnceLock<Cache> = OnceLock::new();
        let cache = CACHE.get_or_init(Default::default);
        let key = (package, krate);
        if let Some(k) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
            return Ok(k.clone());
        }
        let known = Known::build(&key.0, &key.1)?;
        cache.lock().unwrap_or_else(|e| e.into_inner()).insert(key, known.clone());
        Ok(known)
    }

    fn build(package: &str, krate: &str) -> Result<Known> {
        let mut known = Known::default();
        let entries: Vec<&Entry> = index()?.iter().filter(|e| e.scope.includes(package, krate)).collect();
        // (a function of this crate's own target hides a library's of its name, for what its parameters take:
        // `Label` of a test beside material3's)
        let own: std::collections::HashSet<&str> = entries
            .iter()
            .filter(|e| e.scope != Scope::All && matches!(e.kind, Kind::Fn | Kind::Kompozable | Kind::Lambdas))
            .map(|e| e.name.as_str())
            .collect();
        let hidden = |e: &Entry| e.scope == Scope::All && own.contains(e.name.as_str());
        // (a function of a name another of which takes no lambdas where it does: none of them takes Kotlin's
        // forms — which one a call calls isn't known)
        let mut disagreeing = std::collections::HashSet::new();
        let lambda_lines: std::collections::HashSet<(&str, &str, &Scope)> = entries
            .iter()
            .filter(|l| l.kind == Kind::Lambdas)
            .map(|l| (l.name.as_str(), l.owner.as_str(), &l.scope))
            .collect();
        for e in entries.iter().filter(|e| matches!(e.kind, Kind::Fn | Kind::Kompozable) && !hidden(e)) {
            if !lambda_lines.contains(&(e.name.as_str(), e.owner.as_str(), &e.scope)) {
                disagreeing.insert(e.name.clone());
            }
        }
        for e in entries {
            if e.kind == Kind::Builder {
                continue;
            }
            if e.kind == Kind::Super {
                known.supers.entry(e.name.clone()).or_default().push(e.owner.clone());
                continue;
            }
            if matches!(e.kind, Kind::Lambdas | Kind::MethodLambdas) {
                if e.kind == Kind::Lambdas && (hidden(e) || disagreeing.contains(&e.name)) {
                    continue;
                }
                if e.kind == Kind::Lambdas {
                    known.fn_lambdas.entry(e.name.clone()).or_default().push((e.params, e.lambdas.clone()));
                } else {
                    let owner = Some(owner_of(&e.owner));
                    known.method_lambdas.entry(e.name.clone()).or_default().push((e.params, e.lambdas.clone(), owner));
                }
                continue;
            }
            let owner = (e.kind == Kind::Method).then(|| owner_of(&e.owner));
            known.add(e.kind, &e.name, e.defaults.clone(), e.has_memoized(), owner, e.trailing);
            if let Some(args) = e.trait_object_args() {
                known.of_trait_objects.insert(e.name.clone(), args);
            }
        }
        Ok(known)
    }

    fn add(
        &mut self,
        kind: Kind,
        name: &str,
        defaults: Vec<bool>,
        memoized: bool,
        owner: Option<(Option<String>, Option<String>)>,
        trailing: Option<usize>,
    ) {
        let map = if kind == Kind::Method { &mut self.methods } else { &mut self.functions };
        map.entry(name.to_string()).or_default().push(Shape { kind, defaults, memoized, owner, trailing });
    }

    /// The `#[named(type)]` functions a caller names (`types(Note(rrd), …)`: the Kotlin syntax's classes of another
    /// block or file of the crate, which the API index doesn't list): their builders reached through their types;
    /// `dyn Name(d)` (`dyn Name<_>(d)` for a generic interface) a `#[named(dyn)]` one's (a Kotlin function named as
    /// an interface), through the trait's object.
    pub(crate) fn add_types(&mut self, types: &[TypeFn]) {
        for t in types {
            let name = t.name.to_string();
            self.add(Kind::Fn, &name, t.defaults.clone(), false, None, None);
            if let Some(args) = t.trait_object_args {
                self.of_trait_objects.insert(name, args);
            }
        }
    }

    /// The lambda the parameter an argument goes to takes (its shape, and whether it is kept: `'static`), when
    /// every overload of the function (`method`: the method) of that name that has that parameter agrees it takes
    /// one, and one does.
    ///
    /// `heads`: a method's receiver's type names when known (a binding's written type): only overloads its type (or
    /// a supertype) owns count.
    pub(crate) fn lambda_param(
        &self,
        method: bool,
        name: &str,
        arg: ArgOf<'_>,
        heads: Option<&[String]>,
    ) -> Option<(LambdaShape, bool)> {
        let overloads: Vec<(usize, &Vec<LambdaParam>)> = if method {
            let all = heads.map(|h| self.with_supers(h));
            self.method_lambdas
                .get(name)?
                .iter()
                .filter(|(_, _, owner)| match (&all, owner) {
                    (Some(all), Some((Some(ty), tr))) => {
                        all.contains(ty) || tr.as_ref().is_some_and(|t| all.contains(t))
                    }
                    _ => true,
                })
                .map(|(count, params, _)| (*count, params))
                .collect()
        } else {
            self.fn_lambdas.get(name)?.iter().map(|(count, params)| (*count, params)).collect()
        };
        let mut found: Option<(LambdaShape, bool)> = None;
        for (count, params) in overloads {
            let p = params.iter().find(|p| match arg {
                ArgOf::Named(n) => p.name == n.trim_start_matches("r#"),
                ArgOf::Position(i) => p.position == i,
                ArgOf::Last => p.position + 1 == count,
            });
            let Some(p) = p else { continue };
            match &mut found {
                None => found = Some((p.shape, p.kept)),
                Some((shape, kept)) => {
                    if *shape != p.shape {
                        return None;
                    }
                    *kept |= p.kept;
                }
            }
        }
        found
    }

    /// Where the `k`th of `n` positional arguments of a plain call (not through the builder) goes: a `#[named]`
    /// function's (method's) plain form takes its parameters without a default, in order; else the `k`th.
    pub(crate) fn plain_position(&self, method: bool, name: &str, k: usize, n: usize) -> usize {
        let map = if method { &self.methods } else { &self.functions };
        let shape = map.get(name).and_then(|s| s.iter().find(|s| s.defaults.iter().filter(|d| !**d).count() == n));
        match shape {
            Some(s) => s.defaults.iter().enumerate().filter(|(_, d)| !**d).nth(k).map_or(k, |(i, _)| i),
            None => k,
        }
    }

    /// Whether a receiver of a type whose names are `heads` (its type and what it holds as a pointer: see
    /// `Transformer::receiver_heads`) may have the `#[named]` method `name`: one of them, or a supertype of one, is
    /// its owner's type or trait, or the method is a blanket impl's.
    pub(crate) fn may_own(&self, name: &str, heads: &[String]) -> bool {
        let all = self.with_supers(heads);
        self.methods.get(name).is_none_or(|shapes| {
            shapes.iter().any(|s| match &s.owner {
                None | Some((None, _)) => true,
                Some((Some(ty), tr)) => all.contains(ty) || tr.as_ref().is_some_and(|t| all.contains(t)),
            })
        })
    }

    /// `heads` and their supertypes, transitively.
    fn with_supers(&self, heads: &[String]) -> Vec<String> {
        let mut all: Vec<String> = heads.to_vec();
        let mut k = 0;
        while k < all.len() {
            if let Some(s) = self.supers.get(&all[k]) {
                for t in s {
                    if !all.contains(t) {
                        all.push(t.clone());
                    }
                }
            }
            k += 1;
        }
        all
    }

    /// Adds the `#[named]` and `#[kompozable]` functions and `#[named]` impls' methods defined in a body, at any
    /// depth.
    pub(crate) fn add_items_in_block(&mut self, b: &Block) {
        Items(self).visit_block(b);
    }

    /// The same in an expression (`kompozable_lambda!`'s).
    pub(crate) fn add_items_in_expr(&mut self, e: &Expr) {
        Items(self).visit_expr(e);
    }

    /// Whether a call of the function `name` with `n` positional arguments (see `Shape::rewritten`) goes through
    /// its builder.
    pub(crate) fn function_rewritten(&self, name: &str, n: usize, last_closure: bool) -> bool {
        self.functions.get(name).is_some_and(|s| s.iter().any(|s| s.rewritten(n, last_closure)))
    }

    /// The same for a method.
    pub(crate) fn method_rewritten(&self, name: &str, n: usize, last_closure: bool) -> bool {
        self.methods.get(name).is_some_and(|s| s.iter().any(|s| s.rewritten(n, last_closure)))
    }

    /// Whether `name` is a `#[named]` function that isn't a composable (and nothing of its name is one): its
    /// builder is reached through its type (`Name::__kz_builder()`), a composable's through its marker.
    pub(crate) fn is_plain_function(&self, name: &str) -> bool {
        self.functions
            .get(name)
            .is_some_and(|s| s.iter().any(|s| s.kind == Kind::Fn) && !s.iter().any(|s| s.kind == Kind::Kompozable))
    }

    /// Whether the plain function `name`'s builder is reached through the object of the trait of its name
    /// (`#[named(dyn)]`: `<dyn Name>::__kz_builder()`), and then how many type arguments the trait takes.
    pub(crate) fn trait_object_args(&self, name: &str) -> Option<usize> {
        self.of_trait_objects.get(name).copied()
    }
}

/// What `add_items_in_*` walks with.
struct Items<'k>(&'k mut Known);

impl<'ast> Visit<'ast> for Items<'_> {
    fn visit_item_fn(&mut self, f: &'ast ItemFn) {
        let kind = if has_attr(&f.attrs, "kompozable") {
            Some(Kind::Kompozable)
        } else if has_attr(&f.attrs, "named") {
            Some(Kind::Fn)
        } else {
            None
        };
        if let Some(kind) = kind {
            let name = f.sig.ident.to_string();
            self.0.add(kind, &name, defaults(&f.sig), has_memoized(&f.sig), None, trailing_of(&f.sig, None));
            // (the body's own function: it is the one its calls call)
            let lambdas = lambda_params(&f.sig, None);
            self.0.fn_lambdas.insert(name.trim_start_matches("r#").to_string(), vec![(f.sig.inputs.len(), lambdas)]);
            if kind == Kind::Fn && named_dyn(&f.attrs) {
                self.0.of_trait_objects.insert(name, crate::trait_object_args(&f.sig));
            }
        }
        visit::visit_item_fn(self, f);
    }
    fn visit_item_impl(&mut self, i: &'ast ItemImpl) {
        if has_attr(&i.attrs, "named") {
            for item in &i.items {
                if let ImplItem::Fn(m) = item {
                    let lambdas = lambda_params(&m.sig, Some(&i.generics));
                    if !lambdas.is_empty() {
                        let count = m.sig.inputs.iter().filter(|a| matches!(a, FnArg::Typed(_))).count();
                        let name = m.sig.ident.to_string().trim_start_matches("r#").to_string();
                        self.0.method_lambdas.entry(name).or_default().push((count, lambdas, None));
                    }
                    let (defaults, memoized) = (defaults(&m.sig), has_memoized(&m.sig));
                    if defaults.contains(&true) || memoized {
                        let generic = i
                            .generics
                            .type_params()
                            .any(|p| matches!(&*i.self_ty, Type::Path(t) if t.path.is_ident(&p.ident)));
                        let ty = (!generic).then(|| self_type_name(&i.self_ty));
                        let tr = named_trait_name(&i.attrs);
                        let trailing = trailing_of(&m.sig, Some(&i.generics));
                        let name = m.sig.ident.to_string();
                        self.0.add(Kind::Method, &name, defaults, memoized, Some((ty, tr)), trailing);
                    }
                }
            }
        }
        visit::visit_item_impl(self, i);
    }
}

/// (stage 20) The parameter a call's trailing closure goes to where it is one before the last (`trailing.rs`).
pub(crate) fn trailing_of(sig: &Signature, outer: Option<&Generics>) -> Option<usize> {
    let n = sig.inputs.iter().filter(|a| matches!(a, FnArg::Typed(_))).count();
    crate::trailing::last_lambda(sig, outer).filter(|t| t + 1 < n)
}

/// The parameters of `sig` that take a lambda as written: `impl Fn…`/`FnMut`/`FnOnce`, `impl Future`, or a type
/// parameter bound by one (`outer`: an impl's generics) — what the index's writer lists of a function, but a fun
/// interface's closure (which needs the crate's traits).
pub(crate) fn lambda_params(sig: &Signature, outer: Option<&Generics>) -> Vec<LambdaParam> {
    let mut generic: HashMap<String, Vec<TypeParamBound>> = HashMap::new();
    for g in [Some(&sig.generics), outer].into_iter().flatten() {
        for p in g.type_params() {
            generic.entry(p.ident.to_string()).or_default().extend(p.bounds.iter().cloned());
        }
        for pred in g.where_clause.iter().flat_map(|w| &w.predicates) {
            if let WherePredicate::Type(pt) = pred
                && let Type::Path(tp) = &pt.bounded_ty
                && let Some(i) = tp.path.get_ident()
            {
                generic.entry(i.to_string()).or_default().extend(pt.bounds.iter().cloned());
            }
        }
    }
    let mut out = Vec::new();
    let typed = sig.inputs.iter().filter_map(|a| match a {
        FnArg::Typed(pt) => Some(pt),
        FnArg::Receiver(_) => None,
    });
    for (position, pt) in typed.enumerate() {
        let Pat::Ident(name) = &*pt.pat else { continue };
        let bounds: Vec<TypeParamBound> = match &*pt.ty {
            Type::ImplTrait(it) => it.bounds.iter().cloned().collect(),
            Type::Path(tp) if tp.qself.is_none() => match tp.path.get_ident().and_then(|i| generic.get(&i.to_string()))
            {
                Some(b) => b.clone(),
                None => continue,
            },
            _ => continue,
        };
        let kept = bounds.iter().any(|b| matches!(b, TypeParamBound::Lifetime(l) if l.ident == "static"));
        let shape = bounds.iter().find_map(|b| {
            let TypeParamBound::Trait(t) = b else { return None };
            let seg = t.path.segments.last()?;
            match seg.ident.to_string().as_str() {
                "Future" => Some(LambdaShape::Future),
                "Fn" | "FnMut" | "FnOnce" => {
                    let PathArguments::Parenthesized(args) = &seg.arguments else { return None };
                    let n = args.inputs.len();
                    Some(match &args.output {
                        ReturnType::Default => LambdaShape::Unit(n),
                        ReturnType::Type(_, t) if matches!(&**t, Type::Tuple(u) if u.elems.is_empty()) => {
                            LambdaShape::Unit(n)
                        }
                        ReturnType::Type(_, t) => {
                            let future = match &**t {
                                Type::ImplTrait(it) => it.bounds.iter().any(|b| {
                                    matches!(b, TypeParamBound::Trait(t)
                                        if t.path.segments.last().is_some_and(|s| s.ident == "Future"))
                                }),
                                _ => false,
                            };
                            if future { LambdaShape::Suspend(n) } else { LambdaShape::Value(n) }
                        }
                    })
                }
                _ => None,
            }
        });
        if let Some(shape) = shape {
            let name = name.ident.to_string().trim_start_matches("r#").to_string();
            out.push(LambdaParam { position, name, shape, kept });
        }
    }
    out
}

/// A method's owner from its index line's owner field (`<file> <Type>[ as <Trait>]`, `{T}` a blanket impl's type,
/// `dyn X` a trait object's): the type's name (none for a blanket impl) and the trait.
fn owner_of(field: &str) -> (Option<String>, Option<String>) {
    let rest = field.split_once(' ').map_or("", |(_, r)| r);
    let (ty, tr) = match rest.split_once(" as ") {
        Some((ty, tr)) => (ty, Some(tr.trim().to_string())),
        None => (rest, None),
    };
    let ty = ty.trim();
    let ty = (!ty.starts_with('{')).then(|| ty.rsplit(' ').next().unwrap_or(ty).to_string());
    (ty, tr)
}

/// The name of an impl's type as the index writes it: its last path segment (a trait object's trait).
fn self_type_name(t: &Type) -> String {
    match t {
        Type::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default(),
        Type::Reference(r) => self_type_name(&r.elem),
        Type::TraitObject(o) => o
            .bounds
            .iter()
            .find_map(|b| match b {
                TypeParamBound::Trait(t) => t.path.segments.last().map(|s| s.ident.to_string()),
                _ => None,
            })
            .unwrap_or_default(),
        _ => String::new(),
    }
}

/// The trait of `#[named(trait Name)]`.
fn named_trait_name(attrs: &[Attribute]) -> Option<String> {
    let a = attrs.iter().find(|a| a.path().segments.last().is_some_and(|s| s.ident == "named"))?;
    let tokens = a.meta.require_list().ok()?.tokens.to_string();
    let rest = tokens.trim().strip_prefix("trait")?;
    rest.split_whitespace().next().map(|s| s.trim_matches(|c: char| !c.is_alphanumeric() && c != '_').to_string())
}

/// Whether `attrs` hold `#[named(dyn)]`.
fn named_dyn(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|a| {
        a.path().segments.last().is_some_and(|s| s.ident == "named")
            && a.meta.require_list().is_ok_and(|l| l.tokens.to_string().trim() == "dyn")
    })
}

/// Whether `attrs` hold `#[name]` or `#[name(…)]` (by the path's last segment: `#[kompoz_runtime::named]` too).
fn has_attr(attrs: &[Attribute], name: &str) -> bool {
    attrs.iter().any(|a| a.path().segments.last().is_some_and(|s| s.ident == name))
}

/// Whether each parameter (not the receiver) has a `#[default(…)]`.
fn defaults(sig: &Signature) -> Vec<bool> {
    sig.inputs
        .iter()
        .filter_map(|arg| match arg {
            FnArg::Typed(pt) => Some(pt.attrs.iter().any(|a| a.path().is_ident("default"))),
            FnArg::Receiver(_) => None,
        })
        .collect()
}

/// Whether a parameter has `#[memoized]`.
fn has_memoized(sig: &Signature) -> bool {
    sig.inputs.iter().any(|arg| match arg {
        FnArg::Typed(pt) => pt.attrs.iter().any(|a| a.path().is_ident("memoized")),
        FnArg::Receiver(_) => false,
    })
}

/// A `#[named(type)]` function a caller names, and which of its parameters have a default: `Note(rrd)` (`r` one
/// without, `d` one with, as the index's letters; `Note()` none), or a `#[named(dyn)]` one (`dyn Greeter(d)`, of a
/// generic trait `dyn Source<_>(rd)`).
pub(crate) struct TypeFn {
    pub name: Ident,
    pub defaults: Vec<bool>,
    /// A `#[named(dyn)]` one's: how many type arguments its trait takes.
    pub trait_object_args: Option<usize>,
}

impl syn::parse::Parse for TypeFn {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        let of_trait_object = input.parse::<Option<Token![dyn]>>()?.is_some();
        let name: Ident = input.parse()?;
        let mut args = 0;
        if of_trait_object && input.peek(Token![<]) {
            input.parse::<Token![<]>()?;
            loop {
                input.parse::<Token![_]>()?;
                args += 1;
                if input.parse::<Option<Token![,]>>()?.is_none() {
                    break;
                }
            }
            input.parse::<Token![>]>()?;
        }
        let trait_object_args = of_trait_object.then_some(args);
        let inner;
        parenthesized!(inner in input);
        let defaults = if inner.is_empty() {
            Vec::new()
        } else {
            let letters: Ident = inner.parse()?;
            let text = letters.to_string();
            if !text.chars().all(|c| c == 'r' || c == 'd') {
                return Err(Error::new(letters.span(), "kompoz: a parameter is `r` (no default) or `d` (a default)"));
            }
            text.chars().map(|c| c == 'd').collect()
        };
        Ok(TypeFn { name, defaults, trait_object_args })
    }
}

/// `types(A(rd), B())` (in `#[kompozable(…)]`), or the same and a `,` opening `named_args!`, `kompozable_block!`
/// and `kompozable_lambda!`.
pub(crate) fn parse_types(input: syn::parse::ParseStream) -> Result<Vec<TypeFn>> {
    let inner;
    parenthesized!(inner in input);
    Ok(syn::punctuated::Punctuated::<TypeFn, Token![,]>::parse_terminated(&inner)?.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace() -> Vec<kompoz_api_index::discover::Found> {
        kompoz_api_index::discover::in_tree(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.."))
    }

    #[test]
    fn the_checked_in_fragments_are_as_the_writer_writes_them() {
        let mut n = 0;
        for p in workspace() {
            let Some(path) = p.fragment(kompoz_api_index::MACROS) else { continue };
            let text = std::fs::read_to_string(&path).unwrap();
            let entries = api_index::parse(&text).unwrap();
            assert_eq!(api_index::render(&entries), text, "{}", path.display());
            n += 1;
        }
        assert!(n > 40, "the workspace's macros fragments: {n}");
    }

    /// The fragments merged are one index: sorted, each line once (a supertype two crates say), the API's names in
    /// it (foundation's `absolute_padding`, material3's `Text`, the media player's lambdas).
    #[test]
    fn fragments_merge_into_one_index() {
        let all = merged(&workspace()).unwrap();
        assert!(all.windows(2).all(|w| w[0].sort_key() < w[1].sort_key()));
        assert!(all.iter().any(|e| e.kind == Kind::Method && e.name == "absolute_padding"));
        assert!(all.iter().any(|e| e.kind == Kind::Kompozable && e.name == "Text"));
        // (only foundation's: a crate that doesn't depend on material3 doesn't know its `Text`)
        let foundation: Vec<_> = workspace().into_iter().filter(|p| p.package == "kompoz-foundation").collect();
        let some = merged(&foundation).unwrap();
        assert!(
            some.iter().any(|e| e.name == "absolute_padding")
                && !some.iter().any(|e| e.owner.contains("kompoz-material3"))
        );
    }

    #[test]
    fn a_call_overflows_where_its_builder_gets_every_parameter_without_a_default() {
        let shape = |p: &str| Shape {
            kind: Kind::Method,
            defaults: p.chars().map(|c| c.eq_ignore_ascii_case(&'d')).collect(),
            memoized: p.contains(['R', 'D']),
            owner: None,
            trailing: None,
        };
        // `copy(alpha = …, red = …)`: one or two given in order.
        assert!(shape("dd").rewritten(1, false) && shape("dd").rewritten(2, false));
        assert!(!shape("dd").rewritten(0, false) && !shape("dd").rewritten(3, false));
        // `translate(left = 0, top = 0, block)`: the block given last, a closure; not as the plain call takes it.
        assert!(shape("ddr").rewritten(3, true) && shape("ddr").rewritten(2, true));
        assert!(!shape("ddr").rewritten(2, false) && !shape("ddr").rewritten(1, true));
        // `background(color, shape = …)`.
        assert!(shape("rd").rewritten(2, false) && !shape("rd").rewritten(1, false));
        // `LocalX.provides_computed(|s| …)`: a memoized closure, through the builder (its plain form all it takes).
        assert!(shape("R").rewritten(1, true) && !shape("R").rewritten(0, false) && !shape("R").rewritten(2, true));
        // `Layout(modifier, policy, content)`-like: a memoized parameter left to its default, or given.
        assert!(shape("dDr").rewritten(1, true) && shape("dDr").rewritten(3, true));
        assert!(!shape("dDr").rewritten(2, false));
        // ((stage 20) `DropdownMenuItem(text, on_click, modifier = …)`: the trailing closure goes to `on_click`, the
        // last parameter taking one; never to a parameter a positional argument fills)
        let item = Shape { trailing: Some(1), ..shape("rrd") };
        assert!(item.fills(2, true) && !item.fills(3, true) && !item.fills(1, true));
        assert!(Shape { trailing: Some(0), ..shape("dd") }.rewritten(1, true));
        assert!(!Shape { trailing: Some(0), ..shape("rd") }.fills(2, true));
    }
}
