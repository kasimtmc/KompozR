//! The media player's engine where KompozR has none: the headless platform's (every platform has its own since
//! stage 17: GStreamer, Media3, Media Foundation, AVFoundation, the web's `<video>`). It plays nothing and says so —
//! opening a media fails with the library's text for it ([`Strings::video_player_unavailable`](kompoz_ui::strings::Strings),
//! in the app's language) — rather than one pretending to play.

use kompoz_media_engine::engine::{PlaybackEngine, UnavailableEngine, set_playback_engine_factory};
use std::rc::Rc;

/// Sets the engine maker (on the UI thread, as the platform starts): every open fails, saying there is no engine.
/// The text is taken at each open, so it follows `KOMPOZ_LANGUAGE` as the app's texts do.
pub(crate) fn install() {
    set_playback_engine_factory(Some(Rc::new(|_| {
        Rc::new(UnavailableEngine::new(crate::system::app_strings().video_player_unavailable)) as Rc<dyn PlaybackEngine>
    })));
}
