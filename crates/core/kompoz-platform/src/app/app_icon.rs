//! (stage 20) The app's icon painted for the system services (`kompoz_platform_sys::system::app_icon`: its
//! notifications) as it is given — the app's own, a `Window`'s as it is composed, a `Tray`'s
//! (`kompoz_ui::window::app_icon`) — not as a window is drawn: at a notification's size, by the app's renderer as
//! soon as there is one (the root core's, started before the app's composition), again as one changes.

use super::app_core::paint_image;
use kompoz_ui::draw::Painter;
use kompoz_ui::window::{AppIconSource, app_icon_painter, set_app_icon_listener};
use std::cell::RefCell;
use std::rc::Rc;

/// How big the app's icon is painted (a notification shows it at 48 to 128 pixels).
pub(crate) const APP_ICON_SIZE: i32 = 128;

kompoz_runtime::tls::thread_local! {
    /// The painter each source's pixels were painted from (none: none were), by `sys` index.
    static PAINTED: RefCell<[Option<Rc<dyn Painter>>; 3]> = const { RefCell::new([None, None, None]) };
}

fn sys(source: AppIconSource) -> kompoz_platform_sys::system::AppIconSource {
    use kompoz_platform_sys::system::AppIconSource as Sys;
    match source {
        AppIconSource::Tray => Sys::Tray,
        AppIconSource::Window => Sys::Window,
        AppIconSource::Explicit => Sys::Explicit,
    }
}

/// The icons given painted as they change from now on (the UI thread's; again: nothing more), those given so far now.
pub(crate) fn follow() {
    set_app_icon_listener(Some(Rc::new(|_| paint())));
    paint();
}

/// Each source's icon painted where it changed since it was last (none given: its pixels gone); one that can't be
/// yet (no renderer) as there is one ([`follow`]'s caller: as the root core's renderer starts).
pub(crate) fn paint() {
    for source in AppIconSource::ALL {
        let painter = app_icon_painter(source);
        let index = sys(source) as usize;
        let done = PAINTED.with(|p| match (&p.borrow()[index], &painter) {
            (None, None) => true,
            (Some(a), Some(b)) => Rc::ptr_eq(a, b) || a.painter_eq(&**b),
            _ => false,
        });
        if done {
            continue;
        }
        let Some(painter) = painter else {
            // (given none any more: what it gave goes — not the app's own pixels set without a painter)
            PAINTED.with(|p| p.borrow_mut()[index] = None);
            kompoz_platform_sys::system::set_app_icon_of(sys(source), None);
            continue;
        };
        if let Some(image) = paint_image(&*painter, APP_ICON_SIZE) {
            let icon = kompoz_platform_sys::system::AppIcon {
                width: image.width,
                height: image.height,
                rgba: image.rgba.into(),
            };
            kompoz_platform_sys::system::set_app_icon_of(sys(source), Some(icon));
            PAINTED.with(|p| p.borrow_mut()[index] = Some(painter));
        }
    }
}

/// An image file's bytes (a PNG, or what KompozR decodes: `app_icon!()`'s) as the app's icon's pixels, at most
/// [`APP_ICON_SIZE`] each way — decoded without a renderer, so that what is shown before the first frame (a
/// notification sent at once, from any thread) has it; none where they aren't a picture.
pub(crate) fn decoded(bytes: &[u8]) -> Option<kompoz_platform_sys::system::AppIcon> {
    if bytes.is_empty() {
        return None;
    }
    let size = kompoz_ui::platform::ImageRequestSize {
        width: APP_ICON_SIZE,
        height: APP_ICON_SIZE,
        ..kompoz_ui::platform::ImageRequestSize::default()
    };
    let bitmap = crate::image_loader::decode(bytes, size)?;
    let rgba = bitmap.pixels();
    let (width, height) = (bitmap.width(), bitmap.height());
    Some(kompoz_platform_sys::system::AppIcon { width, height, rgba: rgba.as_slice().into() })
}
