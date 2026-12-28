//! Retained values (Compose's runtime-retain): [`retain`] keeps a value as `remember` does while its call is in the
//! composition, and also while the content that called it is away, if the [`RetainedValuesStore`] it was retained
//! in is retaining exited values then — given back as it was (not saved and restored) when that content composes
//! again. Where nothing installed one, the store is the [`ForgetfulRetainedValuesStore`] and `retain` is a
//! `remember` whose value is told [`RetainObserver`]'s callbacks. A [`ManagedRetainedValuesStore`] installed with
//! [`LocalRetainedValuesStoreProvider`] retains what its content retained when the provider leaves, until the
//! content comes back (what it doesn't retain again then is retired) or the store is disposed of; a
//! [`RetainedValuesStoreRegistry`] keeps one per key for content that comes and goes (pages, tabs).
//!
//! As in Compose, a value's place is its call's composite key (the key of where it is called, the same for two
//! `retain`s in one function: two values of a type at one place come back in the order they were called), its type
//! and its keys.

use crate::composer::{Composer, RememberObserver};
use crate::context::{CancellationHandle, Recomposer};
use crate::kompozable;
use crate::local::{KompozitionLocal, provide_here};
use crate::remember::{group, remember_observer_keyed};
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

/// What a value [`retain`]ed is told of its life (Compose's RetainObserver): retained when it is made, it enters and
/// exits the composition (perhaps several times: exited, it can be kept by a store while its content is away), and
/// is retired when no store keeps it any more — or, made by a composition that never applied, unused instead.
///
/// [`on_retained`](Self::on_retained) and [`on_entered_composition`](Self::on_entered_composition) are told in the
/// order the values were composed in, [`on_exited_composition`](Self::on_exited_composition) in the reverse (as
/// `RememberObserver`'s `on_remembered` and `on_forgotten`, among them); [`on_retired`](Self::on_retired) in no
/// particular order, perhaps much later than it exited. A value given to [`retain_observer`] is told these instead
/// of `RememberObserver`'s.
pub trait RetainObserver: crate::kt::KtClassOf {
    /// Made by the calculation of a `retain` whose composition applied (right before
    /// [`on_entered_composition`](Self::on_entered_composition)).
    fn on_retained(&self);
    /// The composition uses it: after [`on_retained`](Self::on_retained), or after
    /// [`on_exited_composition`](Self::on_exited_composition) when its content came back.
    fn on_entered_composition(&self);
    /// The composition no longer uses it; it is kept until [`on_retired`](Self::on_retired) or
    /// [`on_entered_composition`](Self::on_entered_composition).
    fn on_exited_composition(&self);
    /// No store keeps it any more (it exited while its store wasn't retaining, its content didn't come back, or its
    /// store was disposed of): what it holds can be released.
    fn on_retired(&self);
    /// Made by the calculation of a `retain` whose composition never applied (Compose's `onAbandoned`): told this
    /// and never [`on_retained`](Self::on_retained).
    fn on_unused(&self);
}

/// A value as a [`RetainedValuesStore`] keeps it: the value, and its [`RetainObserver`] if it is one (a value of
/// [`retain_observer`]).
#[derive(Clone)]
pub struct RetainedValue {
    value: Rc<dyn Any>,
    observer: Option<Rc<dyn RetainObserver>>,
}

impl RetainedValue {
    /// The value (an `Rc` of what `retain` returns).
    pub fn value(&self) -> &Rc<dyn Any> {
        &self.value
    }

    /// The value as a [`RetainObserver`], if it is one.
    pub fn retain_observer(&self) -> Option<&Rc<dyn RetainObserver>> {
        self.observer.as_ref()
    }

    /// Tells it it is retired, if it is a [`RetainObserver`] (what a store does with a value it doesn't keep).
    pub fn retire(&self) {
        if let Some(observer) = &self.observer {
            observer.on_retired();
        }
    }
}

/// Where a retained value was retained (Compose's RetainKeys): the composite key of its call, its type and its keys.
/// Two are equal when all three are; stores keep values by it.
#[derive(Clone)]
pub struct RetainKey {
    positional: u64,
    type_id: TypeId,
    keys: Option<RetainKeys>,
}

