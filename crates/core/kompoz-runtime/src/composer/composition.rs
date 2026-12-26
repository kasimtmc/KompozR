//! The composition: what it composes ([`Content`]), [`Composition`] (its first composition, recomposition,
//! deactivation and disposal) and the composer's composing passes and applied changes.

use super::*;

/// What a composition composes: a closure, or a `#[kompozable]` function taking no arguments (or only defaulted
/// ones).
pub trait Content {
    fn compose(&self);
}

impl<F: Fn()> Content for F {
    fn compose(&self) {
        self()
    }
}

/// A composition: content composed into a tree of groups, emitting into `root`'s node, recomposed where what it
/// read changed (Compose's `Composition`, which is also its `ReusableComposition` and `PausableComposition`).
///
/// A root composition ([`new`](Composition::new)) is driven by its host: [`recompose`](Composition::recompose)
/// at every frame (after [`Snapshot::send_apply_notifications`]) runs what has to run again, in it and then in
/// the child compositions made from its contexts (each after the one it was made from, as Compose's
/// Recomposer has parents recompose before their children). A child composition
/// ([`with_parent`](Composition::with_parent): a [`SubcomposeLayout`]'s slot, content composed elsewhere) sees
/// its parent's composition locals where the context was taken, continues its composite key there, and composes
/// at once when its content is set.
///
/// It can be deactivated ([`deactivate`](Composition::deactivate): its remembered values forgotten, its groups
/// and nodes kept) and composed again reusing them ([`set_content_with_reuse`](Composition::set_content_with_reuse):
/// state starts over, nodes are reused), and its content can be composed a piece at a time
/// ([`set_pausable_content`](Composition::set_pausable_content)) before it is applied. Dropped, it is disposed of.
///
/// [`SubcomposeLayout`]: ../kompoz_ui/layout/fn.SubcomposeLayout.html
pub struct Composition {
    composer: Rc<Composer>,
    _observer: ObserverHandle,
    disposed: std::cell::Cell<bool>,
}

/// Compose's `ReusableComposition`: a composition that can be deactivated and composed again reusing its nodes
/// (every [`Composition`] can).
pub type ReusableComposition = Composition;

/// Compose's `PausableComposition`: a composition whose content can be composed a piece at a time (every
/// [`Composition`] can: [`set_pausable_content`](Composition::set_pausable_content)).
pub type PausableComposition = Composition;

impl Composition {
    /// A root composition emitting into `root` (none: nodes emitted at the top are kept by no one).
    pub fn new(root: Option<Rc<dyn Node>>) -> Composition {
        Self::make(root, None)
    }

    /// A child composition of the composition `parent` was taken in, emitting into `root` (Compose's
    /// `Composition(applier, parent)`): it sees the locals provided where `parent` was taken, its composite keys
    /// continue that position's, and it is recomposed with its parent's, after it.
    pub fn with_parent(root: Option<Rc<dyn Node>>, parent: &CompositionContext) -> Composition {
        let composition = Self::make(root, Some(parent.clone()));
        parent.0.children.borrow_mut().push(Rc::downgrade(&composition.composer));
        composition
    }

    fn make(root: Option<Rc<dyn Node>>, parent: Option<CompositionContext>) -> Composition {
        let composer = Composer::new(parent);
        {
            let mut st = composer.state.borrow_mut();
            let mut g = Group::new(None, 0);
            g.node = root;
            let id = GroupId(st.groups.insert(g));
            st.root = Some(id);
        }
        let pending = composer.pending.clone();
        let observer = Snapshot::register_apply_observer(move |changed| pending.lock().extend_from_slice(changed));
        Composition { composer, _observer: observer, disposed: std::cell::Cell::new(false) }
    }

    /// Whether it was made from a context (a child composition).
    pub fn is_child(&self) -> bool {
        self.composer.parent.is_some()
    }

    /// The root scope composing `content`, made the first time (not composed yet).
    fn set_root_content(&self, content: impl Content + 'static, reuse: bool) -> ScopeId {
        assert!(!self.disposed.get(), "kompoz: the composition was disposed of");
        let mut st = self.composer.state.borrow_mut();
        let st = &mut *st;
        assert!(!st.paused, "kompoz: a paused composition of it is under way: apply or cancel it first");
        let root = st.root.unwrap();
        let body: Rc<dyn Fn(&dyn Any)> = Rc::new(move |_| content.compose());
        let reuse = std::mem::take(&mut st.deactivated) || reuse;
        let s = match st.groups.get(root.0).scope {
            Some(s) => {
                let old = st.scopes.get_mut(s.0).body.replace(body);
                st.garbage.push(Box::new(old));
                s
            }
            None => {
                let s = ScopeId(st.scopes.insert(Scope {
                    group: Some(root),
                    body: Some(body),
                    args: Some(Rc::new(())),
                    on_invalidated: None,
                    reads: Vec::new(),
                    tracked: Vec::new(),
                    invalid: false,
                    invalid_for: None,
                    reuse_on_restart: false,
                }));
                st.groups.get_mut(root.0).scope = Some(s);
                s
            }
        };
        st.scopes.get_mut(s.0).reuse_on_restart |= reuse;
        s
    }

