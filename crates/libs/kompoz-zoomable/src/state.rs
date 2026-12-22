//! telephoto's `ZoomableState`: the user's zoom and pan over the content's base (its content scale and alignment),
//! kept within the content's bounds and the spec's limits; its animations; saving.

use crate::spec::{
    DynamicZoomSpec, DynamicZoomSpecInputs, HardwareShortcutsSpec, OverzoomEffect, ZoomSpec, ZoomableContentLocation,
    ZoomableContentTransformation, aligned,
};
use kompoz_animation::{
    Animation, AnimationSpec, AnimationVector1D, DecayAnimation, Spring, SpringSpec, TargetBasedAnimation,
    VectorConverter, spline_based_decay,
};
use kompoz_coroutines::{CoroutineScope, remember_coroutine_scope, with_frame_nanos};
use kompoz_foundation::prelude::*;
use kompoz_graphics::{ContentScale, Density, LayoutDirection, Offset, Rect, ScaleFactor, Size};
use kompoz_runtime::{
    MutableState, SavedValue, Saver, kompozable, mutable_confined_state_of, named, remember_saveable_with,
};
use kompoz_ui::Alignment;
use kompoz_ui::platform::{HapticFeedback, LocalDensity, LocalHapticFeedback, LocalLayoutDirection};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::future::Future;
use std::rc::Rc;
use std::sync::Arc;

pub(crate) const ZOOM_DELTA_EPSILON: f32 = 0.001;

/// Who runs a transformation (Compose's MutatePriority, as telephoto uses them): a new one of at least the running
/// one's priority takes over, the old one stops at its next step.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Priority {
    Default,
    UserInput,
}

fn max_scale(s: ScaleFactor) -> f32 {
    s.scale_x.max(s.scale_y)
}
pub(crate) fn times(s: ScaleFactor, k: f32) -> ScaleFactor {
    ScaleFactor::new(s.scale_x * k, s.scale_y * k)
}
fn times_offset(o: Offset, s: ScaleFactor) -> Offset {
    Offset::new(o.x * s.scale_x, o.y * s.scale_y)
}
fn div(o: Offset, s: ScaleFactor) -> Offset {
    Offset::new(o.x / s.scale_x, o.y / s.scale_y)
}
fn finite(o: Offset) -> bool {
    o.x.is_finite() && o.y.is_finite()
}
/// A finite number above 0 (NaN isn't).
fn positive(x: f32) -> bool {
    x.is_finite() && x > 0.0
}

fn has_area(s: Size) -> bool {
    s.width.is_finite() && s.height.is_finite() && s.width > 0.0 && s.height > 0.0
}

/// The user's zoom and pan (telephoto's GestureState): over the base the content scale and alignment give, the
/// offset in the content's space (drawn at -offset * zoom).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct GestureState {
    pub user_offset: Offset,
    pub user_zoom: f32,
    /// In the viewport.
    pub last_centroid: Offset,
}

/// What the gesture state is applied to (telephoto's GestureStateInputs).
#[derive(Clone)]
pub(crate) struct Inputs {
    pub viewport_size: Size,
    pub padded_viewport_bounds: Rect,
    pub base_zoom: ScaleFactor,
    pub base_offset: Offset,
    pub unscaled_content_bounds: Rect,
    pub content_alignment: Alignment,
    pub layout_direction: LayoutDirection,
    pub zoom_spec: ZoomSpec,
}

/// The gesture state as a function of the inputs, so that it follows them (a new viewport size, a new content
/// location) as telephoto's GestureStateCalculator does. Equal only to itself.
#[derive(Clone)]
pub(crate) struct GestureCalculator {
    calculate: Option<Rc<dyn Fn(&Inputs) -> GestureState>>,
    serial: u64,
}

impl PartialEq for GestureCalculator {
    fn eq(&self, other: &Self) -> bool {
        self.serial == other.serial
    }
}

// A user zoom's limits (telephoto's ZoomRange and AbsoluteZoomFactor).
pub(crate) fn min_user_zoom(spec: &ZoomSpec) -> f32 {
    spec.minimum.factor
}
pub(crate) fn max_user_zoom(spec: &ZoomSpec, base: ScaleFactor) -> f32 {
    let b = max_scale(base);
    spec.maximum.factor.max(spec.minimum.factor * b) / b
}
pub(crate) fn coerce_user_zoom(
    user_zoom: f32,
    spec: &ZoomSpec,
    base: ScaleFactor,
    leeway_min: f32,
    leeway_max: f32,
) -> f32 {
    let lo = min_user_zoom(spec) * (1.0 - leeway_min);
    let hi = max_user_zoom(spec, base) * (1.0 + leeway_max);
    user_zoom.clamp(lo, lo.max(hi))
}
fn is_at_min_zoom(user_zoom: f32, spec: &ZoomSpec, base: ScaleFactor) -> bool {
    max_scale(base) * (user_zoom - min_user_zoom(spec)) < ZOOM_DELTA_EPSILON
}
fn is_at_max_zoom(user_zoom: f32, spec: &ZoomSpec, base: ScaleFactor) -> bool {
    max_scale(base) * (max_user_zoom(spec, base) - user_zoom) < ZOOM_DELTA_EPSILON
}

