package guide.state

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*

@Composable
fun Counter() {
    // Remembered across recompositions; reading it in Text subscribes this scope to it.
    var count by remember { mutableStateOf(0) }
    Row {
        Text("Count: $count")
        Button(onClick = { count++ }) { Text("Add") }
    }
}
