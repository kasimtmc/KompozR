//! Kotlin's mutable collections, references as Kotlin's are: [`MutableList`], [`MutableSet`], [`MutableMap`] are
//! shared cells (a clone is the same object: a function given one and calling `add`/`removeAt`/`put` changes the
//! caller's, two `val`s holding it see one object, `===` is its identity), while Kotlin's read-only `List`, `Set` and
//! `Map` stay values (`Vec`, [`KtSet`], [`KtMap`]): a mutable one given where a read-only one is taken is a snapshot of
//! it (`toList()`), as reading it then would be.
//!
//! A [`MutableList`] may be a [`SnapshotStateList`] (Compose's is a `MutableList`): the same state list, its changes
//! the state's. A [`ListView`] is Kotlin's `List<T>` where a function asks whether it is a `MutableList` (`if
//! (backStack is MutableList) backStack.removeAt(…)`): the caller's list, read as it is when read.
//!
//! No borrow of a cell is held across a call of the caller's code (a predicate, a selector, a default): what such a
//! call reads or changes of the same object is seen as Kotlin's would be.

use super::collections::{KtIterable, KtMap, KtMapLike, KtSet};
use super::object::KtHashCode;
use super::random::{KtShuffle, Random};
use super::range::{KtContains, kt_compare};
use super::text::{KtToString, write_list, write_map};
use super::{KtList, panic_kt};
use crate::SnapshotStateList;
use std::cell::RefCell;
use std::cmp::Ordering;
use std::fmt;
use std::rc::Rc;

/// An index Kotlin is given (`list[i]`), checked as Kotlin checks it.
#[track_caller]
fn checked(index: i32, len: usize) -> usize {
    if index < 0 || index as usize >= len {
        panic_kt("IndexOutOfBoundsException", &format!("Index {index} out of bounds for length {len}"));
    }
    index as usize
}

// ---- MutableList ----

/// What a [`MutableList`] holds its elements in: its own cell, or a state list it is.
enum ListCell<T> {
    Own(Rc<RefCell<Vec<T>>>),
    State(SnapshotStateList<T>),
}

/// Kotlin's `MutableList<T>` (`mutableListOf`, `ArrayList`, `toMutableList()`): one list shared by every clone of it,
/// changed through any (its functions take `&self`); `==` compares the elements, [`same`](Self::same) the object.
pub struct MutableList<T> {
    cell: ListCell<T>,
}

impl<T> Clone for MutableList<T> {
    /// The same list (Kotlin's reference to it).
    fn clone(&self) -> Self {
        MutableList {
            cell: match &self.cell {
                ListCell::Own(c) => ListCell::Own(c.clone()),
                ListCell::State(s) => ListCell::State(s.clone()),
            },
        }
    }
}

impl<T> Default for MutableList<T> {
    fn default() -> Self {
        MutableList::from_vec(Vec::new())
    }
}

impl<T> MutableList<T> {
    /// A new list of `items`.
    pub fn from_vec(items: Vec<T>) -> MutableList<T> {
        MutableList { cell: ListCell::Own(Rc::new(RefCell::new(items))) }
    }
    /// A new empty list.
    pub fn new() -> MutableList<T> {
        MutableList::from_vec(Vec::new())
    }
    /// The state list itself, as a `MutableList` (Compose's `SnapshotStateList` is one): its changes the state's.
    pub fn of_state(list: SnapshotStateList<T>) -> MutableList<T> {
        MutableList { cell: ListCell::State(list) }
    }
    /// Whether it is the same list as `other` (Kotlin's `===`).
    pub fn same(&self, other: &MutableList<T>) -> bool {
        match (&self.cell, &other.cell) {
            (ListCell::Own(a), ListCell::Own(b)) => Rc::ptr_eq(a, b),
            (ListCell::State(a), ListCell::State(b)) => a == b,
            _ => false,
        }
    }
}

impl<T: Clone + 'static> MutableList<T> {
    /// Its elements read (borrowed while `f` runs: `f` mustn't change the list).
    pub fn with<R>(&self, f: impl FnOnce(&[T]) -> R) -> R {
        match &self.cell {
            ListCell::Own(c) => f(&c.borrow()),
            ListCell::State(s) => s.with(f),
        }
    }
    /// Its elements changed in one go.
    pub fn update<R>(&self, f: impl FnOnce(&mut Vec<T>) -> R) -> R {
        match &self.cell {
            ListCell::Own(c) => f(&mut c.borrow_mut()),
            ListCell::State(s) => {
                let mut out = None;
                s.update(|v| out = Some(f(v)));
                out.expect("updated")
            }
        }
    }
    /// Its elements as they are now (a read-only `List` of them: Kotlin's `toList()`).
    pub fn to_vec(&self) -> Vec<T> {
        self.with(<[T]>::to_vec)
    }
    /// Kotlin: `size: Int`
    pub fn size(&self) -> i32 {
        self.with(|v| v.len() as i32)
    }
    /// Kotlin: `isEmpty(): Boolean`
    pub fn is_empty(&self) -> bool {
        self.with(<[T]>::is_empty)
    }
    /// Kotlin's `list[index]`.
    /// Kotlin: `get(index: Int): E`
    #[track_caller]
    pub fn get(&self, index: i32) -> T {
        self.with(|v| v[checked(index, v.len())].clone())
    }
    /// Kotlin's `list[index] = element`: the element it had.
    /// Kotlin: `set(index: Int, element: E): E`
    #[track_caller]
    pub fn set(&self, index: i32, element: T) -> T {
        let i = self.with(|v| checked(index, v.len()));
        self.update(|v| std::mem::replace(&mut v[i], element))
    }
    /// Kotlin: `add(element: E): Boolean`
    pub fn add(&self, element: T) -> bool {
        self.update(|v| v.push(element));
        true
    }
    /// Kotlin: `add(index: Int, element: E)`
    #[track_caller]
    pub fn add_at(&self, index: i32, element: T) {
        let i = self.with(|v| checked(index, v.len() + 1));
        self.update(|v| v.insert(i, element));
    }
    /// Kotlin: `addAll(elements: Collection<E>): Boolean`
    pub fn add_all(&self, elements: impl IntoIterator<Item = T>) -> bool {
        let more: Vec<T> = elements.into_iter().collect();
        if more.is_empty() {
            return false;
        }
        self.update(|v| v.extend(more));
        true
    }
    /// Kotlin: `addAll(index: Int, elements: Collection<E>): Boolean`
    #[track_caller]
    pub fn add_all_at(&self, index: i32, elements: impl IntoIterator<Item = T>) -> bool {
        let i = self.with(|v| checked(index, v.len() + 1));
        let more: Vec<T> = elements.into_iter().collect();
        if more.is_empty() {
            return false;
        }
        self.update(|v| {
            let tail = v.split_off(i);
            v.extend(more);
            v.extend(tail);
        });
        true
    }
    /// Its first element equal to `element` removed: whether there was one.
    /// Kotlin: `remove(element: E): Boolean`
    pub fn remove(&self, element: T) -> bool
    where
        T: PartialEq,
    {
        match self.with(|v| v.iter().position(|e| *e == element)) {
            Some(i) => {
                self.update(|v| v.remove(i));
                true
            }
            None => false,
        }
    }
    /// Kotlin: `removeAt(index: Int): E`
    #[track_caller]
    pub fn remove_at(&self, index: i32) -> T {
        let i = self.with(|v| checked(index, v.len()));
        self.update(|v| v.remove(i))
    }
    /// Kotlin: `removeAll(predicate: (E) -> Boolean): Boolean`
    pub fn remove_all(&self, mut predicate: impl FnMut(T) -> bool) -> bool {
        let gone: Vec<bool> = self.to_vec().into_iter().map(&mut predicate).collect();
        if !<[_]>::contains(&gone, &true) {
            return false;
        }
        self.update(|v| {
            let mut i = 0;
            v.retain(|_| {
                i += 1;
                !<[bool]>::get(&gone, i - 1).copied().unwrap_or(false)
            });
        });
        true
    }
    /// Kotlin: `retainAll(predicate: (E) -> Boolean): Boolean`
    pub fn retain_all(&self, mut predicate: impl FnMut(T) -> bool) -> bool {
        self.remove_all(|v| !predicate(v))
    }
    /// Kotlin: `removeIf(filter: (E) -> Boolean): Boolean`
    pub fn remove_if(&self, filter: impl FnMut(T) -> bool) -> bool {
        self.remove_all(filter)
    }
    /// Kotlin: `removeFirst(): E`
    #[track_caller]
    pub fn remove_first(&self) -> T {
        self.remove_first_or_null().unwrap_or_else(|| panic_kt("NoSuchElementException", "List is empty."))
    }
    /// Kotlin: `removeLast(): E`
    #[track_caller]
    pub fn remove_last(&self) -> T {
        self.remove_last_or_null().unwrap_or_else(|| panic_kt("NoSuchElementException", "List is empty."))
    }
    /// Its first element removed, none if it is empty.
    /// Kotlin: `removeFirstOrNull(): E?`
    pub fn remove_first_or_null(&self) -> Option<T> {
        (!self.is_empty()).then(|| self.update(|v| v.remove(0)))
    }
    /// Its last element removed, none if it is empty.
    /// Kotlin: `removeLastOrNull(): E?`
    pub fn remove_last_or_null(&self) -> Option<T> {
        (!self.is_empty()).then(|| self.update(|v| v.pop().expect("not empty")))
    }
    /// Kotlin: `clear()`
    pub fn clear(&self) {
        if !self.is_empty() {
            self.update(Vec::clear);
        }
    }
    /// Reverses its elements in place.
    /// Kotlin: `reverse()`
    pub fn reverse(&self) {
        if self.size() > 1 {
            self.update(|v| v.reverse());
        }
    }
    /// Kotlin: `shuffle(random: Random)`
    pub fn shuffle(&self, random: &Random) {
        self.update(|v| KtShuffle::shuffle(v, random));
    }
    /// Sorts it in place by Kotlin's `compareTo` (stable).
    /// Kotlin: `sort()`
    pub fn sort(&self)
    where
        T: PartialOrd,
    {
        self.update(|v| v.sort_by(kt_compare));
    }
    /// Kotlin: `sortDescending()`
    pub fn sort_descending(&self)
    where
        T: PartialOrd,
    {
        self.update(|v| v.sort_by(|a, b| kt_compare(b, a)));
    }
    /// Kotlin: `sortBy(selector: (T) -> R?)`
    pub fn sort_by<R: PartialOrd>(&self, selector: impl FnMut(T) -> R) {
        let sorted = KtList::sorted_by(&self.to_vec(), selector);
        self.update(|v| *v = sorted);
    }
    /// Kotlin: `sortByDescending(selector: (T) -> R?)`
    pub fn sort_by_descending<R: PartialOrd>(&self, selector: impl FnMut(T) -> R) {
        let sorted = KtList::sorted_by_descending(&self.to_vec(), selector);
        self.update(|v| *v = sorted);
    }
    /// Kotlin: `sortWith(comparator: Comparator<in T>)`
    pub fn sort_with(&self, comparator: impl FnMut(&T, &T) -> Ordering) {
        let sorted = KtList::sorted_with(&self.to_vec(), comparator);
        self.update(|v| *v = sorted);
    }
    /// Sets each element to `element`.
    /// Kotlin: `fill(value: T)`
    pub fn fill(&self, value: T) {
        self.update(|v| v.iter_mut().for_each(|e| *e = value.clone()));
    }
}