    /// Sets what it composes (Compose's `setContent`): a closure, or a `#[kompozable]` taking no arguments. A root
    /// composition composes it at the next `recompose`; a child one at once. One deactivated composes it reusing
    /// what it kept, as with [`set_content_with_reuse`](Composition::set_content_with_reuse).
    pub fn set_content(&self, content: impl Content + 'static) {
        let s = self.set_root_content(content, false);
        self.composer.invalidate_scope(s);
        self.compose_child_now();
    }

    /// Sets what it composes reusing what it composed before (Compose's `ReusableComposition.setContentWithReuse`):
    /// the groups that match are composed as new ones (their remembered values forgotten, their scopes run) and
    /// the nodes they emit reused ([`Node::on_reuse`]), not made again. A root composition composes it at the
    /// next `recompose`; a child one at once.
    pub fn set_content_with_reuse(&self, content: impl Content + 'static) {
        let s = self.set_root_content(content, true);
        self.composer.invalidate_scope(s);
        self.compose_child_now();
    }

    /// A child composition composes what waits at once (the frame time its recomposer last composed at).
    fn compose_child_now(&self) {
        if self.is_child() {
            let t = self.composer.recomposer.frame_time.get();
            self.composer.recompose(t);
        }
    }

    /// Sets what it composes without composing it (Compose's `PausableComposition.setPausableContent`): the
    /// [`PausedComposition`] it gives composes it a piece at a time as it is resumed, and applies it once
    /// complete. Until then nothing it composes is remembered or run, and it isn't recomposed by its host.
    pub fn set_pausable_content(&self, content: impl Content + 'static) -> PausedComposition {
        self.set_pausable(content, false)
    }

    /// The same reusing what it composed before (Compose's `setPausableContentWithReuse`).
    pub fn set_pausable_content_with_reuse(&self, content: impl Content + 'static) -> PausedComposition {
        self.set_pausable(content, true)
    }

    fn set_pausable(&self, content: impl Content + 'static, reuse: bool) -> PausedComposition {
        let s = self.set_root_content(content, reuse);
        self.composer.invalidate_scope(s);
        {
            let mut st = self.composer.state.borrow_mut();
            st.paused = true;
            st.cancelled = false;
        }
        PausedComposition::new(self.composer.clone())
    }

    /// Deactivates it (Compose's `ReusableComposition.deactivate`): what it remembered is forgotten and its effects
    /// disposed of, its groups and nodes kept ([`Node::on_deactivate`]) to be reused by the next
    /// [`set_content_with_reuse`](Composition::set_content_with_reuse); until then nothing in it recomposes.
    pub fn deactivate(&self) {
        {
            let mut st = self.composer.state.borrow_mut();
            let st = &mut *st;
            assert!(!st.composing, "kompoz: a composition deactivated while it composes");
            st.paused = false;
            let root = st.root.unwrap();
            for c in st.groups.get(root.0).children.clone() {
                Composer::strip(st, c, true);
            }
            if let Some(s) = st.groups.get(root.0).scope {
                Composer::clear_reads(st, s);
                st.invalid.retain(|x| *x != s);
                let scope = st.scopes.get_mut(s.0);
                scope.invalid = false;
                scope.invalid_for = None;
            }
            st.invalid.clear();
            st.paused_scopes.clear();
            st.frame_scopes.clear();
            st.timed_scopes.clear();
            let parked = std::mem::take(&mut st.parked);
            Composer::destroy_in_call_order(st, parked);
            st.deactivated = true;
        }
        self.composer.pending.lock().clear();
        self.composer.apply_changes();
    }

    /// Whether it is deactivated (and not composed again since).
    pub fn is_deactivated(&self) -> bool {
        self.composer.state.borrow().deactivated
    }

