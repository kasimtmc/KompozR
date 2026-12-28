// (stage 16) The statements and expressions translated last, and what Kotlin itself refuses of them (each an error
// saying it is Kotlin's rule, at its construct).

class Cell(var n: Int)

data class Point(var x: Int, var y: Int)

// An assignment and increments through a safe call: `c` bound once and lent, nothing done where it is null; to a
// parenthesized place.
fun safeCalls(c: Cell?, p: Point?): Int? {
    c?.n = 1
    c?.n += 2
    c?.n++
    p?.x = 3
    var k = 0
    (k) = 4
    (k)++
    return c?.n--
}

// A local function's vararg; an infix local extension; an extension property of a function type.
val ((Int) -> Int).atZero: Int
    get() = this(0)

fun locals(f: (Int) -> Int): Int {
    fun sum(vararg xs: Int): Int = xs.sum()
    infix fun Int.minus2(o: Int) = this - o * 2
    return sum(1, 2, 3) + (5 minus2 1) + f.atZero
}

// Local classes in a loop's block and in a member function.
fun inLoop(xs: List<Int>): Int {
    var total = 0
    for (x in xs) {
        class Twice(val v: Int)
        total += Twice(x).v * 2
    }
    return total
}

class Maker {
    fun make(): Int {
        class Local(val a: Int)
        return Local(1).a
    }
}

// Class literals: of a value (its runtime class), of a type that isn't a ViewModel.
fun sameClass(a: Any, b: String): Boolean = a::class == b::class && b::class == String::class

// Jumps out of an annotated lambda and an inline infix function's.
inline infix fun Int.then(block: (Int) -> Int): Int = block(this)

fun jumps(xs: List<Int>): Int {
    xs.forEach(@Suppress("UNUSED") { if (it < 0) return it })
    return 1 then { if (it > 0) return 0; it }
}

// The suspending twin of an extension inline function.
inline fun Int.timesDo(block: (Int) -> Unit) {
    for (i in 0 until this) block(i)
}

// What Kotlin refuses.
val (first, second) = Pair(1, 2)

fun refused(c: Cell) {
    val (a, b)
    val Int.twice: Int
    typealias Name = String
    break
    val s = super
    c.n() = 3
}
