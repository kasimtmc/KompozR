# 15. Charts

`kompoz-vico` draws line and column charts with the API of [Vico](https://github.com/patrykandpatrick/vico) 3.x's Compose Multiplatform module. Its names are in the prelude; in Kotlin they are in `plyg.kompozr.vico`.

## A chart and its data

A chart has three parts:

- **The data**: a `CartesianChartModelProducer`, whose `runTransaction` replaces it. `columnSeries` and `lineSeries` (Vico 3.2's `columnModel` and `lineModel` too) add a layer's series, `extras` what the chart's lambdas read beside them.
- **The chart**: `rememberCartesianChart` with its layers, drawn over one another, and its axes. Each layer takes the first data of its kind that no layer before it took.
- **The host**: `CartesianChartHost` lays the chart out and draws it, 200 dp high between its axes unless `chartAreaHeight` or the modifier says otherwise. Without data it shows its `placeholder`.

<!-- example: kt/charts/sales.kt -->
```kotlin
package guide.charts

import plyg.kompozr.foundation.fillMaxWidth
import plyg.kompozr.graphics.Color
import plyg.kompozr.graphics.dp
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.Modifier
import plyg.kompozr.vico.*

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

Vico's `Fill` and `Insets` share their names with Compose's `Fill` (the draw style) and the window insets' `Insets`. In Kotlin the file's import decides: `import plyg.kompozr.vico.Fill` or `import plyg.kompozr.vico.*` makes `Fill` Vico's. With another package that has the name imported whole too, the compiler asks for an import by name. In Rust they are `VicoFill` and `VicoInsets` in the prelude.

The chart's content is fitted to its width: however many values there are, all are shown, and labels that wouldn't fit are left out. What Vico has and KompozR doesn't yet (scrolling and zooming, markers, legends, animated changes, candlesticks, pies) is in [the known limits](../../limits.md#charts).