    /// Runs what has to run again (what read states changed since), then does the same in the child compositions
    /// made from its contexts, each after the one it was made from (Compose's Recomposer: parents before
    /// children); those deactivated, paused or disposed of are left alone. False if there was nothing to do.
    pub fn recompose(&self, frame_time_nanos: i64) -> bool {
        if self.disposed.get() || !self.composer.recomposes() {
            return false;
        }
        // (the root's first recomposition at a frame's time is the frame Compose's Recomposer runs: what waits for
        // its end runs after it, not after the passes a layout asks for later in the same frame)
        let frame = !self.is_child() && self.composer.recomposer.start_frame(frame_time_nanos);
        if !self.is_child() {
            self.composer.recomposer.frame_time.set(frame_time_nanos);
        }
        let mut any = self.composer.recompose(frame_time_nanos);
        for child in self.composer.descendants() {
            if child.recomposes() {
                any |= child.recompose(frame_time_nanos);
            }
        }
        if any {
            // What the passes applied is sorted to its readers now, as Compose tells its apply observers as a
            // snapshot is applied: a derived state made in a composition that read what was written is brought up
            // to date (Compose's observer computes it again to compare) and, its value changed, its readers outside
            // the composition are told — a lazy list's measure reading its items, laid out again in this frame, not
            // with the old items until the next recomposition takes the change.
            for composer in std::iter::once(self.composer.clone()).chain(self.composer.descendants()) {
                if composer.recomposes() && !composer.state.borrow().composing {
                    composer.take_pending();
                }
            }
        }
        if frame {
            self.composer.recomposer.complete_frame();
        }
        any
    }

    /// Whether something waits to be recomposed in it or its child compositions (states changed and applied,
    /// not recomposed yet).
    pub fn has_invalidations(&self) -> bool {
        self.composer.has_invalidations()
            || self.composer.descendants().iter().any(|c| c.recomposes() && c.has_invalidations())
    }

    /// Whether a scope in it or its child compositions asked to be composed again at a frame (an animation running),
    /// or something waits for a frame's end (Compose's Recomposer counts both as awaiting a frame).
    pub fn has_frame_scopes(&self) -> bool {
        if !self.is_child() && self.composer.recomposer.has_frame_end_callbacks() {
            return true;
        }
        std::iter::once(self.composer.clone()).chain(self.composer.descendants()).any(|c| {
            let st = c.state.borrow();
            c.recomposes() && (!st.frame_scopes.is_empty() || !st.timed_scopes.is_empty())
        })
    }

    /// The scopes that asked for this frame (the next, or one by `frame_time_nanos`) queued to run again, in it
    /// and its child compositions.
    pub fn invalidate_frame_scopes(&self, frame_time_nanos: i64) {
        for c in std::iter::once(self.composer.clone()).chain(self.composer.descendants()) {
            c.invalidate_frame_scopes(frame_time_nanos);
        }
    }

    /// Everything composed again (the host's environment changed): its content's scope, and its child
    /// compositions'.
    pub fn invalidate_all(&self) {
        for c in std::iter::once(self.composer.clone()).chain(self.composer.descendants()) {
            if c.recomposes() {
                c.invalidate_root();
            }
        }
    }

    /// How many scopes ran and were skipped in it (not its child compositions).
    pub fn stats(&self) -> RecompositionStats {
        self.composer.state.borrow().stats
    }

    /// Disposes of it (Compose's `dispose`): all of it leaves, what it held forgotten last composed first (or
    /// abandoned, if it never entered). Dropping it does the same.
    pub fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        {
            let mut st = self.composer.state.borrow_mut();
            let st = &mut *st;
            st.paused = false;
            if let Some(root) = st.root {
                Composer::destroy(st, root);
                st.root = None;
            }
            let parked = std::mem::take(&mut st.parked);
            Composer::destroy_in_call_order(st, parked);
            // (what a paused composition would have told never is: its values are abandoned as they go)
            st.after.clear();
            st.side.clear();
        }
        if let Some(parent) = &self.composer.parent {
            parent.0.children.borrow_mut().retain(|c| c.upgrade().is_some_and(|c| !Rc::ptr_eq(&c, &self.composer)));
        }
        self.composer.apply_changes();
    }

    /// Whether it was disposed of.
    pub fn is_disposed(&self) -> bool {
        self.disposed.get()
    }
}

impl Drop for Composition {
    /// The composition disposed of.
    fn drop(&mut self) {
        self.dispose();
    }
}

impl Composer {
    /// Whether its recomposer composes it: not deactivated, nor waiting on a paused composition, nor cancelled.
    pub(crate) fn recomposes(&self) -> bool {
        let st = self.state.borrow();
        !st.deactivated && !st.paused && !st.cancelled && st.root.is_some()
    }

