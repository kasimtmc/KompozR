//! A playback bound to a session (Nucleus's MediaSessionBinding, stateOf, MediaSessionEffect).

#![allow(non_snake_case)]

use crate::session::{PlatformMediaSession, SessionCommand, SessionState, platform_media_session};
use kompoz_coroutines::{CoroutineContext, CoroutineScope, Dispatcher, snapshot_flow};
use kompoz_media_engine::MediaPlaybackState;
use kompoz_runtime::{DisposableEffect, kompozable, on_dispose};
use std::rc::Rc;

/// Seconds are enough for the system's controls, which go on between updates themselves.
const SECOND: i64 = 1_000;

/// [`MediaPlaybackState`] bound to a [`PlatformMediaSession`] until [`close`](Self::close) (Nucleus's
/// `MediaSessionBinding`): the item playing, where it stands and whether it plays go to the system's media controls
/// as they change, their commands come back to the playback.
///
/// The changes are read on the UI thread, where the playback's state lives (Nucleus reads them on
/// `Dispatchers.Default`; KompozR's states are the UI thread's), by a coroutine of its dispatcher.
///
/// Kotlin: `MediaSessionBinding(playback: MediaPlaybackState, session: PlatformMediaSession = platformMediaSession())`
#[derive(Clone)]
pub struct MediaSessionBinding {
    scope: Option<CoroutineScope>,
    session: Rc<dyn PlatformMediaSession>,
    /// (stage 19) Its id among the open bindings: the active session's until a later one opens or it closes.
    active: u64,
}

#[kompoz_runtime::named(type)]
pub fn MediaSessionBinding(
    playback: MediaPlaybackState,
    #[default(platform_media_session())] session: Rc<dyn PlatformMediaSession>,
) -> MediaSessionBinding {
    MediaSessionBinding::new(playback, session)
}

impl MediaSessionBinding {
    /// Binds `playback` to `session` on this thread's dispatcher (the UI thread's host's).
    pub fn new(playback: MediaPlaybackState, session: Rc<dyn PlatformMediaSession>) -> MediaSessionBinding {
        let commanded = playback.clone();
        let active = crate::active::open(playback.clone());
        session.start(Rc::new(move |command| handle(&commanded, command)));
        let scope = Dispatcher::try_main().map(|dispatcher| {
            let scope = CoroutineScope::new_supervisor(&dispatcher, CoroutineContext::new());
            let shown = session.clone();
            let changes = snapshot_flow(move || state_of(&playback)).distinct_until_changed();
            scope.launch(changes.collect(move |state| shown.update(&state)));
            scope
        });
        MediaSessionBinding { scope, session, active }
    }

    /// Stops showing the player and hearing the system's controls.
    pub fn close(&self) {
        if let Some(scope) = &self.scope {
            scope.cancel();
        }
        crate::active::close(self.active);
        self.session.release();
    }
}

/// What a command of the system's controls does to the playback.
pub(crate) fn handle(playback: &MediaPlaybackState, command: SessionCommand) {
    match command {
        SessionCommand::Play => playback.play(),
        SessionCommand::Pause => playback.pause(),
        SessionCommand::Toggle => {
            if playback.is_playing() {
                playback.pause()
            } else {
                playback.play()
            }
        }
        SessionCommand::Stop => playback.stop(),
        SessionCommand::Next => playback.next(),
        SessionCommand::Previous => playback.previous(),
        SessionCommand::SeekTo { position_ms } => playback.seek_to_millis(position_ms),
        SessionCommand::SeekBy { offset_ms } => playback.seek_to_millis(playback.position_ms() + offset_ms),
    }
}

/// What the system's controls are shown of `playback` now (Nucleus's internal `stateOf`): the item's title, else the
/// media's own, else the URI's last segment without its query; the position in whole seconds.
pub fn state_of(playback: &MediaPlaybackState) -> SessionState {
    let playlist = playback.playlist();
    let index = playback.current_index();
    let item = usize::try_from(index).ok().and_then(|i| playlist.get(i));
    let from_uri = || {
        item.map(|i| {
            let last = i.uri.rsplit('/').next().unwrap_or(&i.uri);
            last.split('?').next().unwrap_or(last).to_string()
        })
    };
    SessionState {
        title: item.and_then(|i| i.title.clone()).or_else(|| playback.metadata().title()).or_else(from_uri),
        artist: item.and_then(|i| i.artist.clone()),
        artwork_uri: item.and_then(|i| i.artwork_uri.clone()),
        playing: playback.is_playing(),
        position_ms: playback.position_ms() / SECOND * SECOND,
        duration_ms: playback.duration_ms(),
        has_next: playback.has_next(),
        has_previous: index > 0,
    }
}

/// Shows `playback` in the system's media controls while this is in the composition (a [`MediaSessionBinding`] of
/// the platform's session, closed as it leaves).
///
/// Kotlin: `MediaSessionEffect(playback: MediaPlaybackState)`
#[kompozable]
pub fn MediaSessionEffect(playback: MediaPlaybackState) {
    DisposableEffect(playback.clone(), move || {
        let binding = MediaSessionBinding::new(playback, platform_media_session());
        on_dispose(move || binding.close())
    });
}