/// A rect's top left moved so that it stays over the viewport: panned within it when bigger, at the alignment when
/// smaller (telephoto's calculateTopLeftToOverlapWith).
fn top_left_to_overlap_with(r: Rect, viewport: Rect, alignment: &Alignment, direction: LayoutDirection) -> Offset {
    let a = aligned(alignment, r.size(), viewport.size(), direction);
    Offset::new(
        if r.width() > viewport.width() {
            r.left.clamp(viewport.right - r.width(), viewport.left)
        } else {
            viewport.left + a.x
        },
        if r.height() > viewport.height() {
            r.top.clamp(viewport.bottom - r.height(), viewport.top)
        } else {
            viewport.top + a.y
        },
    )
}

/// The final offset (base + user's) kept so that the content at that zoom covers the viewport.
pub(crate) fn coerce_within_content_bounds(final_offset: Offset, zoom: ScaleFactor, i: &Inputs) -> Offset {
    let content = i.unscaled_content_bounds;
    let scaled_top_left = times_offset(Offset::new(content.left, content.top), zoom);
    let negative = ScaleFactor::new(-zoom.scale_x, -zoom.scale_y);
    let drawn_at = times_offset(final_offset, negative) + scaled_top_left;
    let drawn_size = Size::new(content.width() * zoom.scale_x, content.height() * zoom.scale_y);
    let kept = top_left_to_overlap_with(
        Rect::new(drawn_at.x, drawn_at.y, drawn_at.x + drawn_size.width, drawn_at.y + drawn_size.height),
        i.padded_viewport_bounds,
        &i.content_alignment,
        i.layout_direction,
    );
    div(kept - scaled_top_left, negative)
}

/// The offset moved so that the centroid stays where it is on screen through the zoom, and panned.
pub(crate) fn retain_centroid_position_after_zoom(
    final_offset: Offset,
    centroid: Offset,
    pan_delta: Offset,
    old_zoom: ScaleFactor,
    new_zoom: ScaleFactor,
) -> Offset {
    (final_offset + div(centroid, old_zoom)) - (div(centroid, new_zoom) + div(pan_delta, old_zoom))
}

fn initial_gesture_state(i: &Inputs) -> GestureState {
    let zoom = coerce_user_zoom(1.0, &i.zoom_spec, i.base_zoom, 0.0, 0.0);
    let offset = coerce_within_content_bounds(i.base_offset, times(i.base_zoom, zoom), i) - i.base_offset;
    GestureState {
        user_offset: offset,
        user_zoom: zoom,
        last_centroid: Offset::new(i.viewport_size.width / 2.0, i.viewport_size.height / 2.0),
    }
}

/// What a saved state holds (telephoto's SavedGestureState): the gesture state, and where the viewport's center was
/// in the content (to keep it there in a viewport of another size).
#[derive(Clone, Copy)]
struct SavedGesture {
    user_offset: Offset,
    centroid: Offset,
    user_zoom: f32,
    viewport_size: Option<Size>,
    content_offset_at_viewport_center: Offset,
    final_zoom: ScaleFactor,
}

fn restore_gesture(saved: &SavedGesture, i: &Inputs) -> GestureState {
    let was_empty = saved.user_offset == Offset::Zero && saved.user_zoom - 1.0 < ZOOM_DELTA_EPSILON;
    if was_empty || saved.viewport_size.is_none_or(|v| v == i.viewport_size) {
        return GestureState {
            user_offset: saved.user_offset,
            user_zoom: saved.user_zoom,
            last_centroid: saved.centroid,
        };
    }
    // Another viewport (a rotation, a resized window): the same zoom, the content point that was at the center back
    // there (telephoto's GestureStateAdjuster).
    let user_zoom = max_scale(saved.final_zoom) / max_scale(i.base_zoom);
    let zoom = times(i.base_zoom, user_zoom);
    let center = Offset::new(i.viewport_size.width / 2.0, i.viewport_size.height / 2.0);
    let proposed = div(times_offset(saved.content_offset_at_viewport_center, zoom) - center, zoom);
    GestureState {
        user_offset: coerce_within_content_bounds(proposed, zoom, i) - i.base_offset,
        user_zoom,
        last_centroid: center,
    }
}

/// Where a transformation is against the limits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Boundary {
    WithinBounds,
    OverZoomed,
    UnderZoomed,
}

