// Charts (kompoz-vico, after Vico): lines with a gap and an area, columns grouped, stacked and below zero, both in one
// chart with an axis of its own each, every axis in both directions; a long line scrolled and zoomed with markers, a
// line at its average and faded edges; candles whose change is animated; a donut turned by a drag, with a legend.
// Their colors are the theme's (rememberM3VicoTheme).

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
                // (all of it shown: unscrolled, Vico's host fits its content, Zoom.Content)
                scrollState = rememberVicoScrollState(scrollEnabled = false),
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
                    scrollState = rememberVicoScrollState(scrollEnabled = false),
                )
            }
        }
    }
}

// Sixty days' visitors: more than the width shows, so the chart scrolls (drag, fling, the mouse) and zooms (pinch, the
// wheel); a marker where it is pressed, one always on the best day, the average as a line.
val Visitors: List<Int> = listOf(
    120, 132, 101, 134, 190, 230, 210, 182, 191, 234, 290, 330, 310, 280, 250, 221, 241, 262, 290, 311,
    330, 352, 341, 320, 298, 270, 251, 240, 262, 284, 301, 331, 362, 390, 412, 380, 352, 330, 310, 288,
    270, 260, 281, 300, 322, 351, 371, 392, 420, 451, 433, 410, 392, 371, 350, 342, 361, 380, 402, 430,
)

@Kompozable
fun ScrollingChartSection() {
    val cs = MaterialTheme.colorScheme
    val scope = rememberCoroutineScope()
    val scrollState = rememberVicoScrollState(initialScroll = Scroll.Absolute.End)
    val zoomState = rememberVicoZoomState(initialZoom = Zoom.x(14.0), minZoom = Zoom.Content)
    val model = remember { CartesianChartModel(LineCartesianLayerModel.build { series(Visitors) }) }
    val average = Visitors.sum().toDouble() / Visitors.size
    Section("Vico · kaydırma, yakınlaştırma, işaretçi") {
        Text("Altmış günün ziyaretçileri: sürükleyin, iki parmakla ya da tekerlekle yakınlaştırın, bir güne basın.",
             color = cs.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(onClick = { scope.launch { scrollState.animateScroll(Scroll.Absolute.Start) } }) { Text("Başa") }
            OutlinedButton(onClick = { scope.launch { scrollState.animateScroll(Scroll.Absolute.End) } }) { Text("Sona") }
            OutlinedButton(onClick = { scope.launch { zoomState.animateZoom(Zoom.Content) } }) { Text("Tümü") }
        }
        ProvideVicoTheme(rememberM3VicoTheme()) {
            val labelStyle = TextStyle(color = cs.onSurface, fontSize = 12.sp)
            val marker = rememberDefaultCartesianMarker(
                label = rememberTextComponent(
                    labelStyle,
                    padding = Insets(horizontal = 8.dp, vertical = 4.dp),
                    background = rememberShapeComponent(
                        Fill(cs.surfaceContainerHighest),
                        MarkerCornerBasedShape(RoundedCornerShape(6.dp)),
                    ),
                ),
                valueFormatter = DefaultCartesianMarker.ValueFormatter.default(suffix = " kişi", decimalCount = 0),
                indicator = { color -> ShapeComponent(Fill(color), CircleShape, strokeFill = Fill(cs.surface), strokeThickness = 2.dp) },
                indicatorSize = 10.dp,
                guideline = rememberLineComponent(Fill(cs.outlineVariant), 1.dp),
            )
            val best = Visitors.indexOf(Visitors.max())
            CartesianChartHost(
                rememberCartesianChart(
                    rememberLineCartesianLayer(
                        LineCartesianLayer.LineProvider.series(
                            LineCartesianLayer.rememberLine(
                                fill = LineCartesianLayer.LineFill.single(Fill(cs.primary)),
                                areaFill = LineCartesianLayer.AreaFill.single(
                                    Fill(Brush.verticalGradient(listOf(cs.primary.copy(alpha = 0.3f), Color.Transparent)))
                                ),
                            )
                        )
                    ),
                    startAxis = VerticalAxis.rememberStart(),
                    bottomAxis = HorizontalAxis.rememberBottom(valueFormatter = { _, x, _ -> "${x.toInt() + 1}" }),
                    marker = marker,
                    fadingEdges = rememberFadingEdges(),
                    decorations = listOf(
                        HorizontalLine(
                            y = { average },
                            line = rememberLineComponent(Fill(cs.tertiary), 1.dp),
                            labelComponent = rememberTextComponent(TextStyle(color = cs.tertiary, fontSize = 11.sp)),
                            label = { "ortalama" },
                        )
                    ),
                    persistentMarkers = { marker at best },
                ),
                model,
                Modifier.fillMaxWidth(),
                scrollState = scrollState,
                zoomState = zoomState,
            )
        }
    }
}

