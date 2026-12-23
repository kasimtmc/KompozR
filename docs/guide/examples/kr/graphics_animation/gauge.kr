package guide.graphics

import dev.kompozr.foundation.*
import dev.kompozr.graphics.Color
import dev.kompozr.graphics.Offset
import dev.kompozr.graphics.Size
import dev.kompozr.graphics.Stroke
import dev.kompozr.graphics.StrokeCap
import dev.kompozr.graphics.dp
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier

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