    fn has_invalidations(&self) -> bool {
        // (the changes applied sorted to their readers first, as Compose's recomposer does as they come: a change no
        // scope of it read — a draw's redraw signal — is no work for it)
        if !self.pending.lock().is_empty() && !self.state.borrow().composing {
            self.take_pending();
        }
        !self.pending.lock().is_empty() || !self.state.borrow().invalid.is_empty()
    }

    fn invalidate_frame_scopes(&self, frame_time_nanos: i64) {
        let due: Vec<ScopeId> = {
            let mut st = self.state.borrow_mut();
            let mut due = std::mem::take(&mut st.frame_scopes);
            st.timed_scopes.retain(|t| {
                if t.0 <= frame_time_nanos {
                    due.push(t.1);
                    false
                } else {
                    true
                }
            });
            due
        };
        for s in due {
            self.invalidate_scope(s);
        }
    }

    fn invalidate_root(&self) {
        let root = {
            let st = self.state.borrow();
            st.root.and_then(|r| st.groups.get(r.0).scope)
        };
        if let Some(s) = root {
            self.invalidate_scope(s);
        }
    }

    /// The compositions made from the contexts taken in it, and from theirs, each before those made from it.
    pub(crate) fn descendants(&self) -> Vec<Rc<Composer>> {
        let mut out = Vec::new();
        self.collect_descendants(&mut out);
        out
    }

    fn collect_descendants(&self, out: &mut Vec<Rc<Composer>>) {
        let contexts: Vec<Rc<ContextData>> = {
            let mut contexts = self.contexts.borrow_mut();
            contexts.retain(|c| c.strong_count() > 0);
            contexts.iter().filter_map(|c| c.upgrade()).collect()
        };
        for ctx in contexts {
            let children: Vec<Rc<Composer>> = ctx.children.borrow().iter().filter_map(|c| c.upgrade()).collect();
            for child in children {
                out.push(child.clone());
                child.collect_descendants(out);
            }
        }
    }

    /// A paused composition's next piece: what is invalid composed (pausing where `should_pause` says), held
    /// until applied. Whether it is complete.
    pub(crate) fn resume_paused(self: &Rc<Self>, should_pause: Rc<dyn Fn() -> bool>) -> bool {
        let t = self.recomposer.frame_time.get();
        self.compose_pass(t, Some(should_pause));
        self.paused_complete()
    }

    /// Whether nothing is left for a paused composition to compose (nothing it read changed since, either).
    pub(crate) fn paused_complete(&self) -> bool {
        self.take_pending();
        self.state.borrow().invalid.is_empty()
    }

    /// A complete paused composition applied: what it held is done as after any composition, and it composes as
    /// any other from now on.
    pub(crate) fn apply_paused(&self) {
        self.state.borrow_mut().paused = false;
        self.finish_composition();
        self.apply_changes();
    }

    /// A paused composition cancelled: what it remembered is abandoned when the composition is disposed of (what
    /// it would have run never runs); what left meanwhile is forgotten.
    pub(crate) fn cancel_paused(&self) {
        let (after, side) = {
            let mut st = self.state.borrow_mut();
            st.paused = false;
            st.cancelled = true;
            (std::mem::take(&mut st.after), std::mem::take(&mut st.side))
        };
        drop((after, side));
        self.apply_changes();
    }
}

impl Composer {
    /// Runs every invalid scope, outermost first, in a snapshot of its own; then, outside of it, what left is
    /// forgotten (last composed first), what entered is remembered and its effects run, then the side effects.
    /// False if there was nothing to do.
    pub(super) fn recompose(self: &Rc<Self>, frame_time_nanos: i64) -> bool {
        if !self.compose_pass(frame_time_nanos, None) {
            return false;
        }
        self.finish_composition();
        self.apply_changes();
        true
    }

