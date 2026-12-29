//! The media engine on Android: KompozR's own engine on the NDK's MediaCodec (`mediacodec`, stage 17 V8), its video in
//! a native layer where it can (`video_layer_plan`), its Java side KompozMediaCodecSupport (this library's `android/`
//! Gradle module, `:kompoz-media`: no AndroidX, no Media3). Media3's ExoPlayer is a library of its own (stage 20:
//! kompoz-media-exoplayer, the `media-exoplayer` feature), which registers its engine here as it is linked
//! ([`register_exoplayer_engine`]); `AndroidEngine::Auto` means ExoPlayer's where it is registered, else MediaCodec's.
//! The natives are registered as the library's JNI hook runs (`JNI_OnLoad`), the engine's assets given as the runtime
//! starts.
//!
//! What the NDK says (`ndk_media`), what both engines hand Java (`wire`) and the layer's plan are plain Rust, built and
//! tested on every host; the rest is Android's alone.
//!
//! An FFI module where it is Android's: what Java and the NDK pass is raw; each `unsafe` block says why it holds.

pub mod ndk_media;
pub mod video_layer_plan;
pub mod wire;

#[cfg(target_os = "android")]
mod mediacodec;

// (kompoz-platform-sys's: JNI, the NDK, the process's VM, the log and the natives' guard, as the core's are)
#[cfg(target_os = "android")]
use kompoz_platform_sys::android::{VM, guard, jni, log_error, log_line, media_trace, ndk, thread_env};

#[cfg(target_os = "android")]
pub use exoplayer::{ExoPlayerMaker, exoplayer_engine_registered, register_exoplayer_engine};

/// (stage 20) What kompoz-media-exoplayer's engine takes of KompozR's MediaCodec engine: a picture Media3 doesn't read
/// (Theora's) played by it, the container's colours, the prober and thumbnails, a native layer's window. Not an app's
/// API.
#[cfg(target_os = "android")]
#[doc(hidden)]
pub mod shared {
    pub use super::mediacodec::video_layer::{LayerHolder, holder_of_surface, sink as layer_sink};
    pub use super::mediacodec::{container_color, engine as mediacodec_engine, frame_at, has_own_video, prober};

    /// Java's main thread, where ExoPlayer's sessions live: a job queued there from any thread (the process's
    /// runtime's main queue, run between the looper's other work).
    pub fn main_thread() -> kompoz_media_engine::engine::SessionThread {
        std::sync::Arc::new(|job: Box<dyn FnOnce() + Send>| kompoz_platform::android::runtime::run_on_main_thread(job))
    }
}

/// ExoPlayer's engine as a library registers it (kompoz-media-exoplayer: its natives found in its JNI hook).
#[cfg(target_os = "android")]
mod exoplayer {
    use kompoz_media_engine::engine::{EngineConfig, PlaybackEngine};
    use std::rc::Rc;
    use std::sync::OnceLock;

    /// Makes ExoPlayer's engine for a configuration.
    pub type ExoPlayerMaker = fn(&EngineConfig) -> Rc<dyn PlaybackEngine>;

    static EXOPLAYER: OnceLock<ExoPlayerMaker> = OnceLock::new();

    /// (stage 20) ExoPlayer's engine registered (kompoz-media-exoplayer's JNI hook, once its Kotlin classes are found
    /// in the app): `AndroidEngine::ExoPlayer` and `Auto` play through it from then on. The first registration stays.
    pub fn register_exoplayer_engine(maker: ExoPlayerMaker) {
        let _ = EXOPLAYER.set(maker);
    }

    /// Whether ExoPlayer's engine is registered (kompoz-media-exoplayer linked and its Gradle module in the app).
    pub fn exoplayer_engine_registered() -> bool {
        EXOPLAYER.get().is_some()
    }

    pub(super) fn exoplayer_engine(config: &EngineConfig) -> Option<Rc<dyn PlaybackEngine>> {
        EXOPLAYER.get().map(|make| make(config))
    }
}

/// `JNI_OnLoad` (the library's JNI hook, where the app's classes are): KompozMediaCodecSupport's natives registered,
/// the engine maker set (the process's, every thread's: a thumbnail decoded on a thread of the app's own attaches it
/// to the JVM).
#[cfg(target_os = "android")]
pub(crate) fn load(env: &jni::Env<'_>) {
    use kompoz_media_engine::engine::{
        PlaybackEngine, UnavailableEngine, set_media_http_client, set_platform_playback_engine_factory,
    };
    use kompoz_media_engine::{AndroidEngine, default_android_engine};
    use std::rc::Rc;
    use std::sync::Arc;

    // (The media modules fetch their side files — an http(s) subtitle track's file — with the images' HTTP client,
    // as on the desktops; (stage 20, H1) and their requests — a probe's ranges, a manifest — with the core HTTP
    // layer's, as on the desktops too.)
    set_media_http_client(Some(kompoz_platform_sys::http::http_get));
    kompoz_media_engine::http::set_media_http(Some(Arc::new(crate::downloads::PlatformHttp)));
    // (KompozR's own engine, the NDK's MediaCodec: its Java side, KompozMediaCodecSupport.)
    mediacodec::load(env);
    // (stage 17 V8; stage 20) The engine an app asked for: ExoPlayer's where kompoz-media-exoplayer registered it,
    // else KompozR's own (the NDK's MediaCodec); AndroidEngine::MediaCodec always the latter. Asked for when a player
    // opens: the libraries' JNI hooks have all run by then, in whatever order.
    set_platform_playback_engine_factory(Some(Arc::new(|config: &kompoz_media_engine::engine::EngineConfig| {
        let asked = match config.android_engine {
            AndroidEngine::Auto => default_android_engine(),
            asked => asked,
        };
        match asked {
            AndroidEngine::MediaCodec => mediacodec::engine(config),
            AndroidEngine::Auto => exoplayer::exoplayer_engine(config).unwrap_or_else(|| mediacodec::engine(config)),
            AndroidEngine::ExoPlayer => exoplayer::exoplayer_engine(config).unwrap_or_else(|| {
                Rc::new(UnavailableEngine::new(format!(
                    "{} (ExoPlayer was asked for, but the app doesn't have it: add the kompoz-media-exoplayer library \
                     — the `media-exoplayer` feature of `kompoz` — and its Gradle module `:kompoz-media-exoplayer`)",
                    kompoz_platform::system::app_strings().video_player_unavailable
                ))) as Rc<dyn PlaybackEngine>
            }),
        }
    })));
}

/// The runtime starts (the app's context, its JNI env): the MediaCodec engine's `asset:///` media read through the
/// app's asset manager; without ExoPlayer's engine, the offline downloads say they need it.
#[cfg(target_os = "android")]
pub(crate) fn start(env: &jni::Env<'_>, context: jni::JObject) {
    let assets = env
        .class_of(context)
        .and_then(|class| env.method(&class, c"getAssets", c"()Landroid/content/res/AssetManager;"))
        .and_then(|method| env.call_object(context, method, &[]));
    match assets {
        Some(assets) => mediacodec::set_assets(env, assets.object()),
        None => log_error("kompoz: media: the app's assets couldn't be had: no asset:/// media"),
    }
    if !exoplayer_engine_registered() {
        mediacodec::no_downloads();
    }
}
