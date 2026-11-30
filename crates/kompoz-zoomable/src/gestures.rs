//! telephoto's `Modifier.zoomable`: its gestures (its tappableAndQuickZoomable and transformable nodes, as one
//! handler: their order on one node would otherwise be up to the host), the keyboard and the wheel, the drawing.

use crate::spec::{
    DoubleClickToZoomListener, EnabledZoomGestures, OverzoomEffect, PanDirection, ShortcutEvent, ZoomDirection,
};
use crate::state::{Boundary, Data, Priority, ZoomableState, fling, settle};
use kompoz_animation::{AnimationSpec, snap};
use kompoz_foundation::interaction::PressInteraction;
use kompoz_foundation::prelude::*;
use kompoz_graphics::Offset;
use kompoz_runtime::named;
use kompoz_ui::Modifier;
use kompoz_ui::input::{
    AwaitPointerEventScope, KeyEvent, KeyEventType, PointerEvent, PointerEventPass, PointerEventType,
    PointerInputScope, PointerType, VelocityTracker,
};
use kompoz_ui::layout::TransformOrigin;
use kompoz_ui::platform::HapticFeedbackType;
use std::f32::consts::PI;
use std::rc::Rc;
use std::sync::Arc;

/// What the gesture handler reads (the latest options).
#[derive(Clone)]
struct Options {
    gestures: EnabledZoomGestures,
    on_click: Option<Rc<dyn Fn(Offset)>>,
    on_long_click: Option<Rc<dyn Fn(Offset)>>,
    on_double_click: Option<DoubleClickToZoomListener>,
    interaction_source: Option<MutableInteractionSource>,
}

fn snap_spec() -> Arc<dyn AnimationSpec<f32>> {
    Arc::new(snap::<f32>())
}

fn launch(d: &Rc<Data>, f: impl std::future::Future<Output = ()> + 'static) {
    let scope = d.scope.borrow().clone();
    if let Some(scope) = scope {
        scope.launch(f);
    }
}

fn haptic(d: &Rc<Data>, kind: HapticFeedbackType) {
    if let Some(h) = d.haptics.borrow().as_ref() {
        h.perform_haptic_feedback(kind);
    }
}

fn haptic_for(effect: OverzoomEffect) -> HapticFeedbackType {
    if effect == OverzoomEffect::NoLimits { HapticFeedbackType::GestureEnd } else { HapticFeedbackType::Reject }
}

/// A gesture's end: a fling within the limits, else a buzz and the zoom springs back.
fn on_transform_stopped(d: &Rc<Data>, velocity: Offset) {
    let Some(i) = d.inputs() else { return };
    match d.overzoom_boundary() {
        Boundary::WithinBounds => launch(d, fling(d.clone(), velocity)),
        b => {
            let effect = if b == Boundary::OverZoomed {
                i.zoom_spec.maximum.overzoom_effect
            } else {
                i.zoom_spec.minimum.overzoom_effect
            };
            haptic(d, haptic_for(effect));
            launch(d, settle(d.clone()));
        }
    }
}

fn on_quick_zoom_stopped(d: &Rc<Data>) {
    if d.overzoom_boundary() == Boundary::WithinBounds {
        return;
    }
    haptic(d, HapticFeedbackType::Reject);
    launch(d, settle(d.clone()));
}

fn handle_shortcut(state: &ZoomableState, shortcut: ShortcutEvent) {
    match shortcut {
        ShortcutEvent::Zoom { direction, zoom_factor, centroid } => {
            let factor = if direction == ZoomDirection::In { 1.0 + zoom_factor } else { 1.0 - zoom_factor };
            launch(&state.data, state.zoom_by_with(factor, centroid, snap_spec()));
        }
        ShortcutEvent::Pan { direction, pan_offset } => {
            if state.content_transformation().user_zoom.partial_cmp(&1.0) != Some(std::cmp::Ordering::Greater) {
                return; // (nothing to pan to)
            }
            let by = match direction {
                PanDirection::Up => Offset::new(0.0, pan_offset),
                PanDirection::Down => Offset::new(0.0, -pan_offset),
                PanDirection::Left => Offset::new(pan_offset, 0.0),
                PanDirection::Right => Offset::new(-pan_offset, 0.0),
            };
            launch(&state.data, state.pan_by_with(by, snap_spec()));
        }
    }
}

fn any_pressed(e: &PointerEvent) -> bool {
    e.changes.iter().any(|c| c.pressed)
}

fn pressed_count(e: &PointerEvent) -> usize {
    e.changes.iter().filter(|c| c.pressed || c.previous_pressed).count()
}

