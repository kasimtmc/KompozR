package guide.testing

import androidx.compose.material3.*
import androidx.compose.runtime.*

// The UI under test, in Kotlin's syntax; its test is written in Rust (kompoz::test), calling it as a Rust function.
@Composable
fun Likes() {
    var likes by remember { mutableStateOf(0) }
    Button(onClick = { likes++ }) { Text("Likes: $likes") }
}
