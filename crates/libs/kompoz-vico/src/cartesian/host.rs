//! What shows a chart: its size, its data's changes animated, its scroll and zoom, its marker shown at what the user
//! presses, hovers over or taps.

use crate::cartesian::chart::{CartesianChart, Drawn, MarkerAt, View};
use crate::cartesian::context::CartesianMeasuringContext;
use crate::cartesian::data::{CartesianChartModel, CartesianChartModelProducer, CartesianChartRanges};
use crate::cartesian::marker::{CartesianMarkerInteraction, CartesianMarkerTarget};
use crate::cartesian::scroll::{VicoScrollState, remember_vico_scroll_state};
use crate::cartesian::zoom::{VicoZoomState, remember_default_vico_zoom_state};
use crate::common::{ExtraStore, MeasuringContext};
use kompoz_animation::{AnimationSpec, SplineBasedFloatDecayAnimationSpec, tween};
use kompoz_coroutines::{CoroutineScope, LaunchedEffect, remember_coroutine_scope};
use kompoz_foundation::gestures::{
    AwaitPointerEventScopeGestures, Orientation, PointerEventTransforms, PointerInputScopeGestures,
    ScrollableModifiers, ScrollableState,
};
use kompoz_foundation::layout::Box;
use kompoz_foundation::prelude::*;
use kompoz_graphics::{Dp, Offset, Size};
use kompoz_runtime::{
    DisposableEffect, MutableState, kompozable, mutable_state_of, named_args, on_dispose, remember, remember_keyed,
};
use kompoz_ui::draw::DrawScope;
use kompoz_ui::input::{PointerEventPass, PointerEventType, PointerInputScope, PointerType, VelocityTracker};
use kompoz_ui::layout::{Measurable, MeasureScope};
use kompoz_ui::platform::{LocalDensity, LocalLayoutDirection};
use kompoz_ui::text::remember_text_measurer;
use kompoz_ui::{Constraints, Modifier};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// The labels whose layouts are kept: a chart measures each more than once.
const TextCacheSize: usize = 128;

/// The layers' height by default (Vico's `Defaults.CARTESIAN_CHART_AREA_HEIGHT`).
const ChartAreaHeight: Dp = Dp(192.0);

/// How long a change of the data is animated by default (Vico's `defaultCartesianDiffAnimationSpec`), ms.
const DiffDuration: i32 = 500;

/// How much a notch of the mouse wheel zooms (Vico's `BASE_SCROLL_ZOOM_DELTA`).
const ScrollZoomDelta: f32 = 0.1;

/// As wide as it may be, as tall as `height` says for a width where its height isn't set. `width`: where nothing
/// bounds it.
fn chart_size(
    modifier: Modifier,
    width: impl Fn() -> f32 + 'static,
    height: impl Fn(f32) -> f32 + 'static,
) -> Modifier {
    modifier.fill_max_width().layout(move |scope: &MeasureScope, measurable: &dyn Measurable, c: Constraints| {
        // (stage 19, KompozR's: asked what a content needs — a window's least size — a chart needs no width of its
        // own: it fits the width it is given, its content scrolled or zoomed)
        let w = if c.has_bounded_width() {
            c.max_width
        } else if kompoz_ui::layout::asking_content_needs() {
            c.min_width
        } else {
            c.constrain_width(width().ceil() as i32)
        };
        let h = if c.has_fixed_height() { c.max_height } else { c.constrain_height(height(w as f32).ceil() as i32) };
        let placeable = measurable.measure(Constraints::fixed(w, h));
        scope.layout(w, h, move |p| p.place(&placeable, 0, 0))
    })
}

/// The default animation of a change of the data: 500 ms.
fn default_diff_animation_spec() -> Option<Arc<dyn AnimationSpec<f32>>> {
    Some(Arc::new(named_args!(tween(duration_millis = DiffDuration))))
}

