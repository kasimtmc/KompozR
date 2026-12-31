//! How a window is framed on Windows, and what each point of it is to Windows (no Win32 here: tested on every host):
//! the system's frame (DWM's caption), KompozR's own (`KOMPOZ_DECORATIONS=kompoz`: the caption left out of the frame
//! by WM_NCCALCSIZE, the title bar drawn by the app in its place), or none (an undecorated window; a transparent
//! one); the window's size for a client area of the app's size; and WM_NCHITTEST's answers — the top edge's
//! resizing band KompozR's own frame keeps in the client area, the caption and its buttons where the app's title bar
//! draws them (HTMAXBUTTON: Windows 11's snap layouts as the pointer rests on Maximize), the resizing edges of an
//! undecorated resizable window (Compose Desktop's `UndecoratedWindowResizer`: 8 dp inside its edges); and which
//! window the foreground goes back to as a layer that has it closes.

use crate::app::{CaptionPart, ResizeEdge, TitleBar, WindowButton, caption_part};
use kompoz_graphics::{Dp, IntRect};
use kompoz_ui::window::WindowHitArea;

// WM_NCHITTEST's answers (winuser.h).
pub const HTCLIENT: isize = 1;
pub const HTCAPTION: isize = 2;
pub const HTMINBUTTON: isize = 8;
pub const HTMAXBUTTON: isize = 9;
pub const HTLEFT: isize = 10;
pub const HTRIGHT: isize = 11;
pub const HTTOP: isize = 12;
pub const HTTOPLEFT: isize = 13;
pub const HTTOPRIGHT: isize = 14;
pub const HTBOTTOM: isize = 15;
pub const HTBOTTOMLEFT: isize = 16;
pub const HTBOTTOMRIGHT: isize = 17;
pub const HTCLOSE: isize = 20;
/// (stage 20) The window lets the pointer through at the point: to the window under it (Windows passes it on to the
/// same thread's windows; a window of another thread or program gets it once the window is `WS_EX_TRANSPARENT`).
pub const HTTRANSPARENT: isize = -1;

/// How thick the edges an undecorated resizable window is resized by are (Compose Desktop's
/// `WindowDecorationDefaults.ResizerThickness`).
pub const RESIZER_THICKNESS: Dp = Dp(8.0);

/// Who frames a window.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Frame {
    /// Windows (DWM's caption and borders: the default).
    System,
    /// KompozR: its title bar drawn by the app at the top of the client area, the system's borders around the rest
    /// (`KOMPOZ_DECORATIONS=kompoz`; a transparent decorated window's, without the borders).
    Own,
    /// Nobody (an undecorated window).
    None,
}

impl Frame {
    /// The frame a window has: none undecorated, KompozR's where asked (`own`) or where the window is transparent
    /// (a transparent window shows no frame of the system's: its title bar is KompozR's, as the `Window` docs say), else
    /// the system's — a transparent window's too where it has a system backdrop (`backdrop`: shown through
    /// DirectComposition, DWM's material under the standard caption and the client area alike).
    pub fn of(undecorated: bool, transparent: bool, own: bool, backdrop: bool) -> Frame {
        match (undecorated, own, transparent && !backdrop) {
            (true, ..) => Frame::None,
            (false, true, _) | (false, false, true) => Frame::Own,
            (false, false, false) => Frame::System,
        }
    }
}

/// The frame's insets around a client area, px: left, top, right, bottom (what `AdjustWindowRectExForDpi` adds).
pub type Insets = (i32, i32, i32, i32);

/// The window's size for a client area of `width` by `height` px: the system's frame around it (`insets`), KompozR's
/// own without the top inset (no caption: the client area reaches the window's top), a window without a frame of
/// the system's (undecorated; transparent) the client area's size.
pub fn outer_size(frame: Frame, popup: bool, width: i32, height: i32, insets: Insets) -> (i32, i32) {
    let (left, top, right, bottom) = insets;
    match frame {
        _ if popup => (width, height),
        Frame::System => (width + left + right, height + top + bottom),
        Frame::Own => (width + left + right, height + bottom),
        Frame::None => (width, height),
    }
}