/// A `retain`'s keys, compared as they are (`==`).
#[derive(Clone)]
struct RetainKeys {
    keys: Rc<dyn Any>,
    equals: fn(&dyn Any, &dyn Any) -> bool,
}

impl RetainKey {
    fn new<T: 'static>(positional: u64, keys: Option<RetainKeys>) -> RetainKey {
        RetainKey { positional, type_id: TypeId::of::<T>(), keys }
    }
}

impl PartialEq for RetainKey {
    fn eq(&self, other: &Self) -> bool {
        self.positional == other.positional
            && self.type_id == other.type_id
            && match (&self.keys, &other.keys) {
                (None, None) => true,
                (Some(a), Some(b)) => (a.equals)(&*a.keys, &*b.keys),
                _ => false,
            }
    }
}

impl Eq for RetainKey {}

/// Hashed by its place and type (its keys only compared: equal keys hash alike).
impl Hash for RetainKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.positional.hash(state);
        self.type_id.hash(state);
    }
}

impl std::fmt::Debug for RetainKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RetainKey")
            .field("positional", &self.positional)
            .field("type_id", &self.type_id)
            .field("keyed", &self.keys.is_some())
            .finish()
    }
}

/// Where [`retain`]ed values are kept (Compose's RetainedValuesStore): while a retained value is in the composition
/// the composition holds it; when it exits, the store decides whether, how and how long to keep it.
///
/// The pattern of a retention: the store is told its content is about to exit
/// ([`on_content_exit_composition`](Self::on_content_exit_composition)); the content leaves, and each value its
/// `retain`s returned is offered to [`save_exiting_value`](Self::save_exiting_value); later the store is installed
/// again with its content, whose `retain`s ask for their values back
/// ([`consume_exited_value_or_default`](Self::consume_exited_value_or_default)); at the end of the frame that
/// composed it the store is told it entered ([`on_content_entered_composition`](Self::on_content_entered_composition))
/// and retires what wasn't asked for. A store is installed in one place of one composition hierarchy at a time
/// unless it says otherwise.
pub trait RetainedValuesStore: crate::kt::KtClassOf {
    /// The value kept for `key` taken out of the store, if it keeps one (the last one kept of that key), else
    /// `default_value`. Called while composing.
    fn consume_exited_value_or_default(
        &self,
        key: &RetainKey,
        default_value: Option<RetainedValue>,
    ) -> Option<RetainedValue>;
    /// A retained value exiting the composition: kept to be given back by
    /// [`consume_exited_value_or_default`](Self::consume_exited_value_or_default) (values of one key given back in
    /// the reverse of the order they came in), or retired ([`RetainedValue::retire`]) if the store doesn't keep it.
    fn save_exiting_value(&self, key: RetainKey, value: RetainedValue);
    /// Its content entered the composition (at the end of the frame that composed it after the store was installed):
    /// the values kept and not asked for are retired. Called by [`LocalRetainedValuesStoreProvider`].
    fn on_content_entered_composition(&self);
    /// Its content is about to leave the composition: the store gets ready to keep what exits. Called by
    /// [`LocalRetainedValuesStoreProvider`].
    fn on_content_exit_composition(&self);
}

/// The store that keeps nothing (Compose's ForgetfulRetainedValuesStore): installed, [`retain`] is a `remember`
/// whose value is told [`RetainObserver`]'s callbacks, retired as soon as it exits. It can be installed anywhere,
/// any number of times; the default [`LocalRetainedValuesStore`].
pub struct ForgetfulRetainedValuesStore;

crate::tls::thread_local! {
    static FORGETFUL: Rc<dyn RetainedValuesStore> = Rc::new(ForgetfulRetainedValuesStore);
}

impl ForgetfulRetainedValuesStore {
    /// The one instance (Compose's `object`), as a store.
    pub fn instance() -> Rc<dyn RetainedValuesStore> {
        FORGETFUL.with(Rc::clone)
    }
}

impl RetainedValuesStore for ForgetfulRetainedValuesStore {
    fn consume_exited_value_or_default(
        &self,
        _key: &RetainKey,
        default_value: Option<RetainedValue>,
    ) -> Option<RetainedValue> {
        default_value
    }

