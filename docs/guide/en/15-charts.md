# 15. Charts

`kompoz-vico` draws line, column and candlestick charts, and pies, with the API of [Vico](https://github.com/patrykandpatrick/vico) 3.x's Compose Multiplatform module. Its names are in the prelude; in Kotlin they are in `dev.kompozr.vico`.

## A chart and its data

A chart has three parts:

- **The data**: a `CartesianChartModelProducer`, whose `runTransaction` replaces it. `columnSeries` and `lineSeries` (Vico 3.2's `columnModel` and `lineModel` too) add a layer's series, `extras` what the chart's lambdas read beside them.
- **The chart**: `rememberCartesianChart` with its layers, drawn over one another, and its axes. Each layer takes the first data of its kind that no layer before it took.
- **The host**: `CartesianChartHost` lays the chart out and draws it, 192 dp high between its axes unless `chartAreaHeight` or the modifier says otherwise. Without data it shows its `placeholder`.

<!-- example: kr/charts/sales.kr -->
```kotlin
package guide.charts

import dev.kompozr.foundation.fillMaxWidth
import dev.kompozr.graphics.Color
import dev.kompozr.graphics.dp
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier
import dev.kompozr.vico.*

// What the bottom axis calls the x-values, kept beside the data.
val MonthNames = ExtraStore.Key<List<String>>()

@Kompozable
fun SalesChart(modifier: Modifier = Modifier) {
    val modelProducer = remember { CartesianChartModelProducer() }
    LaunchedEffect(Unit) {
        modelProducer.runTransaction {
            columnSeries {
                series(5, 6, 4, 8)
                series(3, 2, 4, 5)
            }
            lineSeries { series(6, 7.5, 7, null) }
            extras { it[MonthNames] = listOf("Jan", "Feb", "Mar", "Apr") }
        }
    }
    CartesianChartHost(
        chart = rememberCartesianChart(
            // The columns of one month on one another.
            rememberColumnCartesianLayer(
                ColumnCartesianLayer.ColumnProvider.series(
                    rememberLineComponent(fill = Fill(Color(0xFF6750A4)), thickness = 16.dp),
                    rememberLineComponent(fill = Fill(Color(0xFFB69DF8)), thickness = 16.dp),
                ),
                stackKeyProvider = ColumnCartesianLayer.StackKeyProvider.Stacked,
            ),
            // The plan over them; April has none yet, so the line ends in March.
            rememberLineCartesianLayer(
                LineCartesianLayer.LineProvider.series(
                    LineCartesianLayer.rememberLine(
                        fill = LineCartesianLayer.LineFill.single(Fill(Color(0xFFEF6C00))),
                        interpolator = LineCartesianLayer.Interpolator.cubic(),
                    )
                )
            ),
            startAxis = VerticalAxis.rememberStart(valueFormatter = CartesianValueFormatter.decimal(suffix = "k")),
            bottomAxis = HorizontalAxis.rememberBottom(
                valueFormatter = { context, x, _ -> context.extraStore[MonthNames][x.toInt()] }
            ),
        ),
        modelProducer = modelProducer,
        modifier = modifier.fillMaxWidth(),
    )
}
```

<!-- example: rs/charts/sales.rs -->
```rust
use kompoz::prelude::*;
use std::rc::Rc;
use std::sync::LazyLock;

// What the bottom axis calls the x-values, kept beside the data.
static MONTH_NAMES: LazyLock<ExtraStoreKey<Vec<String>>> = LazyLock::new(ExtraStoreKey::new);

#[kompozable]
pub fn SalesChart(#[default(Modifier)] modifier: Modifier) {
    let model_producer = remember(CartesianChartModelProducer::new);
    let producer = model_producer.clone();
    LaunchedEffect((), async move {
        producer
            .run_transaction(|t| {
                t.column_series(|s| {
                    s.series([5, 6, 4, 8]);
                    s.series([3, 2, 4, 5]);
                });
                t.line_series(|s| s.series([Some(6.0), Some(7.5), Some(7.0), None]));
                t.extras(|e| e.set(*MONTH_NAMES, ["Jan", "Feb", "Mar", "Apr"].map(String::from).to_vec()));
            })
            .await;
    });
    let month = |context: &CartesianMeasuringContext, x: f64, _: Option<AxisPositionVertical>| {
        context.extra_store().get(*MONTH_NAMES)[x as usize].clone()
    };
    CartesianChartHost(
        remember_cartesian_chart(
            vec![
                // The columns of one month on one another.
                remember_column_cartesian_layer(
                    column_provider = series_column_provider(vec![
                        remember_line_component(fill = VicoFill(Color(0xFF6750A4u32)), thickness = 16.dp()),
                        remember_line_component(fill = VicoFill(Color(0xFFB69DF8u32)), thickness = 16.dp()),
                    ]),
                    stack_key_provider = Rc::new(StackedStackKeyProvider),
                ),
                // The plan over them; April has none yet, so the line ends in March.
                remember_line_cartesian_layer(
                    line_provider = series_line_provider(vec![remember_line(
                        fill = single_line_fill(Color(0xFFEF6C00u32)),
                        interpolator = cubic_interpolator(),
                    )]),
                ),
            ],
            start_axis = Some(remember_start_axis(value_formatter = decimal_value_formatter(suffix = "k".to_string()))),
            bottom_axis = Some(remember_bottom_axis(value_formatter = Rc::new(month))),
        ),
        model_producer,
        modifier = modifier.fill_max_width(),
    );
}
```

A `null` (Rust's `None`, or a NaN) is a gap: the line breaks there, no column is drawn. `series(x = …, y = …)` places the values at x-values of your own; they may have four decimal places at most. Data that doesn't change needs no producer: give the host a `CartesianChartModel` in its place.

In Rust, what Vico nests in a type is a function or a type of its own: `VerticalAxis.ItemPlacer.step(…)` is `step_item_placer(…)`, `LineCartesianLayer.LineFill.single(…)` is `single_line_fill(…)`, `LineCartesianLayer.Point` is `LineCartesianLayerPoint`.

## Lines

`LineCartesianLayer.rememberLine` takes:

- `fill` and `areaFill`: one fill (`single`), one over and one under a y-value (`double`), or colors blended by y (`colorScale { Color.Blue at 0; Color.Red at 30 }`). An area is between the line and `splitY`, 0 by default.
- `stroke`: `Continuous` or `Dashed`.
- `interpolator`: `Sharp` (straight), `cubic()` or `catmullRom()`.
- `pointProvider`, and `dataLabel` with its position, formatter and rotation.

## Columns

`rememberColumnCartesianLayer` draws the series' columns side by side. `StackKeyProvider.Stacked` puts those of one x on one another, negative values down from 0; a `StackKeyProvider` of your own stacks the series it gives the same key (`series(…, key = "2025")`). An app's own `ColumnProvider` chooses a column by its value.

## Ranges

A layer shows its data from 0, or from below it; `CartesianLayerRangeProvider.fixed(minY = …, maxY = …)` sets the ends, and an app's own provider works them out. Two layers share one scale unless each has a `verticalAxisPosition`: the start axis then has one's values, the end axis the other's. A `colorScale` of such a layer takes the same position.

## Axes

`VerticalAxis.rememberStart` and `rememberEnd`, `HorizontalAxis.rememberTop` and `rememberBottom` take:

- their parts: `line`, `tick`, `guideline`, `label`; `null` for none;
- `valueFormatter`: `CartesianValueFormatter.decimal(…)`, `yPercent(…)`, or a lambda;
- `itemPlacer`: where the labels are. Vertical axes have `step` and `count`, horizontal ones `aligned`, `segmented` (the lines between the values) and `extremes`;
- `size`: `BaseAxis.Size.Auto(min, max)`, `Fixed` or `Text` (as wide as that text);
- `titleComponent` and `title`, beside the axis or at its end; `labelRotationDegrees`.

Start and end follow the layout direction: from right to left the whole chart is mirrored.

## Colors

A chart's colors are Vico's light or dark ones unless `ProvideVicoTheme` gives others. `ProvideVicoTheme(rememberM3VicoTheme()) { … }` takes them from the Material theme.

Vico's `Fill` and `Insets` share their names with Compose's `Fill` (the draw style) and the window insets' `Insets`. In Kotlin the file's import decides: `import dev.kompozr.vico.Fill` or `import dev.kompozr.vico.*` makes `Fill` Vico's. With another package that has the name imported whole too, the compiler asks for an import by name. In Rust they are `VicoFill` and `VicoInsets` in the prelude.

## Scrolling and zooming

A chart whose content is wider than its area scrolls: dragged, flung, with the mouse too. `rememberVicoScrollState` sets where it starts (`initialScroll = Scroll.Absolute.End`), where it goes when the data grows (`autoScroll`, `autoScrollCondition = AutoScrollCondition.OnModelGrowth`) and whether a fling ends on a multiple of `xSnapStep`; `scrollEnabled = false` fits all the content to the width. From code, `scrollState.scroll(…)` and `animateScroll(…)` go to a place (`Scroll.Absolute.Start`, `End`, `x(…)`, `pixels(…)`) or by a distance (`Scroll.Relative.x(…)`, `pixels(…)`), once the chart has been laid out.

`rememberVicoZoomState` sets the zoom: `initialZoom`, and `minZoom` and `maxZoom` between which pinches and the mouse wheel move it. `Zoom.Content` fits the content to the width, `Zoom.fixed(f)` is a factor, `Zoom.x(n)` shows `n` x-units; `Zoom.min` and `Zoom.max` pick one of two. By default the content is at least as wide as the chart and may grow tenfold. `zoomState.zoom(…)` and `animateZoom(…)` zoom from code.

## Markers, legends, decorations

A `marker` (`rememberDefaultCartesianMarker`: its `label`, a `valueFormatter`, an `indicator` on each value, a `guideline`) is shown where the chart is pressed. `markerController` says when: `CartesianMarkerController.rememberShowOnPress()` (the default), `rememberShowOnHover()` for the mouse, or `rememberToggleOnTap()`. `persistentMarkers = { marker at 5 }` shows markers that stay; a `markerVisibilityListener` hears when the marker is shown, moves and is hidden.

`legend` takes `rememberHorizontalLegend` or `rememberVerticalLegend`, their items `LegendItem(icon, labelComponent, label)`. `decorations` are drawn with the layers: `HorizontalLine(y = { … }, line = …)` and `HorizontalBox(y = { 10.0..20.0 }, box = …)`, labeled where they have a `labelComponent`. `fadingEdges = rememberFadingEdges()` fades the content out at the edges it is scrolled past.

<!-- example: kr/charts/visits.kr -->
```kotlin
package guide.charts

import dev.kompozr.foundation.fillMaxWidth
import dev.kompozr.graphics.CircleShape
import dev.kompozr.graphics.Color
import dev.kompozr.graphics.dp
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier
import dev.kompozr.vico.*

// A month of visits: wider than the screen, so the chart scrolls and zooms.
val DailyVisits = listOf(
    12, 15, 11, 18, 22, 19, 25, 24, 21, 27, 30, 28, 26, 31, 35,
    33, 29, 32, 38, 41, 37, 34, 39, 43, 40, 36, 42, 46, 44, 48,
)

@Kompozable
fun VisitsChart(modifier: Modifier = Modifier) {
    val model = remember { CartesianChartModel(ColumnCartesianLayerModel.build { series(DailyVisits) }) }
    // Shown on the last day at first; ten days in view.
    val scrollState = rememberVicoScrollState(initialScroll = Scroll.Absolute.End)
    val zoomState = rememberVicoZoomState(initialZoom = Zoom.x(10.0))
    val label = rememberTextComponent()
    val marker = rememberDefaultCartesianMarker(
        label = label,
        valueFormatter = DefaultCartesianMarker.ValueFormatter.default(decimalCount = 0, suffix = " visits"),
        guideline = rememberLineComponent(Fill(Color.Gray), 1.dp),
    )
    CartesianChartHost(
        chart = rememberCartesianChart(
            rememberColumnCartesianLayer(
                ColumnCartesianLayer.ColumnProvider.series(
                    rememberLineComponent(fill = Fill(Color(0xFF00897B)), thickness = 12.dp)
                )
            ),
            startAxis = VerticalAxis.rememberStart(),
            bottomAxis = HorizontalAxis.rememberBottom(valueFormatter = { _, x, _ -> "${x.toInt() + 1}" }),
            // Where a column is pressed, and on the best day always.
            marker = marker,
            persistentMarkers = { marker at DailyVisits.indexOf(DailyVisits.max()) },
            // The goal as a line, and what the colors are.
            decorations = listOf(
                HorizontalLine(y = { 30.0 }, line = rememberLineComponent(Fill(Color.Red), 1.dp), labelComponent = label)
            ),
            legend = rememberHorizontalLegend(
                items = { add(LegendItem(ShapeComponent(Fill(Color(0xFF00897B)), CircleShape), label, "Visits")) }
            ),
            fadingEdges = rememberFadingEdges(),
        ),
        model = model,
        modifier = modifier.fillMaxWidth(),
        scrollState = scrollState,
        zoomState = zoomState,
    )
}
```

<!-- example: rs/charts/visits.rs -->
```rust
use kompoz::prelude::*;
use std::rc::Rc;
use std::sync::Arc;

// A month of visits: wider than the screen, so the chart scrolls and zooms.
pub const DAILY_VISITS: [i32; 30] = [
    12, 15, 11, 18, 22, 19, 25, 24, 21, 27, 30, 28, 26, 31, 35, 33, 29, 32, 38, 41, 37, 34, 39, 43, 40, 36, 42, 46, 44,
    48,
];

#[kompozable]
pub fn VisitsChart(#[default(Modifier)] modifier: Modifier) {
    let model = remember({
        let columns = ColumnCartesianLayerModel::build(|s| s.series(DAILY_VISITS));
        CartesianChartModel::new(vec![Arc::new(columns)], ExtraStore::new())
    });
    // Shown on the last day at first; ten days in view.
    let scroll_state = remember_vico_scroll_state(initial_scroll = Rc::new(<dyn AbsoluteScroll>::End));
    let zoom_state = remember_vico_zoom_state(initial_zoom = x_zoom(10.0));
    let label = remember_text_component();
    let marker = remember_default_cartesian_marker(
        label.clone(),
        value_formatter = default_marker_value_formatter(decimal_count = 0, suffix = " visits".to_string()),
        guideline = Some(remember_line_component(fill = VicoFill(Color::Gray), thickness = 1.dp())),
    );
    let best = DAILY_VISITS.iter().enumerate().max_by_key(|(_, v)| **v).map_or(0, |(i, _)| i);
    let on_best = marker.clone();
    let icon: Rc<dyn Component> =
        Rc::new(ShapeComponent(fill = VicoFill(Color(0xFF00897Bu32)), shape = Arc::new(CircleShape)));
    let legend_label = label.clone();
    CartesianChartHostOfModel(
        remember_cartesian_chart(
            vec![remember_column_cartesian_layer(
                column_provider = series_column_provider(vec![remember_line_component(
                    fill = VicoFill(Color(0xFF00897Bu32)),
                    thickness = 12.dp(),
                )]),
            )],
            start_axis = Some(remember_start_axis()),
            bottom_axis = Some(remember_bottom_axis(
                value_formatter = Rc::new(|_: &CartesianMeasuringContext, x: f64, _: Option<AxisPositionVertical>| {
                    format!("{}", x as i32 + 1)
                }),
            )),
            // Where a column is pressed, and on the best day always.
            marker = Some(marker),
            persistent_markers =
                Some(Rc::new(move |s: &mut PersistentMarkerScope, _: &ExtraStore| s.at(&on_best, best as i32))),
            // The goal as a line, and what the colors are.
            decorations = vec![Rc::new(HorizontalLine(
                |_: &ExtraStore| 30.0,
                remember_line_component(fill = VicoFill(Color::Red), thickness = 1.dp()),
                label_component = Some(label),
            )) as Rc<dyn Decoration>],
            legend = Some(remember_horizontal_legend(move |s: &mut AdditionScope<LegendItem>, _: &ExtraStore| {
                s.add(LegendItem(icon.clone(), legend_label.clone(), "Visits".into()))
            })),
            fading_edges = Some(remember_fading_edges()),
        ),
        model,
        modifier = modifier.fill_max_width(),
        scroll_state = scroll_state,
        zoom_state = zoom_state,
    );
}
```

## Animation

A change of the data is animated: columns grow and shrink, lines move to their new values, along the host's `animationSpec` (500 ms by default; `null` shows the new data at once). The first data is animated too, along `initialAnimationSpec` (the `animationSpec` by default; `null` shows it at once). A layer's `drawingModelInterpolator` says how: `CartesianLayerDrawingModelInterpolator.line(sweep = true)` draws a line in from the start.

## Candlesticks

`rememberCandlestickCartesianLayer` draws a candle for each x: its body from the opening to the closing price, its wicks to the low and the high. The data is `candlestickSeries(x, opening, closing, low, high)` (without `x`, the indices). `CandlestickCartesianLayer.CandleProvider.absolute(bullish, neutral, bearish)` chooses a candle by the change from the opening to the closing, `absoluteRelative(…)` by the change from the last closing as well; `Candle.sharpFilledCandle(color)` and `sharpHollowCandle(color)` are Vico's candles, in the theme's colors by default.

## Pies

A pie has its own host and data: `PieChartHost(rememberPieChart(…), modelProducer)` with a `PieChartModelProducer`, whose `runTransaction { pieModel { series(…) } }` gives the values. `rememberPieChart` takes:

- `sliceProvider`: `PieChart.SliceProvider.series(…)` of `PieChart.Slice(fill, strokeFill, strokeThickness, offsetFromCenter, label)`, the theme's colors by default;
- `label`s `PieChart.SliceLabel.Inside()` or `Outside()` (a line out to the text), written by `valueFormatter`;
- `spacing` between the slices, `outerSize` (`PieSize.Outer.Fill` or `fixed(…)`) and `innerSize` (`PieSize.Inner.Zero` or `fixed(…)`: a donut);
- `legend`.

`rememberPieRotationState(rotationEnabled = true)` lets the user turn it; a change of the values is animated, the first ones too (`animateIn`).

<!-- example: kr/charts/budget.kr -->
```kotlin
package guide.charts

import dev.kompozr.foundation.fillMaxWidth
import dev.kompozr.graphics.Color
import dev.kompozr.graphics.dp
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier
import dev.kompozr.vico.*

val BudgetColors = listOf(Color(0xFF3949AB), Color(0xFF00897B), Color(0xFFF4511E))

@Kompozable
fun BudgetChart(modifier: Modifier = Modifier) {
    val modelProducer = remember { PieChartModelProducer() }
    LaunchedEffect(Unit) {
        modelProducer.runTransaction { pieModel { series(50, 30, 20) } }
    }
    val label = rememberTextComponent()
    PieChartHost(
        chart = rememberPieChart(
            sliceProvider = PieChart.SliceProvider.series(
                BudgetColors.map { color -> PieChart.Slice(Fill(color), label = PieChart.SliceLabel.Outside(label)) }
            ),
            spacing = 2.dp,
            // A donut: the hole 80 dp across.
            innerSize = PieSize.Inner.fixed(80.dp),
            valueFormatter = { _, value, _ -> "${value.toInt()}%" },
        ),
        modelProducer = modelProducer,
        modifier = modifier.fillMaxWidth(),
        // Dragged around, it turns.
        rotationState = rememberPieRotationState(rotationEnabled = true),
    )
}
```

<!-- example: rs/charts/budget.rs -->
```rust
use kompoz::prelude::*;
use std::rc::Rc;

#[kompozable]
pub fn BudgetChart(#[default(Modifier)] modifier: Modifier) {
    let model_producer = remember(PieChartModelProducer::new);
    let producer = model_producer.clone();
    LaunchedEffect((), async move {
        producer.run_transaction(|t| t.pie_model(|m| m.series([50, 30, 20]))).await;
    });
    let colors = [Color(0xFF3949ABu32), Color(0xFF00897Bu32), Color(0xFFF4511Eu32)];
    let label = remember_text_component();
    let slice = |color: Color| PieChartSlice {
        fill: VicoFill(color),
        label: Some(outside_slice_label(text_component = label.clone())),
        ..PieChartSlice()
    };
    let percent = |_: &PieChartMeasuringContext, value: f32, _: i32| format!("{}%", value as i32);
    PieChartHost(
        remember_pie_chart(
            slice_provider = series_slice_provider(colors.map(slice).to_vec()),
            spacing = 2.dp(),
            // A donut: the hole 80 dp across.
            inner_size = fixed_inner_pie_size(80.dp()),
            value_formatter = Rc::new(percent),
        ),
        model_producer,
        modifier = modifier.fill_max_width(),
        // Dragged around, it turns.
        rotation_state = remember_pie_rotation_state(rotation_enabled = true),
    );
}
```

What differs from Vico is in [the known limits](../../limits.md#charts).
