//! (stage 20) A `Window`'s layer (`WindowLayer`) on Windows: the edge of the screen its anchor names for an appbar,
//! where the window goes in its monitor, and the appbar protocol (`SHAppBarMessage`) that keeps the other windows out
//! of the room a panel reserves. The window itself (a `WS_POPUP` tool window, topmost or not) is made in
//! [`super::window`]; this holds what has no window state: the pure placement (tested here) and the calls to the
//! shell.

#![allow(unsafe_code)]

use super::sys::{Hwnd, Rect};
use crate::app::PhysicalAnchor;
use ::windows::Win32::Foundation::{HWND, LPARAM, RECT};
use ::windows::Win32::UI::Shell::{
    ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_ACTIVATE, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS,
    ABM_WINDOWPOSCHANGED, APPBARDATA, SHAppBarMessage,
};
use std::ffi::c_void;

/// The screen edge (`ABE_*`) a layer anchored at `anchor` can reserve room along: the edge anchors', none for the
/// corners, `Center` and `Fill` (which cannot reserve space).
pub fn appbar_edge(anchor: PhysicalAnchor) -> Option<u32> {
    match anchor {
        PhysicalAnchor::Top => Some(ABE_TOP),
        PhysicalAnchor::Bottom => Some(ABE_BOTTOM),
        PhysicalAnchor::Left => Some(ABE_LEFT),
        PhysicalAnchor::Right => Some(ABE_RIGHT),
        _ => None,
    }
}

/// The strip of `thickness` px along `edge` of `area`, the whole length of it (the room an appbar asks for).
pub fn edge_strip(edge: u32, area: Rect, thickness: i32) -> Rect {
    match edge {
        ABE_TOP => Rect { bottom: area.top + thickness, ..area },
        ABE_BOTTOM => Rect { top: area.bottom - thickness, ..area },
        ABE_LEFT => Rect { right: area.left + thickness, ..area },
        _ => Rect { left: area.right - thickness, ..area },
    }
}

/// (stage 21) A layer's window round its place `place` (px) with `room` round it for its shadow (left, top, right,
/// bottom: `LayerSpec::shadow_room`'s): that much larger on each side, the layer itself where its margin says.
pub fn with_room(place: Rect, room: [i32; 4]) -> Rect {
    let [l, t, r, b] = room;
    Rect { left: place.left - l, top: place.top - t, right: place.right + r, bottom: place.bottom + b }
}

/// Where a layer anchored at `anchor` goes in `area` (px), its own size `size` (width, height) and `margin` away from
/// every edge it is attached to (wlr-layer-shell's rule; `Center` none): an edge anchor stretches along its edge (the
/// window's size across it), a corner and `Center` keep the window's size, `Fill` is all of `area`. The anchor is a
/// physical one (a relative one resolved by the content's layout direction in the app core). A window larger than
/// `area` is made to fit.
pub fn place(anchor: PhysicalAnchor, area: Rect, size: (i32, i32), margin: i32) -> Rect {
    let m = margin.max(0);
    let (w, h) = (size.0.clamp(1, (area.width() - m).max(1)), size.1.clamp(1, (area.height() - m).max(1)));
    let (left, top, right, bottom) = (area.left + m, area.top + m, area.right - m, area.bottom - m);
    let (cx, cy) = (area.left + (area.width() - w) / 2, area.top + (area.height() - h) / 2);
    let (x, y, w, h) = match anchor {
        PhysicalAnchor::Top => (left, top, right - left, h),
        PhysicalAnchor::Bottom => (left, bottom - h, right - left, h),
        PhysicalAnchor::Left => (left, top, w, bottom - top),
        PhysicalAnchor::Right => (right - w, top, w, bottom - top),
        PhysicalAnchor::TopLeft => (left, top, w, h),
        PhysicalAnchor::TopRight => (right - w, top, w, h),
        PhysicalAnchor::BottomLeft => (left, bottom - h, w, h),
        PhysicalAnchor::BottomRight => (right - w, bottom - h, w, h),
        PhysicalAnchor::Center => (cx, cy, w, h),
        PhysicalAnchor::Fill => (left, top, right - left, bottom - top),
    };
    Rect { left: x, top: y, right: x + w.max(1), bottom: y + h.max(1) }
}

fn data(hwnd: Hwnd, callback: u32, edge: u32, rc: Rect) -> APPBARDATA {
    APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        hWnd: HWND(hwnd.value() as *mut c_void),
        uCallbackMessage: callback,
        uEdge: edge,
        rc: RECT { left: rc.left, top: rc.top, right: rc.right, bottom: rc.bottom },
        lParam: LPARAM(0),
    }
}

fn send(message: u32, data: &mut APPBARDATA) -> usize {
    // SAFETY: `data` is an APPBARDATA whose cbSize says so, its window one of this thread's; Windows reads it (and
    // writes `rc` for the position messages) through the call only.
    unsafe { SHAppBarMessage(message, data) }
}

