package guide.layout

import kotlin.math.roundToInt
import dev.kompozr.foundation.*
import dev.kompozr.graphics.Color
import dev.kompozr.graphics.Dp
import dev.kompozr.graphics.Offset
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.LocalDensity
import dev.kompozr.ui.Modifier
import dev.kompozr.ui.pointerInput

// Sizes are written in dp; pointer positions, drawing and layout are in pixels. The density converts.
@Kompozable
fun TapRuler() {
    val density = LocalDensity.current
    var tapped by remember { mutableStateOf("Tap the ruler") }
    Column {
        Text("24 dp = ${with(density) { 24.dp.roundToPx() }} px")
        Canvas(
            modifier = Modifier
                .size(240.dp, 48.dp)
                .pointerInput(Unit) {
                    detectTapGestures(onTap = { offset ->
                        // A tap's position is in pixels: toDp gives it in dp.
                        val x: Dp = with(density) { offset.x.toDp() }
                        tapped = "Tapped at ${x.value.roundToInt()} dp"
                    })
                },
        ) {
            // DrawScope is a Density: toPx gives the ticks' dp in this screen's pixels.
            val step = 24.dp.toPx()
            var x = 0f
            while (x <= size.width) {
                drawLine(Color.Gray, Offset(x, 0f), Offset(x, 12.dp.toPx()))
                x += step
            }
        }
        Text(tapped)
    }
}
