//! (stage 21) "Set as wallpaper" on Android: KompozWallpaper (a Kotlin object of this crate's `android/` module) asks
//! `WallpaperManager` whether the app may set a wallpaper (`isWallpaperSupported`, `isSetWallpaperAllowed`) and
//! sets one from the picture's file (`setStream`, `FLAG_SYSTEM`, `FLAG_LOCK` or both). The module's manifest asks
//! for `SET_WALLPAPER` (a normal permission: granted as the app installs).
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use crate::{WallpaperBackend, WallpaperError, WallpaperTarget};
use kompoz_platform_sys::android::jni::{Env, Global, MethodId, jvalue};
use kompoz_platform_sys::android::{log_error, thread_env};
use std::path::Path;
use std::sync::{Arc, OnceLock};

/// `WallpaperManager.FLAG_SYSTEM`, `FLAG_LOCK`.
const FLAG_SYSTEM: i32 = 1;
const FLAG_LOCK: i32 = 2;

/// The flags of a target.
pub(crate) fn flags(target: WallpaperTarget) -> i32 {
    match target {
        WallpaperTarget::Desktop => FLAG_SYSTEM,
        WallpaperTarget::LockScreen => FLAG_LOCK,
        WallpaperTarget::Both => FLAG_SYSTEM | FLAG_LOCK,
    }
}

struct Java {
    class: Global,
    allowed: MethodId,
    set: MethodId,
}

// SAFETY: a global reference is valid on every thread (JNI's "global references ... can be used across threads");
// this one is the process's for good (a static, never dropped).
unsafe impl Send for Java {}
// SAFETY: as above; its method ids are plain identifiers.
unsafe impl Sync for Java {}

static JAVA: OnceLock<Java> = OnceLock::new();

/// KompozWallpaper found (JNI_OnLoad, where the app's classes are); the backend set as the process's.
pub(crate) fn load(env: &Env<'_>) {
    let found = (|| {
        let class = env.find_class(c"dev/kompozr/wallpaper/KompozWallpaper")?;
        Some(Java {
            allowed: env.static_method(&class, c"isAllowed", c"()Z")?,
            set: env.static_method(&class, c"setWallpaper", c"([BI)[B")?,
            class: env.new_global(class.object())?,
        })
    })();
    let Some(java) = found else {
        log_error("kompoz: KompozWallpaper isn't there: no wallpaper");
        return;
    };
    let _ = JAVA.set(java);
    crate::set_wallpaper_backend(Some(Arc::new(WallpaperManager)));
}

struct WallpaperManager;

impl WallpaperBackend for WallpaperManager {
    fn supports(&self, _: WallpaperTarget) -> bool {
        let (Some(env), Some(java)) = (thread_env(), JAVA.get()) else { return false };
        env.call_static_boolean(java.class.object(), java.allowed, &[])
    }

    fn set(&self, path: &Path, target: WallpaperTarget) -> Result<(), WallpaperError> {
        let failed = |why: &str| WallpaperError::Failed(why.to_string());
        let env = thread_env().ok_or_else(|| failed("no Java on this thread"))?;
        let java = JAVA.get().ok_or_else(|| failed("KompozWallpaper isn't there"))?;
        let path = env.new_bytes(path.to_string_lossy().as_bytes()).ok_or_else(|| failed("no memory"))?;
        let answer = env
            .call_static_object(
                java.class.object(),
                java.set,
                &[jvalue::from(path.object()), jvalue::from(flags(target))],
            )
            .and_then(|a| env.utf8(a.object()))
            .ok_or_else(|| failed("WallpaperManager didn't answer"))?;
        match answer.as_str() {
            "ok" => Ok(()),
            "not allowed" => Err(WallpaperError::Unsupported),
            why => Err(WallpaperError::Failed(why.to_string())),
        }
    }
}
