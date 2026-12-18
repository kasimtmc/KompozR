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
//! Its controls, drawn by KompozR over the app's content (Android's are the system's): shown while the pointer is
//! over the window (a tap shows or hides them on a touch screen), over a scrim — the expand button in the middle
//! (back to the window it was, as Android's), the close button at the top right (the window back as it was, then
//! minimized: Android's activity stopped, which a player hears to pause), the parameters' actions along the bottom
//! (at most [`PIP_MAX_ACTIONS`], their icons: an image's bytes, or Android's media icons by their names). A drag moves
//! the window, a drag from its edges and corners resizes it (its aspect ratio kept where the platform can), a double
//! click expands it.
//!
//! Without actions of its own, the app's media session's controls ([`pip_media_controls`]), as Android's system shows
//! them from the app's `MediaSession` where its parameters have none: play or pause as the session plays, previous
//! and next where it has them, each sending the session its command (kompoz-media-session's active session: the
//! latest `MediaSessionEffect` composed). The app's actions, given, win.

use super::{ResizeEdge, WindowAction};
use crate::app::PipWindow;
use kompoz_foundation::prelude::*;
use kompoz_graphics::{
    BlendMode, CircleShape, Color, ColorFilter, Dp, ImageVector, Offset, PathFillType, SolidColor, StrokeCap,
    StrokeJoin, UnitExt, VectorPath, add_path_nodes,
};
use kompoz_lifecycle::{PictureInPictureParams, Rational, RemoteActionIcon};
use kompoz_media_session::{ActiveMediaSession, SessionCommand, SessionState, active_media_session};
use kompoz_runtime::{key, kompozable, mutable_state_of, remember, remember_keyed};
use kompoz_ui::input::{AwaitPointerEventScope, PointerEvent, PointerEventType, PointerInputScope};
use kompoz_ui::platform::PointerIcon;
use kompoz_ui::semantics::Role;
use kompoz_ui::strings::LocalStrings;
use kompoz_ui::{Alignment, Modifier};
use std::rc::Rc;

/// How many of its parameters' actions the window shows (Android's usual three).
pub const PIP_MAX_ACTIONS: i32 = 3;

/// Its gap from the screen's edges, dp.
const PIP_MARGIN: f32 = 16.0;

/// The band along its edges a drag resizes it from, dp.
const PIP_EDGE: Dp = Dp(8.0);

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
fn ratio_of(ratio: Option<Rational>) -> f32 {
    let r = ratio.filter(|r| r.is_finite() && r.numerator() > 0).map_or(16.0 / 9.0, |r| r.float_value());
    r.clamp(1.0 / 2.39, 2.39)
}

/// The picture-in-picture window for a screen of `area` (the part windows go in: x, y, width, height, points; none:
/// unknown — 320 dp wide, where the platform puts it) and an aspect ratio of `aspect`, at `dp_per_point`: a quarter
/// of the area's width (240 to 560 dp; no more than 40 % of its height), at its bottom right, 16 dp from its edges.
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

/// A Material icon as Compose's `materialIcon` makes one: 24 by 24, one path filled black.
fn material_icon(name: &str, path_data: &str) -> ImageVector {
    ImageVector::Builder(name, Dp(24.0), Dp(24.0), 24.0, 24.0, Color::Unspecified, BlendMode::SrcIn, false)
        .add_path_of(VectorPath {
            path_data: add_path_nodes(path_data),
            path_fill_type: PathFillType::NonZero,
            fill: Some(SolidColor(Color::Black)),
            stroke_line_width: 1.0,
            stroke_line_cap: StrokeCap::Butt,
            stroke_line_join: StrokeJoin::Bevel,
            stroke_line_miter: 1.0,
            ..VectorPath::default()
        })
        .build()
}