/// The window made an appbar (`ABM_NEW`): the shell tells it of changes by `callback` messages (`ABN_*` in wParam).
/// Whether the shell took it.
pub fn register(hwnd: Hwnd, callback: u32) -> bool {
    send(ABM_NEW, &mut data(hwnd, callback, ABE_TOP, Rect::default())) != 0
}

/// The window no longer an appbar (`ABM_REMOVE`): the room it kept is the other windows' again.
pub fn remove(hwnd: Hwnd) {
    send(ABM_REMOVE, &mut data(hwnd, 0, ABE_TOP, Rect::default()));
}

/// (stage 21) The appbar activated or deactivated (its `WM_ACTIVATE`, as the appbar protocol asks): the shell told
/// (`ABM_ACTIVATE`), which puts the other appbars' z-order right (an auto-hide one shown on its edge).
pub fn activated(hwnd: Hwnd) {
    send(ABM_ACTIVATE, &mut data(hwnd, 0, ABE_TOP, Rect::default()));
}

/// (stage 21) The appbar moved or resized or its z-order changed (its `WM_WINDOWPOSCHANGED`, as the appbar protocol
/// asks): the shell told (`ABM_WINDOWPOSCHANGED`), which tells the other appbars.
pub fn moved(hwnd: Hwnd) {
    send(ABM_WINDOWPOSCHANGED, &mut data(hwnd, 0, ABE_TOP, Rect::default()));
}

/// The room an appbar along `edge` of `monitor` (its whole rectangle) is given for `thickness` px: asked for
/// (`ABM_QUERYPOS`, which keeps it clear of the taskbar and of the other appbars), the thickness kept, and taken
/// (`ABM_SETPOS`). `last` is what was taken before: where it is the same, the taking is left out (the shell tells the
/// others of every `ABM_SETPOS`, and they may do the same).
pub fn reserve(hwnd: Hwnd, edge: u32, monitor: Rect, thickness: i32, last: Option<Rect>) -> Rect {
    let mut d = data(hwnd, 0, edge, monitor);
    send(ABM_QUERYPOS, &mut d);
    let queried = Rect { left: d.rc.left, top: d.rc.top, right: d.rc.right, bottom: d.rc.bottom };
    let strip = edge_strip(edge, queried, thickness);
    if last == Some(strip) {
        return strip;
    }
    d.rc = RECT { left: strip.left, top: strip.top, right: strip.right, bottom: strip.bottom };
    send(ABM_SETPOS, &mut d);
    Rect { left: d.rc.left, top: d.rc.top, right: d.rc.right, bottom: d.rc.bottom }
}

