//! KompozR's media library: the platforms' own media engines behind kompoz-media-engine's contract
//! ([`PlaybackEngine`](kompoz_media_engine::engine::PlaybackEngine)), which the video player (kompoz-media-player),
//! the audio player (kompoz-audio-player), the transformer and the media session play through. Adding this library
//! is what gives an app's players an engine; an app without it builds, links and ships none of it (its players then
//! fail to open with an error saying there is no engine).
//!
//! | Platform | Engine |
//! |---|---|
//! | Linux (Wayland, X11) | GStreamer's `playbin3`, loaded at run time (`linux`) |
//! | Windows | Media Foundation's media engine in frame-server mode, KompozR's own decoders as its transforms (`windows`) |
//! | macOS | AVFoundation's player, its frames through a video output, KompozR's own engine where it decodes nothing (`macos`) |
//! | Web | an HTML `<video>` per session, KompozR's own player (WebCodecs, its decoders in a worker) where the browser decodes nothing, adaptive streams over Media Source Extensions (`web`; its JavaScript the page's as the library is linked) |
//! | Android | KompozR's own engine on the NDK's MediaCodec ([`android`]; its Java side the `:kompoz-media` Gradle module beside this crate, no AndroidX, no Media3); Media3's ExoPlayer where the app adds kompoz-media-exoplayer (the `media-exoplayer` feature), which registers itself here |
//! | headless | KompozR's own engine for what it decodes, the clock for the other local media ([`headless`]) |
//!
//! The library registers itself as it is linked (kompoz-platform-sys's `library!`): its start hook sets the
//! platform's engine as the platform starts, before the first window — the process's, every thread's (a video's
//! thumbnail decoded and a media probed on a thread of the app's own go through it as the UI thread's players do). The umbrella `kompoz` links
//! it; an app on the crates directly names it once: `kompoz_platform::link_libraries!(kompoz_media);`.
//!
//! What every engine shares: the colours a media's container says ([`color`]), its own subtitle tracks
//! (`text`), the desktop's downloads ([`downloads`]).

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub mod android;
// (the desktop's and Android's engines': the web's browser shows a media's colours itself)
#[cfg_attr(not(any(target_os = "linux", windows, target_os = "macos", target_os = "android")), allow(dead_code))]
pub mod color;
pub mod downloads;
pub mod headless;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(windows)]
pub mod windows;
// (stage 20) The own engine's sound on Windows and macOS (stage 21: and Linux's): kompoz-audio's outputs
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
mod sound_output;
// A media's own subtitle tracks read from its container: Windows' engine's (Media Foundation's sources list none) and
// Android's MediaCodec engine's (stage 17 V8: MediaExtractor lists no Matroska subtitles); plain Rust, tested on
// every host.
#[cfg(any(windows, target_os = "android", test))]
#[cfg_attr(not(windows), allow(dead_code))]
pub mod text;
#[cfg(any(all(target_family = "wasm", target_os = "unknown"), all(test, any(target_os = "linux", windows))))]
pub mod web;

// What KompozR's own decoder transform hands Media Foundation, worked out without it: tested on every host.
#[cfg(all(test, not(windows)))]
#[allow(dead_code)]
#[path = "windows/decoder_pack.rs"]
mod windows_decoder_pack_tested_here;

// Where KompozR's own video decoders take over a picture on macOS, worked out without AVFoundation: tested on every
// host.
#[cfg(all(test, not(target_os = "macos")))]
#[allow(dead_code)]
#[path = "macos/software_choice.rs"]
mod macos_software_choice_tested_here;

use kompoz_platform_sys::library::{Library, PlatformKind, Start};

