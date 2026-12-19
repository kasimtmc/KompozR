//! Movable content: composing it, taking it from where it was to where it is composed now.

use super::*;

impl Composer {
    /// Composes a movable content here: its group (state, nodes, effects) comes along from where it was composed
    /// last, unless that place called it already in this composition.
    pub(crate) fn compose_movable(&self, data: &Rc<MovableData>) {
        let key = mix_key(0x6d6f7661626c6521, Rc::as_ptr(data) as usize as u64);
        let old_update = {
            let mut st = self.state.borrow_mut();
            let st = &mut *st;
            // Is there a group of this content at this place already?
            let frame = st.frames.last().unwrap();
            let occurrence = frame.occurrences.iter().find(|o| o.0 == key).map_or(0, |o| o.1);
            let id = mix_key(key, occurrence as u64);
            let here = frame.old.iter().flatten().any(|g| st.groups.get(g.0).key == id);
            let mut update = None;
            if !here && let Some(moved) = Self::take_movable(st, data, &mut update) {
                // Brought here: put where an old child of this key would be found.
                let frame = st.frames.last_mut().unwrap();
                st.groups.get_mut(moved.0).key = id;
                frame.old.push(Some(moved));
                frame.lookup = None;
                let parent = frame.group;
                st.groups.get_mut(moved.0).parent = Some(parent);
                let depth = st.groups.get(parent.0).depth + 1;
                Self::set_depth(st, moved, depth);
            }
            update
        };
        if let Some((node, children)) = old_update {
            node.set_children(&children);
        }
        {
            let mut st = self.state.borrow_mut();
            let g = Self::begin_group(&mut st, key);
            let group = st.groups.get_mut(g.0);
            if group.movable.is_none() && data.group.get().is_none() {
                group.movable = Some(data.clone());
                data.group.set(Some(g));
            }
            Self::enter(&mut st, g);
        }
        let content = data.content.borrow().clone(); // (it may be replaced while it runs)
        if let Some(content) = content {
            content();
        }
        self.end_group();
    }

    pub(super) fn set_depth(st: &mut ComposerState, g: GroupId, depth: u32) {
        st.groups.get_mut(g.0).depth = depth;
        for c in st.groups.get(g.0).children.clone() {
            Self::set_depth(st, c, depth + 1);
        }
    }

    /// The movable content's group from where it was: parked, or still in its old place if that wasn't
    /// composed yet (taken out, its old place's node told).
    pub(super) fn take_movable(
        st: &mut ComposerState,
        data: &MovableData,
        update: &mut Option<(Rc<dyn Node>, Vec<Rc<dyn Node>>)>,
    ) -> Option<GroupId> {
        let g = data.group.get()?;
        if st.groups.get(g.0).composed_in == st.pass {
            return None; // composed already in this composition: a new one here
        }
        let Some(old) = st.groups.get(g.0).parent else {
            let i = st.parked.iter().position(|p| *p == g)?;
            st.parked.remove(i);
            return Some(g);
        };
        // Still in its old place. If that is being composed now, it is an old child there: taken from the frame.
        for frame in st.frames.iter_mut() {
            if frame.group == old
                && let Some(slot) = frame.old.iter_mut().find(|x| **x == Some(g))
            {
                *slot = None;
                frame.lookup = None;
                return Some(g);
            }
        }
        st.groups.get_mut(old.0).children.retain(|c| *c != g);
        st.groups.get_mut(g.0).parent = None;
        *update = Self::parent_node_update_from(st, old);
        Some(g)
    }

    pub(super) fn parent_node_update_from(
        st: &mut ComposerState,
        g: GroupId,
    ) -> Option<(Rc<dyn Node>, Vec<Rc<dyn Node>>)> {
        if st.groups.get(g.0).node.is_some() {
            return Self::node_update(st, g);
        }
        Self::parent_node_update(st, g)
    }
}
