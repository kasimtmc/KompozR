// (stage 18 E) Compose's Fill, and Vico's by another name.

import dev.kompozr.foundation.Canvas
import dev.kompozr.foundation.fillMaxSize
import dev.kompozr.foundation.size
import dev.kompozr.graphics.Color
import dev.kompozr.graphics.Fill
import dev.kompozr.graphics.dp
import dev.kompozr.vico.CartesianChartHost
import dev.kompozr.vico.CartesianChartModel
import dev.kompozr.vico.ColumnCartesianLayer
import dev.kompozr.vico.ColumnCartesianLayerModel
import dev.kompozr.vico.Fill as ChartFill
import dev.kompozr.vico.rememberCartesianChart
import dev.kompozr.vico.rememberColumnCartesianLayer
import dev.kompozr.vico.rememberLineComponent

fun paint(color: Color): ChartFill = ChartFill(color)

@Kompozable
fun BothFills() {
    Column {
        Canvas(Modifier.size(10.dp)) { drawRect(Color.Blue, style = Fill) }
        CartesianChartHost(
            rememberCartesianChart(
                rememberColumnCartesianLayer(
                    ColumnCartesianLayer.ColumnProvider.series(rememberLineComponent(paint(Color.Red), 12.dp))
                )
            ),
            remember { CartesianChartModel(ColumnCartesianLayerModel.build { series(1, 2) }) },
        )
    }
}
