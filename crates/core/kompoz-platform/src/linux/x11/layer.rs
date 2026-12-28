//! A layer window (`WindowSpec::layer`) on X11: where it goes on its monitor and the room it reserves (EWMH's
//! `_NET_WM_STRUT_PARTIAL`). A window manager gives a dock window the screen's edge it asks for; the rest is the
//! app's own placing. Sizes here are pixels, the layer's margin too ([`in_pixels`] makes it so).

use crate::app::{LayerSpec, LayerThickness, PhysicalAnchor};
use kompoz_graphics::{Dp, IntOffset, IntRect, IntSize};

/// `layer` with its margin in pixels (what the functions below read it as), for a window of the scale `scale`.
pub(super) fn in_pixels(layer: &LayerSpec, scale: f64) -> LayerSpec {
    let mut layer = *layer;
    layer.margin = Dp((layer.margin.0 as f64 * scale).round().max(0.0) as f32);
    layer
}

/// The monitor a layer window goes on: the primary one (its CRTC's rectangle) where there is one among the screen's
/// `monitors` and it shows something; else the one at the screen's origin (where X servers and desktops put the
/// first), else the first, else the whole `screen`.
pub(super) fn pick_monitor(monitors: &[IntRect], primary: Option<IntRect>, screen: IntRect) -> IntRect {
    primary
        .filter(|p| monitors.contains(p))
        .or_else(|| monitors.iter().copied().find(|r| r.contains(IntOffset { x: 0, y: 0 })))
        .or(monitors.first().copied())
        .unwrap_or(screen)
}

/// Whether the layer is attached to an edge (a dock window), not a corner, the middle or the whole screen (a
/// utility window).
pub(super) fn is_dock(layer: &LayerSpec) -> bool {
    layer.thickness().is_some()
}

/// The window's place and size on `monitor`: along the edge it is attached to the monitor's whole length, across it
/// `size`'s; in a corner or the middle `size`; `Fill` the whole monitor. The margin (pixels) keeps it off every edge
/// it is attached to (wlr-layer-shell's rule: an edge's three, a corner's two, `Fill`'s four, `Center`'s none).
pub(super) fn layer_geometry(layer: &LayerSpec, monitor: IntRect, size: IntSize) -> IntRect {
    let m = layer.margin.0.round().max(0.0) as i32;
    let (mw, mh) = (monitor.right - monitor.left, monitor.bottom - monitor.top);
    let (w, h) = (size.width, size.height);
    let (x, y, w, h) = match layer.anchor {
        PhysicalAnchor::Top => (m, m, mw - 2 * m, h),
        PhysicalAnchor::Bottom => (m, mh - h - m, mw - 2 * m, h),
        PhysicalAnchor::Left => (m, m, w, mh - 2 * m),
        PhysicalAnchor::Right => (mw - w - m, m, w, mh - 2 * m),
        PhysicalAnchor::TopLeft => (m, m, w, h),
        PhysicalAnchor::TopRight => (mw - w - m, m, w, h),
        PhysicalAnchor::BottomLeft => (m, mh - h - m, w, h),
        PhysicalAnchor::BottomRight => (mw - w - m, mh - h - m, w, h),
        PhysicalAnchor::Center => ((mw - w) / 2, (mh - h) / 2, w, h),
        PhysicalAnchor::Fill => (m, m, mw - 2 * m, mh - 2 * m),
    };
    let (x, y) = (monitor.left + x, monitor.top + y);
    IntRect::new(x, y, x + w.max(1), y + h.max(1))
}

