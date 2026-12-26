//! What a window's own chrome asks of the window manager — the parts of a title bar and a frame an app draws itself
//! in an undecorated window (`Window(undecorated = true)`): moving the window, resizing it from an edge or a corner,
//! maximizing it, its menu — and what each part of it is to a window system that asks (Windows' hit test:
//! `HTMAXBUTTON` for its snap layouts, `HTLEFT`… for its own sizing). The foundation's `WindowDraggableArea`,
//! `Modifier.window_resize_handle` and `Modifier.window_caption_button` ask through the host's platform
//! ([`PlatformCallbacks::window_action`](crate::platform::PlatformCallbacks::window_action),
//! [`PlatformCallbacks::set_window_hit_area`](crate::platform::PlatformCallbacks::set_window_hit_area)); KompozR's
//! own title bar and frame the same way. And the shape of an undecorated window (KompozR's): its rounded corners and
//! the shadow around it, outside its bounds ([`window_shadow_insets`]).

use kompoz_graphics::{Dp, IntRect, ShapeShadow};

/// The edge or corner a window is resized from (a frame's, a [`Modifier.window_resize_handle`]'s: the window
/// manager's own resizing from there).
///
/// [`Modifier.window_resize_handle`]: ../../kompoz_foundation/index.html
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ResizeEdge {
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl ResizeEdge {
    /// All of them: the sides, then the corners.
    pub const ALL: [ResizeEdge; 8] = [
        ResizeEdge::Top,
        ResizeEdge::Bottom,
        ResizeEdge::Left,
        ResizeEdge::Right,
        ResizeEdge::TopLeft,
        ResizeEdge::TopRight,
        ResizeEdge::BottomLeft,
        ResizeEdge::BottomRight,
    ];

    /// Which sides it moves: left, top, right, bottom.
    pub fn sides(self) -> (bool, bool, bool, bool) {
        match self {
            ResizeEdge::Top => (false, true, false, false),
            ResizeEdge::Bottom => (false, false, false, true),
            ResizeEdge::Left => (true, false, false, false),
            ResizeEdge::Right => (false, false, true, false),
            ResizeEdge::TopLeft => (true, true, false, false),
            ResizeEdge::TopRight => (false, true, true, false),
            ResizeEdge::BottomLeft => (true, false, false, true),
            ResizeEdge::BottomRight => (false, false, true, true),
        }
    }

    /// The cursor's CSS name for resizing from it (`n-resize`… — what cursor-shape-v1 and the cursor themes call
    /// it too).
    pub fn cursor_name(self) -> &'static str {
        match self {
            ResizeEdge::Top => "n-resize",
            ResizeEdge::Bottom => "s-resize",
            ResizeEdge::Left => "w-resize",
            ResizeEdge::Right => "e-resize",
            ResizeEdge::TopLeft => "nw-resize",
            ResizeEdge::TopRight => "ne-resize",
            ResizeEdge::BottomLeft => "sw-resize",
            ResizeEdge::BottomRight => "se-resize",
        }
    }

    /// The edge or corner of a `width` by `height` area that (x, y) is within `thickness` of (inside it; a corner
    /// where two sides meet, as Compose Desktop's `UndecoratedWindowResizer` lays its corners out); none: further in,
    /// or outside.
    pub fn at(x: f32, y: f32, width: f32, height: f32, thickness: f32) -> Option<ResizeEdge> {
        if x < 0.0 || y < 0.0 || x >= width || y >= height || thickness <= 0.0 {
            return None;
        }
        let (left, right) = (x < thickness, x >= width - thickness);
        let (top, bottom) = (y < thickness, y >= height - thickness);
        Some(match (top, bottom, left, right) {
            (true, _, true, _) => ResizeEdge::TopLeft,
            (true, _, _, true) => ResizeEdge::TopRight,
            (_, true, true, _) => ResizeEdge::BottomLeft,
            (_, true, _, true) => ResizeEdge::BottomRight,
            (true, ..) => ResizeEdge::Top,
            (_, true, ..) => ResizeEdge::Bottom,
            (_, _, true, _) => ResizeEdge::Left,
            (_, _, _, true) => ResizeEdge::Right,
            _ => return None,
        })
    }
}

