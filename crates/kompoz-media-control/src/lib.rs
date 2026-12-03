//! KompozR's media controls of the desktop: the API of Nucleus's media-control (dev.nucleusframework's), the
//! system's media center told what the app plays and its commands heard — Linux's MPRIS on the session bus,
//! Windows' System Media Transport Controls, macOS's Now Playing and remote command center — through the platform's
//! backend (kompoz-platform's, set as it starts: KompozR's own D-Bus client, the `windows` crate's WinRT bindings,
//! objc2 over the MediaPlayer framework).
//!
//! ```ignore
//! MediaControlService::configure(MediaControlService::default_bus_name(), MediaControlService::default_display_name());
//! MediaControlService::attach(move |event| match event {
//!     MediaControlEvent::Toggle => if player.is_playing() { player.pause() } else { player.play() },
//!     MediaControlEvent::SetPosition { position_ms } => player.seek_to_millis(position_ms),
//!     _ => {}
//! });
//! MediaControlService::set_metadata(&MediaMetadata { title: Some("Song".into()), duration: Some(180_000), ..Default::default() });
//! MediaControlService::set_playback_state(&MediaPlaybackState { status: MediaPlaybackStatus::PLAYING, position_ms: Some(0) });
//! ```
//!
//! A media player's whole binding to these (what plays, where, its commands back to the player) is
//! kompoz-media-session's `MediaSessionBinding`, which uses this on the desktop.
//!
//! Unlike Nucleus's JNI bridges, the backends tell their events typed ([`MediaControlEvent`]), not as JSON: the
//! JSON was the bridges' way across JNI, which KompozR's Rust backends don't cross.

#![allow(non_snake_case)]

mod model;
mod queue;
mod service;

pub use model::{MediaControlEvent, MediaMetadata, MediaPlaybackState, MediaPlaybackStatus};
pub use queue::{UiQueue, UiSender};
pub use service::{EventSink, MediaControlBackend, MediaControlService, set_app_identity, set_media_control_backend};
