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