/// What a state holds; clones of the state share it.
pub(crate) struct Data {
    pub auto_apply_transformations: MutableState<bool>,
    content_scale: MutableState<ContentScale>,
    content_alignment: MutableState<Alignment>,
    content_padding: MutableState<PaddingValues>,
    pub animation_running: MutableState<bool>,
    pub layout_direction: MutableState<LayoutDirection>,
    content_location: MutableState<ZoomableContentLocation>,
    pub viewport_size: MutableState<Option<Size>>,
    pub dynamic_zoom_spec: MutableState<DynamicZoomSpec>,
    pub hardware_shortcuts_spec: MutableState<HardwareShortcutsSpec>,
    gesture: MutableState<GestureCalculator>,
    serial: Cell<u64>,
    /// px per dp: quick zoom's speed is telephoto's per px.
    pub density: Cell<Density>,
    pub haptics: RefCell<Option<HapticFeedback>>,
    pub scope: RefCell<Option<CoroutineScope>>,
    // The running transformation (telephoto's MutatorMutex over TransformableState): a new one of at least its
    // priority takes over, the old one stops at its next step.
    generation: Cell<u64>,
    running: Cell<Option<Priority>>,
}

impl Data {
    fn new(auto_apply: bool) -> Data {
        Data {
            auto_apply_transformations: mutable_confined_state_of(auto_apply),
            content_scale: mutable_confined_state_of(ContentScale::Fit),
            content_alignment: mutable_confined_state_of(Alignment::Center),
            content_padding: mutable_confined_state_of(PaddingValues::Zero),
            animation_running: mutable_confined_state_of(false),
            layout_direction: mutable_confined_state_of(LayoutDirection::Ltr),
            content_location: mutable_confined_state_of(ZoomableContentLocation::SameAsLayoutBounds),
            viewport_size: mutable_confined_state_of(None),
            dynamic_zoom_spec: mutable_confined_state_of(DynamicZoomSpec::recommend(ZoomSpec::default())),
            hardware_shortcuts_spec: mutable_confined_state_of(HardwareShortcutsSpec::default()),
            gesture: mutable_confined_state_of(GestureCalculator { calculate: None, serial: 0 }),
            serial: Cell::new(0),
            density: Cell::new(Density::new(1.0, 1.0)),
            haptics: RefCell::new(None),
            scope: RefCell::new(None),
            generation: Cell::new(0),
            running: Cell::new(None),
        }
    }

    /// Starts a transformation of `priority`: its generation, or 0 when one of a higher priority runs.
    pub(crate) fn begin(&self, priority: Priority) -> u64 {
        if self.running.get().is_some_and(|r| r > priority) {
            return 0;
        }
        self.running.set(Some(priority));
        self.animation_running.set(false); // (what ran is cancelled)
        self.generation.set(self.generation.get() + 1);
        self.generation.get()
    }

    pub(crate) fn current(&self, g: u64) -> bool {
        g != 0 && g == self.generation.get()
    }

    pub(crate) fn end(&self, g: u64) {
        if !self.current(g) {
            return;
        }
        self.running.set(None);
        self.animation_running.set(false);
    }

    /// Stops what runs at `priority` or lower (telephoto's stopTransformation).
    pub(crate) fn stop(&self, priority: Priority) {
        match self.running.get() {
            Some(r) if r <= priority => {
                self.generation.set(self.generation.get() + 1);
                self.running.set(None);
                self.animation_running.set(false);
            }
            _ => {}
        }
    }

    fn set_gesture(&self, f: impl Fn(&Inputs) -> GestureState + 'static) {
        self.serial.set(self.serial.get() + 1);
        self.gesture.set(GestureCalculator { calculate: Some(Rc::new(f)), serial: self.serial.get() });
    }

    /// The inputs as they are now (none until the viewport and the content are known).
    pub(crate) fn inputs(&self) -> Option<Inputs> {
        let viewport = self.viewport_size.get()?;
        let location = self.content_location.get();
        if !has_area(viewport) || location.is_unspecified() {
            return None;
        }
        let direction = self.layout_direction.get();
        let content = location.location(viewport, direction);
        if !has_area(content.size()) {
            return None;
        }
        let padding = self.content_padding.get();
        let (start, end) = (padding.calculate_start_padding(direction), padding.calculate_end_padding(direction));
        let d = self.density.get().density;
        let (left, right) = if direction == LayoutDirection::Rtl { (end, start) } else { (start, end) };
        let (left, right) = (left.0 * d, right.0 * d);
        let (top, bottom) = (padding.calculate_top_padding().0 * d, padding.calculate_bottom_padding().0 * d);
        let padded = Rect::new(left, top, viewport.width - right, viewport.height - bottom);
        let room = Size::new(
            if padded.width() > 0.0 { padded.width() } else { viewport.width },
            if padded.height() > 0.0 { padded.height() } else { viewport.height },
        );
        let base = self.content_scale.get().compute_scale_factor(content.size(), room);
        if !positive(max_scale(base)) {
            return None;
        }
        let alignment = self.content_alignment.get();
        let scaled_size = Size::new(content.width() * base.scale_x, content.height() * base.scale_y);
        let aligned_at =
            Offset::new(padded.left, padded.top) + aligned(&alignment, scaled_size, padded.size(), direction);
        let base_offset = Offset::new(content.left, content.top) + div(Offset::Zero - aligned_at, base);
        let scaled_bounds = Rect::new(
            content.left * base.scale_x + base_offset.x,
            content.top * base.scale_y + base_offset.y,
            content.left * base.scale_x + base_offset.x + scaled_size.width,
            content.top * base.scale_y + base_offset.y + scaled_size.height,
        );
        let spec = self.dynamic_zoom_spec.get().compute(&DynamicZoomSpecInputs {
            unscaled_content_size: content.size(),
            scaled_content_bounds: scaled_bounds,
            padded_viewport_bounds: padded,
        });
        Some(Inputs {
            viewport_size: viewport,
            padded_viewport_bounds: padded,
            base_zoom: base,
            base_offset,
            unscaled_content_bounds: content,
            content_alignment: alignment,
            layout_direction: direction,
            zoom_spec: spec,
        })
    }

