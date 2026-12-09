package guide.charts

import plyg.kompozr.foundation.fillMaxWidth
import plyg.kompozr.graphics.Color
import plyg.kompozr.graphics.dp
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.Modifier
import plyg.kompozr.vico.*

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
