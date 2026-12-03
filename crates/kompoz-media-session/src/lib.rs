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
//! Each platform's own session ([`platform_media_session`]): on the desktop kompoz-media-control's service (MPRIS on
//! Linux, System Media Transport Controls on Windows, Now Playing on macOS: one per app, the latest binding's); on
//! Android a `MediaSession` of the framework's with its media notification (kompoz-platform's, through the
//! `:kompoz-media` Gradle module); on the web the browser's `navigator.mediaSession`. kompoz-platform sets Android's
//! and the web's as it starts; elsewhere the desktop's is used.

#![allow(non_snake_case)]

mod binding;
mod desktop;
mod session;

pub use binding::{MediaSessionBinding, MediaSessionEffect, state_of};
pub use desktop::DesktopMediaSession;
pub use session::{
    PlatformMediaSession, PlatformMediaSessionFactory, SessionCommand, SessionCommandSeekBy, SessionCommandSeekTo,
    SessionState, platform_media_session, set_platform_media_session_factory,
};

// (the playback a session shows: media-engine's, as Nucleus's media-session's API names it)
pub use kompoz_media_engine::MediaPlaybackState;

/// What an app writes with.
pub mod prelude {
    pub use crate::{
        MediaSessionBinding, MediaSessionEffect, PlatformMediaSession, SessionCommand, SessionState,
        platform_media_session,
    };
}