fn consume_moves(e: &PointerEvent) {
    for c in &e.changes {
        if c.position != c.previous_position {
            c.consume();
        }
    }
}

fn is_aside(t: PointerEventType) -> bool {
    matches!(t, PointerEventType::Scroll | PointerEventType::Enter | PointerEventType::Exit)
        || matches!(
            t,
            PointerEventType::ScaleStart
                | PointerEventType::ScaleChange
                | PointerEventType::ScaleEnd
                | PointerEventType::PanStart
                | PointerEventType::PanMove
                | PointerEventType::PanEnd
        )
}

/// One gesture's pinch, pan and rotation (telephoto's fork of Compose's detectZoom): past the touch slop (at once
/// with two fingers; a lone finger's pan only where it moves the content), each step goes to the state and the moves
/// are consumed; the first finger's velocity for the fling.
struct TransformTracker {
    d: Rc<Data>,
    gestures: EnabledZoomGestures,
    tracked: kompoz_ui::input::PointerId,
    velocity: VelocityTracker,
    zoom: f32,
    rotation: f32,
    pan: Offset,
    past: bool,
    generation: u64,
}

impl TransformTracker {
    fn new(d: Rc<Data>, gestures: EnabledZoomGestures, tracked: kompoz_ui::input::PointerId) -> TransformTracker {
        TransformTracker {
            d,
            gestures,
            tracked,
            velocity: VelocityTracker::new(),
            zoom: 1.0,
            rotation: 0.0,
            pan: Offset::Zero,
            past: false,
            generation: 0,
        }
    }

    fn can_pan(&self, delta: Offset) -> bool {
        self.gestures.pan() && self.d.can_consume_pan_change(delta)
    }

    /// A step: whether the transformation runs (past the slop).
    fn step(&mut self, e: &PointerEvent, slop: f32) -> bool {
        if let Some(c) = e.changes.iter().find(|c| c.id == self.tracked) {
            self.velocity.add_position(c.uptime_millis, c.position);
        }
        let zoom_change = if self.gestures.pinch_to_zoom() { e.calculate_zoom() } else { 1.0 };
        let rotation_change = e.calculate_rotation();
        let pan_change = e.calculate_pan();
        let fingers = pressed_count(e);
        if !self.past {
            self.zoom *= zoom_change;
            self.rotation += rotation_change;
            self.pan = self.pan + pan_change;
            let size = e.calculate_centroid_size(false);
            let zoom_motion = (1.0 - self.zoom).abs() * size;
            let rotation_motion = (self.rotation * PI * size / 180.0).abs();
            let pan_motion = self.pan.get_distance();
            let pinch = self.gestures.pinch_to_zoom() && (fingers > 1 || zoom_motion > slop || rotation_motion > slop);
            if pinch || (pan_motion > slop && self.can_pan(pan_change)) {
                self.past = true;
                self.generation = self.d.begin(Priority::UserInput);
            }
        }
        if self.past {
            if self.d.current(self.generation)
                && (zoom_change != 1.0
                    || (self.gestures.pinch_to_zoom() && rotation_change != 0.0)
                    || (pan_change != Offset::Zero && self.can_pan(pan_change)))
            {
                self.d.transform_by(zoom_change, pan_change, e.calculate_centroid(false));
            }
            consume_moves(e);
        }
        self.past
    }

    /// The gesture's end: the fling (none if it was taken away).
    fn stop(&mut self, cancelled: bool, max_velocity: f32) {
        if !self.past {
            return;
        }
        self.d.end(self.generation);
        let mut v = if cancelled {
            Offset::Zero
        } else {
            let v = self.velocity.calculate_velocity();
            Offset::new(v.x, v.y)
        };
        if !v.x.is_finite() || !v.y.is_finite() {
            v = Offset::new(max_velocity, max_velocity);
        }
        let v = Offset::new(v.x.clamp(-max_velocity, max_velocity), v.y.clamp(-max_velocity, max_velocity));
        on_transform_stopped(&self.d, v);
    }
}

/// Waits for the next event, or none once `left_millis` have gone by.
async fn next_within(s: &AwaitPointerEventScope, left_millis: i64) -> Option<PointerEvent> {
    s.with_timeout(left_millis.max(0), |s| async move { s.await_pointer_event().await }).await.ok()
}

/// Whether the event just seen was consumed by the time its final pass comes (Compose's tap and zoom detectors'
/// check: what is around it took it).
async fn taken_in_final_pass(s: &AwaitPointerEventScope) -> bool {
    let e = s.await_pointer_event_with(PointerEventPass::Final).await;
    e.changes.iter().any(|c| c.is_consumed())
}

