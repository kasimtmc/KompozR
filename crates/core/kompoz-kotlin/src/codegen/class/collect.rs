//! The user's classes collected (the text's own and the module table's) and the overlay's items of them: their
//! names, members, local classes hoisted out of functions, local objects.

use super::super::{generics, hierarchy, names, stmt};
use super::*;

impl Gen<'_, '_> {
    /// The user's types (the text's own `own`, the module table's `module`): their names first (the overlay's types:
    /// what the members' types name), then their members as the overlay's items.
    pub(crate) fn collect_classes(&mut self, own: &[&Decl], module: &[&Decl]) {
        let mut decls = Vec::new();
        find_classes(own, true, &mut decls);
        self.find_locals(own, &mut decls);
        let own_names: Vec<String> = decls.iter().map(|d| d.info.rust.clone()).collect();
        let mut theirs = Vec::new();
        find_classes(module, false, &mut theirs);
        decls.extend(theirs.into_iter().filter(|d| !own_names.contains(&d.info.rust)));
        // ((stage 16 K6) a members trait named as another type — `sealed interface Filter { object Open : Filter }`'s
        // `FilterOpen` — takes another name: the type keeps Kotlin's)
        let taken: std::collections::HashSet<String> = decls.iter().map(|d| d.info.rust.clone()).collect();
        for d in &mut decls {
            let mut n = 1;
            while taken.contains(&d.info.open) {
                d.info.open =
                    format!("{}OpenMembers{}", d.info.rust, if n == 1 { String::new() } else { n.to_string() });
                n += 1;
            }
        }
        for d in own.iter().chain(module) {
            if let Decl::TypeAlias(a) = d {
                self.classes.aliases.entry(a.name.name.clone()).or_insert_with(|| (**a).clone());
            }
        }
        let mut types = Vec::new();
        for d in &decls {
            self.classes.classes.insert(d.info.rust.clone(), d.info.clone());
            // (a local class's names are its function's: `enter_locals`)
            if self.classes.local_fn.contains_key(&d.info.rust) {
                continue;
            }
            self.classes.names.entry(d.info.kotlin.clone()).or_insert(d.info.rust.clone());
            if d.outer.is_some() {
                types.push((overlay::intern(&d.info.kotlin), overlay::intern(&d.info.rust)));
            }
        }
        // (a nested one's own name, where no other type has it: the top-level ones' first)
        for d in decls.iter().filter(|d| d.outer.is_some() && !self.classes.local_fn.contains_key(&d.info.rust)) {
            let short = d.info.kotlin.rsplit('.').next().unwrap_or(&d.info.kotlin).to_string();
            self.classes.names.entry(short).or_insert(d.info.rust.clone());
        }
        self.classes.decls = decls.clone();
        let mut base = overlay::current().map(|o| (*o).clone()).unwrap_or_default();
        base.types.extend(types);
        base.locals.extend(self.classes.local_fn.keys().map(|r| overlay::intern(r)));
        // (the traits whose values are shared objects: interfaces', open and abstract classes')
        base.interfaces.extend(decls.iter().filter(|d| d.info.is_dyn()).map(|d| overlay::intern(&d.info.value_rust())));
        // (what a type's members are: its supertypes' too)
        for d in &decls {
            let own = overlay::intern(&d.info.rust);
            if let Some(t) = d.info.members_trait()
                && t != d.info.rust
            {
                base.supertypes.push((own, overlay::intern(&t)));
            }
            for s in self.supers_of(d) {
                let t = match &s.kind {
                    hierarchy::SuperKind::Interface(r) => r.clone(),
                    hierarchy::SuperKind::Class(r) => {
                        self.user_class_rust(r).and_then(|c| c.members_trait()).unwrap_or_else(|| r.clone())
                    }
                    hierarchy::SuperKind::Base(b) => b.rust.to_string(),
                    hierarchy::SuperKind::Api(t) => t.clone(),
                };
                base.supertypes.push((own, overlay::intern(&t)));
                if let Some(mt) = d.info.members_trait()
                    && mt != d.info.rust
                {
                    base.supertypes.push((overlay::intern(&mt), overlay::intern(&t)));
                }
            }
            if !d.info.type_params.is_empty() || d.info.inner.is_some() {
                let mut ps: Vec<&'static str> = Vec::new();
                if let Some(o) = &d.info.inner
                    && let Some(oc) = self.user_class_rust(o)
                {
                    ps.extend(oc.type_params.iter().map(|t| overlay::intern(t)));
                }
                ps.extend(d.info.type_params.iter().map(|t| overlay::intern(t)));
                if !ps.is_empty() {
                    let ps = overlay::intern_strs(ps);
                    base.generics.push((own, ps));
                    if let Some(mt) = d.info.members_trait()
                        && mt != d.info.rust
                    {
                        base.generics.push((overlay::intern(&mt), ps));
                    }
                }
            }
        }
        self.overlay = Some(overlay::install(base.clone()));
        self.classes.decls = decls.clone();
        let mut items = Vec::new();
        for d in &decls {
            items.extend(self.quiet(|g| g.class_items(d)));
        }
        // ((stage 14 WPB) again with them known: a member's type told by another member's — `fun both() = put(2) +
        // put("b")`)
        let mut first = base.clone();
        first.items.splice(0..0, items);
        self.overlay = None;
        self.overlay = Some(overlay::install(first));
        self.classes.decls = decls.clone();
        let mut items = Vec::new();
        for d in &decls {
            items.extend(self.quiet(|g| g.class_items(d)));
        }
        // (again, the first pass's items seen: a member's type told by another class's constructor or member,
        // `val items = MutableStateFlow(listOf(Todo(1, "Yaz")))`)
        let mut first = base.clone();
        first.items.splice(0..0, items);
        self.overlay = None;
        self.overlay = Some(overlay::install(first));
        let mut items = Vec::new();
        for d in &decls {
            items.extend(self.quiet(|g| g.class_items(d)));
        }
        base.items.splice(0..0, items);
        self.overlay = None;
        self.overlay = Some(overlay::install(base));
        self.classes.decls = decls;
    }

