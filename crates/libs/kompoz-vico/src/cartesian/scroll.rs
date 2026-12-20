//! Scrolling (Vico's `Scroll`, `AutoScrollCondition`, `VicoScrollState`, `rememberVicoScrollState`).

use crate::cartesian::context::{CartesianLayerDimensions, CartesianMeasuringContext};
use crate::cartesian::data::CartesianChartModel;
use crate::common::{SameValue, interface_eq};
use kompoz_animation::{AnimationSpec, MutatePriority, SplineBasedFloatDecayAnimationSpec, spring};
use kompoz_foundation::gestures::{
    DefaultScrollableState, FlingBehavior, ScrollScope, ScrollableState, ScrollableStateExtensions,
};
use kompoz_graphics::Rect;
use kompoz_runtime::{MutableState, SavedValue, Saver, kompozable, mutable_state_of, remember_saveable_keyed_with};
use std::cell::{Cell, RefCell};
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;

// ---- Scroll ----------------------------------------------------------------------------------------------------------

/// Where to scroll (Vico's `sealed interface Scroll`): to a place ([`AbsoluteScroll`]: [`AbsoluteScroll::Start`],
/// [`AbsoluteScroll::End`], [`absolute_pixels_scroll`], [`absolute_x_scroll`]) or by a distance ([`RelativeScroll`]:
/// [`relative_pixels_scroll`], [`relative_x_scroll`]). An app's own of either is given as such
/// (`Rc<dyn AbsoluteScroll>`, `Rc<dyn RelativeScroll>`: both are scrolls).
pub trait Scroll {
    /// How far to scroll from `value` (px), the content `max_value` px wider than its area.
    #[doc(hidden)]
    fn __get_delta(
        &self,
        context: &CartesianMeasuringContext,
        layer_dimensions: &CartesianLayerDimensions,
        bounds: Rect,
        max_value: f32,
        value: f32,
    ) -> f32;
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

/// A place to scroll to (Vico's `fun interface Scroll.Absolute`): the scroll value there (px), or any closure
/// `(context, layer_dimensions, bounds, max_value) -> f32`.
///
/// Kotlin: `Scroll.Absolute`
pub trait AbsoluteScroll {
    fn get_value(
        &self,
        context: &CartesianMeasuringContext,
        layer_dimensions: &CartesianLayerDimensions,
        bounds: Rect,
        max_value: f32,
    ) -> f32;
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

/// A distance to scroll by (Vico's `fun interface Scroll.Relative`): px, or any closure
/// `(context, layer_dimensions, bounds, max_value) -> f32`.
///
/// Kotlin: `Scroll.Relative`
pub trait RelativeScroll {
    fn get_delta(
        &self,
        context: &CartesianMeasuringContext,
        layer_dimensions: &CartesianLayerDimensions,
        bounds: Rect,
        max_value: f32,
    ) -> f32;
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

interface_eq!(Scroll, AbsoluteScroll, RelativeScroll);

impl<F: Fn(&CartesianMeasuringContext, &CartesianLayerDimensions, Rect, f32) -> f32> AbsoluteScroll for F {
    fn get_value(&self, c: &CartesianMeasuringContext, d: &CartesianLayerDimensions, b: Rect, max: f32) -> f32 {
        self(c, d, b, max)
    }
}

impl<F: Fn(&CartesianMeasuringContext, &CartesianLayerDimensions, Rect, f32) -> f32> RelativeScroll for F {
    fn get_delta(&self, c: &CartesianMeasuringContext, d: &CartesianLayerDimensions, b: Rect, max: f32) -> f32 {
        self(c, d, b, max)
    }
}

impl Scroll for Rc<dyn AbsoluteScroll> {
    fn __get_delta(
        &self,
        c: &CartesianMeasuringContext,
        d: &CartesianLayerDimensions,
        b: Rect,
        max: f32,
        value: f32,
    ) -> f32 {
        self.get_value(c, d, b, max) - value
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        AbsoluteScroll::__same(&**self)
    }
}

impl Scroll for Rc<dyn RelativeScroll> {
    fn __get_delta(
        &self,
        c: &CartesianMeasuringContext,
        d: &CartesianLayerDimensions,
        b: Rect,
        max: f32,
        _: f32,
    ) -> f32 {
        self.get_delta(c, d, b, max)
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        RelativeScroll::__same(&**self)
    }
}

/// What [`VicoScrollState::scroll`] and [`VicoScrollState::animate_scroll`] take: any scroll, a place
/// (`Rc<dyn AbsoluteScroll>`, [`AbsoluteScroll::End`]) or a distance (`Rc<dyn RelativeScroll>`) as Kotlin's
/// `Scroll.Absolute` and `Scroll.Relative` are scrolls.
pub trait IntoScroll {
    fn into_scroll(self) -> Rc<dyn Scroll>;
}

impl IntoScroll for Rc<dyn Scroll> {
    fn into_scroll(self) -> Rc<dyn Scroll> {
        self
    }
}

impl<T: Scroll + 'static> IntoScroll for T {
    fn into_scroll(self) -> Rc<dyn Scroll> {
        Rc::new(self)
    }
}

/// The built-in places and distances: each a scroll of its kind.
macro_rules! scrolls {
    (absolute $($t:ty),*; relative $($r:ty),*) => {
        $(impl Scroll for $t {
            fn __get_delta(
                &self,
                c: &CartesianMeasuringContext,
                d: &CartesianLayerDimensions,
                b: Rect,
                max: f32,
                value: f32,
            ) -> f32 {
                self.get_value(c, d, b, max) - value
            }
            fn __same(&self) -> Option<&dyn SameValue> {
                Some(self)
            }
        })*
        $(impl Scroll for $r {
            fn __get_delta(
                &self,
                c: &CartesianMeasuringContext,
                d: &CartesianLayerDimensions,
                b: Rect,
                max: f32,
                _: f32,
            ) -> f32 {
                self.get_delta(c, d, b, max)
            }
            fn __same(&self) -> Option<&dyn SameValue> {
                Some(self)
            }
        })*
    };
}

/// The content's start (Vico's `Scroll.Absolute.Start`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct StartScroll;

/// The content's end (Vico's `Scroll.Absolute.End`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EndScroll;

impl AbsoluteScroll for StartScroll {
    fn get_value(&self, _: &CartesianMeasuringContext, _: &CartesianLayerDimensions, _: Rect, _: f32) -> f32 {
        0.0
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

impl AbsoluteScroll for EndScroll {
    fn get_value(&self, _: &CartesianMeasuringContext, _: &CartesianLayerDimensions, _: Rect, max: f32) -> f32 {
        max
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

impl dyn AbsoluteScroll {
    /// The content's start.
    pub const Start: StartScroll = StartScroll;
    /// The content's end.
    pub const End: EndScroll = EndScroll;
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct AbsolutePixels(f32);

impl AbsoluteScroll for AbsolutePixels {
    fn get_value(&self, _: &CartesianMeasuringContext, _: &CartesianLayerDimensions, _: Rect, _: f32) -> f32 {
        self.0
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// `pixels` px from the start (Vico's `Scroll.Absolute.pixels`).
///
/// Kotlin: `Scroll.Absolute.pixels(pixels: Float)`
pub fn absolute_pixels_scroll(pixels: f32) -> Rc<dyn AbsoluteScroll> {
    Rc::new(AbsolutePixels(pixels))
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct AbsoluteX(f64, f32);

impl AbsoluteScroll for AbsoluteX {
    fn get_value(&self, c: &CartesianMeasuringContext, d: &CartesianLayerDimensions, b: Rect, _: f32) -> f32 {
        let steps = ((self.0 - c.ranges.min_x) / c.ranges.x_step) as f32;
        c.sign() * (d.start_padding() + steps * d.x_spacing - self.1 * b.width())
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// The x-value `x` at the start of the area, or `bias` of its width from the start (0.5: in its middle; Vico's
/// `Scroll.Absolute.x`).
///
/// Kotlin: `Scroll.Absolute.x(x: Double, bias: Float = 0f)`
#[kompoz_runtime::named]
pub fn absolute_x_scroll(x: f64, #[default(0.0)] bias: f32) -> Rc<dyn AbsoluteScroll> {
    Rc::new(AbsoluteX(x, bias))
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct RelativePixels(f32);

impl RelativeScroll for RelativePixels {
    fn get_delta(&self, _: &CartesianMeasuringContext, _: &CartesianLayerDimensions, _: Rect, _: f32) -> f32 {
        self.0
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// `pixels` px further (back where negative; Vico's `Scroll.Relative.pixels`).
///
/// Kotlin: `Scroll.Relative.pixels(pixels: Float)`
pub fn relative_pixels_scroll(pixels: f32) -> Rc<dyn RelativeScroll> {
    Rc::new(RelativePixels(pixels))
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct RelativeX(f64);

impl RelativeScroll for RelativeX {
    fn get_delta(&self, c: &CartesianMeasuringContext, d: &CartesianLayerDimensions, _: Rect, _: f32) -> f32 {
        c.sign() * (self.0 / c.ranges.x_step) as f32 * d.x_spacing
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// `x` x-units further (Vico's `Scroll.Relative.x`).
///
/// Kotlin: `Scroll.Relative.x(x: Double)`
pub fn relative_x_scroll(x: f64) -> Rc<dyn RelativeScroll> {
    Rc::new(RelativeX(x))
}

scrolls!(absolute StartScroll, EndScroll, AbsolutePixels, AbsoluteX; relative RelativePixels, RelativeX);

// ---- AutoScrollCondition ---------------------------------------------------------------------------------------------

/// When a change of the data scrolls the chart (Vico's `fun interface AutoScrollCondition`):
/// [`AutoScrollCondition::Never`], [`AutoScrollCondition::OnModelGrowth`], or any closure
/// `(old_model, new_model) -> bool`.
pub trait AutoScrollCondition {
    fn should_scroll(&self, old_model: Option<&CartesianChartModel>, new_model: &CartesianChartModel) -> bool;
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

interface_eq!(AutoScrollCondition);

impl<F: Fn(Option<&CartesianChartModel>, &CartesianChartModel) -> bool> AutoScrollCondition for F {
    fn should_scroll(&self, old_model: Option<&CartesianChartModel>, new_model: &CartesianChartModel) -> bool {
        self(old_model, new_model)
    }
}

/// Never (Vico's `AutoScrollCondition.Never`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct NeverAutoScroll;

/// Where there are more layers' models than before, or the data is wider (Vico's
/// `AutoScrollCondition.OnModelGrowth`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct OnModelGrowthAutoScroll;

impl AutoScrollCondition for NeverAutoScroll {
    fn should_scroll(&self, _: Option<&CartesianChartModel>, _: &CartesianChartModel) -> bool {
        false
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

impl AutoScrollCondition for OnModelGrowthAutoScroll {
    fn should_scroll(&self, old_model: Option<&CartesianChartModel>, new_model: &CartesianChartModel) -> bool {
        old_model.is_some_and(|old| new_model.models().len() > old.models().len() || new_model.width() > old.width())
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

impl dyn AutoScrollCondition {
    pub const Never: NeverAutoScroll = NeverAutoScroll;
    pub const OnModelGrowth: OnModelGrowthAutoScroll = OnModelGrowthAutoScroll;
}

// ---- The state -------------------------------------------------------------------------------------------------------

/// What a state keeps of the last drawing.
#[derive(Clone)]
struct Laid {
    context: CartesianMeasuringContext,
    dimensions: CartesianLayerDimensions,
    bounds: Rect,
}

/// The layout the scroll was at: what keeps the same x at the start when the data's first x or step changes.
#[derive(Clone, Copy)]
struct ScrollLayout {
    min_x: f64,
    x_step: f64,
    x_spacing: f32,
    start_padding: f32,
    sign: f32,
}

struct ScrollInner {
    initial_scroll: Rc<dyn AbsoluteScroll>,
    auto_scroll: Rc<dyn Scroll>,
    auto_scroll_condition: Rc<dyn AutoScrollCondition>,
    auto_scroll_animation_spec: Arc<dyn AnimationSpec<f32>>,
    x_snap_step: Option<f64>,
    snap_animation_spec: Arc<dyn AnimationSpec<f32>>,
    scroll_enabled: MutableState<bool>,
    value: MutableState<f32>,
    max_value: MutableState<f32>,
    initial_scroll_handled: Cell<bool>,
    laid: RefCell<Option<Laid>>,
    previous_layout: Cell<Option<ScrollLayout>>,
}

/// A chart's scroll (Vico's `VicoScrollState`): [`remember_vico_scroll_state`]. Its value is how far (px) the content
/// is scrolled from its start, negative right to left. Dragging and flinging scroll it where it is enabled, the mouse
/// too; [`scroll`](Self::scroll) and [`animate_scroll`](Self::animate_scroll) from code. Clones are the same state.
#[derive(Clone)]
pub struct VicoScrollState {
    inner: Rc<ScrollInner>,
    scrollable_state: DefaultScrollableState,
}

impl PartialEq for VicoScrollState {
    fn eq(&self, o: &Self) -> bool {
        Rc::ptr_eq(&self.inner, &o.inner)
    }
}

impl fmt::Debug for VicoScrollState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "VicoScrollState({} of {})", self.inner.value.peek(), self.inner.max_value.peek())
    }
}

/// `0..=max`, or `max..=0` where it is negative (Vico's `rangeWith`).
fn clamp_to(value: f32, max: f32) -> f32 {
    if max >= 0.0 { value.clamp(0.0, max) } else { value.clamp(max, 0.0) }
}

/// A scroll state (Vico's `VicoScrollState(…)`): see [`remember_vico_scroll_state`].
///
/// Kotlin: `VicoScrollState(scrollEnabled: Boolean = true, initialScroll: Scroll.Absolute = Scroll.Absolute.Start, autoScroll: Scroll = initialScroll, autoScrollCondition: AutoScrollCondition = AutoScrollCondition.Never, autoScrollAnimationSpec: AnimationSpec<Float> = spring(), xSnapStep: Double? = null, snapAnimationSpec: AnimationSpec<Float> = spring())`
#[kompoz_runtime::named(type)]
#[allow(clippy::too_many_arguments)]
pub fn VicoScrollState(
    #[default(true)] scroll_enabled: bool,
    #[default(Rc::new(StartScroll) as Rc<dyn AbsoluteScroll>)] initial_scroll: Rc<dyn AbsoluteScroll>,
    #[default(Rc::new(initial_scroll.clone()) as Rc<dyn Scroll>)] auto_scroll: Rc<dyn Scroll>,
    #[default(Rc::new(NeverAutoScroll) as Rc<dyn AutoScrollCondition>)] auto_scroll_condition: Rc<
        dyn AutoScrollCondition,
    >,
    #[default(Arc::new(spring::<f32>()))] auto_scroll_animation_spec: Arc<dyn AnimationSpec<f32>>,
    #[default(None)] x_snap_step: Option<f64>,
    #[default(Arc::new(spring::<f32>()))] snap_animation_spec: Arc<dyn AnimationSpec<f32>>,
) -> VicoScrollState {
    VicoScrollState::restored(
        scroll_enabled,
        (initial_scroll, auto_scroll, auto_scroll_condition, auto_scroll_animation_spec),
        (x_snap_step, snap_animation_spec),
        0.0,
        false,
    )
}

type AutoScroll = (Rc<dyn AbsoluteScroll>, Rc<dyn Scroll>, Rc<dyn AutoScrollCondition>, Arc<dyn AnimationSpec<f32>>);
type Snap = (Option<f64>, Arc<dyn AnimationSpec<f32>>);

impl VicoScrollState {
    fn restored(scroll_enabled: bool, auto: AutoScroll, snap: Snap, value: f32, handled: bool) -> VicoScrollState {
        let (initial_scroll, auto_scroll, auto_scroll_condition, auto_scroll_animation_spec) = auto;
        let (x_snap_step, snap_animation_spec) = snap;
        let inner = Rc::new(ScrollInner {
            initial_scroll,
            auto_scroll,
            auto_scroll_condition,
            auto_scroll_animation_spec,
            x_snap_step,
            snap_animation_spec,
            scroll_enabled: mutable_state_of(scroll_enabled),
            value: mutable_state_of(value),
            max_value: mutable_state_of(0.0),
            initial_scroll_handled: Cell::new(handled),
            laid: RefCell::new(None),
            previous_layout: Cell::new(None),
        });
        let weak = Rc::downgrade(&inner);
        let scrollable_state = kompoz_foundation::gestures::ScrollableState(move |delta: f32| {
            let Some(inner) = weak.upgrade() else { return 0.0 };
            let old = inner.value.peek();
            let new = clamp_to(old + delta, inner.max_value.peek());
            inner.value.set(new);
            if old + delta == new { delta } else { new - old }
        });
        VicoScrollState { inner, scrollable_state }
    }

    /// How far it is scrolled, px. Observable.
    pub fn value(&self) -> f32 {
        self.inner.value.get()
    }

    /// How far it scrolls, px (negative right to left). Observable.
    pub fn max_value(&self) -> f32 {
        self.inner.max_value.get()
    }

    /// Whether the user scrolls it. Observable.
    pub fn scroll_enabled(&self) -> bool {
        self.inner.scroll_enabled.get()
    }

    /// The x-step snapped to after a fling, if any.
    pub fn x_snap_step(&self) -> Option<f64> {
        self.inner.x_snap_step
    }

    pub(crate) fn peek_value(&self) -> f32 {
        self.inner.value.peek()
    }

    pub(crate) fn set_scroll_enabled(&self, enabled: bool) {
        self.inner.scroll_enabled.set(enabled);
    }

    pub(crate) fn scrollable_state(&self) -> DefaultScrollableState {
        self.scrollable_state.clone()
    }

    fn set_value(&self, value: f32) {
        let old = self.inner.value.peek();
        let new = clamp_to(value, self.inner.max_value.peek());
        if new != old {
            self.inner.value.set(new);
        }
    }

    fn set_max_value(&self, max: f32) {
        if max == self.inner.max_value.peek() {
            return;
        }
        self.inner.max_value.set(max);
        self.set_value(self.inner.value.peek());
    }

    /// Its range, and its initial value (once) or the value that keeps the start's x where it was, for a drawing
    /// (Vico's `update`).
    pub(crate) fn update(&self, context: &CartesianMeasuringContext, bounds: Rect, dims: &CartesianLayerDimensions) {
        *self.inner.laid.borrow_mut() = Some(Laid { context: context.clone(), dimensions: *dims, bounds });
        // (the value before it is clamped to the new range: the content may have lost its start)
        let pre_clamp = self.inner.value.peek();
        self.set_max_value(context.get_max_scroll_distance(bounds.width(), dims));
        let ranges = &context.ranges;
        let previous = self.inner.previous_layout.get();
        if !self.inner.initial_scroll_handled.get() {
            let max = self.inner.max_value.peek();
            self.set_value(self.inner.initial_scroll.get_value(context, dims, bounds, max));
            self.inner.initial_scroll_handled.set(true);
        } else if let Some(p) = previous
            && p.x_spacing != 0.0
            && ranges.x_step != 0.0
            && (ranges.min_x != p.min_x || ranges.x_step != p.x_step)
        {
            let start_x = p.min_x + f64::from((p.sign * pre_clamp - p.start_padding) / p.x_spacing) * p.x_step;
            let steps = ((start_x - ranges.min_x) / ranges.x_step) as f32;
            self.set_value(context.sign() * (dims.start_padding() + steps * dims.x_spacing));
        }
        self.inner.previous_layout.set(Some(ScrollLayout {
            min_x: ranges.min_x,
            x_step: ranges.x_step,
            x_spacing: dims.x_spacing,
            start_padding: dims.start_padding(),
            sign: context.sign(),
        }));
    }

    pub(crate) fn clear_updated(&self) {
        *self.inner.laid.borrow_mut() = None;
    }

    /// The value a zoom gives it, in its new range.
    pub(crate) fn apply_zoom_scroll(&self, value: f32, max_value: f32) {
        if self.inner.laid.borrow().is_none() {
            return;
        }
        self.set_max_value(max_value);
        self.set_value(value);
    }

    fn delta_of(&self, scroll: &dyn Scroll) -> Option<f32> {
        let laid = self.inner.laid.borrow().clone()?;
        let (max, value) = (self.inner.max_value.peek(), self.inner.value.peek());
        Some(scroll.__get_delta(&laid.context, &laid.dimensions, laid.bounds, max, value))
    }

    /// Scrolls to or by `scroll` at once, once a scroll in progress is over (Vico's `scroll`). Nothing before the
    /// chart is first drawn.
    pub fn scroll(&self, scroll: impl IntoScroll) -> impl Future<Output = ()> + 'static {
        let scroll = scroll.into_scroll();
        let state = self.clone();
        async move {
            while state.scrollable_state.is_scroll_in_progress() {
                kompoz_coroutines::with_frame_nanos(|_| ()).await;
            }
            if let Some(delta) = state.delta_of(&*scroll) {
                state.scrollable_state.scroll_by(delta).await;
            }
        }
    }

    /// Changes the data made to it (Vico's `autoScroll`): scrolls to its `auto_scroll` where its condition says.
    pub(crate) async fn auto_scroll(&self, model: CartesianChartModel, old_model: Option<CartesianChartModel>) {
        if !self.inner.auto_scroll_condition.should_scroll(old_model.as_ref(), &model) {
            return;
        }
        if self.scrollable_state.is_scroll_in_progress() {
            kompoz_runtime::named_args!(self.scrollable_state.stop_scroll(MutatePriority::PreventUserInput)).await;
        }
        let spec = self.inner.auto_scroll_animation_spec.clone();
        self.animate_scroll_with(self.inner.auto_scroll.clone(), spec).await;
    }

    /// The snap after a fling that ends at `target`: how far, if any (Vico's `getSnapDelta`).
    fn snap_delta(&self, target: f32) -> Option<f32> {
        let step = self.inner.x_snap_step?;
        let laid = self.inner.laid.borrow().clone()?;
        let (value, max) = (self.inner.value.peek(), self.inner.max_value.peek());
        let window = (step / laid.context.ranges.x_step) as f32 * laid.dimensions.x_spacing;
        if window <= 0.0 {
            return None;
        }
        let target = clamp_to(target, max);
        let padding = laid.context.sign() * laid.dimensions.start_padding();
        let closest = padding + ((target - padding) / window).round() * window;
        let snapped = [0.0, closest, max]
            .into_iter()
            .filter(|v| clamp_to(*v, max) == *v)
            .min_by(|a, b| (a - target).abs().total_cmp(&(b - target).abs()))?;
        let delta = snapped - value;
        (delta != 0.0).then_some(delta)
    }

    /// Flings it at `velocity` (px/s; a mouse's drag let go): snapped where it has a snap step, else slowing down
    /// along `decay`.
    pub(crate) fn fling(
        &self,
        velocity: f32,
        decay: SplineBasedFloatDecayAnimationSpec,
    ) -> impl Future<Output = ()> + 'static {
        let behavior = self.snap_fling_behavior(decay);
        let scrollable = self.scrollable_state.clone();
        async move {
            let block: kompoz_foundation::gestures::ScrollBlock = Box::new(move |scope: Rc<dyn ScrollScope>| {
                Box::pin(async move {
                    match behavior {
                        Some(behavior) => {
                            behavior.perform_fling(scope, velocity).await;
                        }
                        None => {
                            let previous = Rc::new(Cell::new(0.0f32));
                            kompoz_animation::animate_decay(0.0, velocity, decay, move |value, _| {
                                scope.scroll_by(value - previous.get());
                                previous.set(value);
                            })
                            .await;
                        }
                    }
                })
            });
            scrollable.scroll_block(MutatePriority::Default, block).await;
        }
    }

    /// The fling behavior that snaps (Vico's `SnapFlingBehavior`), where it has a snap step.
    pub(crate) fn snap_fling_behavior(
        &self,
        decay: SplineBasedFloatDecayAnimationSpec,
    ) -> Option<Rc<dyn FlingBehavior>> {
        self.inner.x_snap_step?;
        Some(Rc::new(SnapFlingBehavior { state: self.clone(), decay }))
    }
}

#[kompoz_runtime::named]
impl VicoScrollState {
    /// Scrolls to or by `scroll` along `animation_spec` (Vico's `animateScroll`).
    pub fn animate_scroll(
        &self,
        scroll: impl IntoScroll,
        #[default(Arc::new(spring::<f32>()))] animation_spec: Arc<dyn AnimationSpec<f32>>,
    ) -> impl Future<Output = ()> + 'static {
        self.animate_scroll_with(scroll.into_scroll(), animation_spec)
    }
}

impl VicoScrollState {
    fn animate_scroll_with(
        &self,
        scroll: Rc<dyn Scroll>,
        animation_spec: Arc<dyn AnimationSpec<f32>>,
    ) -> impl Future<Output = ()> + 'static {
        let state = self.clone();
        async move {
            let Some(delta) = state.delta_of(&*scroll) else { return };
            kompoz_runtime::named_args!(state.scrollable_state.animate_scroll_by(delta, animation_spec)).await;
        }
    }
}

/// A fling that comes to rest on the snap step (Vico's `SnapFlingBehavior`).
struct SnapFlingBehavior {
    state: VicoScrollState,
    decay: SplineBasedFloatDecayAnimationSpec,
}

impl PartialEq for SnapFlingBehavior {
    fn eq(&self, o: &Self) -> bool {
        self.state == o.state
    }
}

impl FlingBehavior for SnapFlingBehavior {
    fn perform_fling(
        &self,
        scope: Rc<dyn ScrollScope>,
        initial_velocity: f32,
    ) -> Pin<Box<dyn Future<Output = f32> + '_>> {
        use kompoz_animation::FloatDecayAnimationSpec;
        let target = self.decay.get_target_value(self.state.peek_value(), initial_velocity);
        let delta = self.state.snap_delta(target);
        let spec = self.state.inner.snap_animation_spec.clone();
        Box::pin(async move {
            let Some(delta) = delta else { return 0.0 };
            let previous = Rc::new(Cell::new(0.0f32));
            kompoz_runtime::named_args!(kompoz_animation::animate(
                0.0,
                delta,
                initial_velocity,
                spec,
                block = move |value: f32, _| {
                    scope.scroll_by(value - previous.get());
                    previous.set(value);
                }
            ))
            .await;
            0.0
        })
    }
}

fn scroll_saver(scroll_enabled: bool, auto: AutoScroll, snap: Snap) -> Saver<VicoScrollState> {
    Saver::new(
        |state: &VicoScrollState| {
            let inner = &state.inner;
            SavedValue::list([
                SavedValue::Double(f64::from(inner.value.peek())),
                SavedValue::Bool(inner.initial_scroll_handled.get()),
            ])
        },
        move |saved: &SavedValue| {
            let SavedValue::List(items) = saved else { return None };
            let (SavedValue::Double(value), SavedValue::Bool(handled)) = (items.first()?, items.get(1)?) else {
                return None;
            };
            Some(VicoScrollState::restored(scroll_enabled, auto.clone(), snap.clone(), *value as f32, *handled))
        },
    )
}

/// A scroll state remembered, and saved (Vico's `rememberVicoScrollState`): `scroll_enabled`, the user scrolls it;
/// at `initial_scroll` when it is first drawn; to `auto_scroll` along `auto_scroll_animation_spec` when the data
/// changes as `auto_scroll_condition` says; after a fling, on a multiple of `x_snap_step` x-units if given, along
/// `snap_animation_spec`.
#[allow(clippy::too_many_arguments)]
#[kompozable]
pub fn remember_vico_scroll_state(
    #[default(true)] scroll_enabled: bool,
    #[default(Rc::new(StartScroll) as Rc<dyn AbsoluteScroll>)] initial_scroll: Rc<dyn AbsoluteScroll>,
    #[default(Rc::new(initial_scroll.clone()) as Rc<dyn Scroll>)] auto_scroll: Rc<dyn Scroll>,
    #[default(Rc::new(NeverAutoScroll) as Rc<dyn AutoScrollCondition>)] auto_scroll_condition: Rc<
        dyn AutoScrollCondition,
    >,
    #[default(Arc::new(spring::<f32>()))] auto_scroll_animation_spec: Arc<dyn AnimationSpec<f32>>,
    #[default(None)] x_snap_step: Option<f64>,
    #[default(Arc::new(spring::<f32>()))] snap_animation_spec: Arc<dyn AnimationSpec<f32>>,
) -> VicoScrollState {
    let keys = ScrollKeys(initial_scroll.clone(), auto_scroll.clone(), auto_scroll_condition.clone(), x_snap_step);
    let auto = (initial_scroll, auto_scroll, auto_scroll_condition, auto_scroll_animation_spec);
    let snap = (x_snap_step, snap_animation_spec);
    let saver = scroll_saver(scroll_enabled, auto.clone(), snap.clone());
    let state = remember_saveable_keyed_with(keys, &saver, move || {
        VicoScrollState::restored(scroll_enabled, auto, snap, 0.0, false)
    });
    let kept = state.clone();
    kompoz_runtime::SideEffect(move || kept.set_scroll_enabled(scroll_enabled));
    state
}

/// What a remembered state is made again for.
#[derive(Clone)]
struct ScrollKeys(Rc<dyn AbsoluteScroll>, Rc<dyn Scroll>, Rc<dyn AutoScrollCondition>, Option<f64>);

impl PartialEq for ScrollKeys {
    fn eq(&self, o: &Self) -> bool {
        *self.0 == *o.0 && *self.1 == *o.1 && *self.2 == *o.2 && self.3 == o.3
    }
}
