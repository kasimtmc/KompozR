// (stage 18) Vico's scrolling, zooming, markers, legends, decorations, animation, candlesticks and pies, written as
// its samples are.

import plyg.kompozr.graphics.CircleShape
import plyg.kompozr.foundation.fillMaxSize
import plyg.kompozr.foundation.fillMaxWidth
import plyg.kompozr.graphics.Color
import plyg.kompozr.graphics.dp
import plyg.kompozr.runtime.*
import plyg.kompozr.vico.*

val columnValues: List<Int> = List(20) { 1 + it % 3 }

// Twenty columns scrolled to their end, a marker always on the last, a legend, a line at 2 and faded edges.
@Kompozable
fun ScrolledChart() {
    val model = remember { CartesianChartModel(ColumnCartesianLayerModel.build { series(columnValues) }) }
    val marker =
        rememberDefaultCartesianMarker(
            label = rememberTextComponent(),
            valueFormatter = DefaultCartesianMarker.ValueFormatter.default(suffix = " kg", colorCode = false),
            indicator = { color -> ShapeComponent(Fill(color), CircleShape) },
            guideline = rememberLineComponent(Fill(Color.Green), 2.dp),
        )
    val legendLabel = rememberTextComponent()
    val icon = rememberShapeComponent(Fill(Color.Cyan), CircleShape)
    CartesianChartHost(
        rememberCartesianChart(
            rememberColumnCartesianLayer(
                ColumnCartesianLayer.ColumnProvider.series(rememberLineComponent(Fill(Color.Red), 16.dp))
            ),
            marker = marker,
            legend = rememberHorizontalLegend(items = { add(LegendItem(icon, legendLabel, "Kilos")) }),
            fadingEdges = rememberFadingEdges(),
            decorations = listOf(HorizontalLine(y = { 2.0 }, line = rememberLineComponent(Fill(Color.Blue), 1.dp))),
            persistentMarkers = { marker at 19 },
            markerController = CartesianMarkerController.rememberToggleOnTap(),
        ),
        model,
        Modifier.fillMaxSize(),
        scrollState = rememberVicoScrollState(initialScroll = Scroll.Absolute.End),
        zoomState = rememberVicoZoomState(zoomEnabled = false, initialZoom = Zoom.fixed()),
    )
}

// Five x-values in view, scrolled from code; the line swept in.
@Kompozable
fun ZoomedChart(scrolled: MutableState<Float>) {
    val scrollState = rememberVicoScrollState(scrollEnabled = true)
    val zoomState = rememberVicoZoomState(initialZoom = Zoom.max(Zoom.Content, Zoom.x(5.0)))
    // (once the chart is laid out: before, there is nothing to scroll)
    LaunchedEffect(scrollState.maxValue) {
        if (scrollState.maxValue > 0f) {
            scrollState.scroll(Scroll.Absolute.x(10.0))
            scrolled.value = scrollState.value
        }
    }
    CartesianChartHost(
        rememberCartesianChart(
            rememberLineCartesianLayer(drawingModelInterpolator = CartesianLayerDrawingModelInterpolator.line(sweep = true)),
            marker = rememberDefaultCartesianMarker(rememberTextComponent(), labelPosition = DefaultCartesianMarker.LabelPosition.AbovePoint),
        ),
        remember { CartesianChartModel(LineCartesianLayerModel.build { series((0 until 20).toList()) }) },
        Modifier.fillMaxSize(),
        scrollState = scrollState,
        zoomState = zoomState,
    )
}

// Candles from a transaction, their own colors.
@Kompozable
fun Candles(producer: CartesianChartModelProducer) {
    LaunchedEffect(Unit) {
        producer.runTransaction {
            candlestickSeries(
                x = listOf(0, 1, 2),
                opening = listOf(1, 2, 3),
                closing = listOf(2, 2, 1),
                low = listOf(0, 1, 0),
                high = listOf(3, 3, 4),
            )
        }
    }
    CartesianChartHost(
        rememberCartesianChart(
            rememberCandlestickCartesianLayer(
                CandlestickCartesianLayer.CandleProvider.absolute(
                    bullish = CandlestickCartesianLayer.Candle.sharpFilledCandle(Color.Green),
                    neutral = CandlestickCartesianLayer.Candle.sharpHollowCandle(Color.Blue),
                    bearish = CandlestickCartesianLayer.Candle(rememberLineComponent(Fill(Color.Red), 8.dp)),
                ),
                candleSpacing = 6.dp,
            ),
            startAxis = VerticalAxis.rememberStart(),
        ),
        producer,
        Modifier.fillMaxSize(),
        animationSpec = null,
        scrollState = rememberVicoScrollState(scrollEnabled = false),
    )
}

// A donut of a producer's values, labeled inside and out.
@Kompozable
fun Donut(producer: PieChartModelProducer) {
    LaunchedEffect(Unit) {
        producer.runTransaction {
            pieModel { series(1, 3) }
        }
    }
    val label = rememberTextComponent()
    PieChartHost(
        rememberPieChart(
            sliceProvider =
                PieChart.SliceProvider.series(
                    PieChart.Slice(Fill(Color.Red), label = PieChart.SliceLabel.Inside(label)),
                    PieChart.Slice(Fill(Color.Green), offsetFromCenter = 4.dp, label = PieChart.SliceLabel.Outside(label)),
                ),
            spacing = 2.dp,
            innerSize = PieSize.Inner.fixed(60.dp),
            valueFormatter = { _, value, index -> "$index: ${value.toInt()}" },
        ),
        producer,
        Modifier.fillMaxWidth(),
        rotationState = rememberPieRotationState(rotationEnabled = true),
        animationSpec = null,
        chartAreaHeight = 200.dp,
    )
}

// A pie of a model, the theme's colors.
@Kompozable
fun PlainPie() {
    PieChartHost(
        rememberPieChart(outerSize = PieSize.Outer.Fill, innerSize = PieSize.Inner.Zero),
        PieChartModel.build(1, 1, 2),
        Modifier.fillMaxSize(),
    )
}
