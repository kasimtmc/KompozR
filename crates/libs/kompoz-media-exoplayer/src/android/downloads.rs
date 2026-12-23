//! Offline downloads on Android (stage 17 V6a; kompoz-media-engine's `MediaDownloads`, Nucleus's
//! MediaDownloads.android.kt): Media3's `DownloadManager` through KompozMediaDownloads, a Kotlin object of
//! `:kompoz-media-exoplayer` — its own cache in the app's files that nothing evicts, its index Media3's database (the
//! downloads survive the app's restart), HLS, DASH and Smooth Streaming downloaded whole by their Gradle modules'
//! downloaders. A player opening a stored URI reads it through that cache itself (KompozMediaPlayer): there is no
//! stored URI to give the engine here ([`DownloadsBackend::stored_uri`] stays none).
//!
//! The list comes back from Kotlin's main thread as NUL-ended texts (`media3::downloads` reads them), into a state
//! flow the app collects; Media3's manager is made on the first read of it (the downloads of earlier runs listed then),
//! so an app that never downloads never opens the database.
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use super::jni::{Env, Global, JNIEnv, JObject, MethodId, jvalue, native};
use super::{log_line, thread_env};
use crate::media3;
use kompoz_coroutines::{MutableStateFlow, StateFlow};
use kompoz_media_engine::downloads::{DownloadsBackend, MediaDownload, set_downloads_backend};
use kompoz_platform_sys::android::{env, guard};
use std::collections::BTreeMap;
use std::ffi::{CStr, c_void};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

/// KompozMediaDownloads' class and its static methods.
struct Java {
    class: Global,
    start: MethodId,
    download: MethodId,
    pause: MethodId,
    resume: MethodId,
    remove: MethodId,
}

// SAFETY: a global reference is valid on every thread (JNI's "global references ... can be used across threads"),
// this one the process's for good (a static, never dropped); the method ids are plain identifiers. Each call goes
// through the calling thread's own env (attached when it is a worker).
unsafe impl Send for Java {}
// SAFETY: as above.
unsafe impl Sync for Java {}

static JAVA: OnceLock<Java> = OnceLock::new();

/// The downloads as Kotlin last listed them.
fn state() -> &'static MutableStateFlow<Vec<MediaDownload>> {
    static STATE: OnceLock<MutableStateFlow<Vec<MediaDownload>>> = OnceLock::new();
    STATE.get_or_init(|| MutableStateFlow::new(Vec::new()))
}

/// KompozMediaDownloads found and its native registered (JNI_OnLoad, with KompozMediaPlayer), the downloads set as
/// the platform's; without it (an app built against an older `:kompoz-media-exoplayer`) none, said in the log.
pub(super) fn load(env: &Env<'_>) {
    let found = (|| {
        let class = env.find_class(c"dev/kompozr/media/exoplayer/KompozMediaDownloads")?;
        let s = |name: &CStr, signature: &CStr| env.static_method(&class, name, signature);
        let java = Java {
            start: s(c"start", c"()V")?,
            download: s(c"download", c"([B[B)V")?,
            pause: s(c"pause", c"([B)V")?,
            resume: s(c"resume", c"([B)V")?,
            remove: s(c"remove", c"([B)V")?,
            class: env.new_global(class.object())?,
        };
        let natives = [native(c"nativeDownloads", c"([B)V", native_downloads as *mut c_void)];
        env.register_natives(&class, &natives).then_some(java)
    })();
    let Some(java) = found else {
        log_line("kompoz: no KompozMediaDownloads in the app's :kompoz-media-exoplayer: media can't be downloaded");
        return;
    };
    let _ = JAVA.set(java);
    set_downloads_backend(Some(Arc::new(AndroidDownloads { started: AtomicBool::new(false) })));
}

/// `KompozMediaDownloads.<method>(texts…)` from this thread (Kotlin posts to its main thread).
fn call(method: impl FnOnce(&Java) -> MethodId, texts: &[&[u8]]) {
    let (Some(java), Some(env)) = (JAVA.get(), thread_env()) else { return };
    let arrays: Option<Vec<_>> = texts.iter().map(|t| env.new_bytes(t)).collect();
    let Some(arrays) = arrays else { return };
    let args: Vec<jvalue> = arrays.iter().map(|a| jvalue::from(a.object())).collect();
    env.call_static_void(java.class.object(), method(java), &args);
}

/// Media3's downloads, through KompozMediaDownloads.
struct AndroidDownloads {
    /// Whether the manager was asked for (the first read of the list).
    started: AtomicBool,
}

impl AndroidDownloads {
    fn start(&self) {
        if !self.started.swap(true, Ordering::AcqRel) {
            call(|j| j.start, &[]);
        }
    }
}

impl DownloadsBackend for AndroidDownloads {
    fn downloads(&self) -> StateFlow<Vec<MediaDownload>> {
        self.start();
        state().as_state_flow()
    }

    fn download(&self, uri: &str, headers: &BTreeMap<String, String>) {
        self.started.store(true, Ordering::Release);
        call(|j| j.download, &[uri.as_bytes(), &media3::headers_bytes(headers)]);
    }

    fn pause(&self, uri: &str) {
        self.start();
        call(|j| j.pause, &[uri.as_bytes()]);
    }

    fn resume(&self, uri: &str) {
        self.start();
        call(|j| j.resume, &[uri.as_bytes()]);
    }

    fn remove(&self, uri: &str) {
        self.start();
        call(|j| j.remove, &[uri.as_bytes()]);
    }
}

/// The list, from Kotlin's main thread (each change, and every 250 ms while a download runs).
extern "system" fn native_downloads(raw: *mut JNIEnv, _: JObject, list: JObject) {
    guard("KompozMediaDownloads.nativeDownloads", (), || {
        // SAFETY: the env of this native call.
        let env = unsafe { env(raw) };
        state().set_value(media3::downloads(&env.bytes(list).unwrap_or_default()));
    });
}