/// The platform's engine set as it starts.
fn start(start: &Start) {
    match start.platform {
        // (No platform media engine here: the same pictures on every machine, whatever it has installed — KompozR's
        // own engine plays the AV1, VP9, VP8 and Theora files it reads, the other local media play on the clock. A
        // test that plays sets its thread's own engine, kompoz_media_engine::test_engine's, which comes before this.)
        PlatformKind::Headless => {
            headless::install();
            // (stage 20) An export draws nothing on the screen: a headless run (an app's UI tests, a server) exports
            // with the machine's own encoders as a windowed one does, unless a test set its own platform.
            #[cfg(target_os = "linux")]
            if kompoz_media_engine::export::export_platform().is_none() {
                kompoz_media_engine::export::set_export_platform(Some(std::sync::Arc::new(linux::LinuxExport)));
            }
            #[cfg(windows)]
            if kompoz_media_engine::export::export_platform().is_none() {
                windows::export::install();
            }
            #[cfg(target_os = "macos")]
            if kompoz_media_engine::export::export_platform().is_none() {
                macos::export::install();
            }
        }
        #[cfg(target_os = "linux")]
        PlatformKind::Wayland | PlatformKind::X11 => linux::player::install_media_engine(),
        // (and the media transformer's exports: the platform's decoders, encoders and muxer)
        #[cfg(windows)]
        PlatformKind::Windows => {
            windows::player::install_media_engine();
            windows::export::install();
        }
        #[cfg(target_os = "macos")]
        PlatformKind::MacOs => {
            macos::player::install_media_engine();
            macos::export::install();
        }
        #[cfg(all(target_family = "wasm", target_os = "unknown"))]
        PlatformKind::Web => web::start(),
        #[cfg(target_os = "android")]
        PlatformKind::Android => {
            if let Some((env, context)) = start.android_context() {
                android::start(&env, context);
            }
        }
        _ => {}
    }
}

/// (stage 20) Its line of `KOMPOZ_INFO=1`'s block: the engine it installed for the started platform.
fn info() -> String {
    if std::env::var_os("KOMPOZ_MEDIA").is_some_and(|v| v == "0") {
        return "media engine: off (KOMPOZ_MEDIA=0)".to_string();
    }
    let engine = match kompoz_platform_sys::library::started_platform() {
        Some(PlatformKind::Headless) => "KompozR's own (AV1, VP9, VP8, Theora), the clock for other local media",
        Some(PlatformKind::Wayland | PlatformKind::X11) => "GStreamer playbin3 (loaded at run time)",
        Some(PlatformKind::Windows) => "Media Foundation's media engine, KompozR's own decoders as its transforms",
        Some(PlatformKind::MacOs) => "AVFoundation, KompozR's own engine where it decodes nothing",
        Some(PlatformKind::Web) => "the browser's <video>, KompozR's own player (WebCodecs) where it decodes nothing",
        #[cfg(target_os = "android")]
        Some(PlatformKind::Android) if android::exoplayer_engine_registered() => {
            "Media3 ExoPlayer (kompoz-media-exoplayer), the NDK's MediaCodec for KompozR's own engine"
        }
        Some(PlatformKind::Android) => {
            "KompozR's own on the NDK's MediaCodec (no ExoPlayer: kompoz-media-exoplayer isn't in the app)"
        }
        _ => "none (no platform started)",
    };
    format!("media engine: {engine}")
}

/// Android's `JNI_OnLoad`: the engines' natives registered.
#[cfg(target_os = "android")]
fn jni_load(load: &kompoz_platform_sys::library::JniLoad) {
    android::load(&load.env());
}

#[cfg(target_os = "android")]
kompoz_platform_sys::library!(Library::new("kompoz-media").on_jni_load(jni_load).on_start(start).on_info(info));
#[cfg(not(target_os = "android"))]
kompoz_platform_sys::library!(Library::new("kompoz-media").on_start(start).on_info(info));

// (stage 20) The unit tests decode with every codec library: linked here, as an app links those it added.
#[cfg(test)]
kompoz_media_codec::link_codecs!(
    kompoz_media_codec_av1,
    kompoz_media_codec_vpx,
    kompoz_media_codec_theora,
    kompoz_media_codec_opus,
    kompoz_media_codec_vorbis,
    kompoz_media_codec_flac,
    kompoz_media_codec_mp3,
);
