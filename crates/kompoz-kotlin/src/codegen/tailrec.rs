//! (stage 16) Kotlin's `tailrec fun`: its calls of itself in tail position are a loop, as Kotlin's compiler makes
//! them — the parameters reassigned and the body run again —, so a deep recursion takes no stack.
//!
//! ```text
//! tailrec fun gcd(a: Int, b: Int): Int = if (b == 0) a else gcd(b, a % b)
//!   →  fun gcd(a: Int, b: Int): Int {
//!          var a: Int = a; var b: Int = b
//!          __kz_tailrec@ while (true) {
//!              if (b == 0) return a else { val __kz_tr0 = b; val __kz_tr1 = a % b; a = __kz_tr0; b = __kz_tr1;
//!                  continue@__kz_tailrec }
//!          }
//!          throw IllegalStateException()   // (never reached: Rust's type of the loop)
//!      }
//! ```
//!
//! A tail call is one a `return` gives, the expression body is, the last statement of a `Unit` function's body is,
//! or an `if`/`when` branch in such a place ends with; its arguments are evaluated in their written order, the
//! defaults of the parameters not given after (seeing the new values of the earlier ones, as Kotlin's). A call
//! elsewhere (in a `try`, a lambda, an argument, another receiver's) stays a recursive call: Kotlin warns of those
//! and doesn't optimize them either.

use crate::ast::*;
use crate::pos::Loc;

const LABEL: &str = "__kz_tailrec";

/// The function with its tail calls a loop (and no `tailrec` modifier); the same function when it has none.
pub(crate) fn rewrite(f: &Function) -> Function {
    let mut g = f.clone();
    g.modifiers.list.retain(|m| m.kind != ModifierKind::Tailrec);
    let Some(body) = &f.body else { return g };
    // (a recursive expression body has its type written: Kotlin can't infer it through itself)
    let unit = match &f.result {
        Some(t) => t.simple_name().is_some_and(|n| n == "Unit") && !t.nullable,
        None => matches!(body, FunctionBody::Block(_)),
    };
    let cx = Cx { f, counter: std::cell::Cell::new(0), found: std::cell::Cell::new(false) };
    let loc = f.loc;
    let mut inner = match body {
        FunctionBody::Expr(e) => cx.tail(e, unit),
        FunctionBody::Block(b) => cx.block(b, unit),
    };
    if !cx.found.get() || f.params.iter().any(|p| p.ty.is_none()) {
        return g;
    }
    // (a `Unit` function's body run to its end: the loop left)
    let jumps = |s: &Stmt| {
        matches!(&s.kind, StmtKind::Expr(Expr { kind: ExprKind::Continue { .. } | ExprKind::Return { .. }, .. }))
    };
    if unit && !inner.last().is_some_and(jumps) {
        inner.push(stmt(ExprKind::Return { label: None, value: None }, loc));
    }
    let mut stmts: Vec<Stmt> = f
        .params
        .iter()
        .map(|p| Stmt {
            kind: StmtKind::Decl(Decl::Property(Box::new(Property {
                annotations: Vec::new(),
                modifiers: Modifiers::default(),
                mutability: Mutability::Var,
                type_params: Vec::new(),
                receiver: None,
                binding: Binding::Name(p.name.clone()),
                ty: p.ty.clone(),
                constraints: Vec::new(),
                init: PropertyInit::Value(name(&p.name.name, p.name.loc)),
                getter: None,
                setter: None,
                loc: p.loc,
            }))),
            loc: p.loc,
        })
        .collect();
    stmts.push(Stmt {
        kind: StmtKind::While {
            label: Some(ident(LABEL, loc)),
            condition: Expr { kind: ExprKind::Bool(true), loc },
            body: Block { stmts: inner, braced: true, loc },
        },
        loc,
    });
    if !unit {
        // (Rust's `while true` has a value of its own: never reached, as the loop only returns)
        stmts.push(stmt(ExprKind::Throw(Box::new(call("IllegalStateException", Vec::new(), loc))), loc));
    }
    g.body = Some(FunctionBody::Block(Block { stmts, braced: true, loc: body_loc(body) }));
    g
}

struct Cx<'a> {
    f: &'a Function,
    counter: std::cell::Cell<usize>,
    found: std::cell::Cell<bool>,
}