    /// (stage 14 WPD) The local classes of the text's functions (declared in their bodies' statements; stage 16: in
    /// any block of them — a loop's, a lambda's, a local function's —, and of a class's members, init blocks,
    /// constructors and accessors, a local class's too): hoisted beside their function, private, their Rust names the
    /// function's (`StateFlowSampleExampleState`; several functions may have one of a name), their Kotlin names seen
    /// in the block declaring them (`Gen::enter_block_locals`). They capture nothing of
    /// it (what Kotlin's would capture is rustc's unknown name). An object expression with members of its own
    /// (`remember { object : ViewModel() { fun refresh() … } }`, its members seen through its value's type, Kotlin's
    /// anonymous one) is one too, when it uses none of the function's locals (else it stays an object expression,
    /// its value its supertype's).
    pub(super) fn find_locals(&mut self, own: &[&Decl], out: &mut Vec<ClassDecl>) {
        // ((stage 16 K6) the type parameters each place that may declare local classes sees, by its key)
        for d in own {
            generic_scopes(d, &[], &mut self.classes.generic_scopes);
        }
        // (what declares local classes: its name (theirs' prefix), its place (their key), the local declarations)
        let mut hosts: Vec<(String, usize, Vec<Decl>)> = Vec::new();
        for d in own {
            local_hosts(d, &mut hosts);
        }
        let mut next = 0;
        while next < hosts.len() {
            let (host, key, locals) = hosts[next].clone();
            next += 1;
            for local in locals {
                let mut local = local.clone();
                let (modifiers, loc) = match &mut local {
                    Decl::Class(c) if matches!(c.kind, ClassKind::Interface | ClassKind::FunInterface) => {
                        self.error(c.name.loc, "an interface can't be local (Kotlin's rule)");
                        self.classes.refused_locals.push(c.loc);
                        continue;
                    }
                    Decl::Class(c) if c.kind == ClassKind::Enum => {
                        self.error(c.name.loc, "an enum class can't be local (Kotlin's rule)");
                        self.classes.refused_locals.push(c.loc);
                        continue;
                    }
                    Decl::Class(c) if c.kind == ClassKind::Class => (&mut c.modifiers, c.loc),
                    Decl::Object(o) if o.name.is_some() => {
                        self.error(
                            o.loc,
                            "an object declaration can't be local (Kotlin's rule): an object expression can",
                        );
                        self.classes.refused_locals.push(o.loc);
                        continue;
                    }
                    _ => continue,
                };
                if let Some(m) = modifiers.list.iter().find(|m| {
                    matches!(
                        m.kind,
                        ModifierKind::Public | ModifierKind::Private | ModifierKind::Internal | ModifierKind::Protected
                    )
                }) {
                    self.error(m.loc, "a local class has no visibility (Kotlin's rule)");
                }
                modifiers.list.push(Modifier { kind: ModifierKind::Private, loc });
                self.hoist_local(&local, &host, key, out);
                // (its own members' local classes)
                local_hosts(&local, &mut hosts);
            }
        }
        // (stage 16 K3) Object expressions with members of their own, anywhere in the file's declarations (a
        // function's, a member's, an accessor's, an initializer's, a local class's or such object's own members'):
        // hosts in order, the classes found (local ones too) read as they are added.
        let mut hosts: Vec<ObjectHost> = Vec::new();
        for d in own {
            match d {
                Decl::Function(f) => hosts.push(ObjectHost::function(f)),
                Decl::Property(p) => hosts.extend(ObjectHost::property(p)),
                _ => {}
            }
        }
        let mut next_class = 0;
        let mut next_host = 0;
        loop {
            while next_class < out.len() {
                if out[next_class].own {
                    hosts.extend(ObjectHost::members(&out[next_class]));
                }
                next_class += 1;
            }
            if next_host >= hosts.len() {
                break;
            }
            let host = hosts[next_host].clone();
            next_host += 1;
            for (supers, body, loc) in host.objects() {
                // ((stage 18) a member extension it overrides — `override val SharedContentState.isEnabled` of a
                // SharedContentConfig —: a class's member, so the object one, as for a user's interface)
                let extension = body.members.iter().any(|m| match m {
                    Member::Decl(Decl::Function(g)) => g.receiver.is_some(),
                    Member::Decl(Decl::Property(p)) => p.receiver.is_some(),
                    _ => false,
                });
                if !has_own_members(&body) && !extension {
                    continue;
                }
                // ((stage 16) of a sealed type: no local class — Kotlin's error, the object expression's)
                let sealed = supers.iter().any(|s| {
                    s.ty.simple_name().is_some_and(|n| {
                        out.iter().any(|d| {
                            (d.info.kotlin == n || d.info.kotlin.rsplit('.').next() == Some(n.as_str()))
                                && d.info.inherit == hierarchy::Inherit::Sealed
                        })
                    })
                });
                if sealed {
                    continue;
                }
                // A class when it has to be one: a generic function of the user's interface (Rust's closures can't
                // be generic; an API interface's is erased, `object_expr`), a member extension (a class's member), an
                // inner class, its own members used from outside (`val x = object { fun f() … }; x.f()`: its value's
                // type shows them) — or when it uses none of the locals around it (its members seen through its
                // value's type, Kotlin's anonymous one). What it uses of them it is given where it is made
                // (`captures`).
                let users = supers.iter().any(|s| {
                    s.ty.simple_name().is_some_and(|n| {
                        out.iter().any(|d| d.info.kotlin == n || d.info.kotlin.rsplit('.').next() == Some(n.as_str()))
                    })
                });
                let needs_class = body.members.iter().any(|m| match m {
                    Member::Decl(Decl::Function(g)) => users && (!g.type_params.is_empty() || g.receiver.is_some()),
                    Member::Decl(Decl::Property(p)) => users && p.receiver.is_some(),
                    Member::Decl(Decl::Class(c)) => c.is_inner(),
                    _ => false,
                }) || extension
                    || host.uses_members_of(&body, loc);
                // (one of an API base of the second kind, `object : NavType<T>(…)`: the base's struct made of its
                // callbacks, `callbacks` — its state locals made before it, as before)
                let callbacks = matches!(supers.as_slice(), [sup] if sup.ty.simple_name().and_then(|n| self.super_kind(&n)).is_some_and(|k| matches!(k, hierarchy::SuperKind::Base(b) if !b.value.is_empty())));
                if !needs_class && (callbacks || uses_names(&body, &host.locals)) {
                    continue;
                }
                let class = Class {
                    annotations: Vec::new(),
                    modifiers: Modifiers { list: vec![Modifier { kind: ModifierKind::Private, loc }] },
                    kind: ClassKind::Class,
                    name: Ident { name: "Object".into(), backticked: false, loc },
                    type_params: Vec::new(),
                    primary_constructor: None,
                    supers,
                    constraints: Vec::new(),
                    enum_entries: Vec::new(),
                    body,
                    loc,
                };
                let start = self.hoist_local(&Decl::Class(Box::new(class)), &host.name, host.key, out);
                // (no name of Kotlin's: its value's type only)
                let rust = out[start].info.rust.clone();
                out[start].info.kotlin = "<object>".into();
                if let Some(names) = self.classes.locals.get_mut(&host.key) {
                    names.retain(|(_, r)| *r != rust);
                }
                self.classes.local_objects.insert(loc.start.offset, rust);
            }
        }
    }

