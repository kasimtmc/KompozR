//! What shows a pie chart: its size, its data's changes animated, its rotation.

use super::chart::{PieChart, PieChartDrawingContext, PieChartDrawingModel, PieChartMeasuringContext, PieInsets};
use super::model::{PieChartModel, PieChartModelProducer};
use crate::common::MeasuringContext;
use kompoz_animation::{AnimationSpec, FloatExponentialDecaySpec, tween};
use kompoz_coroutines::{CoroutineScope, LaunchedEffect, remember_coroutine_scope};
use kompoz_foundation::gestures::{AwaitPointerEventScopeGestures, PointerInputScopeGestures};
use kompoz_foundation::layout::Box;
use kompoz_foundation::prelude::*;
use kompoz_graphics::{Dp, Offset, Rect, Size};
use kompoz_runtime::{
    MutableState, SavedValue, Saver, SideEffect, kompozable, mutable_state_of, named_args, remember, remember_keyed,
    remember_saveable_with,
};
use kompoz_ui::draw::DrawScope;
use kompoz_ui::input::{PointerEventPass, PointerInputScope, VelocityTracker1D};
use kompoz_ui::layout::{Measurable, MeasureScope};
use kompoz_ui::platform::{LocalDensity, LocalLayoutDirection};
use kompoz_ui::text::remember_text_measurer;
use kompoz_ui::{Constraints, Modifier};
use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

/// The pie's height by default (Vico's `Defaults.PIE_CHART_AREA_HEIGHT`).
const PieChartAreaHeight: Dp = Dp(232.0);

/// How long a change of the data is animated by default (Vico's `Animation.PIE_DIFF_DURATION`), ms.
const PieDiffDuration: i32 = 1000;

// ---- Rotation --------------------------------------------------------------------------------------------------------

/// `angle` in `[0, 360)`.
fn normalize_angle(angle: f32) -> f32 {
    angle.rem_euclid(360.0)
}

/// How far a pie is turned (Vico's `PieRotationState`): [`remember_pie_rotation_state`]. Where rotation is enabled,
/// dragging the slices around turns it, and a fling keeps it turning. Clones are the same state.
#[derive(Clone)]
pub struct PieRotationState {
    angle: MutableState<f32>,
    rotation_enabled: MutableState<bool>,
    /// What stops a fling.
    flings: Rc<Cell<u64>>,
}

impl PartialEq for PieRotationState {
    fn eq(&self, o: &Self) -> bool {
        self.angle == o.angle
    }
}

impl fmt::Debug for PieRotationState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PieRotationState({})", self.angle.peek())
    }
}

impl PieRotationState {
    fn new(angle: f32) -> PieRotationState {
        PieRotationState {
            angle: mutable_state_of(angle),
            rotation_enabled: mutable_state_of(false),
            flings: Rc::default(),
        }
    }

    /// Where the first slice starts, degrees clockwise from 3 o'clock. Observable.
    pub fn angle(&self) -> f32 {
        self.angle.get()
    }

    fn stop(&self) {
        self.flings.set(self.flings.get() + 1);
    }

    fn rotate_by(&self, delta: f32) {
        self.angle.set(self.angle.peek() + delta);
    }

    fn settle(&self) {
        self.angle.set(normalize_angle(self.angle.peek()));
    }

    /// Keeps turning it at `velocity` (degrees/s), slowing down (Vico's `fling`), then settles.
    async fn fling(self, velocity: f32) {
        let fling = self.flings.get();
        let (state, start) = (self.clone(), self.angle.peek());
        let spec = FloatExponentialDecaySpec::default();
        kompoz_animation::animate_decay(start, velocity, spec, move |value, _| {
            if state.flings.get() == fling {
                state.angle.set(value);
            }
        })
        .await;
        if self.flings.get() == fling {
            self.settle();
        }
    }
}

/// A rotation state remembered and saved (Vico's `rememberPieRotationState`): turned to `initial_rotation` (the top,
/// by default); `rotation_enabled`, whether the user turns it.
///
/// Kotlin: `rememberPieRotationState(rotationEnabled: Boolean = false, initialRotation: Float = -90f)`
#[kompozable]
pub fn remember_pie_rotation_state(
    #[default(false)] rotation_enabled: bool,
    #[default(-90.0)] initial_rotation: f32,
) -> PieRotationState {
    let saver = Saver::new(
        |s: &PieRotationState| SavedValue::Double(f64::from(normalize_angle(s.angle.peek()))),
        |v: &SavedValue| match v {
            SavedValue::Double(angle) => Some(PieRotationState::new(*angle as f32)),
            _ => None,
        },
    );
    let state = remember_saveable_with(&saver, move || PieRotationState::new(initial_rotation));
    let kept = state.clone();
    SideEffect(move || kept.rotation_enabled.set(rotation_enabled));
    state
}

/// The angle of `point` about `center`, degrees.
fn angle_of(point: Offset, center: Offset) -> f32 {
    (point.y - center.y).atan2(point.x - center.x).to_degrees()
}

