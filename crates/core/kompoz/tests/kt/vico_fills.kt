// (stage 18 E) Compose's Fill, and Vico's by another name.

import plyg.kompozr.foundation.Canvas
import plyg.kompozr.foundation.fillMaxSize
import plyg.kompozr.foundation.size
import plyg.kompozr.graphics.Color
import plyg.kompozr.graphics.Fill
import plyg.kompozr.graphics.dp
import plyg.kompozr.vico.CartesianChartHost
import plyg.kompozr.vico.CartesianChartModel
import plyg.kompozr.vico.ColumnCartesianLayer
import plyg.kompozr.vico.ColumnCartesianLayerModel
import plyg.kompozr.vico.Fill as ChartFill
import plyg.kompozr.vico.rememberCartesianChart
import plyg.kompozr.vico.rememberColumnCartesianLayer
import plyg.kompozr.vico.rememberLineComponent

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
