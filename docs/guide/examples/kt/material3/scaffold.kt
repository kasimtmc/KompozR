package guide.material

import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun NotesScreen() {
    val snackbars = remember { SnackbarHostState() }
    val scope = rememberCoroutineScope()
    var notes by remember { mutableStateOf(listOf<String>()) }
    Scaffold(
        topBar = { TopAppBar(title = { Text("Notes") }) },
        snackbarHost = { SnackbarHost(snackbars) },
        floatingActionButton = {
            FloatingActionButton(onClick = {
                notes = notes + "Note ${notes.size + 1}"
                scope.launch { snackbars.showSnackbar("Note added") }
            }) {
                Icon(Icons.Filled.Add, contentDescription = "Add a note")
            }
        },
    ) { padding ->
        // The content gets the space the bars leave as padding.
        Column(modifier = Modifier.padding(padding).padding(16.dp)) {
            if (notes.isEmpty()) Text("No notes yet")
            notes.forEach { Text(it) }
        }
    }
}