/// Material icons' paths (Apache-2.0, as Compose's material-icons): the close and expand buttons', and the ones
/// Android's media drawables stand for (`ic_media_play` …, what an app's actions name with
/// `Icon.createWithResource("android", …)`).
fn icon_path(name: &str) -> Option<(&'static str, &'static str)> {
    Some(match name {
        "close" | "ic_menu_close_clear_cancel" => (
            "Filled.Close",
            "M19,6.41L17.59,5 12,10.59 6.41,5 5,6.41 10.59,12 5,17.59 6.41,19 12,13.41 17.59,19 19,17.59 13.41,12z",
        ),
        "expand" => ("Filled.OpenInFull", "M21,11l0,-8l-8,0l3.29,3.29l-10,10l-3.29,-3.29l0,8l8,0l-3.29,-3.29l10,-10Z"),
        "ic_media_play" => ("Filled.PlayArrow", "M8,5v14l11,-7z"),
        "ic_media_pause" => ("Filled.Pause", "M6,19h4L10,5L6,5v14ZM14,5v14h4L18,5h-4Z"),
        "ic_media_next" => ("Filled.SkipNext", "M6,18l8.5,-6L6,6v12ZM16,6v12h2V6h-2Z"),
        "ic_media_previous" => ("Filled.SkipPrevious", "M6,6h2v12L6,18ZM9.5,12l8.5,6L18,6Z"),
        "ic_media_ff" => ("Filled.FastForward", "M4,18l8.5,-6L4,6v12ZM13,6v12l8.5,-6L13,6Z"),
        "ic_media_rew" => ("Filled.FastRewind", "M11,18L11,6l-8.5,6l8.5,6ZM11.5,12l8.5,6L20,6l-8.5,6Z"),
        "ic_media_stop" => ("Filled.Stop", "M6,6h12v12H6Z"),
        _ => return None,
    })
}

/// The vector of a named icon (none: no such).
pub fn named_icon(name: &str) -> Option<ImageVector> {
    icon_path(name).map(|(n, p)| material_icon(n, p))
}

/// A control of the app's media session the window shows where its parameters have no actions (Android's system's
/// from the app's `MediaSession`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PipMediaControl {
    /// The previous item.
    Previous,
    /// Play or pause: pause while the session plays (its icon pause), play otherwise.
    PlayPause { playing: bool },
    /// The next item.
    Next,
}

impl PipMediaControl {
    /// What pressing it sends the session.
    pub fn command(self) -> SessionCommand {
        match self {
            PipMediaControl::Previous => SessionCommand::Previous,
            PipMediaControl::PlayPause { playing: true } => SessionCommand::Pause,
            PipMediaControl::PlayPause { playing: false } => SessionCommand::Play,
            PipMediaControl::Next => SessionCommand::Next,
        }
    }

    /// Its icon's name ([`named_icon`]'s: Android's media drawables').
    pub fn icon(self) -> &'static str {
        match self {
            PipMediaControl::Previous => "ic_media_previous",
            PipMediaControl::PlayPause { playing: true } => "ic_media_pause",
            PipMediaControl::PlayPause { playing: false } => "ic_media_play",
            PipMediaControl::Next => "ic_media_next",
        }
    }

    /// What it is said as, in the app's language.
    fn label(self, strings: &kompoz_ui::strings::Strings) -> String {
        match self {
            PipMediaControl::Previous => strings.previous.clone(),
            PipMediaControl::PlayPause { playing: true } => strings.pause.clone(),
            PipMediaControl::PlayPause { playing: false } => strings.play.clone(),
            PipMediaControl::Next => strings.next.clone(),
        }
    }
}

/// The media controls the window shows for `overlay` with the app's media session's state `session` (whether it
/// plays, has a previous and a next item; none: no session open): none where the parameters have actions of their
/// own (the app's win, as on Android) or without a session; otherwise play/pause, previous before it and next after
/// it where the session has them.
pub fn pip_media_controls(overlay: &PipOverlay, session: Option<&SessionState>) -> Vec<PipMediaControl> {
    let Some(session) = session.filter(|_| overlay.actions.is_empty()) else { return Vec::new() };
    let mut controls = Vec::with_capacity(3);
    if session.has_previous {
        controls.push(PipMediaControl::Previous);
    }
    controls.push(PipMediaControl::PlayPause { playing: session.playing });
    if session.has_next {
        controls.push(PipMediaControl::Next);
    }
    controls
}

/// What of the active session the controls show (read in a composition: recomposed as whether it plays or has a
/// previous or a next item changes, not as its position goes on).
fn shown_state(session: &ActiveMediaSession) -> SessionState {
    SessionState {
        playing: session.is_playing(),
        has_next: session.has_next(),
        has_previous: session.has_previous(),
        ..SessionState::default()
    }
}

