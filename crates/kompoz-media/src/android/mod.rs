//! The media engines on Android: Media3's ExoPlayer through KompozMediaPlayer, a Kotlin class of this library's
//! `android/` Gradle module (`:kompoz-media`) ([`player`]), its renderers of KompozR's own decoders (`media3_video`,
//! `media3_sound`) and its downloads (`downloads`); KompozR's own engine on the NDK's MediaCodec (`mediacodec`,
//! stage 17 V8), its video in a native layer where it can (`video_layer_plan`). Their natives are registered as the
//! library's JNI hook runs (`JNI_OnLoad`), the players given the app's context as the runtime starts.
//!
//! What Media3 and the NDK are told and say (`media3`, `ndk_media`) and the layer's plan are plain Rust, built and
//! tested on every host; the rest is Android's alone.
//!
//! An FFI module where it is Android's: what Java and the NDK pass is raw; each `unsafe` block says why it holds.

pub mod media3;
pub mod ndk_media;
pub mod video_layer_plan;

#[cfg(target_os = "android")]
mod downloads;
#[cfg(target_os = "android")]
mod media3_sound;
#[cfg(target_os = "android")]
mod media3_video;
#[cfg(target_os = "android")]
mod mediacodec;
#[cfg(target_os = "android")]
mod player;

// (kompoz-platform-sys's: JNI, the NDK, the process's VM, the log and the natives' guard, as the core's are)
#[cfg(target_os = "android")]
use kompoz_platform_sys::android::{VM, guard, jni, log_error, log_line, media_trace, ndk, thread_env};

/// `JNI_OnLoad` (the library's JNI hook, where the app's classes are): KompozMediaPlayer's and KompozMediaCodecSupport's
/// natives registered, the engine maker set.
#[cfg(target_os = "android")]
pub(crate) fn load(env: &jni::Env<'_>) {
    // (The media player's engine: Media3's ExoPlayer through KompozMediaPlayer; an app without `:kompoz-media` gets an
    // engine saying so.)
    player::load(env);
    // (KompozR's own engine, the NDK's MediaCodec: its Java side, KompozMediaCodecSupport.)
    mediacodec::load(env);
}

/// The runtime starts (the app's context, its JNI env): the players' context and the MediaCodec engine's
/// `asset:///` media read through the app's asset manager.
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
    player::attach(env, context);
}
