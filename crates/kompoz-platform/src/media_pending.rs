//! The media player's engine where KompozR has none: the headless platform's, and the platforms whose own isn't in
//! KompozR yet (stage 17: Android's Media3 with V2, Windows' Media Foundation and macOS's AVFoundation with V3, the
//! web's `<video>` with V4). It plays nothing and says so — opening a media fails with the library's text for it
//! ([`Strings::video_player_unavailable`](kompoz_ui::strings::Strings), in the app's language) — rather than one
//! pretending to play.

use kompoz_media_engine::engine::{PlaybackEngine, UnavailableEngine, set_playback_engine_factory};
use std::rc::Rc;

/// Sets the engine maker (on the UI thread, as the platform starts): every open fails, saying there is no engine.
/// The text is taken at each open, so it follows `KOMPOZ_LANGUAGE` as the app's texts do.
pub(crate) fn install() {
    set_playback_engine_factory(Some(Rc::new(|_| {
        Rc::new(UnavailableEngine::new(crate::system::app_strings().video_player_unavailable)) as Rc<dyn PlaybackEngine>
    })));
}
