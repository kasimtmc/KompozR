//! (stage 19) Run-time permissions on Android: KompozPermissions (a Kotlin object of this crate's `android/` module)
//! reads them, asks for several at once from a transparent activity (all files access from its settings page) and
//! opens the app's settings page; the camera's and the notifications' permissions are asked through it too. What its
//! codes mean, and a list of names as it crosses JNI, are plain Rust, tested on every host. Its calls come from any
//! thread (attached to the VM); its answers on the UI thread.
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![cfg_attr(target_os = "android", allow(unsafe_code))]

use kompoz_ui::permissions::PermissionStatus;

/// What KompozPermissions' codes say.
pub fn status_of(code: i32) -> PermissionStatus {
    match code {
        0 => PermissionStatus::Granted,
        1 => PermissionStatus::NotDetermined,
        2 => PermissionStatus::Denied,
        3 => PermissionStatus::DeniedPermanently,
        _ => PermissionStatus::Unavailable,
    }
}

/// Names as KompozPermissions takes a list: each ended by a NUL (one empty or with a NUL in it, which can't be a
/// permission's, as a name no manifest declares: unavailable, in its place).
pub fn encode_names(names: &[String]) -> Vec<u8> {
    let mut out = Vec::new();
    for n in names {
        let valid = !n.contains('\0') && !n.is_empty();
        out.extend(if valid { n.as_bytes() } else { b"dev.kompozr.invalid".as_slice() });
        out.push(0);
    }
    out
}

/// An answer's codes as statuses: none for an interrupted request (no codes, or not one each).
pub fn answer_of(codes: &[i32], asked: usize) -> Option<Vec<PermissionStatus>> {
    (codes.len() == asked && asked > 0).then(|| codes.iter().map(|&c| status_of(c)).collect())
}

#[cfg(target_os = "android")]
pub(super) use java::{load, request_on_ui};

