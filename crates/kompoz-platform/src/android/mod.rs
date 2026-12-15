//! KompozR's platform on Android (C++'s platform/android): the app a library (`lib<app>.so`) that the app's
//! activity loads — KompozActivity, a Kotlin class of this crate's `android/` Gradle module, its view a SurfaceView
//! (KompozView) — and that registers its natives as it loads ([`android_app!`](crate::android_app): `JNI_OnLoad`).
//! Java's main thread is the app's UI thread: the activity's lifecycle and configuration, the view's surface and
//! input come to the app core through JNI calls on it (`natives`), its frames on the display's beat from the
//! NDK's choreographer, work from other threads and a coroutine's delay through the UI thread's looper (an eventfd
//! and a timerfd: `unix`'s); there is no loop of KompozR's own. The view's surface is drawn into with Vulkan
//! (`VK_KHR_android_surface`; another window after the background: the device's surface made again). The app's
//! state goes into the activity's saved state (a Bundle; a large one into a file: `saved_state`) and comes back
//! after a process death; the density, the text size, the refresh rate, the night mode, the languages and the time
//! zone come from the activity's configuration (`configuration`: the activity is kept across every configuration
//! change, the density's too); the APK's assets are read through the NDK's asset manager; the log goes to logcat
//! (tag "kompoz"), panics too (each caught before it reaches Java: the activity finishes).
//!
//! Options (`KOMPOZ_SCRIPT`, `KOMPOZ_PROFILE`, …): Android gives an app no environment, so each is a file of its
//! name in the app's files (`kompoz-script`), as C++'s:
//!
//! ```text
//! adb shell run-as dev.kompozr.showcase sh -c "'echo \"wait 60;shot shot.png;quit\" > files/kompoz-script'"
//! ```
//!
//! For a run compared with the headless platform's (`cargo xtask android ci-emulator`), `KOMPOZ_SCALE` gives it the
//! same density, `KOMPOZ_SYSTEM_INSETS=0`, `KOMPOZ_SYSTEM_PALETTE=0` and `KOMPOZ_SYSTEM_DEVICES=0` leave out the
//! system's insets, palettes and input devices (a pointer, a keyboard, a microphone, a camera).
//!
//! Our own JNI and NDK bindings (`jni`, `ndk`: no crates; text crosses as UTF-8 `byte[]`). What comes in later
//! packages, each with a Kotlin class of its own beside KompozActivity and KompozView: the input methods, stylus
//! and the full input (KompozIme), accessibility (KompozAccessibility: a node provider over virtual views, from the
//! shared semantics snapshot), autofill (KompozAutofill), content capture and translation (KompozContentCapture),
//! scroll capture (KompozScrollCapture) — the last four through `delegate` —, insets (KompozInsets), back
//! (KompozBack), the system's services (KompozServices), the clipboard (KompozClipboard) and drags
//! (KompozDragAndDrop) — these through `services` —, and HTTP, `content://` and BitmapFactory (KompozContent,
//! `network`).
//!
//! The input's decoding, the configuration, the saved state's guard, what accessibility, content capture,
//! autofill and scroll capture are told and do (`accessibility`, `capture`, `autofill`, `semantics`), the insets,
//! clips, drags and the system's mappings (`insets`, `clip`, `drag`, `system`) are plain Rust,
//! built and tested on every host; the rest is Android's alone.

#![cfg_attr(not(target_os = "android"), allow(dead_code))]

pub mod accessibility;
pub mod authentication;
pub mod autofill;
pub mod camera;
pub mod capture;
pub mod clip;
mod configuration;
mod devices;
pub mod drag;
pub mod handwriting;
pub mod haptics;
pub mod ime;
pub mod input;
pub mod insets;
pub mod media3;
pub mod media_library;
pub mod ndk_media;
pub mod notifications;
// (stage 19) The app's run-time permissions: KompozPermissions.
pub mod permissions;
// (stage 19) The process's runtime: the main thread's queue, the app's services.
pub mod runtime;
mod saved_state;
// (stage 19 E) The secret store: KompozSecrets' files under the Android Keystore's key.
pub mod secrets;
pub mod semantics;
// (stage 19) The storage volumes: KompozStorageVolumes.
pub mod storage_volumes;
pub mod system;
pub mod video_layer_plan;
pub mod window;

