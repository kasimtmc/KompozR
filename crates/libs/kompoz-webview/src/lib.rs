//! KompozR's WebView: web pages in a composable, with the API of KevinnZou's compose-webview-multiplatform (the
//! WebView Compose apps use; Compose has none). Its state says what to show and how loading goes, its navigator
//! moves it:
//!
//! ```ignore
//! let state = remember_web_view_state("https://kotlinlang.org");
//! let navigator = remember_web_view_navigator();
//! Column(content = || {
//!     Text(state.page_title().unwrap_or_default());
//!     if let LoadingState::Loading { progress } = state.loading_state() {
//!         LinearProgressIndicator(progress = move || progress);
//!     }
//!     WebView(state.clone(), modifier = Modifier.fill_max_size(), navigator = navigator.clone());
//! });
//! ```
//!
//! Each platform's own engine shows the page (this library's, set as the platform starts: [`engine`]): on Linux WPE
//! WebKit (loaded at run time when installed), drawing into frames shown as any other content (clipped, turned,
//! drawn over); on Android android.webkit.WebView drawing into an ImageReader, the same; on Windows WebView2 drawing
//! into a visual that is captured into frames, the same (its keyboard and input methods WebView2's own); on macOS
//! WKWebView and on the web an `<iframe>`, each a view of the platform's laid over the window where the WebView is,
//! cut to what shows of it — the layouts around it clipping it, and the app's content drawn over it (the layouts
//! after it, popups, dialogs) cut out of it, so that shows — but not turned or clipped to a shape. The page's cursor
//! is the WebView's pointer hover icon on every platform. Without an engine, the WebView says pages can't be shown
//! here.
//!
//! What the web's `<iframe>` can't do for a page of another origin (the browser forbids it): run scripts in it
//! (`evaluate_java_script`, the JS bridge), hear its console, read or set its cookies (`CookieManager` is the
//! app's own origin's), intercept its navigations, follow its history and title. A same-origin page has all of
//! them.
//!
//! The page and the app talk through the JS bridge ([`WebViewJsBridge`]: `window.kmpJsBridge.callNative(name,
//! params, callback)` to [`IJsMessageHandler`]s, their params read with [`process_params`] and answers written with
//! [`data_to_json_string`], kotlinx.serialization's JSON of `#[derive(Saveable)]` types); its console to a
//! [`ConsoleBridge`]; its navigations to a [`RequestInterceptor`]; cookies through [`CookieManager`], whose calls
//! suspend.
//!
//! **The engines.** This library carries each platform's engine (stage 20: they left the core platform) and
//! registers itself as it is linked (kompoz-platform-sys's `library!`): its start hook sets the platform's engine and
//! cookie store as the platform starts, on the UI thread, before the first window; its stop hook lets them go where
//! the platform ends (Windows, macOS). The umbrella `kompoz` links it with its `webview` feature; an app on the
//! crates directly names it once: `kompoz_platform::link_libraries!(kompoz_webview);`.
//!
//! | Platform | Engine |
//! |---|---|
//! | Linux (Wayland, X11) | WPE WebKit with its WPE Platform API, loaded at run time where it is installed ([`linux`]) |
//! | Windows | Microsoft Edge WebView2 through its composition controller, its visual captured into frames (`windows`) |
//! | macOS | WKWebView laid over the window, masked where the app draws over it (`macos`) |
//! | Web | an `<iframe>` over the canvas (`web`; its JavaScript, webview.js, the page's as the library is linked) |
//! | Android | android.webkit.WebView drawing into an ImageReader (`android`; its Kotlin half, KompozWebView, the `:kompoz-webview` Gradle module beside this crate) |
//! | headless | none: WebViews say pages can't be shown (a test sets its own engine) |
//!
//! What the overlay engines share (the page's scripts and messages, a saved session's bytes, cookies' text) is
//! `overlay`'s, plain Rust tested on every host.

#![allow(non_snake_case)]

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
mod macos;
// (What the WebView's engines share — Linux's WPE WebKit, Android's WebView, Windows' WebView2, macOS's WKWebView,
// the web's iframe: the page's scripts and messages —, its plain Rust tested on every host.)
#[allow(dead_code)] // (each platform uses its part)
mod overlay;
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
mod web;
#[cfg(windows)]
mod windows;

