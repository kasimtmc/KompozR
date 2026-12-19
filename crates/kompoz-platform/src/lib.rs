//! KompozR's platforms: the app core every platform runs an app with — composed by
//! kompoz-ui's host, drawn by kompoz-gpu's renderer into a kept frame where only what changed is drawn again, shown
//! in the platform's window, its events, frames, scripts and flags ([`app`]) — the app's entry ([`App`]), the
//! headless platform ([`headless`]), what every platform needs of the system ([`system`], [`image_loader`]), what
//! every platform's accessibility bridge is made of (the semantics tree published and what changed in it:
//! [`accessibility`]), what Linux and Android share of the kernel (`unix`: eventfds, timerfds, the monotonic clock,
//! the waker), on Linux what its platforms share: the event loop, the kernel's other facilities, keyboards through
//! xkbcommon (`linux`); what Linux and Windows share of a wallpaper (its palette: `wallpaper_palette`); what the app
//! offers other apps through the clipboard and drags (`transfer`, Linux's, Windows', macOS's and the web's); the
//! Windows platform (`windows`: Win32); the macOS platform (`macos`: AppKit); the web platform (`web`: the page's
//! canvas, WebGPU, our own JavaScript glue); and the Android platform ([`android`]: the app's library, its natives,
//! the activity's surface, frames and lifecycle; its input's decoding built on every target).
//!
//! The system's own layers that the KompozR libraries' backends share with these platforms — the log and the app's
//! identity, the HTTP client, the kernel's facilities, D-Bus, libcurl, Win32's and WinHTTP's helpers, macOS's run
//! loop, JNI and the NDK — are kompoz-platform-sys's, re-exported here at their places (`system`, `unix::sys`,
//! `linux::dbus`, `android::jni`, …), as is the libraries' link-time registry ([`library`](mod@library), [`link_libraries!`]).
//!
//! `unsafe` code is confined to `windows::sys` and the FFI modules (`linux::xkb`'s, `linux::wayland`'s `ffi` and
//! Vulkan surface, `single_instance`'s Unix socket (the peer's credentials), `linux::x11`'s, `linux::webview`'s
//! (WPE WebKit), `windows`' Vulkan surface, IMM32, TSF, UI Automation's providers, OLE's drag and drop and the file
//! dialogs, `android`'s natives, files (and the input method's own native, in `text_input`) and Vulkan surface,
//! `web::sys`) and the macOS platform's that define or call Objective-C classes through objc2 (`macos`), each block
//! with a `// SAFETY:` comment; everything else is safe.

//!
//! What an app's build script adds to its program for a platform (the Windows program's resources) is [`build`]'s,
//! the one module of the crate without its default `platform` feature.

#![deny(unsafe_code, unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

