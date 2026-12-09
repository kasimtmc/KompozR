//! Candles: each x's opening, closing, low and high prices.

use super::line::update_ranges;
use super::{CartesianLayer, entries_in_view, save_opacity};
use crate::cartesian::axis::AxisPositionVertical;
use crate::cartesian::context::{CartesianDrawingContext, CartesianLayerDimensions, CartesianMeasuringContext};
use crate::cartesian::data::{
    CandlestickCartesianLayerDrawingModel, CandlestickCartesianLayerDrawingModelEntry, CandlestickCartesianLayerModel,
    CandlestickCartesianLayerModelEntry, CartesianChartRanges, CartesianLayerDrawingModelInterpolator,
    CartesianLayerModel, CartesianLayerRangeProvider, Change, ChartYRange, DrawingEntries, auto_range_provider,
    candlestick_drawing_model_interpolator,
};
use crate::cartesian::marker::CandlestickCartesianLayerMarkerTarget;
use crate::common::{
    ExtraStore, ExtraStoreKey, LineComponent, SameValue, VicoFill, interface_eq, parts_eq, remember_equal, vico_theme,
};
use kompoz_graphics::{Color, Dp, RectangleShape};
use kompoz_runtime::{KotlinProperties, kompozable, named, remember};
use kompoz_ui::graphics_context::ClipOp;
use std::rc::Rc;
use std::sync::Arc;

/// A candle's body thickness by default.
const BodyThickness: Dp = Dp(8.0);
/// A wick's thickness.
const WickThickness: Dp = Dp(1.0);
/// A hollow candle's outline.
const HollowStrokeThickness: Dp = Dp(1.0);

// ---- Candles ---------------------------------------------------------------------------------------------------------

/// A candle's body and wicks (Vico's `CandlestickCartesianLayer.Candle`).
///
/// Kotlin: `CandlestickCartesianLayer.Candle`
#[derive(Clone, PartialEq, Debug, KotlinProperties)]
pub struct Candle {
    pub body: LineComponent,
    pub top_wick: LineComponent,
    pub bottom_wick: LineComponent,
}

/// A candle: `body`, and wicks like it (its stroke's color, or its fill's) by default.
///
/// Kotlin: `CandlestickCartesianLayer.Candle(body: LineComponent, topWick: LineComponent = body.asWick(), bottomWick: LineComponent = topWick)`
#[named(type)]
pub fn Candle(
    body: LineComponent,
    #[default(as_wick(body))] top_wick: LineComponent,
    #[default(top_wick.clone())] bottom_wick: LineComponent,
) -> Candle {
    Candle { body, top_wick, bottom_wick }
}

/// A wick of `body`: its stroke's fill (or its fill), 1 dp thick, a rectangle without a stroke (Vico's
/// `LineComponent.asWick`).
///
/// Kotlin: `LineComponent.asWick()`
pub fn as_wick(body: &LineComponent) -> LineComponent {
    let fill = if body.stroke_fill == VicoFill::Transparent { body.fill.clone() } else { body.stroke_fill.clone() };
    LineComponent {
        fill,
        thickness: WickThickness,
        shape: Arc::new(RectangleShape),
        stroke_fill: VicoFill::Transparent,
        stroke_thickness: Dp(0.0),
        ..body.clone()
    }
}

/// `component` in `color`: its fill and stroke fill, where they aren't transparent.
fn component_in(component: &LineComponent, color: Color) -> LineComponent {
    let of = |fill: &VicoFill| if *fill == VicoFill::Transparent { fill.clone() } else { VicoFill::from(color) };
    LineComponent { fill: of(&component.fill), stroke_fill: of(&component.stroke_fill), ..component.clone() }
}

/// What a component looks like to a marker: its fill's color, or its stroke's where it is hollow.
fn solid_or_stroke_color(component: &LineComponent) -> Color {
    if component.fill == VicoFill::Transparent { component.stroke_fill.color } else { component.fill.color }
}

impl Candle {
    /// This in `color` (Vico's `Candle.copyWithColor`): its parts' fills and strokes that aren't transparent.
    pub fn copy_with_color(&self, color: Color) -> Candle {
        Candle {
            body: component_in(&self.body, color),
            top_wick: component_in(&self.top_wick, color),
            bottom_wick: component_in(&self.bottom_wick, color),
        }
    }
}

