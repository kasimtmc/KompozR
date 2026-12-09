//! Zooming (Vico's `Zoom`, `VicoZoomState`, `rememberVicoZoomState`).

use crate::cartesian::context::{CartesianLayerDimensions, CartesianMeasuringContext};
use crate::cartesian::scroll::VicoScrollState;
use crate::common::{SameValue, interface_eq};
use kompoz_animation::{AnimationSpec, spring};
use kompoz_graphics::Rect;
use kompoz_runtime::{MutableState, SavedValue, Saver, kompozable, mutable_state_of, remember_saveable_keyed_with};
use std::cell::{Cell, RefCell};
use std::fmt;
use std::future::Future;
use std::ops::RangeInclusive;
use std::rc::Rc;
use std::sync::Arc;

/// The greatest zoom by default (Vico's `Defaults.MAX_ZOOM`).
const MaxZoom: f32 = 10.0;

/// A chart's zoom factor (Vico's `fun interface Zoom`): [`Zoom::Content`](ContentZoom), [`fixed_zoom`],
/// [`x_zoom`], [`min_zoom`], [`max_zoom`], or any closure `(context, layer_dimensions, bounds) -> f32`, the
/// dimensions as they are unzoomed.
pub trait Zoom {
    /// The zoom factor.
    fn get_value(
        &self,
        context: &CartesianMeasuringContext,
        layer_dimensions: &CartesianLayerDimensions,
        bounds: Rect,
    ) -> f32;
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

interface_eq!(Zoom);

impl<F: Fn(&CartesianMeasuringContext, &CartesianLayerDimensions, Rect) -> f32> Zoom for F {
    fn get_value(&self, context: &CartesianMeasuringContext, d: &CartesianLayerDimensions, bounds: Rect) -> f32 {
        self(context, d, bounds)
    }
}

/// All of the content in view (Vico's `Zoom.Content`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ContentZoom;

impl Zoom for ContentZoom {
    fn get_value(&self, context: &CartesianMeasuringContext, d: &CartesianLayerDimensions, bounds: Rect) -> f32 {
        let scalable = d.get_scalable_content_width(context);
        if scalable == 0.0 { 1.0 } else { (bounds.width() - d.unscalable_padding()) / scalable }
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

impl dyn Zoom {
    /// All of the content in view (Vico's `Zoom.Content`).
    pub const Content: ContentZoom = ContentZoom;
}

#[derive(PartialEq)]
struct FixedZoom(f32);

impl Zoom for FixedZoom {
    fn get_value(&self, _: &CartesianMeasuringContext, _: &CartesianLayerDimensions, _: Rect) -> f32 {
        self.0
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// A zoom factor of `value` (Vico's `Zoom.fixed`).
///
/// Kotlin: `Zoom.fixed(value: Float = 1f)`
#[kompoz_runtime::named]
pub fn fixed_zoom(#[default(1.0)] value: f32) -> Rc<dyn Zoom> {
    fixed(value)
}

fn fixed(value: f32) -> Rc<dyn Zoom> {
    Rc::new(FixedZoom(value))
}

fn extreme(a: Rc<dyn Zoom>, b: Rc<dyn Zoom>, max: bool) -> Rc<dyn Zoom> {
    Rc::new(Extreme(a, b, max))
}

#[derive(PartialEq)]
struct XZoom(f64);

impl Zoom for XZoom {
    fn get_value(&self, context: &CartesianMeasuringContext, d: &CartesianLayerDimensions, bounds: Rect) -> f32 {
        bounds.width() * (context.ranges.x_step / self.0) as f32 / d.x_spacing
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// `x` x-units in view (Vico's `Zoom.x`).
///
/// Kotlin: `Zoom.x(x: Double)`
pub fn x_zoom(x: f64) -> Rc<dyn Zoom> {
    Rc::new(XZoom(x))
}

struct Extreme(Rc<dyn Zoom>, Rc<dyn Zoom>, bool);

impl PartialEq for Extreme {
    fn eq(&self, o: &Self) -> bool {
        *self.0 == *o.0 && *self.1 == *o.1 && self.2 == o.2
    }
}

impl Zoom for Extreme {
    fn get_value(&self, context: &CartesianMeasuringContext, d: &CartesianLayerDimensions, bounds: Rect) -> f32 {
        let (a, b) = (self.0.get_value(context, d, bounds), self.1.get_value(context, d, bounds));
        if self.2 { a.max(b) } else { a.min(b) }
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// The smaller of `a`'s and `b`'s (Vico's `Zoom.min`).
///
/// Kotlin: `Zoom.min(a: Zoom, b: Zoom)`
pub fn min_zoom(a: Rc<dyn Zoom>, b: Rc<dyn Zoom>) -> Rc<dyn Zoom> {
    Rc::new(Extreme(a, b, false))
}

/// The greater of `a`'s and `b`'s (Vico's `Zoom.max`).
///
/// Kotlin: `Zoom.max(a: Zoom, b: Zoom)`
pub fn max_zoom(a: Rc<dyn Zoom>, b: Rc<dyn Zoom>) -> Rc<dyn Zoom> {
    Rc::new(Extreme(a, b, true))
}

/// What a state keeps of the last drawing: the context, the dimensions (unzoomed) and the layers' area.
#[derive(Clone)]
pub(crate) struct Laid {
    pub context: CartesianMeasuringContext,
    pub dimensions: CartesianLayerDimensions,
    pub bounds: Rect,
}

struct ZoomInner {
    zoom_enabled: bool,
    initial_zoom: Rc<dyn Zoom>,
    min_zoom: Rc<dyn Zoom>,
    max_zoom: Rc<dyn Zoom>,
    overridden: Cell<bool>,
    value: MutableState<f32>,
    value_range: MutableState<(f32, f32)>,
    laid: RefCell<Option<Laid>>,
    scroll_state: RefCell<Option<VicoScrollState>>,
}

/// A chart's zoom factor (Vico's `VicoZoomState`): [`remember_vico_zoom_state`]. Pinches and the mouse wheel zoom
/// it where it is enabled and the chart scrolls; [`zoom`](Self::zoom) and [`animate_zoom`](Self::animate_zoom) from
/// code. Clones are the same state.
#[derive(Clone)]
pub struct VicoZoomState {
    inner: Rc<ZoomInner>,
}

impl PartialEq for VicoZoomState {
    fn eq(&self, o: &Self) -> bool {
        Rc::ptr_eq(&self.inner, &o.inner)
    }
}

impl fmt::Debug for VicoZoomState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "VicoZoomState({})", self.inner.value.peek())
    }
}

impl VicoZoomState {
    /// A zoom state.
    ///
    /// Kotlin: `VicoZoomState(zoomEnabled: Boolean, initialZoom: Zoom, minZoom: Zoom, maxZoom: Zoom)`
    pub fn new(
        zoom_enabled: bool,
        initial_zoom: Rc<dyn Zoom>,
        min_zoom: Rc<dyn Zoom>,
        max_zoom: Rc<dyn Zoom>,
    ) -> VicoZoomState {
        VicoZoomState::restored(zoom_enabled, initial_zoom, min_zoom, max_zoom, 0.0, false)
    }

    fn restored(
        zoom_enabled: bool,
        initial_zoom: Rc<dyn Zoom>,
        min_zoom: Rc<dyn Zoom>,
        max_zoom: Rc<dyn Zoom>,
        value: f32,
        overridden: bool,
    ) -> VicoZoomState {
        VicoZoomState {
            inner: Rc::new(ZoomInner {
                zoom_enabled,
                initial_zoom,
                min_zoom,
                max_zoom,
                overridden: Cell::new(overridden),
                value: mutable_state_of(value),
                value_range: mutable_state_of((0.0, 0.0)),
                laid: RefCell::new(None),
                scroll_state: RefCell::new(None),
            }),
        }
    }

    /// The zoom factor now. Observable.
    pub fn value(&self) -> f32 {
        self.inner.value.get()
    }

    /// The zoom factors it may have. Observable.
    pub fn value_range(&self) -> RangeInclusive<f32> {
        let (min, max) = self.inner.value_range.get();
        min..=max
    }

    /// Whether the user zooms it.
    pub fn zoom_enabled(&self) -> bool {
        self.inner.zoom_enabled
    }

    fn set_value(&self, value: f32) {
        let (min, max) = self.inner.value_range.peek();
        let value = if min <= max { value.clamp(min, max) } else { value };
        self.inner.value.set(value);
    }

    /// Zooms to `zoom`'s factor at once, about the middle (Vico's `zoom`).
    pub fn zoom(&self, zoom: Rc<dyn Zoom>) -> impl Future<Output = ()> + 'static {
        let state = self.clone();
        async move {
            let Some(laid) = state.laid() else { return };
            let value = zoom.get_value(&laid.context, &laid.dimensions, laid.bounds);
            let current = state.inner.value.peek();
            if value != current && current != 0.0 {
                state.zoom_by_factor(value / current, centroid_x(&laid, 0.5));
            }
        }
    }

    fn laid(&self) -> Option<Laid> {
        self.inner.laid.borrow().clone()
    }

    pub(crate) fn set_scroll_state(&self, scroll_state: Option<VicoScrollState>) {
        *self.inner.scroll_state.borrow_mut() = scroll_state;
    }

    pub(crate) fn clear_updated(&self) {
        *self.inner.laid.borrow_mut() = None;
    }

    /// Its range and (until the user or code zoomed) its initial value for this drawing: the zoom drawn with.
    pub(crate) fn update(&self, laid: Laid) -> f32 {
        let inner = &self.inner;
        let min = inner.min_zoom.get_value(&laid.context, &laid.dimensions, laid.bounds);
        let max = inner.max_zoom.get_value(&laid.context, &laid.dimensions, laid.bounds);
        assert!(
            max >= min,
            "kompoz: VicoZoomState: the zoom factor of `maxZoom` ({max}) must be no smaller than that of `minZoom` ({min})"
        );
        inner.value_range.set((min, max));
        if !inner.overridden.get() {
            let initial = inner.initial_zoom.get_value(&laid.context, &laid.dimensions, laid.bounds);
            self.set_value(initial);
        } else {
            self.set_value(inner.value.peek());
        }
        *inner.laid.borrow_mut() = Some(laid);
        inner.value.peek()
    }

    /// Zooms by `factor` about `centroid_x` (px on the canvas), the scroll moved to keep that point where it is.
    pub(crate) fn zoom_by_factor(&self, factor: f32, centroid_x: f32) {
        let Some(laid) = self.laid() else { return };
        let old = self.inner.value.peek();
        self.set_value(old * factor);
        let value = self.inner.value.peek();
        if value == old || old == 0.0 {
            return;
        }
        self.inner.overridden.set(true);
        let Some(scroll_state) = self.inner.scroll_state.borrow().clone() else { return };
        let context = &laid.context;
        let sign = context.sign();
        let zoomed = laid.dimensions.zoomed(value);
        let max_scroll = context.get_max_scroll_distance(laid.bounds.width(), &zoomed);
        let scroll = scroll_state.peek_value();
        let start = if context.is_ltr() { laid.bounds.left } else { laid.bounds.right };
        let axis = sign * (scroll + centroid_x - start) - laid.dimensions.unscalable_start_padding;
        let zoomed_axis = axis * (value / old);
        scroll_state.apply_zoom_scroll(scroll + sign * (zoomed_axis - axis), max_scroll);
    }
}

#[kompoz_runtime::named]
impl VicoZoomState {
    /// Zooms to `zoom`'s factor along `animation_spec`, about the point `bias` of the width from its start (Vico's
    /// `animateZoom`).
    pub fn animate_zoom(
        &self,
        zoom: Rc<dyn Zoom>,
        #[default(Arc::new(spring::<f32>()))] animation_spec: Arc<dyn AnimationSpec<f32>>,
        #[default(0.5)] bias: f32,
    ) -> impl Future<Output = ()> + 'static {
        let state = self.clone();
        async move {
            let Some(laid) = state.laid() else { return };
            let (min, max) = state.inner.value_range.peek();
            let target = zoom.get_value(&laid.context, &laid.dimensions, laid.bounds).clamp(min, max.max(min));
            let start = state.inner.value.peek();
            if target == start || start == 0.0 {
                return;
            }
            let centroid = centroid_x(&laid, bias);
            let zoomed = state.clone();
            kompoz_runtime::named_args!(kompoz_animation::animate(
                start,
                target,
                0.0,
                animation_spec,
                block = move |value: f32, _| {
                    let current = zoomed.inner.value.peek();
                    if current != 0.0 {
                        zoomed.zoom_by_factor(value / current, centroid);
                    }
                }
            ))
            .await;
        }
    }
}

fn centroid_x(laid: &Laid, bias: f32) -> f32 {
    let start = if laid.context.is_ltr() { laid.bounds.left } else { laid.bounds.right };
    start + laid.context.sign() * bias * laid.bounds.width()
}

type Zooms = (bool, Rc<dyn Zoom>, Rc<dyn Zoom>, Rc<dyn Zoom>);

fn zoom_saver((enabled, initial, min, max): Zooms) -> Saver<VicoZoomState> {
    Saver::new(
        |state: &VicoZoomState| {
            let inner = &state.inner;
            SavedValue::list([
                SavedValue::Double(f64::from(inner.value.peek())),
                SavedValue::Bool(inner.overridden.get()),
            ])
        },
        move |saved: &SavedValue| {
            let SavedValue::List(items) = saved else { return None };
            let (SavedValue::Double(value), SavedValue::Bool(overridden)) = (items.first()?, items.get(1)?) else {
                return None;
            };
            let (initial, min, max) = (initial.clone(), min.clone(), max.clone());
            Some(VicoZoomState::restored(enabled, initial, min, max, *value as f32, *overridden))
        },
    )
}

/// What a remembered state is made again for.
#[derive(Clone)]
struct ZoomKeys(bool, Rc<dyn Zoom>, Rc<dyn Zoom>, Rc<dyn Zoom>);

impl PartialEq for ZoomKeys {
    fn eq(&self, o: &Self) -> bool {
        self.0 == o.0 && *self.1 == *o.1 && *self.2 == *o.2 && *self.3 == *o.3
    }
}

/// A zoom state remembered, and saved (Vico's `rememberVicoZoomState`): by default as large as needed for the
/// content to fill the width at least (`Zoom.max(Zoom.fixed(), Zoom.Content)`), from that much to ten times its size
/// or more. `zoom_enabled`: pinches and the mouse wheel zoom it (where the chart scrolls).
#[kompozable]
pub fn remember_vico_zoom_state(
    #[default(true)] zoom_enabled: bool,
    #[default(extreme(fixed(1.0), Rc::new(ContentZoom), true))] initial_zoom: Rc<dyn Zoom>,
    #[default(Rc::new(ContentZoom) as Rc<dyn Zoom>)] min_zoom: Rc<dyn Zoom>,
    #[default(extreme(fixed(MaxZoom), Rc::new(ContentZoom), true))] max_zoom: Rc<dyn Zoom>,
) -> VicoZoomState {
    let keys = ZoomKeys(zoom_enabled, initial_zoom.clone(), min_zoom.clone(), max_zoom.clone());
    let zooms = (zoom_enabled, initial_zoom, min_zoom, max_zoom);
    let saver = zoom_saver(zooms.clone());
    remember_saveable_keyed_with(keys, &saver, move || {
        let (enabled, initial, min, max) = zooms;
        VicoZoomState::new(enabled, initial, min, max)
    })
}

/// The state a host has where none is given (Vico's `rememberDefaultVicoZoomState`): content filling the width at
/// least where the chart scrolls (as it did when first composed), else all of it in view.
#[kompozable]
pub(crate) fn remember_default_vico_zoom_state(scroll_enabled: bool) -> VicoZoomState {
    let content: Rc<dyn Zoom> = Rc::new(ContentZoom);
    let initial = if scroll_enabled { extreme(fixed(1.0), content.clone(), true) } else { content.clone() };
    let zooms = (true, initial, content.clone(), extreme(fixed(MaxZoom), content, true));
    let saver = zoom_saver(zooms.clone());
    kompoz_runtime::remember_saveable_with(&saver, move || {
        let (enabled, initial, min, max) = zooms;
        VicoZoomState::new(enabled, initial, min, max)
    })
}