impl<T> From<Vec<T>> for MutableList<T> {
    fn from(items: Vec<T>) -> Self {
        MutableList::from_vec(items)
    }
}

impl<T> From<SnapshotStateList<T>> for MutableList<T> {
    fn from(list: SnapshotStateList<T>) -> Self {
        MutableList::of_state(list)
    }
}

impl<T> FromIterator<T> for MutableList<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        MutableList::from_vec(iter.into_iter().collect())
    }
}

impl<T: Clone + 'static> Extend<T> for MutableList<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        self.add_all(iter);
    }
}

/// Its elements as they are when asked.
impl<T: Clone + 'static> KtIterable for MutableList<T> {
    type Item = T;
    fn kt_iter(&self) -> impl Iterator<Item = T> {
        self.to_vec().into_iter()
    }
}

/// `for (x in list)`: its elements as they were when the loop began.
impl<T: Clone + 'static> IntoIterator for MutableList<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;
    fn into_iter(self) -> Self::IntoIter {
        self.to_vec().into_iter()
    }
}
impl<T: Clone + 'static> IntoIterator for &MutableList<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;
    fn into_iter(self) -> Self::IntoIter {
        self.to_vec().into_iter()
    }
}

impl<T: PartialEq + Clone + 'static> KtContains<T> for MutableList<T> {
    fn kt_contains(&self, value: &T) -> bool {
        self.with(|v| v.contains(value))
    }
}

/// Kotlin's `==` of lists: the same elements in the same order.
impl<T: PartialEq + Clone + 'static> PartialEq for MutableList<T> {
    fn eq(&self, other: &Self) -> bool {
        self.same(other) || self.to_vec() == other.to_vec()
    }
}
impl<T: PartialEq + Clone + 'static> PartialEq<Vec<T>> for MutableList<T> {
    fn eq(&self, other: &Vec<T>) -> bool {
        self.with(|v| v == other.as_slice())
    }
}
impl<T: PartialEq + Clone + 'static> PartialEq<MutableList<T>> for Vec<T> {
    fn eq(&self, other: &MutableList<T>) -> bool {
        other == self
    }
}

impl<T: KtToString + Clone + 'static> KtToString for MutableList<T> {
    fn kt_write(&self, out: &mut String) {
        self.with(|v| write_list(out, v));
    }
}
impl<T: KtHashCode + Clone + 'static> KtHashCode for MutableList<T> {
    fn kt_hash_code(&self) -> i32 {
        self.to_vec().kt_hash_code()
    }
}
impl<T: fmt::Debug + Clone + 'static> fmt::Debug for MutableList<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.with(|v| f.debug_list().entries(v).finish())
    }
}
impl<T: KtToString + Clone + 'static> fmt::Display for MutableList<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.kt_to_string())
    }
}

// ---- ListView: a List that may be a MutableList ----

/// Kotlin's read-only `List<T>` (`Collection<T>`, `Iterable<T>`) as Kotlin holds one — a reference to the caller's
/// object, never a copy: a read-only one's elements, the mutable list itself (read as it is when read, changed
/// through [`as_mutable`](Self::as_mutable): `list is MutableList`), or a view of another object (a `MutableMap`'s
/// `values`: what it is when read). The Kotlin syntax's `List<T>` parameters, results and properties holding one.
#[derive(Clone)]
pub enum ListView<T> {
    /// A read-only list's elements.
    Values(Rc<Vec<T>>),
    /// A mutable list (a state list too).
    Mutable(MutableList<T>),
    /// (stage 16 K3) A live view of another object: its elements as they are when read.
    Live(Rc<dyn Fn() -> Vec<T>>),
}