mod bridge;
mod cookies;
pub mod engine;
pub mod json;
mod navigator;
mod state;
mod types;
mod web_view;

pub use bridge::{
    ConsoleBridge, IJsMessageHandler, IntoJsMessageHandler, WebViewJsBridge, remember_web_view_js_bridge,
};
pub use cookies::{CookieManager, WebViewCookieManager};
pub use json::{
    JsonError, JsonValue, data_to_json_string, decode_from_string, encode_to_string, process_params, try_process_params,
};
pub use navigator::{JsCallback, RequestInterceptor, WebViewNavigator, remember_web_view_navigator};
pub use state::{
    WebViewState, remember_saveable_web_view_state, remember_web_view_state, remember_web_view_state_with_html_data,
    remember_web_view_state_with_html_file, web_state_saver,
};
pub use types::{
    AndroidWebSettings, Cookie, DesktopWebSettings, HTTPCookieSameSitePolicy, IOSWebSettings, JsMessage, KLogSeverity,
    LayerType, LoadingState, LoadingStateLoading, PlatformWebSettings, WasmJSWebSettings, WebContent, WebRequest,
    WebRequestInterceptResult, WebSettings, WebViewBundle, WebViewError, WebViewFileReadType, http_date,
};
pub use web_view::WebView;

/// What an app writes with (its modules left out).
pub mod prelude {
    pub use crate::{
        ConsoleBridge, Cookie, CookieManager, HTTPCookieSameSitePolicy, IJsMessageHandler, JsMessage, KLogSeverity,
        LoadingState, LoadingStateLoading, PlatformWebSettings, RequestInterceptor, WebContent, WebRequest,
        WebRequestInterceptResult, WebSettings, WebView, WebViewCookieManager, WebViewError, WebViewFileReadType,
        WebViewJsBridge, WebViewNavigator, WebViewState, data_to_json_string, process_params,
        remember_saveable_web_view_state, remember_web_view_js_bridge, remember_web_view_navigator,
        remember_web_view_state, remember_web_view_state_with_html_data, remember_web_view_state_with_html_file,
    };
}

// (stage 17 K10) Kotlin's `toString()` of the crate's enums, generated by `cargo xtask kotlin-index`.
mod kotlin_names;

use kompoz_platform_sys::library::Library;
#[cfg(not(target_os = "android"))]
use kompoz_platform_sys::library::{PlatformKind, Start, Stop};

/// The platform's engine and cookie store set as it starts (Android's as the app's library loads: `jni_load`).
#[cfg(not(target_os = "android"))]
fn start(start: &Start) {
    match start.platform {
        #[cfg(target_os = "linux")]
        PlatformKind::Wayland | PlatformKind::X11 => linux::install_web_engine(),
        #[cfg(windows)]
        PlatformKind::Windows => windows::install(),
        #[cfg(target_os = "macos")]
        PlatformKind::MacOs => macos::install(),
        #[cfg(all(target_family = "wasm", target_os = "unknown"))]
        PlatformKind::Web => web::start(),
        _ => {}
    }
}

/// The engine and the store let go of as the platform ends (Windows, macOS: their engines hold the windows' views).
#[cfg(not(target_os = "android"))]
fn stop(stop: &Stop) {
    match stop.platform {
        #[cfg(windows)]
        PlatformKind::Windows => windows::uninstall(),
        #[cfg(target_os = "macos")]
        PlatformKind::MacOs => macos::uninstall(),
        _ => {}
    }
}

/// Android's `JNI_OnLoad`: KompozWebView found, its natives registered, the engine and cookie store set.
#[cfg(target_os = "android")]
fn jni_load(load: &kompoz_platform_sys::library::JniLoad) {
    android::load(&load.env());
}

#[cfg(target_os = "android")]
kompoz_platform_sys::library!(Library::new("kompoz-webview").on_jni_load(jni_load));
#[cfg(not(target_os = "android"))]
kompoz_platform_sys::library!(Library::new("kompoz-webview").on_start(start).on_stop(stop));