#[cfg(target_os = "android")]
mod java {
    use super::{answer_of, encode_names, status_of};
    use crate::android::jni::{Env, Global, JNIEnv, JObject, MethodId, jlong, jvalue, native};
    use crate::android::log_error;
    use crate::android::natives::{env, guard};
    use crate::android::network::thread_env;
    use kompoz_ui::permissions::{PermissionAnswer, PermissionStatus, PlatformPermissions};
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicI64, Ordering};
    use std::sync::{Arc, Mutex, OnceLock};

    /// KompozPermissions' class and its static methods.
    struct Java {
        class: Global,
        status: MethodId,
        request: MethodId,
        open_settings: MethodId,
    }

    // SAFETY: a global reference is valid on every thread (JNI's "global references ... can be used across
    // threads"); this one is the process's for good (a static, never dropped), so no thread deletes it while another
    // uses it.
    unsafe impl Send for Java {}
    // SAFETY: as above; its method ids are plain identifiers.
    unsafe impl Sync for Java {}

    static JAVA: OnceLock<Java> = OnceLock::new();
    /// The requests waiting for their answers: how many permissions each asked, where its answer goes.
    static ASKED: Mutex<Vec<(jlong, usize, PermissionAnswer)>> = Mutex::new(Vec::new());
    /// The settings pages open, what their closing tells.
    static SETTINGS: Mutex<Vec<(jlong, Box<dyn FnOnce() + Send>)>> = Mutex::new(Vec::new());
    static NEXT: AtomicI64 = AtomicI64::new(1);

    /// KompozPermissions found and its natives registered (JNI_OnLoad, on the UI thread); the app's permissions set as
    /// the process's. Logged if it isn't there.
    pub(in crate::android) fn load(env: &Env<'_>) {
        let found = (|| {
            let class = env.find_class(c"dev/kompozr/KompozPermissions")?;
            let m = |name: &std::ffi::CStr, signature: &std::ffi::CStr| env.static_method(&class, name, signature);
            let java = Java {
                status: m(c"status", c"([B)I")?,
                request: m(c"request", c"(J[B)V")?,
                open_settings: m(c"openSettings", c"(J)Z")?,
                class: env.new_global(class.object())?,
            };
            let natives = [
                native(c"nativeOnResult", c"(J[I)V", native_on_result as *mut c_void),
                native(c"nativeOnSettingsClosed", c"(J)V", native_on_settings_closed as *mut c_void),
            ];
            env.register_natives(&class, &natives).then_some(java)
        })();
        let Some(java) = found else {
            log_error("kompoz: KompozPermissions isn't there: no run-time permissions");
            return;
        };
        let _ = JAVA.set(java);
        kompoz_ui::permissions::set_permissions_backend(Some(Arc::new(AndroidPermissions)));
    }

    fn with_java<R>(f: impl FnOnce(&Env<'static>, &Java) -> Option<R>) -> Option<R> {
        f(&thread_env()?, JAVA.get()?)
    }

    /// `permission`'s status now (Unavailable without KompozPermissions).
    fn status_now(permission: &str) -> PermissionStatus {
        with_java(|env, java| {
            let name = env.new_bytes(permission.as_bytes())?;
            env.call_static_int(java.class.object(), java.status, &[jvalue::from(name.object())])
        })
        .map_or(PermissionStatus::Unavailable, status_of)
    }

    /// Asks for `permissions`, `done` given each one's status on the UI thread (where KompozPermissions' answers come):
    /// for what lives on it (the camera's answer).
    pub(in crate::android) fn request_on_ui(
        permissions: Vec<String>,
        done: impl FnOnce(Vec<PermissionStatus>) + Send + 'static,
    ) {
        let asked = permissions.clone();
        AndroidPermissions.request(
            &permissions,
            PermissionAnswer::new(move |given| {
                done(given.unwrap_or_else(|| asked.iter().map(|p| status_now(p)).collect()));
            }),
        );
    }

    struct AndroidPermissions;

    impl PlatformPermissions for AndroidPermissions {
        fn status(&self, permission: &str) -> PermissionStatus {
            status_now(permission)
        }

        fn request(&self, permissions: &[String], answer: PermissionAnswer) {
            let request = NEXT.fetch_add(1, Ordering::Relaxed);
            ASKED.lock().unwrap_or_else(|e| e.into_inner()).push((request, permissions.len(), answer));
            let asked = with_java(|env, java| {
                let names = env.new_bytes(&encode_names(permissions))?;
                let args = [jvalue::from(request), jvalue::from(names.object())];
                env.call_static_void(java.class.object(), java.request, &args).then_some(())
            });
            if asked.is_none()
                && let Some((_, _, answer)) = take(request)
            {
                answer.interrupted();
            }
        }

        fn open_app_settings(&self, closed: Box<dyn FnOnce() + Send>) -> bool {
            let request = NEXT.fetch_add(1, Ordering::Relaxed);
            SETTINGS.lock().unwrap_or_else(|e| e.into_inner()).push((request, closed));
            let opened = with_java(|env, java| {
                Some(env.call_static_boolean(java.class.object(), java.open_settings, &[jvalue::from(request)]))
            })
            .unwrap_or(false);
            if !opened {
                take_settings(request);
            }
            opened
        }
    }

    fn take(request: jlong) -> Option<(jlong, usize, PermissionAnswer)> {
        let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
        let at = asked.iter().position(|(r, _, _)| *r == request)?;
        Some(asked.remove(at))
    }

    fn take_settings(request: jlong) -> Option<Box<dyn FnOnce() + Send>> {
        let mut open = SETTINGS.lock().unwrap_or_else(|e| e.into_inner());
        let at = open.iter().position(|(r, _)| *r == request)?;
        Some(open.remove(at).1)
    }

    /// A request's answer: each permission's code, in their order (none: interrupted).
    extern "system" fn native_on_result(raw: *mut JNIEnv, _: JObject, request: jlong, codes: JObject) {
        guard("KompozPermissions.nativeOnResult", (), || {
            // SAFETY: the env of this native call.
            let env = unsafe { env(raw) };
            let codes = env.ints(codes);
            if let Some((_, asked, answer)) = take(request) {
                match answer_of(&codes, asked) {
                    Some(statuses) => answer.give(statuses),
                    None => answer.interrupted(),
                }
            }
        });
    }

    /// The app's settings page closed.
    extern "system" fn native_on_settings_closed(_: *mut JNIEnv, _: JObject, request: jlong) {
        guard("KompozPermissions.nativeOnSettingsClosed", (), || {
            if let Some(closed) = take_settings(request) {
                closed();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_codes_cross_jni() {
        let names = vec!["android.permission.CAMERA".to_string(), "bad\0name".into(), String::new(), "x".into()];
        assert_eq!(encode_names(&names), b"android.permission.CAMERA\0dev.kompozr.invalid\0dev.kompozr.invalid\0x\0");
        assert_eq!(status_of(0), PermissionStatus::Granted);
        assert_eq!(status_of(3), PermissionStatus::DeniedPermanently);
        assert_eq!(status_of(9), PermissionStatus::Unavailable);
        assert_eq!(answer_of(&[0, 2], 2), Some(vec![PermissionStatus::Granted, PermissionStatus::Denied]));
        assert_eq!(answer_of(&[], 2), None);
        assert_eq!(answer_of(&[0], 2), None);
    }
}
