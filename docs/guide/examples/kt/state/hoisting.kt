package guide.state

import plyg.kompozr.foundation.*
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*

// Stateless: shows a value and says when the user wants it changed.
@Kompozable
fun Stepper(value: Int, onValueChange: (Int) -> Unit) {
    Row {
        Button(onClick = { onValueChange(value - 1) }) { Text("-") }
        Text("$value")
        Button(onClick = { onValueChange(value + 1) }) { Text("+") }
    }
}

// The state lives in the caller, which can share it; rememberSaveable keeps it across a restart.
@Kompozable
fun Order() {
    var cups by rememberSaveable { mutableStateOf(1) }
    Column {
        Stepper(value = cups, onValueChange = { cups = it.coerceAtLeast(0) })
        Text(if (cups == 0) "No coffee" else "$cups cups")
    }
}
