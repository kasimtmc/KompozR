//! The media session and the media library on Android: Media3's `MediaLibrarySession` of this library's own Gradle
//! module, `:kompoz-media-session` (`session`), the library's tree as it crosses to Kotlin (`library`: plain Rust,
//! tested on every host).

#![cfg_attr(not(target_os = "android"), allow(dead_code))]

// (KompozArtworkProvider's downloads through the core HTTP layer)
#[cfg(target_os = "android")]
mod artwork;
mod library;
#[cfg(target_os = "android")]
mod session;

#[cfg(target_os = "android")]
pub(crate) use session::{attach, load};
#[cfg(target_os = "android")]
pub use session::{control, library_check, library_check_result};

// (kompoz-platform-sys's: JNI, the process's VM, the log and the natives' guard, as the core's are)
#[cfg(target_os = "android")]
use kompoz_platform_sys::android::{VM, guard, jni, log_line};