/// (stage 21) The window a `Top` layer goes right behind as the shell says a full-screen app is up
/// (`ABN_FULLSCREENAPP`, which Explorer sends for an app on any monitor): the foreground window, `foreground`
/// (its handle, its monitor's), where it is on the layer's own monitor (`layer`: its handle, its monitor's) and isn't
/// the layer itself; none otherwise (the layer stays as it is). Handles are their raw values.
pub fn behind_full_screen(layer: (isize, isize), foreground: Option<(isize, isize)>) -> Option<isize> {
    let (window, monitor) = foreground?;
    (window != 0 && window != layer.0 && monitor != 0 && monitor == layer.1).then_some(window)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A full-screen app on the layer's monitor: the layer goes right behind it; on another monitor, or none in the
    /// foreground, or the layer itself in the foreground: it stays.
    #[test]
    fn a_full_screen_app_on_the_layers_monitor_only_sends_it_behind() {
        let layer = (0x10, 0xA);
        assert_eq!(behind_full_screen(layer, Some((0x20, 0xA))), Some(0x20), "the same monitor: behind the app");
        assert_eq!(behind_full_screen(layer, Some((0x20, 0xB))), None, "another monitor's app");
        assert_eq!(behind_full_screen(layer, None), None, "no foreground window");
        assert_eq!(behind_full_screen(layer, Some((0x10, 0xA))), None, "the layer itself");
        assert_eq!(behind_full_screen(layer, Some((0, 0xA))), None);
        assert_eq!(behind_full_screen((0x10, 0), Some((0x20, 0))), None, "no monitor known");
    }

    fn r(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect { left, top, right, bottom }
    }

    #[test]
    fn appbar_edges_match_anchors() {
        assert_eq!(appbar_edge(PhysicalAnchor::Top), Some(ABE_TOP));
        assert_eq!(appbar_edge(PhysicalAnchor::Bottom), Some(ABE_BOTTOM));
        assert_eq!(appbar_edge(PhysicalAnchor::Left), Some(ABE_LEFT));
        assert_eq!(appbar_edge(PhysicalAnchor::Right), Some(ABE_RIGHT));
        for anchor in [
            PhysicalAnchor::Center,
            PhysicalAnchor::Fill,
            PhysicalAnchor::TopLeft,
            PhysicalAnchor::TopRight,
            PhysicalAnchor::BottomLeft,
            PhysicalAnchor::BottomRight,
        ] {
            assert_eq!(appbar_edge(anchor), None, "{anchor:?}");
        }
    }

    #[test]
    fn a_strip_lies_along_its_edge() {
        let screen = r(0, 0, 1920, 1080);
        assert_eq!(edge_strip(ABE_TOP, screen, 40), r(0, 0, 1920, 40));
        assert_eq!(edge_strip(ABE_BOTTOM, screen, 40), r(0, 1040, 1920, 1080));
        assert_eq!(edge_strip(ABE_LEFT, screen, 40), r(0, 0, 40, 1080));
        assert_eq!(edge_strip(ABE_RIGHT, screen, 40), r(1880, 0, 1920, 1080));
    }

    #[test]
    fn edge_anchors_stretch_along_their_edge() {
        let work = r(100, 50, 1100, 850); // (a monitor not at the origin, a taskbar on its top)
        assert_eq!(place(PhysicalAnchor::Top, work, (10, 36), 0), r(100, 50, 1100, 86));
        assert_eq!(place(PhysicalAnchor::Bottom, work, (10, 36), 4), r(104, 810, 1096, 846));
        assert_eq!(place(PhysicalAnchor::Left, work, (60, 10), 0), r(100, 50, 160, 850));
        assert_eq!(place(PhysicalAnchor::Right, work, (60, 10), 4), r(1036, 54, 1096, 846));
    }

    #[test]
    fn corners_and_center_keep_the_windows_size() {
        let work = r(0, 0, 1000, 800);
        assert_eq!(place(PhysicalAnchor::TopLeft, work, (200, 100), 8), r(8, 8, 208, 108));
        assert_eq!(place(PhysicalAnchor::TopRight, work, (200, 100), 8), r(792, 8, 992, 108));
        assert_eq!(place(PhysicalAnchor::BottomLeft, work, (200, 100), 8), r(8, 692, 208, 792));
        assert_eq!(place(PhysicalAnchor::BottomRight, work, (200, 100), 8), r(792, 692, 992, 792));
        assert_eq!(place(PhysicalAnchor::Center, work, (200, 100), 8), r(400, 350, 600, 450));
    }

    #[test]
    fn a_reserved_strip_holds_the_window_and_its_margin() {
        // (a 36 px panel 4 px in from the top: the strip is 40 px thick)
        let strip = edge_strip(ABE_TOP, r(0, 0, 1000, 800), 40);
        assert_eq!(place(PhysicalAnchor::Top, strip, (10, 36), 4), r(4, 4, 996, 40));
    }

    /// The margin keeps a layer off every edge it is attached to (wlr-layer-shell's rule): a `Top` panel 8 px from
    /// the top, left and right edges, a corner from both of its edges, `Fill` from all four, `Center` from none. A
    /// corner window too large for the area fits it, its margin kept on its own edges only (none on the others).
    #[test]
    fn the_margin_keeps_a_layer_off_every_edge_it_is_attached_to() {
        let work = r(0, 0, 1000, 800);
        assert_eq!(place(PhysicalAnchor::Top, work, (10, 36), 8), r(8, 8, 992, 44));
        assert_eq!(place(PhysicalAnchor::Left, work, (60, 10), 8), r(8, 8, 68, 792));
        assert_eq!(place(PhysicalAnchor::TopRight, work, (200, 100), 8), r(792, 8, 992, 108));
        assert_eq!(place(PhysicalAnchor::Fill, work, (10, 10), 8), r(8, 8, 992, 792));
        assert_eq!(place(PhysicalAnchor::Center, work, (200, 100), 8), r(400, 350, 600, 450));
        assert_eq!(place(PhysicalAnchor::TopRight, work, (5000, 5000), 8), r(0, 8, 992, 800));
    }

    /// (stage 21) A shaped `Top` panel's shadow in room round it: the window the panel and that room (cut to the
    /// margin on its edges), the panel where its margin says, its appbar's strip the panel's thickness and margin.
    #[test]
    fn a_shaped_panels_shadow_has_room_round_it_the_panel_where_it_was() {
        let asked = kompoz_ui::window::WindowLayer();
        let layer = crate::app::LayerSpec {
            anchor: PhysicalAnchor::Top,
            ..crate::app::LayerSpec::resolved(&asked, kompoz_graphics::LayoutDirection::Ltr)
        };
        let room = layer.shadow_room([12, 8, 12, 16], 4);
        assert_eq!(room, [4, 4, 4, 16]);
        let strip = edge_strip(ABE_TOP, r(0, 0, 1000, 800), 36 + 4);
        let panel = place(PhysicalAnchor::Top, strip, (10, 36), 4);
        assert_eq!(panel, r(4, 4, 996, 40), "the panel where it was");
        assert_eq!(with_room(panel, room), r(0, 0, 1000, 56), "the window: the panel and its room");
    }

    #[test]
    fn fill_covers_the_area_less_the_margin_and_a_large_window_fits() {
        let screen = r(0, 0, 1000, 800);
        assert_eq!(place(PhysicalAnchor::Fill, screen, (10, 10), 0), screen);
        assert_eq!(place(PhysicalAnchor::Fill, screen, (10, 10), 5), r(5, 5, 995, 795));
        assert_eq!(place(PhysicalAnchor::Center, screen, (5000, 5000), 0), screen);
    }
}
