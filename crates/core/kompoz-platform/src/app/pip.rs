//! (stage 19) Picture-in-picture on desktops, with Android's API (kompoz-lifecycle's: an activity's
//! `enter_picture_in_picture_mode` and `set_picture_in_picture_params`, `is_in_picture_in_picture_mode`,
//! `remember_is_in_pip_mode`): as on Android, the activity's window itself becomes the small window in a corner of the
//! screen — the app shows what it shows there (a player its video alone) as it reads that it is in it —, entered by
//! itself as the window is minimized where its parameters say so (`set_auto_enter_enabled`, Android's leaving the
//! app).
//!
//! The window ([`pip_window`]): its parameters' aspect ratio (or its source's, `picture_in_picture_source_rect_hint`'s;
//! 16:9 without one; Android's 1:2.39 to 2.39:1), a quarter of the screen's width (240 to 560 dp), at the bottom right
//! of the part of the screen windows go in, 16 dp from its edges; undecorated, above the other windows, out of the
//! taskbar, as the platform makes it ([`Platform::set_picture_in_picture`](super::Platform::set_picture_in_picture)).
//!
//! (stage 20 U2) A KompozR library's: the kompoz-pip library builds it (kompoz-platform's `picture-in-picture`
//! feature, which it enables) and gives the core what it needs ([`set_pip_backend`]: the controls, Android's and the
//! browser's own picture-in-picture); without it the activity's `enter_picture_in_picture_mode` is refused.
//!
//! Its controls (the library's), drawn by KompozR over the app's content (Android's are the system's): shown while the pointer is
//! over the window (a tap shows or hides them on a touch screen), over a scrim — the expand button in the middle
//! (back to the window it was, as Android's), the close button at the top right (the window back as it was, then
//! minimized: Android's activity stopped, which a player hears to pause), the parameters' actions along the bottom
//! (at most [`PIP_MAX_ACTIONS`], their icons: an image's bytes, or Android's media icons by their names). A drag moves
//! the window, a drag from its edges and corners resizes it (its aspect ratio kept where the platform can), a double
//! click expands it.
//!
//! Without actions of its own, the app's media session's controls, as Android's system shows
//! them from the app's `MediaSession` where its parameters have none: play or pause as the session plays, previous
//! and next where it has them, each sending the session its command (kompoz-media-session's active session: the
//! latest `MediaSessionEffect` composed). The app's actions, given, win.

use super::{ResizeEdge, WindowAction};
#[cfg(feature = "picture-in-picture")]
use crate::app::PipWindow;
use kompoz_graphics::Offset;
#[cfg(feature = "picture-in-picture")]
use kompoz_lifecycle::Rational;
use kompoz_lifecycle::{PictureInPictureParams, RemoteActionIcon};
use std::rc::Rc;

/// How many of its parameters' actions the window shows (Android's usual three).
pub const PIP_MAX_ACTIONS: i32 = 3;

/// Its gap from the screen's edges, dp.
#[cfg(feature = "picture-in-picture")]
const PIP_MARGIN: f32 = 16.0;

/// What the window's controls (and the activity) ask of the core.
#[derive(Clone, Debug, PartialEq)]
pub enum PipRequest {
    /// Into picture-in-picture with these parameters (the activity's; again while in it: a new size for a new
    /// aspect ratio).
    Enter(Box<PictureInPictureParams>),
    /// Back to the window it was.
    Expand,
    /// Closed: back to the window it was, minimized.
    Close,
    /// An action of its parameters pressed, by its id.
    Action(u64),
    /// Moved or resized by the press under way, from (px in the window).
    Window(WindowAction, Offset),
}

/// The aspect ratio a window takes for `ratio` (Android's range: 1:2.39 to 2.39:1; none or not finite: 16:9).
#[cfg(feature = "picture-in-picture")]
fn ratio_of(ratio: Option<Rational>) -> f32 {
    let r = ratio.filter(|r| r.is_finite() && r.numerator() > 0).map_or(16.0 / 9.0, |r| r.float_value());
    r.clamp(1.0 / 2.39, 2.39)
}

/// The picture-in-picture window for a screen of `area` (the part windows go in: x, y, width, height, points; none:
/// unknown — 320 dp wide, where the platform puts it) and an aspect ratio of `aspect`, at `dp_per_point`: a quarter
/// of the area's width (240 to 560 dp; no more than 40 % of its height), at its bottom right, 16 dp from its edges.
#[cfg(feature = "picture-in-picture")]
pub fn pip_window(area: Option<(i32, i32, i32, i32)>, aspect: Option<Rational>, dp_per_point: f32) -> PipWindow {
    let ratio = ratio_of(aspect);
    let k = dp_per_point.max(1e-3);
    let points = |dp: f32| (dp / k).round() as i32;
    let (width_dp, height_dp) = match area {
        Some((_, _, w, h)) => {
            let (w, h) = (w as f32 * k, h as f32 * k);
            let mut width = (w * 0.25).clamp(240.0, 560.0);
            let mut height = width / ratio;
            let most = (h * 0.4).max(135.0);
            if height > most {
                height = most;
                width = height * ratio;
            }
            (width, height)
        }
        None => (320.0, 320.0 / ratio),
    };
    let (width, height) = (points(width_dp).max(1), points(height_dp).max(1));
    let position = area.map(|(x, y, w, h)| {
        let margin = points(PIP_MARGIN);
        ((x + w - width - margin).max(x), (y + h - height - margin).max(y))
    });
    let aspect = aspect.filter(|r| r.is_finite() && r.numerator() > 0).map(|r| (r.numerator(), r.denominator()));
    PipWindow { position, width, height, aspect: Some(aspect.unwrap_or((16, 9))) }
}

