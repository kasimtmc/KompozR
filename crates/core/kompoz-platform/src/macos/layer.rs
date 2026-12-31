//! A layer window (`WindowSpec::layer`) on macOS: the level it floats at and where it goes on the primary screen.
//! No AppKit here (so it is tested on every host): the levels are AppKit's and Core Graphics' constants, and the
//! placing is done in points from the primary screen's top left, as the popups' (`place_popup`) is; [`appkit_origin`]
//! turns a place into AppKit's bottom-left one. macOS has no way to tell the other apps to keep off a window's
//! edge, so the layer's `reserve_space` reserves nothing here (see `docs/limits.md`).

use crate::app::{LayerSpec, PhysicalAnchor};
use kompoz_graphics::{IntRect, IntSize};
use kompoz_ui::window::LayerLevel;

/// Core Graphics' `kCGDesktopWindowLevel` (`CGWindowLevelForKey(kCGDesktopWindowLevelKey)`): the desktop picture's,
/// below its icons.
const DESKTOP_WINDOW_LEVEL: isize = -2_147_483_628;
/// `kCGNormalWindowLevel` (and AppKit's `NSNormalWindowLevel`): the app windows'.
const NORMAL_WINDOW_LEVEL: isize = 0;
/// Core Graphics' `kCGUtilityWindowLevel` (`CGWindowLevelForKey(kCGUtilityWindowLevelKey)`): the utility panels', above
/// the floating and the modal windows' (3, 8), below the Dock's (`kCGDockWindowLevel`, 20) and the menu bar's
/// (`kCGMainMenuWindowLevel`, 24).
const UTILITY_WINDOW_LEVEL: isize = 19;
/// `kCGDockWindowLevel`: the Dock's.
#[cfg(test)]
const DOCK_WINDOW_LEVEL: isize = 20;
/// `kCGMainMenuWindowLevel`: the menu bar's.
#[cfg(test)]
const MAIN_MENU_WINDOW_LEVEL: isize = 24;
/// AppKit's `NSFloatingWindowLevel` (`kCGFloatingWindowLevel`): an always-on-top window's.
#[cfg(test)]
const FLOATING_WINDOW_LEVEL: isize = 3;
/// AppKit's `NSScreenSaverWindowLevel` (`kCGScreenSaverWindowLevel`): above the Dock and the menu bar.
const SCREEN_SAVER_WINDOW_LEVEL: isize = 1000;

/// The window level a layer's `level` is: `Background` just above the desktop picture (below its icons), `Bottom`
/// just below the normal windows, `Top` above the app windows (always-on-top ones too) but below the Dock and the menu
/// bar (the utility panels' level: a panel, as Wayland's top layer is under the system's own), `Overlay` above the
/// Dock and the menu bar.
pub(super) fn layer_window_level(level: LayerLevel) -> isize {
    match level {
        LayerLevel::Background => DESKTOP_WINDOW_LEVEL + 1,
        LayerLevel::Bottom => NORMAL_WINDOW_LEVEL - 1,
        LayerLevel::Top => UTILITY_WINDOW_LEVEL,
        LayerLevel::Overlay => SCREEN_SAVER_WINDOW_LEVEL,
    }
}

/// The window's place and size on the screen's visible part `visible` (below the menu bar, beside the Dock; points
/// down from the primary screen's top left): along the edge it is attached to the whole length, across it `size`'s;
/// in a corner or the middle `size`; `Fill` the whole visible part less the margin on every side. The margin (points)
/// keeps it off every edge it is attached to. The anchor is a physical one (a relative one resolved by the content's
/// layout direction in the app core).
pub(super) fn layer_frame(layer: &LayerSpec, visible: IntRect, size: IntSize) -> IntRect {
    let m = layer.margin.0.round().max(0.0) as i32;
    let (vw, vh) = (visible.right - visible.left, visible.bottom - visible.top);
    let (w, h) = (size.width, size.height);
    let (x, y, w, h) = match layer.anchor {
        PhysicalAnchor::Top => (m, m, vw - 2 * m, h),
        PhysicalAnchor::Bottom => (m, vh - h - m, vw - 2 * m, h),
        PhysicalAnchor::Left => (m, m, w, vh - 2 * m),
        PhysicalAnchor::Right => (vw - w - m, m, w, vh - 2 * m),
        PhysicalAnchor::TopLeft => (m, m, w, h),
        PhysicalAnchor::TopRight => (vw - w - m, m, w, h),
        PhysicalAnchor::BottomLeft => (m, vh - h - m, w, h),
        PhysicalAnchor::BottomRight => (vw - w - m, vh - h - m, w, h),
        // (attached to no edge, so no margin)
        PhysicalAnchor::Center => ((vw - w) / 2, (vh - h) / 2, w, h),
        PhysicalAnchor::Fill => (m, m, (vw - 2 * m).max(1), (vh - 2 * m).max(1)),
    };
    let (x, y) = (visible.left + x, visible.top + y);
    IntRect::new(x, y, x + w.max(1), y + h.max(1))
}

