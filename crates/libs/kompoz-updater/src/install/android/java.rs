//! KompozUpdater's native side (the library's `android/` module's Kotlin object `dev.kompozr.updater.KompozUpdater`):
//! found as the app's library loads (JNI_OnLoad, on the UI thread: the app's class loader), then called from any
//! thread (the install kind's detection runs on a worker: attached to the VM). The install itself is
//! kompoz-package-installer's.
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use super::AndroidSide;
use kompoz_platform_sys::android::jni::{Env, Global, MethodId, jvalue};
use kompoz_platform_sys::android::{log_error, thread_env};
use std::ffi::CStr;
use std::rc::Rc;
use std::sync::OnceLock;

/// KompozUpdater's class and its static methods.
struct Java {
    class: Global,
    installer: MethodId,
    abis: MethodId,
    open_store: MethodId,
}

// SAFETY: a global reference is valid on every thread (JNI's "global references ... can be used across threads");
// this one is the process's for good (a static, never dropped), so no thread deletes it while another uses it.
unsafe impl Send for Java {}
// SAFETY: as above; its method ids are plain identifiers.
unsafe impl Sync for Java {}

static JAVA: OnceLock<Java> = OnceLock::new();

/// KompozUpdater found (JNI_OnLoad). Not there (the app's Gradle project hasn't the
/// library's module): logged, and the APK copy's updates are the release page's.
pub(crate) fn load(env: &Env<'_>) {
    let found = (|| {
        let class = env.find_class(c"dev/kompozr/updater/KompozUpdater")?;
        let m = |name: &CStr, signature: &CStr| env.static_method(&class, name, signature);
        let java = Java {
            installer: m(c"installer", c"()[B")?,
            abis: m(c"abis", c"()[Ljava/lang/String;")?,
            open_store: m(c"openStore", c"([B)Z")?,
            class: env.new_global(class.object())?,
        };
        Some(java)
    })();
    let Some(java) = found else {
        log_error(
            "kompoz-updater: KompozUpdater isn't there (the app's Gradle project hasn't :kompoz-updater): an APK \
             copy's updates are its release page's",
        );
        return;
    };
    let _ = JAVA.set(java);
}

fn with_java<R>(f: impl FnOnce(&Env<'static>, &Java) -> Option<R>) -> Option<R> {
    f(&thread_env()?, JAVA.get()?)
}

/// The app's installer of record (`getInstallSourceInfo(…).installingPackageName`; `getInstallerPackageName` before
/// Android 11): none where there is none (`adb`) or KompozUpdater isn't there.
pub(crate) fn installer() -> Option<String> {
    with_java(|env, java| {
        let name = env.call_static_object(java.class.object(), java.installer, &[])?;
        env.utf8(name.object())
    })
    .filter(|n| !n.is_empty())
}

/// The device's ABIs, in `Build.SUPPORTED_ABIS`' order (none where KompozUpdater isn't there).
pub(crate) fn abis() -> Option<Vec<String>> {
    with_java(|env, java| {
        let array = env.call_static_object(java.class.object(), java.abis, &[])?;
        env.strings(array.object())
    })
    .filter(|a| !a.is_empty())
}

/// KompozUpdater as the store's hand-off has it (none where it isn't there).
pub(crate) fn side() -> Option<Rc<dyn AndroidSide>> {
    JAVA.get()?;
    Some(Rc::new(JavaSide))
}

struct JavaSide;

impl AndroidSide for JavaSide {
    fn open_store(&self, installer: &str) -> bool {
        with_java(|env, java| {
            let installer = env.new_bytes(installer.as_bytes())?;
            Some(env.call_static_boolean(java.class.object(), java.open_store, &[jvalue::from(installer.object())]))
        })
        .unwrap_or(false)
    }
}
