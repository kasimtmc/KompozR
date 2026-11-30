// navigation3-runtime 1.2.2's samples: ListDetailNavDisplaySample.kt as Compose writes it (from its `package` line on,
// unchanged): a back stack shown as one pane in a compact window, as a list and a detail beside it otherwise — the
// window's width class material3-window-size-class's `calculateWindowSizeClass(LocalActivity.current!!)` (stage 15
// closing: activity-compose's LocalActivity, KompozR's app activity on every platform, its window the host's), an
// entry's metadata saying it is a supporting pane (shown beside the one before it), the display's default back
// popping the caller's list. Checked by kotlin_navigation3.rs (its module `list_detail`), through the caller after the
// sample (the test's own).
//
package androidx.navigation3.runtime.samples

import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Text
import androidx.compose.material3.windowsizeclass.ExperimentalMaterial3WindowSizeClassApi
import androidx.compose.material3.windowsizeclass.WindowWidthSizeClass
import androidx.compose.material3.windowsizeclass.calculateWindowSizeClass
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.navigation3.runtime.NavEntry
import androidx.navigation3.runtime.NavEntryDecorator
import androidx.navigation3.runtime.rememberDecoratedNavEntries
import androidx.navigation3.runtime.samples.ListDetailNavDisplay.IS_SUPPORTING_PANE

object ListDetailNavDisplay {
    internal const val IS_SUPPORTING_PANE = "isSupportingPane"

    fun isSupportingPane(value: Boolean) = mapOf(IS_SUPPORTING_PANE to value)
}

@OptIn(ExperimentalMaterial3WindowSizeClassApi::class)
@Composable
fun <T : Any> ListDetailNavDisplay(
    backstack: List<T>,
    modifier: Modifier = Modifier,
    entryDecorators: List<NavEntryDecorator<T>> = emptyList(),
    onBack: () -> Unit = { if (backstack is MutableList) backstack.removeAt(backstack.size - 1) },
    windowWidthSizeClass: WindowWidthSizeClass =
        calculateWindowSizeClass(LocalActivity.current!!).widthSizeClass,
    entryProvider: (key: T) -> NavEntry<T>,
) {
    val isSinglePaneLayout = (windowWidthSizeClass == WindowWidthSizeClass.Compact)
    BackHandler(isSinglePaneLayout && backstack.size > 1, onBack)
    val entries = rememberDecoratedNavEntries(backstack, entryDecorators, entryProvider)
    val lastEntry = entries.last()
    if (isSinglePaneLayout) {
        Box(modifier = modifier) { lastEntry.Content() }
    } else {
        Row {
            var rightEntry: NavEntry<T>? = null
            val leftEntry: NavEntry<T>?
            val isSupportingPane = lastEntry.metadata[IS_SUPPORTING_PANE]?.equals(true) ?: false
            if (isSupportingPane) {
                // Display the penultimate entry in the left pane
                leftEntry = entries[entries.size - 2]
                // Display the last entry in the right pane
                rightEntry = lastEntry
            } else {
                // Display the last entry in the left pane
                leftEntry = lastEntry
            }
            // Left pane
            Box(modifier = modifier.fillMaxWidth(0.5F)) { leftEntry.Content() }
            // Right pane
            Box(modifier = modifier.fillMaxWidth()) {
                if (rightEntry == null) {
                    Text("Please select an item")
                } else {
                    rightEntry.Content()
                }
            }
        }
    }
}

// ---- The test's caller (not the sample's) ----
// A back stack of texts (Compose's state list: a MutableList); buttons pushing a supporting pane and a plain entry,
// the display's default back popping the caller's list.

@Composable
fun ListDetailNavDisplayDemo() {
    val backStack = remember { mutableStateListOf("Liste") }
    Column {
        Text("yığın ${backStack.joinToString("/")}")
        Button(onClick = { backStack.add("Ayrıntı") }) { Text("ayrıntı") }
        Button(onClick = { backStack.add("Başka") }) { Text("başka") }
        ListDetailNavDisplay(backstack = backStack) { key ->
            NavEntry(
                key,
                metadata = if (key == "Ayrıntı") ListDetailNavDisplay.isSupportingPane(true) else emptyMap(),
            ) {
                Text("ekran $key")
            }
        }
    }
}
