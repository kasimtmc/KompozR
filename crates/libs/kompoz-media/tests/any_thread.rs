//! (stage 20) A video's thumbnail and a media's probe from any thread, as Android's `MediaMetadataRetriever`: a thread
//! of the app's own polling `load_video_thumbnail` and `probe_media` with a plain `block_on` of its own (no KompozR
//! coroutine, no host) goes through the engine the platform set as it started — the process's — exactly as the UI
//! thread would: the headless platform's (KompozR's own decoders), and on Linux GStreamer's (its pipelines, and a
//! session of its own opened on that thread for what KompozR's reader doesn't tell, timed by the wall clock). Before
//! any platform started such a thread decodes nothing (no stand-in engine), and what KompozR reads itself is still
//! told. GStreamer's part is skipped where it isn't installed, unless `KOMPOZ_GSTREAMER_REQUIRED=1`. One test: the
//! platform's engine is the process's.

// (KompozR's own decoders, as an app that added them links them)
kompoz_media_codec::link_codecs!(
    kompoz_media_codec_av1,
    kompoz_media_codec_vpx,
    kompoz_media_codec_theora,
    kompoz_media_codec_opus,
    kompoz_media_codec_vorbis,
    kompoz_media_codec_flac,
    kompoz_media_codec_mp3,
    kompoz_media_codec_alac,
    kompoz_media_codec_wavpack,
    kompoz_media_codec_ape,
    kompoz_media_codec_dsd,
);

use kompoz_media_engine::{MediaProbe, SeekMode, probe_media, set_platform_playback_engine_factory};
use kompoz_media_player::load_video_thumbnail;
use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};

/// A plain executor: `future` polled on this thread, which sleeps until it is woken.
fn block_on<F: Future>(future: F) -> F::Output {
    struct Unpark(std::thread::Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut cx) {
            return value;
        }
        std::thread::park();
    }
}

fn fixture(name: &str) -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/media").join(name).display().to_string()
}

/// The thumbnail of `uri` at `position_ms` (not scaled: the fixtures are small), asked on a new thread of its own:
/// its size and pixels, or none.
fn thumbnail_on_a_thread(uri: String, position_ms: i64, mode: SeekMode) -> Option<(i32, i32, Vec<u8>)> {
    std::thread::spawn(move || {
        block_on(async move {
            let bitmap =
                kompoz_runtime::named_args!(load_video_thumbnail(uri, position_ms, max_size = 1_000, seek_mode = mode))
                    .await?;
            Some((bitmap.width(), bitmap.height(), bitmap.pixels().to_vec()))
        })
    })
    .join()
    .expect("the thread ends")
}

/// `probe_media(uri)` on a new thread of its own.
fn probe_on_a_thread(uri: String) -> Option<MediaProbe> {
    std::thread::spawn(move || block_on(async move { probe_media(uri).await })).join().expect("the thread ends")
}

/// The frame a picture of tests/media/make-software.sh's fixtures is (a white bar 8 × (n + 1) wide on frame n, rows
/// 64 to 87).
fn frame_number(w: usize, rgba: &[u8]) -> i64 {
    let white = (0..w).take_while(|&x| rgba[(76 * w + x) * 4] > 160).count() as i64;
    (white + 4) / 8 - 1
}

/// The software fixtures' frames as the engine's thumbnails give them on threads of their own, several at once.
fn frames_come_on_threads(engine: &str) {
    let mut threads = Vec::new();
    for name in ["sw-vp9.webm", "sw-vp8.webm", "sw-av1.mkv", "sw-theora.ogv"] {
        for (ms, mode, want) in [(1_250, SeekMode::EXACT, 12), (700, SeekMode::CLOSEST_SYNC, 10)] {
            let uri = fixture(name);
            threads.push((name, ms, std::thread::spawn(move || (thumbnail_on_a_thread(uri, ms, mode), want))));
        }
    }
    for (name, ms, thread) in threads {
        let (frame, want) = thread.join().unwrap();
        let (w, h, rgba) = frame.unwrap_or_else(|| panic!("{engine}: {name} at {ms}: no thumbnail on the thread"));
        assert_eq!((w, h), (160, 96), "{engine}: {name}");
        assert_eq!(frame_number(160, &rgba), want, "{engine}: {name} at {ms}");
    }
}

