package guide.state

import kotlinx.coroutines.delay
import plyg.kompozr.foundation.*
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*

@Kompozable
fun Stopwatch() {
    var running by remember { mutableStateOf(false) }
    var seconds by remember { mutableStateOf(0) }
    // Started when `running` becomes true, cancelled when it changes again or the composable leaves.
    LaunchedEffect(running) {
        while (running) {
            delay(1000)
            seconds++
        }
    }
    // Recomputed only when `seconds` changes, and only tells its readers when the result changes.
    val minutes by remember { derivedStateOf { seconds / 60 } }
    Column {
        Text("$minutes min ${seconds % 60} s")
        Button(onClick = { running = !running }) { Text(if (running) "Stop" else "Start") }
    }
}