#[cfg(feature = "platform")]
pub mod accessibility;
#[cfg(feature = "platform")]
pub mod android;
#[cfg(feature = "platform")]
pub mod app;
pub mod build;
// (stage 18 H) Haptic patterns as the platforms' vibrators take them: each uses its part, tested on every host.
#[cfg(feature = "platform")]
#[allow(dead_code)]
mod haptics;
#[cfg(feature = "platform")]
pub mod headless;
#[cfg(feature = "platform")]
pub mod image_loader;
// A media's own subtitle tracks read from its container: Windows' engine's (Media Foundation's sources list none) and
// Android's MediaCodec engine's (stage 17 V8: MediaExtractor lists no Matroska subtitles); plain Rust, tested on
// every host.
#[cfg(feature = "platform")]
mod keys;
#[cfg(all(feature = "platform", target_os = "linux"))]
pub mod linux;
#[cfg(all(feature = "platform", target_os = "macos"))]
pub mod macos;
#[cfg(feature = "platform")]
#[cfg_attr(not(any(target_os = "linux", windows, target_os = "macos", target_os = "android")), allow(dead_code))]
mod media_color;
#[cfg(all(feature = "platform", any(windows, target_os = "android", test)))]
#[cfg_attr(not(windows), allow(dead_code))]
mod media_text;
/// (stage 19) An app of a single instance: the launches finding each other.
#[cfg(feature = "platform")]
pub mod single_instance;
#[cfg(feature = "platform")]
pub mod system;
#[cfg(all(
    feature = "platform",
    any(target_os = "linux", windows, target_os = "macos", all(target_family = "wasm", target_os = "unknown"))
))]
pub mod transfer;
#[cfg(all(feature = "platform", any(target_os = "linux", target_os = "android")))]
pub mod unix;
/// A wallpaper's palette: what Linux's and Windows' desktop services share.
#[cfg(all(feature = "platform", any(target_os = "linux", windows)))]
pub mod wallpaper_palette;
// (The web's: on its target, and its parts that are plain Rust in the tests on Linux and Windows, which have the
// clipboard's `transfer` it shares.)
#[cfg(all(
    feature = "platform",
    any(all(target_family = "wasm", target_os = "unknown"), all(test, any(target_os = "linux", windows)))
))]
pub mod web;
#[cfg(all(feature = "platform", windows))]
pub mod windows;
// (What the WebView's engines share — Linux's WPE WebKit, Android's WebView, Windows' WebView2, macOS's WKWebView,
// the web's iframe: the page's scripts and messages —, its plain Rust tested on every host.)
#[cfg(feature = "platform")]
#[allow(dead_code)] // (each platform uses its part)
mod webview_overlay;
// (stage 17 V6a) Adaptive streams' formats registered, the desktop's downloads.
#[cfg(feature = "platform")]
pub mod media_streams;
// (stage 17) The media engine of the platforms whose own isn't there yet (V2–V4 of stage 17 bring them).
#[cfg(feature = "platform")]
mod media_pending;

// The Windows platform's transfer formats (the clipboard's and drag and drop's), its input methods' translations
// (what they see of a field, what they do to it), UI Automation's view of the semantics tree, its pens' and fingers'
// reports and its touchpads' gestures as events, what the desktop's settings say, what its notification area's
// callbacks do and its toasts' XML, tested on every host.
#[cfg(all(test, feature = "platform", not(windows)))]
#[allow(dead_code)]
#[path = "windows"]
mod windows_tested_here {
    // (on the hosts with the clipboard's `transfer` it shares)
    mod file_filters;
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    mod formats;
    mod frame;
    mod ime;
    mod manipulation;
    mod media_decoder_pack;
    mod menus;
    mod notification_area;
    mod pointer;
    mod settings;
    mod storage_volumes;
    mod toast_xml;
    mod uia;
}

// The macOS platform's parts that need no AppKit (its key codes and menus' key equivalents, what its input methods
// see of a field, the pasteboard's types, what NSAccessibility says of the semantics tree, what a tray icon's click
// does and a bare program's notifications' AppleScript, where KompozR's own video decoders take over a picture), tested
// on every host.
#[cfg(all(test, feature = "platform", not(target_os = "macos")))]
#[allow(dead_code)]
#[path = "macos"]
mod macos_tested_here {
    mod ax;
    mod desktop;
    mod keyboard;
    mod software_choice;
    mod text_input;
    mod types;
}

/// (stage 20) The KompozR libraries' registry: [`Library`](kompoz_platform_sys::library::Library) and its hooks, and
/// the anchor an app on the crates directly writes once for the libraries it added ([`link_libraries!`]).
#[cfg(feature = "platform")]
pub use kompoz_platform_sys::{library, link_libraries};

#[cfg(feature = "platform")]
pub use app::{
    App, AppConfig, AppContent, AppCore, AppWindows, CaptionPart, DISPLAY_PLATFORMS, DisplayPlatform, Event, GpuApi,
    GpuBackend, GpuFallback, GpuPriority, MakeWindow, MenuBarShown, Metrics, MouseButton, Next, PipChange,
    PipControlsView, PipFrame, PipMediaControl, PipOverlay, PipOverlayAction, PipRequest, PipWindow, PipWindowFrame,
    Platform, ResizeEdge, TitleBar, TitleBarColors, TitleBarStyle, TrayIcon, TrayImage, TrayMenuItem, WindowAction,
    WindowActions, WindowButton, WindowFrame, WindowSpec, active_gpu, active_gpu_name, application, button_action,
    button_icon, caption_button_colors, caption_button_icon, caption_part, pip_media_controls,
    single_window_application,
};
