// Stage 16: object expressions with state of their own — `var` and delegated overrides, `init` blocks in order with
// the properties' initializers, overrides computed by their getters, an interface by delegation, a user's
// interface's suspending function — and what Kotlin rejects in them.

interface Counter {
    val count: Int
    var label: String
    fun bump(): Int
}

fun makeCounter(start: Int): Counter {
    var outside = 0
    return object : Counter {
        override var count = start
        override var label = "sayaç"
        val step = 2
        init {
            println("init $count")
        }
        override fun bump(): Int {
            count += step
            outside++
            return count
        }
    }
}

abstract class Plate(val name: String) {
    abstract val area: Int
}

fun square(side: Int): Plate = object : Plate("kare") {
    override val area get() = side * side
}

interface Greeter {
    fun greet(): String
    fun bye(): String = "hoşça kal"
}

fun loud(g: Greeter): Greeter = object : Greeter by g {
    override fun greet() = g.greet().uppercase()
}

interface Loader {
    suspend fun load(key: String): String
}

fun loader(prefix: String): Loader = object : Loader {
    override suspend fun load(key: String) = prefix + key
}

sealed class Mode

fun anyMode(n: Int): Mode = object : Mode() {
    val x = n
}

class Closed(val n: Int)

fun closed(n: Int): Any = object : Closed(n) {
    val y = n
}

fun freshMode(): Mode = object : Mode() {
    val z = 1
}

interface Wrapper {
    fun <T> wrap(x: T): List<T>
}

fun repeater(times: Int): Wrapper = object : Wrapper {
    override fun <T> wrap(x: T): List<T> = (1..times).map { x }
}
