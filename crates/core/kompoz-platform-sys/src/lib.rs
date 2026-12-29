//! KompozR's platform internals: what the core platform (kompoz-platform) is built on and what a KompozR library
//! that carries its own platform backends (a media engine, a WebView engine, a system service) builds them with,
//! without reaching into the core's crate. Versioned with the rest of KompozR; its API is public and documented, and
//! changes with the same care.
//!
//! - [`library`](mod@library): the libraries a program has and their hooks — a library registers itself by being linked
//!   ([`library!`]), the platforms call every library's installers as they start and stop; the explicit fallback is
//!   [`library::add`] (the app's `App::library`).
//! - [`linked`]: registries gathered by the linker (ELF, Mach-O, PE sections; the web's exports) — what the libraries
//!   and the previews (kompoz-preview) are gathered with; the runtime's (`kompoz_runtime::linked`), re-exported.
//! - [`system`]: the log, the app's id and name, its files and directories, the language the environment asks for.
//! - [`loaded`]: the dynamic libraries the process has loaded (`KOMPOZ_INFO=1`'s list).
//! - [`bundle_wire`]: how an Android `Bundle` crosses JNI as bytes (an intent's extras, a broadcast's result, a
//!   content provider's call), read and written on every host.
//! - [`http`]: the core HTTP layer (`http_execute`: any method, headers, a body sent and received as it goes,
//!   timeouts, cancel, redirects by KompozR's own rules, HTTPS only unless a request opts in) over the platform's own
//!   client — libcurl, WinHTTP, `NSURLSession`, Cronet's `HttpEngine` or HttpURLConnection —, and the image loader's
//!   `http_get` on it.
//! - `unix` (Linux, Android): eventfds, timerfds, `poll`, the monotonic clock, pipes, `dlopen`, inotify; the waker
//!   an eventfd makes.
//! - `linux`: memfds, mappings, signals and V4L2 on top of `unix`'s (`linux::sys`), KompozR's own D-Bus client
//!   (`linux::dbus`), libcurl (`linux::curl`).
//! - `windows`: the Win32 helpers (wide strings, errors, a panic caught at a callback, Wine) and WinHTTP.
//! - `macos`: the catch of Objective-C exceptions before they reach Rust, `NSURLSession` (`macos::http`).
//! - `android`: JNI (`android::jni`), the NDK's log and API level (`android::ndk`), the process's VM, the natives'
//!   guard, KompozContent's `content://` reads (`android::content`), KompozHttp (`android::http`).
//!
//! `unsafe` code is confined to the FFI modules (`dl`, `unix::sys`, `linux::sys`, `linux::curl`'s `ffi`, `windows::sys`,
//! `windows::http`, `macos::exception`, `macos::sys`, `macos::http`, `android::jni`, `android::ndk`), each block with a
//! `// SAFETY:` comment; everything else is safe.

#![deny(unsafe_code, unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

pub mod bundle_wire;
pub mod dl;
pub mod http;
pub mod library;
pub use kompoz_runtime::linked;
pub use kompoz_runtime::{linked_section, linked_slot};
pub mod loaded;
pub mod system;

#[cfg(any(target_os = "android", test))]
pub mod android;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(any(target_os = "linux", target_os = "android"))]
pub mod unix;
#[cfg(windows)]
pub mod windows;
