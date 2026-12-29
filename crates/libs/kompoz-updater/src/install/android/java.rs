//! KompozUpdater's native side (the library's `android/` module's Kotlin object `dev.kompozr.updater.KompozUpdater`):
//! found and its native registered as the app's library loads (JNI_OnLoad, on the UI thread: the app's class loader),
//! then called from any thread (the install kind's detection runs on a worker: attached to the VM).
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use super::{AndroidSide, Event, deliver};
use kompoz_platform_sys::android::jni::{Env, Global, JNIEnv, JObject, MethodId, jint, jvalue, native};
use kompoz_platform_sys::android::{env, guard, log_error, thread_env};
use std::ffi::{CStr, c_void};
use std::path::Path;
use std::rc::Rc;
use std::sync::OnceLock;

/// KompozUpdater's class and its static methods.
struct Java {
    class: Global,
    installer: MethodId,
    abis: MethodId,
    can_request_installs: MethodId,
    ask_permission: MethodId,
    install: MethodId,
    open_store: MethodId,
}

// SAFETY: a global reference is valid on every thread (JNI's "global references ... can be used across threads");
// this one is the process's for good (a static, never dropped), so no thread deletes it while another uses it.
unsafe impl Send for Java {}
// SAFETY: as above; its method ids are plain identifiers.
unsafe impl Sync for Java {}

static JAVA: OnceLock<Java> = OnceLock::new();

/// KompozUpdater found and its native registered (JNI_OnLoad). Not there (the app's Gradle project hasn't the
/// library's module): logged, and the APK copy's updates are the release page's.
pub(crate) fn load(env: &Env<'_>) {
    let found = (|| {
        let class = env.find_class(c"dev/kompozr/updater/KompozUpdater")?;
        let m = |name: &CStr, signature: &CStr| env.static_method(&class, name, signature);
        let java = Java {
            installer: m(c"installer", c"()[B")?,
            abis: m(c"abis", c"()[Ljava/lang/String;")?,
            can_request_installs: m(c"canRequestInstalls", c"()Z")?,
            ask_permission: m(c"askPermission", c"(I)Z")?,
            install: m(c"install", c"(I[B)Z")?,
            open_store: m(c"openStore", c"([B)Z")?,
            class: env.new_global(class.object())?,
        };
        let natives = [native(c"nativeOnEvent", c"(III[B)V", native_on_event as *mut c_void)];
        let attached = m(c"attached", c"()V")?;
        env.register_natives(&class, &natives).then_some((java, attached))
    })();
    let Some((java, attached)) = found else {
        log_error(
            "kompoz-updater: KompozUpdater isn't there (the app's Gradle project hasn't :kompoz-updater): an APK \
             copy's updates are its release page's",
        );
        return;
    };
    let _ = JAVA.set(java);
    if let Some(java) = JAVA.get() {
        env.call_static_void(java.class.object(), attached, &[]);
    }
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

/// KompozUpdater as the install has it (none where it isn't there).
pub(crate) fn side() -> Option<Rc<dyn AndroidSide>> {
    JAVA.get()?;
    Some(Rc::new(JavaSide))
}

struct JavaSide;

impl AndroidSide for JavaSide {
    fn can_request_installs(&self) -> bool {
        with_java(|env, java| Some(env.call_static_boolean(java.class.object(), java.can_request_installs, &[])))
            .unwrap_or(false)
    }

    fn ask_permission(&self, id: i32) -> bool {
        with_java(|env, java| {
            Some(env.call_static_boolean(java.class.object(), java.ask_permission, &[jvalue::from(id)]))
        })
        .unwrap_or(false)
    }

    fn install(&self, id: i32, apk: &Path) -> bool {
        use std::os::unix::ffi::OsStrExt;
        with_java(|env, java| {
            let path = env.new_bytes(apk.as_os_str().as_bytes())?;
            let args = [jvalue::from(id), jvalue::from(path.object())];
            Some(env.call_static_boolean(java.class.object(), java.install, &args))
        })
        .unwrap_or(false)
    }

    fn open_store(&self, installer: &str) -> bool {
        with_java(|env, java| {
            let installer = env.new_bytes(installer.as_bytes())?;
            Some(env.call_static_boolean(java.class.object(), java.open_store, &[jvalue::from(installer.object())]))
        })
        .unwrap_or(false)
    }
}

/// An install's event (`kind`: a status of PackageInstaller's, or the permission's answer), from the receiver (the
/// main thread) or the session's writer (its own thread).
extern "system" fn native_on_event(raw: *mut JNIEnv, _: JObject, id: jint, kind: jint, status: jint, message: JObject) {
    guard("KompozUpdater.nativeOnEvent", (), || {
        // SAFETY: the env of this native call.
        let env = unsafe { env(raw) };
        let message = env.utf8(message).unwrap_or_default();
        if let Some(event) = Event::of(kind, status, message) {
            deliver(id, event);
        }
    });
}