/// The cursor over an edge or a corner.
fn edge_icon(edge: ResizeEdge) -> PointerIcon {
    match edge {
        ResizeEdge::Left | ResizeEdge::Right => PointerIcon::ResizeHorizontal,
        ResizeEdge::Top | ResizeEdge::Bottom => PointerIcon::ResizeVertical,
        _ => PointerIcon::Move,
    }
}

/// A round button of the controls: `icon`, said as `label`.
#[kompozable]
fn PipButton(icon: ImageVector, label: String, size: Dp, enabled: bool, on_click: Rc<dyn Fn()>) {
    let tint = if enabled { Color::White } else { Color::White.copy(alpha = 0.38) };
    Box(
        modifier = Modifier.size(size).clip(CircleShape).clickable(
            enabled = enabled,
            role = Some(Role::Button),
            on_click = move || on_click(),
        ),
        content_alignment = Alignment::Center,
        content = move || {
            VectorImage(
                icon.clone(),
                Some(label.clone()),
                modifier = Modifier.size(Dp(size.0 * 0.6)),
                color_filter = Some(ColorFilter::tint(tint, BlendMode::SrcIn)),
            );
        },
    );
}

/// An action of the parameters: its icon (an image's, or a named one's) unless it shows its title alone.
#[kompozable]
fn PipActionView(action: PipOverlayAction, act: Rc<dyn Fn(PipRequest)>) {
    let id = action.id;
    let on_click: Rc<dyn Fn()> = Rc::new(move || act(PipRequest::Action(id)));
    let label = if action.content_description.is_empty() { action.title.clone() } else { action.content_description };
    let bitmap = remember_keyed(action.icon.clone(), {
        let icon = action.icon.clone();
        move || match &icon {
            RemoteActionIcon::Data(bytes) => kompoz_graphics::image::decode_to_image_bitmap(bytes),
            RemoteActionIcon::Resource { .. } => None,
        }
    });
    let vector = match &action.icon {
        RemoteActionIcon::Resource { name, .. } => named_icon(name),
        RemoteActionIcon::Data(_) => None,
    };
    match (action.show_icon, vector, bitmap) {
        (true, Some(icon), _) => PipButton(icon, label, 40.dp(), action.enabled, on_click),
        (true, None, Some(bitmap)) => {
            let enabled = action.enabled;
            Box(
                modifier = Modifier.size(40.dp()).clip(CircleShape).clickable(
                    enabled = enabled,
                    role = Some(Role::Button),
                    on_click = move || on_click(),
                ),
                content_alignment = Alignment::Center,
                content = move || {
                    BitmapImage(
                        bitmap.clone(),
                        Some(label.clone()),
                        modifier = Modifier.size(24.dp()),
                        alpha = if enabled { 1.0 } else { 0.38 },
                    );
                },
            );
        }
        _ => {
            let enabled = action.enabled;
            let title = action.title.clone();
            Box(
                modifier = Modifier.height(40.dp()).clip(CircleShape).clickable(
                    enabled = enabled,
                    role = Some(Role::Button),
                    on_click = move || on_click(),
                ),
                content_alignment = Alignment::Center,
                content = move || {
                    BasicText(
                        title.clone(),
                        modifier = Modifier.padding_hv(horizontal = 12.dp()),
                        style = kompoz_text::TextStyle {
                            color: if enabled { Color::White } else { Color::White.copy(alpha = 0.38) },
                            font_size: 14.sp(),
                            ..kompoz_text::TextStyle::Default
                        },
                        max_lines = 1,
                    );
                },
            );
        }
    }
}

/// The app's media session's controls (see [`pip_media_controls`]; the parameters have no actions here), each
/// sending the session its command; nothing without a session.
#[kompozable]
fn PipMediaControls(strings: kompoz_ui::strings::Strings) {
    let Some(session) = active_media_session() else { return };
    let state = shown_state(&session);
    for control in pip_media_controls(&PipOverlay::default(), Some(&state)) {
        let session = session.clone();
        let label = control.label(&strings);
        // (keyed by its place: play and pause are one button whose icon follows the session)
        let (place, size) = match control {
            PipMediaControl::Previous => (0, 40.dp()),
            PipMediaControl::PlayPause { .. } => (1, 48.dp()),
            PipMediaControl::Next => (2, 40.dp()),
        };
        key(&place, move || {
            let session = session.clone();
            PipButton(
                named_icon(control.icon()).expect("a media icon"),
                label.clone(),
                size,
                true,
                Rc::new(move || session.send(control.command())),
            );
        });
    }
}

