//! A layer window (`WindowSpec::layer`) on X11: where it goes on its monitor and the room it reserves (EWMH's
//! `_NET_WM_STRUT_PARTIAL`). A window manager gives a dock window the screen's edge it asks for; the rest is the
//! app's own placing. Sizes here are pixels, the layer's margin too ([`in_pixels`] makes it so, at each placing: the
//! window keeps them in dp).

use crate::app::{LayerSpec, LayerThickness, PhysicalAnchor};
use kompoz_graphics::{Dp, IntOffset, IntRect, IntSize};
use kompoz_ui::window::LayerKeyboard;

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

/// What a layer's keyboard mode asks of the window manager as the window opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OpenFocus {
    /// Activated after it maps (EWMH's `_NET_ACTIVE_WINDOW`): `Exclusive`, the keyboard's from the start. (A window
    /// manager may still refuse a dock the focus, and the user may click elsewhere: X11 has no layer that keeps it.)
    Activated,
    /// Not focused as it maps (EWMH's `_NET_WM_USER_TIME` 0), as it is clicked: `OnDemand`.
    OnClick,
    /// Never focused (ICCCM's InputHint false): `None`.
    Never,
}

/// How the layer's keyboard mode meets its opening (only `Exclusive` takes the keyboard as it opens).
pub(super) fn open_focus(layer: &LayerSpec) -> OpenFocus {
    match layer.keyboard {
        LayerKeyboard::Exclusive => OpenFocus::Activated,
        LayerKeyboard::None => OpenFocus::Never,
        LayerKeyboard::OnDemand => OpenFocus::OnClick,
    }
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

/// (stage 21) A layer's room round it for its shadow of `insets` (pixels: left, top, right, bottom), its margin's
/// rule ([`LayerSpec::shadow_room`]); `layer`'s margin in pixels ([`in_pixels`]).
pub(super) fn shadow_room(layer: &LayerSpec, insets: [i32; 4]) -> [i32; 4] {
    layer.shadow_room(insets, layer.margin.0.round() as i32)
}

/// (stage 21) The X window of a layer whose window is `place` ([`layer_geometry`]'s) with `room` round it for its
/// shadow: that much larger on each side, the window itself where its margin says.
pub(super) fn with_room(place: IntRect, room: [i32; 4]) -> IntRect {
    let [l, t, r, b] = room;
    IntRect::new(place.left - l, place.top - t, place.right + r, place.bottom + b)
}

/// `_NET_WM_STRUT_PARTIAL`'s twelve values (left, right, top, bottom, left_start_y, left_end_y, right_start_y,
/// right_end_y, top_start_x, top_end_x, bottom_start_x, bottom_end_x), in the root window's pixels: the edge's
/// distance from the screen's, margin included, over the monitor's length of it. `None` if the layer reserves no room
/// (`reserve_space` off, or not attached to an edge) or can't: on a monitor's inner edge — another of the `monitors`
/// beyond it, in the strip a strut would reserve from the screen's edge — EWMH has no way to reserve the panel's
/// room alone (a strut is counted from the screen's edge: it would take the neighbour's whole width or height too),
/// so nothing is reserved there (docs/limits.md). `monitor` is the one the window is on, `root` the screen.
pub(super) fn strut_partial(
    layer: &LayerSpec,
    monitor: IntRect,
    monitors: &[IntRect],
    root: IntSize,
    size: IntSize,
) -> Option<[u32; 12]> {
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
    // (and the strip it reserves, from the screen's edge, over the monitor's length)
    let strip = match layer.anchor {
        PhysicalAnchor::Left => {
            (s[0], s[4], s[5]) = (room(monitor.left), y0, y1);
            IntRect::new(0, monitor.top, s[0] as i32, monitor.bottom)
        }
        PhysicalAnchor::Right => {
            (s[1], s[6], s[7]) = (room(root.width - monitor.right), y0, y1);
            IntRect::new(root.width - s[1] as i32, monitor.top, root.width, monitor.bottom)
        }
        PhysicalAnchor::Top => {
            (s[2], s[8], s[9]) = (room(monitor.top), x0, x1);
            IntRect::new(monitor.left, 0, monitor.right, s[2] as i32)
        }
        PhysicalAnchor::Bottom => {
            (s[3], s[10], s[11]) = (room(root.height - monitor.bottom), x0, x1);
            IntRect::new(monitor.left, root.height - s[3] as i32, monitor.right, root.height)
        }
        _ => return None,
    };
    // (an inner edge: the strip would cover a neighbour)
    let overlaps =
        |r: &IntRect| r.left < strip.right && strip.left < r.right && r.top < strip.bottom && strip.top < r.bottom;
    if monitors.iter().any(|m| *m != monitor && overlaps(m)) {
        return None;
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(anchor: PhysicalAnchor, reserve_space: bool, margin: f32) -> LayerSpec {
        let asked = kompoz_ui::window::WindowLayer();
        let resolved = LayerSpec::resolved(&asked, kompoz_graphics::LayoutDirection::Ltr);
        LayerSpec { anchor, reserve_space, margin: Dp(margin), ..resolved }
    }

    const FIRST: IntRect = IntRect { left: 0, top: 0, right: 1920, bottom: 1080 };
    const ROOT: IntSize = IntSize { width: 3840, height: 1080 };

    const SECOND: IntRect = IntRect { left: 1920, top: 0, right: 3840, bottom: 1080 };
    /// Two monitors side by side.
    const BOTH: [IntRect; 2] = [FIRST, SECOND];

    #[test]
    fn struts_reserve_the_panels_edge() {
        let top = layer(PhysicalAnchor::Top, true, 0.0);
        let bar = IntSize::new(1920, 36);
        assert_eq!(strut_partial(&top, FIRST, &BOTH, ROOT, bar), Some([0, 0, 36, 0, 0, 0, 0, 0, 0, 1919, 0, 0]));
        // The same panel on the second monitor: its length of the top edge.
        let s = strut_partial(&top, SECOND, &BOTH, ROOT, bar).unwrap();
        assert_eq!((s[2], s[8], s[9]), (36, 1920, 3839));
        let bottom = layer(PhysicalAnchor::Bottom, true, 0.0);
        let s = strut_partial(&bottom, FIRST, &BOTH, ROOT, IntSize::new(1920, 40)).unwrap();
        assert_eq!((s[3], s[10], s[11]), (40, 0, 1919));
        assert_eq!(strut_partial(&layer(PhysicalAnchor::Top, false, 0.0), FIRST, &BOTH, ROOT, bar), None);
        // Not attached to an edge: nothing to reserve.
        assert_eq!(strut_partial(&layer(PhysicalAnchor::Center, true, 0.0), FIRST, &BOTH, ROOT, bar), None);
    }

    /// A strut is counted from the screen's own edge: on a monitor's outer edge that is the screen's (or has nothing
    /// beyond it), it reserves the panel's thickness and margin from there.
    #[test]
    fn struts_count_the_distance_from_the_screens_own_edge() {
        // The outer edges of two side by side: the first's left, the second's right.
        let left = layer(PhysicalAnchor::Left, true, 4.0);
        let s = strut_partial(&left, FIRST, &BOTH, ROOT, IntSize::new(60, 1080)).unwrap();
        assert_eq!((s[0], s[4], s[5]), (60 + 4, 0, 1079));
        let right = layer(PhysicalAnchor::Right, true, 0.0);
        let s = strut_partial(&right, SECOND, &BOTH, ROOT, IntSize::new(50, 1080)).unwrap();
        assert_eq!((s[1], s[6], s[7]), (50, 0, 1079));
        // A shorter monitor beside a taller one: its bottom edge has nothing below it (the screen is the taller
        // one's height): the strut reaches up from the screen's bottom over the shorter one's width alone.
        let tall = IntRect::new(1920, 0, 3840, 1440);
        let root = IntSize::new(3840, 1440);
        let bottom = layer(PhysicalAnchor::Bottom, true, 0.0);
        let s = strut_partial(&bottom, FIRST, &[FIRST, tall], root, IntSize::new(1920, 40)).unwrap();
        assert_eq!((s[3], s[10], s[11]), (1440 - 1080 + 40, 0, 1919));
    }

    /// (stage 21) On a monitor's inner edge (another monitor beyond it) a strut would take the neighbour too — EWMH's
    /// struts are counted from the screen's edge —: nothing is reserved there, for either strut property.
    #[test]
    fn a_panel_on_an_inner_edge_reserves_nothing() {
        // The first monitor's right edge, the second's left: the other monitor between it and the screen's edge.
        let right = layer(PhysicalAnchor::Right, true, 4.0);
        assert_eq!(strut_partial(&right, FIRST, &BOTH, ROOT, IntSize::new(60, 1080)), None);
        let left = layer(PhysicalAnchor::Left, true, 0.0);
        assert_eq!(strut_partial(&left, SECOND, &BOTH, ROOT, IntSize::new(50, 1080)), None);
        // Stacked: the lower one's top edge, the upper one's bottom.
        let (upper, lower) = (IntRect::new(0, 0, 1920, 1080), IntRect::new(0, 1080, 1920, 2160));
        let root = IntSize::new(1920, 2160);
        let top = layer(PhysicalAnchor::Top, true, 0.0);
        assert_eq!(strut_partial(&top, lower, &[upper, lower], root, IntSize::new(1920, 36)), None);
        let bottom = layer(PhysicalAnchor::Bottom, true, 0.0);
        assert_eq!(strut_partial(&bottom, upper, &[upper, lower], root, IntSize::new(1920, 36)), None);
        // (their outer edges still reserve)
        assert!(strut_partial(&top, upper, &[upper, lower], root, IntSize::new(1920, 36)).is_some());
        // A neighbour beside the strip, not in it (diagonal): an outer edge.
        let beside = IntRect::new(1920, 1080, 3840, 2160);
        let s = strut_partial(&top, upper, &[upper, beside], IntSize::new(3840, 2160), IntSize::new(1920, 36));
        assert_eq!(s.map(|s| (s[2], s[8], s[9])), Some((36, 0, 1919)));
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
    }

    /// Only `Exclusive` takes the keyboard as it opens; `OnDemand` waits for a click, `None` never has it.
    #[test]
    fn only_an_exclusive_layer_is_focused_as_it_opens() {
        let with = |keyboard| LayerSpec { keyboard, ..layer(PhysicalAnchor::Center, false, 0.0) };
        assert_eq!(open_focus(&with(LayerKeyboard::Exclusive)), OpenFocus::Activated);
        assert_eq!(open_focus(&with(LayerKeyboard::OnDemand)), OpenFocus::OnClick);
        assert_eq!(open_focus(&with(LayerKeyboard::None)), OpenFocus::Never);
    }

    /// A layer that isn't resizable is held to the size it was just placed at (its configure event not come yet),
    /// not to the one it had: a `Top` panel stretched from 400 to the monitor's 1920.
    #[test]
    fn a_fixed_layers_size_bounds_are_its_placed_size() {
        let placed = layer_geometry(&layer(PhysicalAnchor::Top, false, 0.0), FIRST, IntSize::new(400, 36));
        let size = (placed.right - placed.left, placed.bottom - placed.top);
        let hints = super::super::normal_hints(false, size, None, Some((placed.left, placed.top)));
        assert_eq!(hints[0], 16 | 32 | 1 | 4, "PMinSize | PMaxSize | USPosition | PPosition");
        assert_eq!(&hints[5..9], &[1920, 36, 1920, 36]);
        assert_eq!(&hints[1..3], &[0, 0]);
        // (resizable: no bounds but the least size it asked for)
        let hints = super::super::normal_hints(true, size, Some((100, 20)), None);
        assert_eq!((hints[0], hints[5], hints[6], hints[7]), (16, 100, 20, 0));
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

    /// (stage 21) A shaped dock's shadow in room round it: the X window that room larger than the panel, the panel
    /// where its margin says (the room cut to the margin on its edges), its strut the panel's thickness and margin
    /// (not the room's), its blur region the panel's rounded shape, the room left out.
    #[test]
    fn a_shaped_docks_shadow_has_room_round_it_the_panel_where_it_was() {
        // (a shadow 12 round, 4 down, at a scale of 1: 12 left and right, 8 above, 16 below)
        let insets = [12, 8, 12, 16];
        let top = layer(PhysicalAnchor::Top, true, 8.0);
        let room = shadow_room(&top, insets);
        assert_eq!(room, [8, 8, 8, 16]);
        let place = layer_geometry(&top, FIRST, IntSize::new(400, 36));
        assert_eq!(place, IntRect::new(8, 8, 1912, 44), "the panel where it was");
        let window = with_room(place, room);
        assert_eq!(window, IntRect::new(0, 0, 1920, 60), "the X window: the panel and its room");
        let panel = IntSize::new(place.right - place.left, place.bottom - place.top);
        let s = strut_partial(&top, FIRST, &BOTH, ROOT, panel).unwrap();
        assert_eq!(s[2], 44, "the strut: 36 and the margin");
        let (w, h) = (window.right - window.left, window.bottom - window.top);
        let shape = kompoz_ui::window::WindowShape::window(w, h, room, 12.0);
        assert_eq!((shape.rect, shape.radius), ([8, 8, 1912, 44], 12.0));
        let rects = shape.rects();
        assert!(rects.iter().all(|r| r.top >= 8 && r.bottom <= 44), "the room left out of the blur");
        assert!(rects[0].left > 8 && rects[0].right < 1912, "its first row inside its rounded corner");
        // A panel at the screen's top edge: no room above it, its shadow below it all the same.
        let flush = layer(PhysicalAnchor::Top, true, 0.0);
        let room = shadow_room(&flush, insets);
        assert_eq!(room, [0, 0, 0, 16]);
        let place = layer_geometry(&flush, FIRST, IntSize::new(400, 36));
        assert_eq!(with_room(place, room), IntRect::new(0, 0, 1920, 52));
    }

    /// (stage 21) A `Left` dock placed anew as `Right` (a relative anchor, the direction changed), its margin smaller
    /// than its shadow: the X window keeps its size while its room moves to the other side — no configure tells the
    /// window of it, so its shape is given again as it is placed (`place_layer`).
    #[test]
    fn a_dock_moved_to_the_other_edge_keeps_its_size_its_room_moved() {
        let insets = [12, 8, 12, 16];
        let (left, right) = (layer(PhysicalAnchor::Left, true, 4.0), layer(PhysicalAnchor::Right, true, 4.0));
        let (from, to) = (shadow_room(&left, insets), shadow_room(&right, insets));
        assert_eq!((from, to), ([4, 4, 12, 4], [12, 4, 4, 4]));
        let size = |l: &LayerSpec, room| {
            let w = with_room(layer_geometry(l, FIRST, IntSize::new(48, 1)), room);
            (w.right - w.left, w.bottom - w.top)
        };
        assert_eq!(size(&left, from), size(&right, to), "the same size: no configure comes");
        let shape = |room| kompoz_ui::window::WindowShape::window(64, 1080, room, 12.0).rect;
        assert_ne!(shape(from), shape(to), "its shape is another");
    }

    #[test]
    fn the_margin_is_scaled_to_pixels() {
        let l = in_pixels(&layer(PhysicalAnchor::Top, true, 6.0), 1.5);
        assert_eq!(l.margin.0, 9.0);
    }
}
