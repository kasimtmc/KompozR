//! The media player's engine where the platform has none: the headless platform's (every platform has its own since
//! stage 17: GStreamer, Media3, Media Foundation, AVFoundation, the web's `<video>`). Since stage 18 it plays what
//! KompozR plays by itself, the same on every machine whatever it has installed: a file whose container KompozR
//! reads (Matroska/WebM, MP4, Ogg, IVF; FLAC, MP3, WAV) and whose video is AV1, VP9, VP8 or Theora or whose sound
//! is Opus, Vorbis, FLAC, MPEG audio or PCM, on kompoz-media-engine's own engine (`software_video::SoftwareEngine`:
//! KompozR's demuxers and decoders; the sound decoded and not heard — headless has no output —, on a clock at real
//! time), as the app's extension renderer mode allows. Any other media fails to open
//! with the framework's text for it ([`Strings::video_player_unavailable`](kompoz_ui::strings::Strings), in the
//! app's language) — rather than an engine pretending to play.

use kompoz_media_engine::ExtensionRendererMode;
use kompoz_media_engine::engine::{
    EngineConfig, FrameDecoder, PlaybackEngine, PlaybackSession, SessionListener, UnavailableEngine,
    set_playback_engine_factory,
};
use kompoz_media_engine::software_video::SoftwareEngine;
use std::collections::BTreeMap;
use std::rc::Rc;

/// KompozR's own engine for the media it plays, the unavailable one for the others.
struct HeadlessEngine {
    software: Option<SoftwareEngine>,
}

impl HeadlessEngine {
    /// Whether KompozR's own engine plays `uri` (a local file it reads, with a video or a sound it decodes).
    fn ours(&self, uri: &str) -> Option<&SoftwareEngine> {
        let software = self.software.as_ref()?;
        let path = kompoz_media_engine::http::local_path(uri)?;
        let file = std::fs::File::open(path).ok()?;
        SoftwareEngine::plays_file(Box::new(file)).then_some(software)
    }

    fn unavailable() -> UnavailableEngine {
        UnavailableEngine::new(crate::system::app_strings().video_player_unavailable)
    }
}

impl PlaybackEngine for HeadlessEngine {
    fn open(
        &self,
        uri: &str,
        listener: SessionListener,
        headers: &BTreeMap<String, String>,
    ) -> Rc<dyn PlaybackSession> {
        match self.ours(uri) {
            Some(software) => software.open(uri, listener, headers),
            None => HeadlessEngine::unavailable().open(uri, listener, headers),
        }
    }

    fn frame_decoder(&self) -> Option<FrameDecoder> {
        self.software.as_ref()?.frame_decoder()
    }

    // (whether a media plays is only known per file: probing reads containers, as with no engine)
    fn plays(&self) -> bool {
        false
    }
}

/// Sets the engine maker (on the UI thread, as the platform starts). The unavailable engine's text is taken at each
/// open, so it follows `KOMPOZ_LANGUAGE` as the app's texts do.
pub(crate) fn install() {
    set_playback_engine_factory(Some(Rc::new(|config: &EngineConfig| {
        let ours = config.extension_renderer_mode != ExtensionRendererMode::OFF;
        let software = ours.then(|| SoftwareEngine::new(config));
        Rc::new(HeadlessEngine { software }) as Rc<dyn PlaybackEngine>
    })));
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_coroutines::Dispatcher;
    use kompoz_media_engine::{InitialPlayerState, MediaPlaybackState, TrackType};
    use std::time::{Duration, Instant};

    fn media(name: &str) -> String {
        format!("{}/tests/media/{name}", env!("CARGO_MANIFEST_DIR"))
    }

    /// Opens `uri` on the headless engine of `mode`, runs it until it is ready or failed: the player.
    fn opened(mode: ExtensionRendererMode, uri: &str) -> (Dispatcher, MediaPlaybackState) {
        let config = EngineConfig { extension_renderer_mode: mode, ..EngineConfig::default() };
        let software = (mode != ExtensionRendererMode::OFF).then(|| SoftwareEngine::new(&config));
        let dispatcher = Dispatcher::new();
        let p = MediaPlaybackState::with_engine(Rc::new(HeadlessEngine { software }), &dispatcher);
        kompoz_runtime::named_args!(p.open_uri(uri, initializeplayer_state = InitialPlayerState::PAUSE));
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(20) && !p.has_media() && p.error().is_none() {
            dispatcher.run_timers(start.elapsed().as_nanos() as i64);
            std::thread::sleep(Duration::from_millis(5));
        }
        (dispatcher, p)
    }

    /// (stage 18) The headless platform plays what KompozR decodes itself — AV1, VP9, VP8, Theora, and Vorbis
    /// (Theora's sound here) in the containers it reads — the same on every machine; other media (H.264 here) and every media with the mode OFF fail with
    /// the framework's text, as before; thumbnails of its media are decoded.
    #[test]
    fn kompozr_plays_its_own_codecs_headless() {
        kompoz_runtime::set_ui_thread();
        for clip in ["sw-av1.mkv", "sw-vp9.webm", "sw-vp8.webm", "sw-theora.ogv"] {
            let (_d, p) = opened(ExtensionRendererMode::ON, &media(clip));
            assert_eq!(p.error(), None, "{clip}");
            assert!(p.has_media(), "{clip}");
            assert_eq!((p.video_width(), p.video_height()), (160, 96), "{clip}");
            let video = p.tracks().into_iter().find(|t| t.r#type == TrackType::VIDEO);
            assert!(video.is_some_and(|v| v.playable), "{clip}: {:?}", p.tracks());
            let sound = p.tracks().into_iter().find(|t| t.r#type == TrackType::AUDIO);
            assert!(sound.is_none_or(|s| s.playable && s.selected), "{clip}: {:?}", p.tracks());
            p.dispose();
        }
        let (_d, p) = opened(ExtensionRendererMode::ON, &media("clip.mp4"));
        let unavailable = crate::system::app_strings().video_player_unavailable;
        assert!(format!("{:?}", p.error()).contains(unavailable.as_str()), "H.264: {:?}", p.error());
        assert!(!p.has_media());
        p.dispose();
        let (_d, p) = opened(ExtensionRendererMode::OFF, &media("sw-vp9.webm"));
        assert!(p.error().is_some() && !p.has_media(), "OFF: not played");
        p.dispose();
        let engine = HeadlessEngine { software: Some(SoftwareEngine::new(&EngineConfig::default())) };
        let decode = engine.frame_decoder().expect("thumbnails");
        let frame = decode(&media("sw-vp9.webm"), 1_000, &BTreeMap::new()).expect("a thumbnail");
        assert_eq!((frame.width, frame.height), (160, 96));
    }
}