    pub(crate) fn gesture_of(&self, i: &Inputs) -> GestureState {
        match self.gesture.get().calculate {
            Some(c) => c(i),
            None => initial_gesture_state(i),
        }
    }

    pub(crate) fn gesture_now(&self) -> Option<GestureState> {
        self.inputs().map(|i| self.gesture_of(&i))
    }

    /// A step of a gesture or an animation (telephoto's onTransformation): zoomed around the centroid (past a limit
    /// as its overzoom effect says) and panned, kept within the bounds.
    pub(crate) fn transform_by(&self, zoom_delta: f32, pan_delta: Offset, centroid: Offset) {
        if !zoom_delta.is_finite() || !finite(pan_delta) || !finite(centroid) {
            return;
        }
        let Some(previous) = self.gesture_now() else { return };
        self.set_gesture(move |i: &Inputs| {
            let spec = &i.zoom_spec;
            let old_zoom = previous.user_zoom;
            let (zooming_in, zooming_out) = (zoom_delta > 1.0, zoom_delta < 1.0);
            let at_max = is_at_max_zoom(old_zoom, spec, i.base_zoom);
            let at_min = is_at_min_zoom(old_zoom, spec, i.base_zoom);
            let adjust = |effect: OverzoomEffect, d: f32| match effect {
                OverzoomEffect::RubberBanding => {
                    if d > 1.0 {
                        1.0 + d / 250.0
                    } else {
                        1.0 - d / 250.0
                    }
                }
                OverzoomEffect::Disabled => 1.0,
                OverzoomEffect::NoLimits => d,
            };
            let delta = if zooming_in && at_max {
                adjust(spec.maximum.overzoom_effect, zoom_delta)
            } else if zooming_out && at_min {
                adjust(spec.minimum.overzoom_effect, zoom_delta)
            } else {
                zoom_delta
            };
            let mut new_zoom = old_zoom * delta;
            // Overzooms stop a little past the limit.
            if (at_max && spec.maximum.overzoom_effect != OverzoomEffect::NoLimits)
                || (at_min && spec.minimum.overzoom_effect != OverzoomEffect::NoLimits)
            {
                new_zoom = coerce_user_zoom(new_zoom, spec, i.base_zoom, 0.1, 0.4);
            }
            if !positive(new_zoom) {
                return previous;
            }
            let (old_final, new_final) = (times(i.base_zoom, old_zoom), times(i.base_zoom, new_zoom));
            let offset = retain_centroid_position_after_zoom(
                i.base_offset + previous.user_offset,
                centroid,
                pan_delta,
                old_final,
                new_final,
            );
            let offset = coerce_within_content_bounds(offset, new_final, i);
            GestureState { user_offset: offset - i.base_offset, user_zoom: new_zoom, last_centroid: centroid }
        });
    }

    /// Whether a pan would move the content (else a pager around it may have the drag).
    pub(crate) fn can_consume_pan_change(&self, pan_delta: Offset) -> bool {
        let Some(i) = self.inputs() else { return false };
        let g = self.gesture_of(&i);
        let zoom = times(i.base_zoom, g.user_zoom);
        let pan_with_zoom = div(pan_delta, zoom);
        let target = i.base_offset + g.user_offset - pan_with_zoom;
        let within = coerce_within_content_bounds(target, zoom, &i);
        let consumed = pan_with_zoom - (within - target);
        let horizontal = pan_with_zoom.x.abs() > pan_with_zoom.y.abs();
        (if horizontal { consumed.x.abs() } else { consumed.y.abs() }) > ZOOM_DELTA_EPSILON
    }

    pub(crate) fn overzoom_boundary(&self) -> Boundary {
        let Some(i) = self.inputs() else { return Boundary::WithinBounds };
        let zoom = self.gesture_of(&i).user_zoom;
        let within = coerce_user_zoom(zoom, &i.zoom_spec, i.base_zoom, 0.0, 0.0);
        if zoom > within {
            Boundary::OverZoomed
        } else if zoom < within {
            Boundary::UnderZoomed
        } else {
            Boundary::WithinBounds
        }
    }

