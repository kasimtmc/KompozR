package guide.state

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable

// Stateless: shows a value and says when the user wants it changed.
@Composable
fun Stepper(value: Int, onValueChange: (Int) -> Unit) {
    Row {
        Button(onClick = { onValueChange(value - 1) }) { Text("-") }
        Text("$value")
        Button(onClick = { onValueChange(value + 1) }) { Text("+") }
    }
}

// The state lives in the caller, which can share it; rememberSaveable keeps it across a restart.
@Composable
fun Order() {
    var cups by rememberSaveable { mutableStateOf(1) }
    Column {
        Stepper(value = cups, onValueChange = { cups = it.coerceAtLeast(0) })
        Text(if (cups == 0) "No coffee" else "$cups cups")
    }
}
