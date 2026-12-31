//! KompozApk's native side (the library's `android/` module's Kotlin object `dev.kompozr.apk.KompozApk`): found as
//! the app's library loads (JNI_OnLoad, where the app's classes are), the backend set then; called from any thread.
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use crate::{ApkBackend, ApkError, ApkInfo, decode_info};
use kompoz_platform_sys::android::jni::{Env, Global, MethodId, jvalue};
use kompoz_platform_sys::android::{log_error, thread_env};
use std::path::Path;
use std::sync::{Arc, OnceLock};

struct Java {
    class: Global,
    info: MethodId,
    icon: MethodId,
}

// SAFETY: a global reference is valid on every thread (JNI's "global references ... can be used across threads");
// this one is the process's for good (a static, never dropped).
unsafe impl Send for Java {}
// SAFETY: as above; its method ids are plain identifiers.
unsafe impl Sync for Java {}

static JAVA: OnceLock<Java> = OnceLock::new();

/// KompozApk found (JNI_OnLoad); the backend set.
pub(crate) fn load(env: &Env<'_>) {
    let found = (|| {
        let class = env.find_class(c"dev/kompozr/apk/KompozApk")?;
        Some(Java {
            info: env.static_method(&class, c"info", c"([B)[B")?,
            icon: env.static_method(&class, c"icon", c"([BI)[B")?,
            class: env.new_global(class.object())?,
        })
    })();
    let Some(java) = found else {
        log_error("kompoz-apk: KompozApk isn't there (the app's Gradle project hasn't :kompoz-apk): no APK is read");
        return;
    };
    let _ = JAVA.set(java);
    crate::set_apk_backend(Some(Arc::new(PackageManagerApk)));
}

struct PackageManagerApk;

impl ApkBackend for PackageManagerApk {
    fn info(&self, path: &Path, icon_size: Option<u32>) -> Result<ApkInfo, ApkError> {
        use std::os::unix::ffi::OsStrExt;
        let no_answer = || ApkError::Failed("PackageManager didn't answer".into());
        let env = thread_env().ok_or_else(no_answer)?;
        let java = JAVA.get().ok_or(ApkError::Unsupported)?;
        let file = env.new_bytes(path.as_os_str().as_bytes()).ok_or_else(no_answer)?;
        let answer = env.call_static_object(java.class.object(), java.info, &[jvalue::from(file.object())]);
        let bytes = answer.and_then(|a| env.bytes(a.object())).ok_or_else(no_answer)?;
        let icon = match icon_size {
            Some(size) if bytes.starts_with(b"ok\0") => {
                let size = jvalue::from(size.min(1024) as i32);
                env.call_static_object(java.class.object(), java.icon, &[jvalue::from(file.object()), size])
                    .and_then(|a| env.bytes(a.object()))
                    .unwrap_or_default()
            }
            _ => Vec::new(),
        };
        decode_info(&bytes, icon)
    }
}
