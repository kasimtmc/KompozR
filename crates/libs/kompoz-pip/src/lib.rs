//! KompozR's picture-in-picture: the activity's (Android's API, kompoz-lifecycle's: `enter_picture_in_picture_mode`,
//! `set_picture_in_picture_params`, `is_in_picture_in_picture_mode`, `remember_is_in_pip_mode`, the parameters'
//! actions) on every platform, as the app's activity window shows it there:
//!
//! - Android (`android`, with the Kotlin half in this crate's `android/` Gradle module, :kompoz-pip): the system's
//!   picture-in-picture window, the parameters encoded for it ([`encoding`]), entered by itself as the user leaves the
//!   app before Android 12. The app's activity allows it in its manifest (`android:supportsPictureInPicture`).
//! - Desktops (Windows, macOS, X11, Wayland): the window itself made the small window in a corner of the screen (the
//!   core's machinery, built for this library: kompoz-platform's `picture-in-picture` feature), with KompozR's
//!   controls over the content ([`PipControlsView`]: expand, close, the parameters' actions, or the app's media
//!   session's play/pause, previous and next).
//! - The web (`web`): the browser's Document Picture-in-Picture (Chromium's), the canvas moved into its window.
//!
//! (stage 20 U2) A KompozR library: the umbrella `kompoz` links it (feature `pip`, `kompoz::pip`); an app on the
//! crates directly names it once: `kompoz_platform::link_libraries!(kompoz_pip);`. As it starts it gives the core its
//! backend ([`kompoz_platform::set_pip_backend`]); without it the activity's `enter_picture_in_picture_mode` is
//! refused (false) everywhere and the core builds none of the desktops' picture-in-picture.

#![allow(non_snake_case)]

#[cfg(target_os = "android")]
mod android;
mod controls;
pub mod encoding;
#[cfg(target_family = "wasm")]
mod web;

pub use controls::{PipControlsView, PipMediaControl, named_icon, pip_media_controls};

/// The backend the library gives the core: its controls; Android's activity's own picture-in-picture, the browser's.
pub fn backend() -> kompoz_platform::PipBackend {
    kompoz_platform::PipBackend {
        controls,
        #[cfg(target_os = "android")]
        activity: Some(android::activity()),
        #[cfg(not(target_os = "android"))]
        activity: None,
        #[cfg(target_family = "wasm")]
        document: Some(web::document()),
        #[cfg(not(target_family = "wasm"))]
        document: None,
    }
}

/// The controls, as the core's frame composes them (in its composition: [`PipControlsView`] composed there).
fn controls(overlay: kompoz_platform::PipOverlay, act: std::rc::Rc<dyn Fn(kompoz_platform::PipRequest)>) {
    use kompoz_runtime::Content;
    let view = kompoz_runtime::kompozable_lambda!(move || PipControlsView(overlay.clone(), act.clone()));
    view.compose();
}

fn start(_: &kompoz_platform_sys::library::Start) {
    kompoz_platform::set_pip_backend(Some(backend()));
}

fn stop(_: &kompoz_platform_sys::library::Stop) {
    kompoz_platform::set_pip_backend(None);
}

#[cfg(target_os = "android")]
fn jni_load(load: &kompoz_platform_sys::library::JniLoad) {
    android::load(&load.env());
}

#[cfg(target_os = "android")]
kompoz_platform_sys::library!(
    kompoz_platform_sys::library::Library::new("kompoz-pip").on_jni_load(jni_load).on_start(start).on_stop(stop)
);
#[cfg(not(target_os = "android"))]
kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-pip").on_start(start).on_stop(stop));
