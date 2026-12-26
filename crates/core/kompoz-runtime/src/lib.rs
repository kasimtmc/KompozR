//! KompozR's composition runtime, as Jetpack Compose's: composable functions that make a tree of groups, states
//! kept in snapshots, smart recomposition (only the scopes that read a changed state run again; unchanged ones
//! are skipped), `remember`, effects, composition locals, movable content and saveable state; child compositions
//! made from a [`CompositionContext`] (what a subcomposing layout composes its slots in), reusable content and
//! compositions (deactivated, then composed again reusing their nodes), and compositions composed a piece at a time
//! ([`PausedComposition`]).
//!
//! Some of these APIs are experimental in Jetpack Compose (`@ExperimentalComposeApi`,
//! `@ExperimentalComposeRuntimeApi`); in KompozR they need no opt-in: KompozR has no opt-in markers, and the Kotlin
//! syntax accepts and ignores a ported `@OptIn(…)`.
//!
//! It knows nothing of layout or drawing: what composables emit is a [`Node`] the UI layer defines, and a host
//! drives a [`Composition`] frame by frame (its child compositions with it).
//!
//! What every crate shares sits here too: Kotlin's standard library as the Kotlin syntax calls it ([`kt`]), the
//! process's environment, the user's languages and the time zone ([`environment`]), clocks that work on the web
//! ([`clock`]), the timers of the parts a frame's time goes to ([`timing`]), thread-locals without Android's limit
//! ([`tls`]), and registries gathered by the linker ([`linked`]).

#![allow(non_upper_case_globals)]

extern crate self as kompoz_runtime;

#[doc(hidden)]
pub mod __private {
    pub use crate::private::*;
}
pub mod clock;
mod collections;
mod composer;
mod context;
mod derived;
pub mod environment;
pub mod kt;
pub mod linked;
mod local;
/// (Linux's for its tests.)
#[cfg(any(target_os = "android", all(test, target_os = "linux")))]
mod local_key;
mod movable;
mod private;
mod read;
mod remember;
mod retain;
mod saveable;
mod saved_value;
mod serialization;
mod snapshot;
mod state;
mod state_observer;
pub mod timing;

/// Thread-locals: [`thread_local!`](tls::thread_local) declares them as std's does, on Android without its limit of
/// 128 a process (Rust has no native thread-locals there: each of std's takes one of the process's pthread keys).
/// KompozR's crates and Kotlin's syntax use it; an app with many of its own can too. (Not at the crate's root: a
/// `use kompoz_runtime::*` would make it ambiguous with std's.)
pub mod tls {
    #[cfg(target_os = "android")]
    pub use crate::__kz_numbered_thread_local as thread_local;
    #[cfg(any(target_os = "android", all(test, target_os = "linux")))]
    pub use crate::local_key::*;
    #[cfg(not(target_os = "android"))]
    pub use std::thread_local;
}
// (WP8: adaptive — an Rc in a transition's state)

pub use crate::__mutable_state_of as mutable_state_of;
pub use crate::__remember_updated_state as remember_updated_state;
pub use collections::{
    SnapshotStateList, SnapshotStateMap, mutable_confined_state_list_of, mutable_confined_state_map_of,
    mutable_state_list_of, mutable_state_map_of,
};
pub use composer::{
    Composition, Content, Node, PausableComposition, RecompositionStats, RememberObserver, ReusableComposition,
};
pub use context::{
    CompositionContext, PausedComposition, ReusableContent, ReusableContentHost, ShouldPauseCallback,
    remember_kompozition_context,
};
pub use derived::{DerivedState, derived_state_of, derived_state_of_with_policy};
pub use kompoz_macros::{
    KotlinProperties, Saveable, kompozable, kompozable_block, kompozable_lambda, named, named_args,
};
pub use local::{
    KompozitionLocal, KompozitionLocalAccessorScope, KompozitionLocalContext, KompozitionLocalProvider,
    KompozitionLocalProviderContext, ProvidedValue, current_kompozition_local_context,
    current_kompozition_local_context_unobserved, current_kompozition_local_map, kompozition_local_of,
    kompozition_local_of_with_policy, kompozition_local_with_computed_default_of, static_kompozition_local_of,
};
pub use movable::{MovableContent, MovableContentOf, movable_content_of, movable_content_with_param_of};
pub use read::{observe_reads, record_read, without_read_observation};
pub use remember::{
    DisposableEffect, DisposableEffectResult, Memoized, SideEffect, current_composite_key_hash, emit, frame_time_nanos,
    group, in_composition, key, on_dispose, remember, remember_keyed, remember_observer, remember_observer_keyed,
    request_frame, request_frame_at, restartable, scoped,
};
pub use retain::{
    ForgetfulRetainedValuesStore, LocalRetainedValuesStore, LocalRetainedValuesStoreProvider,
    ManagedRetainedValuesStore, RetainKey, RetainObserver, RetainedEffect, RetainedEffectResult, RetainedValue,
    RetainedValuesStore, RetainedValuesStoreRegistry, on_retire, retain, retain_keyed,
    retain_managed_retained_values_store, retain_observer, retain_observer_keyed,
    retain_retained_values_store_registry,
};
pub use saveable::{
    LocalSaveableStateRegistry, ProvideSaveableStateRegistry, SaveableStateHolder, SaveableStateRegistry,
    SaveableStateRegistryEntry, Saver, WeakSaveableStateHolder, list_saver, map_saver, remember_saveable,
    remember_saveable_keyed, remember_saveable_keyed_with, remember_saveable_state, remember_saveable_state_holder,
    remember_saveable_with, serializer,
};
pub use saved_value::{Saveable, SavedValue, SerialDescriptor, SerialElement, SerialKind};
pub use serialization::{
    Decoder, Encoder, IntoSaver, KSerializer, KSerializerImpl, PrimitiveKind, PrimitiveSerialDescriptor,
};
pub use snapshot::{
    ApplyObserver, MutableSnapshot, ObserverHandle, ReadObserver, Snapshot, SnapshotApplyConflict, SnapshotApplyResult,
    StateKey, WriteObserver, global_snapshot_changed, set_global_write_observer, set_ui_thread, state_changed,
};
pub use state::{
    MutableState, SharedState, SnapshotMutationPolicy, State, StateSource, mutable_confined_state_of,
    mutable_confined_state_of_with_policy, mutable_double_state_of, mutable_float_state_of, mutable_int_state_of,
    mutable_long_state_of, mutable_state_of, mutable_state_of_with_policy, never_equal_policy,
    structural_equality_policy,
};
pub use state_observer::{OnChangedExecutor, SnapshotStateObserver};

// (stage 17 K10) Kotlin's `toString()` of the crate's enums, generated by `cargo xtask kotlin-index`.
mod kotlin_names;
