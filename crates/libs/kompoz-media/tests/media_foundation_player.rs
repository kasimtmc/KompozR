//! The media player on Windows' engine, Media Foundation, for real: the bundled fixtures (tests/media/, made with
//! FFmpeg: see media_common) played by a `MediaPlaybackState` over `MfEngine`, its clock the real one — readiness and
//! metadata, frames, the position moving and holding, exact and key-frame seeks, a turned picture, the tracks, a
//! subtitle track's cues (the Matroska clip's SubRip, read by a source reader), an audio track chosen, the end, a
//! native loop, the speed, a playlist going on to its next item, errors (a missing file, a file that isn't media, a
//! 404), headers on HTTP requests (through the loopback header proxy, to a server of the test's own), thumbnails,
//! release, the audio effects and their level, silences skipped (on a WAV made by the test). Skipped where Media Foundation's media engine can't be made (Windows N without its Media Feature Pack,
//! a server without Media Foundation), unless `KOMPOZ_MEDIA_FOUNDATION_REQUIRED=1`. One thread, in sequence.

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

#[cfg(windows)]
#[path = "media_common/mod.rs"]
mod common;
#[cfg(windows)]
#[path = "media_foundation_player/own_decoders.rs"]
mod own_decoders;

/// The MP4 clip's audio tracks named as the file names them (`udta/name`, UTF-8: Media Foundation's MPEG-4 source
/// reads one character too many of "Français"), the default one (English, the enabled track) playing.
#[cfg(windows)]
fn an_mp4_s_tracks_have_its_own_names(engine: std::rc::Rc<dyn kompoz_media_engine::engine::PlaybackEngine>) {
    use common::*;
    use kompoz_media_engine::TrackType;
    use std::time::Duration;
    let t = Player::new(engine);
    let p = &t.player;
    t.open(&fixtures().join("clip.mp4").display().to_string(), PAUSE);
    assert!(t.until(Duration::from_secs(20), |p| p.tracks().len() >= 4), "tracks {:?}", p.tracks());
    let audio: Vec<_> =
        p.tracks().into_iter().filter(|t| t.r#type == TrackType::AUDIO).map(|t| (t.label, t.selected)).collect();
    assert_eq!(audio, [(Some("English".to_string()), true), (Some("Français".to_string()), false)]);
}

fn main() {
    #[cfg(windows)]
    {
        use common::*;
        use kompoz_media::windows::player::{MfEngine, media_foundation_available};
        use kompoz_media_engine::engine::PlaybackEngine;
        use std::rc::Rc;
        kompoz_runtime::set_ui_thread();
        if !media_foundation_available() {
            if std::env::var("KOMPOZ_MEDIA_FOUNDATION_REQUIRED").is_ok_and(|v| v == "1") {
                eprintln!("Media Foundation is required (KOMPOZ_MEDIA_FOUNDATION_REQUIRED=1): its media engine isn't");
                std::process::exit(1);
            }
            println!("skipped: no Media Foundation media engine");
            return;
        }
        let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("kompoz-media-foundation");
        std::fs::create_dir_all(&dir).expect("the test's folder");
        let e = || Rc::new(MfEngine::new(false)) as Rc<dyn PlaybackEngine>;
        // Both clips: the Matroska one (SubRip) and the MP4 one (timed text; the showcase's clips on Windows are MP4).
        // (KOMPOZ_MEDIA_TEST_CLIP: another clip instead, an MP4 file of the same picture and length — where Media
        // Foundation can't read the bundled ones: wine's, whose sources take only plain files)
        let x = || match std::env::var("KOMPOZ_MEDIA_TEST_CLIP").ok().filter(|v| !v.is_empty()) {
            Some(path) => Expect { clip: path.into(), mime: "video/mp4", engine: "Media Foundation" },
            None => Expect { clip: fixtures().join("clip.mkv"), mime: "video/x-matroska", engine: "Media Foundation" },
        };
        let sx = || streams::StreamExpect {
            engine: "Media Foundation",
            manifests: vec!["hls-master.m3u8", "hls-ts.m3u8", "dash.mpd", "dash-sidx.mpd", "smooth.ism/Manifest"],
            variants: true,
            dash_events: true,
            text: false,
            variants_cap: false,
        };
        // (the formats and the platform's HTTP client, as the platform installs them: what the variants, the events
        // and the bridge are read with)
        common::register_streaming_formats();
        kompoz_media_engine::http::set_media_http(Some(std::sync::Arc::new(kompoz_media::downloads::PlatformHttp)));
        let mp4 = || Expect { clip: fixtures().join("clip.mp4"), mime: "video/mp4", engine: "Media Foundation (MP4)" };
        run(vec![
            (
                "a_media_plays_seeks_and_shows_its_tracks",
                Box::new(move || a_media_plays_seeks_and_shows_its_tracks(e(), &x())),
            ),
            (
                "an_mp4_plays_seeks_and_shows_its_tracks",
                Box::new(move || a_media_plays_seeks_and_shows_its_tracks(e(), &mp4())),
            ),
            ("an_mp4_s_tracks_have_its_own_names", Box::new(move || an_mp4_s_tracks_have_its_own_names(e()))),
            (
                "closest_sync_seeks_land_on_key_frames",
                Box::new(move || closest_sync_seeks_land_on_key_frames(e(), &x())),
            ),
            (
                "closest_sync_seeks_land_on_mp4_key_frames",
                Box::new(move || closest_sync_seeks_land_on_key_frames(e(), &mp4())),
            ),
            ("a_turned_picture_shows_upright", Box::new(move || a_turned_picture_shows_upright(e()))),
            // (stage 17 V7) HDR media to the GPU: shared Direct3D 11 textures (scRGB half floats) where the renderer
            // imports them, else read back into memory; never RGBA copied on the CPU's own (HEVC, VP9 and AV1 where
            // the system has their decoders: a server's may not).
            (
                "hdr_media_comes_to_the_gpu_as_decoded",
                Box::new(move || {
                    hdr_media_comes_to_the_gpu_as_decoded(
                        e(),
                        &HdrExpect {
                            clips: vec!["hdr10.mp4", "vp9-hdr10.webm", "av1-hdr10.mkv"],
                            buffer: |f| match f.buffer {
                                kompoz_media_engine::VideoBuffer::D3D11Texture { .. } => true,
                                kompoz_media_engine::VideoBuffer::Planes { .. } => {
                                    let imports = kompoz_video::video_imports();
                                    println!("  (read back: the renderer's adapter {:?})", imports.d3d11_adapter_luid);
                                    imports.d3d11_adapter_luid.is_none()
                                }
                                _ => false,
                            },
                            engine: "Media Foundation",
                        },
                    )
                }),
            ),
            // (stage 17 V9) Log, Dolby Vision and HDR10+ as the container says (no Dolby Vision decoder on CI's
            // Windows: 8.1 as its HDR10 base, 5 refused).
            (
                "advanced_colour_comes_from_the_container",
                Box::new(move || {
                    advanced_colour_comes_from_the_container(
                        e(),
                        &AdvancedExpect { engine: "Media Foundation", dolby_vision_decoder: false, matroska: true },
                    )
                }),
            ),
            ("a_playlist_goes_on_to_its_next_item", Box::new(move || a_playlist_goes_on_to_its_next_item(e(), &x()))),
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
                            &ProbeExpect { engine: "Media Foundation", ts: true, sound_alone: false },
                        )
                    }
                }),
            ),
            (
                "errors_fall_in_their_kinds",
                Box::new({
                    let dir = dir.clone();
                    move || errors_fall_in_their_kinds(e(), &dir)
                }),
            ),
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
            (
                "hls_audio_choice_outlasts_a_variant_change",
                Box::new(move || streams::an_audio_choice_outlasts_a_variant_change(e(), &sx(), "hls-master.m3u8")),
            ),
            (
                "dash_audio_choice_outlasts_a_variant_change",
                Box::new(move || streams::an_audio_choice_outlasts_a_variant_change(e(), &sx(), "dash.mpd")),
            ),
            ("dash_events_arrive", Box::new(move || streams::dash_events_arrive(e(), &sx()))),
            ("a_live_stream_has_a_window", Box::new(move || streams::a_live_stream_has_a_window(e(), &sx()))),
            // (stage 18) KompozR's own decoders inside the media engine, as each player's mode says.
            ("kompoz_decoders_play_and_seek", Box::new(own_decoders::kompoz_decoders_play_and_seek)),
            ("the_mode_chooses_the_decoder", Box::new(own_decoders::the_mode_chooses_the_decoder)),
            (
                "a_playlist_of_kompoz_decoded_items_goes_on",
                Box::new(own_decoders::a_playlist_of_kompoz_decoded_items_goes_on),
            ),
            (
                "ivf_plays_on_kompoz_engine",
                Box::new({
                    let dir = dir.clone();
                    move || own_decoders::ivf_plays_on_kompoz_engine(&dir)
                }),
            ),
            ("windows_decoders_play_and_seek", Box::new(own_decoders::windows_decoders_play_and_seek)),
            ("kompoz_hdr_frames_come_as_decoded", Box::new(own_decoders::kompoz_hdr_frames_come_as_decoded)),
            ("thumbnails_are_the_frames_shown", Box::new(own_decoders::thumbnails_are_the_frames_shown)),
            (
                "every_layout_shows_as_ffmpeg_converts_it",
                Box::new({
                    let dir = dir.clone();
                    move || own_decoders::every_layout_shows_as_ffmpeg_converts_it(&dir)
                }),
            ),
            (
                "kompoz_sound_decoders_play_and_seek",
                Box::new({
                    let dir = dir.clone();
                    move || own_decoders::kompoz_sound_decoders_play_and_seek(&dir)
                }),
            ),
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
    #[cfg(not(windows))]
    println!("skipped: Media Foundation's engine is Windows'");
}