// Two weeks' prices, the next two weeks' on a click: the change animated.
val Prices: List<List<Double>> = listOf(
    listOf(10.0, 11.5, 11.0, 12.5, 12.0, 13.5, 13.0, 12.0, 12.5, 14.0, 13.5, 15.0, 14.0, 14.5),
    listOf(14.5, 13.0, 13.5, 12.0, 12.5, 11.0, 12.0, 13.0, 12.5, 11.5, 12.0, 13.5, 14.0, 13.0),
)

@Kompozable
fun CandlestickChartSection() {
    val cs = MaterialTheme.colorScheme
    var week by remember { mutableStateOf(0) }
    val producer = remember { CartesianChartModelProducer() }
    LaunchedEffect(week) {
        val closing = Prices[week % 2]
        val opening = listOf(closing[0] - 0.5) + closing.dropLast(1)
        producer.runTransaction {
            candlestickSeries(
                opening = opening,
                closing = closing,
                low = opening.indices.map { minOf(opening[it], closing[it]) - 0.75 },
                high = opening.indices.map { maxOf(opening[it], closing[it]) + 0.75 },
            )
        }
    }
    Section("Vico · CandlestickCartesianLayer") {
        FilterChip(selected = week % 2 == 1, onClick = { week++ }, label = { Text("Sonraki iki hafta") })
        ProvideVicoTheme(rememberM3VicoTheme()) {
            CartesianChartHost(
                rememberCartesianChart(
                    rememberCandlestickCartesianLayer(
                        CandlestickCartesianLayer.CandleProvider.rememberAbsoluteRelative(),
                        candleSpacing = 6.dp,
                    ),
                    startAxis = VerticalAxis.rememberStart(valueFormatter = CartesianValueFormatter.decimal(suffix = " ₺")),
                    bottomAxis = HorizontalAxis.rememberBottom(guideline = null),
                    marker = rememberDefaultCartesianMarker(rememberTextComponent(TextStyle(color = cs.onSurface, fontSize = 12.sp))),
                ),
                modelProducer = producer,
                modifier = Modifier.fillMaxWidth(),
                scrollState = rememberVicoScrollState(scrollEnabled = false),
            )
        }
    }
}

// A day's hours: a donut, its slices labeled out of it, turned by a drag; other values animated in.
@Kompozable
fun PieChartSection() {
    val cs = MaterialTheme.colorScheme
    var weekend by remember { mutableStateOf(false) }
    val producer = remember { PieChartModelProducer() }
    LaunchedEffect(weekend) {
        producer.runTransaction {
            pieModel { if (weekend) series(9, 2, 6, 7) else series(7, 9, 2, 6) }
        }
    }
    val names = listOf("uyku", "iş", "yol", "serbest")
    val colors = listOf(cs.primary, cs.tertiary, cs.error, cs.secondary)
    val label = rememberTextComponent(TextStyle(color = cs.onSurface, fontSize = 12.sp))
    Section("Vico · PieChart") {
        FilterChip(selected = weekend, onClick = { weekend = !weekend }, label = { Text("Hafta sonu") })
        PieChartHost(
            rememberPieChart(
                sliceProvider = PieChart.SliceProvider.series(
                    colors.map { color ->
                        PieChart.Slice(
                            Fill(color),
                            label = PieChart.SliceLabel.Outside(label, lineColor = cs.outline),
                        )
                    }
                ),
                spacing = 3.dp,
                innerSize = PieSize.Inner.fixed(90.dp),
                valueFormatter = { _, value, index -> "${names[index]} ${value.toInt()} sa" },
                legend = rememberHorizontalLegend(
                    items = {
                        names.forEachIndexed { i, name ->
                            add(LegendItem(ShapeComponent(Fill(colors[i]), CircleShape), label, name))
                        }
                    },
                    padding = Insets(top = 12.dp),
                ),
            ),
            producer,
            Modifier.fillMaxWidth(),
            rotationState = rememberPieRotationState(rotationEnabled = true),
            chartAreaHeight = 200.dp,
        )
    }
}
