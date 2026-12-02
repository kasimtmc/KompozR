package guide.kotlin

import plyg.kompozr.foundation.*
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*

data class Task(val title: String, val done: Boolean = false)

sealed interface Filter {
    object All : Filter
    object Open : Filter
    data class Search(val text: String) : Filter
}

fun List<Task>.visible(filter: Filter): List<Task> = when (filter) {
    Filter.All -> this
    Filter.Open -> filter { !it.done }
    is Filter.Search -> filter { it.title.contains(filter.text, ignoreCase = true) }
}

@Kompozable
fun TaskList(tasks: List<Task>, filter: Filter) {
    val shown = tasks.visible(filter)
    Column {
        Text("${shown.size} of ${tasks.size}")
        shown.forEach { task -> Text(if (task.done) "✓ ${task.title}" else task.title) }
    }
}
