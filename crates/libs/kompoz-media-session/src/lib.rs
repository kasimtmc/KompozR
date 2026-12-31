//! KompozR's media session: the API of Nucleus's media-session (dev.nucleusframework's), a player's
//! [`MediaPlaybackState`] shown in the system's media controls — the item playing, whether it plays, where it stands,
//! whether there is a next or a previous one — and their commands (media keys, the notification, the lock screen, a
//! headset, the browser's controls) sent back to it.
//!
//! ```ignore
//! #[kompozable]
//! fn Player(playback: MediaPlaybackState) {
//!     MediaSessionEffect(playback.clone()); // shown while composed
//!     …
//! }
//! // or, outside a composition, until closed:
//! let binding = MediaSessionBinding::new(playback.clone(), platform_media_session());
//! binding.close();
//! ```
//!
//! Each platform's own session ([`platform_media_session`], [`is_media_session_available`]): on the desktop
//! kompoz-media-control's service (MPRIS on Linux, System Media Transport Controls on Windows, Now Playing on macOS: one
//! per app, the latest binding's); on Android (it shows any engine's playback) the framework's own
//! `android.media.session.MediaSession` with a MediaStyle notification and a `mediaPlayback` foreground service, no
//! AndroidX (stage 21: this library's `:kompoz-media-session` Gradle module), or with the `media3` feature Media3's
//! `MediaLibrarySession` with its notification and the browsable library (`:kompoz-media-session-media3`, the umbrella's
//! `media-exoplayer` or `media-session-media3` turning it on); on the web the browser's `navigator.mediaSession`. This
//! library sets Android's and the web's as the platform starts (its hooks: it registers itself as it is linked);
//! elsewhere the desktop's is used.
//!
//! The latest open binding is the app's active session ([`active_media_session`]): what KompozR's own controls follow
//! and drive where it draws them itself (the desktop's picture-in-picture window, as Android's system does from the
//! app's `MediaSession`).
//!
//! Beside the player, a browsable library of the app's media ([`MediaLibraryEffect`], [`library`]'s): what Android
//! Auto and the system's other media browsers show and play (Media3's session only: [`is_media_library_available`]).

#![allow(non_snake_case)]

mod active;
// (stage 20 WP2: the platforms' sessions, kompoz-platform's until then)
pub mod android;
mod binding;
mod desktop;
pub mod library;
mod session;
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub mod web;

pub use active::{ActiveMediaSession, active_media_session};
pub use binding::{MediaSessionBinding, MediaSessionEffect, state_of};
pub use desktop::DesktopMediaSession;
pub use library::{
    LibraryContentStyle, LibraryItem, LibraryPlayRequest, MediaLibraryBinding, MediaLibraryEffect, NoMediaLibrary,
    PlatformMediaLibrary, PlatformMediaLibraryFactory, is_media_library_available, platform_media_library,
    set_platform_media_library_factory,
};
pub use session::{
    PlatformMediaSession, PlatformMediaSessionFactory, SessionCommand, SessionCommandSeekBy, SessionCommandSeekTo,
    SessionState, is_media_session_available, platform_media_session, set_platform_media_session_factory,
};

// (the playback a session shows: media-engine's, as Nucleus's media-session's API names it)
pub use kompoz_media_engine::MediaPlaybackState;

/// What an app writes with.
pub mod prelude {
    pub use crate::{
        LibraryContentStyle, LibraryItem, LibraryPlayRequest, MediaLibraryBinding, MediaLibraryEffect,
        MediaSessionBinding, MediaSessionEffect, PlatformMediaLibrary, PlatformMediaSession, SessionCommand,
        SessionState, is_media_library_available, is_media_session_available, platform_media_library,
        platform_media_session,
    };
}

// (stage 20) A KompozR library: Android's session (its natives as the app's library loads, the app's context as the
// runtime starts) and the web's, set by its hooks.
#[cfg(target_os = "android")]
fn jni_load(load: &kompoz_platform_sys::library::JniLoad) {
    android::load(&load.env());
}

fn start(start: &kompoz_platform_sys::library::Start) {
    #[cfg(target_os = "android")]
    if let Some((env, context)) = start.android_context() {
        android::attach(&env, context);
    }
    #[cfg(all(target_family = "wasm", target_os = "unknown"))]
    if start.platform == kompoz_platform_sys::library::PlatformKind::Web {
        web::start();
    }
    let _ = start;
}

/// The app's active session as the core's media controls show it (the desktop's picture-in-picture window's):
/// kompoz_platform::backend's provider.
fn active_media() -> Option<kompoz_platform::backend::ActiveMedia> {
    use kompoz_platform::backend::{ActiveMedia, ActiveMediaState, MediaCommand};
    let session = active_media_session()?;
    let state = ActiveMediaState {
        playing: session.is_playing(),
        has_previous: session.has_previous(),
        has_next: session.has_next(),
    };
    let send = std::rc::Rc::new(move |command: MediaCommand| {
        session.send(match command {
            MediaCommand::Previous => SessionCommand::Previous,
            MediaCommand::Play => SessionCommand::Play,
            MediaCommand::Pause => SessionCommand::Pause,
            MediaCommand::Next => SessionCommand::Next,
        })
    });
    Some(ActiveMedia { state, send })
}

/// The active session the core's media controls' (kompoz_platform::backend's provider), once: as the library is
/// registered (a platform starting), and as a binding first opens (a test rule's composition, no platform started).
pub(crate) fn provide_active_media() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| kompoz_platform::backend::set_active_media_provider(Some(active_media)));
}

/// Linked: the active session the core's media controls' (on every platform, before any starts).
fn register() {
    provide_active_media();
}

#[cfg(target_os = "android")]
kompoz_platform_sys::library!(
    kompoz_platform_sys::library::Library::new("kompoz-media-session")
        .on_register(register)
        .on_jni_load(jni_load)
        .on_start(start)
);
#[cfg(not(target_os = "android"))]
kompoz_platform_sys::library!(
    kompoz_platform_sys::library::Library::new("kompoz-media-session").on_register(register).on_start(start)
);

// (stage 17 K10) Kotlin's `toString()` of the crate's enums, generated by `cargo xtask kotlin-index`.
mod kotlin_names;
