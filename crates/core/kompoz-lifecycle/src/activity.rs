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
//! activities); (stage 20) its constants, the result codes (`Activity.RESULT_OK`), are [`Activity`]'s.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use kompoz_runtime::{KompozitionLocal, MutableState, SnapshotMutationPolicy, kompozable, mutable_state_of};

use crate::picture_in_picture::{
    ActivityInfo, ActivityWindow, PictureInPictureModeChangedInfo, PictureInPictureParams,
    TopResumedActivityChangedInfo,
};

use crate::{
    Lifecycle, LifecycleOwner, LifecycleRegistry, SavedState, SavedStateHandleSupport, SavedStateRegistry,
    SavedStateRegistryController, SavedStateRegistryOwner, ViewModelStore, ViewModelStoreOwner,
};

/// (stage 20) Android's `android.app.Activity`'s constants: the result codes an activity or an ordered broadcast's
/// receiver gives back (`resultCode = Activity.RESULT_OK`, kompoz-broadcast's). The activity itself is a
/// [`ComponentActivity`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Activity;

impl Activity {
    /// The operation was cancelled (0).
    pub const RESULT_CANCELED: i32 = 0;
    /// The operation succeeded (-1).
    pub const RESULT_OK: i32 = -1;
    /// The first of the app's own result codes (1).
    pub const RESULT_FIRST_USER: i32 = 1;
}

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

    /// Enters picture-in-picture with `params` (Android's `enterPictureInPictureMode`): whether the system did
    /// (false where there is none: an activity of no window, an app without the kompoz-pip library, a platform
    /// without it, a manifest without `supportsPictureInPicture`). The activity's own parameters are these from now on.
    fn enter_picture_in_picture_mode(&self, params: &PictureInPictureParams) -> bool {
        let base = self.component_activity_impl();
        base.params.borrow_mut().copy_only_set(params);
        let all = base.params.borrow().clone();
        base.window().is_some_and(|w| w.enter_picture_in_picture_mode(&all))
    }

    /// The parameters picture-in-picture is entered with — by itself too, where they say so — and shown with in it,
    /// over the ones before (what `params` sets: Android's `setPictureInPictureParams`).
    fn set_picture_in_picture_params(&self, params: &PictureInPictureParams) {
        let base = self.component_activity_impl();
        base.params.borrow_mut().copy_only_set(params);
        let all = base.params.borrow().clone();
        if let Some(w) = base.window() {
            w.set_picture_in_picture_params(&all);
        }
    }

    /// Whether the activity is in picture-in-picture now (Android's `isInPictureInPictureMode`): a state, its
    /// reader recomposed as it changes.
    fn is_in_picture_in_picture_mode(&self) -> bool {
        self.component_activity_impl().in_picture_in_picture.get()
    }

    /// Calls `listener` as the activity enters and leaves picture-in-picture (androidx's
    /// `OnPictureInPictureModeChangedProvider`).
    fn add_on_picture_in_picture_mode_changed_listener(&self, listener: Rc<dyn Fn(PictureInPictureModeChangedInfo)>) {
        self.component_activity_impl().pip_listeners.borrow_mut().push(listener);
    }

    /// Takes `listener` back (the same `Rc` as was added).
    fn remove_on_picture_in_picture_mode_changed_listener(
        &self,
        listener: &Rc<dyn Fn(PictureInPictureModeChangedInfo)>,
    ) {
        self.component_activity_impl().pip_listeners.borrow_mut().retain(|l| !Rc::ptr_eq(l, listener));
    }

    /// Whether the activity is the one the user interacts with (Android's `onTopResumedActivityChanged`): a state,
    /// its reader recomposed as it changes. False comes as the swipe to the recents screen starts, before the
    /// activity is paused; in [multi-window mode](ComponentActivity::is_in_multi_window_mode) also while another
    /// window has the focus, this one still seen. Off Android always true.
    fn is_top_resumed_activity(&self) -> bool {
        self.component_activity_impl().top_resumed.get()
    }

    /// Whether the activity's window is in multi-window mode: split screen, a free-form window, picture-in-picture
    /// (Android's `isInMultiWindowMode`): a state, its reader recomposed as it changes. Off Android always false.
    fn is_in_multi_window_mode(&self) -> bool {
        self.component_activity_impl().in_multi_window.get()
    }

    /// Calls `listener` as the activity becomes the one the user interacts with and as it no longer is, at once (not
    /// with the next frame).
    fn add_on_top_resumed_activity_changed_listener(&self, listener: Consumer<TopResumedActivityChangedInfo>) {
        self.component_activity_impl().top_resumed_listeners.borrow_mut().push(listener);
    }

    /// Takes `listener` back (the same `Rc` as was added).
    fn remove_on_top_resumed_activity_changed_listener(&self, listener: &Consumer<TopResumedActivityChangedInfo>) {
        self.component_activity_impl().top_resumed_listeners.borrow_mut().retain(|l| !Rc::ptr_eq(l, listener));
    }

    /// Whether the system may keep a picture of the activity for the recents screen (Android 13's
    /// `setRecentsScreenshotEnabled`; nothing before it and off Android).
    fn set_recents_screenshot_enabled(&self, enabled: bool) {
        if let Some(w) = self.component_activity_impl().window() {
            w.set_recents_screenshot_enabled(enabled);
        }
    }

    /// How many actions the picture-in-picture window shows (Android's `getMaxNumPictureInPictureActions`; 0 where
    /// there is none).
    fn max_num_picture_in_picture_actions(&self) -> i32 {
        self.component_activity_impl().window().map_or(0, |w| w.max_num_picture_in_picture_actions())
    }

    /// The orientation the activity asks for (Android's `getRequestedOrientation`: an [`ActivityInfo`]
    /// `SCREEN_ORIENTATION_*`; unspecified where there is no window to turn).
    fn requested_orientation(&self) -> i32 {
        self.component_activity_impl()
            .window()
            .map_or(ActivityInfo::SCREEN_ORIENTATION_UNSPECIFIED, |w| w.requested_orientation())
    }

    /// The orientation the activity asks for from now on (Android's `setRequestedOrientation`); kompoz-ui's
    /// `Modifier.screen_orientation` asks for its own over it while it is laid out.
    fn set_requested_orientation(&self, requested_orientation: i32) {
        if let Some(w) = self.component_activity_impl().window() {
            w.set_requested_orientation(requested_orientation);
        }
    }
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
    /// What its window does for it (the host's; none: an activity of no window).
    window: RefCell<Option<Rc<dyn ActivityWindow>>>,
    /// Its picture-in-picture parameters, as set so far.
    params: RefCell<PictureInPictureParams>,
    /// Whether it is in picture-in-picture, and who is told as that changes.
    in_picture_in_picture: MutableState<bool>,
    pip_listeners: RefCell<Vec<Rc<dyn Fn(PictureInPictureModeChangedInfo)>>>,
    /// Whether it is the top resumed activity and in multi-window mode, and who is told as the first changes.
    top_resumed: MutableState<bool>,
    in_multi_window: MutableState<bool>,
    top_resumed_listeners: RefCell<Vec<Rc<dyn Fn(TopResumedActivityChangedInfo)>>>,
}