    fn save_exiting_value(&self, _key: RetainKey, value: RetainedValue) {
        value.retire();
    }

    fn on_content_entered_composition(&self) {}

    fn on_content_exit_composition(&self) {}
}

/// The store [`retain`] keeps values in (Compose's LocalRetainedValuesStore): the [`ForgetfulRetainedValuesStore`]
/// unless one was installed. Install one with [`LocalRetainedValuesStoreProvider`]; one provided through this local
/// directly isn't told when its content enters and exits. When it changes, the values retained under it are adopted
/// by the new store.
pub static LocalRetainedValuesStore: KompozitionLocal<Rc<dyn RetainedValuesStore>> =
    KompozitionLocal::new_static(ForgetfulRetainedValuesStore::instance);

/// Composes `content` with `store` as the [`LocalRetainedValuesStore`] (Compose's
/// `LocalRetainedValuesStoreProvider`): the values its content retains are kept in `store`, which is told when the
/// content has entered the composition (at the end of the frame) and when it is about to exit (the provider leaving
/// with it), so that it can keep what exits.
#[kompozable(inline)]
pub fn LocalRetainedValuesStoreProvider(store: Rc<dyn RetainedValuesStore>, content: impl FnOnce()) {
    provide_store(store, content);
}

/// [`LocalRetainedValuesStoreProvider`]'s work, in the current group.
#[track_caller]
fn provide_store(store: Rc<dyn RetainedValuesStore>, content: impl FnOnce()) {
    provide_here(vec![LocalRetainedValuesStore.provides(store.clone()).0], content);
    // (after the content: remembered after its values and so forgotten before them, the store told its content is
    // exiting before they exit)
    let recomposer = Composer::require().recomposer.clone();
    let address = Rc::as_ptr(&store) as *const () as usize;
    let indicator = remember_observer_keyed(address, || RetainContentPresenceIndicator {
        store: store.clone(),
        recomposer: RefCell::new(recomposer.clone()),
        did_enter_composition: Rc::new(Cell::new(false)),
        entering: RefCell::new(None),
    });
    // (the composition may be another's than when it was remembered)
    *indicator.recomposer.borrow_mut() = recomposer;
}

/// Tells a provider's store when its content entered and when it is about to exit (Compose's
/// RetainContentPresenceIndicator).
struct RetainContentPresenceIndicator {
    store: Rc<dyn RetainedValuesStore>,
    recomposer: RefCell<Rc<Recomposer>>,
    did_enter_composition: Rc<Cell<bool>>,
    entering: RefCell<Option<CancellationHandle>>,
}

impl RetainContentPresenceIndicator {
    fn set_entering(&self, handle: Option<CancellationHandle>) {
        if let Some(old) = self.entering.replace(handle) {
            old.cancel();
        }
    }
}

impl RememberObserver for RetainContentPresenceIndicator {
    fn on_remembered(&self) {
        let (store, entered) = (self.store.clone(), self.did_enter_composition.clone());
        let handle = self.recomposer.borrow().schedule_frame_end_callback(move || {
            entered.set(true);
            store.on_content_entered_composition();
        });
        self.set_entering(Some(handle));
    }

    fn on_forgotten(&self) {
        self.set_entering(None);
        if self.did_enter_composition.replace(false) {
            self.store.on_content_exit_composition();
        }
    }

    fn on_abandoned(&self) {
        self.set_entering(None);
    }
}

/// What a `retain` call remembers (Compose's RetainedValueHolder): its value, the store it is retained in, and
/// whether it was just made.
struct RetainedValueHolder {
    key: RetainKey,
    value: RetainedValue,
    owner: RefCell<Rc<dyn RetainedValuesStore>>,
    is_newly_retained: Cell<bool>,
}

impl RememberObserver for RetainedValueHolder {
    fn on_remembered(&self) {
        if let Some(observer) = &self.value.observer {
            if self.is_newly_retained.replace(false) {
                observer.on_retained();
            }
            observer.on_entered_composition();
        }
    }

