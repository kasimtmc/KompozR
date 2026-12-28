// (stage 16) Declarations translated since stage 16 — tailrec, extensions of nullable and function types,
// `protected`, `expect`/`actual`/`external`, member extensions (functions and properties), composable members of
// interfaces, constructors delegating to `super`, a generic sealed class's case of other arguments, nested types of
// type arguments — and what Kotlin itself rejects, its errors.

tailrec fun gcd(a: Int, b: Int): Int = if (b == 0) a else gcd(b, a % b)

fun String?.orDash(): String = if (this == null) "-" else this

fun (() -> Int).twice(): Int = this() + this()

open class Meter {
    protected var stride = 2
    fun walk(n: Int) = n + stride
}

fun peek(m: Meter) = m.stride

expect fun platformName(): String
actual fun platformName(): String = "kompoz"

external fun scaled(x: Int): Int

interface Formatter {
    val Int.doubled: Int
    fun Int.formatted(): String = "$this/$doubled"
}

interface Screen {
    val title: String

    @Kompozable
    fun Header() {
        Text(title)
    }
}

open class Shape(val tag: String)

class Circle : Shape {
    constructor(n: Int) : super("n$n")
}

sealed class Outcome<out T> {
    data class Many<T>(val items: List<T>) : Outcome<List<T>>()
}

fun entries(e: Map.Entry<String, Int>): Int = e.value

// Kotlin's errors:
open class Bad {
    val (a, b) = Pair(1, 2)
    const fun f() = 1
}

data class Sized(val n: Int) {
    constructor(s: String) : super()
}

open fun topLevelOpen() = 1
