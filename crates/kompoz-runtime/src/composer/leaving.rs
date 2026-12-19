//! Markers (jumps out of composable lambdas) and what leaves the composition: node updates, parking, destroying in
//! call order, stripping and deactivating groups, skipping the rest of one, reuse.

use super::*;

impl Composer {
    /// Where the composition is now (Compose's `currentMarker`): the group composing and what goes with it — the
    /// restartable scope running, the composition locals provided, how deep in reused content.
    pub(crate) fn current_marker(&self) -> Marker {
        let st = self.state.borrow();
        Marker {
            composer: self.id,
            depth: st.frames.len(),
            scope: st.current_scope,
            locals: st.locals.len(),
            reusing: st.reusing,
        }
    }

    /// Ends the groups opened since `marker` was taken (Compose's `endToMarker`), each as its own end would: what it
    /// didn't call this time leaves the composition (the values it remembered after the jump forgotten), a node it
    /// emitted is told its children, a restartable scope's run is over (its group ended, the scope around it the
    /// current one again); the locals provided and the reuse begun since are left too. What a jump out of a lambda
    /// of a composable call does, where it lands: the calls it left (an inline composable's group, a node's, a
    /// `key`'s, a `ReusableContent`'s, a remember's) never reached their ends.
    pub(crate) fn end_to_marker(&self, marker: Marker) {
        loop {
            {
                let mut st = self.state.borrow_mut();
                if !st.composing || st.frames.len() <= marker.depth {
                    break;
                }
                let g = st.frames.last().expect("a frame").group;
                if st.groups.get(g.0).scope.is_some() {
                    st.stats.scopes_run += 1; // (a restartable scope's run, left)
                }
            }
            self.end_group();
        }
        let mut st = self.state.borrow_mut();
        if !st.composing {
            return;
        }
        st.current_scope = marker.scope;
        st.reusing = marker.reusing;
        if st.locals.len() > marker.locals {
            let dropped = st.locals.split_off(marker.locals);
            st.garbage.push(Box::new(dropped));
        }
    }

    /// If `g` emits a node whose children changed: the node and its children now.
    pub(super) fn node_update(st: &mut ComposerState, g: GroupId) -> Option<(Rc<dyn Node>, Vec<Rc<dyn Node>>)> {
        let node = st.groups.get(g.0).node.clone()?;
        let mut children = Vec::new();
        Self::collect_nodes(st, g, &mut children);
        let ids: Vec<*const ()> = children.iter().map(|n| Rc::as_ptr(n) as *const ()).collect();
        let group = st.groups.get_mut(g.0);
        if group.node_children == ids {
            return None;
        }
        group.node_children = ids;
        Some((node, children))
    }

    /// The nodes directly below `g`, in call order, looking through groups that don't emit one.
    pub(super) fn collect_nodes(st: &ComposerState, g: GroupId, out: &mut Vec<Rc<dyn Node>>) {
        for &child in &st.groups.get(g.0).children {
            match &st.groups.get(child.0).node {
                Some(n) => out.push(n.clone()),
                None => Self::collect_nodes(st, child, out),
            }
        }
    }

    /// The node `g`'s nodes go into: the nearest above that emits one, if its children changed.
    pub(super) fn parent_node_update(st: &mut ComposerState, g: GroupId) -> Option<(Rc<dyn Node>, Vec<Rc<dyn Node>>)> {
        let mut p = st.groups.get(g.0).parent;
        while let Some(pg) = p {
            if st.groups.get(pg.0).node.is_some() {
                return Self::node_update(st, pg);
            }
            p = st.groups.get(pg.0).parent;
        }
        None
    }

    /// Whether `g` is in a movable content's group that left its place in this pass (parked: composed again where it
    /// is called next, else destroyed): its scopes aren't run on their own meanwhile (Compose's removed groups'
    /// scopes aren't either), as they would compose without the composition above them — its locals.
    pub(super) fn in_parked(st: &ComposerState, g: GroupId) -> bool {
        let mut top = g;
        while let Some(p) = st.groups.get(top.0).parent {
            top = p;
        }
        st.parked.contains(&top)
    }

    /// A group leaving the composition: a movable content in it (or it) waits in `parked` until the composition
    /// is over; returns what is to be destroyed.
    pub(super) fn park(st: &mut ComposerState, g: GroupId) -> Option<GroupId> {
        let group = st.groups.get(g.0);
        if let Some(m) = &group.movable
            && m.group.get() == Some(g)
        {
            st.groups.get_mut(g.0).parent = None;
            st.parked.push(g);
            return None;
        }
        let children = std::mem::take(&mut st.groups.get_mut(g.0).children);
        let mut kept = Vec::new();
        for c in children {
            if let Some(c) = Self::park(st, c) {
                kept.push(c);
            }
        }
        st.groups.get_mut(g.0).children = kept;
        Some(g)
    }

    /// Groups in the order they were called (seq), for what they hold to be forgotten in it.
    pub(super) fn destroy_in_call_order(st: &mut ComposerState, mut groups: Vec<GroupId>) {
        groups.sort_by_key(|g| st.groups.get(g.0).seq);
        for g in groups {
            Self::destroy(st, g);
        }
    }

