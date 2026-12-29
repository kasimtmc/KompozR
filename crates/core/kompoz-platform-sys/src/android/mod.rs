//! What the Android platform and the KompozR libraries' Android backends share: our own JNI binding ([`jni`]), the
//! NDK's functions ([`ndk`]: the log, the looper, the API level…), the process's VM ([`VM`], set by the platform's
//! `JNI_OnLoad`) and a worker thread's env ([`thread_env`]), the log into logcat ([`log_line`], [`log_error`],
//! [`media_trace`]), the guard every native entry runs in ([`guard`]), KompozContent's `content://` reads
//! ([`content`]), the core HTTP layer's client, KompozHttp ([`http`]: Cronet's `HttpEngine` or
//! HttpURLConnection), and the WebSockets' connection, KompozWebSocket ([`websocket`]: an `SSLSocket`).
//!
//! (`jni` is built on the host's tests too: its own, against a stand-in `JNIEnv`.)

#![cfg_attr(not(target_os = "android"), allow(dead_code))]

#[cfg(target_os = "android")]
pub mod content;
#[cfg(target_os = "android")]
pub mod http;
pub mod jni;
#[cfg(target_os = "android")]
pub mod ndk;
#[cfg(target_os = "android")]
#[cfg(feature = "websocket")]
pub mod websocket;

#[cfg(target_os = "android")]
pub use process::*;

#[cfg(target_os = "android")]
mod process {
    use super::jni::{Env, JNIEnv, Vm};
    use super::ndk;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// The process's VM: `JNI_OnLoad`'s, set by the platform as the app's library loads (kompoz-platform's
    /// `android::on_load`).
    pub static VM: OnceLock<Vm> = OnceLock::new();

    /// The process's VM, once the app's library loaded.
    pub fn vm() -> Option<&'static Vm> {
        VM.get()
    }

    /// A line into logcat (tag "kompoz", info).
    pub fn log_line(message: &str) {
        ndk::log_write(ndk::ANDROID_LOG_INFO, c"kompoz", message);
    }

    /// An error into logcat (tag "kompoz", error).
    pub fn log_error(message: &str) {
        ndk::log_write(ndk::ANDROID_LOG_ERROR, c"kompoz", message);
    }

    /// `KOMPOZ_MEDIA_TRACE=1` (its option file, `kompoz-media-trace`, in the app's files): what the media do and when,
    /// told into logcat.
    static MEDIA_TRACE: AtomicBool = AtomicBool::new(false);

    /// Media tracing on or off (as the app is made, from its option).
    pub fn set_media_trace(on: bool) {
        MEDIA_TRACE.store(on, Ordering::Relaxed);
    }

    /// A line of media tracing into logcat (tag "kompoz"), with `KOMPOZ_MEDIA_TRACE=1` only.
    pub fn media_trace(message: impl FnOnce() -> String) {
        if MEDIA_TRACE.load(Ordering::Relaxed) {
            log_line(&message());
        }
    }

    /// Detaches the thread it belongs to as that ends (one [`thread_env`] attached).
    struct Attached;

    impl Drop for Attached {
        fn drop(&mut self) {
            if let Some(vm) = VM.get() {
                vm.detach();
            }
        }
    }

    kompoz_runtime::tls::thread_local! {
        /// This thread was attached here (none: it was already, as the UI thread is).
        static ATTACHED: std::cell::RefCell<Option<Attached>> = const { std::cell::RefCell::new(None) };
    }

    /// This thread's env, attached first if it isn't (a worker's: detached as the thread ends); none before the app's
    /// library loaded.
    pub fn thread_env() -> Option<Env<'static>> {
        let vm = VM.get()?;
        match vm.env() {
            Some(env) => Some(env),
            None => {
                let env = vm.attach()?;
                ATTACHED.with(|a| *a.borrow_mut() = Some(Attached));
                Some(env)
            }
        }
    }

    /// What a panic caught by [`guard`] does after it is logged: the platform's (the app let go and its activity
    /// finished), set as the library loads.
    static ON_PANIC: OnceLock<fn()> = OnceLock::new();

    /// What a panic caught by [`guard`] does from now on (once: the platform's, as the library loads).
    pub fn set_panic_handler(handler: fn()) {
        let _ = ON_PANIC.set(handler);
    }

    /// `f`, a panic in it caught (`what` names the entry in the log): what every native method Java or the system
    /// calls runs in — a panic unwinding into Java aborts the process without a word. The platform's panic handler
    /// runs ([`set_panic_handler`]: the app let go and its activity finished) and `fallback` is returned to the
    /// caller.
    pub fn guard<R>(what: &str, fallback: R, f: impl FnOnce() -> R) -> R {
        match catch_unwind(AssertUnwindSafe(f)) {
            Ok(r) => r,
            Err(_) => {
                log_error(&format!("kompoz: a panic in {what}: the app ends"));
                if let Some(handler) = ON_PANIC.get() {
                    let _ = catch_unwind(*handler);
                }
                fallback
            }
        }
    }

    /// The env of a native call.
    ///
    /// # Safety
    /// `env` must be the `JNIEnv *` the VM passed to the native method being run.
    #[allow(unsafe_code)]
    pub unsafe fn env<'a>(env: *mut JNIEnv) -> Env<'a> {
        // SAFETY: (the caller's) the current call's env.
        unsafe { Env::from_raw(env) }
    }
}
