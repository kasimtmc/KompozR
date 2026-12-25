//! (stage 19; stage 20 U2: kompoz-pip's) The picture-in-picture window's controls, drawn by KompozR over the app's
//! content on desktops (Android's are the system's): shown while the pointer is over the window (a tap shows or hides
//! them on a touch screen), over a scrim — the expand button in the middle (back to the window it was, as Android's),
//! the close button at the top right (the window back as it was, then minimized: Android's activity stopped, which a
//! player hears to pause), the parameters' actions along the bottom (at most
//! [`PIP_MAX_ACTIONS`](kompoz_platform::PIP_MAX_ACTIONS), their icons: an image's bytes, or Android's media icons by
//! their names). A drag moves the window, a drag from its edges and corners resizes it (its aspect ratio kept where
//! the platform can), a double click expands it.
//!
//! Without actions of its own, the app's media session's controls ([`pip_media_controls`]), as Android's system shows
//! them from the app's `MediaSession` where its parameters have none: play or pause as the session plays, previous
//! and next where it has them, each sending the session its command (kompoz-media-session's active session, through
//! the core's `backend::active_media`: the latest `MediaSessionEffect` composed). The app's actions, given, win.

use kompoz_foundation::prelude::*;
use kompoz_graphics::{
    BlendMode, CircleShape, Color, ColorFilter, Dp, ImageVector, PathFillType, SolidColor, StrokeCap, StrokeJoin,
    UnitExt, VectorPath, add_path_nodes,
};
use kompoz_lifecycle::RemoteActionIcon;
use kompoz_platform::backend::{ActiveMediaState, MediaCommand, active_media};
use kompoz_platform::{PipOverlay, PipOverlayAction, PipRequest, ResizeEdge, WindowAction};
use kompoz_runtime::{key, kompozable, mutable_state_of, remember, remember_keyed};
use kompoz_ui::input::{AwaitPointerEventScope, PointerEvent, PointerEventType, PointerInputScope};
use kompoz_ui::platform::PointerIcon;
use kompoz_ui::semantics::Role;
use kompoz_ui::strings::LocalStrings;
use kompoz_ui::{Alignment, Modifier};
use std::rc::Rc;

/// The band along its edges a drag resizes it from, dp.
const PIP_EDGE: Dp = Dp(8.0);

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
    pub fn command(self) -> MediaCommand {
        match self {
            PipMediaControl::Previous => MediaCommand::Previous,
            PipMediaControl::PlayPause { playing: true } => MediaCommand::Pause,
            PipMediaControl::PlayPause { playing: false } => MediaCommand::Play,
            PipMediaControl::Next => MediaCommand::Next,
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
pub fn pip_media_controls(overlay: &PipOverlay, session: Option<&ActiveMediaState>) -> Vec<PipMediaControl> {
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
    // (the backend's provider: kompoz-media-session's active session, its state read here — recomposed as whether it
    // plays or has a previous or a next item changes, not as its position goes on)
    let Some(session) = active_media() else { return };
    for control in pip_media_controls(&PipOverlay::default(), Some(&session.state)) {
        let send = session.send.clone();
        let label = control.label(&strings);
        // (keyed by its place: play and pause are one button whose icon follows the session)
        let (place, size) = match control {
            PipMediaControl::Previous => (0, 40.dp()),
            PipMediaControl::PlayPause { .. } => (1, 48.dp()),
            PipMediaControl::Next => (2, 40.dp()),
        };
        key(&place, move || {
            let send = send.clone();
            PipButton(
                named_icon(control.icon()).expect("a media icon"),
                label.clone(),
                size,
                true,
                Rc::new(move || send(control.command())),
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
///
/// The core's frame composes it (an app never does: its overlay and requests are the platform's), so it is no
/// Kotlin API: hidden from the Kotlin index and the documentation.
#[doc(hidden)]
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

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_lifecycle::RemoteActionIcon;
    use kompoz_platform::backend::{ActiveMediaState, MediaCommand};
    use kompoz_platform::{PIP_MAX_ACTIONS, PipOverlay};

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
        let state = |playing, has_previous, has_next| ActiveMediaState { playing, has_previous, has_next };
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
        assert_eq!(PlayPause { playing: true }.command(), MediaCommand::Pause);
        assert_eq!(PlayPause { playing: false }.command(), MediaCommand::Play);
        assert_eq!(Previous.command(), MediaCommand::Previous);
        assert_eq!(Next.command(), MediaCommand::Next);
        assert_eq!(PlayPause { playing: true }.icon(), "ic_media_pause");
        assert_eq!(PlayPause { playing: false }.icon(), "ic_media_play");
        for c in [Previous, PlayPause { playing: true }, PlayPause { playing: false }, Next] {
            assert!(named_icon(c.icon()).is_some());
        }
    }
}
