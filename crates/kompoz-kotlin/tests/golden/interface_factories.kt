// (stage 16 MD) Factory functions named as the interface they make, with defaults: `#[named(dyn)]` (the builder the
// trait object's, the type namespace being the trait's), told to the other items' macros as `types(dyn Greeter(dd))`;
// a generic interface's as `dyn Repeated<_>(rd)`; a PascalCase function with defaults of no interface as `Tag(rd)`.
// Material's own (BottomAppBarState, TooltipState) through their builders, their defaults the API's.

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

fun Tag(text: String, prefix: String = "#"): String = prefix + text

fun made(): List<String> = listOf(
    Greeter().greet(),
    Greeter(punct = "?").greet(),
    Repeated("x", times = 2).all().joinToString(""),
    Tag("a"),
    Tag("b", prefix = "@"),
)

@Composable
fun Factories() {
    val greeter = remember { Greeter(name = "Kompoz") }
    val bar = remember { BottomAppBarState(initialContentOffset = 2f) }
    val tooltip = remember { TooltipState() }
    Text(greeter.greet() + " " + bar.contentOffset + " " + tooltip.isPersistent + " " + Tag("c", prefix = "%"))
}
