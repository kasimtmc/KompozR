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

/// The names of `renames` written again where they mean the body's own member: alone (`count`, `count()`), on
/// `this` (`this.count`) and as a reference (`::count`).
pub(crate) fn rename_members(b: &mut ClassBody, renames: &HashMap<String, String>) {
    if renames.is_empty() {
        return;
    }
    body_exprs_mut(b, &mut |e| match &mut e.kind {
        ExprKind::Name(n) => {
            if let Some(r) = renames.get(&n.name) {
                n.name = r.clone();
            }
        }
        ExprKind::Member { receiver, name, .. } if matches!(receiver.kind, ExprKind::This { label: None }) => {
            if let Some(r) = renames.get(&name.name) {
                name.name = r.clone();
            }
        }
        ExprKind::CallableRef { receiver: None, name } => {
            if let Some(r) = renames.get(&name.name) {
                name.name = r.clone();
            }
        }
        _ => {}
    });
}