impl<T> ListView<T> {
    /// Kotlin's `list is MutableList`.
    pub fn is_mutable(&self) -> bool {
        matches!(self, ListView::Mutable(_))
    }
    /// Kotlin's `list as? MutableList<T>`: the mutable list it is, if it is one.
    pub fn as_mutable(&self) -> Option<MutableList<T>> {
        match self {
            ListView::Mutable(m) => Some(m.clone()),
            ListView::Values(_) | ListView::Live(_) => None,
        }
    }
    /// Whether it is the same list as `other` (Kotlin's `===`).
    pub fn same(&self, other: &ListView<T>) -> bool {
        match (self, other) {
            (ListView::Values(a), ListView::Values(b)) => Rc::ptr_eq(a, b),
            (ListView::Mutable(a), ListView::Mutable(b)) => a.same(b),
            (ListView::Live(a), ListView::Live(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
    /// (stage 16 K3) A view whose elements are what `read` gives when read.
    pub fn live(read: impl Fn() -> Vec<T> + 'static) -> ListView<T> {
        ListView::Live(Rc::new(read))
    }
}

impl<T: Clone + 'static> ListView<T> {
    /// Its elements as they are now.
    pub fn to_vec(&self) -> Vec<T> {
        match self {
            ListView::Values(v) => (**v).clone(),
            ListView::Mutable(m) => m.to_vec(),
            ListView::Live(f) => f(),
        }
    }
    /// Kotlin: `size: Int`
    pub fn size(&self) -> i32 {
        match self {
            ListView::Values(v) => v.len() as i32,
            ListView::Mutable(m) => m.size(),
            ListView::Live(f) => f().len() as i32,
        }
    }
    /// Kotlin: `isEmpty(): Boolean`
    pub fn is_empty(&self) -> bool {
        self.size() == 0
    }
    /// Kotlin's `list[index]`.
    /// Kotlin: `get(index: Int): E`
    #[track_caller]
    pub fn get(&self, index: i32) -> T {
        match self {
            ListView::Values(v) => v[checked(index, v.len())].clone(),
            ListView::Mutable(m) => m.get(index),
            ListView::Live(f) => {
                let v = f();
                v[checked(index, v.len())].clone()
            }
        }
    }
}

impl<T> From<Vec<T>> for ListView<T> {
    fn from(items: Vec<T>) -> Self {
        ListView::Values(Rc::new(items))
    }
}
impl<T: Clone> From<&[T]> for ListView<T> {
    fn from(items: &[T]) -> Self {
        ListView::Values(Rc::new(items.to_vec()))
    }
}
impl<T> From<MutableList<T>> for ListView<T> {
    fn from(list: MutableList<T>) -> Self {
        ListView::Mutable(list)
    }
}
impl<T> From<SnapshotStateList<T>> for ListView<T> {
    fn from(list: SnapshotStateList<T>) -> Self {
        ListView::Mutable(MutableList::of_state(list))
    }
}

impl<T: Clone + 'static> KtIterable for ListView<T> {
    type Item = T;
    fn kt_iter(&self) -> impl Iterator<Item = T> {
        // (a read-only list's elements cloned as they go, not the whole list first)
        let (values, rest) = match self {
            ListView::Values(v) => (Some(v.clone()), Vec::new()),
            other => (None, other.to_vec()),
        };
        let n = values.as_ref().map_or(0, |v| v.len());
        (0..n).map(move |i| values.as_ref().expect("its elements")[i].clone()).chain(rest)
    }
}
impl<T: PartialEq + Clone + 'static> PartialEq<Vec<T>> for ListView<T> {
    fn eq(&self, other: &Vec<T>) -> bool {
        self.to_vec() == *other
    }
}
impl<T: PartialEq + Clone + 'static, const N: usize> PartialEq<[T; N]> for ListView<T> {
    fn eq(&self, other: &[T; N]) -> bool {
        self.to_vec() == other.as_slice()
    }
}
impl<T: PartialEq + Clone + 'static> PartialEq<ListView<T>> for Vec<T> {
    fn eq(&self, other: &ListView<T>) -> bool {
        *self == other.to_vec()
    }
}
impl<T: PartialEq + Clone + 'static> PartialEq<MutableList<T>> for ListView<T> {
    fn eq(&self, other: &MutableList<T>) -> bool {
        self.to_vec() == other.to_vec()
    }
}
impl<T: PartialEq + Clone + 'static> PartialEq<ListView<T>> for MutableList<T> {
    fn eq(&self, other: &ListView<T>) -> bool {
        self.to_vec() == other.to_vec()
    }
}
impl<T: KtToString + Clone + 'static> fmt::Display for ListView<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.kt_to_string())
    }
}
impl<T: Clone + 'static> IntoIterator for ListView<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;
    fn into_iter(self) -> Self::IntoIter {
        self.to_vec().into_iter()
    }
}
impl<T: Clone + 'static> IntoIterator for &ListView<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;
    fn into_iter(self) -> Self::IntoIter {
        self.to_vec().into_iter()
    }
}
impl<T: PartialEq + Clone + 'static> KtContains<T> for ListView<T> {
    fn kt_contains(&self, value: &T) -> bool {
        <[_]>::contains(&self.to_vec(), value)
    }
}
impl<T: PartialEq + Clone + 'static> PartialEq for ListView<T> {
    fn eq(&self, other: &Self) -> bool {
        self.to_vec() == other.to_vec()
    }
}
impl<T: KtToString + Clone + 'static> KtToString for ListView<T> {
    fn kt_write(&self, out: &mut String) {
        write_list(out, &self.to_vec());
    }
}
impl<T: KtHashCode + Clone + 'static> KtHashCode for ListView<T> {
    fn kt_hash_code(&self) -> i32 {
        self.to_vec().kt_hash_code()
    }
}
impl<T: fmt::Debug + Clone + 'static> fmt::Debug for ListView<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.to_vec()).finish()
    }
}

/// (stage 16 K3) Kotlin's `x is MutableList<*>` (`List<*>`, `Collection<*>`, `MutableSet<*>`, `Map<*, *>`, …) of a
/// value of `Any`: whether its class is one of that kind, whatever its elements (Kotlin checks an erased type so) —
/// a mutable list (a state list too) is a `MutableList` and a `List`, a read-only list (a `Vec`, a `ListView`) a
/// `List`, a set or map of any kind a `Set` or `Map`, lists and sets `Collection`s.
pub fn kt_is_collection(value: &dyn super::KtObject, kind: &str) -> bool {
    let class = value.kt_class_name();
    let mutable_list = matches!(class, "MutableList" | "SnapshotStateList" | "NavBackStack");
    let list = mutable_list || matches!(class, "Vec" | "ListView" | "VecDeque");
    let mutable_set = class == "MutableSet";
    let set = mutable_set || matches!(class, "KtSet" | "SetView");
    let mutable_map = matches!(class, "MutableMap" | "SnapshotStateMap");
    let map = mutable_map || matches!(class, "KtMap" | "MapView");
    match kind {
        "MutableList" | "ArrayList" => mutable_list,
        "List" => list,
        "MutableCollection" | "MutableIterable" => mutable_list || mutable_set,
        "Collection" | "Iterable" => list || set,
        "MutableSet" => mutable_set,
        "Set" => set,
        "MutableMap" => mutable_map,
        "Map" => map,
        _ => false,
    }
}

// ---- SetView: Kotlin's read-only Set (stage 16 K3) ----

/// Kotlin's read-only `Set<T>` as Kotlin holds one — a reference to the caller's object: a read-only set's
/// elements, the mutable set itself (read as it is when read), or a view of another object (a `MutableMap`'s `keys`
/// and `entries`: what they are when read, removing from them removing from the map, as Kotlin's views do). The Kotlin
/// syntax's `Set<T>` parameters, results and properties holding one.
#[derive(Clone)]
pub enum SetView<T> {
    /// A read-only set's elements.
    Values(Rc<KtSet<T>>),
    /// A mutable set.
    Mutable(MutableSet<T>),
    /// A live view of another object: its elements when read, and what removes one from it (none: it can't).
    Live(Rc<dyn Fn() -> KtSet<T>>, Option<Rc<dyn Fn(T) -> bool>>),
}

