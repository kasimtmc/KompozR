//! KompozR's ExoPlayer engine on Android: Media3's ExoPlayer behind kompoz-media-engine's contract
//! ([`PlaybackEngine`](kompoz_media_engine::engine::PlaybackEngine)), through KompozMediaPlayer, a Kotlin class of
//! this library's `android/` Gradle module (`:kompoz-media-exoplayer`, with Media3's ExoPlayer, its data sources and
//! its database). Progressive media as Android's decoders play them, the adaptive streams' Media3 modules beside it
//! (HLS, DASH and Smooth Streaming: kompoz-media-hls, -dash and -smoothstreaming, which depend on this library), its
//! disk cache, the offline downloads (Media3's `DownloadManager`), KompozR's own decoders as its renderers.
//!
//! Stage 20: out of kompoz-media, so that an app with the media library alone carries no AndroidX and no Media3 —
//! KompozR's own engine on the NDK's MediaCodec (kompoz-media's) plays there. Adding this library (the
//! `media-exoplayer` feature of `kompoz`) registers its engine with kompoz-media as the library is linked (its JNI
//! hook, once its Kotlin classes are found in the app): `AndroidEngine::Auto` then means ExoPlayer,
//! `AndroidEngine::MediaCodec` still KompozR's own. The umbrella `kompoz` links it; an app on the crates directly names
//! it once: `kompoz_platform::link_libraries!(kompoz_media_exoplayer);`.
//!
//! Only Android's: elsewhere it builds to [`media3`] alone (plain Rust: what ExoPlayer says and is told, tested on
//! every host) and registers nothing.

pub mod media3;

#[cfg(target_os = "android")]
mod android;

/// Android's `JNI_OnLoad`: the engine's natives registered and, where its classes are in the app, the engine
/// registered with kompoz-media.
#[cfg(target_os = "android")]
fn jni_load(load: &kompoz_platform_sys::library::JniLoad) {
    android::load(&load.env());
}

/// The platform starts: the players' context (the app's).
#[cfg(target_os = "android")]
fn start(start: &kompoz_platform_sys::library::Start) {
    if let Some((env, context)) = start.android_context() {
        android::start(&env, context);
    }
}

#[cfg(target_os = "android")]
kompoz_platform_sys::library!(
    kompoz_platform_sys::library::Library::new("kompoz-media-exoplayer").on_jni_load(jni_load).on_start(start)
);
#[cfg(not(target_os = "android"))]
kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-media-exoplayer"));
