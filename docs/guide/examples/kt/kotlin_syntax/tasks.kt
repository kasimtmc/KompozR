package guide.kotlin

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*

data class Task(val title: String, val done: Boolean = false)

sealed interface Filter {
    object All : Filter
    object Pending : Filter
    data class Search(val text: String) : Filter
}

fun List<Task>.visible(filter: Filter): List<Task> = when (filter) {
    Filter.All -> this
    Filter.Pending -> this.filter { !it.done }
    is Filter.Search -> this.filter { it.title.contains(filter.text, ignoreCase = true) }
}

@Composable
fun TaskList(tasks: List<Task>, filter: Filter) {
    val shown = tasks.visible(filter)
    Column {
        Text("${shown.size} of ${tasks.size}")
        shown.forEach { task -> Text(if (task.done) "✓ ${task.title}" else task.title) }
    }
}