    fn on_forgotten(&self) {
        if let Some(observer) = &self.value.observer {
            observer.on_exited_composition();
        }
        let owner = self.owner.borrow().clone();
        owner.save_exiting_value(self.key.clone(), self.value.clone());
    }

    fn on_abandoned(&self) {
        if let Some(observer) = &self.value.observer {
            observer.on_unused();
        }
    }
}

fn same_store(a: &Rc<dyn RetainedValuesStore>, b: &Rc<dyn RetainedValuesStore>) -> bool {
    std::ptr::addr_eq(Rc::as_ptr(a), Rc::as_ptr(b))
}

/// Stores are the same by instance (what providing [`LocalRetainedValuesStore`] compares).
impl PartialEq for dyn RetainedValuesStore {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::addr_eq(self, other)
    }
}

/// The value retained at this call: the one its store kept for `key` (its content back), else `calculation`'s.
#[track_caller]
fn retain_impl(key: RetainKey, calculation: impl FnOnce() -> RetainedValue) -> RetainedValue {
    let store = LocalRetainedValuesStore.current();
    let holder = remember_observer_keyed(key.clone(), || match store.consume_exited_value_or_default(&key, None) {
        Some(value) => RetainedValueHolder {
            key: key.clone(),
            value,
            owner: RefCell::new(store.clone()),
            is_newly_retained: Cell::new(false),
        },
        None => RetainedValueHolder {
            key: key.clone(),
            value: calculation(),
            owner: RefCell::new(store.clone()),
            is_newly_retained: Cell::new(true),
        },
    });
    if !same_store(&holder.owner.borrow(), &store) {
        let holder = holder.clone();
        Composer::require().side_effect(Box::new(move || *holder.owner.borrow_mut() = store));
    }
    holder.value.clone()
}

fn keys_of<K: PartialEq + 'static>(keys: K) -> RetainKeys {
    fn equals<K: PartialEq + 'static>(a: &dyn Any, b: &dyn Any) -> bool {
        matches!((a.downcast_ref::<K>(), b.downcast_ref::<K>()), (Some(a), Some(b)) if a == b)
    }
    RetainKeys { keys: Rc::new(keys), equals: equals::<K> }
}

fn plain<T: 'static>(value: T) -> RetainedValue {
    RetainedValue { value: Rc::new(value), observer: None }
}

fn observed<T: RetainObserver + 'static>(value: T) -> RetainedValue {
    let value = Rc::new(value);
    RetainedValue { value: value.clone(), observer: Some(value) }
}

fn value_of<T: Clone + 'static>(value: RetainedValue) -> T {
    value.value.downcast_ref::<T>().expect("kompoz: a retained value of another type at its key").clone()
}

fn observer_of<T: RetainObserver + 'static>(value: RetainedValue) -> Rc<T> {
    value.value.downcast::<T>().unwrap_or_else(|_| panic!("kompoz: a retained value of another type at its key"))
}

/// The key's type of a [`retain_observer`]'s `T` (apart from a plain `retain` of the same `T`).
struct Observed<T>(std::marker::PhantomData<T>);

/// `retain { … }` (Compose's): `remember` whose value is also kept while its content is away, if its
/// [`RetainedValuesStore`] retains exited values then, and given back (the same value, not saved and restored) when
/// the content comes back. A value that wants [`RetainObserver`]'s callbacks goes through [`retain_observer`].
#[track_caller]
pub fn retain<T: Clone + 'static>(calculation: impl FnOnce() -> T) -> T {
    let key = RetainKey::new::<T>(Composer::require().key_below(None), None);
    value_of(retain_impl(key, || plain(calculation())))
}

/// `retain(keys) { … }` (Compose's): made again (the old value exiting) when `keys` change (several: a tuple);
/// given back only to a call with equal keys.
///
/// Kotlin: `retain(vararg keys: Any?, calculation: () -> T)`
#[track_caller]
pub fn retain_keyed<K: PartialEq + 'static, T: Clone + 'static>(keys: K, calculation: impl FnOnce() -> T) -> T {
    let key = RetainKey::new::<T>(Composer::require().key_below(None), Some(keys_of(keys)));
    value_of(retain_impl(key, || plain(calculation())))
}