/// What a host animates its data's changes with: the layers' drawing models kept as they go, and what tells the
/// canvas to draw again.
#[derive(Clone)]
struct Animated {
    store: Rc<RefCell<ExtraStore>>,
    frame: MutableState<u64>,
}

impl Animated {
    fn new() -> Animated {
        Animated { store: Rc::new(RefCell::new(ExtraStore::new())), frame: mutable_state_of(0) }
    }

    fn go_to(&self, chart: &CartesianChart, fraction: f32) {
        chart.transform_layers(&mut self.store.borrow_mut(), fraction);
        self.frame.set(self.frame.peek().wrapping_add(1));
    }
}

/// Shows `chart` with the data of `model_producer` (Vico's `CartesianChartHost`): as wide as it may be, its layers
/// `chart_area_height` tall and its axes and legend besides, or as tall as its modifier says; `placeholder` until there
/// is data. Its content scrolls as `scroll_state` says and is zoomed as `zoom_state` does; a change of the data is
/// animated along `animation_spec`, the first data along `initial_animation_spec` (none: at once).
///
/// Kotlin: `CartesianChartHost(chart: CartesianChart, modelProducer: CartesianChartModelProducer, modifier: Modifier = Modifier, scrollState: VicoScrollState = rememberVicoScrollState(), zoomState: VicoZoomState = rememberDefaultVicoZoomState(scrollState.scrollEnabled), animationSpec: AnimationSpec<Float>? = defaultCartesianDiffAnimationSpec, initialAnimationSpec: AnimationSpec<Float>? = animationSpec, chartAreaHeight: Dp = 192.dp, placeholder: @Composable BoxScope.() -> Unit = {})`
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn CartesianChartHost(
    chart: CartesianChart,
    model_producer: CartesianChartModelProducer,
    #[default(Modifier)] modifier: Modifier,
    #[default(remember_vico_scroll_state())] scroll_state: VicoScrollState,
    #[default(remember_default_vico_zoom_state(scroll_state.scroll_enabled()))] zoom_state: VicoZoomState,
    #[default(default_diff_animation_spec())] animation_spec: Option<Arc<dyn AnimationSpec<f32>>>,
    #[default(animation_spec.clone())] initial_animation_spec: Option<Arc<dyn AnimationSpec<f32>>>,
    #[default(ChartAreaHeight)] chart_area_height: Dp,
    #[default(|| {})] placeholder: impl Fn() + 'static,
) {
    let animated = remember(Animated::new);
    // (the model before the last, for the auto scroll; whether one was shown yet)
    let previous = remember(|| Rc::new(RefCell::new((None::<CartesianChartModel>, false))));
    if let Some(model) = model_producer.model() {
        let ranges = {
            let (chart, model) = (chart.clone(), model.clone());
            remember_keyed((chart.clone(), model.clone()), move || chart.ranges(&model))
        };
        // (the change readied before the first drawing of the new data: the old one isn't drawn with it)
        let spec = {
            let (chart, model, ranges, animated, previous) =
                (chart.clone(), model.clone(), ranges.clone(), animated.clone(), previous.clone());
            let (animation_spec, initial_animation_spec) = (animation_spec.clone(), initial_animation_spec.clone());
            remember_keyed((chart.clone(), model.clone()), move || {
                let first = !previous.borrow().1;
                previous.borrow_mut().1 = true;
                chart.prepare_for_transformation(Some(&model), &mut animated.store.borrow_mut(), &ranges);
                let spec = if first { initial_animation_spec } else { animation_spec };
                animated.go_to(&chart, if spec.is_some() { 0.0 } else { 1.0 });
                spec
            })
        };
        {
            let (animated_chart, animated) = (chart.clone(), animated.clone());
            let keys = (chart.clone(), model.clone());
            LaunchedEffect(keys, async move {
                let chart = animated_chart;
                let Some(spec) = spec else { return };
                let (at, of) = (animated.clone(), chart.clone());
                named_args!(kompoz_animation::animate(
                    0.0,
                    1.0,
                    animation_spec = spec,
                    block = move |fraction: f32, _| at.go_to(&of, fraction)
                ))
                .await;
                animated.go_to(&chart, 1.0);
            });
        }
        {
            let (scroll_state, new_model, previous) = (scroll_state.clone(), model.clone(), previous.clone());
            LaunchedEffect(model.clone(), async move {
                let model = new_model;
                let old = previous.borrow_mut().0.replace(model.clone());
                scroll_state.auto_scroll(model, old).await;
            });
        }
        host_impl(chart, model, ranges, modifier, scroll_state, zoom_state, chart_area_height, animated);
    } else {
        // (no data: the layers' drawing models go, so new data is drawn anew)
        {
            let (chart, animated, previous) = (chart.clone(), animated.clone(), previous.clone());
            remember_keyed(chart.clone(), move || {
                chart.prepare_for_transformation(None, &mut animated.store.borrow_mut(), &Default::default());
                chart.transform_layers(&mut animated.store.borrow_mut(), 1.0);
                previous.borrow_mut().1 = false;
            });
        }
        let height = LocalDensity.current().to_px(chart_area_height);
        Box(chart_size(modifier, || 0.0, move |_| height), || placeholder());
    }
}