    /// The invalid scopes run in the slot table's order (Compose's invalidations sorted by their group's location:
    /// an outer group before the groups inside it, a group before the ones called after it), in a snapshot of its
    /// own applied after; false if none was. A scope invalidated meanwhile behind where the pass is (inside a
    /// group it composed, or before it) runs after the ones ahead, from the start again, as Compose composes it in
    /// the recomposer's next round of the same frame. With
    /// `should_pause` (a paused composition resuming), a restartable call pauses when it says so (as does the
    /// next scope to run, after the first): those scopes stay invalid for the next resume, and what was
    /// composed is held (not forgotten, remembered or applied) until the paused composition is applied.
    pub(super) fn compose_pass(
        self: &Rc<Self>,
        frame_time_nanos: i64,
        should_pause: Option<Rc<dyn Fn() -> bool>>,
    ) -> bool {
        self.take_pending();
        {
            let mut st = self.state.borrow_mut();
            if st.invalid.is_empty() {
                return false;
            }
            st.frame_time = frame_time_nanos;
            st.stats.recompositions += 1;
            st.pass += 1;
            st.composing = true;
            st.pausing = should_pause.clone();
        }
        let id = self.id;
        let observer: crate::snapshot::WriteObserver = Arc::new(move |key| {
            if let Some(c) = Composer::composing(id) {
                c.record_write_of(key);
            }
        });
        let snapshot = Snapshot::take_mutable_snapshot(None, Some(observer));
        snapshot.enter(|| {
            with_current(self, || {
                let mut first = true;
                // Where the pass is: the place in the slot table of the group last composed.
                let mut cursor: Option<Vec<usize>> = None;
                loop {
                    if !first && should_pause.as_ref().is_some_and(|pause| pause()) {
                        break;
                    }
                    // In the slot table's order, an outer scope before those inside it: running a scope also runs
                    // (or skips) the scopes inside it, which clears their invalid flag, so they are not run twice.
                    let next = {
                        let mut st = self.state.borrow_mut();
                        let st = &mut *st;
                        let places: Vec<Vec<usize>> = st
                            .invalid
                            .iter()
                            .map(|s| Self::slot_place(st, st.scopes.get(s.0).group.unwrap()))
                            .collect();
                        let ahead =
                            |place: &Vec<usize>| cursor.as_ref().is_none_or(|c| place > c && !place.starts_with(c));
                        let best = places
                            .iter()
                            .enumerate()
                            .filter(|(_, place)| ahead(place))
                            .min_by(|a, b| a.1.cmp(b.1))
                            .or_else(|| places.iter().enumerate().min_by(|a, b| a.1.cmp(b.1)))
                            .map(|(i, _)| i);
                        best.map(|i| (st.invalid.remove(i), places[i].clone()))
                    };
                    let Some((s, place)) = next else { break };
                    cursor = Some(place);
                    let parked = {
                        let st = self.state.borrow();
                        st.scopes.try_get(s.0).is_some_and(|x| x.group.is_some_and(|g| Self::in_parked(&st, g)))
                    };
                    let still = !parked && self.still_invalid(s);
                    if still {
                        first = false;
                        self.restart(s);
                    }
                }
            })
        });
        let applied = snapshot.apply() == SnapshotApplyResult::Success;
        snapshot.dispose();
        {
            let mut st = self.state.borrow_mut();
            st.composing = false;
            st.pausing = None;
            let paused = std::mem::take(&mut st.paused_scopes);
            st.invalid.extend(paused);
        }
        assert!(applied, "kompoz: a state the composition wrote was written meanwhile on another thread");
        true
    }

    /// Where group `g` is in the slot table: the indexes of it and its ancestors among their parents' children,
    /// from the top. Compared as lists they give the slot table's order (Compose's group locations: a group's
    /// place before those of the groups inside it, which start with it, and of the groups called after it). A
    /// group out of its parent's children (parked movable content) is placed after them. Read between scopes,
    /// when no group is being composed (its children all in place).
    fn slot_place(st: &ComposerState, g: GroupId) -> Vec<usize> {
        let mut place = Vec::new();
        let mut child = g;
        while let Some(parent) = st.groups.try_get(child.0).and_then(|group| group.parent) {
            let siblings = &st.groups.get(parent.0).children;
            place.push(siblings.iter().position(|&c| c == child).unwrap_or(usize::MAX));
            child = parent;
        }
        place.reverse();
        place
    }

    /// Movable contents not called again leave.
    pub(super) fn finish_composition(&self) {
        let mut st = self.state.borrow_mut();
        let st = &mut *st;
        let parked = std::mem::take(&mut st.parked);
        Self::destroy_in_call_order(st, parked);
    }

    /// After a composition: forgets (reversed), saveable values whose composables (not providers) left gone (by the
    /// outermost composition applying: see [`Applying`](crate::saveable::Applying)), remembered and effects, side
    /// effects, then the garbage.
    pub(super) fn apply_changes(&self) {
        let applying = crate::saveable::Applying::enter();
        let (forgets, after, side, garbage) = {
            let mut st = self.state.borrow_mut();
            (
                std::mem::take(&mut st.forgets),
                std::mem::take(&mut st.after),
                std::mem::take(&mut st.side),
                std::mem::take(&mut st.garbage),
            )
        };
        for f in forgets.into_iter().rev() {
            f();
        }
        applying.settle();
        for f in after {
            f();
        }
        for f in side {
            f();
        }
        drop(garbage);
        drop(applying); // (the outermost: what left since settled too)
    }
}
