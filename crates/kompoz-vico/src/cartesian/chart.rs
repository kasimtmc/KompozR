//! The chart: its layers between its axes, laid out and drawn.

use crate::cartesian::axis::{AxisFrame, AxisPositionHorizontal, AxisPositionVertical, HorizontalAxis, VerticalAxis};
use crate::cartesian::context::{
    CartesianDrawingContext, CartesianLayerDimensions, CartesianLayerMargins, CartesianLayerPadding,
    CartesianMeasuringContext,
};
use crate::cartesian::data::{CartesianChartModel, CartesianChartRanges, CartesianLayerModel};
use crate::cartesian::decoration::Decoration;
use crate::cartesian::fading_edges::FadingEdges;
use crate::cartesian::layer::CartesianLayer;
use crate::cartesian::marker::{
    CartesianMarker, CartesianMarkerController, CartesianMarkerControllerLock, CartesianMarkerTarget,
    CartesianMarkerVisibilityListener, PersistentMarkerScope, narrow_marker_targets, remember_show_on_press,
    same_targets,
};
use crate::cartesian::scroll::VicoScrollState;
use crate::cartesian::zoom::{Laid, VicoZoomState};
use crate::common::{ExtraLambda, ExtraStore, Lambda, Legend, extra_lambda, remember_equal, x_key};
use kompoz_graphics::{Offset, Rect, Size};
use kompoz_runtime::kompozable;
use kompoz_ui::draw::{DrawScope, Paint};
use std::any::Any;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// What the layers drew that a marker may point at, by x.
pub(crate) type MarkerTargets = BTreeMap<i64, (f64, Vec<Rc<dyn CartesianMarkerTarget>>)>;

/// What adds the persistent markers (Kotlin's `PersistentMarkerScope.(ExtraStore) -> Unit`).
type PersistentMarkers = Lambda<dyn Fn(&mut PersistentMarkerScope, &ExtraStore)>;

/// A chart (Vico's `CartesianChart`): its layers, drawn in order, and its axes. [`remember_cartesian_chart`]; a
/// [`CartesianChartHost`](crate::CartesianChartHost) shows it with data. Cloning is cheap.
#[derive(Clone, Debug)]
pub struct CartesianChart {
    parts: Rc<ChartParts>,
}

#[derive(Debug)]
struct ChartParts {
    layers: Vec<Rc<dyn CartesianLayer>>,
    start_axis: Option<VerticalAxis>,
    top_axis: Option<HorizontalAxis>,
    end_axis: Option<VerticalAxis>,
    bottom_axis: Option<HorizontalAxis>,
    marker: Option<Rc<dyn CartesianMarker>>,
    marker_visibility_listener: Option<Rc<dyn CartesianMarkerVisibilityListener>>,
    layer_padding: ExtraLambda<CartesianLayerPadding>,
    legend: Option<Rc<dyn Legend>>,
    fading_edges: Option<FadingEdges>,
    decorations: Vec<Rc<dyn Decoration>>,
    persistent_markers: Option<PersistentMarkers>,
    get_x_step: Lambda<dyn Fn(&CartesianChartModel, f64, f64) -> f64>,
    marker_controller: Rc<dyn CartesianMarkerController>,
}

impl PartialEq for ChartParts {
    fn eq(&self, o: &Self) -> bool {
        self.layers == o.layers
            && self.start_axis == o.start_axis
            && self.top_axis == o.top_axis
            && self.end_axis == o.end_axis
            && self.bottom_axis == o.bottom_axis
            && self.marker == o.marker
            && self.marker_visibility_listener == o.marker_visibility_listener
            && self.layer_padding == o.layer_padding
            && self.legend == o.legend
            && self.fading_edges == o.fading_edges
            && self.decorations == o.decorations
            && self.persistent_markers == o.persistent_markers
            && self.get_x_step == o.get_x_step
            && *self.marker_controller == *o.marker_controller
    }
}

/// Where a host's marker is (Vico's `markerX` and `markerSeriesIndex`): the x it points at and which of the targets
/// there, where only one; the pointer's place, where it stays as the chart scrolls and zooms.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct MarkerAt {
    pub x: f64,
    pub index: Option<usize>,
    pub point: Offset,
}

/// What a drawing left for the gestures: where the values are.
#[derive(Clone)]
pub(crate) struct Drawn {
    pub context: CartesianMeasuringContext,
    /// As zoomed.
    pub dimensions: CartesianLayerDimensions,
    pub bounds: Rect,
    pub scroll: f32,
    pub targets: Rc<MarkerTargets>,
}