    /// `g` and what is below it leave: what they hold is forgotten (told once the composition is over, in the
    /// reverse of the order it was composed in).
    pub(super) fn destroy(st: &mut ComposerState, g: GroupId) {
        let mut group = st.groups.remove(g.0);
        if let Some(f) = group.on_forget.take() {
            st.forgets.push(f);
        }
        if let Some(slot) = group.slot.take() {
            Self::forget_slot_value(st, slot);
        }
        let children = std::mem::take(&mut group.children);
        Self::destroy_in_call_order(st, children);
        if let Some(s) = group.scope.take() {
            Self::remove_scope(st, s);
        }
        if let Some(m) = group.movable.take()
            && m.group.get() == Some(g)
        {
            m.group.set(None);
        }
        // Its node released (the composition's own root isn't its to release), told before what its group and
        // the groups below it remembered are forgotten (the forgets run last pushed first), as Compose's node
        // callbacks go in the queue of forgets.
        if let Some(node) = group.node.take() {
            if Some(g) != st.root {
                st.forgets.push(Box::new(move || node.on_release()));
            } else {
                st.garbage.push(Box::new(node));
            }
        }
        st.garbage.push(Box::new(group.provided));
    }

    pub(super) fn forget_slot_value(st: &mut ComposerState, slot: SlotValue) {
        // The value dropped (and its observer told) after the composition: forgotten if it entered, else abandoned.
        st.forgets.push(Box::new(move || {
            if let Some(o) = &slot.observer {
                if o.entered.get() {
                    o.observer.on_forgotten();
                } else {
                    o.observer.on_abandoned();
                }
            }
            drop(slot);
        }));
    }

    /// `g`'s remembered values forgotten and its effects' cleanups run (after the composition), its scope's reads
    /// dropped and its arguments with them (so it runs, not skips, the next time it is called), as content reused
    /// or deactivated has (Compose's reuse and `deactivateToEndGroup`). Its children too with `deep`, and the
    /// nodes then deactivated; else its node is reused when its emit runs again.
    pub(super) fn strip(st: &mut ComposerState, g: GroupId, deep: bool) {
        let group = st.groups.get_mut(g.0);
        let slot = group.slot.take();
        let on_forget = group.on_forget.take();
        let scope = group.scope;
        let node = group.node.clone();
        group.reused = true;
        if let Some(f) = on_forget {
            st.forgets.push(f);
        }
        if let Some(slot) = slot {
            Self::forget_slot_value(st, slot);
        }
        if let Some(s) = scope {
            Self::clear_reads(st, s);
            st.invalid.retain(|x| *x != s);
            st.paused_scopes.retain(|x| *x != s);
            st.frame_scopes.retain(|x| *x != s);
            st.timed_scopes.retain(|x| x.1 != s);
            let scope = st.scopes.get_mut(s.0);
            scope.invalid = false;
            scope.invalid_for = None;
            let old = scope.args.take();
            st.garbage.push(Box::new(old));
        }
        if deep {
            for c in st.groups.get(g.0).children.clone() {
                Self::strip(st, c, true);
            }
            if let Some(node) = node {
                st.forgets.push(Box::new(move || node.on_deactivate()));
            }
        }
    }

    /// The current group's old children (those not composed yet) deactivated: their values forgotten, their
    /// nodes deactivated, all kept for reuse (Compose's `deactivateToEndGroup`).
    pub(crate) fn deactivate_rest(&self) {
        let mut st = self.state.borrow_mut();
        let st = &mut *st;
        let old: Vec<GroupId> = st.frames.last().expect("kompoz: no group").old.iter().flatten().copied().collect();
        for g in old {
            Self::strip(st, g, true);
        }
    }

    /// The current group keeps the children it has without composing them (Compose's `skipToGroupEnd`).
    pub(crate) fn skip_rest(&self) {
        let mut st = self.state.borrow_mut();
        let frame = st.frames.last_mut().expect("kompoz: no group");
        let old = std::mem::take(&mut frame.old);
        frame.children.extend(old.into_iter().flatten());
        frame.lookup = None;
        frame.cursor = 0;
    }

    /// What is composed from now on is reused content (Compose's reusing), until [`end_reuse`](Self::end_reuse).
    pub(crate) fn begin_reuse(&self) {
        self.state.borrow_mut().reusing += 1;
    }

    pub(crate) fn end_reuse(&self) {
        self.state.borrow_mut().reusing -= 1;
    }

    pub(super) fn remove_scope(st: &mut ComposerState, s: ScopeId) {
        Self::clear_reads(st, s);
        st.invalid.retain(|x| *x != s);
        st.frame_scopes.retain(|x| *x != s);
        st.timed_scopes.retain(|x| x.1 != s);
        if st.current_scope == Some(s) {
            st.current_scope = None;
        }
        let scope = st.scopes.remove(s.0);
        st.garbage.push(Box::new((scope.body, scope.args, scope.on_invalidated)));
    }
}