    /// A function's local class (or object expression made one) beside it: its declarations found, their Rust names
    /// the function's (`host`, at `key`), their Kotlin names its; where they start in `out`.
    pub(super) fn hoist_local(&mut self, local: &Decl, host: &str, key: usize, out: &mut Vec<ClassDecl>) -> usize {
        let start = out.len();
        find_in(local, None, true, out);
        // (its Rust name the function's; one more of that name a number)
        let mut prefix = names::pascal(host);
        let root = out[start].info.rust.clone();
        let taken = |p: &str, out: &[ClassDecl]| out.iter().any(|o| o.info.rust == format!("{p}{root}"));
        if taken(&prefix, &out[..start]) {
            let mut n = 2;
            while taken(&format!("{prefix}{n}"), &out[..start]) {
                n += 1;
            }
            prefix = format!("{prefix}{n}");
        }
        let rename = |r: &mut String| *r = format!("{prefix}{r}");
        // ((stage 16 K6) the type parameters around it, its own (an inner class of it gets them through it))
        if let Some((params, constraints)) = self.classes.generic_scopes.get(&key).cloned()
            && let ClassAst::Class(c) = &mut out[start].ast
        {
            let lifted: Vec<TypeParam> =
                params.into_iter().filter(|p| !c.type_params.iter().any(|q| q.name.name == p.name.name)).collect();
            if !lifted.is_empty() {
                let names: Vec<String> = lifted.iter().map(|p| p.name.name.clone()).collect();
                c.constraints.extend(constraints.into_iter().filter(|k| names.contains(&k.name.name)));
                c.type_params.splice(0..0, lifted);
                out[start].info.type_params.splice(0..0, names.iter().cloned());
                out[start].info.lifted = names;
            }
        }
        for c in &mut out[start..] {
            rename(&mut c.info.rust);
            // ((stage 16 K3) what a local class holds is as private as it: its function's)
            let modifiers = match &mut c.ast {
                ClassAst::Class(k) => &mut k.modifiers,
                ClassAst::Object(o) => &mut o.modifiers,
            };
            if modifiers.visibility() == Visibility::Public && !modifiers.has(ModifierKind::Public) {
                modifiers.list.push(Modifier { kind: ModifierKind::Private, loc: local.loc() });
            }
            for r in [c.info.companion.as_mut(), c.info.inner.as_mut(), c.outer.as_mut()].into_iter().flatten() {
                rename(r);
            }
            let names = self.classes.locals.entry(key).or_default();
            names.push((overlay::intern(&c.info.kotlin), overlay::intern(&c.info.rust)));
            self.classes.local_fn.insert(c.info.rust.clone(), key);
        }
        start
    }

    /// (stage 17 K7) Whether a body property of a final class or an object is declared without a value its
    /// initializers give it (`val x: Int` then `init { x = 2 }`, Kotlin's definite assignment): typed, no accessors,
    /// not `lateinit`, `abstract`, delegated or an extension.
    pub(crate) fn deferred_property(p: &Property) -> bool {
        matches!(p.init, PropertyInit::None)
            && p.ty.is_some()
            && p.getter.is_none()
            && p.setter.is_none()
            && p.receiver.is_none()
            && matches!(p.binding, Binding::Name(_))
            && !p.modifiers.has(ModifierKind::Lateinit)
            && !p.modifiers.has(ModifierKind::Abstract)
            && !p.modifiers.has(ModifierKind::Expect)
    }

    /// The local class an object expression at `loc` was made (its Rust name).
    pub(crate) fn local_object(&self, loc: Loc) -> Option<String> {
        self.classes.local_objects.get(&loc.start.offset).cloned()
    }

    /// The overlay's items of a declaration: what a use of it finds (its names read in its scope, `class_scope`).
    pub(super) fn class_items(&mut self, d: &ClassDecl) -> Vec<index::Item> {
        let outer = self.enter_class_scope(d);
        let out = self.class_items_in(d);
        self.class_scope = outer;
        out
    }