/// A band along an edge (or a corner's square) a drag resizes the window from.
#[kompozable]
fn PipEdge(edge: ResizeEdge, act: Rc<dyn Fn(PipRequest)>) {
    let (left, top, right, bottom) = edge.sides();
    let horizontal = left || right;
    let vertical = top || bottom;
    let corner = horizontal && vertical;
    let alignment = match (left, top, right, bottom) {
        (true, true, _, _) => Alignment::TopStart,
        (_, true, true, _) => Alignment::TopEnd,
        (true, _, _, true) => Alignment::BottomStart,
        (_, _, true, true) => Alignment::BottomEnd,
        (true, ..) => Alignment::CenterStart,
        (_, true, ..) => Alignment::TopCenter,
        (_, _, true, _) => Alignment::CenterEnd,
        _ => Alignment::BottomCenter,
    };
    let size = if corner {
        Modifier.size(Dp(PIP_EDGE.0 * 2.0))
    } else if horizontal {
        Modifier.width(PIP_EDGE).fill_max_height()
    } else {
        Modifier.height(PIP_EDGE).fill_max_width()
    };
    Box(modifier = Modifier.align(alignment).then(size).pointer_hover_icon(edge_icon(edge)).pointer_input(
        edge as i32,
        move |s: PointerInputScope| {
            let act = act.clone();
            async move {
                s.detect_drag_gestures(|_, _| {})
                    .on_drag_start(move |at| act(PipRequest::Window(WindowAction::Resize(edge), at)))
                    .await;
            }
        },
    ));
}

