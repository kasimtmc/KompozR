//! The wallpaper's colors on Android: `WallpaperManager`'s (primary, secondary, tertiary), read by this library's
//! Kotlin half (`dev.kompozr.wallpaper.color.scheme.KompozWallpaperColorScheme`, its Gradle module
//! :kompoz-wallpaper-color-scheme), which follows them with the manager's colors-changed listener and calls back (`nativeChanged`); the palettes seeded
//! from the first colorful enough (plain Rust, tested on every host). (Stage 20 U2: the core's KompozServices' until
//! then; the core keeps following the system's own colors, Android 12's, as `LocalDynamicTonalPalette`.)

use kompoz_graphics::Color;
use kompoz_graphics::material_color::hct::Hct;
use kompoz_graphics::material_color::palettes::DynamicTonalPalette;
use kompoz_graphics::material_color::wallpaper::GOOGLE_BLUE;

/// The palettes made from the wallpaper's colours (Android's `WallpaperColors`' primary, secondary, tertiary; 0: none):
/// from the first colourful enough to seed one (chroma 5 or more), else Google blue's. None without
/// colours.
pub fn wallpaper_palette(colors: &[i32]) -> Option<DynamicTonalPalette> {
    let given: Vec<u32> = colors.iter().map(|&c| c as u32).filter(|&c| c != 0).collect();
    if given.is_empty() {
        return None;
    }
    let seed = given.iter().copied().find(|&c| Hct::from_int(c).chroma() >= 5.0).unwrap_or(GOOGLE_BLUE);
    Some(DynamicTonalPalette::from_seed(Color::from_argb(seed)))
}

#[cfg(target_os = "android")]
pub(crate) use java::{load, source};

#[cfg(target_os = "android")]
mod java {
    use super::wallpaper_palette;
    use crate::{Notify, WallpaperSource};
    use kompoz_graphics::material_color::palettes::DynamicTonalPalette;
    use kompoz_platform_sys::android::jni::{Env, Global, JNIEnv, JObject, MethodId, Vm, native};
    use kompoz_platform_sys::android::{VM, guard, log_error};
    use std::cell::OnceCell;
    use std::ffi::c_void;
    use std::sync::Mutex;

    /// KompozWallpaperColorScheme's class and its static methods.
    struct Java {
        class: Global,
        colors: MethodId,
        follow: MethodId,
    }

    kompoz_runtime::tls::thread_local! {
        // (the UI thread's: the library loads and the listener calls back there)
        static JAVA: OnceCell<Java> = const { OnceCell::new() };
    }

    /// What the listener's call wakes (the watch's notify), while there is a watch.
    static NOTIFY: Mutex<Option<Notify>> = Mutex::new(None);

    /// KompozWallpaperColorScheme found and its native registered (JNI_OnLoad); logged if it isn't there (no wallpaper
    /// colors then).
    pub(crate) fn load(env: &Env<'_>) {
        let found = (|| {
            let class = env.find_class(c"dev/kompozr/wallpaper/color/scheme/KompozWallpaperColorScheme")?;
            let java = Java {
                colors: env.static_method(&class, c"colors", c"()[I")?,
                follow: env.static_method(&class, c"follow", c"(Z)V")?,
                class: env.new_global(class.object())?,
            };
            let natives = [native(c"nativeChanged", c"()V", native_changed as *mut c_void)];
            env.register_natives(&class, &natives).then_some(java)
        })();
        match found {
            Some(java) => JAVA.with(|j| drop(j.set(java))),
            None => log_error(
                "kompoz: KompozWallpaperColorScheme isn't there (its module, :kompoz-wallpaper-color-scheme): no wallpaper colors",
            ),
        }
    }

    fn with_java<R>(f: impl FnOnce(&Env<'static>, &Java) -> Option<R>) -> Option<R> {
        let env = VM.get().and_then(Vm::env)?;
        JAVA.with(|j| f(&env, j.get()?))
    }

    /// The wallpaper followed (`on`) or not.
    fn follow(on: bool) -> bool {
        with_java(|env, java| env.call_static_void(java.class.object(), java.follow, &[on.into()]).then_some(()))
            .is_some()
    }

    /// The wallpaper's colors now, their palettes (none: none).
    fn palette() -> Option<DynamicTonalPalette> {
        let colors = with_java(|env, java| {
            let array = env.call_static_object(java.class.object(), java.colors, &[])?;
            (!array.object().is_null()).then(|| env.ints(array.object()))
        })?;
        wallpaper_palette(&colors)
    }

    /// Android's source: the colors read as the watch asks, the listener waking it.
    struct AndroidWallpaper;

    impl WallpaperSource for AndroidWallpaper {
        fn palette(&self) -> Option<DynamicTonalPalette> {
            palette()
        }
    }

    impl Drop for AndroidWallpaper {
        fn drop(&mut self) {
            follow(false);
            *NOTIFY.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
    }

    /// The library's source on Android (none without its Kotlin half).
    pub(crate) fn source(notify: Notify) -> Option<Box<dyn WallpaperSource>> {
        *NOTIFY.lock().unwrap_or_else(|e| e.into_inner()) = Some(notify);
        if !follow(true) {
            *NOTIFY.lock().unwrap_or_else(|e| e.into_inner()) = None;
            return None;
        }
        Some(Box::new(AndroidWallpaper))
    }

    /// `nativeChanged()`: the wallpaper's colors changed (on the main thread).
    extern "system" fn native_changed(_raw: *mut JNIEnv, _this: JObject) {
        guard("KompozWallpaperColorScheme.nativeChanged", (), || {
            let notify = NOTIFY.lock().unwrap_or_else(|e| e.into_inner()).clone();
            if let Some(notify) = notify {
                notify();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grey_wallpaper_seeds_google_blue() {
        // A grey wallpaper seeds Google blue's; a colourful one its own.
        assert_eq!(
            wallpaper_palette(&[0xff80_8080u32 as i32, 0, 0]),
            Some(DynamicTonalPalette::from_seed(Color::from_argb(GOOGLE_BLUE)))
        );
        let red = 0xffd0_2020u32 as i32;
        assert_eq!(
            wallpaper_palette(&[0xff80_8080u32 as i32, red, 0]),
            Some(DynamicTonalPalette::from_seed(Color::from_argb(red as u32)))
        );
        assert_eq!(wallpaper_palette(&[0, 0, 0]), None);
    }
}