    fn class_items_in(&mut self, d: &ClassDecl) -> Vec<index::Item> {
        let _locals = self.enter_locals_of(&d.info.rust);
        let mut out = Vec::new();
        let c = &d.info;
        // (an open, abstract or sealed class's members are its trait's: its subclasses' through it)
        let mowner = c.members_trait().unwrap_or_else(|| c.rust.clone());
        let cx = MemberCx {
            owner: mowner.clone(),
            shape: c.shape,
            companion: c.companion.clone(),
            outers: self.outers_of(c),
        };
        let members = match &d.ast {
            ClassAst::Class(k) => &k.body.members,
            ClassAst::Object(o) => &o.body.members,
        };
        let generic = |name: &str| -> String {
            let mut ps: Vec<String> = Vec::new();
            if let Some(o) = &c.inner
                && let Some(oc) = self.user_class_rust(o)
            {
                ps.extend(oc.type_params.iter().cloned());
            }
            ps.extend(c.type_params.iter().cloned());
            if ps.is_empty() { name.to_string() } else { format!("{name}<{}>", ps.join(", ")) }
        };
        let self_ty = generic(&c.rust);
        // (the type itself: a value the user's code names)
        let mut ty = item(&c.rust, &c.rust, Kind::Value, &c.rust);
        ty.ret = overlay::intern(&c.rust);
        ty.flags = 0;
        out.push(ty);
        if let ClassAst::Class(k) = &d.ast {
            match c.shape {
                Shape::Data | Shape::Plain => {
                    let params: Vec<Param> = k
                        .primary_constructor
                        .as_ref()
                        .map(|p| p.params.iter().map(|cp| cp.param.clone()).collect())
                        .unwrap_or_default();
                    // ((stage 14 WPB) an exception class's `message` and `cause`)
                    out.extend(self.exception_items(k, &c.rust));
                    // ((WPA-rest) an open exception class's members' trait has them too)
                    if let Some(t) = c.members_trait() {
                        out.extend(self.exception_items(k, &t));
                    }
                    let makes = matches!(c.inherit, hierarchy::Inherit::Final | hierarchy::Inherit::Open);
                    if let Some(outer) = c.inner.clone().filter(|_| makes) {
                        // (an inner class's constructor: a method of its outer class, `outer.Inner(…)`)
                        let mut ctor = item(&k.name.name, &k.name.name, Kind::Method, &outer);
                        let enum_outer = self.user_class_rust(&outer).is_some_and(|o| o.shape == Shape::Enum);
                        ctor.receiver = if enum_outer { Receiver::Value } else { Receiver::Ref };
                        ctor.params = self.item_params(&params, None);
                        ctor.ret = overlay::intern(&self_ty);
                        ctor.flags |= flags::NAMED;
                        out.push(ctor);
                    } else if makes
                        // ((stage 16) one made by its secondary constructors only: theirs, below)
                        && !(k.primary_constructor.is_none()
                            && members.iter().any(|m| matches!(m, Member::Constructor(_))))
                    {
                        let mut ctor = item(&k.name.name, &c.rust, Kind::Function, "");
                        ctor.params = self.item_params(&params, None);
                        ctor.ret = overlay::intern(&self_ty);
                        // ((stage 18) of a base of the second kind: the base's struct it makes)
                        if let Some(v) = self.callbacks_class_value(&c.rust) {
                            let text = self.rust_of_ty(&v, proc_macro2::Span::call_site()).to_string().replace(' ', "");
                            ctor.ret = overlay::intern(&text);
                        }
                        ctor.flags |= flags::NAMED;
                        if !c.type_params.is_empty() {
                            ctor.flags |= flags::TURBOFISH;
                        }
                        out.push(ctor);
                        if c.kotlin != k.name.name {
                            let mut q = ctor;
                            q.kotlin = overlay::intern(&c.kotlin);
                            out.push(q);
                        }
                    }
                    for (n, m) in members.iter().enumerate().filter_map(|(n, m)| match m {
                        Member::Constructor(s) => Some((n, s)),
                        _ => None,
                    }) {
                        let mut s = item(&k.name.name, &format!("__kz_ctor{n}"), Kind::Function, &c.rust);
                        s.params = self.item_params(&m.params, None);
                        s.ret = overlay::intern(&c.rust);
                        out.push(s);
                    }
                    if let Some(p) = &k.primary_constructor {
                        for cp in p.params.iter().filter(|cp| cp.property.is_some()) {
                            let ty = cp.param.ty.as_ref().map(|t| self.value_type_text(t)).unwrap_or_default();
                            out.push(self.property_item(
                                &cp.param.name.name,
                                &mowner,
                                &ty,
                                cp.property == Some(Mutability::Var),
                            ));
                        }
                    }
                    if c.shape == Shape::Data {
                        let props: Vec<&ConstructorParam> = k
                            .primary_constructor
                            .iter()
                            .flat_map(|p| &p.params)
                            .filter(|cp| cp.property.is_some())
                            .collect();
                        let mut copy = item("copy", "copy", Kind::Method, &c.rust);
                        copy.receiver = Receiver::Ref;
                        let mut ps: Vec<Param> = props.iter().map(|cp| cp.param.clone()).collect();
                        for p in &mut ps {
                            p.default = Some(Expr { kind: ExprKind::Null, loc: p.loc });
                        }
                        copy.params = self.item_params(&ps, None);
                        copy.ret = overlay::intern(&c.rust);
                        copy.flags |= flags::NAMED;
                        out.push(copy);
                        for (k, cp) in props.iter().enumerate() {
                            let name = format!("component{}", k + 1);
                            let mut it = item(&name, &name, Kind::Method, &c.rust);
                            it.receiver = Receiver::Ref;
                            it.ret = overlay::intern(
                                &cp.param.ty.as_ref().map(|t| self.value_type_text(t)).unwrap_or_default(),
                            );
                            out.push(it);
                        }
                    }
                }
                Shape::Enum => {
                    for e in &k.enum_entries {
                        let mut it = item(&e.name.name, &e.name.name, Kind::Variant, &c.rust);
                        it.ret = overlay::intern(&c.rust);
                        out.push(it);
                    }
                    for (name, ret) in [("name", "String"), ("ordinal", "i32")] {
                        let mut it = item(name, name, Kind::Property, &c.rust);
                        it.receiver = Receiver::Value;
                        it.ret = overlay::intern(ret);
                        out.push(it);
                    }
                    let list = format!("Vec<{}>", c.rust);
                    let mut entries = item("entries", "entries", Kind::Function, &c.rust);
                    entries.ret = overlay::intern(&list);
                    out.push(entries);
                    let mut values = item("values", "values", Kind::Function, &c.rust);
                    values.ret = overlay::intern(&list);
                    out.push(values);
                    // (an entry's own functions: methods only its body calls, under their hidden names; its own
                    // properties and the overridden ones' values: `enum_state`)
                    let k = &enum_state::renamed_entries(k);
                    for e in &k.enum_entries {
                        for m in e.body.iter().flat_map(|b| &b.members) {
                            let Member::Decl(Decl::Function(f)) = m else { continue };
                            if hierarchy::is_override(&f.modifiers) || f.receiver.is_some() {
                                continue;
                            }
                            let mut it = item(&f.name.name, &f.name.name, Kind::Method, &c.rust);
                            it.receiver = Receiver::Value;
                            it.params = self.item_params(&f.params, None);
                            it.ret = overlay::intern(&self.member_ret_text(f, &cx));
                            out.push(it);
                        }
                    }
                    out.extend(self.enum_hidden_items(k, &c.rust, &cx));
                    let mut value_of = item("valueOf", "value_of", Kind::Function, &c.rust);
                    value_of.params = overlay::intern_params(vec![index::Param {
                        rust: "value",
                        kotlin: "value",
                        ty: "impl Into<String>",
                        default: index::Default::None,
                        vararg: false,
                        lambda: None,
                    }]);
                    value_of.ret = overlay::intern(&c.rust);
                    out.push(value_of);
                    if let Some(p) = &k.primary_constructor {
                        for cp in p.params.iter().filter(|cp| cp.property.is_some()) {
                            let ty = cp.param.ty.as_ref().map(|t| self.value_type_text(t)).unwrap_or_default();
                            let var = cp.property == Some(Mutability::Var);
                            let mut it = self.property_item(&cp.param.name.name, &c.rust, &ty, var);
                            it.receiver = Receiver::Value;
                            out.push(it);
                        }
                    }
                }
                _ => {}
            }
        }
        // (the members: functions, properties)
        for m in members {
            let Member::Decl(decl) = m else { continue };
            match decl {
                Decl::Function(f) if f.receiver.is_none() => {
                    let rust = self.member_fn_rust(&c.rust, f);
                    // ((stage 17 K11) an open class's (an interface's) override named apart from what it overrides —
                    // beside a property of its name, `tag_0` of `RootOpen::tag` —: no method of its trait, the
                    // overridden one is what its values are called by)
                    if hierarchy::is_override(&f.modifiers)
                        && c.members_trait().is_some()
                        && self.overrides_renamed(&self.class_supers(&c.rust), f, &rust)
                    {
                        continue;
                    }
                    let mut it = item(&f.name.name, &rust, Kind::Method, &mowner);
                    it.receiver = if c.shape == Shape::Enum { Receiver::Value } else { Receiver::Ref };
                    // (a trait's method takes its values as they are: no `impl Into<…>`, which a trait object can't)
                    let in_trait = (mowner != c.rust || c.shape == Shape::Interface).then_some(&cx);
                    it.params = self.item_params(&f.params, in_trait);
                    it.ret = overlay::intern(&self.member_ret_text(f, &cx));
                    if f.params.iter().any(|p| p.default.is_some()) {
                        it.flags |= flags::NAMED;
                    }
                    if f.is_suspend() {
                        it.flags |= flags::SUSPEND;
                    }
                    out.push(it);
                }
                // ((stage 16) a member extension, `fun Point.scaled()`: a method of the class whose first parameter is
                // the value it extends, lent — what a call on that value in the class's scope finds, `p.scaled()`)
                Decl::Function(f) if f.type_params.is_empty() && !f.is_kompozable() => {
                    let Some(r) = &f.receiver else { continue };
                    let rust = self.member_fn_rust(&c.rust, f);
                    let mut it = item(&f.name.name, &rust, Kind::Method, &mowner);
                    it.receiver = if c.shape == Shape::Enum { Receiver::Value } else { Receiver::Ref };
                    let in_trait = (mowner != c.rust || c.shape == Shape::Interface).then_some(&cx);
                    let rt = self.quiet(|g| g.rust_type(r, TypePos::Value)).to_string();
                    let mut params = vec![index::Param {
                        rust: "__kz_ext",
                        kotlin: "this",
                        ty: overlay::intern(&format!("& {rt}")),
                        default: index::Default::None,
                        vararg: false,
                        lambda: None,
                    }];
                    params.extend(self.item_params(&f.params, in_trait).iter().cloned());
                    it.params = overlay::intern_params(params);
                    it.ret = overlay::intern(&self.member_ret_text(f, &cx));
                    if f.params.iter().any(|p| p.default.is_some()) {
                        it.flags |= flags::NAMED;
                    }
                    if f.is_suspend() {
                        it.flags |= flags::SUSPEND;
                    }
                    out.push(it);
                }
                Decl::Property(p) if p.receiver.is_none() => {
                    let Binding::Name(n) = &p.binding else { continue };
                    let ty = self.member_property_ty(p, &cx);
                    let text = self.rust_of_ty(&ty, Span::call_site()).to_string();
                    let text = match &p.ty {
                        Some(t) => self.value_type_text(t),
                        None => text,
                    };
                    // ((stage 17 K7) one declared without a value: set by the initializers (`x = …`), a `val` too;
                    // (K8) a data class's as well — one with a base class keeps it in a cell its initializers set)
                    let deferred = Self::deferred_property(p)
                        && matches!(c.shape, Shape::Plain | Shape::Data | Shape::Object | Shape::Companion);
                    if deferred {
                        self.classes.deferred.insert((mowner.clone(), n.name.clone()));
                        if !p.is_var() {
                            self.classes.deferred_vals.insert((mowner.clone(), n.name.clone()));
                        }
                    }
                    let mut it = self.property_item(&n.name, &mowner, &text, p.is_var() || deferred);
                    if c.shape == Shape::Enum {
                        it.receiver = Receiver::Value;
                    }
                    out.push(it);
                }
                _ => {}
            }
        }
        out
    }