/// An event that isn't a pointer's (the wheel, a touchpad's pinch) between gestures: its shortcut or its zoom.
fn aside_event(state: &ZoomableState, gestures: EnabledZoomGestures, e: &PointerEvent) {
    let d = &state.data;
    if e.changes.iter().any(|c| c.is_consumed()) {
        return;
    }
    if e.r#type == PointerEventType::Scroll {
        let spec = d.hardware_shortcuts_spec.peek();
        if spec.enabled
            && let Some(shortcut) = (spec.shortcut_detector.detect_scroll)(e)
        {
            e.changes.iter().for_each(|c| c.consume());
            handle_shortcut(state, shortcut);
        }
        return;
    }
    // A touchpad's pinch, Ctrl and the wheel (transformable's, here): zoomed at once, within the limits.
    if e.r#type == PointerEventType::ScaleChange && gestures.pinch_to_zoom() {
        let factor: f32 = e.changes.iter().map(|c| c.scale_factor).product();
        if factor != 1.0 && factor.is_finite() {
            e.changes.iter().for_each(|c| c.consume());
            let centroid = e.changes.first().map_or(Offset::Unspecified, |c| c.position);
            launch(d, state.zoom_by_with(factor, centroid, snap_spec()));
        }
    }
}

/// Taps, long presses, double taps, quick zoom (double tap and drag), pinches and pans of one gesture.
async fn zoomable_gesture(s: AwaitPointerEventScope, state: ZoomableState, o: Options) {
    let d = state.data.clone();
    let e = s.await_pointer_event().await;
    if e.r#type != PointerEventType::Press {
        if is_aside(e.r#type) {
            aside_event(&state, o.gestures, &e);
        }
        return;
    }
    let config = s.view_configuration();
    let Some(first_down) = e.changes.first().cloned() else { return };
    let taps_wanted =
        o.on_click.is_some() || o.on_long_click.is_some() || o.on_double_click.is_some() || o.gestures.quick_zoom();
    let transforms = o.gestures.pinch_to_zoom() || o.gestures.pan();
    // (a mouse's slop: telephoto's pointerSlop)
    let slop =
        if first_down.r#type == PointerType::Mouse { config.touch_slop * (0.125 / 18.0) } else { config.touch_slop };
    let max_velocity = config.maximum_fling_velocity;
    let press = |at: Offset| -> Option<PressInteraction::Press> {
        let source = o.interaction_source.as_ref()?;
        let p = PressInteraction::Press::new(at);
        source.try_emit(p);
        Some(p)
    };
    let end_press = |p: Option<PressInteraction::Press>, released: bool| {
        if let (Some(p), Some(source)) = (p, o.interaction_source.as_ref()) {
            if released {
                source.try_emit(PressInteraction::Release::new(p));
            } else {
                source.try_emit(PressInteraction::Cancel::new(p));
            }
        }
    };

    if taps_wanted {
        first_down.consume();
    }
    d.stop(Priority::Default); // a press stops a fling (not a double tap's zoom)
    let first_press = press(first_down.position);
    let mut transform = TransformTracker::new(d.clone(), o.gestures, first_down.id);
    transform.velocity.add_position(first_down.uptime_millis, first_down.position);
    let mut tap_cancelled = !taps_wanted;
    let mut first_up = None;
    let long_press_at =
        o.on_long_click.as_ref().map(|_| first_down.uptime_millis + config.long_press_timeout.as_millis() as i64);

    // The first press: a tap, a long press, or a transformation.
    let (mut long_pressed, mut cancelled) = (false, false);
    let mut last_uptime = first_down.uptime_millis;
    loop {
        let ev = match long_press_at {
            Some(at) if !tap_cancelled && !transform.past => match next_within(&s, at - last_uptime).await {
                Some(ev) => ev,
                None => {
                    // held: a long press, and the rest of the gesture is its
                    long_pressed = true;
                    if let Some(f) = &o.on_long_click {
                        f(first_down.position);
                    }
                    break;
                }
            },
            _ => s.await_pointer_event().await,
        };
        if let Some(c) = ev.changes.first() {
            last_uptime = c.uptime_millis;
        }
        if is_aside(ev.r#type) {
            continue;
        }
        if !any_pressed(&ev) && ev.r#type != PointerEventType::Release && ev.r#type != PointerEventType::Move {
            cancelled = true;
            break;
        }
        let taken_elsewhere = ev.changes.iter().any(|c| c.is_consumed());
        let out_of_bounds =
            ev.changes.first().is_some_and(|c| c.is_out_of_bounds(s.size(), s.extended_touch_padding()));
        if taken_elsewhere || out_of_bounds {
            tap_cancelled = true;
        }
        if taken_elsewhere && !transform.past {
            cancelled = true;
            break;
        }
        if transforms && !taken_elsewhere {
            transform.step(&ev, slop);
        }
        if transform.past {
            tap_cancelled = true;
        }
        if !any_pressed(&ev) {
            if !tap_cancelled && let Some(c) = ev.changes.first() {
                first_up = Some(c.clone());
                c.consume();
            }
            break;
        }
        if taken_in_final_pass(&s).await && !transform.past {
            // (what is around it took it while it waited for the slop: a list's scroll)
            cancelled = true;
            break;
        }
    }
    if long_pressed {
        end_press(first_press, false);
        loop {
            // (consumed until every finger is up)
            let ev = s.await_pointer_event().await;
            ev.changes.iter().for_each(|c| c.consume());
            if !any_pressed(&ev) {
                break;
            }
        }
        return;
    }
    transform.stop(cancelled, max_velocity);
    end_press(first_press, first_up.is_some());
    let Some(first_up) = first_up else { return };

    // After a tap: a second one (a double tap, or quick zoom) or the tap alone.
    let Some(listener) = o.on_double_click.clone() else {
        if let Some(f) = &o.on_click {
            f(first_up.position);
        }
        return;
    };
    let wait_until = first_up.uptime_millis + config.double_tap_timeout.as_millis() as i64;
    let min_uptime = first_up.uptime_millis + config.double_tap_min_time.as_millis() as i64;
    let mut now = first_up.uptime_millis;
    let second_down = loop {
        let Some(ev) = next_within(&s, wait_until - now).await else { break None };
        let Some(c) = ev.changes.first() else { continue };
        now = c.uptime_millis;
        if ev.r#type != PointerEventType::Press || c.is_consumed() {
            continue;
        }
        if c.uptime_millis < min_uptime {
            continue; // (too soon for a second tap)
        }
        break Some(c.clone());
    };
    let Some(second_down) = second_down else {
        if let Some(f) = &o.on_click {
            f(first_up.position);
        }
        return;
    };
    second_down.consume();
    let second_press = press(second_down.position);
    let apart = second_down.position - first_up.position;
    let near = apart.x.abs() < config.minimum_touch_target_size.width
        && apart.y.abs() < config.minimum_touch_target_size.height;
    let quick_zoom = near && o.gestures.quick_zoom();
    let mut transform2 = TransformTracker::new(d.clone(), o.gestures, second_down.id);
    transform2.velocity.add_position(second_down.uptime_millis, second_down.position);
    let mut dragged = 0.0f32; // (the second finger's vertical drag before the slop)
    let (mut zooming, mut up_after) = (false, false);
    let mut zoom_generation = 0;
    let cancelled;
    let mut last = second_down.uptime_millis;
    let density = d.density.get().density;
    loop {
        let ev = s.await_pointer_event().await;
        if is_aside(ev.r#type) {
            continue;
        }
        if let Some(c) = ev.changes.first() {
            last = c.uptime_millis;
        }
        let taken_elsewhere = ev.changes.iter().any(|c| c.is_consumed());
        let finger = ev.changes.iter().find(|c| c.id == second_down.id);
        if quick_zoom
            && !transform2.past
            && !taken_elsewhere
            && pressed_count(&ev) <= 1
            && let Some(finger) = finger
        {
            let dy = finger.position.y - finger.previous_position.y;
            if !zooming {
                dragged += dy;
                if dragged.abs() > slop {
                    zooming = true;
                    zoom_generation = d.begin(Priority::UserInput);
                    let over = dragged - slop.copysign(dragged);
                    if d.current(zoom_generation) {
                        d.transform_by(
                            (1.0 + over * density * 0.004).clamp(0.1, 2.0),
                            Offset::Zero,
                            second_down.position,
                        );
                    }
                    consume_moves(&ev);
                }
            } else {
                // (telephoto's speed, from usuiat/Zoomable: per px; coerced so it never turns)
                if d.current(zoom_generation) {
                    d.transform_by((1.0 + dy * density * 0.004).clamp(0.1, 2.0), Offset::Zero, second_down.position);
                }
                consume_moves(&ev);
            }
        }
        if !zooming && transforms && !taken_elsewhere {
            transform2.step(&ev, slop);
        }
        if taken_elsewhere && !zooming && !transform2.past {
            cancelled = true;
            break;
        }
        if !any_pressed(&ev) {
            up_after = ev.r#type == PointerEventType::Release;
            cancelled = !up_after;
            break;
        }
        if taken_in_final_pass(&s).await && !zooming && !transform2.past {
            cancelled = true;
            break;
        }
    }
    let mut double_tapped = false;
    if zooming {
        d.end(zoom_generation);
        on_quick_zoom_stopped(&d);
    } else if transform2.past {
        transform2.stop(cancelled, max_velocity);
    } else if quick_zoom
        && up_after
        && !cancelled
        && last - second_down.uptime_millis < config.double_tap_timeout.as_millis() as i64
    {
        double_tapped = true;
    }
    end_press(second_press, up_after && !cancelled && !zooming && !transform2.past);
    if double_tapped {
        launch(&d, listener.on_double_click(state.clone(), second_down.position));
    }
}