impl<T> SetView<T> {
    /// Kotlin's `set is MutableSet`.
    pub fn is_mutable(&self) -> bool {
        matches!(self, SetView::Mutable(_) | SetView::Live(_, Some(_)))
    }
    /// Kotlin's `set as? MutableSet<T>`: the mutable set it is, if it is one.
    pub fn as_mutable(&self) -> Option<MutableSet<T>> {
        match self {
            SetView::Mutable(m) => Some(m.clone()),
            _ => None,
        }
    }
    /// Whether it is the same set as `other` (Kotlin's `===`).
    pub fn same(&self, other: &SetView<T>) -> bool {
        match (self, other) {
            (SetView::Values(a), SetView::Values(b)) => Rc::ptr_eq(a, b),
            (SetView::Mutable(a), SetView::Mutable(b)) => a.same(b),
            (SetView::Live(a, _), SetView::Live(b, _)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
    /// A view whose elements are what `read` gives when read; `remove` (if any) removes one from what it views.
    pub fn live(read: impl Fn() -> KtSet<T> + 'static, remove: Option<Rc<dyn Fn(T) -> bool>>) -> SetView<T> {
        SetView::Live(Rc::new(read), remove)
    }
}

impl<T: PartialEq + Clone + 'static> SetView<T> {
    /// Its elements as they are now.
    pub fn to_set(&self) -> KtSet<T> {
        match self {
            SetView::Values(v) => (**v).clone(),
            SetView::Mutable(m) => m.to_set(),
            SetView::Live(f, _) => f(),
        }
    }
    /// Kotlin: `size: Int`
    pub fn size(&self) -> i32 {
        match self {
            SetView::Values(v) => v.size(),
            SetView::Mutable(m) => m.size(),
            SetView::Live(f, _) => f().size(),
        }
    }
    /// Kotlin: `isEmpty(): Boolean`
    pub fn is_empty(&self) -> bool {
        self.size() == 0
    }
    /// Kotlin: `contains(element: E): Boolean`
    pub fn contains(&self, element: T) -> bool {
        match self {
            SetView::Values(v) => v.contains(element),
            SetView::Mutable(m) => m.contains(element),
            SetView::Live(f, _) => f().contains(element),
        }
    }
    /// Kotlin's `remove(element)` of a mutable one (a `MutableMap`'s `keys` too: the entry removed from the map):
    /// whether it was there; an UnsupportedOperationException on a read-only one.
    /// Kotlin: `remove(element: E): Boolean`
    #[track_caller]
    pub fn remove(&self, element: T) -> bool {
        match self {
            SetView::Mutable(m) => m.remove(element),
            SetView::Live(_, Some(r)) => r(element),
            _ => panic_kt("UnsupportedOperationException", ""),
        }
    }
}

impl<T> From<KtSet<T>> for SetView<T> {
    fn from(items: KtSet<T>) -> Self {
        SetView::Values(Rc::new(items))
    }
}
impl<T> From<MutableSet<T>> for SetView<T> {
    fn from(set: MutableSet<T>) -> Self {
        SetView::Mutable(set)
    }
}
impl<T: PartialEq + Clone + 'static> KtIterable for SetView<T> {
    type Item = T;
    fn kt_iter(&self) -> impl Iterator<Item = T> {
        self.to_set().into_iter()
    }
}
impl<T: PartialEq + Clone + 'static> IntoIterator for SetView<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;
    fn into_iter(self) -> Self::IntoIter {
        self.to_set().into_iter()
    }
}
impl<T: PartialEq + Clone + 'static> IntoIterator for &SetView<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;
    fn into_iter(self) -> Self::IntoIter {
        self.to_set().into_iter()
    }
}
impl<T: PartialEq + Clone + 'static> KtContains<T> for SetView<T> {
    fn kt_contains(&self, value: &T) -> bool {
        self.contains(value.clone())
    }
}
impl<T: PartialEq + Clone + 'static> PartialEq for SetView<T> {
    fn eq(&self, other: &Self) -> bool {
        self.to_set() == other.to_set()
    }
}
impl<T: PartialEq + Clone + 'static> PartialEq<KtSet<T>> for SetView<T> {
    fn eq(&self, other: &KtSet<T>) -> bool {
        self.to_set() == *other
    }
}
impl<T: KtToString + PartialEq + Clone + 'static> KtToString for SetView<T> {
    fn kt_write(&self, out: &mut String) {
        write_list(out, self.to_set().as_slice());
    }
}
impl<T: fmt::Debug + PartialEq + Clone + 'static> fmt::Debug for SetView<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.to_set().iter()).finish()
    }
}
impl<T: KtToString + PartialEq + Clone + 'static> fmt::Display for SetView<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.kt_to_string())
    }
}

// ---- MutableSet ----

/// Kotlin's `MutableSet<T>` (`mutableSetOf`, `HashSet`, `toMutableSet()`): one set (insertion-ordered, as Kotlin's
/// `LinkedHashSet`) shared by every clone of it.
pub struct MutableSet<T> {
    cell: Rc<RefCell<KtSet<T>>>,
}

impl<T> Clone for MutableSet<T> {
    /// The same set.
    fn clone(&self) -> Self {
        MutableSet { cell: self.cell.clone() }
    }
}

impl<T> Default for MutableSet<T> {
    fn default() -> Self {
        MutableSet { cell: Rc::new(RefCell::new(KtSet::default())) }
    }
}

impl<T> MutableSet<T> {
    /// A new set of `items`.
    pub fn of(items: KtSet<T>) -> MutableSet<T> {
        MutableSet { cell: Rc::new(RefCell::new(items)) }
    }
    /// A new empty set.
    pub fn new() -> MutableSet<T> {
        MutableSet::default()
    }
    /// Whether it is the same set as `other` (Kotlin's `===`).
    pub fn same(&self, other: &MutableSet<T>) -> bool {
        Rc::ptr_eq(&self.cell, &other.cell)
    }
}

impl<T: PartialEq + Clone + 'static> MutableSet<T> {
    /// Its elements as they are now (a read-only `Set` of them: Kotlin's `toSet()`).
    pub fn to_set(&self) -> KtSet<T> {
        self.cell.borrow().clone()
    }
    /// Kotlin: `size: Int`
    pub fn size(&self) -> i32 {
        self.cell.borrow().size()
    }
    /// Kotlin: `isEmpty(): Boolean`
    pub fn is_empty(&self) -> bool {
        self.cell.borrow().is_empty()
    }
    /// Kotlin: `contains(element: E): Boolean`
    pub fn contains(&self, element: T) -> bool {
        self.cell.borrow().contains(element)
    }
    /// Adds it unless it is there: whether it was added.
    /// Kotlin: `add(element: E): Boolean`
    pub fn add(&self, element: T) -> bool {
        self.cell.borrow_mut().add(element)
    }
    /// Kotlin: `addAll(elements: Collection<E>): Boolean`
    pub fn add_all(&self, elements: impl IntoIterator<Item = T>) -> bool {
        let more: Vec<T> = elements.into_iter().collect();
        let mut any = false;
        for e in more {
            any |= self.add(e);
        }
        any
    }
    /// Kotlin: `remove(element: E): Boolean`
    pub fn remove(&self, element: T) -> bool {
        self.cell.borrow_mut().remove(element)
    }
    /// Kotlin: `removeAll(predicate: (E) -> Boolean): Boolean`
    pub fn remove_all(&self, mut predicate: impl FnMut(T) -> bool) -> bool {
        let gone: Vec<T> = self.to_set().into_iter().filter(|e| predicate(e.clone())).collect();
        for e in &gone {
            self.remove(e.clone());
        }
        !gone.is_empty()
    }
    /// Kotlin: `retainAll(predicate: (E) -> Boolean): Boolean`
    pub fn retain_all(&self, mut predicate: impl FnMut(T) -> bool) -> bool {
        self.remove_all(|v| !predicate(v))
    }
    /// Kotlin: `removeIf(filter: (E) -> Boolean): Boolean`
    pub fn remove_if(&self, filter: impl FnMut(T) -> bool) -> bool {
        self.remove_all(filter)
    }
    /// Kotlin: `clear()`
    pub fn clear(&self) {
        self.cell.borrow_mut().clear();
    }
}