impl Drawn {
    /// The targets at the x nearest the pointer's, narrowed to the nearest one where they are apart, and its index
    /// (Vico's `getMarkerTargets` and `narrowMarkerTargets`).
    pub(crate) fn targets_at(&self, point: Offset) -> (Vec<Rc<dyn CartesianMarkerTarget>>, Option<usize>) {
        let x = self.context.pointer_position_to_x(point.x, &self.dimensions, self.bounds, self.scroll);
        let visible = self.context.visible_x_range(&self.dimensions, self.bounds, self.scroll);
        if !visible.contains(&x) {
            return (Vec::new(), None);
        }
        let nearest = self.targets.values().min_by(|a, b| (a.0 - x).abs().total_cmp(&(b.0 - x).abs()));
        match nearest {
            Some((_, targets)) => narrow_marker_targets(targets.clone(), point.x),
            None => (Vec::new(), None),
        }
    }
}

/// What a host gives a drawing: its states and its marker's place, and what keeps the targets the marker was shown
/// at (for the visibility listener).
pub(crate) struct View<'v> {
    pub scroll_state: &'v VicoScrollState,
    pub zoom_state: &'v VicoZoomState,
    pub marker: Option<MarkerAt>,
    pub shown: &'v RefCell<Option<Vec<Rc<dyn CartesianMarkerTarget>>>>,
}

impl PartialEq for CartesianChart {
    fn eq(&self, o: &Self) -> bool {
        Rc::ptr_eq(&self.parts, &o.parts) || self.parts == o.parts
    }
}

/// What a chart's layers and axes ask for, before its size is known.
#[derive(Default)]
struct Measured {
    dimensions: CartesianLayerDimensions,
    margins: CartesianLayerMargins,
    start: AxisFrame,
    top: AxisFrame,
    end: AxisFrame,
    bottom: AxisFrame,
}

impl CartesianChart {
    pub fn layers(&self) -> Vec<Rc<dyn CartesianLayer>> {
        self.parts.layers.clone()
    }
    pub fn start_axis(&self) -> Option<VerticalAxis> {
        self.parts.start_axis.clone()
    }
    pub fn top_axis(&self) -> Option<HorizontalAxis> {
        self.parts.top_axis.clone()
    }
    pub fn end_axis(&self) -> Option<VerticalAxis> {
        self.parts.end_axis.clone()
    }
    pub fn bottom_axis(&self) -> Option<HorizontalAxis> {
        self.parts.bottom_axis.clone()
    }

    pub fn marker(&self) -> Option<Rc<dyn CartesianMarker>> {
        self.parts.marker.clone()
    }
    pub fn marker_visibility_listener(&self) -> Option<Rc<dyn CartesianMarkerVisibilityListener>> {
        self.parts.marker_visibility_listener.clone()
    }
    pub fn legend(&self) -> Option<Rc<dyn Legend>> {
        self.parts.legend.clone()
    }
    pub fn fading_edges(&self) -> Option<FadingEdges> {
        self.parts.fading_edges.clone()
    }
    pub fn decorations(&self) -> Vec<Rc<dyn Decoration>> {
        self.parts.decorations.clone()
    }
    pub fn marker_controller(&self) -> Rc<dyn CartesianMarkerController> {
        self.parts.marker_controller.clone()
    }

    /// The markers always shown, by x (Vico's `persistentMarkerMap`).
    fn persistent_markers(&self, extra_store: &ExtraStore) -> Vec<(f64, Rc<dyn CartesianMarker>)> {
        let Some(add) = &self.parts.persistent_markers else { return Vec::new() };
        let mut scope = PersistentMarkerScope { markers: Vec::new() };
        (add.f)(&mut scope, extra_store);
        scope.markers
    }

    /// Readies each layer's animation to `model`'s data (Vico's `prepareForTransformation`): none for no data.
    pub(crate) fn prepare_for_transformation(
        &self,
        model: Option<&CartesianChartModel>,
        extra_store: &mut ExtraStore,
        ranges: &CartesianChartRanges,
    ) {
        let with: Vec<(&dyn CartesianLayer, Option<&dyn CartesianLayerModel>)> = match model {
            Some(model) => {
                let with = self.layers_with_models(model);
                self.parts
                    .layers
                    .iter()
                    .map(|layer| {
                        let model = with.iter().find(|(l, _)| std::ptr::addr_eq(*l, &**layer)).map(|(_, m)| *m);
                        (&**layer, model)
                    })
                    .collect()
            }
            None => self.parts.layers.iter().map(|l| (&**l, None)).collect(),
        };
        for (layer, model) in with {
            layer.prepare_for_transformation(model, ranges, extra_store);
        }
    }