/// telephoto's `Modifier.zoomable`.
#[named(trait ZoomableModifiers)]
impl Modifier {
    /// Zoomed and panned by pinches, pans, flings and double clicks, within its bounds and the state's limits
    /// (telephoto's `Modifier.zoomable`): `gestures` those it answers; `on_click` and `on_long_click` (where it was
    /// clicked, in the viewport) in place of a clickable's; `on_double_click` what a double click does (none: nothing,
    /// a second tap then quick zoom only); `clip_to_bounds` the content cut to its bounds; its presses emitted to
    /// `interaction_source`. Its content is drawn so unless the state leaves that to it; it takes keys (focusable)
    /// and the wheel as the state's hardware shortcuts say.
    ///
    /// Kotlin: `zoomable(state: ZoomableState, gestures: EnabledZoomGestures = EnabledZoomGestures.ZoomAndPan, onClick: ((Offset) -> Unit)? = null, onLongClick: ((Offset) -> Unit)? = null, onDoubleClick: DoubleClickToZoomListener? = DoubleClickToZoomListener.cycle(), clipToBounds: Boolean = true, interactionSource: MutableInteractionSource? = null)`
    fn zoomable(
        self,
        state: ZoomableState,
        #[default(EnabledZoomGestures::ZoomAndPan)] gestures: EnabledZoomGestures,
        #[default(None)] on_click: Option<Rc<dyn Fn(Offset)>>,
        #[default(None)] on_long_click: Option<Rc<dyn Fn(Offset)>>,
        #[default(Some(DoubleClickToZoomListener))] on_double_click: Option<DoubleClickToZoomListener>,
        #[default(true)] clip_to_bounds: bool,
        #[default(None)] interaction_source: Option<MutableInteractionSource>,
    ) -> Modifier {
        let d = state.data.clone();
        let mut m = self;
        if clip_to_bounds {
            m = m.clip_to_bounds();
        }
        let viewport = d.clone();
        m = m.on_size_changed(move |s| {
            viewport.viewport_size.set(Some(kompoz_graphics::Size::new(s.width as f32, s.height as f32)))
        });
        // (restarted when the state or which gestures there are change: what it reads is the latest of them)
        let key = (state.clone(), gestures, on_click.is_some(), on_long_click.is_some(), on_double_click.clone());
        let options = Options { gestures, on_click, on_long_click, on_double_click, interaction_source };
        let gesture_state = state.clone();
        m = m.pointer_input(key, move |scope: PointerInputScope| {
            let (state, options) = (gesture_state.clone(), options.clone());
            async move {
                scope
                    .await_pointer_event_scope(move |s| async move {
                        loop {
                            zoomable_gesture(s.clone(), state.clone(), options.clone()).await;
                        }
                    })
                    .await
            }
        });
        if d.hardware_shortcuts_spec.peek().enabled {
            let keys = state.clone();
            m = m
                .on_key_event(move |e: &KeyEvent| {
                    let spec = keys.data.hardware_shortcuts_spec.peek();
                    if !spec.enabled || e.r#type != KeyEventType::KeyDown {
                        return false;
                    }
                    match (spec.shortcut_detector.detect_key)(e) {
                        Some(shortcut) => {
                            handle_shortcut(&keys, shortcut);
                            true
                        }
                        None => false,
                    }
                })
                .focusable_with(true, None);
        }
        if d.auto_apply_transformations.get() {
            let drawn = d.clone();
            m = m.graphics_layer_block(move |l| {
                let t = drawn.transformation();
                l.scale_x = t.scale.scale_x;
                l.scale_y = t.scale.scale_y;
                l.rotation_z = t.rotation_z;
                l.translation_x = t.offset.x;
                l.translation_y = t.offset.y;
                l.transform_origin = TransformOrigin::new(t.transform_origin.x, t.transform_origin.y);
            });
        }
        m
    }
}
