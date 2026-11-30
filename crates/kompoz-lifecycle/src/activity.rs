//! (stage 15 closing) androidx.activity's `ComponentActivity` and activity-compose's `LocalActivity`: an activity is
//! a lifecycle owner, a ViewModel store owner and a saved state registry owner, and the window it shows.
//!
//! KompozR's app is one activity on every platform: the host's ([`LocalActivity`]: its owners the host's — the ones
//! [`LocalLifecycleOwner`](crate::LocalLifecycleOwner) and the others give at the root —, its window the host's
//! window), Android's `KompozActivity` on Android, the app's window elsewhere (Compose for desktop has no activity:
//! KompozR's makes the Android samples that read one run everywhere). A Kotlin class deriving from it (`class
//! MyActivity : ComponentActivity()`) is a [`ComponentActivity`] of owners of its own, made as Android makes an
//! activity's — created and restored at once (KompozR has no `onCreate`: its saved state registry is restored, with
//! nothing, as it is made) —, of no window. Kotlin's `Activity` is this class (KompozR's activities are all component
//! activities).

use std::cell::Cell;
use std::rc::{Rc, Weak};

use kompoz_runtime::{KompozitionLocal, SnapshotMutationPolicy};

use crate::{
    Lifecycle, LifecycleOwner, LifecycleRegistry, SavedState, SavedStateHandleSupport, SavedStateRegistry,
    SavedStateRegistryController, SavedStateRegistryOwner, ViewModelStore, ViewModelStoreOwner,
};

/// What an activity is made of: its lifecycle, its ViewModels, its saved state.
pub trait ActivityOwners: LifecycleOwner + ViewModelStoreOwner + SavedStateRegistryOwner {}

impl<T: LifecycleOwner + ViewModelStoreOwner + SavedStateRegistryOwner + ?Sized> ActivityOwners for T {}

/// An activity (androidx.activity's `ComponentActivity`, Kotlin's `Activity` too): the owners of a screen's lifecycle,
/// ViewModels and saved state, and the window it shows. Implemented through its base part
/// ([`ComponentActivityImpl`]), which a class deriving from it holds; its owners' traits are implemented for every
/// activity through that part.
///
/// Kotlin: `open class ComponentActivity`
pub trait ComponentActivity: ActivityOwners + 'static {
    /// Its base class's part.
    fn component_activity_impl(&self) -> &ComponentActivityImpl;
}

impl<T: ComponentActivity> LifecycleOwner for T {
    fn lifecycle(&self) -> Lifecycle {
        self.component_activity_impl().owners().lifecycle()
    }
}

impl<T: ComponentActivity> ViewModelStoreOwner for T {
    fn view_model_store(&self) -> ViewModelStore {
        self.component_activity_impl().owners().view_model_store()
    }
}

impl<T: ComponentActivity> SavedStateRegistryOwner for T {
    fn saved_state_registry(&self) -> SavedStateRegistry {
        self.component_activity_impl().owners().saved_state_registry()
    }
}

/// Activities are the same when they are the same object (Kotlin's identity).
impl PartialEq for dyn ComponentActivity {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::addr_eq(self, other)
    }
}

/// A [`ComponentActivity`]'s base part: its owners (its own, or another's it is the activity of: the host's) and its
/// window's size.
pub struct ComponentActivityImpl {
    owners: Box<dyn Fn() -> Rc<dyn ActivityOwners>>,
    /// Its window's size, px: none for an activity showing nothing.
    window_size: Cell<(i32, i32)>,
}

impl ComponentActivityImpl {
    /// The part of an activity of its own owners (Android's `ComponentActivity()`): a lifecycle in `INITIALIZED`, an
    /// empty ViewModel store, a saved state registry attached and restored with nothing, handles enabled; no window.
    pub fn new() -> ComponentActivityImpl {
        let own = OwnOwners::new(None);
        ComponentActivityImpl {
            owners: Box::new(move || own.clone() as Rc<dyn ActivityOwners>),
            window_size: Cell::new((0, 0)),
        }
    }