#[cfg(target_os = "android")]
mod app;
#[cfg(target_os = "android")]
mod delegate;
#[cfg(target_os = "android")]
mod external_surface;
#[cfg(target_os = "android")]
mod files;
// (also on the host's tests: its own, against a stand-in JNIEnv)
#[cfg(any(target_os = "android", test))]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub mod jni;
#[cfg(target_os = "android")]
mod media3_sound;
#[cfg(target_os = "android")]
mod media3_video;
#[cfg(target_os = "android")]
mod media_downloads;
#[cfg(target_os = "android")]
mod media_player;
#[cfg(target_os = "android")]
pub mod media_session;
#[cfg(target_os = "android")]
mod mediacodec;
#[cfg(target_os = "android")]
mod natives;
#[cfg(target_os = "android")]
pub(crate) mod ndk;
#[cfg(target_os = "android")]
pub(crate) mod network;
#[cfg(target_os = "android")]
mod performance;
#[cfg(target_os = "android")]
mod platform;
#[cfg(target_os = "android")]
mod services;
#[cfg(target_os = "android")]
mod shell;
#[cfg(target_os = "android")]
mod text_input;
#[cfg(target_os = "android")]
mod vulkan;
#[cfg(target_os = "android")]
mod webview;

#[cfg(target_os = "android")]
pub use natives::on_load;
#[cfg(target_os = "android")]
pub use platform::AndroidPlatform;

use crate::app::{App, AppConfig, AppContent};
use kompoz_runtime::Content;
use std::rc::Rc;

/// The app as Android runs it: what [`android_app!`](crate::android_app) makes each time the activity is created.
pub struct AndroidApp {
    pub config: AppConfig,
    pub content: AppContent,
}

impl AndroidApp {
    /// `app` (its title names its cache's directory; its size is the system's) showing `content`.
    pub fn new(app: App, content: impl Content + 'static) -> AndroidApp {
        AndroidApp { config: app.config().clone(), content: AppContent::Window(Rc::new(content)) }
    }
}

/// A line into logcat (tag "kompoz", info).
#[cfg(target_os = "android")]
pub(crate) fn log_line(message: &str) {
    ndk::log_write(ndk::ANDROID_LOG_INFO, c"kompoz", message);
}

/// `KOMPOZ_MEDIA_TRACE=1` (its option file, `kompoz-media-trace`, in the app's files): what the media do and when,
/// told into logcat.
#[cfg(target_os = "android")]
static MEDIA_TRACE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Media tracing on or off (as the app is made, from its option).
#[cfg(target_os = "android")]
pub(crate) fn set_media_trace(on: bool) {
    MEDIA_TRACE.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// A line of media tracing into logcat (tag "kompoz"), with `KOMPOZ_MEDIA_TRACE=1` only.
#[cfg(target_os = "android")]
pub(crate) fn media_trace(message: impl FnOnce() -> String) {
    if MEDIA_TRACE.load(std::sync::atomic::Ordering::Relaxed) {
        log_line(&message());
    }
}

/// An error into logcat (tag "kompoz", error).
#[cfg(target_os = "android")]
pub(crate) fn log_error(message: &str) {
    ndk::log_write(ndk::ANDROID_LOG_ERROR, c"kompoz", message);
}

/// The app's entry on Android, as `fn main` is elsewhere: `JNI_OnLoad` for the app's library (a `cdylib`), which
/// registers KompozR's natives and makes `$app` showing `$content` each time the activity is created (both
/// expressions evaluated then). Nothing on other targets, so the same crate builds its desktop program beside it.
///
/// ```text
/// kompoz::android_app!(App::new("Kompoz Showcase"), showcase::ShowcaseApp);
/// ```
///
/// The library's name is the activity's to load: the manifest's `dev.kompozr.library` meta-data (KompozActivity's
/// `library()`), "main" without it.
///
/// (stage 19) `process = f` names a `fn()` run once per process as KompozR's runtime starts there — before the first
/// activity, or with none (`KompozRuntime.ensureStarted(context)`: the app's `KompozApplication`, a `KompozService`,
/// a notification's button pressed with the app closed) — on the main thread: where the app registers its services
/// ([`runtime::register_service`]) and its notifications' background action handler.
///
/// ```text
/// kompoz::android_app!(App::new("Sync"), SyncApp, process = sync::on_process_start);
/// ```
#[macro_export]
macro_rules! android_app {
    ($app:expr, $content:expr $(,)?) => {
        #[cfg(target_os = "android")]
        #[unsafe(no_mangle)]
        pub extern "system" fn JNI_OnLoad(vm: $crate::android::jni::Vm, _reserved: *mut ::std::ffi::c_void) -> i32 {
            $crate::android::on_load(vm, || $crate::android::AndroidApp::new($app, $content), None)
        }
    };
    ($app:expr, $content:expr, process = $process:expr $(,)?) => {
        #[cfg(target_os = "android")]
        #[unsafe(no_mangle)]
        pub extern "system" fn JNI_OnLoad(vm: $crate::android::jni::Vm, _reserved: *mut ::std::ffi::c_void) -> i32 {
            $crate::android::on_load(vm, || $crate::android::AndroidApp::new($app, $content), Some($process))
        }
    };
}