/// `delta` in `(-180, 180]`.
fn shortest(delta: f32) -> f32 {
    let d = delta.rem_euclid(360.0);
    if d > 180.0 { d - 360.0 } else { d }
}

/// Turning the pie by dragging its slices (Vico's `detectPieRotationGestures`): past the touch slop, the pointer's
/// angle about the center; a fling at the end.
async fn detect_rotation(
    s: &kompoz_ui::input::AwaitPointerEventScope,
    chart: &PieChart,
    state: &PieRotationState,
    coroutines: &CoroutineScope,
    slop: f32,
) {
    let down = s.await_first_down_with(false, PointerEventPass::Main).await;
    if !state.rotation_enabled.peek() {
        return;
    }
    let geometry = chart.gesture_geometry();
    let distance = (down.position - geometry.center).get_distance();
    if geometry.outer_radius <= 0.0 || distance > geometry.outer_radius || distance < geometry.hole_radius {
        return;
    }
    state.stop();
    let mut tracker = VelocityTracker1D::new(false);
    let (mut total, mut moved, mut rotating) = (0.0f32, 0.0f32, false);
    tracker.add_data_point(down.uptime_millis, 0.0);
    loop {
        let event = s.await_pointer_event().await;
        let Some(change) = event.changes.iter().find(|c| c.id == down.id).cloned() else { return };
        if !change.pressed {
            tracker.add_data_point(change.uptime_millis, total);
            if rotating {
                let velocity = tracker.calculate_velocity();
                coroutines.launch(state.clone().fling(velocity));
            } else {
                state.settle();
            }
            return;
        }
        if change.is_consumed() && !rotating {
            return;
        }
        let delta =
            shortest(angle_of(change.position, geometry.center) - angle_of(change.previous_position, geometry.center));
        total += delta;
        tracker.add_data_point(change.uptime_millis, total);
        if !rotating {
            moved += (change.position - change.previous_position).get_distance();
            rotating = moved > slop;
            if !rotating {
                continue;
            }
        }
        state.rotate_by(delta);
        change.consume();
    }
}

// ---- Hosts -----------------------------------------------------------------------------------------------------------

/// The default animation of a change of the data: 1000 ms.
fn default_pie_diff_animation_spec() -> Option<Arc<dyn AnimationSpec<f32>>> {
    Some(Arc::new(named_args!(tween(duration_millis = PieDiffDuration))))
}

/// As wide as it may be, as tall as `height` says for a width where its height isn't set.
fn pie_size(modifier: Modifier, height: impl Fn(f32) -> f32 + 'static) -> Modifier {
    modifier.fill_max_width().layout(move |scope: &MeasureScope, measurable: &dyn Measurable, c: Constraints| {
        let w = if c.has_bounded_width() { c.max_width } else { c.constrain_width(0) };
        // (worked out where the height is fixed too: that keeps the room the labels need)
        let wanted = height(w as f32);
        let h = if c.has_fixed_height() { c.max_height } else { c.constrain_height(wanted.ceil() as i32) };
        let placeable = measurable.measure(Constraints::fixed(w, h));
        scope.layout(w, h, move |p| p.place(&placeable, 0, 0))
    })
}

/// Shows `chart` with the data of `model_producer` (Vico's `PieChartHost`): as wide as it may be, the pie
/// `chart_area_height` tall and its outside labels and legend besides, or as tall as its modifier says; `placeholder`
/// until there is data. A change of the data is animated along `animation_spec`, the first data too where
/// `animate_in`; `rotation_state` turns it.
///
/// Kotlin: `PieChartHost(chart: PieChart, modelProducer: PieChartModelProducer, modifier: Modifier = Modifier, rotationState: PieRotationState = rememberPieRotationState(), animationSpec: AnimationSpec<Float>? = defaultPieDiffAnimationSpec, animateIn: Boolean = true, chartAreaHeight: Dp = 232.dp, placeholder: @Composable BoxScope.() -> Unit = {})`
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn PieChartHost(
    chart: PieChart,
    model_producer: PieChartModelProducer,
    #[default(Modifier)] modifier: Modifier,
    #[default(remember_pie_rotation_state())] rotation_state: PieRotationState,
    #[default(default_pie_diff_animation_spec())] animation_spec: Option<Arc<dyn AnimationSpec<f32>>>,
    #[default(true)] animate_in: bool,
    #[default(PieChartAreaHeight)] chart_area_height: Dp,
    #[default(|| {})] placeholder: impl Fn() + 'static,
) {
    // (the drawing model drawn, and the one animated from and to)
    let drawing = remember(|| mutable_state_of(None::<PieChartDrawingModel>));
    let from = remember(|| Rc::new(RefCell::new((None::<PieChartDrawingModel>, None::<PieChartDrawingModel>))));
    let model = model_producer.model();
    // (readied as the data changes, before it is drawn: the old drawing isn't drawn with the new data)
    let animate = {
        let (drawing, from, model) = (drawing.clone(), from.clone(), model.clone());
        remember_keyed((chart.clone(), model.clone()), move || {
            let old = drawing.peek();
            let new = model.as_ref().map(PieChartDrawingModel::of);
            let animate = new.is_some() && animation_spec.is_some() && (old.is_some() || animate_in);
            *from.borrow_mut() = (old.clone(), new.clone());
            let first = match &new {
                Some(new) if animate => Some(new.lerp_from(old.as_ref(), 0.0)),
                _ => new.clone(),
            };
            drawing.set(first);
            animate.then(|| animation_spec.clone()).flatten()
        })
    };
    {
        let (drawing, from) = (drawing.clone(), from.clone());
        LaunchedEffect((chart.clone(), model.clone()), async move {
            let Some(spec) = animate else { return };
            let (to, of) = (drawing.clone(), from.clone());
            named_args!(kompoz_animation::animate(
                0.0,
                1.0,
                animation_spec = spec,
                block = move |fraction: f32, _| {
                    let (old, new) = of.borrow().clone();
                    to.set(new.map(|n| n.lerp_from(old.as_ref(), fraction)));
                }
            ))
            .await;
            let (old, new) = from.borrow().clone();
            drawing.set(new.map(|n| n.lerp_from(old.as_ref(), 1.0)));
        });
    }
    match (model, drawing.get()) {
        (Some(model), Some(drawn)) => pie_host_impl(chart, model, drawn, modifier, rotation_state, chart_area_height),
        _ => {
            let height = LocalDensity.current().to_px(chart_area_height);
            Box(pie_size(modifier, move |_| height), || placeholder());
        }
    }
}

