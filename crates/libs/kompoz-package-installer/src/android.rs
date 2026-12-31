//! KompozPackageInstaller's native side (the library's `android/` module's Kotlin object
//! `dev.kompozr.packageinstaller.KompozPackageInstaller`): found and its native registered as the app's library loads
//! (JNI_OnLoad, on the UI thread: the app's class loader), the backend set then; called from any thread.
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use crate::session::{Event, deliver};
use crate::{InstallOptions, PackageInstallerBackend};
use kompoz_platform_sys::android::jni::{Env, Global, JNIEnv, JObject, MethodId, jint, jvalue, native};
use kompoz_platform_sys::android::{env, guard, log_error, thread_env};
use std::ffi::{CStr, c_void};
use std::path::Path;
use std::sync::{Arc, OnceLock};

struct Java {
    class: Global,
    can_request_installs: MethodId,
    ask_permission: MethodId,
    install: MethodId,
}

// SAFETY: a global reference is valid on every thread (JNI's "global references ... can be used across threads");
// this one is the process's for good (a static, never dropped), so no thread deletes it while another uses it.
unsafe impl Send for Java {}
// SAFETY: as above; its method ids are plain identifiers.
unsafe impl Sync for Java {}

static JAVA: OnceLock<Java> = OnceLock::new();

/// KompozPackageInstaller found and its native registered (JNI_OnLoad); the backend set. Not there (the app's
/// Gradle project hasn't the library's module): logged, and nothing is installed.
pub(crate) fn load(env: &Env<'_>) {
    let found = (|| {
        let class = env.find_class(c"dev/kompozr/packageinstaller/KompozPackageInstaller")?;
        let m = |name: &CStr, signature: &CStr| env.static_method(&class, name, signature);
        let java = Java {
            can_request_installs: m(c"canRequestInstalls", c"()Z")?,
            ask_permission: m(c"askPermission", c"(I)Z")?,
            install: m(c"install", c"(I[B[BZ)Z")?,
            class: env.new_global(class.object())?,
        };
        let natives = [native(c"nativeOnEvent", c"(III[B)V", native_on_event as *mut c_void)];
        let attached = m(c"attached", c"()V")?;
        env.register_natives(&class, &natives).then_some((java, attached))
    })();
    let Some((java, attached)) = found else {
        log_error(
            "kompoz-package-installer: KompozPackageInstaller isn't there (the app's Gradle project hasn't \
             :kompoz-package-installer): no package is installed",
        );
        return;
    };
    let _ = JAVA.set(java);
    if let Some(java) = JAVA.get() {
        env.call_static_void(java.class.object(), attached, &[]);
    }
    crate::set_package_installer_backend(Some(Arc::new(JavaInstaller)));
}

fn with_java<R>(f: impl FnOnce(&Env<'static>, &Java) -> Option<R>) -> Option<R> {
    f(&thread_env()?, JAVA.get()?)
}

struct JavaInstaller;

impl PackageInstallerBackend for JavaInstaller {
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

    fn install(&self, id: i32, apk: &Path, options: &InstallOptions) -> bool {
        use std::os::unix::ffi::OsStrExt;
        with_java(|env, java| {
            let path = env.new_bytes(apk.as_os_str().as_bytes())?;
            let package = env.new_bytes(options.package_name.as_deref().unwrap_or_default().as_bytes())?;
            let args = [
                jvalue::from(id),
                jvalue::from(path.object()),
                jvalue::from(package.object()),
                jvalue::from(options.require_user_action),
            ];
            Some(env.call_static_boolean(java.class.object(), java.install, &args))
        })
        .unwrap_or(false)
    }
}

/// An install's event (`kind`: a status of PackageInstaller's, or the permission's answer), from the receiver (the
/// main thread) or the session's writer (its own thread).
extern "system" fn native_on_event(raw: *mut JNIEnv, _: JObject, id: jint, kind: jint, status: jint, message: JObject) {
    guard("KompozPackageInstaller.nativeOnEvent", (), || {
        // SAFETY: the env of this native call.
        let env = unsafe { env(raw) };
        let message = env.utf8(message).unwrap_or_default();
        if let Some(event) = Event::of(kind, status, message) {
            deliver(id, event);
        }
    });
}
