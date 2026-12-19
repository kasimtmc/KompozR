//! The media session on the web (kompoz-media-session's platform session; Nucleus's webMain `WebMediaSession`): the
//! browser's `navigator.mediaSession` — what plays shown by the browser's media controls and the OS's (media keys,
//! the lock screen, a headset, the tab's media hub), their actions sent back. The page's side is session.js's (this library's JavaScript module) (its
//! `session…` calls); the actions come back as `mediasession` records, handed here by the loop ([`record`]), on the
//! UI thread.

use super::sys;
use crate::{PlatformMediaSession, SessionCommand, SessionState, set_platform_media_session_factory};
use std::cell::RefCell;
use std::rc::Rc;

/// What a seek forward or backward moves by when the browser gives no offset (seconds).
const SKIP_S: f64 = 10.0;

kompoz_runtime::tls::thread_local! {
    /// The commands' receiver of the session listening now (the browser has one session: the latest binding's).
    static LISTENER: RefCell<Option<Rc<dyn Fn(SessionCommand)>>> = const { RefCell::new(None) };
}

/// The browser's session.
struct WebMediaSession;

impl PlatformMediaSession for WebMediaSession {
    fn update(&self, state: &SessionState) {
        sys::session_show(
            state.title.as_deref().unwrap_or(""),
            state.artist.as_deref().unwrap_or(""),
            state.artwork_uri.as_deref().unwrap_or(""),
            state.playing,
            state.position_ms as f64 / 1000.0,
            state.duration_ms as f64 / 1000.0,
        );
    }

    fn start(&self, on_command: Rc<dyn Fn(SessionCommand)>) {
        LISTENER.with(|l| *l.borrow_mut() = Some(on_command));
        sys::session_listen();
    }

    fn release(&self) {
        LISTENER.with(|l| *l.borrow_mut() = None);
        sys::session_clear();
    }
}

/// The command an action of the browser's controls is (`value`: its seek time or offset in seconds, 0 if none).
pub fn command_of(action: &str, value: f64) -> Option<SessionCommand> {
    let ms = |s: f64| (s * 1000.0) as i64;
    let skip = if value > 0.0 { value } else { SKIP_S };
    Some(match action {
        "play" => SessionCommand::Play,
        "pause" => SessionCommand::Pause,
        "stop" => SessionCommand::Stop,
        "nexttrack" => SessionCommand::Next,
        "previoustrack" => SessionCommand::Previous,
        "seekto" => SessionCommand::SeekTo { position_ms: ms(value) },
        "seekforward" => SessionCommand::SeekBy { offset_ms: ms(skip) },
        "seekbackward" => SessionCommand::SeekBy { offset_ms: -ms(skip) },
        _ => return None,
    })
}

/// An action of the browser's controls (a `mediasession` record), told to the session listening.
pub fn record(action: &str, value: f64) {
    let Some(command) = command_of(action, value) else { return };
    if let Some(listener) = LISTENER.with(|l| l.borrow().clone()) {
        listener(command);
    }
}

/// What the browser's media controls show now (for a check: the showcase's): the title, the artist, the artwork's
/// URL, the playback state (`none`, `paused`, `playing`), and the position and duration last given (seconds; none
/// without a position state). None without `navigator.mediaSession`.
pub fn shown() -> Option<Shown> {
    let text = sys::session_state();
    let f: Vec<&str> = text.split('\t').collect();
    if f.len() < 6 {
        return None;
    }
    let num = |s: &str| s.parse::<f64>().ok().filter(|v| *v >= 0.0);
    Some(Shown {
        title: f[0].to_string(),
        artist: f[1].to_string(),
        artwork: f[2].to_string(),
        playback_state: f[3].to_string(),
        position: num(f[4]),
        duration: num(f[5]),
    })
}

/// What the browser's media controls show ([`shown`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub title: String,
    pub artist: String,
    pub artwork: String,
    pub playback_state: String,
    pub position: Option<f64>,
    pub duration: Option<f64>,
}

/// The browser's controls asking for `action` (`play`, `seekto`, …; `value` its seek time or offset in seconds), as
/// the browser calls the session's handler (for a check); whether a handler was there.
pub fn act(action: &str, value: f64) -> bool {
    sys::session_act(action, value)
}

/// The browser's session as the platform's (the platform as it starts).
pub fn install() {
    set_platform_media_session_factory(Some(Rc::new(|| Rc::new(WebMediaSession) as Rc<dyn PlatformMediaSession>)));
}
