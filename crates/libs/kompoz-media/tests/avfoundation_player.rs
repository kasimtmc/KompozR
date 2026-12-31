//! The media player on macOS's engine, AVFoundation, for real: the bundled fixtures (tests/media/, made with FFmpeg:
//! see media_common) played by a `MediaPlaybackState` over `AvEngine`, its clock the real one — readiness and
//! metadata, frames, the position moving and holding, exact and key-frame seeks, a turned picture, the tracks, a
//! subtitle track's cues (3GPP timed text through AVPlayerItemLegibleOutput), an audio track chosen, the end, a native
//! loop, the speed, a playlist going on gaplessly into its next item in the same AVQueuePlayer, errors (a missing
//! file, a file that isn't media, a 404), headers on HTTP requests (a server of the test's own), thumbnails, release.
//! The audio effects and their level, silences skipped (on a WAV made by the test).
//! macOS always has AVFoundation: nothing is skipped there. One thread, in sequence.

// (stage 20) KompozR's own decoders, as an app that added them links them.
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

#[cfg(target_os = "macos")]
#[path = "media_common/mod.rs"]
mod common;

#[cfg(target_os = "macos")]
mod macos {
    use super::common::*;
    use kompoz_media::macos::player::AvEngine;
    use kompoz_media_engine::engine::PlaybackEngine;
    use kompoz_media_engine::*;
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::Duration;

    pub fn engine() -> Rc<dyn PlaybackEngine> {
        Rc::new(AvEngine::new(false))
    }

    pub fn expect() -> Expect {
        Expect { clip: fixtures().join("clip.mp4"), mime: "video/mp4", engine: "AVFoundation" }
    }

    /// The playlist's next item is queued in the player itself: the same session (its video output) plays it,
    /// without loading in between.
    pub fn a_playlist_goes_on_gaplessly() {
        let t = Player::new(engine());
        let p = &t.player;
        let short = fixtures().join("short.mp4").display().to_string();
        let clip = fixtures().join("clip.mp4").display().to_string();
        kompoz_runtime::named_args!(p.set_playlist(
            vec![MediaItem::new(short), MediaItem::new(clip)],
            start_index = 0,
            initializeplayer_state = PLAY
        ));
        assert!(t.until(Duration::from_secs(20), |p| p.has_media() && p.is_playing()), "the first item plays");
        let output = p.video_output().expect("a video output");
        let loaded_again = Rc::new(Cell::new(false));
        let seen = loaded_again.clone();
        assert!(
            t.until(Duration::from_secs(15), move |p| {
                if p.current_index() == 0 && p.is_loading() && p.current_time() > 0.5 {
                    seen.set(true);
                }
                p.current_index() == 1 && (p.video_width(), p.video_height()) == (320, 240)
            }),
            "the second item plays"
        );
        assert!(!loaded_again.get(), "no loading between the items");
        assert_eq!(p.video_output().as_ref(), Some(&output), "the same session went on into it");
        assert!(p.is_playing());
        assert_eq!(p.error(), None);
    }
}

