// (stage 18 E) Charts written as Vico's samples are.

import plyg.kompozr.foundation.fillMaxSize
import plyg.kompozr.graphics.Brush
import plyg.kompozr.graphics.Color
import plyg.kompozr.graphics.StrokeCap
import plyg.kompozr.graphics.dp
import plyg.kompozr.runtime.*
import plyg.kompozr.vico.*

val LabelsKey = ExtraStore.Key<List<String>>()
val LimitKey = ExtraStore.Key<Double>()

// The series' values of every kind, beside extras.
@Kompozable
fun ProducedChart(producer: CartesianChartModelProducer) {
    LaunchedEffect(Unit) {
        producer.runTransaction {
            columnSeries {
                series(13, 8, 7, 12)
                series(listOf(4, 3.5, 2f, 1L), key = "other")
            }
            lineSeries {
                series(5, null, 7.5, 9)
                series(x = listOf(0, 1, 3), y = listOf(1, 2, 3))
            }
            extras {
                it[LabelsKey] = listOf("Mo", "Tu", "We", "Th")
                it[LimitKey] = 20.0
            }
        }
    }
    CartesianChartHost(
        chart =
            rememberCartesianChart(
                rememberColumnCartesianLayer(
                    ColumnCartesianLayer.ColumnProvider.series(
                        rememberLineComponent(fill = Fill(Color.Red), thickness = 10.dp),
                        rememberLineComponent(fill = Fill(Color.Blue), thickness = 10.dp),
                    ),
                    stackKeyProvider = ColumnCartesianLayer.StackKeyProvider.Stacked,
                    rangeProvider = CartesianLayerRangeProvider.fixed(minY = 0.0, maxY = 20.0),
                ),
                rememberLineCartesianLayer(
                    lineProvider =
                        LineCartesianLayer.LineProvider.series(
                            LineCartesianLayer.rememberLine(
                                fill = LineCartesianLayer.LineFill.single(Fill(Color.Green)),
                                interpolator = LineCartesianLayer.Interpolator.cubic(),
                            ),
                            LineCartesianLayer.rememberLine(
                                fill = LineCartesianLayer.LineFill.single(Fill(Color.Magenta)),
                                stroke = LineCartesianLayer.LineStroke.Dashed(dashLength = 4.dp),
                            ),
                        ),
                    verticalAxisPosition = Axis.Position.Vertical.End,
                ),
                startAxis =
                    VerticalAxis.rememberStart(
                        valueFormatter = CartesianValueFormatter.decimal(suffix = " kg"),
                        itemPlacer = VerticalAxis.ItemPlacer.step({ 10.0 }),
                    ),
                endAxis = VerticalAxis.rememberEnd(guideline = null),
                bottomAxis =
                    HorizontalAxis.rememberBottom(
                        valueFormatter = { context, x, _ -> context.extraStore[LabelsKey][x.toInt()] },
                        itemPlacer = HorizontalAxis.ItemPlacer.segmented(),
                    ),
            ),
        modelProducer = producer,
        modifier = Modifier.fillMaxSize(),
    )
}

// Every part of a line.
@Kompozable
fun LineParts() {
    val model = remember {
        CartesianChartModel(
            LineCartesianLayerModel.build {
                series(10, -10)
                series(listOf(1, 2))
            }
        )
    }
    val pointed =
        LineCartesianLayer.rememberLine(
            fill = LineCartesianLayer.LineFill.double(Fill(Color.Red), Fill(Color.Blue)),
            stroke = LineCartesianLayer.LineStroke.Continuous(thickness = 3.dp, cap = StrokeCap.Round),
            areaFill = LineCartesianLayer.AreaFill.double(Fill(Color.Red), Fill(Color.Blue), splitY = { 5 }),
            pointProvider =
                LineCartesianLayer.PointProvider.single(
                    LineCartesianLayer.Point(rememberShapeComponent(Fill(Color.Cyan)), size = 6.dp)
                ),
            dataLabel = rememberTextComponent(),
            dataLabelPosition = Position.Vertical.Bottom,
            interpolator = LineCartesianLayer.Interpolator.Sharp,
        )
    val scaled =
        LineCartesianLayer.rememberLine(
            fill =
                LineCartesianLayer.LineFill.colorScale {
                    Color.Red at 10
                    Color.Blue at -10.0
                },
            areaFill =
                LineCartesianLayer.AreaFill.single(
                    Fill(Brush.verticalGradient(listOf(Color.Red, Color.Transparent)))
                ),
            interpolator = LineCartesianLayer.Interpolator.catmullRom(alpha = 0.5f),
        )
    CartesianChartHost(
        rememberCartesianChart(
            rememberLineCartesianLayer(LineCartesianLayer.LineProvider.series(pointed, scaled), pointSpacing = 40.dp),
            layerPadding = { CartesianLayerPadding(scalableStart = 4.dp, scalableEnd = 4.dp) },
            getXStep = { _, _, _ -> 1.0 },
        ),
        model,
        Modifier.fillMaxSize(),
    )
}

