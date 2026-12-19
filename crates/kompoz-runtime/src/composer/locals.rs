//! Composition locals: the values provided above a group, providing and reading them, whether they were read.

use super::*;

impl Composer {
    pub(super) fn locals_above(st: &ComposerState, g: GroupId) -> Vec<Provided> {
        let mut providers = Vec::new();
        let mut p = st.groups.get(g.0).parent;
        while let Some(pg) = p {
            let group = st.groups.get(pg.0);
            if !group.provided.is_empty() {
                providers.push(pg);
            }
            p = group.parent;
        }
        providers.iter().rev().flat_map(|pg| st.groups.get(pg.0).provided.iter().cloned()).collect()
    }

    /// Composes `content` with `values` provided, in the current group (the provider's), as Compose's
    /// `updatedStateOf`: a dynamic local given another value has it set in the provider's holder (its readers
    /// here are composed again now, and whoever else read it, a layout's measure or drawing, is told as the
    /// composition's snapshot is applied); a static local given another value, or a context's holder given in
    /// place of another, comes in a holder of its own, and those that read the old one are composed again.
    pub(crate) fn provide(&self, mut values: Vec<Provided>, content: impl FnOnce()) {
        values.retain(|v| !(v.if_missing && self.find_local(v.local).is_some())); // provided above already
        let (changed, set, mark) = {
            let mut st = self.state.borrow_mut();
            let st = &mut *st;
            let g = st.frames.last().unwrap().group;
            let mut changed = Vec::new();
            let mut set = Vec::new();
            for v in &mut values {
                let Some(old) = st.groups.get(g.0).provided.iter().find(|p| p.local == v.local) else { continue };
                if v.shared || old.shared {
                    if !Rc::ptr_eq(&old.holder, &v.holder) {
                        changed.push(old.holder.key);
                    }
                    continue;
                }
                let (old_value, value) = (old.holder.peek(), v.holder.peek());
                let same = (v.equals)(&*old_value, &*value);
                if v.dynamic && old.dynamic {
                    if !same {
                        set.push((old.holder.clone(), value));
                    }
                    v.holder = old.holder.clone();
                } else if same && v.dynamic == old.dynamic {
                    v.holder = old.holder.clone();
                } else {
                    changed.push(old.holder.key);
                }
            }
            st.set_holders.extend(set.iter().map(|(h, _)| h.key));
            let old = std::mem::replace(&mut st.groups.get_mut(g.0).provided, values.clone());
            st.garbage.push(Box::new(old));
            let mark = st.locals.len();
            st.locals.extend(values);
            (changed, set, mark)
        };
        for (holder, value) in set {
            holder.set(value);
            crate::snapshot::state_changed(holder.key);
            self.invalidate_readers(holder.key);
        }
        for key in changed {
            self.invalidate_readers(key);
        }
        content();
        let dropped = {
            let mut st = self.state.borrow_mut();
            st.locals.split_off(mark)
        };
        drop(dropped);
    }

    /// The value provided for `local` nearest above, if any.
    pub(crate) fn find_local(&self, local: usize) -> Option<Rc<dyn Any>> {
        let st = self.state.borrow();
        st.locals.iter().rev().find(|p| p.local == local).map(|p| p.holder.peek())
    }

    /// The same, the running scope subscribed to the holder giving it (recomposed when that holds another value,
    /// or its provider gives another holder).
    pub(crate) fn read_local(&self, local: usize) -> Option<Rc<dyn Any>> {
        let holder = {
            let st = self.state.borrow();
            st.locals.iter().rev().find(|p| p.local == local).map(|p| p.holder.clone())
        };
        let Some(holder) = holder else {
            // (a child composition's reader of a default: told when its parent provides one)
            self.record_context_locals_read();
            return None;
        };
        self.record_local_read(holder.key);
        Some(holder.peek())
    }

    /// A child composition's running scope subscribed to which locals its context gives (told when its parent
    /// provides others, or no longer one).
    pub(super) fn record_context_locals_read(&self) {
        if let Some(p) = &self.parent {
            self.record_local_read(p.0.locals_key);
        }
    }

    /// Everything provided where this runs, outermost first, read by no one.
    pub(crate) fn locals_unobserved(&self) -> Vec<Provided> {
        self.state.borrow().locals.clone()
    }

    /// Everything provided where this runs, outermost first, as a layout keeps it (Compose's
    /// `currentCompositionLocalMap`): the running scope subscribed to the holders that are replaced rather than
    /// set (static locals', contexts'), so it composes again, and keeps the new holder, when one is; the dynamic
    /// ones are read later, live.
    pub(crate) fn locals_kept(&self) -> Vec<Provided> {
        let locals = self.state.borrow().locals.clone();
        for p in locals.iter().filter(|p| p.replaced_when_changed()) {
            self.record_local_read(p.holder.key);
        }
        self.record_context_locals_read();
        locals
    }

    /// Everything provided where this runs, outermost first (each read, so the reader follows them).
    pub(crate) fn locals(&self) -> Vec<Provided> {
        let locals = self.state.borrow().locals.clone();
        for p in &locals {
            self.record_local_read(p.holder.key);
        }
        self.record_context_locals_read();
        locals
    }
}