/// The client rectangle KompozR's own frame keeps of what Windows' own handling made of the window's rectangle
/// (WM_NCCALCSIZE): `window`'s top (the caption and the top border left out), unless maximized — Windows puts a
/// maximized window's frame beyond the monitor's edges, so its top is kept in by as much as the bottom (`computed`'s
/// inset there). Rectangles: left, top, right, bottom.
pub fn own_client_rect(window: [i32; 4], computed: [i32; 4], maximized: bool) -> [i32; 4] {
    let top = if maximized { window[1] + (window[3] - computed[3]) } else { window[1] };
    [computed[0], top, computed[2], computed[3]]
}

/// What WM_NCHITTEST asks of a window's client area, as its frame has it.
#[derive(Clone, Debug)]
pub struct HitFrame<'a> {
    /// The client area's size, px.
    pub width: i32,
    pub height: i32,
    /// px per dp.
    pub scale: f32,
    /// The top edge's resizing band inside the client area (KompozR's own frame, floating: the system's top border
    /// left out), px; 0: none.
    pub top_band: i32,
    /// The resizing edges inside the client area (an undecorated or transparent resizable window, floating), px; 0: none.
    pub resizer: i32,
    /// The title bar the app draws (KompozR's own frame's).
    pub title_bar: Option<&'a TitleBar>,
    /// (stage 20) The parts of an undecorated window's own chrome, where each is (client px): its resize handles
    /// (KompozR's band inside its edges, `Modifier.window_resize_handle`), its title bar's buttons
    /// (`Modifier.window_caption_button`). The last one placed over the others first.
    pub areas: &'a [(WindowHitArea, IntRect)],
}

/// (stage 20) The part of a window's own chrome at (x, y) (client px; the last placed first), if any.
pub fn area_at(areas: &[(WindowHitArea, IntRect)], x: i32, y: i32) -> Option<WindowHitArea> {
    areas.iter().rev().find(|(_, r)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|(a, _)| *a)
}

/// (stage 20) Whether (x, y), client px of a `width` by `height` client area, is in the room it keeps around the
/// window for its shadow (`margin`: left, top, right, bottom), outside the window itself.
pub fn in_margin(margin: [i32; 4], width: i32, height: i32, x: i32, y: i32) -> bool {
    let [l, t, r, b] = margin;
    x < l || y < t || x >= width - r || y >= height - b
}

/// (stage 20) A resize handle's hit test answer: its edge's.
fn edge_hit(edge: ResizeEdge) -> isize {
    match edge {
        ResizeEdge::Left => HTLEFT,
        ResizeEdge::Right => HTRIGHT,
        ResizeEdge::Top => HTTOP,
        ResizeEdge::Bottom => HTBOTTOM,
        ResizeEdge::TopLeft => HTTOPLEFT,
        ResizeEdge::TopRight => HTTOPRIGHT,
        ResizeEdge::BottomLeft => HTBOTTOMLEFT,
        ResizeEdge::BottomRight => HTBOTTOMRIGHT,
    }
}

/// A title bar's button's hit test answer.
fn button_hit(button: WindowButton) -> isize {
    match button {
        WindowButton::Minimize => HTMINBUTTON,
        WindowButton::Maximize => HTMAXBUTTON,
        WindowButton::Close => HTCLOSE,
    }
}

/// The edge (or corner) of a `width` by `height` area that (x, y) is within `thickness` of; HTCLIENT: none.
fn edge(x: i32, y: i32, width: i32, height: i32, thickness: i32) -> isize {
    let (left, right) = (x < thickness, x >= width - thickness);
    let (top, bottom) = (y < thickness, y >= height - thickness);
    match (top, bottom, left, right) {
        (true, _, true, _) => HTTOPLEFT,
        (true, _, _, true) => HTTOPRIGHT,
        (_, true, true, _) => HTBOTTOMLEFT,
        (_, true, _, true) => HTBOTTOMRIGHT,
        (true, ..) => HTTOP,
        (_, true, ..) => HTBOTTOM,
        (_, _, true, _) => HTLEFT,
        (_, _, _, true) => HTRIGHT,
        _ => HTCLIENT,
    }
}