/// A button of a window's title bar (KompozR's own, or one an app draws: [`WindowHitArea::Button`]).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WindowButton {
    Minimize,
    Maximize,
    Close,
}

/// What a title bar (KompozR's, or an app's own in an undecorated window) or a frame asks of its window.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WindowAction {
    /// Dragged by the pointer or finger last pressed on it (the window manager's move).
    Move,
    Minimize,
    ToggleMaximize,
    Close,
    /// The window manager's menu, where the action says (Wayland's `xdg_toplevel.show_window_menu`, X11's
    /// `_GTK_SHOW_WINDOW_MENU`, Windows' system menu; macOS has none).
    Menu,
    /// Resized from an edge or a corner by the pointer or finger last pressed (the window manager's own resizing).
    Resize(ResizeEdge),
    /// The title bar double-clicked: what the desktop's setting says a double click on a title bar does (KDE's
    /// `TitlebarDoubleClickCommand`, GNOME's `action-double-click-titlebar`, macOS's "double-click a window's title
    /// bar to"; maximizing or restoring it where there is none, as on Windows).
    CaptionDoubleClick,
}

/// What a part of an undecorated window's own chrome is to the window system ([`PlatformCallbacks::set_window_hit_area`]):
/// on Windows its hit test's answer there (a button's `HTMINBUTTON`, `HTMAXBUTTON` — Windows 11's snap layouts as the
/// pointer rests on it —, `HTCLOSE`; an edge's `HTLEFT`… — Windows' own sizing, its snapping); elsewhere nothing
/// beyond what the part does in the app.
///
/// [`PlatformCallbacks::set_window_hit_area`]: crate::platform::PlatformCallbacks::set_window_hit_area
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WindowHitArea {
    /// A title bar's button (its clicks still the app's: Windows' mouse messages over it handed to the app as its
    /// own pointer's).
    Button(WindowButton),
    /// A handle that resizes the window from an edge or corner.
    Resize(ResizeEdge),
}

/// How thick the band inside an undecorated resizable window's edges is that resizes it (Compose Desktop's
/// `UndecoratedWindowResizer`'s 8 dp), where its shadow reaches out beyond its bounds the band reaching as far
/// outside them too.
pub const RESIZER_THICKNESS: Dp = Dp(8.0);

/// How far the shadow `shadow` of an undecorated window reaches beyond its bounds on each side, dp: left, top, right,
/// bottom (its blur radius and spread, moved by its offset; none on a side it doesn't reach), rounded up to whole dp.
/// The platform keeps that much transparent room around the window while it floats, the shadow drawn there, the
/// window's geometry (what the window manager places, snaps and resizes) and its input only the window itself.
pub fn window_shadow_insets(shadow: &ShapeShadow) -> (Dp, Dp, Dp, Dp) {
    let reach = (shadow.radius.0 + shadow.spread.0).max(0.0);
    let side = |offset: f32| Dp((reach + offset).max(0.0).ceil());
    (side(-shadow.offset.x.0), side(-shadow.offset.y.0), side(shadow.offset.x.0), side(shadow.offset.y.0))
}

/// (stage 20) The shape of a window in its drawable of `width` by `height` (px or points, as the platform counts): a
/// rectangle, its corners rounded — the one shape a window's corner radius (`Window(cornerRadius)`) gives its
/// platform's every part: what the pointer takes ([`WindowShape::input`]: Wayland's input region, X11's input shape,
/// Windows' hit test) and what the system blurs behind it ([`WindowShape::window`]: Wayland's blur region, KWin's X11
/// blur property), both inside the room an undecorated window keeps around itself for its shadow.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct WindowShape {
    /// The rectangle: left, top, right, bottom.
    pub rect: [i32; 4],
    /// Its corners' radius (0: square).
    pub radius: f32,
}

