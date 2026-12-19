//! (stage 19) The media session the app shows now: the latest open binding's playback, as the system's media center
//! has one per app. What KompozR's own media controls follow and drive where the system's aren't drawn for the app —
//! the desktop's picture-in-picture window (kompoz-platform's), which shows play/pause (and previous/next where the
//! playback has them) from it when the app gives no actions of its own, as Android's system does from the app's
//! `MediaSession`.

use crate::binding::handle;
use crate::session::{SessionCommand, SessionState};
use kompoz_media_engine::MediaPlaybackState;
use kompoz_runtime::{MutableState, mutable_state_of};
use std::cell::{Cell, RefCell};

kompoz_runtime::tls::thread_local! {
    /// The open bindings' playbacks, oldest first, by their ids: the last one is the session shown.
    static OPEN: RefCell<Vec<(u64, MediaPlaybackState)>> = const { RefCell::new(Vec::new()) };
    /// The next binding's id.
    static NEXT_ID: Cell<u64> = const { Cell::new(1) };
    /// Changed as a binding opens or closes: what a composition reading the active session is recomposed by.
    static CHANGES: MutableState<u64> = mutable_state_of(0);
}

/// The session the app shows now ([`active_media_session`]): its playback's state read as the system's controls are
/// told it, and their commands sent to it. Reading it in a composition recomposes it as that state changes.
#[derive(Clone, Debug, PartialEq)]
pub struct ActiveMediaSession {
    playback: MediaPlaybackState,
}

impl ActiveMediaSession {
    /// Whether it plays (the play/pause button's icon).
    pub fn is_playing(&self) -> bool {
        self.playback.is_playing()
    }

    /// Whether it has a next item ([`SessionCommand::Next`] goes somewhere).
    pub fn has_next(&self) -> bool {
        self.playback.has_next()
    }

    /// Whether it has a previous item (as [`SessionState::has_previous`] tells the system's controls).
    pub fn has_previous(&self) -> bool {
        self.playback.current_index() > 0
    }

    /// The whole of what the system's controls are told now.
    pub fn state(&self) -> SessionState {
        crate::state_of(&self.playback)
    }

    /// A command, as the system's controls send theirs.
    pub fn send(&self, command: SessionCommand) {
        handle(&self.playback, command);
    }
}

/// The media session the app shows now — the latest open [`MediaSessionBinding`](crate::MediaSessionBinding)'s
/// (a `MediaSessionEffect` composed), the one before it again as it closes —; none while none is open. Read in a
/// composition, it recomposes it as bindings open and close.
pub fn active_media_session() -> Option<ActiveMediaSession> {
    CHANGES.with(|c| c.get());
    OPEN.with(|o| o.borrow().last().map(|(_, playback)| ActiveMediaSession { playback: playback.clone() }))
}

/// A binding of `playback` opened: the active session, until it closes. Its id.
pub(crate) fn open(playback: MediaPlaybackState) -> u64 {
    crate::provide_active_media();
    let id = NEXT_ID.with(|n| {
        let id = n.get();
        n.set(id + 1);
        id
    });
    OPEN.with(|o| o.borrow_mut().push((id, playback)));
    CHANGES.with(|c| c.set(c.peek() + 1));
    id
}

/// The binding of `id` closed (again: nothing).
pub(crate) fn close(id: u64) {
    let removed = OPEN.with(|o| {
        let mut o = o.borrow_mut();
        let before = o.len();
        o.retain(|(i, _)| *i != id);
        o.len() != before
    });
    if removed {
        CHANGES.with(|c| c.set(c.peek() + 1));
    }
}