/// A candle filled with `color`, `thickness` wide (Vico's `Candle.sharpFilledCandle`).
///
/// Kotlin: `CandlestickCartesianLayer.Candle.sharpFilledCandle(color: Color, thickness: Dp = 8.dp)`
#[named]
pub fn sharp_filled_candle(color: Color, #[default(BodyThickness)] thickness: Dp) -> Candle {
    let body = LineComponent { thickness, ..LineComponent(VicoFill::from(color)) };
    Candle { top_wick: as_wick(&body), bottom_wick: as_wick(&body), body }
}

/// A hollow candle outlined in `color`, `thickness` wide (Vico's `Candle.sharpHollowCandle`).
///
/// Kotlin: `CandlestickCartesianLayer.Candle.sharpHollowCandle(color: Color, thickness: Dp = 8.dp, strokeThickness: Dp = 1.dp)`
#[named]
pub fn sharp_hollow_candle(
    color: Color,
    #[default(BodyThickness)] thickness: Dp,
    #[default(HollowStrokeThickness)] stroke_thickness: Dp,
) -> Candle {
    let body = LineComponent {
        thickness,
        stroke_fill: VicoFill::from(color),
        stroke_thickness,
        ..LineComponent(VicoFill::Transparent)
    };
    Candle { top_wick: as_wick(&body), bottom_wick: as_wick(&body), body }
}

// ---- Providers -------------------------------------------------------------------------------------------------------

/// Which candle a price has (Vico's `CandlestickCartesianLayer.CandleProvider`): by its change
/// ([`remember_absolute_candle_provider`], [`remember_absolute_relative_candle_provider`]), or an app's own.
///
/// Kotlin: `CandlestickCartesianLayer.CandleProvider`
pub trait CandleProvider {
    fn get_candle(&self, entry: &CandlestickCartesianLayerModelEntry, extra_store: &ExtraStore) -> Candle;
    /// The widest one: room is made for it.
    fn get_widest_candle(&self, extra_store: &ExtraStore) -> Candle;
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

interface_eq!(CandleProvider);

fn widest<'a>(candles: impl IntoIterator<Item = &'a Candle>) -> Candle {
    let mut candles = candles.into_iter();
    let first = candles.next().expect("a candle");
    candles.fold(first, |a, b| if b.body.thickness.0 > a.body.thickness.0 { b } else { a }).clone()
}

#[derive(PartialEq, Debug)]
struct AbsoluteCandleProvider {
    bullish: Candle,
    neutral: Candle,
    bearish: Candle,
}

