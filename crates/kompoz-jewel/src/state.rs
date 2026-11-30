//! Jewel's `TreeState`: which nodes are open and which elements selected, by id, and the rows' scroll position.

use kompoz_foundation::lazy::LazyListState;
use kompoz_foundation::lazy::layout::LazyKey;
use kompoz_runtime::{MutableState, Saveable, SavedValue, kompozable, mutable_confined_state_of, remember_saveable};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

/// Ids by their saved form (what compares them: an id of a number is the same whatever its integer type, and comes
/// back the same after the process does), with the key each was given as.
pub(crate) type KeySet = BTreeMap<String, LazyKey>;

/// The form an id is compared and saved by.
pub(crate) fn canonical(key: &LazyKey) -> String {
    format!("{:?}", key.saved_value())
}

/// A key back from its saved form.
fn key_of_saved(saved: &SavedValue) -> LazyKey {
    match saved {
        SavedValue::String(s) => LazyKey::from(s.clone()),
        SavedValue::Int(i) => LazyKey::from(*i),
        SavedValue::Bool(b) => LazyKey::from(*b),
        other => LazyKey::new(SavedKey(format!("{other:?}"), other.clone())),
    }
}

/// A saved id of another kind (a path, a list): its saved form kept as it was.
#[derive(Clone, Debug)]
struct SavedKey(String, SavedValue);

impl PartialEq for SavedKey {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}
impl Eq for SavedKey {}
impl std::hash::Hash for SavedKey {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}
impl From<SavedKey> for SavedValue {
    fn from(key: SavedKey) -> SavedValue {
        key.1
    }
}

pub(crate) struct TreeStateData {
    pub(crate) open: MutableState<KeySet>,
    pub(crate) selected: MutableState<KeySet>,
    pub(crate) list: LazyListState,
    /// The selection's moving end (the keys move it) and its fixed one (Shift).
    pub(crate) lead: RefCell<Option<String>>,
    pub(crate) anchor: RefCell<Option<String>>,
    /// A click's time and element: a second one soon on it is a double click.
    pub(crate) last_click: Cell<i64>,
    pub(crate) last_clicked: RefCell<String>,
}

/// Which nodes of a tree are open and which elements selected, by id, and its rows' scroll position (Jewel's
/// `TreeState`). Saved with the app's state. Clones are the same state.
#[derive(Clone)]
pub struct TreeState {
    pub(crate) data: Rc<TreeStateData>,
}

impl PartialEq for TreeState {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.data, &other.data)
    }
}

impl Default for TreeState {
    fn default() -> Self {
        TreeState::new()
    }
}

impl TreeState {
    /// A state with nothing open or selected, its rows at the top.
    ///
    /// Kotlin: `TreeState()`
    pub fn new() -> TreeState {
        TreeState::with(KeySet::new(), KeySet::new(), LazyListState::new(0, 0))
    }

    fn with(open: KeySet, selected: KeySet, list: LazyListState) -> TreeState {
        TreeState {
            data: Rc::new(TreeStateData {
                open: mutable_confined_state_of(open),
                selected: mutable_confined_state_of(selected),
                list,
                lead: RefCell::new(None),
                anchor: RefCell::new(None),
                last_click: Cell::new(-1),
                last_clicked: RefCell::new(String::new()),
            }),
        }
    }

    /// The open nodes' ids. Observable.
    pub fn open_nodes(&self) -> Vec<LazyKey> {
        self.data.open.get().into_values().collect()
    }

    /// The selected elements' ids. Observable.
    pub fn selected_keys(&self) -> Vec<LazyKey> {
        self.data.selected.get().into_values().collect()
    }

    /// Whether the node of `id` is open. Observable.
    pub fn is_node_open(&self, id: impl Into<LazyKey>) -> bool {
        self.data.open.get().contains_key(&canonical(&id.into()))
    }

    /// Whether the element of `id` is selected. Observable.
    pub fn is_selected(&self, id: impl Into<LazyKey>) -> bool {
        self.data.selected.get().contains_key(&canonical(&id.into()))
    }

    /// Opens the node of `id` if it is closed, closes it if it is open (Jewel's `toggleNode`).
    ///
    /// Kotlin: `toggleNode(nodeId: Any)`
    pub fn toggle_node(&self, id: impl Into<LazyKey>) {
        let key = id.into();
        let mut open = self.data.open.peek();
        if open.remove(&canonical(&key)).is_none() {
            open.insert(canonical(&key), key);
        }
        self.data.open.set(open);
    }

    /// Opens the nodes of `ids` (Jewel's `openNodes`).
    ///
    /// Kotlin: `openNodes(nodes: List<Any>)`
    pub fn open_nodes_of<K: Into<LazyKey>>(&self, nodes: impl IntoIterator<Item = K>) {
        let mut open = self.data.open.peek();
        for key in nodes {
            let key = key.into();
            open.insert(canonical(&key), key);
        }
        if open != self.data.open.peek() {
            self.data.open.set(open);
        }
    }

    /// Closes the node of `id`.
    pub fn close_node(&self, id: impl Into<LazyKey>) {
        let mut open = self.data.open.peek();
        if open.remove(&canonical(&id.into())).is_some() {
            self.data.open.set(open);
        }
    }

    /// Selects the element of `id` alone.
    pub fn select_only(&self, id: impl Into<LazyKey>) {
        let key = id.into();
        self.set_selected(KeySet::from([(canonical(&key), key)]));
    }

    /// Selects nothing.
    pub fn clear_selection(&self) {
        self.set_selected(KeySet::new());
    }

    /// The rows' list state (their scroll position).
    pub fn lazy_list_state(&self) -> LazyListState {
        self.data.list.clone()
    }

    pub(crate) fn set_selected(&self, keys: KeySet) {
        if keys != self.data.selected.peek() {
            self.data.selected.set(keys);
        }
    }

    pub(crate) fn toggle_canonical(&self, canonical_key: &str, key: &LazyKey) {
        let mut open = self.data.open.peek();
        if open.remove(canonical_key).is_none() {
            open.insert(canonical_key.to_string(), key.clone());
        }
        self.data.open.set(open);
    }
}

/// Saved as its open and selected ids and its rows' scroll position (the C++ Kompoz's `Saver<TreeState>`).
impl Saveable for TreeState {
    fn save(&self) -> SavedValue {
        let keys = |set: &KeySet| SavedValue::list(set.values().map(|k| k.saved_value()));
        SavedValue::list([
            keys(&self.data.open.peek()),
            keys(&self.data.selected.peek()),
            LazyListState::saver().save(&self.data.list),
        ])
    }

    fn restore(saved: &SavedValue) -> Option<TreeState> {
        let [open, selected, list] = saved.as_list()? else { return None };
        let keys = |v: &SavedValue| -> Option<KeySet> {
            Some(v.as_list()?.iter().map(key_of_saved).map(|k| (canonical(&k), k)).collect())
        };
        Some(TreeState::with(keys(open)?, keys(selected)?, LazyListState::saver().restore(list)?))
    }
}

/// A tree's state, kept across compositions and saved with the app's state (Jewel's `rememberTreeState`).
///
/// Kotlin: `rememberTreeState(): TreeState`
#[kompozable]
pub fn remember_tree_state() -> TreeState {
    remember_saveable(TreeState::new)
}