impl WindowShape {
    /// The window itself: the drawable without the room for its shadow (`margin`: left, top, right, bottom), its
    /// corners rounded by `radius` (what the system blurs behind it, the window's geometry).
    pub fn window(width: i32, height: i32, margin: [i32; 4], radius: f32) -> WindowShape {
        WindowShape::input(width, height, margin, 0, radius)
    }

    /// What takes the pointer: the window grown by the resizing band's reach into the room for its shadow (`band`,
    /// no further than the room goes), its corners rounded by `radius` grown as far as the band reaches out; the rest
    /// — the shadow, what lies outside the rounded corners — lets the pointer through to what is behind the window.
    pub fn input(width: i32, height: i32, margin: [i32; 4], band: i32, radius: f32) -> WindowShape {
        let [l, t, r, b] = margin;
        let (ol, ot, or, ob) = (l.min(band), t.min(band), r.min(band), b.min(band));
        let rect = [l - ol, t - ot, width - r + or, height - b + ob];
        let reach = ol.max(ot).max(or).max(ob) as f32;
        WindowShape { rect, radius: if radius > 0.0 { radius + reach } else { 0.0 } }
    }

    /// Whether it is all of a `width` by `height` drawable (nothing left out).
    pub fn is_whole(&self, width: i32, height: i32) -> bool {
        self.rect == [0, 0, width, height] && self.radius <= 0.0
    }

    /// How far in from the rectangle's side its row `y` (a pixel's row, its middle) starts: 0 between the corners,
    /// more within a rounded corner's reach (the arc's x where the row's middle is; the radius at most half the
    /// shorter side); none outside the rectangle.
    fn inset(&self, y: i32) -> Option<i32> {
        let [_, top, _, bottom] = self.rect;
        if y < top || y >= bottom {
            return None;
        }
        let r = self.radius.max(0.0).min((self.rect[2] - self.rect[0]) as f32 / 2.0).min((bottom - top) as f32 / 2.0);
        let mid = y as f32 + 0.5;
        let dy = if mid < top as f32 + r {
            top as f32 + r - mid
        } else if mid > bottom as f32 - r {
            mid - (bottom as f32 - r)
        } else {
            return Some(0);
        };
        Some((r - (r * r - dy * dy).max(0.0).sqrt()).round() as i32)
    }

    /// Whether (x, y) (a pixel) is in it.
    pub fn contains(&self, x: i32, y: i32) -> bool {
        let [left, _, right, _] = self.rect;
        self.inset(y).is_some_and(|i| x >= left + i && x < right - i)
    }

