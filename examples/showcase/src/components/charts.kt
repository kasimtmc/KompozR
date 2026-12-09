// Charts (kompoz-vico, after Vico): lines with a gap and an area, columns grouped, stacked and below zero, both in one
// chart with an axis of its own each, every axis in both directions. Their colors are the theme's (rememberM3VicoTheme).

import plyg.kompozr.vico.Fill
import plyg.kompozr.vico.Insets

val Days = ExtraStore.Key<List<String>>()

// The x-values' names from the data's extras.
val dayFormatter = CartesianValueFormatter { context, x, _ ->
    context.extraStore[Days].getOrNull(x.toInt()) ?: "$x"
}

@Kompozable
fun LineChartSection() {
    val cs = MaterialTheme.colorScheme
    val producer = remember { CartesianChartModelProducer() }
    LaunchedEffect(Unit) {
        producer.runTransaction {
            lineSeries {
                series(14, 17, 16, 21, 24, null, 22, 19, 23, 26)
                series(8, 9, 7, 11, 13, 12, 12, 10, 9, 14)
            }
        }
    }
    Section("Vico · LineCartesianLayer") {
        Text("En yüksek ve en düşük sıcaklık: altıncı günün ölçümü yok, çizgi orada kesilir.",
             color = cs.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
        ProvideVicoTheme(rememberM3VicoTheme()) {
            val point = LineCartesianLayer.Point(rememberShapeComponent(Fill(cs.tertiary), CircleShape), size = 8.dp)
            CartesianChartHost(
                rememberCartesianChart(
                    rememberLineCartesianLayer(
                        LineCartesianLayer.LineProvider.series(
                            LineCartesianLayer.rememberLine(
                                fill = LineCartesianLayer.LineFill.single(Fill(cs.primary)),
                                areaFill = LineCartesianLayer.AreaFill.single(
                                    Fill(Brush.verticalGradient(listOf(cs.primary.copy(alpha = 0.4f), Color.Transparent)))
                                ),
                                interpolator = LineCartesianLayer.Interpolator.cubic(),
                            ),
                            LineCartesianLayer.rememberLine(
                                fill = LineCartesianLayer.LineFill.single(Fill(cs.tertiary)),
                                stroke = LineCartesianLayer.LineStroke.Dashed(),
                                pointProvider = LineCartesianLayer.PointProvider.single(point),
                                dataLabel = rememberTextComponent(TextStyle(color = cs.onSurfaceVariant, fontSize = 11.sp)),
                            ),
                        )
                    ),
                    startAxis = VerticalAxis.rememberStart(valueFormatter = CartesianValueFormatter.decimal(suffix = "°")),
                    bottomAxis = HorizontalAxis.rememberBottom(),
                ),
                modelProducer = producer,
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
}

@Kompozable
fun ColumnChartSection() {
    val cs = MaterialTheme.colorScheme
    var stacked by remember { mutableStateOf(false) }
    val producer = remember { CartesianChartModelProducer() }
    LaunchedEffect(Unit) {
        producer.runTransaction {
            columnSeries {
                series(12, 15, 9, 18, 14)
                series(7, 9, 11, 6, 10)
                series(-4, -6, -3, -8, -5)
            }
            extras { it[Days] = listOf("Pzt", "Sal", "Çar", "Per", "Cum") }
        }
    }
    val corners = RoundedCornerShape(4.dp)
    Section("Vico · ColumnCartesianLayer") {
        FilterChip(selected = stacked, onClick = { stacked = !stacked }, label = { Text("Üst üste") })
        ProvideVicoTheme(rememberM3VicoTheme()) {
            CartesianChartHost(
                rememberCartesianChart(
                    rememberColumnCartesianLayer(
                        ColumnCartesianLayer.ColumnProvider.series(
                            rememberLineComponent(Fill(cs.primary), 12.dp, corners),
                            rememberLineComponent(Fill(cs.secondary), 12.dp, corners),
                            rememberLineComponent(Fill(cs.error), 12.dp, corners),
                        ),
                        stackKeyProvider = if (stacked) ColumnCartesianLayer.StackKeyProvider.Stacked
                                           else ColumnCartesianLayer.StackKeyProvider.Grouped,
                        stackSpacing = 2.dp,
                    ),
                    startAxis = VerticalAxis.rememberStart(
                        itemPlacer = VerticalAxis.ItemPlacer.step({ 5.0 }),
                        titleComponent = rememberTextComponent(TextStyle(color = cs.onSurfaceVariant, fontSize = 12.sp)),
                        title = { "bin ₺" },
                    ),
                    bottomAxis = HorizontalAxis.rememberBottom(
                        valueFormatter = dayFormatter,
                        itemPlacer = HorizontalAxis.ItemPlacer.segmented(),
                    ),
                    layerPadding = { CartesianLayerPadding(scalableStart = 8.dp, scalableEnd = 8.dp) },
                ),
                modelProducer = producer,
                modifier = Modifier.fillMaxWidth(),
                chartAreaHeight = 240.dp,
            )
        }
    }
}

@Kompozable
fun CombinedChartSection() {
    val cs = MaterialTheme.colorScheme
    var rtl by remember { mutableStateOf(false) }
    val model = remember {
        CartesianChartModel(
            ColumnCartesianLayerModel.build { series(120, 95, 60, 40, 25, 10, 5, 8, 30, 70, 90, 115) },
            LineCartesianLayerModel.build { series(5, 6, 9, 13, 18, 23, 26, 26, 22, 16, 11, 7) },
        )
    }
    Section("Vico · iki katman, dört eksen") {
        FilterChip(selected = rtl, onClick = { rtl = !rtl }, label = { Text("Sağdan sola") })
        KompozitionLocalProvider(LocalLayoutDirection provides if (rtl) LayoutDirection.Rtl else LayoutDirection.Ltr) {
            ProvideVicoTheme(rememberM3VicoTheme()) {
                val boxed = rememberAxisLabelComponent(
                    padding = Insets(horizontal = 4.dp, vertical = 1.dp),
                    background = rememberShapeComponent(Fill(cs.tertiaryContainer), RoundedCornerShape(4.dp)),
                )
                CartesianChartHost(
                    rememberCartesianChart(
                        rememberColumnCartesianLayer(
                            ColumnCartesianLayer.ColumnProvider.series(rememberLineComponent(Fill(cs.primary.copy(alpha = 0.35f)), 16.dp)),
                            verticalAxisPosition = Axis.Position.Vertical.Start,
                        ),
                        rememberLineCartesianLayer(
                            LineCartesianLayer.LineProvider.series(
                                LineCartesianLayer.rememberLine(
                                    fill = LineCartesianLayer.LineFill.colorScale(Axis.Position.Vertical.End) {
                                        Color(0xFF1E88E5) at 5
                                        Color(0xFFFB8C00) at 18
                                        Color(0xFFE53935) at 26
                                    },
                                    stroke = LineCartesianLayer.LineStroke.Continuous(thickness = 3.dp, cap = StrokeCap.Round),
                                    interpolator = LineCartesianLayer.Interpolator.catmullRom(),
                                )
                            ),
                            verticalAxisPosition = Axis.Position.Vertical.End,
                        ),
                        startAxis = VerticalAxis.rememberStart(valueFormatter = CartesianValueFormatter.decimal(suffix = " mm")),
                        topAxis = HorizontalAxis.rememberTop(
                            guideline = null,
                            valueFormatter = { _, x, _ -> "${x.toInt() + 1}" },
                            itemPlacer = HorizontalAxis.ItemPlacer.aligned({ 2 }, offset = { 1 }),
                        ),
                        endAxis = VerticalAxis.rememberEnd(
                            label = boxed,
                            guideline = null,
                            valueFormatter = CartesianValueFormatter.decimal(suffix = "°"),
                        ),
                        bottomAxis = HorizontalAxis.rememberBottom(
                            valueFormatter = { _, x, _ -> "${x.toInt() + 1}. ay" },
                            labelRotationDegrees = 45f,
                        ),
                    ),
                    model,
                    Modifier.fillMaxWidth(),
                )
            }
        }
    }
}