impl<T: PartialEq + Clone + 'static> From<KtSet<T>> for MutableSet<T> {
    fn from(items: KtSet<T>) -> Self {
        MutableSet::of(items)
    }
}
impl<T: PartialEq + Clone + 'static> FromIterator<T> for MutableSet<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        MutableSet::of(iter.into_iter().collect())
    }
}
impl<T: PartialEq + Clone + 'static> Extend<T> for MutableSet<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        self.add_all(iter);
    }
}
impl<T: Clone + 'static> KtIterable for MutableSet<T> {
    type Item = T;
    fn kt_iter(&self) -> impl Iterator<Item = T> {
        self.cell.borrow().as_slice().to_vec().into_iter()
    }
}
impl<T: Clone + 'static> IntoIterator for MutableSet<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;
    fn into_iter(self) -> Self::IntoIter {
        self.cell.borrow().as_slice().to_vec().into_iter()
    }
}
impl<T: Clone + 'static> IntoIterator for &MutableSet<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;
    fn into_iter(self) -> Self::IntoIter {
        self.cell.borrow().as_slice().to_vec().into_iter()
    }
}
impl<T: PartialEq> KtContains<T> for MutableSet<T> {
    fn kt_contains(&self, value: &T) -> bool {
        self.cell.borrow().as_slice().contains(value)
    }
}
/// Kotlin's `==` of sets: the same elements, in any order.
impl<T: PartialEq> PartialEq for MutableSet<T> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.cell, &other.cell) || *self.cell.borrow() == *other.cell.borrow()
    }
}
impl<T: PartialEq> PartialEq<KtSet<T>> for MutableSet<T> {
    fn eq(&self, other: &KtSet<T>) -> bool {
        *self.cell.borrow() == *other
    }
}
impl<T: PartialEq> PartialEq<MutableSet<T>> for KtSet<T> {
    fn eq(&self, other: &MutableSet<T>) -> bool {
        *self == *other.cell.borrow()
    }
}
impl<T: KtToString> KtToString for MutableSet<T> {
    fn kt_write(&self, out: &mut String) {
        write_list(out, self.cell.borrow().as_slice());
    }
}
impl<T: fmt::Debug> fmt::Debug for MutableSet<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.cell.borrow().as_slice()).finish()
    }
}
impl<T: KtToString> fmt::Display for MutableSet<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.kt_to_string())
    }
}

// ---- MutableMap ----

/// Kotlin's `MutableMap<K, V>` (`mutableMapOf`, `HashMap`, `toMutableMap()`): one map (insertion-ordered, as
/// Kotlin's `LinkedHashMap`) shared by every clone of it.
pub struct MutableMap<K, V> {
    cell: Rc<RefCell<KtMap<K, V>>>,
    /// (stage 20) Kotlin/JVM's `LinkedHashMap` made in access order or of a subclass's (see
    /// [`LinkedHashMapCallbacks`]); none for every other map.
    linked: Option<Rc<Linked<K, V>>>,
}

/// (stage 20) How a `LinkedHashMap` made with Java's three-parameter constructor, or a subclass's, keeps itself.
struct Linked<K, V> {
    /// Its entries in the order they were last used (`get`, `put`, `getOrPut`: the least recently used first), not
    /// the order they were put in.
    access_order: bool,
    /// A subclass's `removeEldestEntry`.
    callbacks: Option<Box<dyn LinkedHashMapCallbacks<K, V>>>,
}

/// (stage 20) Kotlin/JVM's `LinkedHashMap`'s open member, which a subclass overrides — Android's LRU cache idiom:
/// `object : LinkedHashMap<K, V>(16, 0.75f, true) { override fun removeEldestEntry(eldest: MutableMap.MutableEntry<K,
/// V>?) = size > 100 }`, a [`MutableMap`] made by [`MutableMap::linked`] of an implementation of it.
///
/// Kotlin: `open class LinkedHashMap<K, V>(initialCapacity: Int, loadFactor: Float, accessOrder: Boolean) : MutableMap<K, V>`
pub trait LinkedHashMapCallbacks<K, V> {
    /// Whether the map removes its eldest entry (the one put, or in access order used, longest ago), asked each
    /// time a new entry was put into it (`map` the map, Kotlin's `this`: its `size` counts the new entry). Java's:
    /// never.
    fn remove_eldest_entry(&self, map: &MutableMap<K, V>, eldest: MutableEntry<K, V>) -> bool {
        let _ = (map, eldest);
        false
    }
}

impl<K, V> Clone for MutableMap<K, V> {
    /// The same map.
    fn clone(&self) -> Self {
        MutableMap { cell: self.cell.clone(), linked: self.linked.clone() }
    }
}

impl<K, V> Default for MutableMap<K, V> {
    fn default() -> Self {
        MutableMap { cell: Rc::new(RefCell::new(KtMap::default())), linked: None }
    }
}

impl<K, V> MutableMap<K, V> {
    /// A new map of `entries`.
    pub fn of(entries: KtMap<K, V>) -> MutableMap<K, V> {
        MutableMap { cell: Rc::new(RefCell::new(entries)), linked: None }
    }
    /// A new empty map.
    pub fn new() -> MutableMap<K, V> {
        MutableMap::default()
    }
    /// Whether it keeps its entries in the order they were last used (a `LinkedHashMap` made in access order).
    pub fn access_order(&self) -> bool {
        self.linked.as_ref().is_some_and(|l| l.access_order)
    }
    /// Whether it is the same map as `other` (Kotlin's `===`).
    pub fn same(&self, other: &MutableMap<K, V>) -> bool {
        Rc::ptr_eq(&self.cell, &other.cell)
    }
}

impl<K: 'static, V: 'static> MutableMap<K, V> {
    /// (stage 20) Java's `LinkedHashMap(initialCapacity, loadFactor, accessOrder)` of a subclass whose open member
    /// `callbacks` are: in access order, its entries in the order they were last used (`get`, `put`, `getOrPut`),
    /// else in the order they were put in; after each new entry it removes its eldest when the callbacks say.
    ///
    /// # Panics
    /// Java's `IllegalArgumentException` for a negative capacity or a load factor that isn't above 0.
    pub fn linked(
        initial_capacity: i32,
        load_factor: f32,
        access_order: bool,
        callbacks: impl LinkedHashMapCallbacks<K, V> + 'static,
    ) -> MutableMap<K, V> {
        let capacity = super::collections::checked_capacity(initial_capacity, load_factor);
        MutableMap {
            cell: Rc::new(RefCell::new(KtMap { entries: Vec::with_capacity(capacity) })),
            linked: Some(Rc::new(Linked { access_order, callbacks: Some(Box::new(callbacks)) })),
        }
    }
    /// [`linked`](Self::linked) of Java's other constructors: `LinkedHashMap(initialCapacity, loadFactor)`, kept in
    /// the order its entries are put in.
    pub fn linked_with_load_factor(
        initial_capacity: i32,
        load_factor: f32,
        callbacks: impl LinkedHashMapCallbacks<K, V> + 'static,
    ) -> MutableMap<K, V> {
        MutableMap::linked(initial_capacity, load_factor, false, callbacks)
    }
    /// `LinkedHashMap(initialCapacity)`'s (see [`linked`](Self::linked)).
    pub fn linked_with_capacity(
        initial_capacity: i32,
        callbacks: impl LinkedHashMapCallbacks<K, V> + 'static,
    ) -> MutableMap<K, V> {
        MutableMap::linked(initial_capacity, 0.75, false, callbacks)
    }
    /// `LinkedHashMap()`'s (see [`linked`](Self::linked)).
    pub fn linked_empty(callbacks: impl LinkedHashMapCallbacks<K, V> + 'static) -> MutableMap<K, V> {
        MutableMap::linked(16, 0.75, false, callbacks)
    }
    /// Java's own `LinkedHashMap(initialCapacity, loadFactor, accessOrder)`, no subclass's.
    pub(crate) fn linked_plain(initial_capacity: i32, load_factor: f32, access_order: bool) -> MutableMap<K, V> {
        let capacity = super::collections::checked_capacity(initial_capacity, load_factor);
        MutableMap {
            cell: Rc::new(RefCell::new(KtMap { entries: Vec::with_capacity(capacity) })),
            linked: Some(Rc::new(Linked { access_order, callbacks: None::<Box<dyn LinkedHashMapCallbacks<K, V>>> })),
        }
    }
}

