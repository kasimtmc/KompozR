//! (stage 16) A walk over a tree's expressions that may change them: names written again (an enum entry's own
//! members under their hidden names, `enum_state`).

use crate::ast::*;
use std::collections::HashMap;

/// Every expression of a class body's members (their bodies, initializers, accessors), each before what it holds.
pub(crate) fn body_exprs_mut(b: &mut ClassBody, f: &mut impl FnMut(&mut Expr)) {
    for m in &mut b.members {
        match m {
            Member::Decl(d) => decl_mut(d, f),
            Member::Init(b) => block_mut(b, f),
            Member::Constructor(s) => {
                for a in s.delegation.iter_mut().flat_map(|d| d.args.iter_mut()) {
                    expr_mut(&mut a.value, f);
                }
                for p in &mut s.params {
                    if let Some(d) = &mut p.default {
                        expr_mut(d, f);
                    }
                }
                if let Some(b) = &mut s.body {
                    block_mut(b, f);
                }
            }
        }
    }
}

fn fn_body_mut(b: &mut FunctionBody, f: &mut impl FnMut(&mut Expr)) {
    match b {
        FunctionBody::Block(b) => block_mut(b, f),
        FunctionBody::Expr(e) => expr_mut(e, f),
    }
}

fn decl_mut(d: &mut Decl, f: &mut impl FnMut(&mut Expr)) {
    match d {
        Decl::Function(g) => {
            for p in &mut g.params {
                if let Some(d) = &mut p.default {
                    expr_mut(d, f);
                }
            }
            if let Some(b) = &mut g.body {
                fn_body_mut(b, f);
            }
        }
        Decl::Property(p) => {
            if let PropertyInit::Value(e) | PropertyInit::Delegate(e) = &mut p.init {
                expr_mut(e, f);
            }
            for a in [p.getter.as_mut(), p.setter.as_mut()].into_iter().flatten() {
                if let Some(b) = &mut a.body {
                    fn_body_mut(b, f);
                }
            }
        }
        Decl::Class(c) => body_exprs_mut(&mut c.body, f),
        Decl::Object(o) => body_exprs_mut(&mut o.body, f),
        Decl::TypeAlias(_) | Decl::Failed { .. } => {}
    }
}

pub(crate) fn block_mut(b: &mut Block, f: &mut impl FnMut(&mut Expr)) {
    for s in &mut b.stmts {
        match &mut s.kind {
            StmtKind::Decl(d) => decl_mut(d, f),
            StmtKind::Assign { target, value, .. } => {
                expr_mut(target, f);
                expr_mut(value, f);
            }
            StmtKind::For { iterable, body, .. } => {
                expr_mut(iterable, f);
                block_mut(body, f);
            }
            StmtKind::While { condition, body, .. } | StmtKind::DoWhile { body, condition, .. } => {
                expr_mut(condition, f);
                block_mut(body, f);
            }
            StmtKind::Expr(e) => expr_mut(e, f),
        }
    }
}