/// `retain { … }` of a [`RetainObserver`] (Compose's `retain` of a value implementing it): told when it is
/// retained, enters and exits the composition, and is retired or unused.
#[track_caller]
pub fn retain_observer<T: RetainObserver + 'static>(calculation: impl FnOnce() -> T) -> Rc<T> {
    let key = RetainKey::new::<Observed<T>>(Composer::require().key_below(None), None);
    observer_of(retain_impl(key, || observed(calculation())))
}

/// `retain(keys) { … }` of a [`RetainObserver`]: made again (the old one exiting) when `keys` change.
#[track_caller]
pub fn retain_observer_keyed<K: PartialEq + 'static, T: RetainObserver + 'static>(
    keys: K,
    calculation: impl FnOnce() -> T,
) -> Rc<T> {
    let key = RetainKey::new::<Observed<T>>(Composer::require().key_below(None), Some(keys_of(keys)));
    observer_of(retain_impl(key, || observed(calculation())))
}

/// The store to install for custom retention periods (Compose's ManagedRetainedValuesStore): installed with
/// [`LocalRetainedValuesStoreProvider`] (in one place of one composition hierarchy at a time; moved within a frame,
/// or removed and installed again later), it keeps the values its content retained when the provider and its
/// content leave, until they come back — what isn't retained again then is retired — or it is disposed of. It can
/// stop keeping them ([`disable_retaining_exited_values`](Self::disable_retaining_exited_values)).
///
/// One no longer used has to be [disposed of](Self::dispose), its values retired; one made with
/// [`retain_managed_retained_values_store`] is disposed of when it is retired itself.
pub struct ManagedRetainedValuesStore {
    is_enabled: Cell<bool>,
    is_disposed: Cell<bool>,
    is_content_composed: Cell<bool>,
    kept_exited_values: RefCell<HashMap<RetainKey, Vec<RetainedValue>>>,
}

impl Default for ManagedRetainedValuesStore {
    fn default() -> Self {
        Self::new()
    }
}

impl ManagedRetainedValuesStore {
    /// A store retaining exited values (enabled), its content not composed yet.
    ///
    /// Kotlin: `ManagedRetainedValuesStore()`
    pub fn new() -> ManagedRetainedValuesStore {
        ManagedRetainedValuesStore {
            is_enabled: Cell::new(true),
            is_disposed: Cell::new(false),
            is_content_composed: Cell::new(false),
            kept_exited_values: RefCell::new(HashMap::new()),
        }
    }

    /// Whether values exiting the composition now would be kept: retaining is enabled and its content isn't
    /// composed (it is leaving, or away).
    pub fn is_retaining_exited_values(&self) -> bool {
        self.is_enabled.get() && !self.is_content_composed.get()
    }

    /// Keeps the values that exit when its content next leaves (the default).
    ///
    /// # Panics
    /// If it was disposed of.
    pub fn enable_retaining_exited_values(&self) {
        assert!(!self.is_disposed.get(), "Cannot call enableRetainingExitedValues on a disposed store");
        self.is_enabled.set(true);
    }

    /// Keeps no value that exits from now on, as the [`ForgetfulRetainedValuesStore`]; those kept are retired now.
    pub fn disable_retaining_exited_values(&self) {
        self.is_enabled.set(false);
        self.purge_unused_exited_values();
    }

    /// Releases it: its kept values are retired now and it keeps none from now on (as
    /// [`disable_retaining_exited_values`](Self::disable_retaining_exited_values), for good). Installing it then is
    /// harmless: it is a forgetful store. Disposing of it again does nothing.
    pub fn dispose(&self) {
        self.is_disposed.set(true);
        self.disable_retaining_exited_values();
    }

    fn purge_unused_exited_values(&self) {
        let kept = std::mem::take(&mut *self.kept_exited_values.borrow_mut());
        for value in kept.into_values().flatten() {
            value.retire();
        }
    }
}