    pub(crate) fn transformation(&self) -> ZoomableContentTransformation {
        let Some(i) = self.inputs() else { return ZoomableContentTransformation::Unspecified };
        let g = self.gesture_of(&i);
        let zoom = times(i.base_zoom, g.user_zoom);
        let o = times_offset(i.base_offset + g.user_offset, zoom);
        // (no -0: `offset == Offset.Zero` checks hold)
        let offset = Offset::new(if o.x == 0.0 { 0.0 } else { -o.x }, if o.y == 0.0 { 0.0 } else { -o.y });
        ZoomableContentTransformation {
            scale: zoom,
            initial_scale: i.base_zoom,
            user_zoom: g.user_zoom,
            rotation_z: 0.0,
            offset,
            transform_origin: Offset::Zero,
            centroid: Some(g.last_centroid),
            specified: true,
        }
    }
}

// ---- Animations ----------------------------------------------------------------------------------------------------

/// A spring of no bounce and medium-low stiffness, settling within `threshold` (telephoto's minimal visibility
/// threshold, its zooms' and pans' default).
fn spring_of(stiffness: f32, threshold: f32) -> Arc<dyn AnimationSpec<f32>> {
    Arc::new(SpringSpec::<f32>::new(Spring::DampingRatioNoBouncy, stiffness, Some(threshold)))
}

/// The zooms' default animation (telephoto's `DefaultZoomAnimationSpec`).
pub(crate) fn default_zoom_spec_animation() -> Arc<dyn AnimationSpec<f32>> {
    spring_of(Spring::StiffnessMediumLow, 0.0001)
}

async fn until_ready(d: &Rc<Data>) {
    while d.inputs().is_none() {
        with_frame_nanos(|n| n).await;
    }
}

/// Runs `spec` from `start` to `target`, giving each frame's value, while generation `g` is the running one (the
/// last value the target).
async fn animate_value(
    d: &Rc<Data>,
    g: u64,
    start: f32,
    target: f32,
    spec: &Arc<dyn AnimationSpec<f32>>,
    mut on_value: impl FnMut(f32),
) {
    let anim = TargetBasedAnimation::new(&**spec, f32::VectorConverter, start, target, None);
    let mut t0 = None;
    loop {
        let now = with_frame_nanos(|n| n).await;
        if !d.current(g) {
            return;
        }
        let t = now - *t0.get_or_insert(now);
        if anim.is_finished_from_nanos(t) {
            on_value(target);
            return;
        }
        on_value(anim.get_value_from_nanos(t));
    }
}

fn lerp(a: f32, b: f32, f: f32) -> f32 {
    a + (b - a) * f
}

/// telephoto's zoomTo: the zoom and what the UI sees of the offset (-offset * zoom) interpolated together, so the
/// content moves straight to where it ends.
async fn zoom_to_impl(d: Rc<Data>, zoom_factor: f32, centroid: Offset, spec: Arc<dyn AnimationSpec<f32>>) {
    if zoom_factor.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
        return;
    }
    until_ready(&d).await;
    let Some(i) = d.inputs() else { return };
    let target_zoom = coerce_user_zoom(zoom_factor / max_scale(i.base_zoom), &i.zoom_spec, i.base_zoom, 0.0, 0.0); // (no overzoom)
    let at = if centroid.is_specified() {
        centroid
    } else {
        Offset::new(i.viewport_size.width / 2.0, i.viewport_size.height / 2.0)
    };
    let start = d.gesture_of(&i);
    let (start_final, target_final) = (times(i.base_zoom, start.user_zoom), times(i.base_zoom, target_zoom));
    let target = retain_centroid_position_after_zoom(
        i.base_offset + start.user_offset,
        at,
        Offset::Zero,
        start_final,
        target_final,
    );
    let target = coerce_within_content_bounds(target, target_final, &i);
    let target_user = target - i.base_offset;
    let g = d.begin(Priority::UserInput);
    if g == 0 {
        return;
    }
    d.animation_running.set(true);
    let d2 = d.clone();
    animate_value(&d, g, 0.0, 1.0, &spec, move |f| {
        let zoom = lerp(start.user_zoom, target_zoom, f);
        let from_ui = start.user_offset * -start.user_zoom;
        let to_ui = target_user * -target_zoom;
        let ui = Offset::new(lerp(from_ui.x, to_ui.x, f), lerp(from_ui.y, to_ui.y, f));
        let s =
            GestureState { user_offset: Offset::new(-ui.x / zoom, -ui.y / zoom), user_zoom: zoom, last_centroid: at };
        d2.set_gesture(move |_| s);
    })
    .await;
    d.end(g);
}