/// What (x, y), px in the client area, is to Windows: a resizing edge, the caption or one of its buttons, else the
/// client area. The top band's corners reach as far along the top as the band is thick (Windows' own frame's).
pub fn hit(f: &HitFrame, x: i32, y: i32) -> isize {
    // (stage 20) The window's own chrome first: what the app placed over its content.
    match area_at(f.areas, x, y) {
        Some(WindowHitArea::Resize(edge)) => return edge_hit(edge),
        Some(WindowHitArea::Button(button)) => return button_hit(button),
        None => {}
    }
    if f.resizer > 0 {
        let at = edge(x, y, f.width, f.height, f.resizer);
        if at != HTCLIENT {
            return at;
        }
    }
    if f.top_band > 0 && y < f.top_band {
        return if x < f.top_band {
            HTTOPLEFT
        } else if x >= f.width - f.top_band {
            HTTOPRIGHT
        } else {
            HTTOP
        };
    }
    match f.title_bar.and_then(|bar| caption_part(bar, f.width, f.scale, x as f32, y as f32)) {
        Some(CaptionPart::Caption) => HTCAPTION,
        Some(CaptionPart::Button(button)) => button_hit(button),
        None => HTCLIENT,
    }
}

/// Whether a hit test's answer is one of the caption's buttons (their mouse messages are the app's: its title bar's
/// buttons hovered, pressed and clicked, though Windows calls them non-client).
pub fn is_button(hit: isize) -> bool {
    matches!(hit, HTMINBUTTON | HTMAXBUTTON | HTCLOSE)
}

/// (stage 20) Whether a transparent window shown through DirectComposition lets the pointer through to what is
/// behind it, as a layered window does where its pixels are fully transparent (Windows hit-tests a layered window's
/// pixels; DirectComposition's content it doesn't): the cursor is over the window (`over`), its last frame paints
/// nothing there (`paints`: [`DisplayFrame::paints_at`](kompoz_ui::DisplayFrame::paints_at); none: no frame drawn
/// yet), and no mouse button is held (a press on what it paints keeps the mouse through a drag across what it
/// doesn't, as the mouse is captured).
pub fn lets_through(over: bool, paints: Option<bool>, held: bool) -> bool {
    over && !held && paints != Some(true)
}

/// (stage 21) The window the foreground goes back to as a layer that has it (`closing`) closes, handed to it before
/// the layer is destroyed (left to the system, the foreground went to the `LayerKeyboard::None` panel: on a real
/// Windows 11 PC; under wine, which activates the window below the closing one, the panel here). The window that
/// had it before the layer took it (`before`) while it can still take it (`takes`: there, visible, enabled, not
/// minimized, not cloaked, not `WS_EX_NOACTIVATE`); else the nearest window `below` the layer that can and is one
/// Windows would pick itself (`picked`: no tool window, such as the taskbar or another topmost overlay, none of no
/// size); else none (Windows' own choice). Whichever way, never a window `takes` refuses (a None layer).
pub fn foreground_back<W: Copy + PartialEq>(
    closing: W,
    before: Option<W>,
    below: impl IntoIterator<Item = W>,
    takes: impl Fn(W) -> bool,
    picked: impl Fn(W) -> bool,
) -> Option<W> {
    let usable = |w: &W| *w != closing && takes(*w);
    before.filter(usable).or_else(|| below.into_iter().find(|w| usable(w) && picked(*w)))
}

/// WM_SIZING's edges (WMSZ_*): which of the window's edges the user drags.
pub const WMSZ_LEFT: usize = 1;
pub const WMSZ_RIGHT: usize = 2;
pub const WMSZ_TOP: usize = 3;
pub const WMSZ_TOPLEFT: usize = 4;
pub const WMSZ_TOPRIGHT: usize = 5;
pub const WMSZ_BOTTOM: usize = 6;
pub const WMSZ_BOTTOMLEFT: usize = 7;
pub const WMSZ_BOTTOMRIGHT: usize = 8;

#[cfg(feature = "picture-in-picture")]
/// (stage 19) WM_SIZING's rectangle `r` ([left, top, right, bottom]) as the user drags edge `wmsz`, kept at the
/// aspect ratio `n` : `d` (a picture-in-picture window's): the side dragged leads (a corner: the wider change), the
/// other follows from the edge across from the one held (a side's: its bottom or right).
pub fn sizing_with_aspect(r: [i32; 4], wmsz: usize, n: i32, d: i32) -> [i32; 4] {
    if n <= 0 || d <= 0 {
        return r;
    }
    let [left, top, right, bottom] = r;
    let (w, h) = (right - left, bottom - top);
    let by_width = match wmsz {
        WMSZ_LEFT | WMSZ_RIGHT => true,
        WMSZ_TOP | WMSZ_BOTTOM => false,
        // (a corner: whichever side makes the larger window)
        _ => (w as i64 * d as i64) >= (h as i64 * n as i64),
    };
    let (w, h) = if by_width {
        (w, ((w as i64 * d as i64 + n as i64 / 2) / n as i64) as i32)
    } else {
        (((h as i64 * n as i64 + d as i64 / 2) / d as i64) as i32, h)
    };
    // (the edges held stay)
    let (left, right) = match wmsz {
        WMSZ_LEFT | WMSZ_TOPLEFT | WMSZ_BOTTOMLEFT => (right - w, right),
        _ => (left, left + w),
    };
    let (top, bottom) = match wmsz {
        WMSZ_TOP | WMSZ_TOPLEFT | WMSZ_TOPRIGHT => (bottom - h, bottom),
        _ => (top, top + h),
    };
    [left, top, right, bottom]
}

