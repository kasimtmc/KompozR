//! (stage 20) Kotlin's checks of a statement that is an expression nothing uses: a name that is a function, written
//! without its call (`LazyColumn` alone: Kotlin's error "function invocation 'LazyColumn(...)' expected" — the
//! generator's error wherever such a name is a value, [`Gen::bare_name_error`]), a class's name that has no companion
//! object (Kotlin's error), and Kotlin's warnings of a value left unused — a name, a member read, a literal, an
//! operator's result ("the expression is unused") or a lambda ("the lambda expression is unused"). Rust would take
//! each as a statement of its own without a word (a path statement, a closure dropped), so the generator says what
//! Kotlin says.
//!
//! A statement's value is unused where Kotlin doesn't take it: every statement of a function's block body and of a
//! loop's, the statements before the last of a lambda's or a branch's (the last is the lambda's result, the
//! branch's value).

use super::Gen;
use super::resolve::free_functions;
use crate::ast::*;
use crate::index::{Kind, lookup};
use std::collections::HashSet;

impl Gen<'_, '_> {
    /// The error of a name written alone as a value that Kotlin doesn't take as one, if it is one: a function's
    /// (none of the file's values, the API's or the crate's has the name), or a class's without a companion object.
    /// Asked where the generator found no value of the name (no local, receiver's member, property, object).
    pub(crate) fn bare_name_error(&self, name: &str) -> Option<String> {
        if let Some(c) = self.user_class(name) {
            if !matches!(c.shape, super::class::Shape::Object | super::class::Shape::Companion) && c.companion.is_none()
            {
                return Some(format!(
                    "classifier `{name}` does not have a companion object, and thus must be initialized here"
                ));
            }
            return None;
        }
        // (a type of the API's or the crate's: its companion's value as far as the generator can tell)
        if crate::index::rust_type(name).is_some()
            || lookup(name).iter().any(|i| i.kind != Kind::Function && i.owner.is_empty())
        {
            return None;
        }
        let file = self.file.functions.get(name).is_some_and(|fs| fs.iter().any(|f| !f.property));
        if file || free_functions(name).next().is_some() {
            return Some(format!("function invocation `{name}(...)` expected"));
        }
        None
    }

    /// Kotlin's errors and warnings of the expressions a function's block body leaves unused, in it and in the
    /// blocks it holds (loops, branches, lambdas, local functions).
    pub(crate) fn unused_expressions(&mut self, body: &Block) {
        let mut blocks = Vec::new();
        let mut seen = HashSet::new();
        collect(body, false, &mut blocks, &mut seen);
        for (b, last_used) in blocks {
            for (k, s) in b.stmts.iter().enumerate() {
                if let StmtKind::Expr(e) = &s.kind
                    && !(last_used && k + 1 == b.stmts.len())
                {
                    self.unused(e);
                }
            }
        }
    }

    /// An expression whose value nothing uses: Kotlin's word on it, if it has one.
    fn unused(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Paren(x) | ExprKind::Annotated { expr: x, .. } => self.unused(x),
            // (a function's name or a class's without a companion: its error, the generator's where it writes the
            // name — [`Gen::bare_name_error`])
            ExprKind::Name(n) if !self.is_local(&n.name) && self.bare_name_error(&n.name).is_some() => {}
            ExprKind::Lambda(_) => {
                self.warning(e.loc, "the lambda expression is unused: for a block, use `run { ... }`");
            }
            ExprKind::Name(_)
            | ExprKind::Member { .. }
            | ExprKind::Number(_)
            | ExprKind::String(_)
            | ExprKind::Char(_)
            | ExprKind::Bool(_)
            | ExprKind::Null
            | ExprKind::This { .. }
            | ExprKind::CallableRef { .. }
            | ExprKind::Is { .. }
            | ExprKind::Prefix { op: PrefixOp::Plus | PrefixOp::Minus | PrefixOp::Not, .. } => {
                self.warning(e.loc, "the expression is unused");
            }
            // (an operator of values; not `&&`, `||` or `?:`, whose right side runs only on a condition: a call there
            // is what the statement is for)
            ExprKind::Binary { op, .. } if !matches!(op, BinaryOp::And | BinaryOp::Or | BinaryOp::Elvis) => {
                self.warning(e.loc, "the expression is unused");
            }
            _ => {}
        }
    }
}