impl ComponentActivityImpl {
    /// The part of an activity of its own owners (Android's `ComponentActivity()`): a lifecycle in `INITIALIZED`, an
    /// empty ViewModel store, a saved state registry attached and restored with nothing, handles enabled; no window.
    pub fn new() -> ComponentActivityImpl {
        let own = OwnOwners::new(None);
        ComponentActivityImpl::with_owners(Box::new(move || own.clone() as Rc<dyn ActivityOwners>))
    }

    fn with_owners(owners: Box<dyn Fn() -> Rc<dyn ActivityOwners>>) -> ComponentActivityImpl {
        ComponentActivityImpl {
            owners,
            window_size: Cell::new((0, 0)),
            window: RefCell::new(None),
            params: RefCell::new(PictureInPictureParams::default()),
            in_picture_in_picture: mutable_state_of(false),
            pip_listeners: RefCell::new(Vec::new()),
            top_resumed: mutable_state_of(true),
            in_multi_window: mutable_state_of(false),
            top_resumed_listeners: RefCell::new(Vec::new()),
        }
    }

    /// The part of the activity whose owners `owners` gives (the host's: the ones it holds now, made again when its
    /// state is restored).
    pub fn of(owners: impl Fn() -> Rc<dyn ActivityOwners> + 'static) -> ComponentActivityImpl {
        ComponentActivityImpl::with_owners(Box::new(owners))
    }