/// Shows `chart` with `model` (Vico's other `PieChartHost`): data that doesn't change, a preview's.
///
/// Kotlin: `PieChartHost(chart: PieChart, model: PieChartModel, modifier: Modifier = Modifier, rotationState: PieRotationState = rememberPieRotationState(), chartAreaHeight: Dp = 232.dp)`
#[kompozable]
pub fn PieChartHostOfModel(
    chart: PieChart,
    model: PieChartModel,
    #[default(Modifier)] modifier: Modifier,
    #[default(remember_pie_rotation_state())] rotation_state: PieRotationState,
    #[default(PieChartAreaHeight)] chart_area_height: Dp,
) {
    let drawing = PieChartDrawingModel::of(&model);
    pie_host_impl(chart, model, drawing, modifier, rotation_state, chart_area_height);
}

#[kompozable]
fn pie_host_impl(
    chart: PieChart,
    model: PieChartModel,
    drawing: PieChartDrawingModel,
    modifier: Modifier,
    rotation_state: PieRotationState,
    chart_area_height: Dp,
) {
    let text_measurer = remember_text_measurer(128);
    let (density, layout_direction) = (LocalDensity.current(), LocalLayoutDirection.current());
    let area_height = density.to_px(chart_area_height);
    let extra_store = model.extra_store();
    let measuring = MeasuringContext { canvas_size: Size::Zero, density, layout_direction, text_measurer, extra_store };
    let context = Rc::new(PieChartMeasuringContext { measuring, model });
    let insets = remember(|| Rc::new(Cell::new(PieInsets::default())));
    let sized = |context: &PieChartMeasuringContext, size: Size| {
        let mut context = context.clone();
        context.measuring.canvas_size = size;
        context
    };
    let of_height = {
        let (chart, context, insets) = (chart.clone(), context.clone(), insets.clone());
        move |width: f32| {
            let context = sized(&context, Size::new(width, area_height));
            let label_insets = chart.label_insets(&context, Rect::new(0.0, 0.0, width, area_height));
            insets.set(label_insets);
            area_height + chart.legend_height(&context) + label_insets.top + label_insets.bottom
        }
    };
    let coroutines = remember_coroutine_scope();
    let gestures = {
        let (chart, state) = (chart.clone(), rotation_state.clone());
        Modifier.pointer_input((chart.clone(), rotation_state.clone()), move |scope: PointerInputScope| {
            let (chart, state, coroutines) = (chart.clone(), state.clone(), coroutines.clone());
            async move {
                let slop = scope.view_configuration().touch_slop();
                scope
                    .await_each_gesture(move |s| {
                        let (chart, state, coroutines) = (chart.clone(), state.clone(), coroutines.clone());
                        async move { detect_rotation(&s, &chart, &state, &coroutines, slop).await }
                    })
                    .await
            }
        })
    };
    let draw = move |scope: &mut DrawScope| {
        let size = scope.size();
        if size.width <= 0.0 || size.height <= 0.0 {
            return;
        }
        let context = sized(&context, size);
        let legend_height = chart.legend_height(&context);
        let label_insets = insets.get();
        let bounds = Rect::new(0.0, label_insets.top, size.width, size.height - legend_height - label_insets.bottom);
        if bounds.is_empty() {
            return;
        }
        if let Some(legend) = chart.legend() {
            legend.set_bounds(0.0, size.height - legend_height, size.width, size.height);
        }
        let angle = rotation_state.angle();
        let mut drawing_context = PieChartDrawingContext { measuring: &context, scope, chart_bounds: bounds };
        chart.draw(&mut drawing_context, &drawing, angle, false);
    };
    Canvas(pie_size(modifier, of_height).then(gestures), move |scope: &mut DrawScope| draw(scope));
}
