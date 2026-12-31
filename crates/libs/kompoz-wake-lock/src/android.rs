//! (stage 21) A wake lock on Android: KompozWakeLock (a Kotlin object of this crate's `android/` module) takes a
//! `PowerManager.newWakeLock(PARTIAL_WAKE_LOCK, "<app>:<reason>")`, acquires it and keeps it under a number, released
//! by that number. The module's manifest asks for `WAKE_LOCK` (a normal permission: granted as the app installs).
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use crate::{HeldWakeLock, WakeLockBackend, WakeLockError};
use kompoz_platform_sys::android::jni::{Env, Global, MethodId, jvalue};
use kompoz_platform_sys::android::{log_error, thread_env};
use std::sync::{Arc, OnceLock};

struct Java {
    class: Global,
    acquire: MethodId,
    release: MethodId,
}

// SAFETY: a global reference is valid on every thread (JNI's "global references ... can be used across threads");
// this one is the process's for good (a static, never dropped).
unsafe impl Send for Java {}
// SAFETY: as above; its method ids are plain identifiers.
unsafe impl Sync for Java {}

static JAVA: OnceLock<Java> = OnceLock::new();

/// KompozWakeLock found (JNI_OnLoad, where the app's classes are); the backend set as the process's.
pub(crate) fn load(env: &Env<'_>) {
    let found = (|| {
        let class = env.find_class(c"dev/kompozr/wake/lock/KompozWakeLock")?;
        Some(Java {
            acquire: env.static_method(&class, c"acquire", c"([B)J")?,
            release: env.static_method(&class, c"release", c"(J)V")?,
            class: env.new_global(class.object())?,
        })
    })();
    let Some(java) = found else {
        log_error("kompoz: KompozWakeLock isn't there: no wake lock");
        return;
    };
    let _ = JAVA.set(java);
    crate::set_wake_lock_backend(Some(Arc::new(PowerManagerLocks)));
}

struct PowerManagerLocks;

/// A wake lock KompozWakeLock holds: its number.
struct Held(i64);

impl HeldWakeLock for Held {}

impl Drop for Held {
    fn drop(&mut self) {
        let (Some(env), Some(java)) = (thread_env(), JAVA.get()) else { return };
        env.call_static_void(java.class.object(), java.release, &[jvalue::from(self.0)]);
    }
}

impl WakeLockBackend for PowerManagerLocks {
    fn is_available(&self) -> bool {
        true
    }

    fn acquire(&self, reason: &str) -> Result<Box<dyn HeldWakeLock>, WakeLockError> {
        let failed = |why: &str| WakeLockError::Failed(why.to_string());
        let env = thread_env().ok_or_else(|| failed("no Java on this thread"))?;
        let java = JAVA.get().ok_or_else(|| failed("KompozWakeLock isn't there"))?;
        let reason = env.new_bytes(reason.as_bytes()).ok_or_else(|| failed("no memory"))?;
        let id = env
            .call_static_long(java.class.object(), java.acquire, &[jvalue::from(reason.object())])
            .ok_or_else(|| failed("PowerManager's wake lock wasn't acquired"))?;
        if id <= 0 {
            return Err(failed("PowerManager's wake lock wasn't acquired (the WAKE_LOCK permission?)"));
        }
        Ok(Box::new(Held(id)))
    }
}