/// The window's controls over the app's content (see the module): shown while the pointer is over it (a tap shows or
/// hides them), a drag moving the window, a double click expanding it, its edges resizing it.
#[kompozable]
pub fn PipControlsView(overlay: PipOverlay, act: Rc<dyn Fn(PipRequest)>) {
    let shown = remember(|| mutable_state_of(false));
    let strings = LocalStrings.current();
    let (enter, leave, toggle) = (shown.clone(), shown.clone(), shown.clone());
    let (drag, taps) = (act.clone(), act.clone());
    let gestures = Modifier
        .fill_max_size()
        .on_pointer_event(PointerEventType::Enter, move |_: &AwaitPointerEventScope, _: &PointerEvent| {
            enter.set(true);
        })
        .on_pointer_event(PointerEventType::Exit, move |_: &AwaitPointerEventScope, _: &PointerEvent| {
            leave.set(false);
        })
        .pointer_input(0, move |s: PointerInputScope| {
            let act = drag.clone();
            async move {
                s.detect_drag_gestures(|_, _| {})
                    .on_drag_start(move |at| act(PipRequest::Window(WindowAction::Move, at)))
                    .await;
            }
        })
        .pointer_input(1, move |s: PointerInputScope| {
            let (act, toggle) = (taps.clone(), toggle.clone());
            async move {
                s.detect_tap_gestures()
                    .on_tap(move |_| toggle.set(!toggle.get()))
                    .on_double_tap(move |_| act(PipRequest::Expand))
                    .await;
            }
        });
    let visible = shown.get();
    Box(
        modifier = gestures.test_tag("kompoz-pip-controls"),
        content = move || {
            if visible {
                let act = act.clone();
                let close = act.clone();
                let custom_close = overlay.close_action;
                Box(modifier = Modifier.fill_max_size().background(Color::Black.copy(alpha = 0.4)));
                Box(
                    modifier = Modifier.align(Alignment::TopEnd).padding(4.dp()),
                    content = move || {
                        let close = close.clone();
                        PipButton(
                            named_icon("close").expect("close"),
                            strings.close.clone(),
                            32.dp(),
                            true,
                            Rc::new(move || {
                                if let Some(id) = custom_close {
                                    close(PipRequest::Action(id));
                                }
                                close(PipRequest::Close);
                            }),
                        );
                    },
                );
                let expand = act.clone();
                Box(
                    modifier = Modifier.align(Alignment::Center),
                    content = move || {
                        let expand = expand.clone();
                        PipButton(
                            named_icon("expand").expect("expand"),
                            strings.expand.clone(),
                            48.dp(),
                            true,
                            Rc::new(move || expand(PipRequest::Expand)),
                        );
                    },
                );
                let actions = overlay.actions.clone();
                let media_strings = strings.clone();
                Row(
                    modifier = Modifier.align(Alignment::BottomCenter).padding(4.dp()),
                    horizontal_arrangement = Arrangement::spaced_by(8.dp()),
                    vertical_alignment = Alignment::CenterVertically,
                    content = move || {
                        for a in &actions {
                            let (a, act) = (a.clone(), act.clone());
                            key(&a.id, move || PipActionView(a, act));
                        }
                        if actions.is_empty() {
                            PipMediaControls(media_strings.clone());
                        }
                    },
                );
            }
            for edge in [
                ResizeEdge::Left,
                ResizeEdge::Top,
                ResizeEdge::Right,
                ResizeEdge::Bottom,
                ResizeEdge::TopLeft,
                ResizeEdge::TopRight,
                ResizeEdge::BottomLeft,
                ResizeEdge::BottomRight,
            ] {
                let act = act.clone();
                key(&(edge as i32), move || PipEdge(edge, act));
            }
        },
    );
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

#[cfg(test)]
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

    #[test]
    fn controls_take_the_parameters_first_actions() {
        use kompoz_lifecycle::{PictureInPictureParamsBuilder, RemoteAction};
        let icon = RemoteActionIcon::create_with_resource("android", "ic_media_pause");
        let actions: Vec<RemoteAction> =
            (0..5).map(|i| RemoteAction(icon.clone(), format!("a{i}"), "", || {})).collect();
        let close = RemoteAction(icon.clone(), "close", "", || {});
        let params =
            PictureInPictureParamsBuilder().set_actions(actions.clone()).set_close_action(Some(close.clone())).build();
        let o = PipOverlay::of(&params);
        assert_eq!(o.actions.len(), PIP_MAX_ACTIONS as usize);
        assert_eq!(o.actions[0].id, actions[0].id());
        assert_eq!(o.close_action, Some(close.id()));
        assert!(named_icon("ic_media_pause").is_some() && named_icon("ic_launcher").is_none());
    }

    #[test]
    fn without_actions_the_media_session_gives_the_controls() {
        use PipMediaControl::*;
        use kompoz_lifecycle::{PictureInPictureParamsBuilder, RemoteAction};
        let none = PipOverlay::of(&PictureInPictureParamsBuilder().build());
        let state = |playing, has_previous, has_next| SessionState {
            playing,
            has_previous,
            has_next,
            ..SessionState::default()
        };
        // No session open: nothing.
        assert_eq!(pip_media_controls(&none, None), vec![]);
        // Paused, a single item: play alone; playing: pause.
        assert_eq!(pip_media_controls(&none, Some(&state(false, false, false))), vec![PlayPause { playing: false }]);
        assert_eq!(pip_media_controls(&none, Some(&state(true, false, false))), vec![PlayPause { playing: true }]);
        // Previous and next where the session has them, around it.
        assert_eq!(
            pip_media_controls(&none, Some(&state(true, true, true))),
            vec![Previous, PlayPause { playing: true }, Next]
        );
        assert_eq!(
            pip_media_controls(&none, Some(&state(false, false, true))),
            vec![PlayPause { playing: false }, Next]
        );
        // The app's own actions win.
        let icon = RemoteActionIcon::create_with_resource("android", "ic_media_play");
        let own = PipOverlay::of(
            &PictureInPictureParamsBuilder().set_actions(vec![RemoteAction(icon, "a", "", || {})]).build(),
        );
        assert_eq!(pip_media_controls(&own, Some(&state(true, true, true))), vec![]);
        // What each sends, its icon one of the named ones.
        assert_eq!(PlayPause { playing: true }.command(), SessionCommand::Pause);
        assert_eq!(PlayPause { playing: false }.command(), SessionCommand::Play);
        assert_eq!(Previous.command(), SessionCommand::Previous);
        assert_eq!(Next.command(), SessionCommand::Next);
        assert_eq!(PlayPause { playing: true }.icon(), "ic_media_pause");
        assert_eq!(PlayPause { playing: false }.icon(), "ic_media_play");
        for c in [Previous, PlayPause { playing: true }, PlayPause { playing: false }, Next] {
            assert!(named_icon(c.icon()).is_some());
        }
    }
}