fn main() {
    #[cfg(target_os = "macos")]
    {
        use common::*;
        kompoz_runtime::set_ui_thread();
        let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("kompoz-avfoundation");
        std::fs::create_dir_all(&dir).expect("the test's folder");
        let sx = || streams::StreamExpect {
            engine: "AVFoundation",
            manifests: vec!["hls-master.m3u8", "hls-ts.m3u8", "dash.mpd", "dash-sidx.mpd", "smooth.ism/Manifest"],
            variants: true,
            dash_events: true,
            text: true,
            variants_cap: true,
        };
        // (the formats and the platform's HTTP client, as the platform installs them: what the variants, the events
        // and the bridge are read with)
        common::register_streaming_formats();
        kompoz_media_engine::http::set_media_http(Some(std::sync::Arc::new(kompoz_media::downloads::PlatformHttp)));
        let x = macos::expect;
        let e = macos::engine;
        run(vec![
            (
                "a_media_plays_seeks_and_shows_its_tracks",
                Box::new(move || a_media_plays_seeks_and_shows_its_tracks(e(), &x())),
            ),
            (
                "closest_sync_seeks_land_on_key_frames",
                Box::new(move || closest_sync_seeks_land_on_key_frames(e(), &x())),
            ),
            ("a_turned_picture_shows_upright", Box::new(move || a_turned_picture_shows_upright(e()))),
            // (stage 17 V7) HDR media to the GPU as IOSurfaces (HEVC Main 10 through VideoToolbox; VP9 and AV1
            // where the system decodes them), never RGBA in memory.
            (
                "hdr_media_comes_to_the_gpu_as_decoded",
                Box::new(move || {
                    hdr_media_comes_to_the_gpu_as_decoded(
                        e(),
                        &HdrExpect {
                            clips: vec!["hdr10.mp4", "hlg.mp4"],
                            buffer: |f| matches!(f.buffer, kompoz_media_engine::VideoBuffer::IoSurface { .. }),
                            engine: "AVFoundation",
                        },
                    )
                }),
            ),
            // (stage 17 V9) Log and HDR10+ as the container says; Dolby Vision decoded by AVFoundation itself (MP4
            // only: AVFoundation doesn't open Matroska).
            (
                "advanced_colour_comes_from_the_container",
                Box::new(move || {
                    advanced_colour_comes_from_the_container(
                        e(),
                        &AdvancedExpect { engine: "AVFoundation", dolby_vision_decoder: true, matroska: false },
                    )
                }),
            ),
            ("a_playlist_goes_on_to_its_next_item", Box::new(move || a_playlist_goes_on_to_its_next_item(e(), &x()))),
            ("a_playlist_goes_on_gaplessly", Box::new(macos::a_playlist_goes_on_gaplessly)),
            // (stage 20) The player's tap, what a spectrum analyses: the sound heard at the heard clock
            (
                "the_audio_tap_holds_the_sound_heard",
                Box::new({
                    let dir = dir.clone();
                    move || the_audio_tap_holds_the_sound_heard(e(), &dir)
                }),
            ),
            (
                "audio_effects_change_the_sound_and_its_level",
                Box::new({
                    let dir = dir.clone();
                    move || audio_effects_change_the_sound_and_its_level(e(), &dir)
                }),
            ),
            (
                "silences_are_skipped",
                Box::new({
                    let dir = dir.clone();
                    move || silences_are_skipped(e(), &dir)
                }),
            ),
            (
                "a_media_is_probed_without_playing_it",
                Box::new({
                    let dir = dir.clone();
                    move || {
                        a_media_is_probed_without_playing_it(
                            e(),
                            &dir,
                            &ProbeExpect { engine: "AVFoundation", ts: false, sound_alone: true },
                        )
                    }
                }),
            ),
            ("errors_fall_in_their_kinds", Box::new(move || errors_fall_in_their_kinds(e(), &dir))),
            ("headers_go_with_http_requests", Box::new(move || headers_go_with_http_requests(e(), &x()))),
            ("a_thumbnail_is_the_frame_at_its_time", Box::new(move || a_thumbnail_is_the_frame_at_its_time(e(), &x()))),
            ("released_sessions_stop_at_once", Box::new(move || released_sessions_stop_at_once(e(), &x()))),
            // (stage 17 V6a) Adaptive streams (tests/media/streams/, served by the test): played, their variants as
            // video tracks (a chosen one plays), a DASH manifest's events, a live window; the downloads stored and
            // played offline.
            ("adaptive_streams_play", Box::new(move || streams::adaptive_streams_play(e(), &sx()))),
            // (stage 17 V6d) Pictures' shapes: an anamorphic clip, and variants of three shapes chosen and adapted.
            (
                "an_anamorphic_picture_is_shown_as_wide_as_its_pixels_say",
                Box::new(move || an_anamorphic_picture_is_shown_as_wide_as_its_pixels_say(e())),
            ),
            (
                "hls_variants_show_at_their_own_shapes",
                Box::new(move || streams::every_variant_shows_at_its_own_shape(e(), &sx(), "ar.m3u8")),
            ),
            (
                "dash_variants_show_at_their_own_shapes",
                Box::new(move || streams::every_variant_shows_at_its_own_shape(e(), &sx(), "ar.mpd")),
            ),
            (
                "hls_adaptation_keeps_each_variants_shape",
                Box::new(move || streams::adaptation_keeps_each_variants_shape(e(), &sx(), "ar.m3u8")),
            ),
            (
                "dash_adaptation_keeps_each_variants_shape",
                Box::new(move || streams::adaptation_keeps_each_variants_shape(e(), &sx(), "ar.mpd")),
            ),
            (
                "players_of_other_servers_dont_wait_for_each_other",
                Box::new(move || streams::players_of_other_servers_dont_wait_for_each_other(e(), &sx())),
            ),
            (
                "hls_variants_are_video_tracks",
                Box::new(move || streams::variants_are_video_tracks(e(), &sx(), "hls-master.m3u8")),
            ),
            (
                "dash_variants_are_video_tracks",
                Box::new(move || streams::variants_are_video_tracks(e(), &sx(), "dash.mpd")),
            ),
            ("hls_subtitles_show", Box::new(move || streams::stream_subtitles_show(e(), &sx(), "hls-master.m3u8"))),
            ("dash_events_arrive", Box::new(move || streams::dash_events_arrive(e(), &sx()))),
            ("a_live_stream_has_a_window", Box::new(move || streams::a_live_stream_has_a_window(e(), &sx()))),
            (
                "downloads_store_and_play_offline",
                Box::new(move || {
                    common::register_streaming_formats();
                    kompoz_media_engine::http::set_media_http(Some(std::sync::Arc::new(
                        kompoz_media::downloads::PlatformHttp,
                    )));
                    streams::downloads_store_and_play_offline(
                        e(),
                        &|root| std::sync::Arc::new(kompoz_media_engine::offline::FileDownloads::new(root)),
                        &["hls-master.m3u8", "dash.mpd", "smooth.ism/Manifest"],
                        "dash-sidx.mp4",
                    )
                }),
            ),
        ]);
    }
    #[cfg(not(target_os = "macos"))]
    println!("skipped: AVFoundation's engine is macOS's");
}