/// `pip` for a new aspect ratio: as much of the screen (its area kept), its bottom right corner where it was.
#[cfg(feature = "picture-in-picture")]
pub fn pip_window_resized(pip: PipWindow, aspect: Option<Rational>) -> PipWindow {
    let ratio = ratio_of(aspect);
    let area = (pip.width as f32 * pip.height as f32).max(1.0);
    let width = (area * ratio).sqrt().round().max(1.0) as i32;
    let height = (width as f32 / ratio).round().max(1.0) as i32;
    let position = pip.position.map(|(x, y)| (x + pip.width - width, y + pip.height - height));
    let aspect = aspect.filter(|r| r.is_finite() && r.numerator() > 0).map(|r| (r.numerator(), r.denominator()));
    PipWindow { position, width, height, aspect: Some(aspect.unwrap_or((16, 9))) }
}

/// An action as the window shows it.
#[derive(Clone, PartialEq, Debug)]
pub struct PipOverlayAction {
    pub id: u64,
    pub icon: RemoteActionIcon,
    pub title: String,
    pub content_description: String,
    pub enabled: bool,
    pub show_icon: bool,
}

/// What the window's controls show: its parameters' actions (the first [`PIP_MAX_ACTIONS`]) and the one that stands
/// for its close button.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct PipOverlay {
    pub actions: Vec<PipOverlayAction>,
    pub close_action: Option<u64>,
}

impl PipOverlay {
    /// The controls for `params`.
    pub fn of(params: &PictureInPictureParams) -> PipOverlay {
        let action = |a: &kompoz_lifecycle::RemoteAction| PipOverlayAction {
            id: a.id(),
            icon: a.icon().clone(),
            title: a.title().to_string(),
            content_description: a.content_description().to_string(),
            enabled: a.is_enabled(),
            show_icon: a.should_show_icon(),
        };
        PipOverlay {
            actions: params.actions().iter().take(PIP_MAX_ACTIONS as usize).map(action).collect(),
            close_action: params.close_action().map(|a| a.id()),
        }
    }
}

/// (stage 20 U2) The window's controls over the app's content in picture-in-picture (a kompozable function: the
/// overlay it shows, what its buttons and gestures ask): kompoz-pip's.
pub type PipControls = fn(PipOverlay, Rc<dyn Fn(PipRequest)>);

/// (stage 20 U2) Android's activity's own picture-in-picture (the system's window): entered with parameters (whether
/// the system did), its parameters from now on, how many actions it shows. kompoz-pip's, through its Kotlin half.
#[derive(Clone, Copy, Debug)]
pub struct ActivityPip {
    pub enter: fn(&PictureInPictureParams) -> bool,
    pub set_params: fn(&PictureInPictureParams),
    pub max_actions: fn() -> i32,
}

/// (stage 20 U2) The browser's own picture-in-picture window (Document Picture-in-Picture): whether it has it, the app
/// into it at a size (CSS pixels; whether it is, or is asked), out of it, the size the media session's entering takes
/// (0 by 0: none). kompoz-pip's, through its part of the page's glue.
#[derive(Clone, Copy, Debug)]
pub struct DocumentPip {
    pub supported: fn() -> bool,
    pub enter: fn(f64, f64) -> bool,
    pub leave: fn(),
    pub auto: fn(f64, f64),
}

/// (stage 20 U2) What the kompoz-pip library gives the core as it starts ([`set_pip_backend`]): the window's controls
/// on desktops, Android's and the browser's own picture-in-picture where it runs there.
#[derive(Clone, Copy, Debug)]
pub struct PipBackend {
    pub controls: PipControls,
    pub activity: Option<ActivityPip>,
    pub document: Option<DocumentPip>,
}

static BACKEND: std::sync::Mutex<Option<PipBackend>> = std::sync::Mutex::new(None);

/// (stage 20 U2) The picture-in-picture backend from now on (kompoz-pip's as it starts; none: the activity's
/// picture-in-picture refused, as without the library).
pub fn set_pip_backend(backend: Option<PipBackend>) {
    *BACKEND.lock().unwrap_or_else(|e| e.into_inner()) = backend;
}

/// The picture-in-picture backend (none without kompoz-pip).
pub fn pip_backend() -> Option<PipBackend> {
    *BACKEND.lock().unwrap_or_else(|e| e.into_inner())
}