    pub(super) fn property_item(&mut self, kotlin: &str, owner: &str, ty: &str, var: bool) -> index::Item {
        let mut it = item(kotlin, &snake(kotlin), Kind::Property, owner);
        it.receiver = Receiver::Ref;
        it.ret = overlay::intern(ty);
        if var {
            it.flags |= flags::SETTER;
        }
        it
    }

    /// A type as the index's text for a value of it (Rust's, as `quote` prints it).
    pub(crate) fn value_type_text(&mut self, t: &Type) -> String {
        self.quiet(|g| g.rust_type(t, TypePos::Value)).to_string()
    }

    /// Parameters as the index's.
    pub(super) fn item_params(&mut self, params: &[Param], in_trait: Option<&MemberCx>) -> &'static [index::Param] {
        let mut out = Vec::new();
        for p in params {
            let Some(t) = &p.ty else { continue };
            let pos = match (in_trait, p.default.is_some()) {
                (Some(_), _) => TypePos::Value,
                (None, true) => TypePos::DefaultedParam,
                (None, false) => TypePos::Param,
            };
            let ty = self.quiet(|g| g.rust_type(t, pos)).to_string();
            let ut = self.unaliased(t);
            let lambda = ut.as_function().filter(|_| !ut.nullable).map(|ft| {
                let l = self.quiet(|g| g.lambda_info(ft, true));
                index::Lambda {
                    kind: index::LambdaKind::Fn,
                    inputs: overlay::intern_strs(l.inputs.iter().map(|s| overlay::intern(s)).collect()),
                    output: overlay::intern(&l.output),
                    receiver: overlay::intern(l.receiver.as_deref().unwrap_or("")),
                    suspend: l.suspend,
                    boxed: false,
                }
            });
            out.push(index::Param {
                rust: overlay::intern(&snake(&p.name.name)),
                kotlin: overlay::intern(&p.name.name),
                ty: overlay::intern(&ty),
                default: if p.default.is_some() { index::Default::Rust("_") } else { index::Default::None },
                vararg: p.is_vararg(),
                lambda,
            });
        }
        overlay::intern_params(out)
    }
}

