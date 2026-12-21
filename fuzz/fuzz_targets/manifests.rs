//! Adaptive streaming's manifests, as a server sends them: HLS playlists (master and media), DASH MPDs (their
//! durations, dates and URL templates) and Smooth Streaming manifests; any text is a presentation or an error,
//! never a panic. Each parser is given every input (each refuses what isn't its own quickly).
#![no_main]

use kompoz_media_engine::streaming::StreamTrack;
use libfuzzer_sys::fuzz_target;

const URL: &str = "https://example.com/media/stream/manifest";

fuzz_target!(|data: &[u8]| {
    let Some(text) = kompoz_fuzz::text(data) else { return };
    let _ = kompoz_media_hls::parse_master(text, URL);
    let mut track = StreamTrack::default();
    let _ = kompoz_media_hls::parse_media(text, URL, &mut track);
    // (A live playlist read again: the times kept from the first read.)
    let _ = kompoz_media_hls::parse_media(text, URL, &mut track);
    let _ = kompoz_media_dash::parse_mpd(text, URL, 1_700_000_000_000);
    let _ = kompoz_media_dash::parse_duration(text);
    let _ = kompoz_media_dash::parse_date_time(text);
    let _ = kompoz_media_dash::expand_template(text, "v1", 800_000, u64::MAX, 1 << 40);
    let _ = kompoz_media_smoothstreaming::parse_manifest(text, URL);
});
