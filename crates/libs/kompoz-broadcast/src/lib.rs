//! KompozR's broadcast receivers, a KompozR library (stage 20): Android's `BroadcastReceiver` as Compose code
//! registers one — while the screen is on (a `LifecycleResumeEffect`), or while it is composed (a
//! `DisposableEffect`) — and answers an ordered broadcast synchronously from the app's state:
//!
//! ```text
//! val context = LocalContext.current
//! val selected by rememberUpdatedState(selectedUris)
//! LifecycleResumeEffect(context) {
//!     val receiver = object : BroadcastReceiver() {
//!         override fun onReceive(context: Context, intent: Intent) {
//!             resultCode = Activity.RESULT_OK
//!             setResultExtras(bundleOf("com.plyg.airlink.extra.URIS" to selected.toMutableList()))
//!         }
//!     }
//!     ContextCompat.registerReceiver(context, receiver, IntentFilter("com.plyg.airlink.action.FLUNG"),
//!         "com.plyg.permission.AIRLINK_API", null, ContextCompat.RECEIVER_EXPORTED)
//!     onPauseOrDispose { context.unregisterReceiver(receiver) }
//! }
//! ```
//!
//! [`BroadcastReceiver`] (what it does: [`BroadcastReceiverCallbacks`], Kotlin's `onReceive`; during it, the
//! broadcast's result: `resultCode`, `resultData`, `getResultExtras`/`setResultExtras`, `setResult`,
//! `abortBroadcast()`), [`IntentFilter`] (actions, categories, data schemes and types, priority), [`Intent`] (action,
//! data and type, package, component, categories, flags, extras and their getters; since stage 21 both are
//! kompoz-intent's, the same types another app's activity is started with), [`ContextCompat::register_receiver`] (its exported flags checked as
//! androidx checks them) and [`ContextReceivers`] (Android's `Context.registerReceiver`, `unregisterReceiver` on
//! KompozR's `Context`, `LocalContext.current`'s). An intent's extras and a result's are KompozR's [`Bundle`](kompoz_lifecycle::Bundle)
//! (kompoz-lifecycle's: the saved state, with Android's getters and setters and `bundleOf`), the result codes
//! `Activity.RESULT_OK`'s (kompoz-lifecycle's [`Activity`](kompoz_lifecycle::Activity)).
//!
//! `onReceive` runs on the UI thread: on Android that is the main thread, where Android calls a receiver registered
//! without a handler of another thread (the only kind here), so it runs there and then, inside Java's `onReceive`,
//! and what it leaves is the broadcast's result as that returns — no thread hop, nothing to wait for, no deadlock;
//! what it reads of the app's state is the state's value now (the global snapshot, as an event handler's). Android
//! gives a receiver of an app on screen 10 s; an answer read from the state takes microseconds.
//!
//! What a platform does is its [`PlatformBroadcastReceivers`] (the process's: [`set_broadcast_receivers_backend`]).
//! Android (`android`, with the Kotlin half in this crate's `android/` Gradle module, `:kompoz-broadcast`):
//! `Context.registerReceiver` with the app's context, the receiver's permission and flags (before Android 13 a
//! receiver not exported is given androidx's `DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION`, which its manifest declares).
//! The desktops and the web have no broadcasts: a receiver registers and unregisters there as on Android (the same
//! code runs everywhere) and gets nothing. A test sets a [`FakeBroadcasts`] and sends broadcasts through it. See
//! docs/limits.md.
//!
//! An app answering another app's broadcast that only holders of a permission get (Konrul's `FLUNG`, sent with
//! `com.plyg.permission.AIRLINK_API`) declares that it uses the permission in its own manifest
//! (`<uses-permission android:name="com.plyg.permission.AIRLINK_API" />`).
//!
//! A KompozR library: the umbrella `kompoz` links it (feature `broadcast`: `kompoz::broadcast`, its names in the
//! prelude); an app on the crates directly names it once: `kompoz_platform::link_libraries!(kompoz_broadcast);`.

#![deny(unsafe_code, unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

// Android's backend; what crosses JNI is read and written on every host.
#[cfg(any(target_os = "android", test))]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod android;
mod fake;
mod receiver;

pub use fake::{FakeBroadcasts, FakeRegistration};
// (stage 21) Android's intents and filters are kompoz-intent's, the same types starting another app's activity takes.
pub use kompoz_intent::{ComponentName, Intent, IntentData, IntentFilter, IntentFilterData};
pub use receiver::{
    BroadcastReceiver, BroadcastReceiverCallbacks, BroadcastResult, ContextCompat, ContextReceivers, Handler, Looper,
    PlatformBroadcastReceivers, broadcast_receivers_backend, deliver_broadcast, is_receiver_registered,
    set_broadcast_receivers_backend,
};

#[cfg(target_os = "android")]
fn jni_load(load: &kompoz_platform_sys::library::JniLoad) {
    android::load(&load.env());
}

// (the library's installer: Android's backend set as the app's library loads, where its classes are found; nothing
// elsewhere)
#[cfg(target_os = "android")]
kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-broadcast").on_jni_load(jni_load));
#[cfg(not(target_os = "android"))]
kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-broadcast"));