    /// Puts each layer's drawing model `fraction` of the way in `extra_store` (Vico's `transform`).
    pub(crate) fn transform_layers(&self, extra_store: &mut ExtraStore, fraction: f32) {
        for layer in &self.parts.layers {
            layer.transform(extra_store, fraction);
        }
    }

    pub(crate) fn layer_padding(&self, extra_store: &ExtraStore) -> CartesianLayerPadding {
        (self.parts.layer_padding.f)(extra_store)
    }

    /// Each layer with its model: the first one of its kind that no layer before it took.
    fn layers_with_models<'a>(
        &'a self,
        model: &'a CartesianChartModel,
    ) -> Vec<(&'a dyn CartesianLayer, &'a dyn CartesianLayerModel)> {
        let mut models: Vec<&dyn CartesianLayerModel> = model.models().iter().map(|m| &**m).collect();
        let mut with = Vec::new();
        for layer in &self.parts.layers {
            if let Some(i) = models.iter().position(|m| layer.accepts(*m)) {
                with.push((&**layer, models.remove(i)));
            }
        }
        with
    }

    /// The values it draws of `model`.
    #[track_caller]
    pub(crate) fn ranges(&self, model: &CartesianChartModel) -> CartesianChartRanges {
        let mut ranges = CartesianChartRanges::default();
        for (layer, model) in self.layers_with_models(model) {
            layer.update_chart_ranges(&mut ranges, model);
        }
        ranges.x_step = (self.parts.get_x_step.f)(model, ranges.min_x, ranges.max_x);
        assert!(
            ranges.x_step > 0.0 && ranges.x_step.is_finite(),
            "kompoz: rememberCartesianChart: `getXStep` must return a positive value"
        );
        ranges
    }

    fn measure(&self, context: &CartesianMeasuringContext) -> Measured {
        let mut m = Measured::default();
        let layers = self.layers_with_models(&context.model);
        for (layer, model) in &layers {
            layer.update_dimensions(context, &mut m.dimensions, *model);
        }
        // (however little apart: the x-values have places of their own)
        m.dimensions.ensure_values_at_least(1.0, 0.0, 0.0, 0.0, 0.0);
        let horizontal = [(&self.parts.top_axis, &mut m.top), (&self.parts.bottom_axis, &mut m.bottom)];
        for axis in horizontal.iter().filter_map(|(axis, _)| axis.as_ref()) {
            axis.update_layer_dimensions(context, &mut m.dimensions);
        }
        for (layer, model) in &layers {
            layer.update_layer_margins(context, &mut m.margins, &m.dimensions, *model);
        }
        for (axis, frame) in [(&self.parts.start_axis, &mut m.start), (&self.parts.end_axis, &mut m.end)] {
            if let Some(axis) = axis {
                axis.update_layer_margins(context, frame, &mut m.margins);
            }
        }
        for (axis, frame) in horizontal {
            if let Some(axis) = axis {
                axis.update_layer_margins(context, frame, &mut m.margins, &m.dimensions);
            }
        }
        if let Some(marker) = &self.parts.marker {
            marker.update_layer_margins(context, &mut m.margins, &m.dimensions, &context.model);
        }
        for (_, marker) in self.persistent_markers(&context.model.extra_store()) {
            marker.update_layer_margins(context, &mut m.margins, &m.dimensions, &context.model);
        }
        m
    }

    /// Its legend's height for the canvas's width.
    fn legend_height(&self, context: &CartesianMeasuringContext) -> f32 {
        self.parts.legend.as_ref().map_or(0.0, |legend| legend.get_height(context, context.canvas_size.width))
    }

    fn measure_horizontal(&self, context: &CartesianMeasuringContext, m: &mut Measured, canvas_height: f32) {
        let height = (canvas_height - m.margins.vertical()).max(0.0);
        for (axis, frame) in [(&self.parts.start_axis, &mut m.start), (&self.parts.end_axis, &mut m.end)] {
            if let Some(axis) = axis {
                axis.update_horizontal_layer_margins(context, frame, &mut m.margins, height);
            }
        }
    }

    /// The height its axes, lines, markers and legend need besides the layers' area (Vico's `getVerticalExtras`).
    pub(crate) fn vertical_extras(&self, context: &CartesianMeasuringContext) -> f32 {
        self.measure(context).margins.vertical() + self.legend_height(context)
    }

    /// The width of its content as it would be scrolled, its axes' in.
    pub(crate) fn natural_width(&self, context: &CartesianMeasuringContext) -> f32 {
        let mut m = self.measure(context);
        self.measure_horizontal(context, &mut m, context.canvas_size.height);
        m.dimensions.get_content_width(context) + m.margins.horizontal()
    }

    /// Lays it out on the canvas and draws it, scrolled and zoomed as its host's states say (Vico's `prepare` and
    /// `draw`): what it drew for the gestures, none where its layers have no room.
    pub(crate) fn draw(
        &self,
        context: &CartesianMeasuringContext,
        scope: &mut DrawScope<'_>,
        view: &View<'_>,
    ) -> Option<Drawn> {
        let mut m = self.measure(context);
        let Size { width, height, .. } = context.canvas_size;
        let legend_height = self.legend_height(context);
        self.measure_horizontal(context, &mut m, height - legend_height);
        let ltr = context.is_ltr();
        let layer = Rect {
            left: m.margins.get_left(ltr),
            top: m.margins.top,
            right: width - m.margins.get_right(ltr),
            bottom: height - m.margins.bottom - legend_height,
        };
        if let Some(legend) = &self.parts.legend {
            let top = layer.bottom + m.margins.bottom;
            legend.set_bounds(0.0, top, width, top + legend_height);
        }
        if layer.is_empty() {
            return None;
        }
        self.place_axes(&mut m, layer, Size::new(width, height - legend_height), ltr);
        view.zoom_state.update(Laid { context: context.clone(), dimensions: m.dimensions, bounds: layer });
        let zoom = view.zoom_state.value();
        let dimensions = m.dimensions.zoomed(zoom);
        view.scroll_state.update(context, layer, &dimensions);
        let scroll = view.scroll_state.value();
        let mut context = CartesianDrawingContext {
            measuring: context,
            scope,
            layer_bounds: layer,
            layer_dimensions: dimensions,
            scroll,
            zoom,
            marker_targets: BTreeMap::new(),
        };
        self.draw_parts(&mut context, &m, view);
        Some(Drawn {
            context: context.measuring.clone(),
            dimensions,
            bounds: layer,
            scroll,
            targets: Rc::new(std::mem::take(&mut context.marker_targets)),
        })
    }

    /// The targets the marker points at (Vico's `getMarkerTargets(x, seriesIndex)`): at the pointer's place where
    /// the marker stays there, and the visibility listener told what changed.
    fn marker_targets(
        &self,
        context: &CartesianDrawingContext<'_, '_>,
        view: &View<'_>,
    ) -> Vec<Rc<dyn CartesianMarkerTarget>> {
        let Some(marker) = &self.parts.marker else { return Vec::new() };
        let targets = match view.marker {
            None => Vec::new(),
            Some(at) if self.parts.marker_controller.lock() == CartesianMarkerControllerLock::Position => {
                let drawn = Drawn {
                    context: context.measuring.clone(),
                    dimensions: context.layer_dimensions,
                    bounds: context.layer_bounds,
                    scroll: context.scroll,
                    targets: Rc::new(context.marker_targets.clone()),
                };
                drawn.targets_at(at.point).0
            }
            Some(at) => match context.marker_targets.get(&x_key(at.x)) {
                None => Vec::new(),
                Some((_, all)) => match at.index {
                    Some(i) => all.get(i).cloned().into_iter().collect(),
                    None => all.clone(),
                },
            },
        };
        let mut shown = view.shown.borrow_mut();
        if let Some(listener) = &self.parts.marker_visibility_listener {
            match (&*shown, targets.is_empty()) {
                (Some(_), true) => listener.on_hidden(&**marker),
                (None, false) => listener.on_shown(&**marker, &targets),
                (Some(before), false) if !same_targets(before, &targets) => listener.on_updated(&**marker, &targets),
                _ => {}
            }
        }
        *shown = (!targets.is_empty()).then(|| targets.clone());
        targets
    }

    /// Each axis beside the layers' area, and kept off the others.
    fn place_axes(&self, m: &mut Measured, layer: Rect, canvas: Size, ltr: bool) {
        let left = Rect { left: 0.0, right: layer.left, ..layer };
        let right = Rect { left: layer.right, right: canvas.width, ..layer };
        (m.start.bounds, m.end.bounds) = if ltr { (left, right) } else { (right, left) };
        m.top.bounds = Rect { top: 0.0, bottom: layer.top, ..layer };
        m.bottom.bounds = Rect { top: layer.bottom, bottom: canvas.height, ..layer };
        let there = [
            self.parts.start_axis.is_some(),
            self.parts.top_axis.is_some(),
            self.parts.end_axis.is_some(),
            self.parts.bottom_axis.is_some(),
        ];
        let frames = [&mut m.start, &mut m.top, &mut m.end, &mut m.bottom];
        let bounds = frames.each_ref().map(|f| f.bounds);
        for (i, frame) in frames.into_iter().enumerate() {
            frame.restricted = (0..4).filter(|&o| o != i && there[o]).map(|o| bounds[o]).collect();
        }
    }

    fn draw_parts(&self, context: &mut CartesianDrawingContext<'_, '_>, m: &Measured, view: &View<'_>) {
        let vertical: Vec<(&VerticalAxis, &AxisFrame)> =
            [(&self.parts.start_axis, &m.start), (&self.parts.end_axis, &m.end)]
                .into_iter()
                .filter_map(|(axis, frame)| axis.as_ref().map(|a| (a, frame)))
                .collect();
        let horizontal: Vec<(&HorizontalAxis, &AxisFrame)> =
            [(&self.parts.top_axis, &m.top), (&self.parts.bottom_axis, &m.bottom)]
                .into_iter()
                .filter_map(|(axis, frame)| axis.as_ref().map(|a| (a, frame)))
                .collect();
        let lines: Vec<Rect> = vertical.iter().map(|(axis, frame)| axis.line_bounds(context, frame)).collect();
        let fading_edges = self.parts.fading_edges.as_ref();
        if fading_edges.is_some() {
            let size = context.canvas_size;
            context.scope.canvas().save_layer(Rect::new(0.0, 0.0, size.width, size.height), &Paint::default());
        }
        for decoration in &self.parts.decorations {
            decoration.draw_under_layers(context);
        }
        for (axis, frame) in &vertical {
            axis.draw_under_layers(context, frame);
        }
        for (axis, frame) in &horizontal {
            axis.draw_under_layers(context, frame, &lines);
        }
        for (layer, model) in self.layers_with_models(&context.measuring.model) {
            layer.draw(context, model);
        }
        let persistent: Vec<(Rc<dyn CartesianMarker>, Vec<Rc<dyn CartesianMarkerTarget>>)> = self
            .persistent_markers(&context.extra_store)
            .into_iter()
            .filter_map(|(x, marker)| context.marker_targets.get(&x_key(x)).map(|(_, t)| (marker, t.clone())))
            .collect();
        for (marker, targets) in &persistent {
            marker.draw_under_layers(context, targets);
        }
        let targets = self.marker_targets(context, view);
        let marker = self.parts.marker.as_ref().filter(|_| !targets.is_empty());
        if let Some(marker) = marker {
            marker.draw_under_layers(context, &targets);
        }
        if let Some(fading_edges) = fading_edges {
            fading_edges.draw(context);
            context.scope.canvas().restore();
        }
        for (axis, frame) in &vertical {
            axis.draw_over_layers(context, frame);
        }
        for (axis, frame) in &horizontal {
            axis.draw_over_layers(context, frame, &lines);
        }
        for decoration in &self.parts.decorations {
            decoration.draw_over_layers(context);
        }
        for (marker, targets) in &persistent {
            marker.draw_over_layers(context, targets);
        }
        if let Some(legend) = &self.parts.legend {
            legend.draw(&mut context.drawing());
        }
        if let Some(marker) = marker {
            marker.draw_over_layers(context, &targets);
        }
    }
}

