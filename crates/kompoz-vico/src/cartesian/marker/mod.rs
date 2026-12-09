//! Markers (Vico's `cartesian.marker`): what points at the values at an x — shown as the user presses, hovers over or
//! taps the chart, or always at given x-values.

mod default;

pub use default::{
    DefaultCartesianMarker, DefaultMarkerValueFormatter, LabelPosition, MarkerValueFormatter,
    default_marker_value_formatter, remember_default_cartesian_marker,
};

use crate::cartesian::context::{
    CartesianDrawingContext, CartesianLayerDimensions, CartesianLayerMargins, CartesianMeasuringContext,
};
use crate::cartesian::data::{
    CandlestickCartesianLayerModelEntry, CartesianChartModel, ColumnCartesianLayerModelEntry,
    LineCartesianLayerModelEntry, SeriesKey, SeriesValue,
};
use crate::common::{SameValue, interface_eq};
use kompoz_graphics::{Color, Offset};
use kompoz_runtime::{KotlinProperties, kompozable, remember, remember_keyed};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

// ---- Targets ---------------------------------------------------------------------------------------------------------

/// What a marker points at (Vico's `CartesianMarker.Target`): a layer's values at an x, where they are drawn —
/// [`LineCartesianLayerMarkerTarget`], [`ColumnCartesianLayerMarkerTarget`], [`CandlestickCartesianLayerMarkerTarget`],
/// or an app's own layer's.
///
/// Kotlin: `CartesianMarker.Target`
pub trait CartesianMarkerTarget: Any {
    /// The x-value.
    fn x(&self) -> f64;
    /// Where it is across the canvas, px.
    fn canvas_x(&self) -> f32;
    /// This, to read as the type it is.
    fn as_any(&self) -> &dyn Any;
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

interface_eq!(CartesianMarkerTarget);

/// Whether two lists of targets are the same.
pub(crate) fn same_targets(a: &[Rc<dyn CartesianMarkerTarget>], b: &[Rc<dyn CartesianMarkerTarget>]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| **a == **b)
}

macro_rules! targets {
    ($($t:ty),*) => {$(
        impl CartesianMarkerTarget for $t {
            fn x(&self) -> f64 {
                self.x
            }
            fn canvas_x(&self) -> f32 {
                self.canvas_x
            }
            fn as_any(&self) -> &dyn Any {
                self
            }
            fn __same(&self) -> Option<&dyn SameValue> {
                Some(self)
            }
        }
    )*};
}

/// A line's point a marker points at (Vico's `LineCartesianLayerMarkerTarget.Point`): its entry, where it is up
/// and down, its color.
///
/// Kotlin: `LineCartesianLayerMarkerTarget.Point`
#[derive(Clone, PartialEq, Debug, KotlinProperties)]
pub struct LineCartesianLayerMarkerTargetPoint {
    pub entry: LineCartesianLayerModelEntry,
    pub canvas_y: f32,
    pub color: Color,
}

/// The lines' points at an x (Vico's `LineCartesianLayerMarkerTarget`).
#[derive(Clone, PartialEq, Debug, KotlinProperties)]
pub struct LineCartesianLayerMarkerTarget {
    pub x: f64,
    pub canvas_x: f32,
    pub points: Vec<LineCartesianLayerMarkerTargetPoint>,
}

/// A column a marker points at (Vico's `ColumnCartesianLayerMarkerTarget.Column`): its entry, its end's y (its top,
/// a negative value's bottom), its color.
///
/// Kotlin: `ColumnCartesianLayerMarkerTarget.Column`
#[derive(Clone, PartialEq, Debug, KotlinProperties)]
pub struct ColumnCartesianLayerMarkerTargetColumn {
    pub entry: ColumnCartesianLayerModelEntry,
    pub canvas_y: f32,
    pub color: Color,
}

/// A stack's columns at an x (Vico's `ColumnCartesianLayerMarkerTarget`).
#[derive(Clone, PartialEq, Debug, KotlinProperties)]
pub struct ColumnCartesianLayerMarkerTarget {
    pub x: f64,
    pub canvas_x: f32,
    pub columns: Vec<ColumnCartesianLayerMarkerTargetColumn>,
}

