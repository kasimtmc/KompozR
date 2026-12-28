//! (stage 16) Kotlin's `protected`: a member seen in its class (its nested classes too) and its subclasses only.
//! Rust has no such visibility — a protected member is `pub(crate)`, where its subclasses are —, so a use of one
//! from elsewhere (`counter.step` in a function of no subclass) is the generator's error, as it is Kotlin's.
//!
//! A use is an explicit member access, `x.name` (a bare name outside the hierarchy isn't the member's anyway).
//! Without the receiver's type at hand it is told by name: a name only protected members of the user's classes
//! have (no public member of a class of the text or the module, nor an API's, is called so; a public field of an
//! API's struct doesn't count, such a name being any struct's).

use super::Gen;
use super::class::{ClassAst, ClassDecl};
use super::hierarchy::SuperKind;
use crate::ast::*;
use std::collections::{HashMap, HashSet};

impl Gen<'_, '_> {
    /// The errors of the protected members `file` uses where Kotlin doesn't let it.
    pub(crate) fn protected_uses(&mut self, file: &File) {
        // (the protected members by name: their classes; the other members' names)
        let mut protected: HashMap<String, Vec<String>> = HashMap::new();
        let mut open: HashSet<String> = HashSet::new();
        for d in &self.classes.decls {
            for (name, m) in members(d) {
                if m.visibility() == Visibility::Protected {
                    protected.entry(name).or_default().push(d.info.rust.clone());
                } else {
                    open.insert(name);
                }
            }
        }
        // (the API's items have their crate; the translation's own, the overlay's, none)
        protected.retain(|n, _| {
            !open.contains(n)
                && super::resolve::lookup(n).iter().all(|i| i.krate.is_empty() || i.has(crate::index::flags::FIELD))
        });
        if protected.is_empty() {
            return;
        }
        // (where each body is: the classes around it)
        let mut sites: Vec<(Vec<ClassDecl>, Vec<Expr>)> = Vec::new();
        let tops: Vec<Expr> = file
            .decls
            .iter()
            .flat_map(|d| match d {
                Decl::Function(f) => bodies_of_fn(f),
                Decl::Property(p) => bodies_of_property(p),
                _ => Vec::new(),
            })
            .collect();
        sites.push((Vec::new(), tops));
        for d in self.classes.decls.clone().iter().filter(|d| d.own) {
            let mut around = vec![d.clone()];
            let mut outer = d.outer.clone();
            while let Some(o) = outer.and_then(|o| self.decl_of(&o)) {
                outer = o.outer.clone();
                around.push(o);
            }
            sites.push((around, bodies_of_class(d)));
        }
        for (around, exprs) in sites {
            let mut uses = Vec::new();
            for e in &exprs {
                super::walk_expr(e, &mut |x| {
                    if let ExprKind::Member { receiver, name, .. } = &x.kind
                        && !matches!(receiver.kind, ExprKind::This { .. } | ExprKind::Super { .. })
                        && let Some(owners) = protected.get(&name.name)
                    {
                        uses.push((name.clone(), owners.clone()));
                    }
                });
            }
            for (name, owners) in uses {
                let seen = around.iter().any(|c| {
                    owners.iter().any(|o| {
                        c.info.rust == *o
                            || self
                                .ancestors(c)
                                .iter()
                                .any(|a| matches!(&a.kind, SuperKind::Class(r) | SuperKind::Interface(r) if r == o))
                    })
                });
                if !seen {
                    let class = self.user_class_rust(&owners[0]).map(|c| c.kotlin.clone()).unwrap_or_default();
                    self.error(
                        name.loc,
                        format!(
                            "`{}` is protected in `{class}`: seen in its class and its subclasses only (Kotlin's rule)",
                            name.name
                        ),
                    );
                }
            }
        }
    }
}

/// A class's members by name, with their modifiers (its constructor's properties too).
fn members(d: &ClassDecl) -> Vec<(String, Modifiers)> {
    let mut out = Vec::new();
    let body = match &d.ast {
        ClassAst::Class(c) => {
            for p in c.primary_constructor.iter().flat_map(|p| &p.params) {
                if p.property.is_some() {
                    out.push((p.param.name.name.clone(), p.param.modifiers.clone()));
                }
            }
            &c.body
        }
        ClassAst::Object(o) => &o.body,
    };
    for m in &body.members {
        match m {
            Member::Decl(Decl::Function(f)) => out.push((f.name.name.clone(), f.modifiers.clone())),
            Member::Decl(Decl::Property(p)) => {
                if let Binding::Name(n) = &p.binding {
                    out.push((n.name.clone(), p.modifiers.clone()));
                }
            }
            _ => {}
        }
    }
    out
}

fn block_expr(b: &Block) -> Expr {
    // (a block as the body of an `if` the walk reads)
    Expr {
        kind: ExprKind::If {
            condition: Box::new(Expr { kind: ExprKind::Bool(true), loc: b.loc }),
            then: b.clone(),
            otherwise: None,
        },
        loc: b.loc,
    }
}

fn body_expr(b: &FunctionBody) -> Expr {
    match b {
        FunctionBody::Block(b) => block_expr(b),
        FunctionBody::Expr(e) => e.clone(),
    }
}

fn bodies_of_fn(f: &Function) -> Vec<Expr> {
    let mut out: Vec<Expr> = f.params.iter().filter_map(|p| p.default.clone()).collect();
    out.extend(f.body.as_ref().map(body_expr));
    out
}

fn bodies_of_property(p: &Property) -> Vec<Expr> {
    let mut out = Vec::new();
    if let PropertyInit::Value(e) | PropertyInit::Delegate(e) = &p.init {
        out.push(e.clone());
    }
    for a in p.getter.iter().chain(&p.setter) {
        out.extend(a.body.as_ref().map(body_expr));
    }
    out
}

fn bodies_of_class(d: &ClassDecl) -> Vec<Expr> {
    let mut out = Vec::new();
    let body = match &d.ast {
        ClassAst::Class(c) => {
            for p in c.primary_constructor.iter().flat_map(|p| &p.params) {
                out.extend(p.param.default.clone());
            }
            for s in &c.supers {
                out.extend(s.constructor_args.iter().flatten().map(|a| a.value.clone()));
                out.extend(s.delegate.clone());
            }
            for e in &c.enum_entries {
                out.extend(e.args.iter().map(|a| a.value.clone()));
            }
            &c.body
        }
        ClassAst::Object(o) => &o.body,
    };
    for m in &body.members {
        match m {
            Member::Decl(Decl::Function(f)) => out.extend(bodies_of_fn(f)),
            Member::Decl(Decl::Property(p)) => out.extend(bodies_of_property(p)),
            Member::Init(b) => out.push(block_expr(b)),
            Member::Constructor(s) => {
                out.extend(s.params.iter().filter_map(|p| p.default.clone()));
                out.extend(s.delegation.iter().flat_map(|d| d.args.iter().map(|a| a.value.clone())));
                out.extend(s.body.as_ref().map(block_expr));
            }
            _ => {}
        }
    }
    out
}
