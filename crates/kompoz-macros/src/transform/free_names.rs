//! The names a closure or async block uses without binding them (what it captures): a syntax visitor over its
//! body, with the names inside macros' tokens and format strings.

use super::*;

/// The identifiers a closure or async block uses that it doesn't bind itself: candidates for its captures. A name
/// bound inside it hides an outer one only after its binding and within its scope (`let w = w.get();` uses the
/// outer `w`, then hides it below). Inside macros (`format!`, `vec!`) every identifier counts, and the `{name}` of a
/// format string.
pub(super) struct FreeNames {
    pub(super) used: HashSet<String>,
    /// Where each was first used (what an error about its capture points at).
    pub(super) spans: std::collections::HashMap<String, proc_macro2::Span>,
    /// The names bound inside it, by scope (innermost last), as the walk reaches them.
    scopes: Vec<HashSet<String>>,
    /// Names only seen as what is called (`f(…)`): functions, not captures, where locals aren't known.
    pub(super) called: HashSet<String>,
    /// Inside macros whose arguments aren't expressions: every identifier.
    pub(super) raw: HashSet<String>,
}

impl FreeNames {
    pub(super) fn new() -> FreeNames {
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
pub(super) fn format_names(literal: &str, out: &mut HashSet<String>) {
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
