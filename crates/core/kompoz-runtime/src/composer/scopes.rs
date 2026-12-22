//! Restartable scopes: running and restarting them, the snapshot observers they read through, frame requests.

use super::*;

impl Composer {
    /// A restartable call: its group, and its body run unless `args` equal the last ones (`equals`) and nothing
    /// it read changed.
    pub(crate) fn restartable(
        &self,
        key: u64,
        args: Rc<dyn Any>,
        equals: Option<fn(&dyn Any, &dyn Any) -> bool>,
        body: Rc<dyn Fn(&dyn Any)>,
    ) {
        let existing = {
            let mut st = self.state.borrow_mut();
            let st = &mut *st;
            let g = Self::begin_group(st, key);
            (g, st.groups.get(g.0).scope)
        };
        // Invalidated only by derived states it read: as valid as before unless one of them changed.
        if let (_, Some(s)) = existing {
            self.still_invalid(s);
        }
        let s = {
            let mut st = self.state.borrow_mut();
            let st = &mut *st;
            let (g, scope) = existing;
            match scope {
                Some(s) => {
                    let scope = st.scopes.get(s.0);
                    if !scope.invalid
                        && let (Some(eq), Some(last)) = (equals, &scope.args)
                        // (compared unobserved: an argument whose `==` reads a state — a Kotlin `List` viewing a
                        // state list, compared by its elements — subscribes nothing, and the composer stays lent)
                        && crate::read::without_read_observation(|| eq(&**last, &*args))
                    {
                        st.stats.scopes_skipped += 1; // the same arguments, nothing it read changed: as it is
                        return;
                    }
                    let scope = st.scopes.get_mut(s.0);
                    let old = (scope.args.replace(args), scope.body.replace(body));
                    st.garbage.push(Box::new(old));
                    s
                }
                None => {
                    let s = ScopeId(st.scopes.insert(Scope {
                        group: Some(g),
                        body: Some(body),
                        args: Some(args),
                        on_invalidated: None,
                        reads: Vec::new(),
                        tracked: Vec::new(),
                        invalid: false,
                        invalid_for: None,
                        reuse_on_restart: false,
                    }));
                    st.groups.get_mut(g.0).scope = Some(s);
                    s
                }
            }
        };
        // A paused composition pauses here, at a restartable call (Compose's restart group boundary), when asked:
        // the scope keeps what it had and is composed by the next resume.
        let pausing = self.state.borrow().pausing.clone();
        if let Some(should_pause) = pausing
            && should_pause()
        {
            let mut st = self.state.borrow_mut();
            let reusing = st.reusing > 0;
            let scope = st.scopes.get_mut(s.0);
            scope.invalid = true; // (queued by the next resume: `paused_scopes`)
            scope.invalid_for = None;
            scope.reuse_on_restart |= reusing;
            st.paused_scopes.push(s);
            return;
        }
        self.run(s);
    }

    /// Runs `s`'s body in its group, its reads recorded.
    pub(super) fn run(&self, s: ScopeId) {
        let (outer, body, args, reuse) = {
            let mut st = self.state.borrow_mut();
            let st = &mut *st;
            // (once, whoever runs it: left for a later run, that one would reuse what this one makes)
            let reuse = std::mem::take(&mut st.scopes.get_mut(s.0).reuse_on_restart);
            st.reusing += u32::from(reuse);
            let outer = st.current_scope.replace(s);
            Self::clear_reads(st, s);
            st.timed_scopes.retain(|t| t.1 != s); // (asked again if still due)
            let scope = st.scopes.get_mut(s.0);
            scope.invalid = false;
            scope.invalid_for = None;
            let (body, args, g) = (scope.body.clone(), scope.args.clone(), scope.group.expect("an observer run"));
            st.groups.get_mut(g.0).composed_in = st.pass; // (a restarted scope's: composed in this pass)
            Self::enter(st, g);
            (outer, body, args, reuse)
        };
        observe_reads(self.reader.clone(), || {
            if let (Some(body), Some(args)) = (body, args) {
                body(&*args);
            }
        });
        self.end_group();
        let mut st = self.state.borrow_mut();
        st.current_scope = outer;
        st.reusing -= u32::from(reuse);
        st.stats.scopes_run += 1;
    }

    /// Runs a scope on its own, without its parent: the composition locals come from the providers above it, and
    /// the node it emits into is told its children.
    pub(super) fn restart(&self, s: ScopeId) {
        let context_locals = self.parent.as_ref().map(|p| p.0.locals.borrow().clone()).unwrap_or_default();
        {
            let mut st = self.state.borrow_mut();
            let st = &mut *st;
            let g = st.scopes.get(s.0).group.unwrap();
            st.frames.clear();
            st.locals = context_locals;
            let above = Self::locals_above(st, g);
            st.locals.extend(above);
            st.current_scope = None;
        }
        self.run(s);
        let update = {
            let mut st = self.state.borrow_mut();
            let st = &mut *st;
            let locals = std::mem::take(&mut st.locals); // (what they hold isn't the composer's to keep)
            st.garbage.push(Box::new(locals));
            let g = st.scopes.try_get(s.0).and_then(|s| s.group);
            g.and_then(|g| Self::parent_node_update(st, g))
        };
        if let Some((node, children)) = update {
            node.set_children(&children);
        }
    }

    /// A group-less scope recording reads for `on_invalidated` (a derived state's).
    pub(crate) fn new_observer(&self, on_invalidated: Rc<dyn Fn()>) -> ScopeId {
        let mut st = self.state.borrow_mut();
        ScopeId(st.scopes.insert(Scope {
            group: None,
            body: None,
            args: None,
            on_invalidated: Some(on_invalidated),
            reads: Vec::new(),
            tracked: Vec::new(),
            invalid: false,
            invalid_for: None,
            reuse_on_restart: false,
        }))
    }

    pub(crate) fn remove_observer(&self, s: ScopeId) {
        let garbage = {
            let mut st = self.state.borrow_mut();
            let st = &mut *st;
            Self::remove_scope(st, s);
            if st.composing { Vec::new() } else { std::mem::take(&mut st.garbage) }
        };
        drop(garbage);
    }

    /// Runs `f` with its reads recorded into the observer `s`.
    pub(crate) fn observe_into<R>(self: &Rc<Self>, s: ScopeId, f: impl FnOnce() -> R) -> R {
        let outer = {
            let mut st = self.state.borrow_mut();
            let st = &mut *st;
            Self::clear_reads(st, s);
            st.current_scope.replace(s)
        };
        let r = with_current(self, || observe_reads(self.reader.clone(), f));
        self.state.borrow_mut().current_scope = outer;
        r
    }

    /// The running scope composed again at the next frame (an animation's).
    pub(crate) fn request_frame(&self) {
        let mut st = self.state.borrow_mut();
        if let Some(s) = st.current_scope
            && !st.frame_scopes.contains(&s)
        {
            st.frame_scopes.push(s);
        }
    }

    /// The running scope composed again at the frame at `frame_time_nanos` (or the first after), not on those
    /// before: an animation read elsewhere telling its scope when it is done.
    pub(crate) fn request_frame_at(&self, frame_time_nanos: i64) {
        let mut st = self.state.borrow_mut();
        let Some(s) = st.current_scope else { return };
        if let Some(t) = st.timed_scopes.iter_mut().find(|t| t.1 == s) {
            t.0 = t.0.min(frame_time_nanos);
        } else {
            st.timed_scopes.push((frame_time_nanos, s));
        }
    }

    pub(crate) fn frame_time(&self) -> i64 {
        self.state.borrow().frame_time
    }
}
