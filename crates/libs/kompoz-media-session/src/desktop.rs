//! The desktop's session (Nucleus's `DesktopMediaSession`): kompoz-media-control's service — MPRIS on Linux, System
//! Media Transport Controls on Windows, Now Playing on macOS.

use crate::session::{PlatformMediaSession, SessionCommand, SessionState};
use kompoz_media_control::{
    MediaControlEvent, MediaControlService, MediaMetadata, MediaPlaybackState as ControlState, MediaPlaybackStatus,
};
use std::cell::RefCell;
use std::rc::Rc;

/// Whether the desktop has a media center (kompoz-media-control's service, where it has a backend).
pub(crate) fn available() -> bool {
    MediaControlService::is_available()
}

/// The desktop's media center as a session: one per app on every desktop OS, the latest binding's.
///
/// Kotlin: `DesktopMediaSession`
#[derive(Default)]
pub struct DesktopMediaSession {
    /// The metadata told last: told again only when it changes (a track's id on MPRIS goes with it).
    shown: RefCell<Option<MediaMetadata>>,
}

impl DesktopMediaSession {
    pub fn new() -> DesktopMediaSession {
        DesktopMediaSession::default()
    }
}

impl PlatformMediaSession for DesktopMediaSession {
    fn update(&self, state: &SessionState) {
        let metadata = MediaMetadata {
            title: state.title.clone(),
            artist: state.artist.clone(),
            album: None,
            cover_url: state.artwork_uri.clone(),
            duration: (state.duration_ms > 0).then_some(state.duration_ms),
        };
        if self.shown.borrow().as_ref() != Some(&metadata) {
            MediaControlService::set_metadata(&metadata);
            *self.shown.borrow_mut() = Some(metadata);
        }
        let status = if state.playing { MediaPlaybackStatus::PLAYING } else { MediaPlaybackStatus::PAUSED };
        MediaControlService::set_playback_state(&ControlState { status, position_ms: Some(state.position_ms) });
    }

    fn start(&self, on_command: Rc<dyn Fn(SessionCommand)>) {
        if !MediaControlService::is_available() {
            return;
        }
        // The app's identity first: on Linux it is the MPRIS bus name (org.mpris.MediaPlayer2.<app id>), without
        // which the registration fails and the system's controls never see the player.
        MediaControlService::configure(
            MediaControlService::default_bus_name(),
            MediaControlService::default_display_name(),
        );
        MediaControlService::attach(move |event| {
            let command = match event {
                MediaControlEvent::Play => SessionCommand::Play,
                MediaControlEvent::Pause => SessionCommand::Pause,
                MediaControlEvent::Toggle => SessionCommand::Toggle,
                MediaControlEvent::Stop => SessionCommand::Stop,
                MediaControlEvent::Next => SessionCommand::Next,
                MediaControlEvent::Previous => SessionCommand::Previous,
                MediaControlEvent::SetPosition { position_ms } => SessionCommand::SeekTo { position_ms },
                MediaControlEvent::SeekBy { offset_ms } => SessionCommand::SeekBy { offset_ms },
                // (the volume, a URI, raise and quit: the app's own to hear through the service)
                _ => return,
            };
            on_command(command);
        });
    }

    fn release(&self) {
        MediaControlService::detach();
    }
}
