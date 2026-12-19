//! Reads and invalidation: what a scope's body read (states, derived states, composition locals), the scopes a
//! write invalidates and the invalid scopes taken for recomposition.

use super::*;

impl Composer {
    /// Records that the running scope read `key`.
    /// A local's holder read by the running scope (and by the derived state computing, if one is: a key it can't
    /// check, which reaches it through the composition).
    pub(super) fn record_local_read(&self, key: StateKey) {
        crate::read::note_read(key);
        self.record_read(key);
    }

    pub(crate) fn record_read(&self, key: StateKey) {
        // A derived state being read (one made in a composition).
        let derived = crate::read::derived_being_read();
        let mut st = self.state.borrow_mut();
        let st = &mut *st;
        let Some(s) = st.current_scope else { return };
        let scope = st.scopes.get_mut(s.0);
        if scope.reads.iter().any(|r| r.0 == key) {
            return;
        }
        let readers = st.readers.entry(key).or_default();
        scope.reads.push((key, readers.scopes.len() as u32));
        readers.scopes.push(Some(s));
        // Compose's recordReadOf of a DerivedState: the value read tracked by the scope, and what the derived state
        // depends on mapped to it.
        if let Some((derived, version)) = derived
            && scope.group.is_some()
        {
            // (what the derived state depends on: its own cells, none of the composer's)
            let dependencies = derived.upgrade().map(|d| d.dependency_keys()).unwrap_or_default();
            let scope = st.scopes.get_mut(s.0);
            scope.tracked.push((key, derived, version));
            Self::remove_derived(st, key);
            for dependency in &dependencies {
                st.derived_states.entry(*dependency).or_default().insert(key);
            }
            st.derived_dependencies.insert(key, dependencies);
        }
    }

    /// A derived state no longer read here: what it depended on no longer maps to it.
    pub(super) fn remove_derived(st: &mut ComposerState, key: StateKey) {
        let Some(dependencies) = st.derived_dependencies.remove(&key) else { return };
        for dependency in dependencies {
            if let Some(set) = st.derived_states.get_mut(&dependency) {
                set.remove(&key);
                if set.is_empty() {
                    st.derived_states.remove(&dependency);
                }
            }
        }
    }

    /// Marks `s` invalid unconditionally (queued to run again).
    pub(super) fn mark_invalid(st: &mut ComposerState, s: ScopeId) {
        let scope = st.scopes.get_mut(s.0);
        scope.invalid_for = None;
        if !scope.invalid {
            scope.invalid = true;
            st.invalid.push(s);
        }
    }

    /// Marks `s` invalid if the derived state `derived` it read changed (Compose's invalidation with a
    /// DerivedState instance): checked as it is about to run.
    pub(super) fn mark_invalid_for(st: &mut ComposerState, s: ScopeId, derived: StateKey) {
        let scope = st.scopes.get_mut(s.0);
        if !scope.invalid {
            scope.invalid = true;
            scope.invalid_for = Some(vec![derived]);
            st.invalid.push(s);
        } else if let Some(keys) = &mut scope.invalid_for
            && !keys.contains(&derived)
        {
            keys.push(derived);
        }
    }

    /// Whether `s`, invalid, is to run: invalid unconditionally, or one of the derived states it was invalidated
    /// for changed since it read it (Compose's `isInvalidFor`). If not, it is valid again. The derived states are
    /// brought up to date with nothing of the composer's borrowed (one that changed tells its readers).
    pub(super) fn still_invalid(&self, s: ScopeId) -> bool {
        let tracked: Vec<(Option<Weak<dyn DerivedDependency>>, u64)> = {
            let st = self.state.borrow();
            let Some(scope) = st.scopes.try_get(s.0) else { return false };
            if !scope.invalid {
                return false;
            }
            let Some(keys) = &scope.invalid_for else { return true };
            keys.iter()
                .map(|k| match scope.tracked.iter().find(|t| t.0 == *k) {
                    Some((_, derived, version)) => (Some(derived.clone()), *version),
                    None => (None, 0),
                })
                .collect()
        };
        let changed = tracked.into_iter().any(|(derived, version)| {
            derived.and_then(|d| d.upgrade()).is_none_or(|d| d.validated_version() != version)
        });
        let mut st = self.state.borrow_mut();
        let Some(scope) = st.scopes.try_get_mut(s.0) else { return false };
        if !scope.invalid {
            return false;
        }
        if scope.invalid_for.is_none() || changed {
            return true; // (invalidated unconditionally meanwhile: a derived state that changed told its readers)
        }
        scope.invalid = false;
        scope.invalid_for = None;
        false
    }