/// Shows `chart` with `model` (Vico's other `CartesianChartHost`): data that doesn't change, a preview's.
///
/// Kotlin: `CartesianChartHost(chart: CartesianChart, model: CartesianChartModel, modifier: Modifier = Modifier, scrollState: VicoScrollState = rememberVicoScrollState(), zoomState: VicoZoomState = rememberDefaultVicoZoomState(scrollState.scrollEnabled), chartAreaHeight: Dp = 192.dp)`
#[kompozable]
pub fn CartesianChartHostOfModel(
    chart: CartesianChart,
    model: CartesianChartModel,
    #[default(Modifier)] modifier: Modifier,
    #[default(remember_vico_scroll_state())] scroll_state: VicoScrollState,
    #[default(remember_default_vico_zoom_state(scroll_state.scroll_enabled()))] zoom_state: VicoZoomState,
    #[default(ChartAreaHeight)] chart_area_height: Dp,
) {
    let ranges = {
        let (chart, model) = (chart.clone(), model.clone());
        remember_keyed((chart.clone(), model.clone()), move || chart.ranges(&model))
    };
    let animated = remember(Animated::new);
    host_impl(chart, model, ranges, modifier, scroll_state, zoom_state, chart_area_height, animated);
}

/// What the gestures share with the drawing: what it drew, where the marker is.
struct Shared {
    chart: CartesianChart,
    scroll_state: VicoScrollState,
    zoom_state: VicoZoomState,
    drawn: RefCell<Option<Drawn>>,
    marker: MutableState<Option<MarkerAt>>,
    last_interaction: Cell<Option<CartesianMarkerInteraction>>,
    shown: RefCell<Option<Vec<Rc<dyn CartesianMarkerTarget>>>>,
}

impl Shared {
    /// Acts on `interaction` (Vico's `onInteraction`): whether the marker's controller took it.
    fn on_interaction(&self, interaction: CartesianMarkerInteraction) -> bool {
        if self.chart.marker().is_none() {
            return false;
        }
        let Some(drawn) = self.drawn.borrow().clone() else { return false };
        let (targets, index) = drawn.targets_at(interaction.point());
        let controller = self.chart.marker_controller();
        if !controller.should_accept_interaction(&interaction, &targets) {
            return false;
        }
        let show = controller.should_show_marker(&interaction, &targets);
        self.last_interaction.set(Some(interaction));
        let at = targets.first().filter(|_| show).map(|t| MarkerAt { x: t.x(), index, point: interaction.point() });
        self.marker.set(at);
        true
    }