/// (stage 16) What `d` has that may declare local classes — a function, an accessor, a class's (an object's) members,
/// init blocks and constructors —, each with its name, its place and the declarations of its blocks (`stmt`'s
/// `local_decls`).
/// (stage 16 K6) The type parameters (and `where` bounds) each place of `d` that may declare local classes sees — a
/// function's, its class's, the functions' and classes' it is local to —, by the key `local_hosts` gives the place.
fn generic_scopes(d: &Decl, outer: &[TypeParam], out: &mut HashMap<usize, (Vec<TypeParam>, Vec<TypeConstraint>)>) {
    fn with(outer: &[TypeParam], own: &[TypeParam]) -> Vec<TypeParam> {
        let mut all: Vec<TypeParam> =
            outer.iter().filter(|p| !own.iter().any(|q| q.name.name == p.name.name)).cloned().collect();
        all.extend(own.iter().cloned());
        all
    }
    fn insert(
        out: &mut HashMap<usize, (Vec<TypeParam>, Vec<TypeConstraint>)>,
        key: usize,
        params: &[TypeParam],
        constraints: &[TypeConstraint],
    ) {
        if !params.is_empty() {
            out.insert(key, (params.to_vec(), constraints.to_vec()));
        }
    }
    match d {
        Decl::Function(f) => {
            let params = with(outer, &f.type_params);
            insert(out, f.loc.start.offset, &params, &f.constraints);
            for l in stmt::body_local_decls(f.body.as_ref()) {
                generic_scopes(&l, &params, out);
            }
        }
        Decl::Property(p) => {
            let params = with(outer, &p.type_params);
            insert(out, p.loc.start.offset, &params, &p.constraints);
            let mut decls = Vec::new();
            for a in [&p.getter, &p.setter].into_iter().flatten() {
                decls.extend(stmt::body_local_decls(a.body.as_ref()));
            }
            if let PropertyInit::Value(e) | PropertyInit::Delegate(e) = &p.init {
                stmt::expr_local_decls(e, &mut decls);
            }
            for l in decls {
                generic_scopes(&l, &params, out);
            }
        }
        Decl::Class(_) | Decl::Object(_) => {
            let (own, body, inner) = match d {
                Decl::Class(c) => (c.type_params.as_slice(), &c.body, c.is_inner()),
                Decl::Object(o) => (&[][..], &o.body, false),
                _ => return,
            };
            let params = with(outer, own);
            for m in &body.members {
                match m {
                    // (a nested class sees no type parameter of its outer class; an inner one does)
                    Member::Decl(d @ (Decl::Class(_) | Decl::Object(_))) => {
                        let nested_inner = matches!(d, Decl::Class(c) if c.is_inner()) || inner;
                        generic_scopes(d, if nested_inner { &params } else { &[] }, out);
                    }
                    Member::Decl(d) => generic_scopes(d, &params, out),
                    Member::Init(b) => {
                        insert(out, b.loc.start.offset, &params, &[]);
                        let mut decls = Vec::new();
                        stmt::local_decls(b, &mut decls);
                        for l in decls {
                            generic_scopes(&l, &params, out);
                        }
                    }
                    Member::Constructor(c) => {
                        insert(out, c.loc.start.offset, &params, &[]);
                        let mut decls = Vec::new();
                        if let Some(b) = &c.body {
                            stmt::local_decls(b, &mut decls);
                        }
                        for l in decls {
                            generic_scopes(&l, &params, out);
                        }
                    }
                }
            }
        }
        Decl::TypeAlias(_) | Decl::Failed { .. } => {}
    }
}