/// The new size of a window of `size` resized from `edge` by the pointer having moved `delta` (points) since the
/// press, its aspect ratio `aspect` kept (the edge's own direction leading; a corner by its horizontal side), no
/// smaller than `min` on its shorter side: (width, height), and how far its top left corner moved.
pub fn resized(
    size: (i32, i32),
    edge: ResizeEdge,
    delta: (i32, i32),
    aspect: Option<(i32, i32)>,
    min: i32,
) -> ((i32, i32), (i32, i32)) {
    let (left, top, right, bottom) = edge.sides();
    let mut w = size.0
        + if right {
            delta.0
        } else if left {
            -delta.0
        } else {
            0
        };
    let mut h = size.1
        + if bottom {
            delta.1
        } else if top {
            -delta.1
        } else {
            0
        };
    let ratio = aspect.filter(|(n, d)| *n > 0 && *d > 0).map(|(n, d)| n as f32 / d as f32);
    if let Some(r) = ratio {
        if left || right {
            h = (w as f32 / r).round() as i32;
        } else {
            w = (h as f32 * r).round() as i32;
        }
        if w.min(h) < min {
            if w < h {
                w = min;
                h = (min as f32 / r).round() as i32;
            } else {
                h = min;
                w = (min as f32 * r).round() as i32;
            }
        }
    } else {
        (w, h) = (w.max(min), h.max(min));
    }
    let dx = if left { size.0 - w } else { 0 };
    let dy = if top { size.1 - h } else { 0 };
    ((w, h), (dx, dy))
}

#[cfg(all(test, feature = "picture-in-picture"))]
mod tests {
    use super::*;
    use kompoz_lifecycle::Rational;

    #[test]
    fn the_window_is_a_quarter_of_the_screen_at_its_bottom_right() {
        // (a 1920 by 1080 point screen less a 48 point taskbar, 1 dp a point)
        let p = pip_window(Some((0, 0, 1920, 1032)), Some(Rational(16, 9)), 1.0);
        assert_eq!((p.width, p.height), (480, 270));
        assert_eq!(p.position, Some((1920 - 480 - 16, 1032 - 270 - 16)));
        assert_eq!(p.aspect, Some((16, 9)));
        // (2 dp a point: 0.5 dp per point — a 3840 point wide screen of 1920 dp)
        let p = pip_window(Some((0, 0, 3840, 2160)), None, 0.5);
        assert_eq!((p.width, p.height), (960, 540), "480 by 270 dp: 16:9 without a ratio");
        // A tall ratio: no more than 40 % of the height; Android's range kept.
        let p = pip_window(Some((0, 0, 1000, 800)), Some(Rational(9, 16)), 1.0);
        assert_eq!(p.height, 320);
        assert_eq!(p.width, 180);
        let wide = pip_window(Some((0, 0, 1000, 800)), Some(Rational(10, 1)), 1.0);
        assert_eq!((wide.width, wide.height), (250, (250.0f32 / 2.39).round() as i32));
        // Unknown screen: 320 dp wide, the platform's place.
        let p = pip_window(None, Some(Rational(4, 3)), 1.0);
        assert_eq!((p.position, p.width, p.height), (None, 320, 240));
        // A second monitor's area: on it.
        let p = pip_window(Some((1920, 0, 1920, 1080)), Some(Rational(16, 9)), 1.0);
        assert_eq!(p.position, Some((1920 + 1920 - 480 - 16, 1080 - 270 - 16)));
    }

    #[test]
    fn a_new_ratio_keeps_the_area_and_the_corner() {
        let p = PipWindow { position: Some((1000, 600)), width: 480, height: 270, aspect: Some((16, 9)) };
        let q = pip_window_resized(p, Some(Rational(4, 3)));
        assert_eq!(q.aspect, Some((4, 3)));
        assert!(((q.width as f32 / q.height as f32) - 4.0 / 3.0).abs() < 0.01);
        assert_eq!(q.position, Some((1000 + 480 - q.width, 600 + 270 - q.height)));
    }

    #[test]
    fn a_resize_keeps_the_ratio() {
        let ar = Some((16, 9));
        assert_eq!(resized((480, 270), ResizeEdge::Right, (160, 0), ar, 100), ((640, 360), (0, 0)));
        assert_eq!(resized((480, 270), ResizeEdge::Left, (-160, 50), ar, 100), ((640, 360), (-160, 0)));
        assert_eq!(resized((480, 270), ResizeEdge::Top, (0, -90), ar, 100), ((640, 360), (0, -90)));
        assert_eq!(resized((480, 270), ResizeEdge::TopLeft, (-160, -10), ar, 100), ((640, 360), (-160, -90)));
        // No smaller than the least.
        assert_eq!(resized((480, 270), ResizeEdge::BottomRight, (-470, -260), ar, 100).0, (178, 100));
        // No ratio: each side as dragged.
        assert_eq!(resized((480, 270), ResizeEdge::BottomRight, (20, 30), None, 100), ((500, 300), (0, 0)));
    }
}
