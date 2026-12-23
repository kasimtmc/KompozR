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
