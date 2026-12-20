// (stage 17 K12) Types named as Rust's prelude names, and what an extension's body reaches without `this.`.

// ---- types named as Rust's prelude's: `Kt` and the name in Rust, the module's own Rust keeping the prelude's -------

interface Sized {
    val size: Int

    fun twice(): Int = size * 2

    // (a generic function: the interface's extension trait, `impl<S: KtSized + ?Sized>`)
    fun <T> tag(t: T): String = "$t:$size"
}

class Box2(override val size: Int) : Sized

interface Send {
    fun send(): String
}

class Mail : Send {
    override fun send() = "mail"
}

open class Clone(val n: Int) {
    open fun c() = n
}

class Clone2 : Clone(3) {
    override fun c() = 9
}

class Default(val v: Int)

data class Result(val ok: Boolean)

interface Copy<out T> {
    fun get(): T
}

class CopyOf(val x: Int) : Copy<Int> {
    override fun get() = x
}

fun interface Fn {
    fun run(x: Int): Int
}

interface Drop

class Drops : Drop

enum class Option { A, B }

object Sync {
    val n = 1
}

sealed class Ord {
    object Less : Ord()

    data class Eq(val n: Int) : Ord()
}

class Ok(val v: Int)

object None

typealias Vec = List<Int>

typealias From = Int

class Shape {
    class Clone(val k: Int)
}

fun <T : Sized> biggest(xs: List<T>): Int = xs.maxOf { it.size }

fun total(v: Vec): From = v.sum()

fun Sized.thrice() = size * 3

val Sized.four: Int get() = size * 4

fun Shape.Clone.doubled() = k * 2

fun prelude(): String {
    val s: Sized = Box2(3)
    val m: Send = Mail()
    val f = Fn { it + 1 }
    val c: Clone = Clone2()
    val o: Ord = Ord.Eq(2)
    val list: List<Sized> = listOf(Box2(1))
    return "${s.size} ${s.twice()} ${s.tag("a")} ${s.thrice()} ${s.four} ${m.send()} ${Clone(2).n} ${c.c()} " +
        "${Default(4).v} ${Result(true)} ${biggest(listOf(Box2(1), Box2(5)))} ${CopyOf(3).get()} ${f.run(1)} " +
        "${Option.B} ${Sync.n} $o ${Drops() is Drop} ${list.size} ${Ok(2).v} ${None == None} ${total(listOf(1, 2))} " +
        "${Shape.Clone(4).doubled()}"
}

// ---- an extension's body: its receiver's members without `this.` ---------------------------------------------------

val String.twin get() = length * 2
val String.twin2: Int get() = this.length + 1
val String.shout get() = uppercase() + first()

fun String.excl() = "$this!"

// (another extension's function and property of the receiver's type)
val String.both get() = excl() + twin

// (an extension function's too)
fun String.lengthTwice() = length * 2 + twin

fun String.loud() = uppercase() + excl()

// (a generic receiver's: a list's `get`, `size`, `takeLast`)
val <T> List<T>.second: T get() = get(1)
val <T> List<T>.half get() = size / 2
val <T> List<T>.lastTwo get() = takeLast(2)

fun List<Int>.total() = sum() + size

// (a nullable receiver's: a value that isn't null has them too)
val String?.orEmpty2: String get() = this ?: ""
val String?.len0: Int get() = this?.length ?: 0
val String?.blank get() = isNullOrEmpty()

fun String?.describe() = if (isNullOrEmpty()) "none" else "some"

// (a user's interface's: another extension property of it, its members; given a class's value)
val Sized.five get() = four + 1

fun extensions(): String {
    val missing: String? = null
    return "${"ab".twin} ${"ab".twin2} ${"ab".shout} ${"ab".both} ${"ab".lengthTwice()} ${"ab".loud()} " +
        "${listOf(1, 2, 3).second} ${listOf(1, 2, 3, 4).half} ${listOf(1, 2, 3).lastTwo} ${listOf(1, 2).total()} " +
        "[${missing.orEmpty2}] ${"x".len0} ${missing.len0} ${"".blank} ${"q".blank} ${missing.describe()} " +
        "${"z".describe()} ${Box2(1).five} ${Box2(2).thrice()} ${Box2(2).four}"
}

// ---- an open class's extensions: on its objects and on its subclasses' values -------------------------------------

open class Base(val n: Int) {
    open fun c() = n
}

class Sub : Base(3) {
    override fun c() = 9
}

fun Base.g() = n + c()

val Base.h get() = n * 2

fun Base.g2() = g() * 10 + h

fun opens(): String {
    val b: Base = Sub()
    // (`b` used again after a by-value extension: given a clone of it)
    return "${b.g()} ${b.h} ${b.g2()} ${Sub().g()} ${Sub().h} ${b.g()} ${Base(1).g2()}"
}