    /// What its window does for it (the host's, over its platform).
    pub fn set_window(&self, window: Option<Rc<dyn ActivityWindow>>) {
        *self.window.borrow_mut() = window;
    }

    /// Its window's side, if it has one.
    pub fn window(&self) -> Option<Rc<dyn ActivityWindow>> {
        self.window.borrow().clone()
    }

    /// Its picture-in-picture parameters as set so far (what its window is given).
    pub fn picture_in_picture_params(&self) -> PictureInPictureParams {
        self.params.borrow().clone()
    }

    /// It entered or left picture-in-picture (the platform's `onPictureInPictureModeChanged`): its state set, its
    /// listeners told.
    pub fn dispatch_picture_in_picture_mode_changed(&self, in_picture_in_picture: bool) {
        if self.in_picture_in_picture.peek() == in_picture_in_picture {
            return;
        }
        self.in_picture_in_picture.set(in_picture_in_picture);
        let listeners = self.pip_listeners.borrow().clone();
        for l in listeners {
            l(PictureInPictureModeChangedInfo::new(in_picture_in_picture));
        }
    }

    /// It became the top resumed activity or no longer is, or its window entered or left multi-window mode (the
    /// platform's): its states set, its listeners told of the first.
    pub fn dispatch_top_resumed_activity_changed(&self, is_top_resumed: bool, is_in_multi_window_mode: bool) {
        if self.in_multi_window.peek() != is_in_multi_window_mode {
            self.in_multi_window.set(is_in_multi_window_mode);
        }
        if self.top_resumed.peek() == is_top_resumed {
            return;
        }
        self.top_resumed.set(is_top_resumed);
        let listeners = self.top_resumed_listeners.borrow().clone();
        for l in listeners {
            l(TopResumedActivityChangedInfo::new(is_top_resumed, is_in_multi_window_mode));
        }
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

/// Whether the activity the composition is shown in is in picture-in-picture (Android's Compose guidance's
/// `rememberIsInPipMode`): read by the UI to show the content alone there (a player's controls hidden), the
/// reader recomposed as it enters and leaves (Android's, and a desktop's or the web's window in it). False outside an
/// activity.
#[kompozable]
pub fn remember_is_in_pip_mode() -> bool {
    LocalActivity.current().is_some_and(|a| a.is_in_picture_in_picture_mode())
}

/// A listener an activity keeps (androidx.core.util's `Consumer`), as
/// [`add_on_top_resumed_activity_changed_listener`](ComponentActivity::add_on_top_resumed_activity_changed_listener)
/// takes it: kept by the app to take it back with.
pub type Consumer<T> = Rc<dyn Fn(T)>;

/// A [`Consumer`] of `accept`.
///
/// Kotlin: `Consumer { value: T -> }`
pub fn Consumer<T: 'static>(accept: impl Fn(T) + 'static) -> Consumer<T> {
    Rc::new(accept)
}

/// Whether the activity the composition is shown in is the one the user interacts with
/// ([`ComponentActivity::is_top_resumed_activity`]): read by the UI to cover what the recents screen shouldn't show
/// as the swipe to it starts. True outside an activity and off Android.
#[kompozable]
pub fn remember_is_top_resumed_activity() -> bool {
    LocalActivity.current().is_none_or(|a| a.is_top_resumed_activity())
}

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
    fn listeners_are_told_as_the_top_resumed_activity_changes() {
        let a = MyActivity { base: ComponentActivityImpl::new() };
        assert!(a.is_top_resumed_activity() && !a.is_in_multi_window_mode());
        let told = Rc::new(RefCell::new(Vec::new()));
        let t = told.clone();
        let listener: Rc<dyn Fn(TopResumedActivityChangedInfo)> =
            Rc::new(move |i| t.borrow_mut().push((i.is_top_resumed(), i.is_in_multi_window_mode())));
        a.add_on_top_resumed_activity_changed_listener(listener.clone());
        a.base.dispatch_top_resumed_activity_changed(false, false);
        a.base.dispatch_top_resumed_activity_changed(false, true); // (multi-window alone: no change of the first)
        assert!(!a.is_top_resumed_activity() && a.is_in_multi_window_mode());
        a.base.dispatch_top_resumed_activity_changed(true, true);
        a.remove_on_top_resumed_activity_changed_listener(&listener);
        a.base.dispatch_top_resumed_activity_changed(false, true);
        assert_eq!(*told.borrow(), [(false, false), (true, true)]);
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