/// The overzoom springs back to the limit, around the last gesture's centroid.
pub(crate) async fn settle(d: Rc<Data>) {
    let Some(i) = d.inputs() else { return };
    let g0 = d.gesture_of(&i);
    let within = coerce_user_zoom(g0.user_zoom, &i.zoom_spec, i.base_zoom, 0.0, 0.0);
    let g = d.begin(Priority::Default);
    if g == 0 {
        return;
    }
    d.animation_running.set(true);
    let d2 = d.clone();
    // (telephoto's DefaultSettleAnimationSpec: a default spring)
    let spec: Arc<dyn AnimationSpec<f32>> =
        Arc::new(SpringSpec::<f32>::new(Spring::DampingRatioNoBouncy, Spring::StiffnessMedium, Some(0.0001)));
    animate_value(&d, g, g0.user_zoom, within, &spec, move |value| {
        let Some(now) = d2.gesture_now() else { return };
        let k = if now.user_zoom == 0.0 { 1.0 } else { value / now.user_zoom };
        d2.transform_by(k, Offset::Zero, g0.last_centroid);
    })
    .await;
    d.end(g);
}

/// A fling: the pan goes on, slowing down as the scrollables' flings do, each axis on its own.
pub(crate) async fn fling(d: Rc<Data>, velocity: Offset) {
    if !finite(velocity) || velocity == Offset::Zero {
        return;
    }
    let Some(g0) = d.gesture_now() else { return };
    let g = d.begin(Priority::Default);
    if g == 0 {
        return;
    }
    d.animation_running.set(true);
    let decay = spline_based_decay::<f32>(d.density.get());
    let x = DecayAnimation::new(&decay, f32::VectorConverter, 0.0, AnimationVector1D(velocity.x));
    let y = DecayAnimation::new(&decay, f32::VectorConverter, 0.0, AnimationVector1D(velocity.y));
    let mut previous = Offset::Zero;
    let mut t0 = None;
    loop {
        let now = with_frame_nanos(|n| n).await;
        if !d.current(g) {
            return;
        }
        let t = now - *t0.get_or_insert(now);
        let value = Offset::new(x.get_value_from_nanos(t), y.get_value_from_nanos(t));
        d.transform_by(1.0, value - previous, g0.last_centroid);
        previous = value;
        if x.is_finished_from_nanos(t) && y.is_finished_from_nanos(t) {
            break;
        }
    }
    d.end(g);
}

// ---- The state -----------------------------------------------------------------------------------------------------

/// [`remember_zoomable_state`]'s (telephoto's `ZoomableState`). Clones share it. Read while composing (or drawing),
/// what it gives is observed.
#[derive(Clone)]
pub struct ZoomableState {
    pub(crate) data: Rc<Data>,
}

/// The same state.
impl PartialEq for ZoomableState {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.data, &other.data)
    }
}

#[named]
impl ZoomableState {
    /// How the content is drawn, zoomed and panned (telephoto's `contentTransformation`).
    pub fn content_transformation(&self) -> ZoomableContentTransformation {
        self.data.transformation()
    }

    /// Whether zoomable draws the content transformed (else the content does it itself).
    pub fn auto_apply_transformations(&self) -> bool {
        self.data.auto_apply_transformations.get()
    }

    pub fn set_auto_apply_transformations(&self, apply: bool) {
        self.data.auto_apply_transformations.set(apply);
    }

    /// How the content is scaled to the viewport (Fit): the zoom's base (the single source of it: an Image within
    /// draws Inside and centered).
    pub fn content_scale(&self) -> ContentScale {
        self.data.content_scale.get()
    }

    pub fn set_content_scale(&self, scale: ContentScale) {
        self.data.content_scale.set(scale);
    }

    /// Where the content goes in the viewport (Center).
    pub fn content_alignment(&self) -> Alignment {
        self.data.content_alignment.get()
    }

    pub fn set_content_alignment(&self, alignment: Alignment) {
        self.data.content_alignment.set(alignment);
    }

    /// Room around the content within the viewport (clipped there; `Modifier.padding` would move the viewport
    /// instead).
    pub fn content_padding(&self) -> PaddingValues {
        self.data.content_padding.get()
    }

    pub fn set_content_padding(&self, padding: PaddingValues) {
        self.data.content_padding.set(padding);
    }

    /// How far in it is zoomed, from its minimum (0) to its maximum (1); none until it is known.
    pub fn zoom_fraction(&self) -> Option<f32> {
        let i = self.data.inputs()?;
        let min = min_user_zoom(&i.zoom_spec);
        let max = max_user_zoom(&i.zoom_spec, i.base_zoom);
        let current = self.data.gesture_of(&i).user_zoom.clamp(min, min.max(max));
        if current == min && min == max {
            return Some(1.0); // (it can't zoom)
        }
        Some(((current - min) / (max - min)).clamp(0.0, 1.0))
    }

    /// The spec as the dynamic one computes it for the content (its default before that).
    pub fn zoom_spec(&self) -> ZoomSpec {
        self.data.inputs().map_or_else(ZoomSpec::default, |i| i.zoom_spec)
    }

    /// Whether one of its animations runs.
    pub fn is_animation_running(&self) -> bool {
        self.data.animation_running.get()
    }

    /// Where the content is in the layout (telephoto's `setContentLocation`).
    pub fn set_content_location(&self, location: ZoomableContentLocation) {
        self.data.content_location.set(location);
    }