// The axes' parts, and the components'.
@Kompozable
fun AxisParts(model: CartesianChartModel) {
    val label =
        rememberAxisLabelComponent(
            padding = Insets(horizontal = 6.dp, vertical = 1.dp),
            margins = Insets(end = 2.dp),
            background = rememberShapeComponent(fill = Fill(Color.Yellow), strokeFill = Fill.Black, strokeThickness = 1.dp),
            minWidth = TextComponent.MinWidth.fixed(30.dp),
        )
    CartesianChartHost(
        rememberCartesianChart(
            rememberColumnCartesianLayer(
                columnProvider = ColumnCartesianLayer.ColumnProvider.series(rememberLineComponent(Fill(Color.Red), 12.dp)),
                dataLabel = rememberTextComponent(),
            ),
            startAxis =
                VerticalAxis.rememberStart(
                    label = label,
                    size = BaseAxis.Size.Fixed(70.dp),
                    tickPosition = BaseAxis.TickPosition.Cross,
                    horizontalLabelPosition = VerticalAxis.HorizontalLabelPosition.Outside,
                    verticalLabelPosition = Position.Vertical.Center,
                    titleComponent = rememberTextComponent(),
                    title = { "kg" },
                    itemPlacer = VerticalAxis.ItemPlacer.count(count = { 3 }),
                ),
            topAxis =
                HorizontalAxis.rememberTop(
                    line = null,
                    size = BaseAxis.Size.Auto(max = 60.dp),
                    labelRotationDegrees = 45f,
                    itemPlacer = HorizontalAxis.ItemPlacer.aligned(spacing = { 2 }, offset = { 1 }),
                ),
            bottomAxis =
                HorizontalAxis.rememberBottom(
                    titleComponent = rememberTextComponent(),
                    title = { it.getOrNull(LimitKey)?.let { limit -> "at most $limit" } },
                    titlePosition = BaseAxis.TitlePosition.End,
                    lineDrawingOrder = BaseAxis.LineDrawingOrder.OverLayers,
                    itemPlacer = HorizontalAxis.ItemPlacer.extremes(),
                ),
        ),
        model,
        modifier = Modifier.fillMaxSize(),
    )
}

fun barModel(): CartesianChartModel =
    CartesianChartModel(ColumnCartesianLayerModel.build { series(10, 20, 30) })

// Interfaces an app implements.
class ByValueColumns(private val low: LineComponent, private val high: LineComponent) :
    ColumnCartesianLayer.ColumnProvider {
    override fun getColumn(
        entry: ColumnCartesianLayerModel.Entry,
        extraStore: ExtraStore,
    ): LineComponent = if (entry.y > extraStore[LimitKey]) high else low

    override fun getWidestSeriesColumn(seriesKey: SeriesKey, seriesIndex: Int, extraStore: ExtraStore): LineComponent = high
}

val Cross =
    object : Component {
        override fun draw(context: DrawingContext, left: Float, top: Float, right: Float, bottom: Float) {
            context.drawScope.drawLine(Color.Cyan, Offset(left, top), Offset(right, bottom))
        }
    }

val UpToLimit =
    object : CartesianLayerRangeProvider {
        override fun getMaxY(minY: Double, maxY: Double, extraStore: ExtraStore): Double = maxY + extraStore[LimitKey]
    }

@Kompozable
fun OwnParts(producer: CartesianChartModelProducer) {
    val low = rememberLineComponent(Fill(Color.Blue), 12.dp)
    val high = rememberLineComponent(Fill(Color.Red), 12.dp)
    CartesianChartHost(
        rememberCartesianChart(
            rememberColumnCartesianLayer(
                remember(low, high) { ByValueColumns(low, high) },
                stackKeyProvider = ColumnCartesianLayer.StackKeyProvider { _, index, _ -> index % 2 },
                rangeProvider = UpToLimit,
            ),
            rememberLineCartesianLayer(
                LineCartesianLayer.LineProvider.series(
                    LineCartesianLayer.rememberLine(
                        pointProvider = LineCartesianLayer.PointProvider.single(LineCartesianLayer.Point(Cross)),
                    )
                )
            ),
        ),
        producer,
        Modifier.fillMaxSize(),
        placeholder = { Text("nothing yet") },
    )
}

@Kompozable
fun Themed(content: @Kompozable () -> Unit) {
    MaterialTheme {
        ProvideVicoTheme(rememberM3VicoTheme().copy(textColor = Color.Red)) {
            check(vicoTheme.textColor == Color.Red)
            content()
        }
    }
}