fn local_hosts(d: &Decl, hosts: &mut Vec<(String, usize, Vec<Decl>)>) {
    let mut push = |name: String, key: usize, decls: Vec<Decl>| {
        if !decls.is_empty() {
            hosts.push((name, key, decls));
        }
    };
    match d {
        Decl::Function(f) => push(f.name.name.clone(), f.loc.start.offset, stmt::body_local_decls(f.body.as_ref())),
        Decl::Property(p) => {
            let Binding::Name(n) = &p.binding else { return };
            let mut decls = Vec::new();
            for a in [&p.getter, &p.setter].into_iter().flatten() {
                decls.extend(stmt::body_local_decls(a.body.as_ref()));
            }
            if let PropertyInit::Value(e) | PropertyInit::Delegate(e) = &p.init {
                stmt::expr_local_decls(e, &mut decls);
            }
            push(n.name.clone(), p.loc.start.offset, decls);
        }
        Decl::Class(_) | Decl::Object(_) => {
            let (name, body) = match d {
                Decl::Class(c) => (c.name.name.clone(), &c.body),
                Decl::Object(o) => (o.name.as_ref().map_or("Companion".to_string(), |n| n.name.clone()), &o.body),
                _ => return,
            };
            for m in &body.members {
                match m {
                    Member::Decl(d) => local_hosts(d, hosts),
                    Member::Init(b) => {
                        let mut decls = Vec::new();
                        stmt::local_decls(b, &mut decls);
                        if !decls.is_empty() {
                            hosts.push((format!("{name}Init"), b.loc.start.offset, decls));
                        }
                    }
                    Member::Constructor(c) => {
                        let mut decls = Vec::new();
                        if let Some(b) = &c.body {
                            stmt::local_decls(b, &mut decls);
                        }
                        if !decls.is_empty() {
                            hosts.push((format!("{name}Constructor"), c.loc.start.offset, decls));
                        }
                    }
                }
            }
        }
        Decl::TypeAlias(_) | Decl::Failed { .. } => {}
    }
}

/// Whether an object expression's body has more than overriding functions and values (what `object_expr` makes
/// closures and values of): members of its own (its value's type shows them), state, an `init` block, suspending
/// functions — a class's.
fn has_own_members(body: &ClassBody) -> bool {
    body.members.iter().any(|m| match m {
        Member::Decl(Decl::Function(f)) => {
            !hierarchy::is_override(&f.modifiers) || f.is_suspend() || !f.type_params.is_empty() || f.receiver.is_some()
        }
        Member::Decl(Decl::Property(p)) => {
            !hierarchy::is_override(&p.modifiers) || p.is_var() || !matches!(p.init, PropertyInit::Value(_))
        }
        Member::Init(_) => true,
        _ => false,
    })
}

/// (stage 16 K3) What holds object expressions (`find_locals`): a function, an accessor, an initializer, an init block,
/// a constructor — its local classes' name prefix and key (as `local_hosts` gives them), its bodies, and the names of
/// its locals (parameters, `val`s and `var`s, local functions, lambdas' parameters: what an object in it may use).
#[derive(Clone)]
struct ObjectHost {
    name: String,
    key: usize,
    exprs: Vec<Expr>,
    blocks: Vec<Block>,
    locals: Vec<String>,
}

impl ObjectHost {
    fn function(f: &Function) -> ObjectHost {
        let mut h = ObjectHost {
            name: f.name.name.clone(),
            key: f.loc.start.offset,
            exprs: f.params.iter().filter_map(|p| p.default.clone()).collect(),
            blocks: Vec::new(),
            locals: f.params.iter().map(|p| p.name.name.clone()).collect(),
        };
        h.add_body(f.body.as_ref());
        h.find_locals();
        h
    }

    fn property(p: &Property) -> Option<ObjectHost> {
        let Binding::Name(n) = &p.binding else { return None };
        let mut h = ObjectHost {
            name: n.name.clone(),
            key: p.loc.start.offset,
            exprs: Vec::new(),
            blocks: Vec::new(),
            locals: Vec::new(),
        };
        if let PropertyInit::Value(e) | PropertyInit::Delegate(e) = &p.init {
            h.exprs.push(e.clone());
        }
        for a in [&p.getter, &p.setter].into_iter().flatten() {
            h.add_body(a.body.as_ref());
        }
        h.find_locals();
        Some(h)
    }