/// AppKit's window origin (its bottom left corner, y up from the primary screen's bottom) of `frame` (points down
/// from the primary screen's top left) on a primary screen `primary_height` points tall.
pub(super) fn appkit_origin(frame: IntRect, primary_height: f64) -> (f64, f64) {
    (frame.left as f64, primary_height - frame.bottom as f64)
}

/// An AppKit rectangle (`origin` bottom left, y up) as the points-down one [`layer_frame`] reads, on a primary screen
/// `primary_height` points tall.
pub(super) fn points_down(origin: (f64, f64), size: (f64, f64), primary_height: f64) -> IntRect {
    let (x, y) = (origin.0.round() as i32, (primary_height - (origin.1 + size.1)).round() as i32);
    IntRect::new(x, y, x + size.0.round() as i32, y + size.1.round() as i32)
}

/// Whether the window may become the key window: a layer that takes no keyboard never does, as a window that asked
/// not to be focusable.
pub(super) fn takes_keys(layer: Option<&LayerSpec>, focusable: bool) -> bool {
    focusable && layer.is_none_or(|l| l.keyboard != kompoz_ui::window::LayerKeyboard::None)
}

/// Whether the window is made the key window as it opens: a layer asking for the keyboard `Exclusive`ly; one that
/// takes it `OnDemand` waits for a click (it must not take the keys from what the user is typing in).
pub(super) fn keys_on_open(layer: Option<&LayerSpec>) -> bool {
    layer.is_none_or(|l| l.keyboard == kompoz_ui::window::LayerKeyboard::Exclusive)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_graphics::Dp;
    use kompoz_ui::window::LayerKeyboard;

    fn layer(anchor: PhysicalAnchor, margin: f32) -> LayerSpec {
        LayerSpec { anchor, margin: Dp(margin), ..with(LayerKeyboard::OnDemand) }
    }

    fn with(keyboard: LayerKeyboard) -> LayerSpec {
        let asked = kompoz_ui::window::WindowLayer();
        LayerSpec { keyboard, ..LayerSpec::resolved(&asked, kompoz_graphics::LayoutDirection::Ltr) }
    }

    // A 1440 x 900 primary screen: its menu bar 25 points, the Dock 70 points at the bottom.
    const PRIMARY_HEIGHT: f64 = 900.0;
    const VISIBLE: IntRect = IntRect { left: 0, top: 25, right: 1440, bottom: 830 };

    #[test]
    fn layer_levels_order() {
        let levels = [LayerLevel::Background, LayerLevel::Bottom, LayerLevel::Top, LayerLevel::Overlay];
        let values = levels.map(layer_window_level);
        assert!(values.windows(2).all(|w| w[0] < w[1]), "{values:?}");
        assert_eq!(layer_window_level(LayerLevel::Background), -2_147_483_627);
        assert_eq!(layer_window_level(LayerLevel::Bottom), -1);
        assert_eq!(layer_window_level(LayerLevel::Top), 19);
        assert_eq!(layer_window_level(LayerLevel::Overlay), 1000);
        // (stage 21) `Top` above the app windows, always-on-top ones too, below the Dock and the menu bar; `Overlay`
        // above them.
        let top = layer_window_level(LayerLevel::Top);
        assert!(FLOATING_WINDOW_LEVEL < top && top < DOCK_WINDOW_LEVEL && top < MAIN_MENU_WINDOW_LEVEL);
        let overlay = layer_window_level(LayerLevel::Overlay);
        assert!(overlay > DOCK_WINDOW_LEVEL && overlay > MAIN_MENU_WINDOW_LEVEL);
    }

    #[test]
    fn a_layer_goes_where_its_anchor_says() {
        let at = |anchor, w, h| layer_frame(&layer(anchor, 0.0), VISIBLE, IntSize::new(w, h));
        assert_eq!(at(PhysicalAnchor::Top, 100, 36), IntRect::new(0, 25, 1440, 61));
        assert_eq!(at(PhysicalAnchor::Bottom, 100, 40), IntRect::new(0, 790, 1440, 830));
        assert_eq!(at(PhysicalAnchor::BottomRight, 300, 200), IntRect::new(1140, 630, 1440, 830));
        assert_eq!(at(PhysicalAnchor::TopLeft, 300, 200), IntRect::new(0, 25, 300, 225));
        assert_eq!(at(PhysicalAnchor::Center, 640, 480), IntRect::new(400, 187, 1040, 667));
        assert_eq!(at(PhysicalAnchor::Fill, 1, 1), VISIBLE);
        let filled = |m| layer_frame(&layer(PhysicalAnchor::Fill, m), VISIBLE, IntSize::new(1, 1));
        assert_eq!(filled(10.0), IntRect::new(10, 35, 1430, 820));
        assert_eq!(filled(5000.0).width(), 1, "a margin larger than the screen leaves a point, not a negative size");
        assert_eq!(at(PhysicalAnchor::Left, 50, 1), IntRect::new(0, 25, 50, 830));
        assert_eq!(at(PhysicalAnchor::Right, 50, 1), IntRect::new(1390, 25, 1440, 830));
    }

    #[test]
    fn the_margin_keeps_a_layer_off_its_edges() {
        let l = layer(PhysicalAnchor::Bottom, 10.0);
        assert_eq!(layer_frame(&l, VISIBLE, IntSize::new(1, 40)), IntRect::new(10, 780, 1430, 820));
        // A screen to the right of the first one, its visible part offset.
        let second = IntRect::new(1440, 0, 3360, 1080);
        let l = layer(PhysicalAnchor::TopRight, 8.0);
        assert_eq!(layer_frame(&l, second, IntSize::new(100, 50)), IntRect::new(3252, 8, 3352, 58));
    }

    #[test]
    fn appkits_y_goes_up_from_the_bottom() {
        // AppKit's visible frame is y 70..875 here (the Dock's 70 points below, the menu bar's 25 above): a Top
        // panel's top is at y 875 and its bottom, 36 points down, at 839.
        let top = layer_frame(&layer(PhysicalAnchor::Top, 0.0), VISIBLE, IntSize::new(1, 36));
        let (x, y) = appkit_origin(top, PRIMARY_HEIGHT);
        assert_eq!((x, y), (0.0, 839.0));
        assert_eq!(y + 36.0, 875.0, "the panel's top is the visible frame's top (900 - menu bar)");
        // The bottom panel sits on the Dock (AppKit's visible frame starts at y 70).
        let bottom = layer_frame(&layer(PhysicalAnchor::Bottom, 0.0), VISIBLE, IntSize::new(1, 40));
        assert_eq!(appkit_origin(bottom, PRIMARY_HEIGHT), (0.0, 70.0));
        // And back: a frame read from AppKit is the one placed.
        assert_eq!(points_down((0.0, 839.0), (1440.0, 36.0), PRIMARY_HEIGHT), top);
    }

    #[test]
    fn a_screen_above_the_primary_one_has_negative_points_down() {
        // A second screen above the first (AppKit's y 900..1980): points down y -1080..0.
        let visible = points_down((0.0, 900.0), (1920.0, 1055.0), PRIMARY_HEIGHT);
        assert_eq!(visible, IntRect::new(0, -1055, 1920, 0));
        let top = layer_frame(&layer(PhysicalAnchor::Top, 0.0), visible, IntSize::new(1, 36));
        assert_eq!(appkit_origin(top, PRIMARY_HEIGHT), (0.0, 1919.0));
    }

    #[test]
    fn a_layer_takes_the_keyboard_as_it_says() {
        assert!(!takes_keys(Some(&with(LayerKeyboard::None)), true));
        assert!(takes_keys(Some(&with(LayerKeyboard::OnDemand)), true));
        assert!(takes_keys(Some(&with(LayerKeyboard::Exclusive)), true));
        assert!(!takes_keys(Some(&with(LayerKeyboard::Exclusive)), false));
        assert!(takes_keys(None, true) && !takes_keys(None, false));
        assert!(keys_on_open(None) && keys_on_open(Some(&with(LayerKeyboard::Exclusive))));
        assert!(!keys_on_open(Some(&with(LayerKeyboard::OnDemand))));
        assert!(!keys_on_open(Some(&with(LayerKeyboard::None))));
    }
}
