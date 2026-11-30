//! (stage 16) A nullable receiver's `this` as a name: in `fun String?.orBlank() = if (this == null) "-" else this`
//! Kotlin smart-casts `this` as it does a local, which the generator does to names — so the body's `this` (not in a
//! lambda, where it may be a receiver lambda's own) is the local `this` the function binds its receiver to.

use crate::ast::*;

/// `f` with its body's own `this` the name `this`.
pub(crate) fn renamed(f: &Function) -> Function {
    let mut g = f.clone();
    match &mut g.body {
        Some(FunctionBody::Block(b)) => block(b),
        Some(FunctionBody::Expr(e)) => expr(e),
        None => {}
    }
    g
}

fn block(b: &mut Block) {
    for s in &mut b.stmts {
        match &mut s.kind {
            StmtKind::Decl(Decl::Property(p)) => {
                if let PropertyInit::Value(e) | PropertyInit::Delegate(e) = &mut p.init {
                    expr(e);
                }
            }
            StmtKind::Decl(_) => {}
            StmtKind::Assign { target, value, .. } => {
                expr(target);
                expr(value);
            }
            StmtKind::For { iterable, body, .. } => {
                expr(iterable);
                block(body);
            }
            StmtKind::While { condition, body, .. } | StmtKind::DoWhile { body, condition, .. } => {
                expr(condition);
                block(body);
            }
            StmtKind::Expr(e) => expr(e),
        }
    }
}

fn expr(e: &mut Expr) {
    match &mut e.kind {
        ExprKind::This { label: None } => {
            e.kind = ExprKind::Name(Ident { name: "this".into(), backticked: false, loc: e.loc });
        }
        ExprKind::String(s) => {
            for p in &mut s.parts {
                if let StringPart::Expr { expr: x, .. } = p {
                    expr(x);
                }
            }
        }
        ExprKind::Call { callee, args, .. } => {
            expr(callee);
            for a in args {
                expr(&mut a.value);
            }
        }
        ExprKind::Member { receiver, .. } => expr(receiver),
        ExprKind::Index { receiver, indices } => {
            expr(receiver);
            indices.iter_mut().for_each(expr);
        }
        ExprKind::CallableRef { receiver: Some(r), .. } => expr(r),
        ExprKind::Prefix { operand, .. } | ExprKind::Postfix { operand, .. } => expr(operand),
        ExprKind::Binary { lhs, rhs, .. } | ExprKind::Infix { lhs, rhs, .. } => {
            expr(lhs);
            expr(rhs);
        }
        ExprKind::Is { expr: x, .. }
        | ExprKind::As { expr: x, .. }
        | ExprKind::Paren(x)
        | ExprKind::Annotated { expr: x, .. }
        | ExprKind::Throw(x) => expr(x),
        ExprKind::Return { value: Some(v), .. } => expr(v),
        ExprKind::If { condition, then, otherwise } => {
            expr(condition);
            block(then);
            if let Some(o) = otherwise {
                block(o);
            }
        }
        ExprKind::When(w) => {
            if let Some(s) = &mut w.subject {
                expr(&mut s.expr);
            }
            for b in &mut w.branches {
                for c in &mut b.conditions {
                    match c {
                        WhenCondition::Expr(x) | WhenCondition::In { range: x, .. } => expr(x),
                        WhenCondition::Is { .. } => {}
                    }
                }
                if let Some(g) = &mut b.guard {
                    expr(g);
                }
                block(&mut b.body);
            }
        }
        ExprKind::Try(t) => {
            block(&mut t.body);
            for c in &mut t.catches {
                block(&mut c.body);
            }
            if let Some(b) = &mut t.finally {
                block(b);
            }
        }
        _ => {}
    }
}
