//! The ExoPlayer engine on Android: Media3's ExoPlayer through KompozMediaPlayer ([`player`]), its renderers of
//! KompozR's own decoders (`media3_video`, `media3_sound`) and its downloads (`downloads`). Their natives are
//! registered as the library's JNI hook runs (`JNI_OnLoad`), the engine registered with kompoz-media then, the
//! players given the app's context as the runtime starts.
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

mod downloads;
mod media3_sound;
mod media3_video;
mod player;

// (kompoz-platform-sys's: JNI, the process's VM and the log, as the core's are)
use kompoz_platform_sys::android::{VM, jni, log_error, log_line, media_trace, thread_env};

/// `JNI_OnLoad` (the library's JNI hook, where the app's classes are): KompozMediaPlayer's natives registered and,
/// where it is in the app, the engine registered with kompoz-media (`AndroidEngine::ExoPlayer` and `Auto` play
/// through it then).
pub(crate) fn load(env: &jni::Env<'_>) {
    if player::load(env) {
        kompoz_media::android::register_exoplayer_engine(player::engine);
    }
}

/// The runtime starts (the app's context): the players' context.
pub(crate) fn start(env: &jni::Env<'_>, context: jni::JObject) {
    player::attach(env, context);
}
