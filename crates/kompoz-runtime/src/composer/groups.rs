//! Groups: beginning one at a call site (its key, the old child taken or looked up), entering and ending it.

use super::*;

impl Composer {
    /// Opens the group of a call with key `key` under the group being composed (not entered).
    pub(super) fn begin_group(st: &mut ComposerState, key: u64) -> GroupId {
        let frame = st.frames.last_mut().expect("kompoz: a group outside of a composition");
        let occurrence = match frame.occurrences.iter_mut().find(|o| o.0 == key) {
            Some(o) => {
                o.1 += 1;
                o.1 - 1
            }
            None => {
                frame.occurrences.push((key, 1));
                0
            }
        };
        let id = mix_key(key, occurrence as u64);
        let mut found = None;
        if let Some(Some(next)) = frame.old.get(frame.cursor)
            && st.groups.get(next.0).key == id
        {
            found = Some(*next);
            frame.old[frame.cursor] = None;
            frame.cursor += 1;
        }
        if found.is_none() && frame.old.len() > frame.cursor {
            let groups = &st.groups;
            let old = &frame.old;
            let lookup = frame.lookup.get_or_insert_with(|| {
                old.iter().enumerate().filter_map(|(i, g)| g.map(|g| (groups.get(g.0).key, i))).collect()
            });
            if let Some(i) = lookup.remove(&id) {
                found = frame.old[i].take();
            }
        }
        let parent = frame.group;
        let g = match found {
            Some(g) => {
                if st.reusing > 0 {
                    Self::strip(st, g, false);
                }
                g
            }
            None => {
                let depth = st.groups.get(parent.0).depth + 1;
                GroupId(st.groups.insert(Group::new(Some(parent), depth, id)))
            }
        };
        st.frames.last_mut().unwrap().children.push(g);
        st.seq += 1;
        let (seq, pass) = (st.seq, st.pass);
        let group = st.groups.get_mut(g.0);
        group.seq = seq;
        group.composed_in = pass;
        g
    }

    /// Composes `g`'s children from now on.
    pub(super) fn enter(st: &mut ComposerState, g: GroupId) {
        let old: Vec<Option<GroupId>> =
            std::mem::take(&mut st.groups.get_mut(g.0).children).into_iter().map(Some).collect();
        st.frames.push(Frame { group: g, old, cursor: 0, lookup: None, occurrences: Vec::new(), children: Vec::new() });
    }

    pub(crate) fn start_group(&self, key: u64) {
        let mut st = self.state.borrow_mut();
        let g = Self::begin_group(&mut st, key);
        Self::enter(&mut st, g);
    }

    /// The current group's position below `boundary`: the keys of the groups in between, from this one up to
    /// it. A child composition's continues in its parent from where its context was taken (Compose's
    /// `compositeKeyHash` of a subcomposition), up to `boundary` in whichever composition it is (none: the top).
    pub(crate) fn key_below(&self, boundary: Option<Boundary>) -> u64 {
        let start = self.state.borrow().frames.last().map(|f| f.group);
        self.key_from(start, boundary)
    }

    /// [`key_below`](Self::key_below) from `start`.
    pub(crate) fn key_from(&self, start: Option<GroupId>, boundary: Option<Boundary>) -> u64 {
        let (mut key, mut reached) = self.fold_up(1469598103934665603, start, boundary);
        let mut context = self.parent.clone();
        while !reached && let Some(ctx) = context {
            let Some(parent) = ctx.0.composer.upgrade() else { break };
            (key, reached) = parent.fold_up(key, ctx.0.group.get(), boundary);
            context = parent.parent.clone();
        }
        key
    }

    /// Mixes the keys of `start` and the groups above it into `key`, up to `boundary` if it is one of this
    /// composition's (and whether it was reached).
    pub(super) fn fold_up(&self, mut key: u64, start: Option<GroupId>, boundary: Option<Boundary>) -> (u64, bool) {
        let st = self.state.borrow();
        let stop = boundary.filter(|b| b.composer == self.id).map(|b| b.group);
        let mut g = start;
        while let Some(id) = g {
            if Some(id) == stop {
                return (key, true);
            }
            let Some(group) = st.groups.try_get(id.0) else { break };
            key = mix_key(key, group.key);
            g = group.parent;
        }
        (key, false)
    }

    /// The group composing now, as a saveable registry's boundary.
    pub(crate) fn boundary_here(&self) -> Boundary {
        Boundary { composer: self.id, group: self.current_group() }
    }

    /// Whether what runs now is composed in a group (and so can remember): not a derived state computed outside
    /// a composition, not an effect run after one.
    pub(crate) fn in_group(&self) -> bool {
        let st = self.state.borrow();
        st.composing && !st.frames.is_empty()
    }

    pub(crate) fn current_group(&self) -> GroupId {
        self.state.borrow().frames.last().expect("kompoz: no group").group
    }

    /// Closes the group being composed: whatever it didn't call this time has left the composition (skipped
    /// scopes count as called: they keep their slots and nodes), and a node it emitted is told its children.
    pub(crate) fn end_group(&self) {
        let update = {
            let mut st = self.state.borrow_mut();
            let st = &mut *st;
            let frame = st.frames.pop().expect("kompoz: end_group without a group");
            let mut gone: Vec<GroupId> = frame.old.into_iter().flatten().collect();
            st.groups.get_mut(frame.group.0).children = frame.children;
            for g in std::mem::take(&mut gone) {
                if let Some(g) = Self::park(st, g) {
                    gone.push(g);
                }
            }
            Self::destroy_in_call_order(st, gone);
            Self::node_update(st, frame.group)
        };
        if let Some((node, children)) = update {
            node.set_children(&children);
        }
    }
}
