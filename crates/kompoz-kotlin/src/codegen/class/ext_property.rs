//! (stage 16) A class's member extension properties, `val Int.doubled: Int get() = this * 2` (an interface's
//! abstract `val Int.doubled: Int`): Kotlin's getter (and setter) as the member extension functions they are —
//! `fun Int.doubled(): Int` (`fun Int.setDoubled(value: Int)`) —, the class body's reads of them (`n.doubled`,
//! `doubled` alone in another extension of the type) calls of the getter. (A member extension property has no
//! backing field: its value is its getter's, as Kotlin's.)

use super::rewrite::body_exprs_mut;
use crate::ast::*;

/// The class body with its member extension properties made functions; the names they had.
pub(crate) fn as_functions(body: &mut ClassBody) -> Vec<String> {
    let mut names = Vec::new();
    let mut setters = Vec::new();
    for m in &mut body.members {
        let Member::Decl(Decl::Property(p)) = m else { continue };
        let Some((name, getter, setter)) = accessors(p) else { continue };
        names.push(name);
        *m = Member::Decl(Decl::Function(Box::new(getter)));
        setters.extend(setter);
    }
    body.members.extend(setters.into_iter().map(|s| Member::Decl(Decl::Function(Box::new(s)))));
    names
}

/// A member extension property's name and its accessors as functions: its getter, its setter (a `var`'s).
pub(crate) fn accessors(p: &Property) -> Option<(String, Function, Option<Function>)> {
    {
        let (Some(r), Binding::Name(n)) = (&p.receiver, &p.binding) else { return None };
        let getter = Function {
            annotations: p.getter.as_ref().map(|g| g.annotations.clone()).unwrap_or_default(),
            modifiers: p.modifiers.clone(),
            type_params: p.type_params.clone(),
            receiver: Some(r.clone()),
            name: n.clone(),
            params: Vec::new(),
            result: p.ty.clone().or_else(|| p.getter.as_ref().and_then(|g| g.ty.clone())),
            constraints: p.constraints.clone(),
            body: p.getter.as_ref().and_then(|g| g.body.clone()),
            loc: p.loc,
        };
        let setter = p.setter.as_ref().filter(|_| p.is_var()).map(|s| {
            let param = s.param.clone().map(|mut q| {
                q.ty = q.ty.or_else(|| p.ty.clone());
                q
            });
            Function {
                annotations: s.annotations.clone(),
                modifiers: p.modifiers.clone(),
                type_params: p.type_params.clone(),
                receiver: Some(r.clone()),
                name: Ident { name: setter_name(&n.name), backticked: false, loc: n.loc },
                params: param.into_iter().collect(),
                result: None,
                constraints: p.constraints.clone(),
                body: s.body.clone(),
                loc: s.loc,
            }
        });
        // (an abstract `var`'s setter: required as its getter is)
        let setter = setter.or_else(|| {
            (p.is_var() && p.getter.as_ref().is_none_or(|g| g.body.is_none())).then(|| Function {
                annotations: Vec::new(),
                modifiers: p.modifiers.clone(),
                type_params: p.type_params.clone(),
                receiver: Some(r.clone()),
                name: Ident { name: setter_name(&n.name), backticked: false, loc: n.loc },
                params: vec![Param {
                    annotations: Vec::new(),
                    modifiers: Modifiers::default(),
                    name: Ident { name: "value".into(), backticked: false, loc: n.loc },
                    ty: p.ty.clone(),
                    default: None,
                    read_by_default: false,
                    loc: n.loc,
                }],
                result: None,
                constraints: p.constraints.clone(),
                body: None,
                loc: p.loc,
            })
        });
        Some((n.name.clone(), getter, setter))
    }
}

/// The setter function's name of a property (`setDoubled`).
fn setter_name(name: &str) -> String {
    let mut c = name.chars();
    match c.next() {
        Some(f) => format!("set{}{}", f.to_uppercase(), c.as_str()),
        None => "set".into(),
    }
}

/// The body's reads of the properties `names` (`x.p`, `p` alone) as calls of their getters (`x.p()`).
pub(crate) fn reads_as_calls(body: &mut ClassBody, names: &[String]) {
    if names.is_empty() {
        return;
    }
    const MARK: char = '\u{1}';
    let mut wrap = |e: &mut Expr| {
        // (a callee is a call already)
        if let ExprKind::Call { callee, .. } = &mut e.kind {
            match &mut callee.kind {
                ExprKind::Member { name, .. } | ExprKind::Name(name) if names.contains(&name.name) => {
                    name.name.push(MARK);
                }
                _ => {}
            }
            return;
        }
        let hit = match &e.kind {
            ExprKind::Member { name, .. } | ExprKind::Name(name) => names.contains(&name.name),
            _ => false,
        };
        if hit {
            let loc = e.loc;
            let mut inner = std::mem::replace(e, Expr { kind: ExprKind::Null, loc });
            // (alone, in another extension of the type: of its value, `this.p()`)
            if let ExprKind::Name(n) = &inner.kind {
                inner = Expr {
                    kind: ExprKind::Member {
                        receiver: Box::new(Expr { kind: ExprKind::This { label: None }, loc }),
                        safe: false,
                        name: n.clone(),
                    },
                    loc,
                };
            }
            if let ExprKind::Member { name, .. } | ExprKind::Name(name) = &mut inner.kind {
                name.name.push(MARK);
            }
            *e = Expr {
                kind: ExprKind::Call {
                    callee: Box::new(inner),
                    type_args: Vec::new(),
                    args: Vec::new(),
                    trailing_lambda: None,
                },
                loc,
            };
        }
    };
    body_exprs_mut(body, &mut wrap);
    body_exprs_mut(body, &mut |e: &mut Expr| {
        if let ExprKind::Member { name, .. } | ExprKind::Name(name) = &mut e.kind
            && name.name.ends_with(MARK)
        {
            name.name.pop();
        }
    });
}