/// What KompozR's own reader tells of the colour bars (on any thread, any engine or none).
fn assert_clip(probe: Option<MediaProbe>, engine: &str) {
    let clip = probe.unwrap_or_else(|| panic!("{engine}: clip.mp4 probed on a thread"));
    assert_eq!((clip.duration_ms, clip.mime_type.as_deref()), (Some(3000), Some("video/mp4")), "{engine}");
    let video = clip.video.expect("a video");
    assert_eq!((video.width, video.height), (320, 240), "{engine}");
}

#[test]
fn thumbnails_and_probes_come_on_any_thread_from_the_platforms_engine() {
    // (GStreamer's sound, never heard here, into a fake sink: no sound device needed)
    // SAFETY: the test's only thread yet.
    #[cfg(target_os = "linux")]
    unsafe {
        std::env::set_var("KOMPOZ_MEDIA_AUDIO_SINK", "fakeaudiosink")
    };
    // No platform started: such a thread decodes nothing (logged), and KompozR's reader still tells what it reads.
    assert!(thumbnail_on_a_thread(fixture("sw-vp9.webm"), 0, SeekMode::EXACT).is_none());
    assert_clip(probe_on_a_thread(fixture("clip.mp4")), "no platform");
    assert_eq!(probe_on_a_thread(fixture("no-such-file.mp4")), None);

    // The headless platform's engine, as it sets it when it starts: KompozR's own decoders.
    kompoz_media::headless::install();
    frames_come_on_threads("headless");
    // (H.264 is only a platform's to decode: none here, as on the headless UI thread)
    assert!(thumbnail_on_a_thread(fixture("clip.mp4"), 1_400, SeekMode::EXACT).is_none());
    assert_clip(probe_on_a_thread(fixture("clip.mp4")), "headless");
    set_platform_playback_engine_factory(None);

    #[cfg(target_os = "linux")]
    gstreamer();
}

/// Linux's engine as its platform sets it: GStreamer's pipelines for the thumbnails, and a session of GStreamer's
/// opened on the asking thread for what only it tells (an MPEG-TS file's picture size).
#[cfg(target_os = "linux")]
fn gstreamer() {
    if !kompoz_media::linux::player::gstreamer_available() {
        let required = std::env::var("KOMPOZ_GSTREAMER_REQUIRED").is_ok_and(|v| v == "1");
        assert!(!required, "GStreamer is required (KOMPOZ_GSTREAMER_REQUIRED=1)");
        return println!("  (no GStreamer with playbin3: its part skipped)");
    }
    kompoz_media::linux::player::install_media_engine();
    frames_come_on_threads("GStreamer");
    // (the colour bars' H.264, which only GStreamer decodes here: a light bar at the top left)
    let (w, h, rgba) = thumbnail_on_a_thread(fixture("clip.mp4"), 1_400, SeekMode::EXACT).expect("GStreamer's frame");
    assert_eq!((w, h), (320, 240));
    assert!(rgba.chunks(4).take(10).all(|px| px[0] > 150 && px[3] == 255));
    assert_clip(probe_on_a_thread(fixture("clip.mp4")), "GStreamer");
    let ts = probe_on_a_thread(fixture("streams/ts-0.ts")).expect("an MPEG-TS file probed on a thread");
    let video = ts.video.expect("its video");
    assert_eq!((video.width, video.height), (320, 240), "the session's picture size");
    assert_eq!(ts.audio_tracks.len(), 1, "{:?}", ts.audio_tracks);
    set_platform_playback_engine_factory(None);
}
