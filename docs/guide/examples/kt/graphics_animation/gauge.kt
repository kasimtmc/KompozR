package guide.graphics

import plyg.kompozr.foundation.*
import plyg.kompozr.graphics.Color
import plyg.kompozr.graphics.Offset
import plyg.kompozr.graphics.Size
import plyg.kompozr.graphics.Stroke
import plyg.kompozr.graphics.StrokeCap
import plyg.kompozr.graphics.dp
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.Modifier

// A Canvas draws with DrawScope's functions, in pixels of its size.
@Kompozable
fun Gauge(fraction: Float) {
    Canvas(modifier = Modifier.size(96.dp)) {
        val width = 8.dp.toPx()
        drawCircle(Color.LightGray, radius = size.minDimension / 2 - width / 2, style = Stroke(width))
        drawArc(
            Color(0xFF6750A4),
            startAngle = -90f,
            sweepAngle = 360f * fraction,
            useCenter = false,
            topLeft = Offset(width / 2, width / 2),
            size = Size(size.width - width, size.height - width),
            style = Stroke(width, cap = StrokeCap.Round),
        )
    }
}