/// (stage 19) The `WM_SYSCOMMAND` that resizes a window by the mouse from `edge` (SC_SIZE with its WMSZ_* edge).
pub fn sc_size(edge: crate::app::ResizeEdge) -> usize {
    use crate::app::ResizeEdge as E;
    0xF000
        + match edge {
            E::Left => WMSZ_LEFT,
            E::Right => WMSZ_RIGHT,
            E::Top => WMSZ_TOP,
            E::TopLeft => WMSZ_TOPLEFT,
            E::TopRight => WMSZ_TOPRIGHT,
            E::Bottom => WMSZ_BOTTOM,
            E::BottomLeft => WMSZ_BOTTOMLEFT,
            E::BottomRight => WMSZ_BOTTOMRIGHT,
        }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::TitleBarStyle;

    #[test]
    fn the_foreground_goes_back_to_who_had_it_never_to_a_window_that_takes_none() {
        // (windows by number: 1 the closing launcher, 2 a panel that takes no keyboard, 3 the app that had the
        // foreground, 4 a window further down, 5 one gone)
        // (6 a tool window that takes the foreground, the taskbar say: given back to when it had it, never picked)
        let takes = |w: u32| matches!(w, 3 | 4 | 6);
        let picked = |w: u32| w != 6;
        let back = |before, below: &[u32]| foreground_back(1, before, below.iter().copied(), takes, picked);
        assert_eq!(back(Some(3), &[2, 4]), Some(3), "the window that had it");
        assert_eq!(back(Some(5), &[2, 3, 4]), Some(3), "gone: the nearest below that takes it");
        assert_eq!(back(None, &[2, 4]), Some(4), "the panel passed over");
        assert_eq!(back(None, &[2, 6, 4]), Some(4), "a tool window passed over");
        assert_eq!(back(Some(6), &[2, 4]), Some(6), "a tool window that had it");
        assert_eq!(back(Some(2), &[2]), None, "nothing to take it: Windows' choice");
        assert_eq!(foreground_back(1, Some(2), [2], |_| false, |_| true), None, "never one `takes` refuses");
        assert_eq!(foreground_back(1, Some(1), [1], |_| true, |_| true), None, "never the closing window itself");
    }

    #[cfg(feature = "picture-in-picture")]
    #[test]
    fn picture_in_picture_keeps_its_aspect_ratio_as_it_is_resized() {
        // (16:9; the right edge dragged to 320 wide: 180 high, the top kept)
        assert_eq!(sizing_with_aspect([0, 0, 320, 100], WMSZ_RIGHT, 16, 9), [0, 0, 320, 180]);
        // (the top dragged to 90 high: 160 wide, the bottom held)
        assert_eq!(sizing_with_aspect([0, 10, 300, 100], WMSZ_TOP, 16, 9), [0, 10, 160, 100]);
        // (the top left corner: the wider change leads, the bottom right held)
        assert_eq!(sizing_with_aspect([0, 0, 400, 100], WMSZ_TOPLEFT, 16, 9), [0, -125, 400, 100]);
        assert_eq!(sc_size(crate::app::ResizeEdge::BottomRight), 0xF008);
    }

    fn windows_bar(maximized: bool) -> TitleBar {
        TitleBar {
            start: vec![],
            end: vec![WindowButton::Minimize, WindowButton::Maximize, WindowButton::Close],
            maximized,
            style: TitleBarStyle::Windows,
        }
    }

    /// (stage 20) A transparent window shown through DirectComposition: the clicks over what its last frame paints
    /// are its own, those over what it doesn't the window's behind it, as a layered window's — but not while a
    /// press of its own holds the mouse, nor once the cursor left it.
    #[test]
    fn a_transparent_window_lets_the_pointer_through_where_it_paints_nothing() {
        use kompoz_graphics::{Color, Offset, Rect, Size};
        use kompoz_ui::display_list::DisplayList;
        use kompoz_ui::graphics_context::{CornerRadii, GraphicsContext};
        let mut list = DisplayList::new();
        list.begin(Size::new(300.0, 200.0));
        list.begin_node(1);
        list.push_translation(Offset::new(50.0, 50.0));
        list.fill_round_rect(Rect::new(0.0, 0.0, 100.0, 60.0), CornerRadii::all(12.0), Color::White);
        list.pop_translation();
        list.end_node();
        list.end();
        let frame = list.frame();
        // (a pixel's center, as WM_NCHITTEST's point is a pixel)
        let at = |x: i32, y: i32| Some(frame.paints_at(x as f32 + 0.5, y as f32 + 0.5));
        assert!(!lets_through(true, at(100, 80), false), "on the card");
        assert!(lets_through(true, at(10, 10), false), "beside it");
        assert!(lets_through(true, at(50, 50), false), "outside its round corner, as a layered window's");
        assert!(!lets_through(true, at(53, 53), false), "within the corner's curve");
        assert!(!lets_through(true, at(149, 80), false), "its edge's anti-aliased pixel");
        assert!(lets_through(true, at(250, 150), false));
        assert!(!lets_through(true, at(10, 10), true), "a press of its own holds the mouse");
        assert!(!lets_through(false, at(10, 10), false), "the cursor elsewhere: nothing to let through");
        assert!(lets_through(true, None, false), "nothing drawn yet");
    }

    #[test]
    fn frames_and_sizes() {
        assert_eq!(Frame::of(false, false, false, false), Frame::System);
        assert_eq!(Frame::of(false, false, true, false), Frame::Own);
        assert_eq!(Frame::of(false, true, false, false), Frame::Own);
        assert_eq!(Frame::of(true, true, true, false), Frame::None);
        // (stage 20) A decorated transparent window's backdrop: the system's frame round it, unless KompozR's is asked.
        assert_eq!(Frame::of(false, true, false, true), Frame::System);
        assert_eq!(Frame::of(false, true, true, true), Frame::Own);
        assert_eq!(Frame::of(true, true, false, true), Frame::None);
        // (Windows 11's at 96 DPI: 8 px borders around, a 31 px caption with its border.)
        let insets = (8, 31, 8, 8);
        assert_eq!(outer_size(Frame::System, false, 400, 300, insets), (416, 339));
        assert_eq!(outer_size(Frame::Own, false, 400, 300, insets), (416, 308));
        assert_eq!(outer_size(Frame::Own, true, 400, 300, insets), (400, 300));
        assert_eq!(outer_size(Frame::None, false, 400, 300, insets), (400, 300));
        // WM_NCCALCSIZE: the top kept; maximized, kept in by the bottom's inset.
        assert_eq!(own_client_rect([100, 50, 516, 358], [108, 81, 508, 350], false), [108, 50, 508, 350]);
        assert_eq!(own_client_rect([-8, -8, 1928, 1048], [0, 23, 1920, 1040], true), [0, 0, 1920, 1040]);
    }

    #[test]
    fn what_each_point_is() {
        let bar = windows_bar(false);
        // KompozR's own frame at 1.5 px a dp, 600 px wide: the bar 48 px tall, its buttons 69 px each.
        let f = HitFrame {
            width: 600,
            height: 400,
            scale: 1.5,
            top_band: 6,
            resizer: 0,
            title_bar: Some(&bar),
            areas: &[],
        };
        assert_eq!(hit(&f, 300, 2), HTTOP);
        assert_eq!(hit(&f, 3, 2), HTTOPLEFT);
        assert_eq!(hit(&f, 597, 2), HTTOPRIGHT);
        assert_eq!(hit(&f, 100, 20), HTCAPTION);
        assert_eq!(hit(&f, 600 - 3 * 69, 20), HTMINBUTTON);
        assert_eq!(hit(&f, 600 - 2 * 69 - 1, 47), HTMINBUTTON);
        assert_eq!(hit(&f, 600 - 2 * 69, 20), HTMAXBUTTON);
        assert_eq!(hit(&f, 599, 20), HTCLOSE);
        assert_eq!(hit(&f, 599, 48), HTCLIENT);
        assert_eq!(hit(&f, 300, 200), HTCLIENT);
        assert!(is_button(HTMAXBUTTON) && is_button(HTCLOSE) && !is_button(HTCAPTION));
        // Maximized: no band; the caption from the top.
        let f = HitFrame { top_band: 0, ..f };
        assert_eq!(hit(&f, 300, 0), HTCAPTION);
        // An undecorated resizable window: 8 dp inside its edges, corners where two meet.
        let f = HitFrame { width: 300, height: 200, scale: 1.0, top_band: 0, resizer: 8, title_bar: None, areas: &[] };
        assert_eq!(hit(&f, 4, 100), HTLEFT);
        assert_eq!(hit(&f, 295, 100), HTRIGHT);
        assert_eq!(hit(&f, 150, 3), HTTOP);
        assert_eq!(hit(&f, 150, 196), HTBOTTOM);
        assert_eq!(hit(&f, 2, 2), HTTOPLEFT);
        assert_eq!(hit(&f, 299, 0), HTTOPRIGHT);
        assert_eq!(hit(&f, 1, 199), HTBOTTOMLEFT);
        assert_eq!(hit(&f, 292, 192), HTBOTTOMRIGHT);
        assert_eq!(hit(&f, 150, 100), HTCLIENT);
        // A transparent decorated one: its edges first, then its bar.
        let f = HitFrame { title_bar: Some(&bar), ..f };
        assert_eq!(hit(&f, 150, 4), HTTOP);
        assert_eq!(hit(&f, 150, 20), HTCAPTION);
        assert_eq!(hit(&f, 292, 20), HTRIGHT);
        assert_eq!(hit(&f, 290, 20), HTCLOSE);
    }

    /// (stage 20) An undecorated window's own chrome: its resize handles (KompozR's band, at 1.5 px a dp: 12 px) and
    /// the app's own title bar's buttons answered as Windows' (HTMAXBUTTON: snap layouts), the last placed first,
    /// the client area elsewhere; the room for its shadow (16 px around) lets the pointer through, but not where a
    /// handle reaches into it.
    #[test]
    fn an_undecorated_windows_own_chrome_is_told_to_windows() {
        let r = |l, t, rr, b| IntRect::new(l, t, rr, b);
        let mut areas: Vec<(WindowHitArea, IntRect)> = crate::app::resizer_handles(632, 432, [16; 4], 12)
            .iter()
            .zip(ResizeEdge::ALL)
            .map(|(&[x, y, w, h], e)| (WindowHitArea::Resize(e), r(x, y, x + w, y + h)))
            .collect();
        areas.push((WindowHitArea::Button(WindowButton::Maximize), r(500, 16, 560, 56)));
        areas.push((WindowHitArea::Button(WindowButton::Close), r(560, 16, 616, 56)));
        let f =
            HitFrame { width: 632, height: 432, scale: 1.5, top_band: 0, resizer: 0, title_bar: None, areas: &areas };
        assert_eq!(hit(&f, 4 + 16, 200), HTLEFT);
        assert_eq!(hit(&f, 16 - 4, 200), HTLEFT, "the band reaches into the shadow's room");
        assert_eq!(hit(&f, 632 - 16 + 11, 200), HTRIGHT);
        assert_eq!(hit(&f, 300, 16 + 11), HTTOP);
        assert_eq!(hit(&f, 300, 432 - 5), HTBOTTOM);
        assert_eq!(hit(&f, 10, 10), HTTOPLEFT);
        assert_eq!(hit(&f, 620, 420), HTBOTTOMRIGHT);
        assert_eq!(hit(&f, 530, 40), HTMAXBUTTON);
        assert_eq!(hit(&f, 580, 40), HTCLOSE);
        assert_eq!(hit(&f, 300, 200), HTCLIENT);
        // (the button over the band's corner: placed last, found first)
        assert_eq!(hit(&f, 610, 20), HTCLOSE);
        assert_eq!(area_at(&areas, 300, 200), None);
        assert!(in_margin([16; 4], 632, 432, 2, 200) && in_margin([16; 4], 632, 432, 300, 431));
        assert!(!in_margin([16; 4], 632, 432, 16, 16) && !in_margin([0; 4], 632, 432, 0, 0));
        // (a shadow's room lets the pointer through where no handle is)
        let lets = |x, y| lets_through(true, Some(area_at(&areas, x, y).is_some()), false);
        assert!(lets(2, 200) && !lets(14, 200));
    }
}