impl<K: PartialEq + Clone + 'static, V: Clone + 'static> MutableMap<K, V> {
    /// Its entries as they are now (a read-only `Map` of them: Kotlin's `toMap()`).
    pub fn to_map(&self) -> KtMap<K, V> {
        self.cell.borrow().clone()
    }
    /// Kotlin: `size: Int`
    pub fn size(&self) -> i32 {
        self.cell.borrow().size()
    }
    /// Kotlin: `isEmpty(): Boolean`
    pub fn is_empty(&self) -> bool {
        self.cell.borrow().is_empty()
    }
    /// Kotlin's `map[key]`: its value, or null.
    /// Kotlin: `get(key: K): V?`
    pub fn get(&self, key: K) -> Option<V> {
        if self.access_order() {
            let mut m = self.cell.borrow_mut();
            m.touch(&key);
            return m.get(key);
        }
        self.cell.borrow().get(key)
    }
    /// Kotlin: `containsKey(key: K): Boolean`
    pub fn contains_key(&self, key: K) -> bool {
        self.cell.borrow().contains_key(key)
    }
    /// Sets the key's value (keeping its place if it has one): the value it had.
    /// Kotlin: `put(key: K, value: V): V?`
    pub fn put(&self, key: K, value: V) -> Option<V> {
        let Some(linked) = &self.linked else { return self.cell.borrow_mut().put(key, value) };
        let old = {
            let mut m = self.cell.borrow_mut();
            if linked.access_order {
                m.touch(&key);
            }
            m.put(key, value)
        };
        if old.is_none() {
            self.after_insertion(linked);
        }
        old
    }
    /// (stage 20) A new entry put into a `LinkedHashMap` of a subclass's: its eldest removed when the subclass's
    /// `removeEldestEntry` says (asked with the map not borrowed: it reads it).
    fn after_insertion(&self, linked: &Linked<K, V>) {
        let Some(callbacks) = &linked.callbacks else { return };
        let Some((k, v)) = self.cell.borrow().as_slice().first().cloned() else { return };
        if callbacks.remove_eldest_entry(self, self.entry_of(k.clone(), v)) {
            self.cell.borrow_mut().remove(k);
        }
    }
    /// Kotlin's `map[key] = value`.
    /// Kotlin: `set(key: K, value: V)`
    pub fn set(&self, key: K, value: V) {
        self.put(key, value);
    }
    /// Kotlin: `putAll(from: Map<out K, V>)`
    pub fn put_all(&self, entries: impl IntoIterator<Item = (K, V)>) {
        let entries: Vec<(K, V)> = entries.into_iter().collect();
        if self.linked.is_some() {
            // (each one as `put`: used, and the eldest asked about after each new one)
            for (k, v) in entries {
                self.put(k, v);
            }
            return;
        }
        self.cell.borrow_mut().put_all(entries);
    }
    /// The value the key had, removed.
    /// Kotlin: `remove(key: K): V?`
    pub fn remove(&self, key: K) -> Option<V> {
        self.cell.borrow_mut().remove(key)
    }
    /// Kotlin: `clear()`
    pub fn clear(&self) {
        self.cell.borrow_mut().clear();
    }
    /// (stage 16 K3) Its keys, a live view (Kotlin's `MutableMap.keys`: removing a key removes its entry).
    /// Kotlin: `keys: MutableSet<K>`
    pub fn keys(&self) -> SetView<K> {
        let (read, write) = (self.clone(), self.clone());
        SetView::live(
            move || read.cell.borrow().as_slice().iter().map(|(k, _)| k.clone()).collect(),
            Some(Rc::new(move |k: K| write.remove(k).is_some())),
        )
    }
    /// (stage 16 K3) Its values, a live view (Kotlin's `MutableMap.values`).
    /// Kotlin: `values: MutableCollection<V>`
    pub fn values(&self) -> ListView<V> {
        let read = self.clone();
        ListView::live(move || read.cell.borrow().as_slice().iter().map(|(_, v)| v.clone()).collect())
    }
    /// (stage 16 K3) Its entries, a live view (Kotlin's `MutableMap.entries`: removing an entry removes it from the
    /// map; (K4) each entry Kotlin's `MutableEntry`, its `setValue` the map's).
    /// Kotlin: `entries: MutableSet<MutableMap.MutableEntry<K, V>>`
    pub fn entries(&self) -> SetView<MutableEntry<K, V>>
    where
        V: PartialEq,
    {
        let (read, write) = (self.clone(), self.clone());
        SetView::live(
            move || read.entry_list().into_iter().collect(),
            Some(Rc::new(move |e: MutableEntry<K, V>| {
                let (k, v) = (e.key(), e.value());
                let there = write.cell.borrow().get_ref(&k).is_some_and(|x| *x == v);
                if there {
                    write.remove(k);
                }
                there
            })),
        )
    }
    /// (stage 16 K4) Its entries as they are now, each Kotlin's `MutableEntry` of it (what `for (e in map)` gives).
    pub fn entry_list(&self) -> Vec<MutableEntry<K, V>> {
        let pairs: Vec<(K, V)> = self.cell.borrow().as_slice().to_vec();
        let backing = self.entry_backing();
        pairs.into_iter().map(|(k, v)| MutableEntry::new(k, v, backing.clone())).collect()
    }
    /// An entry of it (`MutableEntry`, its `setValue` the map's).
    fn entry_of(&self, key: K, value: V) -> MutableEntry<K, V> {
        MutableEntry::new(key, value, self.entry_backing())
    }
    /// What its entries read and write (an entry's `setValue` sets the value in its place: not a use of it, as
    /// Java's `LinkedHashMap`'s).
    fn entry_backing(&self) -> Rc<EntryBacking<K, V>> {
        let (read, write) = (self.clone(), self.clone());
        Rc::new(EntryBacking {
            read: Box::new(move |k: &K| read.cell.borrow().get_ref(k).cloned()),
            write: Box::new(move |k: K, v: V| {
                write.cell.borrow_mut().put(k, v);
            }),
        })
    }
    /// Kotlin's `getOrPut(key) { … }`: its value, else `default`'s (made with the map not borrowed), put first.
    /// Kotlin: `getOrPut(key: K, defaultValue: () -> V): V`
    pub fn get_or_put(&self, key: K, default: impl FnOnce() -> V) -> V {
        if self.access_order() && self.cell.borrow_mut().touch(&key) {
            return self.cell.borrow().get_ref(&key).cloned().expect("the entry just used");
        }
        if let Some(v) = self.cell.borrow().get_ref(&key) {
            return v.clone();
        }
        let v = default();
        self.put(key, v.clone());
        v
    }
    /// [`get_or_put`](Self::get_or_put)'s suspending twin.
    #[doc(hidden)]
    pub async fn get_or_put_async(&self, key: K, default: impl AsyncFnOnce() -> V) -> V {
        if self.access_order() && self.cell.borrow_mut().touch(&key) {
            return self.cell.borrow().get_ref(&key).cloned().expect("the entry just used");
        }
        if let Some(v) = self.cell.borrow().get_ref(&key) {
            return v.clone();
        }
        let v = default().await;
        self.put(key, v.clone());
        v
    }
}

