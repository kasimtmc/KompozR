use kompoz::media_engine::{CrossfadeCurve, MediaCrossfade, MediaPlaybackState};

// A music player's playlist: its songs joined gaplessly (each file's encoder delay and padding left out: an album
// recorded as one plays as one), or, as the listener asks in the settings, overlapped over their last seconds.
pub fn set_crossfade(player: MediaPlaybackState, seconds: i64) {
    let crossfade =
        (seconds > 0).then_some(MediaCrossfade { duration_ms: seconds * 1000, curve: CrossfadeCurve::EQUAL_POWER });
    player.set_crossfade(crossfade);
}