    /// Zooms out to the minimum (telephoto's `resetZoom`), done when its animation is (snap: at once); a gesture,
    /// or another of them, stops it.
    pub fn reset_zoom(
        &self,
        #[default(default_zoom_spec_animation())] animation_spec: Arc<dyn AnimationSpec<f32>>,
    ) -> impl Future<Output = ()> + 'static {
        self.reset_zoom_with(animation_spec)
    }

    /// Sets the zoom to `zoom_factor` of the content's own size within the spec's limits, around `centroid` in the
    /// viewport (unspecified: its center) (telephoto's `zoomTo`).
    pub fn zoom_to(
        &self,
        zoom_factor: f32,
        #[default(Offset::Unspecified)] centroid: Offset,
        #[default(default_zoom_spec_animation())] animation_spec: Arc<dyn AnimationSpec<f32>>,
    ) -> impl Future<Output = ()> + 'static {
        self.zoom_to_with(zoom_factor, centroid, animation_spec)
    }

    /// Multiplies the zoom by `zoom_factor`, within the spec's limits (telephoto's `zoomBy`).
    pub fn zoom_by(
        &self,
        zoom_factor: f32,
        #[default(Offset::Unspecified)] centroid: Offset,
        #[default(default_zoom_spec_animation())] animation_spec: Arc<dyn AnimationSpec<f32>>,
    ) -> impl Future<Output = ()> + 'static {
        self.zoom_by_with(zoom_factor, centroid, animation_spec)
    }

    /// Pans by `offset` px (telephoto's `panBy`).
    pub fn pan_by(
        &self,
        offset: Offset,
        #[default(spring_of(Spring::StiffnessMediumLow, 0.001))] animation_spec: Arc<dyn AnimationSpec<f32>>,
    ) -> impl Future<Output = ()> + 'static {
        self.pan_by_with(offset, animation_spec)
    }
}

impl ZoomableState {
    pub(crate) fn new(auto_apply: bool) -> ZoomableState {
        ZoomableState { data: Rc::new(Data::new(auto_apply)) }
    }

    /// [`reset_zoom`](Self::reset_zoom) with every parameter, for plain code.
    pub fn reset_zoom_with(&self, animation_spec: Arc<dyn AnimationSpec<f32>>) -> impl Future<Output = ()> + 'static {
        let d = self.data.clone();
        async move {
            until_ready(&d).await;
            let Some(i) = d.inputs() else { return };
            let factor = min_user_zoom(&i.zoom_spec) * max_scale(i.base_zoom);
            zoom_to_impl(d, factor, Offset::Unspecified, animation_spec).await;
        }
    }

    /// [`zoom_to`](Self::zoom_to) with every parameter, for plain code.
    pub fn zoom_to_with(
        &self,
        zoom_factor: f32,
        centroid: Offset,
        animation_spec: Arc<dyn AnimationSpec<f32>>,
    ) -> impl Future<Output = ()> + 'static {
        zoom_to_impl(self.data.clone(), zoom_factor, centroid, animation_spec)
    }

    /// [`zoom_by`](Self::zoom_by) with every parameter, for plain code.
    pub fn zoom_by_with(
        &self,
        zoom_factor: f32,
        centroid: Offset,
        animation_spec: Arc<dyn AnimationSpec<f32>>,
    ) -> impl Future<Output = ()> + 'static {
        let d = self.data.clone();
        async move {
            until_ready(&d).await;
            let Some(i) = d.inputs() else { return };
            let current = max_scale(times(i.base_zoom, d.gesture_of(&i).user_zoom));
            zoom_to_impl(d, current * zoom_factor, centroid, animation_spec).await;
        }
    }

    /// [`pan_by`](Self::pan_by) with every parameter, for plain code.
    pub fn pan_by_with(
        &self,
        offset: Offset,
        animation_spec: Arc<dyn AnimationSpec<f32>>,
    ) -> impl Future<Output = ()> + 'static {
        let d = self.data.clone();
        async move {
            until_ready(&d).await;
            let g = d.begin(Priority::UserInput);
            if g == 0 {
                return;
            }
            let mut previous = Offset::Zero;
            let d2 = d.clone();
            animate_value(&d, g, 0.0, 1.0, &animation_spec, move |f| {
                let value = offset * f;
                d2.transform_by(1.0, value - previous, Offset::Zero);
                previous = value;
            })
            .await;
            d.end(g);
        }
    }
}

// ---- Saving --------------------------------------------------------------------------------------------------------

fn saved_offset(o: Offset) -> SavedValue {
    SavedValue::list([SavedValue::Double(o.x as f64), SavedValue::Double(o.y as f64)])
}

fn restored_offset(v: Option<&SavedValue>) -> Option<Offset> {
    let SavedValue::List(l) = v? else { return None };
    match l.as_slice() {
        [SavedValue::Double(x), SavedValue::Double(y)] => Some(Offset::new(*x as f32, *y as f32)),
        _ => None,
    }
}