    fn zoom(&self, factor: f32, centroid_x: f32) {
        self.zoom_state.zoom_by_factor(factor, centroid_x);
    }

    fn zoom_enabled(&self) -> bool {
        self.scroll_state.scroll_enabled() && self.zoom_state.zoom_enabled()
    }
}

#[kompozable]
#[allow(clippy::too_many_arguments)]
fn host_impl(
    chart: CartesianChart,
    model: CartesianChartModel,
    ranges: CartesianChartRanges,
    modifier: Modifier,
    scroll_state: VicoScrollState,
    zoom_state: VicoZoomState,
    chart_area_height: Dp,
    animated: Animated,
) {
    let text_measurer = remember_text_measurer(TextCacheSize);
    let (density, layout_direction) = (LocalDensity.current(), LocalLayoutDirection.current());
    let area_height = density.to_px(chart_area_height);
    let scroll_enabled = scroll_state.scroll_enabled();
    let shared = {
        let (chart, scroll_state, zoom_state) = (chart.clone(), scroll_state.clone(), zoom_state.clone());
        remember_keyed((chart.clone(), scroll_state.clone(), zoom_state.clone()), move || {
            Rc::new(Shared {
                chart,
                scroll_state,
                zoom_state,
                drawn: RefCell::new(None),
                marker: mutable_state_of(None),
                last_interaction: Cell::new(None),
                shown: RefCell::new(None),
            })
        })
    };
    {
        let (zoom_state, scroll_state) = (zoom_state.clone(), scroll_state.clone());
        DisposableEffect((zoom_state.clone(), scroll_state.clone()), move || {
            zoom_state.set_scroll_state(Some(scroll_state.clone()));
            on_dispose(move || {
                zoom_state.set_scroll_state(None);
                zoom_state.clear_updated();
                scroll_state.clear_updated();
            })
        });
    }
    let extra_store = model.extra_store();
    let context = Rc::new(CartesianMeasuringContext {
        layer_padding: chart.layer_padding(&extra_store),
        measuring: MeasuringContext { canvas_size: Size::Zero, density, layout_direction, text_measurer, extra_store },
        model,
        ranges,
        scroll_enabled,
        zoom_enabled: scroll_enabled && zoom_state.zoom_enabled(),
        host_extra_store: ExtraStore::new(),
    });
    let sized = move |context: &CartesianMeasuringContext, size: Size| {
        let mut context = context.clone();
        context.measuring.canvas_size = size;
        context
    };
    let of_width = {
        let (chart, context) = (chart.clone(), context.clone());
        move || chart.natural_width(&sized(&context, Size::new(10_000.0, area_height)))
    };
    let of_height = {
        let (chart, context) = (chart.clone(), context.clone());
        move |width: f32| area_height + chart.vertical_extras(&sized(&context, Size::new(width, area_height)))
    };
    let coroutines = remember_coroutine_scope();
    let gestures = chart_gestures(Modifier, shared.clone(), coroutines, density);
    let draw = move |scope: &mut DrawScope| {
        let size = scope.size();
        if size.width <= 0.0 || size.height <= 0.0 {
            return;
        }
        let _ = animated.frame.get();
        let mut context = sized(&context, size);
        context.host_extra_store = animated.store.borrow().clone();
        let view = View {
            scroll_state: &shared.scroll_state,
            zoom_state: &shared.zoom_state,
            marker: shared.marker.get(),
            shown: &shared.shown,
        };
        let drawn = shared.chart.draw(&context, scope, &view);
        *shared.drawn.borrow_mut() = drawn;
    };
    Canvas(chart_size(modifier, of_width, of_height).then(gestures), move |scope: &mut DrawScope| draw(scope));
}

/// Whether `point` is in a node `size` large.
fn in_bounds(point: Offset, size: kompoz_graphics::IntSize) -> bool {
    point.x >= 0.0 && point.y >= 0.0 && point.x < size.width as f32 && point.y < size.height as f32
}