/// The blocks of `b` (itself first) with whether each's last statement is used: a lambda's and a branch's are (their
/// value), a function body's and a loop's aren't.
fn collect<'a>(b: &'a Block, last_used: bool, out: &mut Vec<(&'a Block, bool)>, seen: &mut HashSet<*const Block>) {
    if !seen.insert(b as *const Block) {
        return;
    }
    out.push((b, last_used));
    for s in &b.stmts {
        match &s.kind {
            StmtKind::Decl(Decl::Property(p)) => {
                if let PropertyInit::Value(e) | PropertyInit::Delegate(e) = &p.init {
                    in_expr(e, out, seen);
                }
            }
            StmtKind::Decl(Decl::Function(f)) => match &f.body {
                Some(FunctionBody::Block(body)) => collect(body, false, out, seen),
                Some(FunctionBody::Expr(e)) => in_expr(e, out, seen),
                None => {}
            },
            StmtKind::Decl(_) => {}
            StmtKind::Assign { target, value, .. } => {
                in_expr(target, out, seen);
                in_expr(value, out, seen);
            }
            StmtKind::For { iterable, body, .. } => {
                in_expr(iterable, out, seen);
                collect(body, false, out, seen);
            }
            StmtKind::While { condition, body, .. } | StmtKind::DoWhile { body, condition, .. } => {
                in_expr(condition, out, seen);
                collect(body, false, out, seen);
            }
            StmtKind::Expr(e) => in_expr(e, out, seen),
        }
    }
}

/// The blocks in an expression: its lambdas', branches', `try`'s, anonymous functions'.
fn in_expr<'a>(e: &'a Expr, out: &mut Vec<(&'a Block, bool)>, seen: &mut HashSet<*const Block>) {
    let mut found: Vec<(&'a Block, bool)> = Vec::new();
    walk(e, &mut found);
    for (b, last_used) in found {
        collect(b, last_used, out, seen);
    }
}

/// [`in_expr`]'s blocks directly in `e` (not those inside them, which [`collect`] finds in its turn).
fn walk<'a>(e: &'a Expr, found: &mut Vec<(&'a Block, bool)>) {
    match &e.kind {
        ExprKind::String(s) => {
            for p in &s.parts {
                if let StringPart::Expr { expr, .. } = p {
                    walk(expr, found);
                }
            }
        }
        ExprKind::Call { callee, args, trailing_lambda, .. } => {
            walk(callee, found);
            for a in args {
                walk(&a.value, found);
            }
            if let Some(l) = trailing_lambda {
                found.push((&l.body, true));
            }
        }
        ExprKind::Member { receiver, .. } => walk(receiver, found),
        ExprKind::Index { receiver, indices } => {
            walk(receiver, found);
            for i in indices {
                walk(i, found);
            }
        }
        ExprKind::Lambda(l) => found.push((&l.body, true)),
        ExprKind::AnonymousFunction(f) => match &f.body {
            Some(FunctionBody::Block(b)) => found.push((b, false)),
            Some(FunctionBody::Expr(x)) => walk(x, found),
            None => {}
        },
        ExprKind::Prefix { operand, .. } | ExprKind::Postfix { operand, .. } => walk(operand, found),
        ExprKind::Binary { lhs, rhs, .. } | ExprKind::Infix { lhs, rhs, .. } => {
            walk(lhs, found);
            walk(rhs, found);
        }
        ExprKind::Is { expr, .. } | ExprKind::As { expr, .. } | ExprKind::Paren(expr) => walk(expr, found),
        ExprKind::Annotated { expr, .. } => walk(expr, found),
        ExprKind::If { condition, then, otherwise } => {
            walk(condition, found);
            found.push((then, true));
            if let Some(o) = otherwise {
                found.push((o, true));
            }
        }
        ExprKind::When(w) => {
            if let Some(s) = &w.subject {
                walk(&s.expr, found);
            }
            for b in &w.branches {
                for c in &b.conditions {
                    match c {
                        WhenCondition::Expr(x) | WhenCondition::In { range: x, .. } => walk(x, found),
                        WhenCondition::Is { .. } => {}
                    }
                }
                found.push((&b.body, true));
            }
        }
        ExprKind::Try(t) => {
            found.push((&t.body, true));
            found.extend(t.catches.iter().map(|c| (&c.body, true)));
            if let Some(f) = &t.finally {
                found.push((f, false));
            }
        }
        ExprKind::Return { value: Some(v), .. } | ExprKind::Throw(v) => walk(v, found),
        // (an object expression's members: functions of their own, which the generator checks as it writes them)
        _ => {}
    }
}