impl RetainedValuesStore for ManagedRetainedValuesStore {
    fn consume_exited_value_or_default(
        &self,
        key: &RetainKey,
        default_value: Option<RetainedValue>,
    ) -> Option<RetainedValue> {
        let mut kept = self.kept_exited_values.borrow_mut();
        let Some(values) = kept.get_mut(key) else { return default_value };
        let value = values.pop();
        if values.is_empty() {
            kept.remove(key);
        }
        value.or(default_value)
    }

    fn save_exiting_value(&self, key: RetainKey, value: RetainedValue) {
        if self.is_retaining_exited_values() {
            self.kept_exited_values.borrow_mut().entry(key).or_default().push(value);
        } else {
            value.retire();
        }
    }

    fn on_content_entered_composition(&self) {
        if self.is_disposed.get() {
            return;
        }
        assert!(
            !self.is_content_composed.get(),
            "ManagedValuesStore tried to enter composition twice. Did you attempt to install the same store multiple \
             times or into two compositions?"
        );
        self.purge_unused_exited_values();
        self.is_content_composed.set(true);
    }

    fn on_content_exit_composition(&self) {
        if self.is_disposed.get() {
            return;
        }
        assert!(
            self.is_content_composed.get(),
            "ManagedValuesStore tried to leave composition twice. Is the store installed in multiple places?"
        );
        assert!(
            self.kept_exited_values.borrow().is_empty(),
            "Attempted to start retaining exited values with pending exited values"
        );
        self.is_content_composed.set(false);
    }
}

/// Disposes of the store it holds when it is retired or unused.
struct RetainedManagedStore(Rc<ManagedRetainedValuesStore>);

impl RetainObserver for RetainedManagedStore {
    fn on_retained(&self) {}
    fn on_entered_composition(&self) {}
    fn on_exited_composition(&self) {}
    fn on_retired(&self) {
        self.0.dispose();
    }
    fn on_unused(&self) {
        self.0.dispose();
    }
}

/// A [`ManagedRetainedValuesStore`] [`retain`]ed here (Compose's `retainManagedRetainedValuesStore`): kept as long as
/// the store above keeps it, disposed of when retired; install it with [`LocalRetainedValuesStoreProvider`].
#[track_caller]
pub fn retain_managed_retained_values_store() -> Rc<ManagedRetainedValuesStore> {
    retain_observer(|| RetainedManagedStore(Rc::new(ManagedRetainedValuesStore::new()))).0.clone()
}

/// A [`ManagedRetainedValuesStore`] per key, for children that come and go each retaining its own values (Compose's
/// RetainedValuesStoreRegistry: pages of a navigation, tabs, items): each child installed with
/// [`LocalRetainedValuesStoreProvider`](Self::LocalRetainedValuesStoreProvider) under its key gets its values back
/// when it comes back, until its key is [cleared](Self::clear_child) or the registry is disposed of.
///
/// One no longer used has to be [disposed of](Self::dispose); one made with
/// [`retain_retained_values_store_registry`] is disposed of when it is retired itself.
#[derive(Default)]
pub struct RetainedValuesStoreRegistry {
    is_disposed: Cell<bool>,
    child_stores: RefCell<HashMap<String, Rc<ManagedRetainedValuesStore>>>,
}

impl RetainedValuesStoreRegistry {
    /// A registry with no store yet.
    ///
    /// Kotlin: `RetainedValuesStoreRegistry()`
    pub fn new() -> RetainedValuesStoreRegistry {
        RetainedValuesStoreRegistry::default()
    }

    /// Composes `content` with the store of `key` installed (made the first time): it keeps what `content` retained
    /// while it is away. A key is used once at a time under one registry.
    ///
    /// # Panics
    /// If the registry was disposed of.
    #[allow(non_snake_case)]
    #[track_caller]
    pub fn LocalRetainedValuesStoreProvider(&self, key: &str, content: impl FnOnce()) {
        let store = self.get_or_create_retained_values_store_for_child(key);
        group(|| provide_store(store, content));
    }

    fn get_or_create_retained_values_store_for_child(&self, key: &str) -> Rc<dyn RetainedValuesStore> {
        assert!(
            !self.is_disposed.get(),
            "Cannot get a RetainedValuesStore after a RetainedValuesStoreRegistry has been disposed."
        );
        self.child_stores.borrow_mut().entry(key.to_string()).or_default().clone()
    }