/// The chart's gestures (Vico's `Modifier.pointerInput` of its host): presses, moves, the pointer coming and going
/// and taps for the marker; dragging and flinging (a mouse's too), pinches and the mouse wheel for the scroll and
/// zoom.
fn chart_gestures(
    modifier: Modifier,
    shared: Rc<Shared>,
    coroutines: CoroutineScope,
    density: kompoz_graphics::Density,
) -> Modifier {
    let scroll_enabled = shared.scroll_state.scroll_enabled();
    let zoom_enabled = shared.zoom_enabled();
    let decay = SplineBasedFloatDecayAnimationSpec::new(density);
    let key = (Rc::as_ptr(&shared) as usize, scroll_enabled, zoom_enabled);
    let events = shared.clone();
    let modifier = modifier.pointer_input(key, move |scope: PointerInputScope| {
        let shared = events.clone();
        async move {
            let size = scope.size();
            scope
                .await_pointer_event_scope(move |s| async move {
                    loop {
                        let event = s.await_pointer_event().await;
                        let Some(change) = event.changes.first().cloned() else { continue };
                        let point = change.position;
                        match event.r#type {
                            PointerEventType::Press if event.changes.len() == 1 => {
                                shared.on_interaction(CartesianMarkerInteraction::Press(point));
                            }
                            PointerEventType::Press | PointerEventType::Release => {
                                shared.on_interaction(CartesianMarkerInteraction::Release(point));
                            }
                            PointerEventType::Move => {
                                let consume = shared.chart.marker_controller().consume_move_events();
                                if shared.on_interaction(CartesianMarkerInteraction::Move(point))
                                    && consume
                                    && !scroll_enabled
                                {
                                    event.changes.iter().for_each(|c| c.consume());
                                }
                            }
                            PointerEventType::Enter => {
                                shared.on_interaction(CartesianMarkerInteraction::Enter(point));
                            }
                            PointerEventType::Exit => {
                                shared.on_interaction(CartesianMarkerInteraction::Exit(point, in_bounds(point, size)));
                            }
                            PointerEventType::Scroll if zoom_enabled => {
                                let delta = change.scroll_delta.y;
                                if delta != 0.0 {
                                    shared.zoom(1.0 - delta * ScrollZoomDelta, point.x);
                                    event.changes.iter().for_each(|c| c.consume());
                                }
                            }
                            PointerEventType::ScaleChange
                                if zoom_enabled && change.scale_factor > 0.0 && change.scale_factor != 1.0 =>
                            {
                                shared.zoom(change.scale_factor, point.x);
                                shared.on_interaction(CartesianMarkerInteraction::Zoom(point));
                                event.changes.iter().for_each(|c| c.consume());
                            }
                            _ => {}
                        }
                    }
                })
                .await
        }
    });
    let taps = shared.clone();
    let long_press = shared.chart.marker_controller().accepts_long_press();
    let modifier = modifier.pointer_input((key, long_press), move |scope: PointerInputScope| {
        let (tap, held) = (taps.clone(), taps.clone());
        async move {
            let detect = scope.detect_tap_gestures().on_tap(move |p| {
                tap.on_interaction(CartesianMarkerInteraction::Tap(p));
            });
            let detect = if long_press {
                detect.on_long_press(move |p| {
                    held.on_interaction(CartesianMarkerInteraction::LongPress(p));
                })
            } else {
                detect
            };
            detect.await
        }
    });
    let pinches = shared.clone();
    let modifier = if zoom_enabled {
        modifier.pointer_input(key, move |scope: PointerInputScope| {
            let shared = pinches.clone();
            async move {
                let slop = scope.view_configuration().touch_slop();
                scope
                    .await_each_gesture(move |s| {
                        let shared = shared.clone();
                        async move { detect_zoom(&s, &shared, slop).await }
                    })
                    .await
            }
        })
    } else {
        modifier
    };
    let dragged = shared.clone();
    let modifier = if scroll_enabled {
        modifier.pointer_input(key, move |scope: PointerInputScope| {
            let (shared, coroutines) = (dragged.clone(), coroutines.clone());
            async move {
                let slop = scope.view_configuration().touch_slop();
                scope
                    .await_each_gesture(move |s| {
                        let (shared, coroutines) = (shared.clone(), coroutines.clone());
                        async move { drag_with_mouse(&s, &shared, &coroutines, slop, decay).await }
                    })
                    .await
            }
        })
    } else {
        modifier
    };
    let scrollable = shared.scroll_state.scrollable_state();
    let fling = shared.scroll_state.snap_fling_behavior(decay);
    // (KompozR's: its own drag above is a mouse's too, Vico's; the scrollable's isn't added to it)
    let modifier = named_args!(
        modifier.desktop_scroll_type(DesktopScrollType::Wheel, orientation = Some(Orientation::Horizontal))
    );
    named_args!(modifier.scrollable(
        scrollable,
        Orientation::Horizontal,
        enabled = scroll_enabled,
        reverse_direction = true,
        fling_behavior = fling
    ))
}