impl Cx<'_> {
    /// A block whose last statement is in tail position when `tail_last` (a `Unit` function's), its `return`s too.
    fn block(&self, b: &Block, tail_last: bool) -> Vec<Stmt> {
        let n = b.stmts.len();
        let mut out = Vec::new();
        for (k, s) in b.stmts.iter().enumerate() {
            let last = k + 1 == n;
            match &s.kind {
                StmtKind::Expr(e) if last && tail_last => out.extend(self.tail_stmt(e, true)),
                StmtKind::Expr(e) => out.extend(self.tail_stmt(e, false)),
                StmtKind::While { label, condition, body } => out.push(Stmt {
                    kind: StmtKind::While {
                        label: label.clone(),
                        condition: condition.clone(),
                        body: self.inner_block(body),
                    },
                    loc: s.loc,
                }),
                StmtKind::DoWhile { label, body, condition } => out.push(Stmt {
                    kind: StmtKind::DoWhile {
                        label: label.clone(),
                        body: self.inner_block(body),
                        condition: condition.clone(),
                    },
                    loc: s.loc,
                }),
                StmtKind::For { label, binding, ty, iterable, body } => out.push(Stmt {
                    kind: StmtKind::For {
                        label: label.clone(),
                        binding: binding.clone(),
                        ty: ty.clone(),
                        iterable: iterable.clone(),
                        body: self.inner_block(body),
                    },
                    loc: s.loc,
                }),
                _ => out.push(s.clone()),
            }
        }
        out
    }

    /// A block not in tail position (a loop's body): only its `return`s.
    fn inner_block(&self, b: &Block) -> Block {
        Block { stmts: self.block(b, false), braced: b.braced, loc: b.loc }
    }

    /// An expression statement: a `return` of a tail call (or the tail call itself, `tail`), an `if`/`when` whose
    /// branches end so.
    fn tail_stmt(&self, e: &Expr, tail: bool) -> Vec<Stmt> {
        match &e.kind {
            ExprKind::Return { label: None, value: Some(v) } => self.tail(v, false),
            ExprKind::If { condition, then, otherwise } => vec![stmt(
                ExprKind::If {
                    condition: condition.clone(),
                    then: Block { stmts: self.block(then, tail), braced: true, loc: then.loc },
                    otherwise: otherwise.as_ref().map(|o| Block {
                        stmts: self.block(o, tail),
                        braced: true,
                        loc: o.loc,
                    }),
                },
                e.loc,
            )],
            ExprKind::When(w) => vec![stmt(ExprKind::When(self.when(w, |b| self.block(b, tail))), e.loc)],
            ExprKind::Paren(x) if tail => self.tail_stmt(x, tail),
            _ if tail && self.is_self_call(e) => self.jump(e),
            _ => vec![Stmt { kind: StmtKind::Expr(e.clone()), loc: e.loc }],
        }
    }

    /// What gives `e` as the function's result: its tail calls a jump, the rest a `return` of it (`unit`: as a
    /// statement, then nothing).
    fn tail(&self, e: &Expr, unit: bool) -> Vec<Stmt> {
        match &e.kind {
            ExprKind::Paren(x) => self.tail(x, unit),
            _ if self.is_self_call(e) => self.jump(e),
            ExprKind::If { condition, then, otherwise: Some(o) } => vec![stmt(
                ExprKind::If {
                    condition: condition.clone(),
                    then: Block { stmts: self.tail_block(then, unit), braced: true, loc: then.loc },
                    otherwise: Some(Block { stmts: self.tail_block(o, unit), braced: true, loc: o.loc }),
                },
                e.loc,
            )],
            ExprKind::When(w) if w.branches.iter().any(|b| b.is_else()) => {
                vec![stmt(ExprKind::When(self.when(w, |b| self.tail_block(b, unit))), e.loc)]
            }
            _ if unit => vec![
                Stmt { kind: StmtKind::Expr(e.clone()), loc: e.loc },
                stmt(ExprKind::Return { label: None, value: None }, e.loc),
            ],
            _ => vec![stmt(ExprKind::Return { label: None, value: Some(Box::new(e.clone())) }, e.loc)],
        }
    }

    /// A branch of a result: its statements, its last one the result.
    fn tail_block(&self, b: &Block, unit: bool) -> Vec<Stmt> {
        let mut out =
            self.block(&Block { stmts: b.stmts[..b.stmts.len().saturating_sub(1)].to_vec(), ..b.clone() }, false);
        match b.stmts.last() {
            Some(Stmt { kind: StmtKind::Expr(e), .. }) => out.extend(self.tail(e, unit)),
            Some(s) => {
                out.extend(self.block(&Block { stmts: vec![s.clone()], ..b.clone() }, false));
                if unit {
                    out.push(stmt(ExprKind::Return { label: None, value: None }, s.loc));
                }
            }
            None if unit => out.push(stmt(ExprKind::Return { label: None, value: None }, b.loc)),
            None => {}
        }
        out
    }

    fn when(&self, w: &When, mut each: impl FnMut(&Block) -> Vec<Stmt>) -> When {
        When {
            subject: w.subject.clone(),
            branches: w
                .branches
                .iter()
                .map(|b| WhenBranch {
                    conditions: b.conditions.clone(),
                    guard: b.guard.clone(),
                    body: Block { stmts: each(&b.body), braced: true, loc: b.body.loc },
                    loc: b.loc,
                })
                .collect(),
        }
    }

    /// A call of the function itself, by its name (no receiver: the same `this`), every argument one it can rebind.
    fn is_self_call(&self, e: &Expr) -> bool {
        let ExprKind::Call { callee, type_args, args, trailing_lambda } = &e.kind else { return false };
        let ExprKind::Name(n) = &callee.kind else { return false };
        n.name == self.f.name.name
            && self.f.receiver.is_none()
            && type_args.is_empty()
            && !args.iter().any(|a| a.spread)
            && !self.f.params.iter().any(|p| p.modifiers.has(ModifierKind::Vararg))
            && args.len() + usize::from(trailing_lambda.is_some()) <= self.f.params.len()
            && args.iter().all(|a| a.name.as_ref().is_none_or(|n| self.f.params.iter().any(|p| p.name.name == n.name)))
    }

    /// The tail call as the parameters' new values and the loop again.
    fn jump(&self, e: &Expr) -> Vec<Stmt> {
        let ExprKind::Call { args, trailing_lambda, .. } = &e.kind else { return Vec::new() };
        self.found.set(true);
        let loc = e.loc;
        let params = &self.f.params;
        // (each written argument evaluated in its order, into a temporary: the parameter it gives)
        let mut out = Vec::new();
        let mut given: Vec<Option<Ident>> = vec![None; params.len()];
        let mut positional = 0;
        let mut written: Vec<(usize, Expr)> = Vec::new();
        for a in args {
            let k = match &a.name {
                Some(n) => params.iter().position(|p| p.name.name == n.name).unwrap_or(0),
                None => {
                    positional += 1;
                    positional - 1
                }
            };
            written.push((k, a.value.clone()));
        }
        if let Some(l) = trailing_lambda {
            written.push((params.len() - 1, Expr { kind: ExprKind::Lambda((**l).clone()), loc: l.loc }));
        }
        for (k, v) in written {
            let t = ident(&format!("__kz_tr{}", self.counter.get()), loc);
            self.counter.set(self.counter.get() + 1);
            out.push(Stmt {
                kind: StmtKind::Decl(Decl::Property(Box::new(Property {
                    annotations: Vec::new(),
                    modifiers: Modifiers::default(),
                    mutability: Mutability::Val,
                    type_params: Vec::new(),
                    receiver: None,
                    binding: Binding::Name(t.clone()),
                    ty: params[k].ty.clone(),
                    constraints: Vec::new(),
                    init: PropertyInit::Value(v),
                    getter: None,
                    setter: None,
                    loc,
                }))),
                loc,
            });
            given[k] = Some(t);
        }
        // (then the parameters: the given ones, the others their defaults in order)
        for (p, g) in params.iter().zip(&given) {
            if let Some(t) = g {
                out.push(assign(&p.name, name(&t.name, loc), loc));
            }
        }
        for (p, g) in params.iter().zip(&given) {
            if g.is_none() {
                match &p.default {
                    Some(d) => out.push(assign(&p.name, d.clone(), loc)),
                    // (Kotlin's error: a parameter not given; left to the call as it was)
                    None => return vec![stmt(ExprKind::Return { label: None, value: Some(Box::new(e.clone())) }, loc)],
                }
            }
        }
        out.push(stmt(ExprKind::Continue { label: Some(ident(LABEL, loc)) }, loc));
        out
    }
}

fn body_loc(b: &FunctionBody) -> Loc {
    match b {
        FunctionBody::Block(b) => b.loc,
        FunctionBody::Expr(e) => e.loc,
    }
}

fn ident(n: &str, loc: Loc) -> Ident {
    Ident { name: n.to_string(), backticked: false, loc }
}

fn name(n: &str, loc: Loc) -> Expr {
    Expr { kind: ExprKind::Name(ident(n, loc)), loc }
}

fn call(n: &str, args: Vec<Arg>, loc: Loc) -> Expr {
    Expr {
        kind: ExprKind::Call { callee: Box::new(name(n, loc)), type_args: Vec::new(), args, trailing_lambda: None },
        loc,
    }
}

fn stmt(kind: ExprKind, loc: Loc) -> Stmt {
    Stmt { kind: StmtKind::Expr(Expr { kind, loc }), loc }
}

fn assign(target: &Ident, value: Expr, loc: Loc) -> Stmt {
    Stmt { kind: StmtKind::Assign { target: name(&target.name, target.loc), op: AssignOp::Assign, value }, loc }
}