    /// The hosts of a class's members.
    fn members(d: &ClassDecl) -> Vec<ObjectHost> {
        let (name, body) = match &d.ast {
            ClassAst::Class(c) => (c.name.name.clone(), &c.body),
            ClassAst::Object(o) => (o.name.as_ref().map_or_else(|| d.info.rust.clone(), |n| n.name.clone()), &o.body),
        };
        let mut out = Vec::new();
        for m in &body.members {
            match m {
                Member::Decl(Decl::Function(f)) => out.push(ObjectHost::function(f)),
                Member::Decl(Decl::Property(p)) => out.extend(ObjectHost::property(p)),
                Member::Init(b) => {
                    let mut h = ObjectHost {
                        name: format!("{name}Init"),
                        key: b.loc.start.offset,
                        exprs: Vec::new(),
                        blocks: vec![b.clone()],
                        locals: Vec::new(),
                    };
                    h.find_locals();
                    out.push(h);
                }
                Member::Constructor(c) => {
                    let mut h = ObjectHost {
                        name: format!("{name}Constructor"),
                        key: c.loc.start.offset,
                        exprs: c.delegation.iter().flat_map(|d| d.args.iter().map(|a| a.value.clone())).collect(),
                        blocks: c.body.iter().cloned().collect(),
                        locals: c.params.iter().map(|p| p.name.name.clone()).collect(),
                    };
                    h.find_locals();
                    out.push(h);
                }
                _ => {}
            }
        }
        out
    }

    fn add_body(&mut self, b: Option<&FunctionBody>) {
        match b {
            Some(FunctionBody::Block(b)) => self.blocks.push(b.clone()),
            Some(FunctionBody::Expr(e)) => self.exprs.push(e.clone()),
            None => {}
        }
    }

    fn walk(&self, f: &mut impl FnMut(&Expr)) {
        for e in &self.exprs {
            generics::walk_expr(e, f);
        }
        for b in &self.blocks {
            generics::walk_block(b, f);
        }
    }

    /// Its locals' names, added to its parameters'.
    fn find_locals(&mut self) {
        fn block(b: &Block, out: &mut Vec<String>) {
            for s in &b.stmts {
                match &s.kind {
                    StmtKind::Decl(Decl::Property(p)) => match &p.binding {
                        Binding::Name(n) => out.push(n.name.clone()),
                        Binding::Destructure(es) => out.extend(es.iter().map(|e| e.name.name.clone())),
                    },
                    StmtKind::Decl(Decl::Function(g)) => out.push(g.name.name.clone()),
                    StmtKind::For { body, .. } | StmtKind::While { body, .. } | StmtKind::DoWhile { body, .. } => {
                        block(body, out)
                    }
                    _ => {}
                }
            }
        }
        let mut out = std::mem::take(&mut self.locals);
        for b in &self.blocks {
            block(b, &mut out);
        }
        self.walk(&mut |e| match &e.kind {
            ExprKind::Lambda(l) => {
                block(&l.body, &mut out);
                match &l.params {
                    None => out.push("it".into()),
                    Some(ps) => out.extend(ps.iter().flat_map(|p| binding_names(&p.binding))),
                }
            }
            ExprKind::If { then, otherwise, .. } => {
                block(then, &mut out);
                if let Some(o) = otherwise {
                    block(o, &mut out);
                }
            }
            _ => {}
        });
        // (a `for` loop's variables)
        out.extend(self.blocks.iter().flat_map(for_vars));
        self.locals = out;
    }

    /// Its object expressions (not those inside them).
    fn objects(&self) -> Vec<(Vec<SuperType>, ClassBody, Loc)> {
        let mut out = Vec::new();
        self.walk(&mut |e| {
            if let ExprKind::Object { supers, body } = &e.kind {
                out.push((supers.clone(), body.clone(), e.loc));
            }
        });
        out
    }

    /// Whether the members of its own of the object at `loc` are used from outside it (`x.refresh()`).
    fn uses_members_of(&self, body: &ClassBody, loc: Loc) -> bool {
        let own: Vec<&str> = body
            .members
            .iter()
            .filter_map(|m| match m {
                Member::Decl(Decl::Function(f)) if !hierarchy::is_override(&f.modifiers) => Some(f.name.name.as_str()),
                Member::Decl(Decl::Property(p)) if !hierarchy::is_override(&p.modifiers) => match &p.binding {
                    Binding::Name(n) => Some(n.name.as_str()),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        let mut used = false;
        self.walk(&mut |e| {
            if let ExprKind::Member { name, .. } = &e.kind
                && own.contains(&name.name.as_str())
                && !(e.loc.start.offset >= loc.start.offset && e.loc.end.offset <= loc.end.offset)
            {
                used = true;
            }
        });
        used
    }
}

/// The names a binding declares.
fn binding_names(b: &Binding) -> Vec<String> {
    match b {
        Binding::Name(n) => vec![n.name.clone()],
        Binding::Destructure(es) => es.iter().map(|e| e.name.name.clone()).collect(),
    }
}

/// The variables of a block's `for` loops (and those nested in its statements).
fn for_vars(b: &Block) -> Vec<String> {
    let mut out = Vec::new();
    for s in &b.stmts {
        if let StmtKind::For { binding, body, .. } = &s.kind {
            out.extend(binding_names(binding));
            out.extend(for_vars(body));
        }
    }
    out
}

/// Whether an object expression's members use any of `names`.
fn uses_names(body: &ClassBody, names: &[String]) -> bool {
    let mut used = false;
    let mut look = |e: &Expr| {
        if let ExprKind::Name(n) = &e.kind {
            used |= names.contains(&n.name);
        }
    };
    for m in &body.members {
        match m {
            Member::Decl(Decl::Function(g)) => generics::walk_body(g.body.as_ref(), &mut look),
            Member::Decl(Decl::Property(p)) => {
                if let PropertyInit::Value(e) | PropertyInit::Delegate(e) = &p.init {
                    generics::walk_expr(e, &mut look);
                }
                for a in [&p.getter, &p.setter].into_iter().flatten() {
                    generics::walk_body(a.body.as_ref(), &mut look);
                }
            }
            Member::Init(b) => generics::walk_block(b, &mut look),
            _ => {}
        }
    }
    used
}
