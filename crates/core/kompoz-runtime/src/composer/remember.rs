//! `remember`'s slots (values kept, their forget callbacks), side effects after the composition, and emitted
//! nodes.

use super::*;

impl Composer {
    /// Takes what the current group remembered out (put back with `put_slot`): the app's code (a key's `==`, a
    /// value's `clone`) runs on it with nothing of the composer's borrowed.
    pub(crate) fn take_slot(&self) -> Option<SlotValue> {
        let mut st = self.state.borrow_mut();
        let g = st.frames.last().expect("kompoz: no group").group;
        st.groups.get_mut(g.0).slot.take()
    }

    pub(crate) fn put_slot(&self, slot: SlotValue) {
        let mut st = self.state.borrow_mut();
        let g = st.frames.last().expect("kompoz: no group").group;
        st.groups.get_mut(g.0).slot = Some(slot);
    }

    /// Remembers `value` in the current group, forgetting what it held; an observer is told it entered once the
    /// composition is over.
    pub(crate) fn set_remembered(&self, value: Box<dyn Any>, observer: Option<Rc<dyn RememberObserver>>) {
        let mut st = self.state.borrow_mut();
        let st = &mut *st;
        let g = st.frames.last().expect("kompoz: no group").group;
        if let Some(old) = st.groups.get_mut(g.0).slot.take() {
            Self::forget_slot_value(st, old);
        }
        let observer = observer.map(|observer| {
            let entered = Rc::new(std::cell::Cell::new(false));
            let (o, e) = (observer.clone(), entered.clone());
            st.after.push(Box::new(move || {
                e.set(true);
                o.on_remembered();
            }));
            Observed { observer, entered }
        });
        st.groups.get_mut(g.0).slot = Some(SlotValue { value, observer });
    }

    /// The cleanup of the current group's DisposableEffect: the old one handed over to be told after the
    /// composition, before any new effect runs.
    pub(crate) fn replace_on_forget(&self) {
        let mut st = self.state.borrow_mut();
        let st = &mut *st;
        let g = st.frames.last().expect("kompoz: no group").group;
        if let Some(f) = st.groups.get_mut(g.0).on_forget.take() {
            st.forgets.push(f);
        }
    }

    /// Sets `g`'s cleanup (a DisposableEffect's), after the composition: `g` may be gone by then.
    pub(crate) fn set_on_forget(&self, g: GroupId, f: Box<dyn FnOnce()>) {
        let gone = {
            let mut st = self.state.borrow_mut();
            match st.groups.items.get_mut(g.0 as usize).and_then(|x| x.as_mut()) {
                Some(group) => {
                    group.on_forget = Some(f);
                    None
                }
                None => Some(f),
            }
        };
        if let Some(f) = gone {
            f(); // (gone meanwhile: told at once)
        }
    }

    pub(crate) fn after_composition(&self, effect: Box<dyn FnOnce()>) {
        self.state.borrow_mut().after.push(effect);
    }

    pub(crate) fn side_effect(&self, effect: Box<dyn FnOnce()>) {
        self.state.borrow_mut().side.push(effect);
    }

    /// Emits a node in a group of its own: made by `factory` the first time, configured by `update`, its children
    /// emitted by `content`.
    pub(crate) fn emit(
        &self,
        key: u64,
        factory: impl FnOnce() -> Rc<dyn Node>,
        update: impl FnOnce(&Rc<dyn Node>),
        content: impl FnOnce(),
    ) {
        self.start_group(key);
        let (node, reused) = {
            let mut st = self.state.borrow_mut();
            let g = st.frames.last().unwrap().group;
            let group = st.groups.get_mut(g.0);
            (group.node.clone(), std::mem::take(&mut group.reused))
        };
        let node = match node {
            Some(n) => {
                if reused {
                    n.on_reuse(); // (reset before it is updated as a new one)
                }
                n
            }
            None => {
                let n = factory();
                let mut st = self.state.borrow_mut();
                let g = st.frames.last().unwrap().group;
                st.groups.get_mut(g.0).node = Some(n.clone());
                n
            }
        };
        update(&node);
        content();
        self.end_group();
    }
}