    pub(super) fn clear_reads(st: &mut ComposerState, s: ScopeId) {
        st.scopes.get_mut(s.0).tracked.clear(); // (weak handles: nothing of the app's runs)
        let reads = std::mem::take(&mut st.scopes.get_mut(s.0).reads);
        for (key, slot) in &reads {
            let Some(readers) = st.readers.get_mut(key) else { continue };
            readers.scopes[*slot as usize] = None;
            readers.holes += 1;
            if readers.holes as usize == readers.scopes.len() {
                st.readers.remove(key);
                Self::remove_derived(st, *key);
            } else if readers.holes > 16 && 2 * readers.holes as usize > readers.scopes.len() {
                // Mostly holes: closed up.
                readers.scopes.retain(|s| s.is_some());
                readers.holes = 0;
                let scopes = readers.scopes.clone();
                for (i, reader) in scopes.iter().enumerate() {
                    for r in &mut st.scopes.get_mut(reader.unwrap().0).reads {
                        if r.0 == *key {
                            r.1 = i as u32;
                        }
                    }
                }
            }
        }
    }

    /// Queues `scope` to run again (an observer: recomputes instead).
    pub(crate) fn invalidate_scope(&self, s: ScopeId) {
        let on_invalidated = {
            let mut st = self.state.borrow_mut();
            let Some(scope) = st.scopes.try_get(s.0) else { return };
            if let Some(f) = &scope.on_invalidated {
                Some(f.clone())
            } else {
                Self::mark_invalid(&mut st, s);
                None
            }
        };
        if let Some(f) = on_invalidated {
            f();
        }
    }

    /// Queues the scopes that read `key` to run again.
    pub(crate) fn invalidate_readers(&self, key: StateKey) {
        let scopes: Vec<ScopeId> = {
            let st = self.state.borrow();
            match st.readers.get(&key) {
                Some(r) => r.scopes.iter().flatten().copied().collect(),
                None => return,
            }
        };
        for s in scopes {
            self.invalidate_scope(s);
        }
    }

    pub(super) fn take_pending(&self) {
        let keys = std::mem::take(&mut *self.pending.lock());
        let (set_holders, imminent) = {
            let mut st = self.state.borrow_mut();
            (std::mem::take(&mut st.set_holders), std::mem::take(&mut st.imminent))
        };
        for key in keys {
            let derived = self.state.borrow().derived_keys.contains(&key);
            if set_holders.contains(&key) || derived {
                continue;
            }
            if imminent.is_empty() {
                self.invalidate_readers(key);
                continue;
            }
            let scopes: Vec<ScopeId> = {
                let st = self.state.borrow();
                match st.readers.get(&key) {
                    Some(r) => r.scopes.iter().flatten().copied().collect(),
                    None => continue,
                }
            };
            for s in scopes {
                if !imminent.contains(&(key, s)) {
                    self.invalidate_scope(s);
                }
            }
        }
    }