    /// Drops the store of `key`, disposed of (its kept values retired; content of that key still composed keeps
    /// nothing when it leaves). The next provider of that key makes a new one.
    pub fn clear_child(&self, key: &str) {
        let store = self.child_stores.borrow_mut().remove(key);
        if let Some(store) = store {
            store.dispose();
        }
    }

    /// Drops the stores of the keys `predicate` takes, as [`clear_child`](Self::clear_child).
    pub fn clear_children(&self, predicate: impl Fn(&str) -> bool) {
        let removed: Vec<Rc<ManagedRetainedValuesStore>> = {
            let mut stores = self.child_stores.borrow_mut();
            let keys: Vec<String> = stores.keys().filter(|k| predicate(k)).cloned().collect();
            keys.iter().filter_map(|k| stores.remove(k)).collect()
        };
        for store in removed {
            store.dispose();
        }
    }

    /// Drops every store, their values retired, and can't be used again. Disposing of it again does nothing.
    pub fn dispose(&self) {
        self.is_disposed.set(true);
        self.clear_children(|_| true);
    }
}

/// Disposes of the registry it holds when it is retired or unused.
struct RetainedRegistry(Rc<RetainedValuesStoreRegistry>);

impl RetainObserver for RetainedRegistry {
    fn on_retained(&self) {}
    fn on_entered_composition(&self) {}
    fn on_exited_composition(&self) {}
    fn on_retired(&self) {
        self.0.dispose();
    }
    fn on_unused(&self) {
        self.0.dispose();
    }
}

/// A [`RetainedValuesStoreRegistry`] [`retain`]ed here (Compose's `retainRetainedValuesStoreRegistry`), disposed of
/// (its stores' values retired) when it is retired.
#[track_caller]
pub fn retain_retained_values_store_registry() -> Rc<RetainedValuesStoreRegistry> {
    retain_observer(|| RetainedRegistry(Rc::new(RetainedValuesStoreRegistry::new()))).0.clone()
}

/// What a [`RetainedEffect`] gives back: what runs when it is retired ([`on_retire`]).
pub struct RetainedEffectResult(Box<dyn FnOnce()>);

impl RetainedEffectResult {
    /// Runs the effect's `on_retire`.
    pub fn retire(self) {
        (self.0)()
    }
}

/// What runs when a [`RetainedEffect`] is retired (Compose's `RetainedEffectScope.onRetire`).
pub fn on_retire(on_retired_effect: impl FnOnce() + 'static) -> RetainedEffectResult {
    RetainedEffectResult(Box::new(on_retired_effect))
}

/// A retained effect's value: runs the effect when retained, its `on_retire` when retired.
struct RetainedEffectImpl {
    effect: RefCell<Option<Box<dyn FnOnce() -> RetainedEffectResult>>>,
    on_retire: RefCell<Option<RetainedEffectResult>>,
}

impl RetainObserver for RetainedEffectImpl {
    fn on_retained(&self) {
        let effect = self.effect.borrow_mut().take();
        if let Some(effect) = effect {
            let result = effect();
            *self.on_retire.borrow_mut() = Some(result);
        }
    }
    fn on_entered_composition(&self) {}
    fn on_exited_composition(&self) {}
    fn on_retired(&self) {
        let result = self.on_retire.borrow_mut().take();
        if let Some(result) = result {
            result.retire();
        }
    }
    fn on_unused(&self) {}
}

/// Runs `effect` when it is retained — entering the composition first, or when `keys` change (several: a tuple) —
/// and the [`on_retire`] it returns when it is retired, not when its content only leaves while its store retains
/// it (Compose's `RetainedEffect`: a `DisposableEffect` living as long as a retained value).
#[kompozable(inline)]
pub fn RetainedEffect<K: PartialEq + 'static>(keys: K, effect: impl FnOnce() -> RetainedEffectResult + 'static) {
    retain_observer_keyed(keys, || RetainedEffectImpl {
        effect: RefCell::new(Some(Box::new(effect))),
        on_retire: RefCell::new(None),
    });
}
