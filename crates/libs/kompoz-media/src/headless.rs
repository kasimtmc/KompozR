//! The media player's engine where the platform has none: the headless platform's (every platform has its own since
//! stage 17: GStreamer, Media3, Media Foundation, AVFoundation, the web's `<video>`). Since stage 18 it plays what
//! KompozR plays by itself, the same on every machine whatever it has installed: a file whose container KompozR
//! reads (Matroska/WebM, MP4, Ogg, IVF; FLAC, MP3, WAV) and whose video is AV1, VP9, VP8 or Theora or whose sound
//! is Opus, Vorbis, FLAC, MPEG audio or PCM, on kompoz-media-engine's own engine (`software_video::SoftwareEngine`:
//! KompozR's demuxers and decoders; the sound decoded and not heard — headless has no output —, on a clock at real
//! time), as the app's extension renderer mode allows. Since stage 19 the other local media (H.264, HEVC, AAC, …: what
//! only a platform decodes) play on the clock (`clocked::ClockedEngine`): their length, picture size and tracks read
//! from their headers, their position moving with the frames, a dark picture of their shape — what an app's headless
//! runs and scripts lay out and step through as on a device. A local file that can't be played fails as ExoPlayer's
//! would (a missing file, a folder, a file the app may not read, a file that is no media: the source's error — its
//! `SourceError`). It has no network: an http(s) URL fails as ExoPlayer's does on a device offline (its
//! `ERROR_CODE_IO_NETWORK_CONNECTION_FAILED`: the network's error, `NetworkError`), what the platform's engines
//! report for a server that isn't there; what is neither (a `data:` or `content:` URI) fails to open with the
//! framework's text for it ([`Strings::video_player_unavailable`](kompoz_ui::strings::Strings), in the app's
//! language).

use kompoz_media_engine::ExtensionRendererMode;
use kompoz_media_engine::clocked::ClockedEngine;
use kompoz_media_engine::engine::{
    EngineConfig, FrameDecoder, PlaybackEngine, PlaybackSession, SessionListener, UnavailableEngine,
    set_platform_playback_engine_factory,
};
use kompoz_media_engine::software_video::SoftwareEngine;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

/// KompozR's own engine for the media it plays, the clock for the other local ones, the unavailable one for the rest.
struct HeadlessEngine {
    software: Option<SoftwareEngine>,
    clocked: Rc<ClockedEngine>,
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
        UnavailableEngine::new(kompoz_platform::system::app_strings().video_player_unavailable)
    }
}