impl<K: PartialEq + Clone + 'static, V: Clone + 'static> From<KtMap<K, V>> for MutableMap<K, V> {
    fn from(entries: KtMap<K, V>) -> Self {
        MutableMap::of(entries)
    }
}
impl<K: PartialEq + Clone + 'static, V: Clone + 'static> FromIterator<(K, V)> for MutableMap<K, V> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Self {
        MutableMap::of(iter.into_iter().collect())
    }
}
impl<K: PartialEq + Clone + 'static, V: Clone + 'static> Extend<(K, V)> for MutableMap<K, V> {
    fn extend<I: IntoIterator<Item = (K, V)>>(&mut self, iter: I) {
        self.put_all(iter);
    }
}
/// Its entries as they are when asked.
impl<K: Clone, V: Clone> KtMapLike for MutableMap<K, V> {
    type K = K;
    type V = V;
    fn kt_entries(&self) -> Vec<(K, V)> {
        self.cell.borrow().as_slice().to_vec()
    }
}
/// `for ((k, v) in map)`: its entries as they were when the loop began.
impl<K: Clone, V: Clone> IntoIterator for MutableMap<K, V> {
    type Item = (K, V);
    type IntoIter = std::vec::IntoIter<(K, V)>;
    fn into_iter(self) -> Self::IntoIter {
        self.kt_entries().into_iter()
    }
}
impl<K: Clone, V: Clone> IntoIterator for &MutableMap<K, V> {
    type Item = (K, V);
    type IntoIter = std::vec::IntoIter<(K, V)>;
    fn into_iter(self) -> Self::IntoIter {
        self.kt_entries().into_iter()
    }
}
/// `key in map`.
impl<K: PartialEq, V> KtContains<K> for MutableMap<K, V> {
    fn kt_contains(&self, key: &K) -> bool {
        self.cell.borrow().get_ref(key).is_some()
    }
}
/// Kotlin's `==` of maps: the same entries, in any order.
impl<K: PartialEq, V: PartialEq> PartialEq for MutableMap<K, V> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.cell, &other.cell) || *self.cell.borrow() == *other.cell.borrow()
    }
}
impl<K: PartialEq, V: PartialEq> PartialEq<KtMap<K, V>> for MutableMap<K, V> {
    fn eq(&self, other: &KtMap<K, V>) -> bool {
        *self.cell.borrow() == *other
    }
}
impl<K: PartialEq, V: PartialEq> PartialEq<MutableMap<K, V>> for KtMap<K, V> {
    fn eq(&self, other: &MutableMap<K, V>) -> bool {
        *self == *other.cell.borrow()
    }
}
impl<K: KtToString, V: KtToString> KtToString for MutableMap<K, V> {
    fn kt_write(&self, out: &mut String) {
        write_map(out, self.cell.borrow().as_slice().iter().map(|(k, v)| (k, v)));
    }
}
impl<K: fmt::Debug, V: fmt::Debug> fmt::Debug for MutableMap<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.cell.borrow().as_slice().iter().map(|(k, v)| (k, v))).finish()
    }
}
impl<K: KtToString, V: KtToString> fmt::Display for MutableMap<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.kt_to_string())
    }
}

// ---- MapView: Kotlin's read-only Map (stage 16 K3) ----

/// Kotlin's read-only `Map<K, V>` as Kotlin holds one — a reference to the caller's object: a read-only map's
/// entries, or the mutable map itself (read as it is when read). The Kotlin syntax's `Map<K, V>` parameters, results
/// and properties holding one.
#[derive(Clone)]
pub enum MapView<K, V> {
    /// A read-only map's entries.
    Values(Rc<KtMap<K, V>>),
    /// A mutable map.
    Mutable(MutableMap<K, V>),
}

impl<K, V> MapView<K, V> {
    /// Kotlin's `map is MutableMap`.
    pub fn is_mutable(&self) -> bool {
        matches!(self, MapView::Mutable(_))
    }
    /// Kotlin's `map as? MutableMap<K, V>`: the mutable map it is, if it is one.
    pub fn as_mutable(&self) -> Option<MutableMap<K, V>> {
        match self {
            MapView::Mutable(m) => Some(m.clone()),
            MapView::Values(_) => None,
        }
    }
    /// Whether it is the same map as `other` (Kotlin's `===`).
    pub fn same(&self, other: &MapView<K, V>) -> bool {
        match (self, other) {
            (MapView::Values(a), MapView::Values(b)) => Rc::ptr_eq(a, b),
            (MapView::Mutable(a), MapView::Mutable(b)) => a.same(b),
            _ => false,
        }
    }
}

impl<K: PartialEq + Clone + 'static, V: Clone + 'static> MapView<K, V> {
    /// Its entries as they are now.
    pub fn to_map(&self) -> KtMap<K, V> {
        match self {
            MapView::Values(m) => (**m).clone(),
            MapView::Mutable(m) => m.to_map(),
        }
    }
    /// Kotlin: `size: Int`
    pub fn size(&self) -> i32 {
        match self {
            MapView::Values(m) => m.as_slice().len() as i32,
            MapView::Mutable(m) => m.size(),
        }
    }
    /// Kotlin: `isEmpty(): Boolean`
    pub fn is_empty(&self) -> bool {
        self.size() == 0
    }
    /// Kotlin's `map[key]`.
    /// Kotlin: `get(key: K): V?`
    pub fn get(&self, key: K) -> Option<V> {
        match self {
            MapView::Values(m) => m.get(key),
            MapView::Mutable(m) => m.get(key),
        }
    }
    /// Kotlin: `containsKey(key: K): Boolean`
    pub fn contains_key(&self, key: K) -> bool {
        match self {
            MapView::Values(m) => m.get_ref(&key).is_some(),
            MapView::Mutable(m) => m.contains_key(key),
        }
    }
    /// Its keys, a live view (Kotlin's `keys: Set<K>`).
    pub fn keys(&self) -> SetView<K> {
        match self {
            MapView::Values(m) => SetView::from(m.as_slice().iter().map(|(k, _)| k.clone()).collect::<KtSet<K>>()),
            MapView::Mutable(m) => {
                let read = m.clone();
                SetView::live(move || read.to_map().as_slice().iter().map(|(k, _)| k.clone()).collect(), None)
            }
        }
    }
    /// Its values, a live view (Kotlin's `values: Collection<V>`).
    pub fn values(&self) -> ListView<V> {
        match self {
            MapView::Values(m) => ListView::from(m.as_slice().iter().map(|(_, v)| v.clone()).collect::<Vec<V>>()),
            MapView::Mutable(m) => {
                let read = m.clone();
                ListView::live(move || read.to_map().as_slice().iter().map(|(_, v)| v.clone()).collect())
            }
        }
    }
    /// Its entries, a live view of pairs (Kotlin's `entries: Set<Map.Entry<K, V>>`).
    pub fn entries(&self) -> SetView<(K, V)>
    where
        V: PartialEq,
    {
        let me = self.clone();
        match self {
            MapView::Values(m) => SetView::from(m.as_slice().iter().cloned().collect::<KtSet<(K, V)>>()),
            MapView::Mutable(_) => SetView::live(move || me.to_map().as_slice().iter().cloned().collect(), None),
        }
    }
}

