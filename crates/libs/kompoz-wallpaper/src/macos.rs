//! (stage 21) "Set as wallpaper" on macOS ([`DesktopPicture`]): `NSWorkspace.setDesktopImageURL:forScreen:options:`
//! on every screen, each screen's options kept (its scaling, its fill colour), on the main thread (where AppKit's
//! screens are). macOS lets no app set the lock screen's own picture (it shows the desktop's):
//! [`WallpaperTarget::Both`] is the desktop's, [`WallpaperTarget::LockScreen`] isn't supported.
//!
//! An FFI module: each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use crate::{WallpaperBackend, WallpaperError, WallpaperTarget};
use objc2_app_kit::{NSScreen, NSWorkspace};
use objc2_foundation::{NSDictionary, NSString, NSURL};
use std::path::Path;

pub(crate) struct DesktopPicture;

impl WallpaperBackend for DesktopPicture {
    fn supports(&self, target: WallpaperTarget) -> bool {
        target != WallpaperTarget::LockScreen
    }

    fn set(&self, path: &Path, target: WallpaperTarget) -> Result<(), WallpaperError> {
        if !self.supports(target) {
            return Err(WallpaperError::Unsupported);
        }
        let path = path.to_string_lossy().into_owned();
        dispatch2::run_on_main(move |mtm| {
            let url = NSURL::fileURLWithPath(&NSString::from_str(&path));
            let workspace = NSWorkspace::sharedWorkspace();
            for screen in NSScreen::screens(mtm).iter() {
                let options = workspace.desktopImageOptionsForScreen(&screen).unwrap_or_else(NSDictionary::new);
                // SAFETY: the URL, the screen and the options (the screen's own, or none) are alive for the call.
                unsafe { workspace.setDesktopImageURL_forScreen_options_error(&url, &screen, &options) }
                    .map_err(|e| WallpaperError::Failed(e.localizedDescription().to_string()))?;
            }
            Ok(())
        })
    }
}