    /// The part of the activity whose owners `owners` gives (the host's: the ones it holds now, made again when its
    /// state is restored).
    pub fn of(owners: impl Fn() -> Rc<dyn ActivityOwners> + 'static) -> ComponentActivityImpl {
        ComponentActivityImpl { owners: Box::new(owners), window_size: Cell::new((0, 0)) }
    }

    /// Its owners now.
    pub fn owners(&self) -> Rc<dyn ActivityOwners> {
        (self.owners)()
    }

    /// Its window's size, px (what androidx.window's `computeCurrentWindowMetrics(activity).bounds` is): 0 by 0 for
    /// one of no window.
    pub fn window_size(&self) -> (i32, i32) {
        self.window_size.get()
    }

    /// Its window's size as it changes (the host's).
    pub fn set_window_size(&self, width: i32, height: i32) {
        self.window_size.set((width.max(0), height.max(0)));
    }

    /// What its saved state registry saves now (Android's `onSaveInstanceState`'s bundle): its providers' states.
    pub fn save_state(&self) -> SavedState {
        let saved = SavedState::new();
        let registry = self.owners().saved_state_registry();
        registry.perform_save(&saved);
        saved
    }
}

impl Default for ComponentActivityImpl {
    fn default() -> Self {
        ComponentActivityImpl::new()
    }
}

/// An activity's own owners.
struct OwnOwners {
    registry: LifecycleRegistry,
    view_model_store: ViewModelStore,
    controller: SavedStateRegistryController,
}

impl OwnOwners {
    fn new(saved: Option<&SavedState>) -> Rc<OwnOwners> {
        let owners = Rc::new_cyclic(|me: &Weak<OwnOwners>| OwnOwners {
            registry: LifecycleRegistry::new(me.clone()),
            view_model_store: ViewModelStore::new(),
            controller: SavedStateRegistryController::create(me.clone()),
        });
        owners.controller.perform_attach();
        owners.controller.perform_restore(saved);
        owners.enable_saved_state_handles();
        owners
    }
}

impl LifecycleOwner for OwnOwners {
    fn lifecycle(&self) -> Lifecycle {
        self.registry.lifecycle()
    }
}

impl ViewModelStoreOwner for OwnOwners {
    fn view_model_store(&self) -> ViewModelStore {
        self.view_model_store.clone()
    }
}

impl SavedStateRegistryOwner for OwnOwners {
    fn saved_state_registry(&self) -> SavedStateRegistry {
        self.controller.saved_state_registry()
    }
}

fn same_activity(a: &Option<Rc<dyn ComponentActivity>>, b: &Option<Rc<dyn ComponentActivity>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Rc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

/// The activity the composition is shown in (activity-compose's `LocalActivity`): the host's (see the module's doc);
/// none outside a host.
pub static LocalActivity: KompozitionLocal<Option<Rc<dyn ComponentActivity>>> =
    KompozitionLocal::with_policy(SnapshotMutationPolicy::new(same_activity), || None);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LifecycleState, SavedStateRegistryOwnerExtensions};
    use kompoz_runtime::kt::KtDelegate;

    struct MyActivity {
        base: ComponentActivityImpl,
    }

    impl ComponentActivity for MyActivity {
        fn component_activity_impl(&self) -> &ComponentActivityImpl {
            &self.base
        }
    }

    #[test]
    fn an_activity_owns_its_lifecycle_and_saved_state() {
        let a = MyActivity { base: ComponentActivityImpl::new() };
        assert_eq!(a.lifecycle().current_state(), LifecycleState::Initialized);
        let user = a.saved("MyActivity.user", || 123_i32);
        assert_eq!(user.get_value(), 123);
        let saved = a.component_activity_impl().save_state();
        // (its registry's components under Compose's key, the delegate's among them)
        let components =
            saved.read(|r| r.get_saved_state_or_null("androidx.lifecycle.BundlableSavedStateRegistry.key"));
        assert!(components.expect("its components").read(|r| r.contains("MyActivity.user")));
        assert_eq!(a.component_activity_impl().window_size(), (0, 0));
    }
}