/// Every expression in `e` (itself first).
pub(crate) fn expr_mut(e: &mut Expr, f: &mut impl FnMut(&mut Expr)) {
    f(e);
    match &mut e.kind {
        ExprKind::String(s) => {
            for p in &mut s.parts {
                if let StringPart::Expr { expr, .. } = p {
                    expr_mut(expr, f);
                }
            }
        }
        ExprKind::Call { callee, args, trailing_lambda, .. } => {
            expr_mut(callee, f);
            for a in args {
                expr_mut(&mut a.value, f);
            }
            if let Some(l) = trailing_lambda {
                block_mut(&mut l.body, f);
            }
        }
        ExprKind::Member { receiver, .. } => expr_mut(receiver, f),
        ExprKind::CallableRef { receiver: Some(r), .. } => expr_mut(r, f),
        ExprKind::Index { receiver, indices } => {
            expr_mut(receiver, f);
            for i in indices {
                expr_mut(i, f);
            }
        }
        ExprKind::Lambda(l) => block_mut(&mut l.body, f),
        ExprKind::AnonymousFunction(g) => {
            if let Some(b) = &mut g.body {
                fn_body_mut(b, f);
            }
        }
        ExprKind::Object { body, .. } => body_exprs_mut(body, f),
        ExprKind::Prefix { operand, .. } | ExprKind::Postfix { operand, .. } => expr_mut(operand, f),
        ExprKind::Binary { lhs, rhs, .. } | ExprKind::Infix { lhs, rhs, .. } => {
            expr_mut(lhs, f);
            expr_mut(rhs, f);
        }
        ExprKind::Is { expr, .. } | ExprKind::As { expr, .. } | ExprKind::Paren(expr) => expr_mut(expr, f),
        ExprKind::Annotated { expr, .. } => expr_mut(expr, f),
        ExprKind::If { condition, then, otherwise } => {
            expr_mut(condition, f);
            block_mut(then, f);
            if let Some(o) = otherwise {
                block_mut(o, f);
            }
        }
        ExprKind::When(w) => {
            if let Some(s) = &mut w.subject {
                expr_mut(&mut s.expr, f);
            }
            for b in &mut w.branches {
                for c in &mut b.conditions {
                    match c {
                        WhenCondition::Expr(x) | WhenCondition::In { range: x, .. } => expr_mut(x, f),
                        WhenCondition::Is { .. } => {}
                    }
                }
                if let Some(g) = &mut b.guard {
                    expr_mut(g, f);
                }
                block_mut(&mut b.body, f);
            }
        }
        ExprKind::Try(t) => {
            block_mut(&mut t.body, f);
            for c in &mut t.catches {
                block_mut(&mut c.body, f);
            }
            if let Some(b) = &mut t.finally {
                block_mut(b, f);
            }
        }
        ExprKind::Return { value: Some(v), .. } | ExprKind::Throw(v) => expr_mut(v, f),
        _ => {}
    }
}

/// New names of a body's own members: its properties' (read), its functions' (called) — apart, as Kotlin keeps a
/// property and a function of one name ((stage 17 K11) `hop` and `hop()`).
#[derive(Default)]
pub(crate) struct Renames {
    pub(crate) properties: HashMap<String, String>,
    pub(crate) functions: HashMap<String, String>,
}

impl Renames {
    /// The new name of `name` read (a property's).
    fn read(&self, name: &str) -> Option<&String> {
        self.properties.get(name)
    }

    /// The new name of `name` called or referenced (a function's, else a property's: a function-typed one invoked).
    fn called(&self, name: &str) -> Option<&String> {
        self.functions.get(name).or_else(|| self.properties.get(name))
    }
}

/// The names of `renames` written again where they mean the body's own member: alone (`count`, `count()`), on
/// `this` (`this.count`) and as a reference (`::count`). A call's callee is renamed as the call is met (a function's
/// name), before the walk reaches it as a name (a property's).
pub(crate) fn rename_members(b: &mut ClassBody, renames: &Renames) {
    if renames.properties.is_empty() && renames.functions.is_empty() {
        return;
    }
    body_exprs_mut(b, &mut |e| match &mut e.kind {
        ExprKind::Call { callee, .. } => match &mut callee.kind {
            ExprKind::Name(n) => {
                if let Some(r) = renames.called(&n.name) {
                    n.name = r.clone();
                }
            }
            ExprKind::Member { receiver, name, .. } if matches!(receiver.kind, ExprKind::This { label: None }) => {
                if let Some(r) = renames.called(&name.name) {
                    name.name = r.clone();
                }
            }
            _ => {}
        },
        ExprKind::Name(n) => {
            if let Some(r) = renames.read(&n.name) {
                n.name = r.clone();
            }
        }
        ExprKind::Member { receiver, name, .. } if matches!(receiver.kind, ExprKind::This { label: None }) => {
            if let Some(r) = renames.read(&name.name) {
                name.name = r.clone();
            }
        }
        ExprKind::CallableRef { receiver: None, name } => {
            if let Some(r) = renames.called(&name.name) {
                name.name = r.clone();
            }
        }
        _ => {}
    });
}