impl<K: PartialEq, V> From<KtMap<K, V>> for MapView<K, V> {
    fn from(map: KtMap<K, V>) -> Self {
        MapView::Values(Rc::new(map))
    }
}
impl<K, V> From<MutableMap<K, V>> for MapView<K, V> {
    fn from(map: MutableMap<K, V>) -> Self {
        MapView::Mutable(map)
    }
}
/// Its entries as they are when asked.
impl<K: PartialEq + Clone + 'static, V: Clone + 'static> KtMapLike for MapView<K, V> {
    type K = K;
    type V = V;
    fn kt_entries(&self) -> Vec<(K, V)> {
        match self {
            MapView::Values(m) => m.as_slice().to_vec(),
            MapView::Mutable(m) => m.kt_entries(),
        }
    }
}
impl<K: PartialEq + Clone + 'static, V: Clone + 'static> IntoIterator for &MapView<K, V> {
    type Item = (K, V);
    type IntoIter = std::vec::IntoIter<(K, V)>;
    fn into_iter(self) -> Self::IntoIter {
        self.kt_entries().into_iter()
    }
}
impl<K: PartialEq + Clone + 'static, V: Clone + 'static> KtContains<K> for MapView<K, V> {
    fn kt_contains(&self, key: &K) -> bool {
        self.contains_key(key.clone())
    }
}
impl<K: PartialEq + Clone + 'static, V: PartialEq + Clone + 'static> PartialEq for MapView<K, V> {
    fn eq(&self, other: &Self) -> bool {
        self.to_map() == other.to_map()
    }
}
impl<K: PartialEq + Clone + 'static, V: PartialEq + Clone + 'static> PartialEq<KtMap<K, V>> for MapView<K, V> {
    fn eq(&self, other: &KtMap<K, V>) -> bool {
        self.to_map() == *other
    }
}
impl<K: KtToString + PartialEq + Clone + 'static, V: KtToString + Clone + 'static> KtToString for MapView<K, V> {
    fn kt_write(&self, out: &mut String) {
        let m = self.to_map();
        write_map(out, m.as_slice().iter().map(|(k, v)| (k, v)));
    }
}
impl<K: fmt::Debug + PartialEq + Clone + 'static, V: fmt::Debug + Clone + 'static> fmt::Debug for MapView<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let m = self.to_map();
        f.debug_map().entries(m.as_slice().iter().map(|(k, v)| (k, v))).finish()
    }
}
impl<K: KtToString + PartialEq + Clone + 'static, V: KtToString + Clone + 'static> fmt::Display for MapView<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.kt_to_string())
    }
}

// ---- MutableMap.MutableEntry ----

/// What a [`MutableEntry`] reads its map's value through and writes it with.
pub(crate) struct EntryBacking<K, V> {
    pub(crate) read: Box<dyn Fn(&K) -> Option<V>>,
    pub(crate) write: Box<dyn Fn(K, V)>,
}

struct EntryCell<K, V> {
    key: K,
    /// Its value as last seen (what it keeps once its key has left the map, as a JVM map's entry does).
    value: RefCell<V>,
    backing: Rc<EntryBacking<K, V>>,
}

/// (stage 16 K4) Kotlin's `MutableMap.MutableEntry<K, V>`: an entry of a mutable map (its `entries`, its iteration),
/// one object shared by its clones. Its `value` is the map's for its key (its last one once the key is removed); its
/// `setValue(v)` sets the map's value for its key and gives the one it had. `==` and `hashCode()` are Kotlin's
/// entries' (its key's and its value's), its text `key=value`. Where a read-only `Map.Entry` is taken it is the pair
/// it holds.
pub struct MutableEntry<K, V> {
    cell: Rc<EntryCell<K, V>>,
}

impl<K, V> Clone for MutableEntry<K, V> {
    fn clone(&self) -> Self {
        MutableEntry { cell: self.cell.clone() }
    }
}

impl<K: Clone + 'static, V: Clone + 'static> MutableEntry<K, V> {
    pub(crate) fn new(key: K, value: V, backing: Rc<EntryBacking<K, V>>) -> MutableEntry<K, V> {
        MutableEntry { cell: Rc::new(EntryCell { key, value: RefCell::new(value), backing }) }
    }
    /// Kotlin: `key: K`
    pub fn key(&self) -> K {
        self.cell.key.clone()
    }
    /// Kotlin: `value: V`
    pub fn value(&self) -> V {
        let now = (self.cell.backing.read)(&self.cell.key);
        match now {
            Some(v) => {
                *self.cell.value.borrow_mut() = v.clone();
                v
            }
            None => self.cell.value.borrow().clone(),
        }
    }
    /// Sets its value in its map: the one it had.
    /// Kotlin: `setValue(newValue: V): V`
    pub fn set_value(&self, new_value: V) -> V {
        let old = self.value();
        *self.cell.value.borrow_mut() = new_value.clone();
        (self.cell.backing.write)(self.cell.key.clone(), new_value);
        old
    }
    /// Kotlin: `component1(): K`
    pub fn component1(&self) -> K {
        self.key()
    }
    /// Kotlin: `component2(): V`
    pub fn component2(&self) -> V {
        self.value()
    }
    /// Its key and value (what a read-only `Map.Entry` is here).
    pub fn to_pair(&self) -> (K, V) {
        (self.key(), self.value())
    }
}

impl<K: Clone + 'static, V: Clone + 'static> From<MutableEntry<K, V>> for (K, V) {
    fn from(e: MutableEntry<K, V>) -> (K, V) {
        e.to_pair()
    }
}

impl<K: Clone + 'static, V: Clone + 'static> super::collections::KtMapEntry for MutableEntry<K, V> {
    type K = K;
    type V = V;
    fn key(&self) -> K {
        MutableEntry::key(self)
    }
    fn value(&self) -> V {
        MutableEntry::value(self)
    }
}

impl<K: Clone + 'static, V: Clone + 'static> super::collections::KtComponents for MutableEntry<K, V> {
    type C1 = K;
    type C2 = V;
    fn component1(&self) -> K {
        self.key()
    }
    fn component2(&self) -> V {
        self.value()
    }
}

impl<K: PartialEq + Clone + 'static, V: PartialEq + Clone + 'static> PartialEq for MutableEntry<K, V> {
    fn eq(&self, other: &Self) -> bool {
        self.key() == other.key() && self.value() == other.value()
    }
}

impl<K: KtHashCode + Clone + 'static, V: KtHashCode + Clone + 'static> KtHashCode for MutableEntry<K, V> {
    /// Java's `Map.Entry.hashCode()`: its key's hash XOR its value's.
    fn kt_hash_code(&self) -> i32 {
        self.key().kt_hash_code() ^ self.value().kt_hash_code()
    }
}

impl<K: KtToString + Clone + 'static, V: KtToString + Clone + 'static> KtToString for MutableEntry<K, V> {
    fn kt_write(&self, out: &mut String) {
        self.key().kt_write(out);
        out.push('=');
        self.value().kt_write(out);
    }
}

impl<K: fmt::Debug + Clone + 'static, V: fmt::Debug + Clone + 'static> fmt::Debug for MutableEntry<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}={:?}", self.key(), self.value())
    }
}

impl<K: KtToString + Clone + 'static, V: KtToString + Clone + 'static> fmt::Display for MutableEntry<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.kt_to_string())
    }
}

#[cfg(test)]
mod entry_tests {
    use super::*;

    #[test]
    fn set_value_writes_through_to_the_map() {
        let m: MutableMap<String, i32> = [("a".to_string(), 1), ("b".to_string(), 2)].into_iter().collect();
        for e in m.entry_list() {
            e.set_value(e.value() * 10);
        }
        assert_eq!(m.get("a".into()), Some(10));
        let first = m.entries().to_set().as_slice()[0].clone();
        assert_eq!(first.set_value(7), 10);
        assert_eq!(m.get("a".into()), Some(7));
        m.put("a".into(), 8);
        assert_eq!(first.value(), 8);
        assert_eq!(first.kt_to_string(), "a=8");
        m.remove("a".into());
        assert_eq!(first.value(), 8);
        assert!(m.entries().to_set().as_slice().iter().any(|e| e.to_pair() == ("b".to_string(), 20)));
    }
}
