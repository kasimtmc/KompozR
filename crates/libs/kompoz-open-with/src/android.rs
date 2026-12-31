//! (stage 21) "Open with" on Android: KompozOpenWith (a Kotlin object of this crate's `android/` module) asks
//! PackageManager for the activities that view a file of a type (`ACTION_VIEW`, `queryIntentActivities` with
//! `MATCH_DEFAULT_ONLY`; the default the one `resolveActivity` names), draws an app's icon, starts the activity
//! chosen with the files as `content://` URIs of KompozR's file provider (read permission granted), and the system's
//! chooser (`Intent.createChooser`). How the lists and icons cross JNI is plain Rust, tested on every host.
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![cfg_attr(target_os = "android", allow(unsafe_code))]

use crate::{AppIcon, AppInfo, OpenWithError};

/// KompozOpenWith's texts per app: id, name, whether it is the default (`1`).
pub const APP_FIELDS: usize = 3;

/// The icon size asked for, pixels (Android's launcher icons' 48 dp at xxxhdpi).
pub const ICON_SIZE: i32 = 192;

/// KompozOpenWith's list (per app [`APP_FIELDS`] texts, each ended by a NUL), without icons.
pub fn decode_apps(bytes: &[u8]) -> Vec<AppInfo> {
    let text = String::from_utf8_lossy(bytes);
    let fields: Vec<&str> = text.split('\0').collect();
    fields
        .as_chunks::<APP_FIELDS>()
        .0
        .iter()
        .map(|f| AppInfo { id: f[0].to_string(), name: f[1].to_string(), icon: None, is_default: f[2] == "1" })
        .collect()
}

/// An icon as KompozOpenWith draws it: its width, its height, then its pixels (`Bitmap.getPixels`' ARGB, not
/// premultiplied) — RGBA bytes; none where it isn't one.
pub fn decode_icon(ints: &[i32]) -> Option<AppIcon> {
    let (&w, rest) = ints.split_first()?;
    let (&h, pixels) = rest.split_first()?;
    if w <= 0 || h <= 0 || pixels.len() != (w as usize) * (h as usize) {
        return None;
    }
    let mut rgba = Vec::with_capacity(pixels.len() * 4);
    for &p in pixels {
        let p = p as u32;
        rgba.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8, (p >> 24) as u8]);
    }
    Some(AppIcon::Pixels { width: w as u32, height: h as u32, rgba })
}

/// KompozOpenWith's answer to a start (UTF-8): `ok`, `no such app`, else what failed.
pub fn answer_of(text: &str, app_id: &str) -> Result<(), OpenWithError> {
    match text {
        "ok" => Ok(()),
        "no such app" => Err(OpenWithError::NoSuchApp(app_id.to_string())),
        why => Err(OpenWithError::Failed(why.to_string())),
    }
}

/// Texts joined for KompozOpenWith, each ended by a NUL.
pub fn joined<S: AsRef<str>>(texts: &[S]) -> Vec<u8> {
    let mut out = Vec::new();
    for t in texts {
        out.extend_from_slice(t.as_ref().as_bytes());
        out.push(0);
    }
    out
}

#[cfg(target_os = "android")]
pub(crate) use java::load;

