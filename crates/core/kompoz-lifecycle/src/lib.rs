//! KompozR's lifecycles, as androidx.lifecycle 2.11's (Compose Multiplatform's desktop artifacts):
//!
//! - lifecycle-common — [`Lifecycle`] with its [`LifecycleState`]s (Kotlin's `Lifecycle.State`) and
//!   [`LifecycleEvent`]s (`Lifecycle.Event`), its observers ([`LifecycleObserver`], [`LifecycleEventObserver`] — a
//!   closure `|source, event| …` —, [`DefaultLifecycleObserver`]), [`LifecycleOwner`], the lifecycle's flows
//!   (`current_state_flow`, `event_flow`) and coroutine scope (`coroutine_scope`, an owner's `lifecycle_scope`);
//! - lifecycle-runtime — [`LifecycleRegistry`] (a lifecycle its owner moves), `repeat_on_lifecycle`,
//!   `with_state_at_least` / `with_created` / `with_started` / `with_resumed`, a flow's `flow_with_lifecycle`;
//! - lifecycle-runtime-compose (androidx.lifecycle.compose) — [`LocalLifecycleOwner`], [`LifecycleEventEffect`],
//!   [`LifecycleStartEffect`], [`LifecycleResumeEffect`], `collect_as_state_with_lifecycle`,
//!   `current_state_as_state`, [`drop_unless_started`] / [`drop_unless_resumed`], [`remember_lifecycle_owner`];
//! - savedstate 1.4 (androidx.savedstate, savedstate-compose) — [`SavedState`] ([`saved_state`], read and written
//!   through a [`SavedStateReader`] / [`SavedStateWriter`]), [`SavedStateRegistry`], [`SavedStateRegistryOwner`],
//!   [`SavedStateRegistryController`], [`LocalSavedStateRegistryOwner`], and its serialization over
//!   [`Saveable`](kompoz_runtime::Saveable) ([`encode_to_saved_state`], [`decode_from_saved_state`], `saved { }`);
//! - lifecycle-viewmodel, lifecycle-viewmodel-savedstate, lifecycle-viewmodel-compose — [`ViewModel`],
//!   [`ViewModelStore`], [`ViewModelStoreOwner`], [`ViewModelProvider`] and its factories, [`CreationExtras`],
//!   [`SavedStateHandle`], [`LocalViewModelStoreOwner`], [`view_model`] (Kotlin's `viewModel`),
//!   [`remember_view_model_store_owner`];
//! - androidx.activity's `ComponentActivity` ([`ComponentActivity`], [`LocalActivity`]) with Android's activity's
//!   picture-in-picture ([`PictureInPictureParams`], [`remember_is_in_pip_mode`]) and requested orientation
//!   ([`ActivityInfo`]).
//!
//! The host (kompoz-ui's) is the app's lifecycle owner, provided as [`LocalLifecycleOwner`]: resumed while its
//! window has the focus, started while it is shown without it, created while it is hidden or minimized, destroyed
//! as it goes (what the platform tells it). It is the app's saved state registry owner and ViewModel store owner too
//! ([`LocalSavedStateRegistryOwner`], [`LocalViewModelStoreOwner`]; Compose Multiplatform's
//! `DefaultArchitectureComponentsOwner`, its navigation event dispatcher owner as well): its ViewModels are cleared
//! as it is destroyed, their handles written out with its state. A navigation entry (kompoz-navigation's,
//! kompoz-navigation3's) is these owners for its content.
//!
//! ```no_run
//! # use kompoz_lifecycle::*;
//! # use kompoz_coroutines::StateFlow;
//! # use kompoz_runtime::kompozable;
//! #[kompozable]
//! fn Unread(count: StateFlow<i32>, shown: impl Fn() + 'static) {
//!     LifecycleEventEffect(LifecycleEvent::OnResume, on_event = shown);
//!     let unread = count.collect_as_state_with_lifecycle(); // not collected in the background
//!     # let _ = unread;
//! }
//! ```

#![allow(non_snake_case, non_upper_case_globals)]

// (stage 15 closing: androidx.activity's ComponentActivity, activity-compose's LocalActivity)
mod activity;
mod compose;
mod lifecycle;
mod pausing;
// (stage 17 A1: Android's picture-in-picture, the activity's requested orientation)
mod picture_in_picture;
mod registry;
mod repeat;
// (stage 13 WP1: androidx.savedstate 1.4, lifecycle-viewmodel 2.11)
mod saved_state;
mod viewmodel;

pub use activity::{
    Activity, ActivityOwners, ComponentActivity, ComponentActivityImpl, Consumer, LocalActivity,
    remember_is_in_pip_mode, remember_is_top_resumed_activity,
};
pub use compose::{
    FlowLifecycleExtensions, LifecycleEventEffect, LifecyclePauseOrDisposeEffectResult, LifecycleResumeEffect,
    LifecycleResumePauseEffectScope, LifecycleStartEffect, LifecycleStartStopEffectScope,
    LifecycleStopOrDisposeEffectResult, LocalLifecycleOwner, StateFlowLifecycleExtensions, drop_unless_resumed,
    drop_unless_started, remember_lifecycle_owner,
};
pub use lifecycle::{
    DefaultLifecycleObserver, Lifecycle, LifecycleCoroutineScope, LifecycleEvent, LifecycleEventObserver,
    LifecycleImpl, LifecycleObserver, LifecycleOwner, LifecycleOwnerExtensions, LifecycleState,
};
pub use picture_in_picture::{
    ActivityInfo, ActivityWindow, PictureInPictureModeChangedInfo, PictureInPictureParams,
    PictureInPictureParamsBuilder, Rational, RemoteAction, RemoteActionIcon, TopResumedActivityChangedInfo,
};
pub use registry::LifecycleRegistry;
pub use repeat::{LifecycleDestroyedException, LifecycleFlowExtensions};
pub use saved_state::{
    Bundle, BundleGetters, BundleSetters, LocalSavedStateRegistryOwner, PolymorphicBase, PolymorphicModuleBuilder,
    SavedState, SavedStateConfiguration, SavedStateConfigurationBuilder, SavedStateDelegate, SavedStateProvider,
    SavedStateReader, SavedStateRegistry, SavedStateRegistryController, SavedStateRegistryOwner,
    SavedStateRegistryOwnerExtensions, SavedStateWriter, SerialClass, SerializersModule, SerializersModuleBuilder,
    bundle_of, configured_saver, decode_from_saved_state, decode_from_saved_state_configured,
    decode_from_saved_state_with, encode_to_saved_state, encode_to_saved_state_configured, encode_to_saved_state_with,
    polymorphic_restorer, polymorphic_saver, remember_serializable, remember_serializable_configured, saved_state,
    saved_state_from, saved_state_of,
};
pub use viewmodel::*;

// (stage 17 K10) Kotlin's `toString()` of the crate's enums, generated by `cargo xtask kotlin-index`.
mod kotlin_names;