/// A candle a marker points at (Vico's `CandlestickCartesianLayerMarkerTarget`): its entry, its model's key, where
/// its four prices are drawn and their colors.
#[derive(Clone, PartialEq, Debug, KotlinProperties)]
pub struct CandlestickCartesianLayerMarkerTarget {
    pub x: f64,
    pub canvas_x: f32,
    pub entry: CandlestickCartesianLayerModelEntry,
    pub model_key: SeriesKey,
    pub opening_canvas_y: f32,
    pub closing_canvas_y: f32,
    pub low_canvas_y: f32,
    pub high_canvas_y: f32,
    pub opening_color: Color,
    pub closing_color: Color,
    pub low_color: Color,
    pub high_color: Color,
}

targets!(LineCartesianLayerMarkerTarget, ColumnCartesianLayerMarkerTarget, CandlestickCartesianLayerMarkerTarget);

// ---- The marker ------------------------------------------------------------------------------------------------------

/// What points at the values at an x (Vico's `CartesianMarker`): [`remember_default_cartesian_marker`], or an app's
/// own. It draws under the layers and over them, and asks for room around them.
pub trait CartesianMarker {
    /// Draws what goes under the layers (nothing by default).
    fn draw_under_layers(
        &self,
        context: &mut CartesianDrawingContext<'_, '_>,
        targets: &[Rc<dyn CartesianMarkerTarget>],
    ) {
        let _ = (context, targets);
    }
    /// Draws what goes over the layers (nothing by default).
    fn draw_over_layers(
        &self,
        context: &mut CartesianDrawingContext<'_, '_>,
        targets: &[Rc<dyn CartesianMarkerTarget>],
    ) {
        let _ = (context, targets);
    }
    /// The room it needs around the layers (Vico's `updateLayerMargins`; none by default).
    fn update_layer_margins(
        &self,
        context: &CartesianMeasuringContext,
        layer_margins: &mut CartesianLayerMargins,
        layer_dimensions: &CartesianLayerDimensions,
        model: &CartesianChartModel,
    ) {
        let _ = (context, layer_margins, layer_dimensions, model);
    }
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

interface_eq!(CartesianMarker);

/// What is told when the marker shows, points elsewhere, and hides (Vico's `CartesianMarkerVisibilityListener`).
pub trait CartesianMarkerVisibilityListener {
    fn on_shown(&self, marker: &dyn CartesianMarker, targets: &[Rc<dyn CartesianMarkerTarget>]) {
        let _ = (marker, targets);
    }
    fn on_updated(&self, marker: &dyn CartesianMarker, targets: &[Rc<dyn CartesianMarkerTarget>]) {
        let _ = (marker, targets);
    }
    fn on_hidden(&self, marker: &dyn CartesianMarker) {
        let _ = marker;
    }
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

interface_eq!(CartesianMarkerVisibilityListener);

/// Where markers are always shown (Vico's `PersistentMarkerScope`): `marker at x`.
pub struct PersistentMarkerScope {
    pub(crate) markers: Vec<(f64, Rc<dyn CartesianMarker>)>,
}

impl PersistentMarkerScope {
    /// Shows `marker` at `x` (Vico's `marker at x`; another at the same x replaces it).
    pub fn at(&mut self, marker: &Rc<dyn CartesianMarker>, x: impl Into<SeriesValue>) {
        let x = x.into().to_double();
        self.markers.retain(|(at, _)| *at != x);
        self.markers.push((x, marker.clone()));
    }
}

// ---- Interactions and controllers ------------------------------------------------------------------------------------

/// What the user did on a chart (Vico's `Interaction`), where (px on the canvas). By this name in Rust: Compose's
/// `Interaction` (a press, a hover of an interaction source) is another.
///
/// Kotlin: `plyg.kompozr.vico.Interaction`
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum CartesianMarkerInteraction {
    Press(Offset),
    Tap(Offset),
    LongPress(Offset),
    Move(Offset),
    Release(Offset),
    Zoom(Offset),
    Enter(Offset),
    /// The pointer left, `is_in_bounds` whether it is still over the chart (another node took it).
    Exit(Offset, bool),
}

impl CartesianMarkerInteraction {
    /// Where.
    pub fn point(&self) -> Offset {
        match *self {
            CartesianMarkerInteraction::Press(p)
            | CartesianMarkerInteraction::Tap(p)
            | CartesianMarkerInteraction::LongPress(p)
            | CartesianMarkerInteraction::Move(p)
            | CartesianMarkerInteraction::Release(p)
            | CartesianMarkerInteraction::Zoom(p)
            | CartesianMarkerInteraction::Enter(p)
            | CartesianMarkerInteraction::Exit(p, _) => p,
        }
    }
}

/// What a marker stays with as the chart scrolls and zooms (Vico's `CartesianMarkerController.Lock`): its x, or
/// the place on the chart (the x under it then).
///
/// Kotlin: `CartesianMarkerController.Lock`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CartesianMarkerControllerLock {
    X,
    Position,
}

/// When the marker shows (Vico's `fun interface CartesianMarkerController`): [`remember_show_on_press`] (the
/// default), [`remember_show_on_hover`], [`remember_toggle_on_tap`], or an app's own — any closure
/// `(interaction, targets) -> bool` is a `should_show_marker`.
pub trait CartesianMarkerController {
    /// Whether long presses are told.
    fn accepts_long_press(&self) -> bool {
        true
    }
    /// What the marker stays with.
    fn lock(&self) -> CartesianMarkerControllerLock {
        CartesianMarkerControllerLock::X
    }
    /// Whether moves over a chart that doesn't scroll are consumed (a scroll around it doesn't get them).
    fn consume_move_events(&self) -> bool {
        false
    }
    /// Whether it acts on `interaction`, `targets` under it.
    fn should_accept_interaction(
        &self,
        interaction: &CartesianMarkerInteraction,
        targets: &[Rc<dyn CartesianMarkerTarget>],
    ) -> bool {
        let _ = (interaction, targets);
        true
    }
    /// Whether the marker shows after `interaction` it acted on.
    fn should_show_marker(
        &self,
        interaction: &CartesianMarkerInteraction,
        targets: &[Rc<dyn CartesianMarkerTarget>],
    ) -> bool;
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

interface_eq!(CartesianMarkerController);

impl<F: Fn(&CartesianMarkerInteraction, &[Rc<dyn CartesianMarkerTarget>]) -> bool> CartesianMarkerController for F {
    fn should_show_marker(
        &self,
        interaction: &CartesianMarkerInteraction,
        targets: &[Rc<dyn CartesianMarkerTarget>],
    ) -> bool {
        self(interaction, targets)
    }
}

/// Shown while pressed (Vico's `showOnPress`).
#[derive(Debug, Default)]
pub(crate) struct ShowOnPress {
    consume_move_events: bool,
    is_pressed: Cell<bool>,
}

impl PartialEq for ShowOnPress {
    fn eq(&self, o: &Self) -> bool {
        self.consume_move_events == o.consume_move_events && self.is_pressed == o.is_pressed
    }
}

impl CartesianMarkerController for ShowOnPress {
    fn accepts_long_press(&self) -> bool {
        false
    }
    fn lock(&self) -> CartesianMarkerControllerLock {
        CartesianMarkerControllerLock::Position
    }
    fn consume_move_events(&self) -> bool {
        self.consume_move_events
    }
    fn should_accept_interaction(
        &self,
        interaction: &CartesianMarkerInteraction,
        _: &[Rc<dyn CartesianMarkerTarget>],
    ) -> bool {
        match interaction {
            CartesianMarkerInteraction::Press(_) => {
                self.is_pressed.set(true);
                true
            }
            CartesianMarkerInteraction::Move(_) => self.is_pressed.get(),
            CartesianMarkerInteraction::Release(_) => {
                self.is_pressed.set(false);
                true
            }
            _ => false,
        }
    }
    fn should_show_marker(
        &self,
        interaction: &CartesianMarkerInteraction,
        _: &[Rc<dyn CartesianMarkerTarget>],
    ) -> bool {
        !matches!(interaction, CartesianMarkerInteraction::Release(_))
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// Shown while the pointer hovers over the chart (Vico's `showOnHover`).
#[derive(PartialEq, Debug, Default)]
struct ShowOnHover {
    is_hovering: Cell<bool>,
}

impl CartesianMarkerController for ShowOnHover {
    fn lock(&self) -> CartesianMarkerControllerLock {
        CartesianMarkerControllerLock::Position
    }
    fn should_accept_interaction(
        &self,
        interaction: &CartesianMarkerInteraction,
        _: &[Rc<dyn CartesianMarkerTarget>],
    ) -> bool {
        matches!(
            interaction,
            CartesianMarkerInteraction::Enter(_)
                | CartesianMarkerInteraction::Exit(..)
                | CartesianMarkerInteraction::Press(_)
                | CartesianMarkerInteraction::Move(_)
        )
    }
    fn should_show_marker(
        &self,
        interaction: &CartesianMarkerInteraction,
        targets: &[Rc<dyn CartesianMarkerTarget>],
    ) -> bool {
        match interaction {
            CartesianMarkerInteraction::Enter(_) => self.is_hovering.set(!targets.is_empty()),
            CartesianMarkerInteraction::Exit(_, in_bounds) => self.is_hovering.set(*in_bounds),
            _ => {}
        }
        self.is_hovering.get()
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// Shown by a tap, hidden by a tap on the same values (Vico's `toggleOnTap`).
#[derive(Default)]
struct ToggleOnTap {
    last_targets: RefCell<Option<Vec<Rc<dyn CartesianMarkerTarget>>>>,
}

impl PartialEq for ToggleOnTap {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl CartesianMarkerController for ToggleOnTap {
    fn accepts_long_press(&self) -> bool {
        false
    }
    fn should_accept_interaction(
        &self,
        interaction: &CartesianMarkerInteraction,
        targets: &[Rc<dyn CartesianMarkerTarget>],
    ) -> bool {
        matches!(interaction, CartesianMarkerInteraction::Tap(_)) && !targets.is_empty()
    }
    fn should_show_marker(&self, _: &CartesianMarkerInteraction, targets: &[Rc<dyn CartesianMarkerTarget>]) -> bool {
        let mut last = self.last_targets.borrow_mut();
        let show = !last.as_deref().is_some_and(|last| same_targets(last, targets));
        *last = show.then(|| targets.to_vec());
        show
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// Shows the marker while the chart is pressed, at the x under the pointer as it moves (Vico's
/// `CartesianMarkerController.rememberShowOnPress`): the default. `consume_move_events`: a chart that doesn't scroll
/// keeps the moves from a scroll around it.
///
/// Kotlin: `CartesianMarkerController.rememberShowOnPress(consumeMoveEvents: Boolean = false)`
#[kompozable]
pub fn remember_show_on_press(#[default(false)] consume_move_events: bool) -> Rc<dyn CartesianMarkerController> {
    remember_keyed(consume_move_events, move || -> Rc<dyn CartesianMarkerController> {
        Rc::new(ShowOnPress { consume_move_events, is_pressed: Cell::new(false) })
    })
}

/// Shows the marker while a mouse hovers over the chart (Vico's `CartesianMarkerController.rememberShowOnHover`).
///
/// Kotlin: `CartesianMarkerController.rememberShowOnHover()`
#[kompozable]
pub fn remember_show_on_hover() -> Rc<dyn CartesianMarkerController> {
    remember(|| -> Rc<dyn CartesianMarkerController> { Rc::new(ShowOnHover::default()) })
}

/// Shows the marker at the values tapped, hides it by a tap on them again (Vico's
/// `CartesianMarkerController.rememberToggleOnTap`).
///
/// Kotlin: `CartesianMarkerController.rememberToggleOnTap()`
#[kompozable]
pub fn remember_toggle_on_tap() -> Rc<dyn CartesianMarkerController> {
    remember(|| -> Rc<dyn CartesianMarkerController> { Rc::new(ToggleOnTap::default()) })
}

/// The targets under the pointer at `point_x`: all where they are drawn at one x, else the nearest alone and its
/// index among them (Vico's `narrowMarkerTargets`).
pub(crate) fn narrow_marker_targets(
    targets: Vec<Rc<dyn CartesianMarkerTarget>>,
    point_x: f32,
) -> (Vec<Rc<dyn CartesianMarkerTarget>>, Option<usize>) {
    const TOLERANCE: f32 = 0.5;
    let (min, max) =
        targets.iter().map(|t| t.canvas_x()).fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), x| (a.min(x), b.max(x)));
    if targets.is_empty() || max - min <= TOLERANCE {
        return (targets, None);
    }
    let distance = |t: &Rc<dyn CartesianMarkerTarget>| (t.canvas_x() - point_x).abs();
    let closest = (0..targets.len()).min_by(|&a, &b| distance(&targets[a]).total_cmp(&distance(&targets[b])));
    let closest = closest.expect("a target");
    (vec![targets[closest].clone()], Some(closest))
}