#[cfg(target_os = "android")]
mod java {
    use super::{ICON_SIZE, answer_of, decode_apps, decode_icon, joined};
    use crate::{AppInfo, OpenWithBackend, OpenWithError, OpenWithFeature};
    use kompoz_platform_sys::android::jni::{Env, Global, MethodId, jvalue};
    use kompoz_platform_sys::android::{log_error, thread_env};
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, OnceLock};

    struct Java {
        class: Global,
        apps_for: MethodId,
        icon: MethodId,
        open_with: MethodId,
        choose: MethodId,
    }

    // SAFETY: a global reference is valid on every thread (JNI's "global references ... can be used across
    // threads"); this one is the process's for good (a static, never dropped).
    unsafe impl Send for Java {}
    // SAFETY: as above; its method ids are plain identifiers.
    unsafe impl Sync for Java {}

    static JAVA: OnceLock<Java> = OnceLock::new();

    /// KompozOpenWith found (JNI_OnLoad, where the app's classes are); the backend set as the process's.
    pub(crate) fn load(env: &Env<'_>) {
        let found = (|| {
            let class = env.find_class(c"dev/kompozr/open/with/KompozOpenWith")?;
            Some(Java {
                apps_for: env.static_method(&class, c"appsFor", c"([B[B)[B")?,
                icon: env.static_method(&class, c"icon", c"([BI)[I")?,
                open_with: env.static_method(&class, c"openWith", c"([B[B[B)[B")?,
                choose: env.static_method(&class, c"chooseAppFor", c"([B[B)[B")?,
                class: env.new_global(class.object())?,
            })
        })();
        let Some(java) = found else {
            log_error("kompoz: KompozOpenWith isn't there: no \"open with\"");
            return;
        };
        let _ = JAVA.set(java);
        crate::set_open_with_backend(Some(Arc::new(AndroidApps)));
    }

    fn with_java<R>(f: impl FnOnce(&Env<'static>, &Java) -> Option<R>) -> Option<R> {
        f(&thread_env()?, JAVA.get()?)
    }

    fn path_bytes(p: &Path) -> Vec<u8> {
        p.to_string_lossy().into_owned().into_bytes()
    }

    /// A static method of KompozOpenWith taking byte arrays, its answer's bytes.
    fn call_bytes(method: impl Fn(&Java) -> MethodId, args: &[&[u8]]) -> Option<Vec<u8>> {
        with_java(|env, java| {
            let arrays: Vec<_> = args.iter().map(|a| env.new_bytes(a)).collect::<Option<_>>()?;
            let values: Vec<jvalue> = arrays.iter().map(|a| jvalue::from(a.object())).collect();
            let answer = env.call_static_object(java.class.object(), method(java), &values)?;
            env.bytes(answer.object())
        })
    }

    struct AndroidApps;

    impl OpenWithBackend for AndroidApps {
        fn is_available(&self, feature: OpenWithFeature) -> bool {
            feature != OpenWithFeature::SetDefault
        }

        fn apps_for(&self, path: Option<&Path>, mime_type: &str) -> Result<Vec<AppInfo>, OpenWithError> {
            let path = path.map(path_bytes).unwrap_or_default();
            let bytes = call_bytes(|j| j.apps_for, &[&path, mime_type.as_bytes()])
                .ok_or_else(|| OpenWithError::Failed("PackageManager didn't answer".into()))?;
            let mut apps = decode_apps(&bytes);
            for app in &mut apps {
                app.icon = with_java(|env, java| {
                    let id = env.new_bytes(app.id.as_bytes())?;
                    let ints = env.call_static_object(
                        java.class.object(),
                        java.icon,
                        &[jvalue::from(id.object()), jvalue::from(ICON_SIZE)],
                    )?;
                    decode_icon(&env.ints(ints.object()))
                });
            }
            Ok(crate::default_first(apps))
        }

        fn open_with(&self, app_id: &str, paths: &[PathBuf], mime_types: &[String]) -> Result<(), OpenWithError> {
            let paths: Vec<String> = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
            let answer = call_bytes(|j| j.open_with, &[app_id.as_bytes(), &joined(&paths), &joined(mime_types)])
                .ok_or_else(|| OpenWithError::Failed("the activity couldn't be started".into()))?;
            answer_of(&String::from_utf8_lossy(&answer), app_id)
        }

        fn choose_app_for(&self, path: &Path, mime_type: &str) -> Result<(), OpenWithError> {
            let answer = call_bytes(|j| j.choose, &[&path_bytes(path), mime_type.as_bytes()])
                .ok_or_else(|| OpenWithError::Failed("the chooser couldn't be started".into()))?;
            answer_of(&String::from_utf8_lossy(&answer), "")
        }

        fn set_default_app(&self, _: &str, _: &str) -> Result<(), OpenWithError> {
            Err(OpenWithError::Unsupported)
        }
    }
}
