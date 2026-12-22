//! Calls' lambda arguments and state variables: what an argument given to a lambda parameter is (its `Form`), the
//! call sugar and lambdas wrapped with their captures, and states read and written through their handles.

use super::*;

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
pub(super) fn state_let(l: &Local) -> Option<String> {
    let Pat::Ident(pi) = &l.pat else { return None };
    let init = l.init.as_ref()?;
    let written = pi.mutability.is_some_and(|m| m.span.source_text().is_none_or(|t| t == "mut"));
    (written && pi.by_ref.is_none() && pi.subpat.is_none() && init.diverge.is_none() && makes_state(&init.expr))
        .then(|| pi.ident.to_string())
}

impl Transformer {
    /// A call's function as the index names it (and whether it is PascalCase): a name, or one on a path of
    /// modules; not a raw one, nor one `plain(…)` lists.
    pub(super) fn call_name(&self, func: &Expr) -> Option<(String, bool)> {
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
    pub(super) fn sugar(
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
    pub(super) fn wrap_kept(
        &self,
        args: &Punctuated<Expr, Token![,]>,
        kept: &[bool],
        rewritten: bool,
        plan: &mut [Plan],
    ) {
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
    pub(super) fn visit_args(&mut self, args: &mut Punctuated<Expr, Token![,]>) {
        for a in args.iter_mut() {
            match named_arg_mut(a) {
                Some(v) => self.visit_expr_mut(v),
                None => self.visit_expr_mut(a),
            }
        }
    }

    /// `state!(name)` of a state variable: its handle's name.
    pub(super) fn state_handle(&self, m: &Macro) -> Option<Ident> {
        if m.path.segments.len() != 1 || m.path.segments[0].ident != "state" {
            return None;
        }
        let i: Ident = syn::parse2(m.tokens.clone()).ok()?;
        self.is_state(&i.to_string()).then_some(i)
    }

    /// A state variable's reads and writes: `count` → `count.get()`, `count = v` → `count.set(v)`, `count += v` →
    /// `count.update(…)`, `state!(count)` → the handle; what can't be (`&mut count`, `count.x = v`) an error. Whether
    /// `e` was one (and is done).
    pub(super) fn state_expr(&mut self, e: &mut Expr) -> bool {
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
