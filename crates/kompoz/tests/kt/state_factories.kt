// State factory functions named as the interface they make, with Compose's defaults (Kotlin's syntax): Material's
// BottomAppBarState(), TooltipState(), TimePickerState(…), DatePickerState(locale), foundation's
// BasicTooltipState(), animation's SizeTransform(), and the user's own
// `interface Greeter` with its `fun Greeter(…)` (and a generic one), called with their arguments left out or named.
// crates/kompoz/tests/named_forms.rs runs them beside the Rust form.

import androidx.compose.animation.SizeTransform
import androidx.compose.foundation.BasicTooltipState
import androidx.compose.material3.*
import androidx.compose.runtime.*
import java.util.Locale

interface Greeter {
    fun greet(): String
}

fun Greeter(name: String = "Bo", punct: String = "!"): Greeter = object : Greeter {
    override fun greet(): String = "Hi " + name + punct
}

interface Repeated<T> {
    fun all(): List<T>
}

class Times<T>(val value: T, val times: Int) : Repeated<T> {
    override fun all(): List<T> = (1..times).map { value }
}

fun <T> Repeated(value: T, times: Int = 1): Repeated<T> = Times(value, times)

// (a PascalCase function with defaults, of no interface: its builder its own hidden type's)
fun Tag(text: String, prefix: String = "#"): String = prefix + text

/// Each factory made outside composition, its state read back as text.
fun factoryStates(): List<String> {
    val bar = BottomAppBarState()
    val moved = BottomAppBarState(initialHeightOffset = -3f, initialContentOffset = 2f)
    val tooltip = TooltipState()
    val transient = TooltipState(isPersistent = false)
    val basic = BasicTooltipState(initialIsVisible = true)
    val time = TimePickerState(21, 5, false)
    val minutes = TimePickerState(8, 30, true, initialSelection = TimePickerSelectionMode.Minute)
    val size = SizeTransform()
    val unclipped = SizeTransform(clip = false)
    return listOf(
        "bar " + (bar.heightOffsetLimit == -Float.MAX_VALUE) + " " + (bar.heightOffset == 0f) + " " +
            (bar.contentOffset == 0f),
        "moved " + (moved.heightOffset == -3f) + " " + (moved.contentOffset == 2f),
        "tooltip " + tooltip.isVisible + " " + tooltip.isPersistent,
        "transient " + transient.isPersistent,
        "basic " + basic.isVisible + " " + basic.isPersistent,
        "time " + time.hour + " " + time.minute + " " + (time.selection == TimePickerSelectionMode.Hour),
        "minutes " + (minutes.selection == TimePickerSelectionMode.Minute),
        "size " + size.clip + " " + unclipped.clip,
        Greeter().greet(),
        Greeter(punct = "?").greet(),
        Greeter("Ada").greet(),
        Repeated("x", times = 3).all().joinToString(""),
        Repeated(7).all().joinToString(""),
        Tag("a") + Tag("b", prefix = "@"),
    )
}

@Composable
fun StateFactories() {
    val bar = remember { BottomAppBarState(initialHeightOffsetLimit = -80f) }
    val tooltip = remember { TooltipState(isPersistent = false) }
    val greeter = remember { Greeter(name = "Kompoz") }
    val dates = remember { DatePickerState(Locale("en"), initialSelectedDateMillis = 0L) }
    Text(
        "composed " + (bar.heightOffsetLimit == -80f) + " " + tooltip.isPersistent + " " + greeter.greet() + " " +
            (dates.selectedDateMillis == 0L)
    )
}