/// A pinch (Vico's `detectZoomGestures`): past the touch slop, each event's zoom about its centroid, its changes
/// consumed.
async fn detect_zoom(s: &kompoz_ui::input::AwaitPointerEventScope, shared: &Shared, slop: f32) {
    let (mut zoom, mut past_slop) = (1.0f32, false);
    loop {
        let event = s.await_pointer_event().await;
        if event.changes.iter().all(|c| !c.pressed) {
            return;
        }
        if event.changes.iter().any(|c| c.is_consumed()) {
            continue;
        }
        if event.changes.iter().filter(|c| c.pressed).count() < 2 {
            continue;
        }
        let factor = event.calculate_zoom();
        if !past_slop {
            zoom *= factor;
            let size = event.calculate_centroid_size(false);
            past_slop = (size * zoom - size).abs() > slop;
        }
        if past_slop {
            let centroid = event.calculate_centroid(true);
            if factor != 1.0 && centroid.is_specified() {
                shared.zoom(factor, centroid.x);
                shared.on_interaction(CartesianMarkerInteraction::Zoom(centroid));
            }
            event.changes.iter().for_each(|c| c.consume());
        }
    }
}

/// A mouse's drag past the slop scrolls the content with it and flings it when let go (Vico's desktop drag).
async fn drag_with_mouse(
    s: &kompoz_ui::input::AwaitPointerEventScope,
    shared: &Shared,
    coroutines: &CoroutineScope,
    slop: f32,
    decay: SplineBasedFloatDecayAnimationSpec,
) {
    let down = s.await_first_down_with(false, PointerEventPass::Main).await;
    if down.r#type != PointerType::Mouse {
        return;
    }
    let scrollable = shared.scroll_state.scrollable_state();
    let mut tracker = VelocityTracker::new();
    tracker.add_position(down.uptime_millis, down.position);
    let (mut dragging, mut moved) = (false, 0.0f32);
    loop {
        let event = s.await_pointer_event().await;
        let Some(change) = event.changes.iter().find(|c| c.id == down.id).cloned() else { return };
        if !change.pressed {
            if dragging {
                let velocity = tracker.calculate_velocity().x;
                coroutines.launch(shared.scroll_state.fling(-velocity, decay));
            }
            return;
        }
        if change.is_consumed() && !dragging {
            return;
        }
        tracker.add_position(change.uptime_millis, change.position);
        let delta = change.position.x - change.previous_position.x;
        if !dragging {
            moved += delta;
            dragging = moved.abs() > slop;
            if !dragging {
                continue;
            }
        }
        scrollable.dispatch_raw_delta(-delta);
        change.consume();
    }
}