/// `_NET_WM_STRUT_PARTIAL`'s twelve values (left, right, top, bottom, left_start_y, left_end_y, right_start_y,
/// right_end_y, top_start_x, top_end_x, bottom_start_x, bottom_end_x), in the root window's pixels: the edge's
/// distance from the screen's, margin included, over the monitor's length of it. `None` if the layer reserves no room
/// (`reserve_space` off, or not attached to an edge). `monitor` is the one the window is on, `root` the screen.
pub(super) fn strut_partial(layer: &LayerSpec, monitor: IntRect, root: IntSize, size: IntSize) -> Option<[u32; 12]> {
    if !layer.reserve_space {
        return None;
    }
    let m = layer.margin.0.round().max(0.0) as i32;
    let thickness = match layer.thickness()? {
        LayerThickness::Height => size.height,
        LayerThickness::Width => size.width,
    };
    let room = |distance: i32| (distance + thickness + m).max(0) as u32;
    let (x0, x1) = (monitor.left.max(0) as u32, (monitor.right - 1).max(0) as u32);
    let (y0, y1) = (monitor.top.max(0) as u32, (monitor.bottom - 1).max(0) as u32);
    let mut s = [0u32; 12];
    match layer.anchor {
        PhysicalAnchor::Left => (s[0], s[4], s[5]) = (room(monitor.left), y0, y1),
        PhysicalAnchor::Right => (s[1], s[6], s[7]) = (room(root.width - monitor.right), y0, y1),
        PhysicalAnchor::Top => (s[2], s[8], s[9]) = (room(monitor.top), x0, x1),
        PhysicalAnchor::Bottom => (s[3], s[10], s[11]) = (room(root.height - monitor.bottom), x0, x1),
        _ => return None,
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_ui::window::{LayerKeyboard, LayerLevel};

    fn layer(anchor: PhysicalAnchor, reserve_space: bool, margin: f32) -> LayerSpec {
        let asked = kompoz_ui::window::WindowLayer();
        let resolved = LayerSpec::resolved(&asked, kompoz_graphics::LayoutDirection::Ltr);
        LayerSpec { anchor, reserve_space, margin: Dp(margin), ..resolved }
    }

    const FIRST: IntRect = IntRect { left: 0, top: 0, right: 1920, bottom: 1080 };
    const ROOT: IntSize = IntSize { width: 3840, height: 1080 };

    #[test]
    fn struts_reserve_the_panels_edge() {
        let top = layer(PhysicalAnchor::Top, true, 0.0);
        let bar = IntSize::new(1920, 36);
        assert_eq!(strut_partial(&top, FIRST, ROOT, bar), Some([0, 0, 36, 0, 0, 0, 0, 0, 0, 1919, 0, 0]));
        // The same panel on the second monitor: its length of the top edge.
        let second = IntRect::new(1920, 0, 3840, 1080);
        let s = strut_partial(&top, second, ROOT, bar).unwrap();
        assert_eq!((s[2], s[8], s[9]), (36, 1920, 3839));
        let bottom = layer(PhysicalAnchor::Bottom, true, 0.0);
        let s = strut_partial(&bottom, FIRST, ROOT, IntSize::new(1920, 40)).unwrap();
        assert_eq!((s[3], s[10], s[11]), (40, 0, 1919));
        assert_eq!(strut_partial(&layer(PhysicalAnchor::Top, false, 0.0), FIRST, ROOT, bar), None);
        // Not attached to an edge: nothing to reserve.
        assert_eq!(strut_partial(&layer(PhysicalAnchor::Center, true, 0.0), FIRST, ROOT, bar), None);
    }

    #[test]
    fn struts_count_the_distance_from_the_screens_own_edge() {
        // Right edge of the first monitor: the second one is between it and the screen's edge.
        let right = layer(PhysicalAnchor::Right, true, 4.0);
        let s = strut_partial(&right, FIRST, ROOT, IntSize::new(60, 1080)).unwrap();
        assert_eq!((s[1], s[6], s[7]), (1920 + 60 + 4, 0, 1079));
        let left = layer(PhysicalAnchor::Left, true, 0.0);
        let s = strut_partial(&left, IntRect::new(1920, 0, 3840, 1080), ROOT, IntSize::new(50, 1080)).unwrap();
        assert_eq!((s[0], s[4], s[5]), (1970, 0, 1079));
    }

    #[test]
    fn a_layer_goes_where_its_anchor_says() {
        let at = |anchor, w, h| layer_geometry(&layer(anchor, false, 0.0), FIRST, IntSize::new(w, h));
        assert_eq!(at(PhysicalAnchor::Top, 100, 36), IntRect::new(0, 0, 1920, 36));
        assert_eq!(at(PhysicalAnchor::BottomRight, 300, 200), IntRect::new(1620, 880, 1920, 1080));
        assert_eq!(at(PhysicalAnchor::Center, 640, 480), IntRect::new(640, 300, 1280, 780));
        assert_eq!(at(PhysicalAnchor::Fill, 1, 1), FIRST);
        assert_eq!(at(PhysicalAnchor::Left, 50, 1), IntRect::new(0, 0, 50, 1080));
        // On the second monitor, with a margin.
        let l = layer(PhysicalAnchor::Bottom, false, 10.0);
        let g = layer_geometry(&l, IntRect::new(1920, 0, 3840, 1080), IntSize::new(1, 40));
        assert_eq!(g, IntRect::new(1930, 1030, 3830, 1070));
    }

    /// The margin keeps a layer off every edge it is attached to (wlr-layer-shell's rule): a `Top` panel 8 px from
    /// the top, left and right edges, a corner from both of its edges, `Fill` from all four, `Center` from none.
    #[test]
    fn the_margin_keeps_a_layer_off_every_edge_it_is_attached_to() {
        let at = |anchor, w, h| layer_geometry(&layer(anchor, false, 8.0), FIRST, IntSize::new(w, h));
        assert_eq!(at(PhysicalAnchor::Top, 100, 36), IntRect::new(8, 8, 1912, 44));
        assert_eq!(at(PhysicalAnchor::Right, 50, 1), IntRect::new(1862, 8, 1912, 1072));
        assert_eq!(at(PhysicalAnchor::TopRight, 300, 200), IntRect::new(1612, 8, 1912, 208));
        assert_eq!(at(PhysicalAnchor::BottomLeft, 300, 200), IntRect::new(8, 872, 308, 1072));
        assert_eq!(at(PhysicalAnchor::Fill, 1, 1), IntRect::new(8, 8, 1912, 1072));
        assert_eq!(at(PhysicalAnchor::Center, 640, 480), IntRect::new(640, 300, 1280, 780));
        // (a margin larger than the monitor leaves a pixel, not a negative size)
        let huge = layer_geometry(&layer(PhysicalAnchor::Fill, false, 5000.0), FIRST, IntSize::new(1, 1));
        assert_eq!((huge.right - huge.left, huge.bottom - huge.top), (1, 1));
    }

    #[test]
    fn edges_are_docks_the_rest_utility_windows() {
        for (a, dock) in [
            (PhysicalAnchor::Top, true),
            (PhysicalAnchor::Right, true),
            (PhysicalAnchor::TopLeft, false),
            (PhysicalAnchor::Center, false),
            (PhysicalAnchor::Fill, false),
        ] {
            assert_eq!(is_dock(&layer(a, false, 0.0)), dock, "{a:?}");
        }
        let _ = (LayerKeyboard::None, LayerLevel::Top);
    }

    #[test]
    fn the_primary_monitor_is_chosen_else_the_one_at_the_origin() {
        let left = IntRect::new(0, 0, 1920, 1080);
        let right = IntRect::new(1920, 0, 3840, 1080);
        let screen = IntRect::new(0, 0, 3840, 1080);
        assert_eq!(pick_monitor(&[left, right], Some(right), screen), right, "the primary one, off the origin");
        assert_eq!(pick_monitor(&[right, left], None, screen), left, "no primary: the one at the origin");
        // A primary that is not among the monitors showing something: as with none.
        assert_eq!(pick_monitor(&[left, right], Some(IntRect::new(0, 0, 640, 480)), screen), left);
        assert_eq!(pick_monitor(&[right], None, screen), right, "none at the origin: the first");
        assert_eq!(pick_monitor(&[], None, screen), screen, "none: the screen");
    }

    #[test]
    fn the_margin_is_scaled_to_pixels() {
        let l = in_pixels(&layer(PhysicalAnchor::Top, true, 6.0), 1.5);
        assert_eq!(l.margin.0, 9.0);
    }
}