    /// The shape as rectangles, top to bottom, a row of them at a time (rows inset alike merged into one: the middle
    /// one rectangle), not overlapping: what Wayland's regions and X11's shapes and properties are made of. None for
    /// an empty one.
    pub fn rects(&self) -> Vec<IntRect> {
        let [left, top, right, bottom] = self.rect;
        let mut out: Vec<IntRect> = Vec::new();
        let mut y = top;
        while y < bottom {
            let Some(i) = self.inset(y) else { break };
            let mut end = y + 1;
            while end < bottom && self.inset(end) == Some(i) {
                end += 1;
            }
            if right - left - 2 * i > 0 {
                out.push(IntRect::new(left + i, y, right - i, end));
            }
            y = end;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_graphics::{BlendMode, Color, DpOffset};

    fn shadow(radius: f32, spread: f32, x: f32, y: f32) -> ShapeShadow {
        let offset = DpOffset { x: Dp(x), y: Dp(y) };
        ShapeShadow::new(Dp(radius), Dp(spread), offset, Color::Black, None, 1.0, BlendMode::SrcOver)
    }

    #[test]
    fn edges_and_corners_are_found_within_the_band() {
        let at = |x, y| ResizeEdge::at(x, y, 300.0, 200.0, 8.0);
        assert_eq!(at(4.0, 100.0), Some(ResizeEdge::Left));
        assert_eq!(at(295.0, 100.0), Some(ResizeEdge::Right));
        assert_eq!(at(150.0, 3.0), Some(ResizeEdge::Top));
        assert_eq!(at(150.0, 196.0), Some(ResizeEdge::Bottom));
        assert_eq!(at(2.0, 2.0), Some(ResizeEdge::TopLeft));
        assert_eq!(at(299.0, 0.0), Some(ResizeEdge::TopRight));
        assert_eq!(at(1.0, 199.0), Some(ResizeEdge::BottomLeft));
        assert_eq!(at(292.0, 192.0), Some(ResizeEdge::BottomRight));
        assert_eq!(at(150.0, 100.0), None);
        assert_eq!(at(-1.0, 100.0), None);
        assert_eq!(at(300.0, 100.0), None);
        // (At 2 px a dp the band is 16 px.)
        assert_eq!(ResizeEdge::at(15.0, 100.0, 600.0, 400.0, 16.0), Some(ResizeEdge::Left));
        assert_eq!(ResizeEdge::at(16.0, 100.0, 600.0, 400.0, 16.0), None);
        let (l, t, r, b) = ResizeEdge::BottomRight.sides();
        assert!(!l && !t && r && b);
        assert_eq!(ResizeEdge::ALL.len(), 8);
    }

    #[test]
    fn a_shadow_reaches_out_by_its_radius_and_spread_moved_by_its_offset() {
        assert_eq!(window_shadow_insets(&shadow(16.0, 2.0, 0.0, 4.0)), (Dp(18.0), Dp(14.0), Dp(18.0), Dp(22.0)));
        assert_eq!(window_shadow_insets(&shadow(2.5, 0.0, -5.0, 0.0)), (Dp(8.0), Dp(3.0), Dp(0.0), Dp(3.0)));
    }

    #[test]
    fn the_input_is_the_rounded_window_and_the_band_reaching_into_the_shadow() {
        // (A 400 by 300 window in a room of 24, 16, 24, 32; the band reaching 8 out; corners of 14.)
        let shape = WindowShape::input(448, 348, [24, 16, 24, 32], 8, 14.0);
        assert_eq!(shape.rect, [16, 8, 432, 324]);
        assert_eq!(shape.radius, 22.0);
        assert!(shape.contains(224, 8) && shape.contains(16, 160) && shape.contains(431, 323 - 22));
        assert!(!shape.contains(15, 160) && !shape.contains(224, 7) && !shape.contains(224, 324));
        // (outside the rounded corner: let through; inside it: taken)
        assert!(!shape.contains(16, 8) && !shape.contains(18, 10));
        assert!(shape.contains(16 + 22, 8) && shape.contains(16 + 8, 8 + 8));
        let rects = shape.rects();
        let area: i32 = rects.iter().map(|r| r.width() * r.height()).sum();
        let counted =
            (0..348).flat_map(|y| (0..448).map(move |x| (x, y))).filter(|&(x, y)| shape.contains(x, y)).count();
        assert_eq!(area as usize, counted, "the rectangles are the shape");
        assert!(rects.iter().any(|r| r.left == 16 && r.right == 432 && r.top <= 30 && r.bottom >= 302), "{rects:?}");
        // (no room, no corners: all of it)
        let whole = WindowShape::input(400, 300, [0; 4], 8, 0.0);
        assert!(whole.is_whole(400, 300) && whole.rects() == vec![IntRect::new(0, 0, 400, 300)]);
        // (no room, rounded corners: the window's own)
        let rounded = WindowShape::input(400, 300, [0; 4], 8, 14.0);
        assert!(!rounded.is_whole(400, 300) && !rounded.contains(0, 0) && rounded.contains(14, 0));
    }

    /// The area a set of rectangles covers, each pixel once (they don't overlap: checked by counting).
    fn area(rects: &[IntRect], width: i32, height: i32) -> i32 {
        let mut covered = vec![0u8; (width * height) as usize];
        for r in rects {
            for y in r.top..r.bottom {
                for x in r.left..r.right {
                    covered[(y * width + x) as usize] += 1;
                }
            }
        }
        assert!(covered.iter().all(|&c| c <= 1), "rectangles overlap: {rects:?}");
        covered.iter().map(|&c| c as i32).sum()
    }

    #[test]
    fn a_square_window_is_one_rectangle() {
        assert_eq!(WindowShape::window(200, 150, [0; 4], 0.0).rects(), [IntRect::new(0, 0, 200, 150)]);
        assert!(WindowShape::window(0, 150, [0; 4], 8.0).rects().is_empty());
        assert!(WindowShape::window(200, -1, [0; 4], 8.0).rects().is_empty());
        // (inside the room for its shadow: the window alone)
        assert_eq!(WindowShape::window(224, 170, [12, 8, 12, 12], 0.0).rects(), [IntRect::new(12, 8, 212, 158)]);
    }

    #[test]
    fn rounded_corners_are_stepped_rows_merged_where_alike() {
        let (w, h) = (200, 150);
        let rects = WindowShape::window(w, h, [0; 4], 12.0).rects();
        // Top down, symmetric: the first row inset most, the middle one rectangle the full width.
        assert!(rects.windows(2).all(|p| p[0].bottom == p[1].top), "{rects:?}");
        assert_eq!(rects.first().unwrap().top, 0);
        assert_eq!(rects.last().unwrap().bottom, h);
        assert!(rects.iter().all(|r| r.left == w - r.right), "{rects:?}");
        // (the arc's last rows inset by less than half a pixel: whole rows from there)
        let middle = rects.iter().find(|r| r.left == 0).expect("the middle");
        assert_eq!((middle.top, middle.bottom), (9, h - 9), "{rects:?}");
        assert_eq!(rects[0], IntRect::new(9, 0, w - 9, 1), "the corner's first row inset by the arc");
        assert_eq!(rects[1].left, 6);
        for (a, b) in rects.iter().zip(rects.iter().rev()) {
            assert_eq!((a.left, a.height()), (b.left, b.height()), "top and bottom mirrored");
        }
        // Few rectangles (rows merged), the area a rounded rectangle's: w·h − (4 − π)·r².
        assert!(rects.len() <= 2 * 12 + 1, "{} rectangles", rects.len());
        let expected = (w * h) as f32 - (4.0 - std::f32::consts::PI) * 144.0;
        let got = area(&rects, w, h) as f32;
        assert!((got - expected).abs() < 40.0, "area {got}, a rounded rectangle's {expected}");
        // The same window in a room for its shadow: the same rows, moved by the room.
        let roomy = WindowShape::window(w + 24, h + 20, [12, 8, 12, 12], 12.0).rects();
        let moved: Vec<IntRect> =
            rects.iter().map(|r| IntRect::new(r.left + 12, r.top + 8, r.right + 12, r.bottom + 8)).collect();
        assert_eq!(roomy, moved, "the shadow's room left out");
    }

    #[test]
    fn the_radius_is_at_most_half_the_shorter_side() {
        // A pill: rounded across its whole height (a radius of 10), only its middle rows the full width.
        let rects = WindowShape::window(100, 20, [0; 4], 50.0).rects();
        assert_eq!(rects[0], IntRect::new(7, 0, 93, 1), "{rects:?}");
        let full = rects.iter().find(|r| r.left == 0).expect("its middle");
        assert_eq!((full.top, full.bottom), (7, 13), "{rects:?}");
        assert_eq!(rects.first().unwrap().top, 0);
        assert_eq!(rects.last().unwrap().bottom, 20);
        // A tiny window: nothing inset past its middle.
        let tiny = WindowShape::window(3, 3, [0; 4], 8.0).rects();
        assert!(tiny.iter().all(|r| r.width() > 0));
        assert_eq!(area(&tiny, 3, 3), area(&WindowShape::window(3, 3, [0; 4], 1.5).rects(), 3, 3));
    }
}