impl PlaybackEngine for HeadlessEngine {
    fn open(
        &self,
        uri: &str,
        listener: SessionListener,
        headers: &BTreeMap<String, String>,
    ) -> Rc<dyn PlaybackSession> {
        if let Some(software) = self.ours(uri) {
            return software.open(uri, listener, headers);
        }
        // (a local file, played or refused with ExoPlayer's kind of why by the clock's engine; an http(s) URL refused
        // by it as on a device offline, unless it was given that media)
        let http = kompoz_media_engine::http::is_http(uri);
        if kompoz_media_engine::http::local_path(uri).is_some() || http || self.clocked.knows(uri, headers) {
            self.clocked.open(uri, listener, headers)
        } else {
            HeadlessEngine::unavailable().open(uri, listener, headers)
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

/// The engine on the clock, decoding its pictures where KompozR's own decoders may.
fn clocked(ours: bool) -> Rc<ClockedEngine> {
    let engine = ClockedEngine::new();
    engine.set_plain_frames(!ours);
    engine
}

/// Sets the engine maker, the process's (as the platform starts: every thread's — a thumbnail decoded on a thread of
/// the app's own is KompozR's own decoders' too). The unavailable engine's text is taken at each open, so it follows
/// `KOMPOZ_LANGUAGE` as the app's texts do.
pub fn install() {
    set_platform_playback_engine_factory(Some(Arc::new(|config: &EngineConfig| {
        let ours = config.extension_renderer_mode != ExtensionRendererMode::OFF;
        let software = ours.then(|| SoftwareEngine::new(config));
        Rc::new(HeadlessEngine { software, clocked: clocked(ours) }) as Rc<dyn PlaybackEngine>
    })));
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_coroutines::Dispatcher;
    use kompoz_media_engine::{InitialPlayerState, MediaPlaybackState, SeekMode, TrackType, VideoPlayerError};
    use std::time::{Duration, Instant};

    fn media(name: &str) -> String {
        format!("{}/tests/media/{name}", env!("CARGO_MANIFEST_DIR"))
    }

    /// Opens `uri` on the headless engine of `mode`, runs it until it is ready or failed: the player.
    fn opened(mode: ExtensionRendererMode, uri: &str) -> (Dispatcher, MediaPlaybackState) {
        let config = EngineConfig { extension_renderer_mode: mode, ..EngineConfig::default() };
        let software = (mode != ExtensionRendererMode::OFF).then(|| SoftwareEngine::new(&config));
        let dispatcher = Dispatcher::new();
        let p = MediaPlaybackState::with_engine(
            Rc::new(HeadlessEngine { software, clocked: clocked(mode != ExtensionRendererMode::OFF) }),
            &dispatcher,
        );
        kompoz_runtime::named_args!(p.open_uri(uri, initializeplayer_state = InitialPlayerState::PAUSE));
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(20) && !p.has_media() && p.error().is_none() {
            dispatcher.run_timers(start.elapsed().as_nanos() as i64);
            std::thread::sleep(Duration::from_millis(5));
        }
        (dispatcher, p)
    }

    /// A local file that can't be opened fails as ExoPlayer's FileDataSource does (Nucleus's mapping of its codes):
    /// missing or a folder, the source's error; an http(s) URL as on a device offline (no network here:
    /// IO_NETWORK_CONNECTION_FAILED), the network's, in both modes; what is neither, the framework's text (no engine
    /// for it). (On the UI thread of the test below: one per process.)
    fn what_cant_be_opened_fails_with_exoplayers_kind_of_error() {
        let missing = std::env::temp_dir().join(format!("kompoz-missing-{}.mkv", std::process::id()));
        let folder = std::env::temp_dir();
        for mode in [ExtensionRendererMode::ON, ExtensionRendererMode::OFF] {
            for (uri, why) in [
                (missing.display().to_string(), "no such file"),
                (format!("file://{}", missing.display()), "no such file"),
                (folder.display().to_string(), "a folder"),
            ] {
                let (_d, p) = opened(mode, &uri);
                assert!(
                    matches!(p.error(), Some(VideoPlayerError::SourceError { ref message }) if message.contains(why)),
                    "{uri} ({mode:?}): {:?}",
                    p.error()
                );
                assert!(!p.has_media());
                p.dispose();
            }
        }
        for (mode, uri) in [
            (ExtensionRendererMode::ON, "http://127.0.0.1:9/clip.mkv"),
            (ExtensionRendererMode::OFF, "https://127.0.0.1:9/clip.webm"),
        ] {
            let (_d, p) = opened(mode, uri);
            assert!(
                matches!(p.error(), Some(VideoPlayerError::NetworkError { ref message }) if message.contains(uri)),
                "{uri} ({mode:?}): {:?}",
                p.error()
            );
            p.dispose();
        }
        let (_d, p) = opened(ExtensionRendererMode::ON, "content://media/external/video/1");
        let unavailable = kompoz_platform::system::app_strings().video_player_unavailable;
        assert!(
            matches!(p.error(), Some(VideoPlayerError::UnknownError { ref message }) if *message == unavailable),
            "neither a file nor a URL: {:?}",
            p.error()
        );
        p.dispose();
    }

    /// (stage 18) The headless platform plays what KompozR decodes itself — AV1, VP9, VP8, Theora, and Vorbis
    /// (Theora's sound here) in the containers it reads — the same on every machine; (stage 19) other local media
    /// (H.264 here), and every media with the mode OFF, on the clock: ready, their size and length known; what is no
    /// media fails as the source's error; thumbnails of its media are decoded.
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
        assert_eq!(p.error(), None, "H.264");
        assert!(p.has_media() && p.video_width() > 0 && p.duration_ms() > 0, "H.264: on the clock");
        p.dispose();
        let (_d, p) = opened(ExtensionRendererMode::OFF, &media("sw-vp9.webm"));
        assert!(p.error().is_none() && p.has_media(), "OFF: on the clock");
        assert_eq!((p.video_width(), p.video_height()), (160, 96));
        p.dispose();
        let text = std::env::temp_dir().join(format!("kompoz-not-media-{}.mp4", std::process::id()));
        std::fs::write(&text, "this is not a media").expect("a file");
        let (_d, p) = opened(ExtensionRendererMode::ON, &text.display().to_string());
        let _ = std::fs::remove_file(&text);
        // (ExoPlayer's PARSING_CONTAINER_UNSUPPORTED: the source's)
        assert!(
            matches!(p.error(), Some(VideoPlayerError::SourceError { ref message }) if message.contains("no media")),
            "no media: {:?}",
            p.error()
        );
        assert!(!p.has_media());
        p.dispose();
        let engine =
            HeadlessEngine { software: Some(SoftwareEngine::new(&EngineConfig::default())), clocked: clocked(true) };
        let decode = engine.frame_decoder().expect("thumbnails");
        let frame = decode(&media("sw-vp9.webm"), 1_000, SeekMode::EXACT, &BTreeMap::new()).expect("a thumbnail");
        assert_eq!((frame.width, frame.height), (160, 96));
        // (stage 20) The frame containing the time, or the key frame nearest it (10 fps, a key frame every 10
        // frames; a white bar 8 × (n + 1) wide on frame n, rows 64 to 87), by KompozR's decoders.
        let frame_number = |rgba: &[u8]| {
            let white = (0..160).take_while(|&x| rgba[(76 * 160 + x) * 4] > 160).count() as i64;
            (white + 4) / 8 - 1
        };
        for clip in ["sw-av1.mkv", "sw-vp9.webm", "sw-vp8.webm", "sw-theora.ogv"] {
            for (ms, mode, want) in [
                (1_250, SeekMode::EXACT, 12),
                (1_250, SeekMode::CLOSEST_SYNC, 10),
                (700, SeekMode::EXACT, 7),
                (700, SeekMode::CLOSEST_SYNC, 10),
                (300, SeekMode::CLOSEST_SYNC, 0),
                (1_900, SeekMode::CLOSEST_SYNC, 10),
            ] {
                let frame = decode(&media(clip), ms, mode, &BTreeMap::new()).expect("a thumbnail");
                assert_eq!((frame.width, frame.height), (160, 96), "{clip}");
                assert_eq!(frame_number(&frame.rgba), want, "{clip} at {ms} ({mode:?})");
            }
        }
        what_cant_be_opened_fails_with_exoplayers_kind_of_error();
    }
}