/// A chart remembered for its values (Vico's `rememberCartesianChart`): `layers` over one another, each the data of its
/// kind; the axes it has; `marker`, shown as `marker_controller` says (while pressed by default), and what is told
/// when it shows and hides; `layer_padding` at the content's ends; `legend` under it; `fading_edges` where the content
/// scrolls on; `decorations` over the layers; `persistent_markers`, markers always shown at given x-values;
/// `get_x_step(model, min_x, max_x)`, how far apart the x-values are (the greatest common divisor of the differences
/// between the data's, by default).
///
/// Kotlin: `rememberCartesianChart(vararg layers: CartesianLayer, startAxis: VerticalAxis? = null, topAxis: HorizontalAxis? = null, endAxis: VerticalAxis? = null, bottomAxis: HorizontalAxis? = null, marker: CartesianMarker? = null, markerVisibilityListener: CartesianMarkerVisibilityListener? = null, layerPadding: (ExtraStore) -> CartesianLayerPadding = { CartesianLayerPadding() }, legend: Legend? = null, fadingEdges: FadingEdges? = null, decorations: List<Decoration> = emptyList(), persistentMarkers: (PersistentMarkerScope.(ExtraStore) -> Unit)? = null, getXStep: (CartesianChartModel, Double, Double) -> Double = …, markerController: CartesianMarkerController = CartesianMarkerController.rememberShowOnPress())`
#[kompozable]
pub fn remember_cartesian_chart(
    layers: Vec<Rc<dyn CartesianLayer>>,
    #[default(None)] start_axis: Option<VerticalAxis>,
    #[default(None)] top_axis: Option<HorizontalAxis>,
    #[default(None)] end_axis: Option<VerticalAxis>,
    #[default(None)] bottom_axis: Option<HorizontalAxis>,
    #[default(None)] marker: Option<Rc<dyn CartesianMarker>>,
    #[default(None)] marker_visibility_listener: Option<Rc<dyn CartesianMarkerVisibilityListener>>,
    #[default(|_: &ExtraStore| CartesianLayerPadding::default())] layer_padding: impl Fn(
        &ExtraStore,
    ) -> CartesianLayerPadding
    + 'static,
    #[default(None)] legend: Option<Rc<dyn Legend>>,
    #[default(None)] fading_edges: Option<FadingEdges>,
    #[default(Vec::new())] decorations: Vec<Rc<dyn Decoration>>,
    #[default(None)] persistent_markers: Option<Rc<dyn Fn(&mut PersistentMarkerScope, &ExtraStore)>>,
    #[default(|model: &CartesianChartModel, min_x: f64, _: f64| CartesianChartRanges::default_x_step(model, min_x))]
    get_x_step: impl Fn(&CartesianChartModel, f64, f64) -> f64 + 'static,
    #[default(remember_show_on_press())] marker_controller: Rc<dyn CartesianMarkerController>,
) -> CartesianChart {
    let vertical = |axis: &Option<VerticalAxis>, position, what| {
        assert!(axis.as_ref().is_none_or(|a| a.position == position), "kompoz: rememberCartesianChart: {what}");
    };
    vertical(&start_axis, AxisPositionVertical::Start, "startAxis is a VerticalAxis.rememberStart");
    vertical(&end_axis, AxisPositionVertical::End, "endAxis is a VerticalAxis.rememberEnd");
    let horizontal = |axis: &Option<HorizontalAxis>, position, what| {
        assert!(axis.as_ref().is_none_or(|a| a.position == position), "kompoz: rememberCartesianChart: {what}");
    };
    horizontal(&top_axis, AxisPositionHorizontal::Top, "topAxis is a HorizontalAxis.rememberTop");
    horizontal(&bottom_axis, AxisPositionHorizontal::Bottom, "bottomAxis is a HorizontalAxis.rememberBottom");
    remember_equal(CartesianChart {
        parts: Rc::new(ChartParts {
            layers,
            start_axis,
            top_axis,
            end_axis,
            bottom_axis,
            marker,
            marker_visibility_listener,
            layer_padding: extra_lambda(layer_padding),
            legend,
            fading_edges,
            decorations,
            persistent_markers: persistent_markers.map(|f| Lambda::new::<PersistentMarkers>(f, None)),
            get_x_step: x_step_lambda(get_x_step),
            marker_controller,
        }),
    })
}

fn x_step_lambda<F: Fn(&CartesianChartModel, f64, f64) -> f64 + 'static>(
    f: F,
) -> Lambda<dyn Fn(&CartesianChartModel, f64, f64) -> f64> {
    let pointer = (&f as &dyn Any).downcast_ref::<fn(&CartesianChartModel, f64, f64) -> f64>().map(|f| *f as usize);
    Lambda::new::<F>(Rc::new(f), pointer)
}
