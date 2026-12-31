//! (stage 21) "Set as wallpaper" on Windows ([`Personalization`]): the desktop's through the shell's
//! `IDesktopWallpaper` (`SetWallpaper` with no monitor: every monitor's), the lock screen's through the Windows
//! Runtime's `UserProfilePersonalizationSettings.TrySetLockScreenImageAsync` where Windows lets an app set it
//! (`IsSupported`: Windows 10 and later's editions that do), else `LockScreen.SetImageFileAsync` (which Windows may
//! refuse an app without a package identity: its error is told), the picture a `StorageFile`.
//!
//! An FFI module: each `unsafe` block says why it holds. Each call runs on a thread of its own (the crate's), COM
//! started on it in the multithreaded apartment (IDesktopWallpaper's both, the Runtime's asynchronous calls waited
//! for there).

#![allow(unsafe_code)]

use crate::{WallpaperBackend, WallpaperError, WallpaperTarget};
use std::path::Path;
use windows::Storage::StorageFile;
use windows::System::UserProfile::{LockScreen, UserProfilePersonalizationSettings};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::Shell::{DesktopWallpaper, IDesktopWallpaper};
use windows::core::{HSTRING, PCWSTR};

pub(crate) struct Personalization;

/// COM, started on this thread for as long as it lives.
struct Com;

impl Com {
    fn start() -> Com {
        // SAFETY: COM started on this thread, once; matched by the guard's CoUninitialize.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Com
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: COM was started on this thread by `start`.
        unsafe { CoUninitialize() };
    }
}

fn failed(what: &str) -> impl Fn(windows::core::Error) -> WallpaperError + '_ {
    move |e| WallpaperError::Failed(format!("{what}: {e}"))
}

/// Whether Windows lets an app set the lock screen's picture through the personalization settings.
fn personalization_supported() -> bool {
    UserProfilePersonalizationSettings::IsSupported().unwrap_or(false)
}

fn set_desktop(path: &Path) -> Result<(), WallpaperError> {
    // SAFETY: the shell's desktop wallpaper object, created in this thread's apartment.
    let wallpaper: IDesktopWallpaper =
        unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }.map_err(failed("IDesktopWallpaper"))?;
    let wide = HSTRING::from(path.as_os_str());
    // SAFETY: no monitor (every monitor's), the path a NUL-ended wide string alive for the call.
    unsafe { wallpaper.SetWallpaper(PCWSTR::null(), &wide) }.map_err(failed("IDesktopWallpaper::SetWallpaper"))
}

fn set_lock_screen(path: &Path) -> Result<(), WallpaperError> {
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))
        .and_then(|o| o.join())
        .map_err(failed("StorageFile"))?;
    if personalization_supported() {
        let settings = UserProfilePersonalizationSettings::Current().map_err(failed("personalization settings"))?;
        let set = settings
            .TrySetLockScreenImageAsync(&file)
            .and_then(|o| o.join())
            .map_err(failed("TrySetLockScreenImageAsync"))?;
        return if set { Ok(()) } else { Err(WallpaperError::Failed("Windows didn't set the lock screen".into())) };
    }
    LockScreen::SetImageFileAsync(&file).and_then(|a| a.join()).map_err(failed("LockScreen.SetImageFileAsync"))
}

impl WallpaperBackend for Personalization {
    fn supports(&self, _: WallpaperTarget) -> bool {
        true
    }

    fn set(&self, path: &Path, target: WallpaperTarget) -> Result<(), WallpaperError> {
        let _com = Com::start();
        if target != WallpaperTarget::LockScreen {
            set_desktop(path)?;
        }
        if target != WallpaperTarget::Desktop {
            set_lock_screen(path)?;
        }
        Ok(())
    }
}