    /// A state written while this composition composes (in its snapshot: Compose's `recordWriteOf`): its readers
    /// the composition hasn't reached yet are invalidated at once — composed later in this pass, seeing the value
    /// written (Compose's imminent invalidation: a scope further on in the composition) —; those it has (composed
    /// or skipped in this pass, running now, or before where it composes) are told when the pass's snapshot is
    /// applied, and compose again in the next pass. The readers further on of a derived state depending on it
    /// (`derived_states`) are invalidated conditionally (Compose's `derivedStates.forEachScopeOf(value)`): as one
    /// is about to run, it runs only if the derived value changed (`still_invalid`); the derived state's readers
    /// behind are told as it changes (when it is next read, or as the pass is applied).
    pub(super) fn record_write_of(&self, key: StateKey) {
        let mut st = self.state.borrow_mut();
        let st = &mut *st;
        if !st.composing {
            return;
        }
        for s in Self::readers_ahead(st, key) {
            Self::mark_invalid(st, s);
            st.imminent.push((key, s));
        }
        let derived: Vec<StateKey> =
            st.derived_states.get(&key).map(|d| d.iter().copied().collect()).unwrap_or_default();
        for d in derived {
            for s in Self::readers_ahead(st, d) {
                Self::mark_invalid_for(st, s, d);
                st.imminent.push((d, s));
            }
        }
    }

    /// The scopes that read `key` further on than where the composition composes now.
    pub(super) fn readers_ahead(st: &ComposerState, key: StateKey) -> Vec<ScopeId> {
        let Some(readers) = st.readers.get(&key) else { return Vec::new() };
        readers
            .scopes
            .iter()
            .flatten()
            .copied()
            .filter(|s| {
                st.scopes.try_get(s.0).is_some_and(|scope| {
                    scope.on_invalidated.is_none() && scope.group.is_some_and(|g| Self::is_ahead(st, g))
                })
            })
            .collect()
    }

    /// Whether the group `g` is further on than where the composition composes now (Compose's `location >=
    /// reader.currentGroup`): not composed (nor skipped) in this pass, nor running, and after the current position
    /// in the composition's order — below a group composing now, among the children it hasn't reached yet, or
    /// outside the scope restarted now, after it.
    pub(super) fn is_ahead(st: &ComposerState, g: GroupId) -> bool {
        let on_stack = |x: GroupId| st.frames.iter().any(|f| f.group == x);
        if on_stack(g) || st.groups.get(g.0).composed_in == st.pass {
            return false; // running, or composed (or skipped) in this pass
        }
        let mut path = vec![g];
        let mut x = st.groups.get(g.0).parent;
        while let Some(p) = x {
            if on_stack(p) {
                return true; // below a group composing now, not reached yet
            }
            if st.groups.get(p.0).composed_in == st.pass {
                return false; // inside what was composed or skipped in this pass
            }
            path.push(p);
            x = st.groups.get(p.0).parent;
        }
        // Outside the scope restarted now: after it in the composition's order?
        let Some(restarted) = st.frames.first().map(|f| f.group) else { return false };
        let mut other = vec![restarted];
        let mut x = st.groups.get(restarted.0).parent;
        while let Some(p) = x {
            other.push(p);
            x = st.groups.get(p.0).parent;
        }
        // (both paths end at the root group: the first difference from the top is where they part)
        let (mut a, mut b) = (path.iter().rev().peekable(), other.iter().rev().peekable());
        let mut parent = None;
        while let (Some(x), Some(y)) = (a.peek(), b.peek()) {
            if x != y {
                break;
            }
            parent = Some(**x);
            a.next();
            b.next();
        }
        match (parent, a.next(), b.next()) {
            (Some(parent), Some(x), Some(y)) => {
                let children = &st.groups.get(parent.0).children;
                let index = |c: &GroupId| children.iter().position(|k| k == c);
                matches!((index(x), index(y)), (Some(i), Some(j)) if i > j)
            }
            _ => false,
        }
    }

    /// A derived state made here (its key), or gone.
    pub(crate) fn set_derived_key(&self, key: StateKey, made: bool) {
        let mut st = self.state.borrow_mut();
        if made {
            st.derived_keys.insert(key);
        } else {
            st.derived_keys.remove(&key);
        }
    }
}