fn save(state: &ZoomableState) -> SavedValue {
    let d = &state.data;
    let mut map = BTreeMap::new();
    map.insert("autoApply".to_string(), SavedValue::Bool(d.auto_apply_transformations.peek()));
    if let Some(i) = d.inputs() {
        let mut g = d.gesture_of(&i);
        g.user_zoom = coerce_user_zoom(g.user_zoom, &i.zoom_spec, i.base_zoom, 0.0, 0.0); // (an overzoom snaps back)
        map.insert("offset".into(), saved_offset(g.user_offset));
        map.insert("zoom".into(), SavedValue::Double(g.user_zoom as f64));
        map.insert("centroid".into(), saved_offset(g.last_centroid));
        let zoom = times(i.base_zoom, g.user_zoom);
        let offset = times_offset(i.base_offset + g.user_offset, zoom) * -1.0;
        let center = Offset::new(i.viewport_size.width / 2.0, i.viewport_size.height / 2.0);
        map.insert("viewport".into(), saved_offset(Offset::new(i.viewport_size.width, i.viewport_size.height)));
        map.insert("anchor".into(), saved_offset(div(center - offset, zoom))); // (the content's point at the center)
        map.insert("finalZoom".into(), saved_offset(Offset::new(zoom.scale_x, zoom.scale_y)));
    }
    SavedValue::Map(Arc::new(map))
}

fn restore(saved: &SavedValue) -> Option<ZoomableState> {
    let SavedValue::Map(map) = saved else { return None };
    let Some(SavedValue::Bool(apply)) = map.get("autoApply") else { return None };
    let state = ZoomableState::new(*apply);
    let (offset, centroid) = (restored_offset(map.get("offset")), restored_offset(map.get("centroid")));
    if let (Some(offset), Some(centroid), Some(SavedValue::Double(zoom))) = (offset, centroid, map.get("zoom")) {
        let mut g = SavedGesture {
            user_offset: offset,
            centroid,
            user_zoom: *zoom as f32,
            viewport_size: None,
            content_offset_at_viewport_center: Offset::Zero,
            final_zoom: ScaleFactor::new(1.0, 1.0),
        };
        if let (Some(v), Some(anchor), Some(z)) = (
            restored_offset(map.get("viewport")),
            restored_offset(map.get("anchor")),
            restored_offset(map.get("finalZoom")),
        ) {
            g.viewport_size = Some(Size::new(v.x, v.y));
            g.content_offset_at_viewport_center = anchor;
            g.final_zoom = ScaleFactor::new(z.x, z.y);
        }
        state.data.set_gesture(move |i| restore_gesture(&g, i));
    }
    Some(state)
}

/// A zoomable state, saved with `remember_saveable`'s (its zoom and pan, and the content point at the viewport's
/// center, put back there in a viewport of another size); `zoom_spec` recommended ([`DynamicZoomSpec::recommend`])
/// (telephoto's `rememberZoomableState`).
///
/// Kotlin: `rememberZoomableState(zoomSpec: ZoomSpec = ZoomSpec(), autoApplyTransformations: Boolean = true, hardwareShortcutsSpec: HardwareShortcutsSpec = HardwareShortcutsSpec()): ZoomableState`
#[kompozable]
pub fn remember_zoomable_state(
    #[default(ZoomSpec::default())] zoom_spec: ZoomSpec,
    #[default(true)] auto_apply_transformations: bool,
    #[default(HardwareShortcutsSpec::default())] hardware_shortcuts_spec: HardwareShortcutsSpec,
) -> ZoomableState {
    remember_zoomable_state_dynamic(
        DynamicZoomSpec::recommend(zoom_spec),
        auto_apply_transformations = auto_apply_transformations,
        hardware_shortcuts_spec = hardware_shortcuts_spec,
    )
}

/// The same of a dynamic spec (telephoto's `rememberZoomableState(zoomSpec: DynamicZoomSpec, …)`).
///
/// Kotlin: `rememberZoomableState(zoomSpec: DynamicZoomSpec, autoApplyTransformations: Boolean = true, hardwareShortcutsSpec: HardwareShortcutsSpec = HardwareShortcutsSpec()): ZoomableState`
#[kompozable]
pub fn remember_zoomable_state_dynamic(
    zoom_spec: DynamicZoomSpec,
    #[default(true)] auto_apply_transformations: bool,
    #[default(HardwareShortcutsSpec::default())] hardware_shortcuts_spec: HardwareShortcutsSpec,
) -> ZoomableState {
    let saver = Saver::new(save, restore);
    let state = remember_saveable_with(&saver, || ZoomableState::new(auto_apply_transformations));
    let d = &state.data;
    d.dynamic_zoom_spec.set(zoom_spec);
    d.hardware_shortcuts_spec.set(hardware_shortcuts_spec);
    d.layout_direction.set(LocalLayoutDirection.current());
    d.density.set(LocalDensity.current());
    *d.haptics.borrow_mut() = Some(LocalHapticFeedback.current());
    *d.scope.borrow_mut() = Some(remember_coroutine_scope());
    state
}