impl CandleProvider for AbsoluteCandleProvider {
    fn get_candle(&self, entry: &CandlestickCartesianLayerModelEntry, _: &ExtraStore) -> Candle {
        match entry.absolute_change {
            Change::Bullish => self.bullish.clone(),
            Change::Neutral => self.neutral.clone(),
            Change::Bearish => self.bearish.clone(),
        }
    }
    fn get_widest_candle(&self, _: &ExtraStore) -> Candle {
        widest([&self.bullish, &self.neutral, &self.bearish])
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// Candles by the change from the opening to the closing (Vico's `CandleProvider.absolute`).
///
/// Kotlin: `CandlestickCartesianLayer.CandleProvider.absolute(bullish: CandlestickCartesianLayer.Candle, neutral: CandlestickCartesianLayer.Candle = bullish.copyWithColor(...), bearish: CandlestickCartesianLayer.Candle = bullish.copyWithColor(...))`
#[named]
pub fn absolute_candle_provider(
    bullish: Candle,
    #[default(bullish.copy_with_color(Color::Gray))] neutral: Candle,
    #[default(bullish.copy_with_color(Color::Red))] bearish: Candle,
) -> Rc<dyn CandleProvider> {
    Rc::new(AbsoluteCandleProvider { bullish, neutral, bearish })
}

/// Candles by the change from the opening to the closing, in the theme's colors by default (Vico's compose
/// `CandleProvider.absolute()`): filled ones.
///
/// Kotlin: `CandlestickCartesianLayer.CandleProvider.rememberAbsolute(bullish: CandlestickCartesianLayer.Candle = …, neutral: CandlestickCartesianLayer.Candle = …, bearish: CandlestickCartesianLayer.Candle = …)`
#[kompozable]
pub fn remember_absolute_candle_provider(
    #[default(sharp_filled_candle(vico_theme().candlestick_cartesian_layer_colors.bullish))] bullish: Candle,
    #[default(bullish.copy_with_color(vico_theme().candlestick_cartesian_layer_colors.neutral))] neutral: Candle,
    #[default(bullish.copy_with_color(vico_theme().candlestick_cartesian_layer_colors.bearish))] bearish: Candle,
) -> Rc<dyn CandleProvider> {
    remember_equal::<Rc<dyn CandleProvider>>(Rc::new(AbsoluteCandleProvider { bullish, neutral, bearish }))
}

/// The candles by the absolute change (opening to closing) and then the relative one (the last closing to this one).
#[derive(PartialEq, Debug)]
struct AbsoluteRelativeCandleProvider {
    candles: [[Candle; 3]; 3],
}

fn change_index(change: Change) -> usize {
    match change {
        Change::Bullish => 0,
        Change::Neutral => 1,
        Change::Bearish => 2,
    }
}

impl CandleProvider for AbsoluteRelativeCandleProvider {
    fn get_candle(&self, entry: &CandlestickCartesianLayerModelEntry, _: &ExtraStore) -> Candle {
        self.candles[change_index(entry.absolute_change)][change_index(entry.relative_change)].clone()
    }
    fn get_widest_candle(&self, _: &ExtraStore) -> Candle {
        widest(self.candles.iter().flatten())
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// Candles by the absolute change, then the relative one (Vico's `CandleProvider.absoluteRelative`).
///
/// Kotlin: `CandlestickCartesianLayer.CandleProvider.absoluteRelative(absolutelyBullishRelativelyBullish: CandlestickCartesianLayer.Candle, absolutelyBullishRelativelyNeutral: CandlestickCartesianLayer.Candle, absolutelyBullishRelativelyBearish: CandlestickCartesianLayer.Candle, absolutelyNeutralRelativelyBullish: CandlestickCartesianLayer.Candle, absolutelyNeutralRelativelyNeutral: CandlestickCartesianLayer.Candle, absolutelyNeutralRelativelyBearish: CandlestickCartesianLayer.Candle, absolutelyBearishRelativelyBullish: CandlestickCartesianLayer.Candle, absolutelyBearishRelativelyNeutral: CandlestickCartesianLayer.Candle, absolutelyBearishRelativelyBearish: CandlestickCartesianLayer.Candle)`
#[allow(clippy::too_many_arguments)]
pub fn absolute_relative_candle_provider(
    absolutely_bullish_relatively_bullish: Candle,
    absolutely_bullish_relatively_neutral: Candle,
    absolutely_bullish_relatively_bearish: Candle,
    absolutely_neutral_relatively_bullish: Candle,
    absolutely_neutral_relatively_neutral: Candle,
    absolutely_neutral_relatively_bearish: Candle,
    absolutely_bearish_relatively_bullish: Candle,
    absolutely_bearish_relatively_neutral: Candle,
    absolutely_bearish_relatively_bearish: Candle,
) -> Rc<dyn CandleProvider> {
    Rc::new(AbsoluteRelativeCandleProvider {
        candles: [
            [
                absolutely_bullish_relatively_bullish,
                absolutely_bullish_relatively_neutral,
                absolutely_bullish_relatively_bearish,
            ],
            [
                absolutely_neutral_relatively_bullish,
                absolutely_neutral_relatively_neutral,
                absolutely_neutral_relatively_bearish,
            ],
            [
                absolutely_bearish_relatively_bullish,
                absolutely_bearish_relatively_neutral,
                absolutely_bearish_relatively_bearish,
            ],
        ],
    })
}

/// Candles by the absolute change, then the relative one, in the theme's colors by default (Vico's compose
/// `CandleProvider.absoluteRelative()`): hollow where the price rose from the opening, filled where it fell or
/// stayed, in the relative change's color.
///
/// Kotlin: `CandlestickCartesianLayer.CandleProvider.rememberAbsoluteRelative(absolutelyBullishRelativelyBullish: CandlestickCartesianLayer.Candle = …, absolutelyBullishRelativelyNeutral: CandlestickCartesianLayer.Candle = …, absolutelyBullishRelativelyBearish: CandlestickCartesianLayer.Candle = …, absolutelyNeutralRelativelyBullish: CandlestickCartesianLayer.Candle = …, absolutelyNeutralRelativelyNeutral: CandlestickCartesianLayer.Candle = …, absolutelyNeutralRelativelyBearish: CandlestickCartesianLayer.Candle = …, absolutelyBearishRelativelyBullish: CandlestickCartesianLayer.Candle = …, absolutelyBearishRelativelyNeutral: CandlestickCartesianLayer.Candle = …, absolutelyBearishRelativelyBearish: CandlestickCartesianLayer.Candle = …)`
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn remember_absolute_relative_candle_provider(
    #[default(sharp_hollow_candle(vico_theme().candlestick_cartesian_layer_colors.bullish))]
    absolutely_bullish_relatively_bullish: Candle,
    #[default(absolutely_bullish_relatively_bullish.copy_with_color(vico_theme().candlestick_cartesian_layer_colors.neutral))]
    absolutely_bullish_relatively_neutral: Candle,
    #[default(absolutely_bullish_relatively_bullish.copy_with_color(vico_theme().candlestick_cartesian_layer_colors.bearish))]
    absolutely_bullish_relatively_bearish: Candle,
    #[default(sharp_filled_candle(vico_theme().candlestick_cartesian_layer_colors.bullish))]
    absolutely_neutral_relatively_bullish: Candle,
    #[default(absolutely_neutral_relatively_bullish.copy_with_color(vico_theme().candlestick_cartesian_layer_colors.neutral))]
    absolutely_neutral_relatively_neutral: Candle,
    #[default(absolutely_neutral_relatively_bullish.copy_with_color(vico_theme().candlestick_cartesian_layer_colors.bearish))]
    absolutely_neutral_relatively_bearish: Candle,
    #[default(absolutely_neutral_relatively_bullish.clone())] absolutely_bearish_relatively_bullish: Candle,
    #[default(absolutely_neutral_relatively_neutral.clone())] absolutely_bearish_relatively_neutral: Candle,
    #[default(absolutely_neutral_relatively_bearish.clone())] absolutely_bearish_relatively_bearish: Candle,
) -> Rc<dyn CandleProvider> {
    remember_equal(absolute_relative_candle_provider(
        absolutely_bullish_relatively_bullish,
        absolutely_bullish_relatively_neutral,
        absolutely_bullish_relatively_bearish,
        absolutely_neutral_relatively_bullish,
        absolutely_neutral_relatively_neutral,
        absolutely_neutral_relatively_bearish,
        absolutely_bearish_relatively_bullish,
        absolutely_bearish_relatively_neutral,
        absolutely_bearish_relatively_bearish,
    ))
}

// ---- The layer -------------------------------------------------------------------------------------------------------

/// Candles (Vico's `CandlestickCartesianLayer`): [`remember_candlestick_cartesian_layer`].
#[derive(Clone, Debug)]
pub struct CandlestickCartesianLayer {
    candles: Rc<dyn CandleProvider>,
    min_candle_body_height: Dp,
    candle_spacing: Dp,
    scale_candle_wicks: bool,
    range_provider: Rc<dyn CartesianLayerRangeProvider>,
    vertical_axis_position: Option<AxisPositionVertical>,
    drawing_model_interpolator: Rc<dyn CartesianLayerDrawingModelInterpolator<CandlestickCartesianLayerDrawingModel>>,
    drawing_model_key: ExtraStoreKey<CandlestickCartesianLayerDrawingModel>,
}

parts_eq!(CandlestickCartesianLayer {
    min_candle_body_height, candle_spacing, scale_candle_wicks, vertical_axis_position;
    candles, range_provider, drawing_model_interpolator
});

/// A candlestick layer.
///
/// Kotlin: `CandlestickCartesianLayer(candles: CandlestickCartesianLayer.CandleProvider, minCandleBodyHeight: Dp = 1.dp, candleSpacing: Dp = 4.dp, scaleCandleWicks: Boolean = false, rangeProvider: CartesianLayerRangeProvider = CartesianLayerRangeProvider.auto(), verticalAxisPosition: Axis.Position.Vertical? = null, drawingModelInterpolator: CartesianLayerDrawingModelInterpolator<…> = CartesianLayerDrawingModelInterpolator.candlestick(), drawingModelKey: ExtraStore.Key<…> = ExtraStore.Key())`
#[allow(clippy::too_many_arguments)]
#[named(type)]
pub fn CandlestickCartesianLayer(
    candles: Rc<dyn CandleProvider>,
    #[default(Dp(1.0))] min_candle_body_height: Dp,
    #[default(Dp(4.0))] candle_spacing: Dp,
    #[default(false)] scale_candle_wicks: bool,
    #[default(auto_range_provider())] range_provider: Rc<dyn CartesianLayerRangeProvider>,
    #[default(None)] vertical_axis_position: Option<AxisPositionVertical>,
    #[default(candlestick_drawing_model_interpolator())] drawing_model_interpolator: Rc<
        dyn CartesianLayerDrawingModelInterpolator<CandlestickCartesianLayerDrawingModel>,
    >,
    #[default(ExtraStoreKey::new())] drawing_model_key: ExtraStoreKey<CandlestickCartesianLayerDrawingModel>,
) -> CandlestickCartesianLayer {
    CandlestickCartesianLayer {
        candles,
        min_candle_body_height,
        candle_spacing,
        scale_candle_wicks,
        range_provider,
        vertical_axis_position,
        drawing_model_interpolator,
        drawing_model_key,
    }
}

fn candle_model(model: &dyn CartesianLayerModel) -> &CandlestickCartesianLayerModel {
    model.as_any().downcast_ref().expect("kompoz: CandlestickCartesianLayer: a candlestick model")
}

/// A candle's prices as fractions of the height (Vico's `toCandleInfo`).
fn candle_info(
    entry: &CandlestickCartesianLayerModelEntry,
    range: &ChartYRange,
) -> CandlestickCartesianLayerDrawingModelEntry {
    CandlestickCartesianLayerDrawingModelEntry {
        body_bottom_y: range.fraction(entry.opening.min(entry.closing)),
        body_top_y: range.fraction(entry.opening.max(entry.closing)),
        bottom_wick_y: range.fraction(entry.low),
        top_wick_y: range.fraction(entry.high),
    }
}

impl CartesianLayer for CandlestickCartesianLayer {
    fn accepts(&self, model: &dyn CartesianLayerModel) -> bool {
        model.as_any().is::<CandlestickCartesianLayerModel>()
    }

    fn draw(&self, context: &mut CartesianDrawingContext<'_, '_>, model: &dyn CartesianLayerModel) {
        let model = candle_model(model);
        let (layer, zoom) = (context.layer_bounds, context.zoom);
        let range = context.ranges.get_y_range(self.vertical_axis_position);
        let drawing = context.host_extra_store.get_or_null(self.drawing_model_key);
        let drawn: Option<&DrawingEntries<CandlestickCartesianLayerDrawingModelEntry>> =
            drawing.as_ref().filter(|d| d.model_key == *model.key()).map(|d| &d.entries);
        let min_body = context.px(self.min_candle_body_height);
        let wick_factor = if self.scale_candle_wicks { zoom } else { 1.0 };
        context.scope.canvas().save();
        // (over the layers' area by its wicks' tips: none)
        context.scope.canvas().clip_rect_ltrb(layer.left, layer.top, layer.right, layer.bottom, ClipOp::Intersect);
        let faded = save_opacity(context, drawing.as_ref().map_or(1.0, |d| d.opacity));
        let series = model.series();
        let mut targets = Vec::new();
        for entry in &series[entries_in_view(context, series, |e| e.x)] {
            let candle = self.candles.get_candle(entry, &context.extra_store);
            let info = drawn.and_then(|d| d.get(entry.x).copied()).unwrap_or_else(|| candle_info(entry, &range));
            let x = context.content_start() + context.x_offset(entry.x);
            let y = |fraction: f32| layer.bottom - fraction * layer.height();
            let (mut body_top, mut body_bottom) = (y(info.body_top_y), y(info.body_bottom_y));
            if body_bottom - body_top < min_body {
                let center = (body_bottom + body_top) / 2.0;
                body_bottom = center + min_body / 2.0;
                body_top = body_bottom - min_body;
            }
            let (top_wick, bottom_wick) = (y(info.top_wick_y), y(info.bottom_wick_y));
            candle.body.draw_vertical(&mut context.drawing(), x, body_top, body_bottom, zoom);
            candle.top_wick.draw_vertical(&mut context.drawing(), x, top_wick, body_top, wick_factor);
            candle.bottom_wick.draw_vertical(&mut context.drawing(), x, body_bottom, bottom_wick, wick_factor);
            if x < layer.left - 0.5 || x > layer.right + 0.5 {
                continue;
            }
            let rose = entry.absolute_change == Change::Bullish;
            let (opening, closing) = if rose { (body_bottom, body_top) } else { (body_top, body_bottom) };
            let body_color = solid_or_stroke_color(&candle.body);
            targets.push(CandlestickCartesianLayerMarkerTarget {
                x: entry.x,
                canvas_x: x,
                entry: entry.clone(),
                model_key: model.key().clone(),
                opening_canvas_y: opening,
                closing_canvas_y: closing,
                low_canvas_y: bottom_wick,
                high_canvas_y: top_wick,
                opening_color: body_color,
                closing_color: body_color,
                low_color: solid_or_stroke_color(&candle.bottom_wick),
                high_color: solid_or_stroke_color(&candle.top_wick),
            });
        }
        if faded {
            context.scope.canvas().restore();
        }
        context.scope.canvas().restore();
        for target in targets {
            context.add_marker_target(Rc::new(target));
        }
    }

    fn update_dimensions(
        &self,
        context: &CartesianMeasuringContext,
        dimensions: &mut CartesianLayerDimensions,
        model: &dyn CartesianLayerModel,
    ) {
        let width = context.px(self.candles.get_widest_candle(&model.extra_store()).body.thickness);
        let padding = &context.layer_padding;
        dimensions.ensure_values_at_least(
            width + context.px(self.candle_spacing),
            width / 2.0 + context.px(padding.scalable_start),
            width / 2.0 + context.px(padding.scalable_end),
            context.px(padding.unscalable_start),
            context.px(padding.unscalable_end),
        );
    }

    fn update_chart_ranges(&self, ranges: &mut CartesianChartRanges, model: &dyn CartesianLayerModel) {
        let y = (model.min_y(), model.max_y());
        update_ranges(ranges, &*self.range_provider, model, y, self.vertical_axis_position);
    }

    fn prepare_for_transformation(
        &self,
        model: Option<&dyn CartesianLayerModel>,
        ranges: &CartesianChartRanges,
        extra_store: &mut ExtraStore,
    ) {
        let new = model.map(|model| {
            let model = candle_model(model);
            let range = ranges.get_y_range(self.vertical_axis_position);
            let entries = model.series().iter().map(|e| (e.x, candle_info(e, &range)));
            CandlestickCartesianLayerDrawingModel {
                entries: DrawingEntries::new(entries.collect()),
                model_key: model.key().clone(),
                opacity: 1.0,
            }
        });
        self.drawing_model_interpolator.set_models(extra_store.get_or_null(self.drawing_model_key), new);
    }

    fn transform(&self, extra_store: &mut ExtraStore, fraction: f32) {
        match self.drawing_model_interpolator.transform(fraction) {
            Some(drawing) => extra_store.set(self.drawing_model_key, drawing),
            None => extra_store.remove(self.drawing_model_key),
        }
    }

    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// A candlestick layer remembered for its values (Vico's `rememberCandlestickCartesianLayer`): by default filled
/// candles in the theme's colors by the change from the opening to the closing, 4 dp apart; a body 1 dp tall at least.
/// `scale_candle_wicks`: the wicks are zoomed with the bodies.
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn remember_candlestick_cartesian_layer(
    #[default(remember_absolute_candle_provider())] candles: Rc<dyn CandleProvider>,
    #[default(Dp(1.0))] min_candle_body_height: Dp,
    #[default(Dp(4.0))] candle_spacing: Dp,
    #[default(false)] scale_candle_wicks: bool,
    #[default(auto_range_provider())] range_provider: Rc<dyn CartesianLayerRangeProvider>,
    #[default(None)] vertical_axis_position: Option<AxisPositionVertical>,
    #[default(candlestick_drawing_model_interpolator())] drawing_model_interpolator: Rc<
        dyn CartesianLayerDrawingModelInterpolator<CandlestickCartesianLayerDrawingModel>,
    >,
) -> Rc<dyn CartesianLayer> {
    let drawing_model_key = remember(ExtraStoreKey::new);
    remember_equal::<Rc<dyn CartesianLayer>>(Rc::new(CandlestickCartesianLayer {
        candles,
        min_candle_body_height,
        candle_spacing,
        scale_candle_wicks,
        range_provider,
        vertical_axis_position,
        drawing_model_interpolator,
        drawing_model_key,
    }))
}
