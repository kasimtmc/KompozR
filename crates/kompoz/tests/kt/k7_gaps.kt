// (stage 17 K7) Kotlin stage 16 left as KompozR's errors or written another way, written as Kotlin writes it.

// ---- object expressions ----------------------------------------------------------------------------------------

interface Source<T> {
    fun get(): T
}

// An object expression in a generic class's accessor, of the class's type parameter.
class Holder<T>(val value: T) {
    val source: Source<T>
        get() = object : Source<T> {
            override fun get(): T = value
        }

    var last: T = value
    val described: String
        get() {
            val s = object : Source<String> {
                override fun get(): String = "held $value, last $last"
            }
            return s.get()
        }
}

fun accessorObjects(): String {
    val h = Holder(4)
    h.last = 7
    return "${h.source.get()} ${Holder("pear").source.get()} ${h.described}"
}

interface Mapper {
    fun <R> map(f: (Int) -> R): R
}

interface Shower {
    fun Int.shown(): String
    fun show(x: Int): String = x.shown()
}

// A generic override in a member function, using a `var` (the object's and the function's one), a local function, an
// untyped `val` and the class's property.
class Maker(val base: Int) {
    fun mapper(): Mapper {
        var count = 1
        fun twice(x: Int) = x * 2
        val untyped = base + 1
        val m = object : Mapper {
            override fun <R> map(f: (Int) -> R): R {
                count++
                return f(twice(untyped) + count * 100 + base)
            }
        }
        count = 10
        return m
    }
}

fun mappedInMember(): String {
    val m = Maker(1).mapper()
    return m.map { "v$it" } + " " + m.map { it + 1 }
}

// A generic override in a lambda.
fun mappedInLambda(): String {
    val make = { k: Int ->
        object : Mapper {
            override fun <R> map(f: (Int) -> R): R = f(k)
        }
    }
    return make(5).map { "k$it" }
}

// A member extension of an object expression, using a `var` assigned after it.
fun shownWithVar(): String {
    var prefix = "#"
    val s = object : Shower {
        override fun Int.shown(): String = prefix + this
    }
    val first = s.show(3)
    prefix = "n"
    return first + " " + s.show(4)
}

// An inner class of an object expression in a class's member, using the object's state and the class's.
interface Counter {
    fun next(): Int
}

class Steps(val by: Int) {
    fun counter(): Counter = object : Counter {
        var n = 0

        inner class Step(val times: Int) {
            fun go() {
                n += by * times
            }
        }

        override fun next(): Int {
            Step(2).go()
            return n
        }
    }
}

fun innerSteps(): String {
    val c = Steps(3).counter()
    c.next()
    return "${c.next()}"
}

// Object expressions with generic overrides elsewhere: a top-level property's value, a property's initializer, a
// companion's function, an object's, an extension's (its receiver), a local function's; member extension properties.
val topMapper: Mapper = object : Mapper {
    override fun <R> map(f: (Int) -> R): R = f(1)
}

class Initialized(val k: Int) {
    val m: Mapper = run {
        var seen = 0
        object : Mapper {
            override fun <R> map(f: (Int) -> R): R {
                seen++
                return f(k * 10 + seen)
            }
        }
    }

    companion object {
        fun make(j: Int): Mapper = object : Mapper {
            override fun <R> map(f: (Int) -> R): R = f(j)
        }
    }
}

object Registry {
    var base = 3
    fun mapper(): Mapper = object : Mapper {
        override fun <R> map(f: (Int) -> R): R = f(base)
    }
}

fun Int.extMapper(): Mapper = object : Mapper {
    override fun <R> map(f: (Int) -> R): R = f(this@extMapper * 2)
}

fun inLocalFun(): String {
    fun make(n: Int): Mapper {
        val local = n * 3
        return object : Mapper {
            override fun <R> map(f: (Int) -> R): R = f(local)
        }
    }
    return make(2).map { "$it" }
}

interface Teller {
    fun Int.shown(): String
    val Int.twice: Int
    fun tell(x: Int): String = x.shown() + x.twice
}

fun extensionProperties(): String {
    var p = "a"
    val s = object : Teller {
        override fun Int.shown(): String = p + this
        override val Int.twice: Int
            get() = this * 2
    }
    p = "b"
    return s.tell(3)
}

fun elsewhere(): String {
    val i = Initialized(2)
    i.m.map { it }
    Registry.base = 4
    return "${topMapper.map { it }} ${i.m.map { it }} ${Initialized.make(5).map { it }} ${Registry.mapper().map { it }} " +
        "${4.extMapper().map { it }} ${inLocalFun()} ${extensionProperties()}"
}

// ---- properties given their values by the initializers ---------------------------------------------------------

class Deferred(val k: Int) {
    val doubled: Int
    var label: String
    val parts: List<String>

    init {
        doubled = k * 2
        label = "k$doubled"
    }

    init {
        val all = mutableListOf<String>()
        for (i in 1..k) all += "p$i"
        this.parts = all
    }

    constructor(text: String) : this(text.length) {
        label = "from $text"
    }

    fun rename(to: String) {
        label = to
    }
}

object Settings {
    val start: Int
    var steps: Int

    init {
        start = 5
        steps = start * 2
    }
}

data class Measured(val width: Int, val height: Int) {
    val area: Int
    var note: String

    init {
        area = width * height
        note = if (area > 10) "big" else "small"
    }
}

open class Shape(val sides: Int) {
    val angles: Int
    var name: String

    init {
        angles = sides
        name = "shape of $sides"
    }

    open fun describe() = "$name, $angles angles"
}

class Square : Shape(4) {
    val diagonal: Double

    init {
        diagonal = 1.5
        name = "square"
    }

    override fun describe() = super.describe() + ", diagonal $diagonal"
}

fun deferredValues(): String {
    val d = Deferred(3)
    val e = Deferred("abcd")
    e.rename("${e.label}!")
    Settings.steps += 1
    val m = Measured(3, 4)
    m.note += "!"
    val shapes: List<Shape> = listOf(Shape(3), Square())
    return "${d.doubled} ${d.label} ${d.parts} ${e.doubled} ${e.label} ${Settings.start} ${Settings.steps} " +
        "${m.area} ${m.note} ${m == Measured(3, 4)} ${shapes.map { it.describe() }}"
}

// ---- a local class's name ----------------------------------------------------------------------------------------

fun localNames(): String {
    class Local(val x: Int)
    data class Pair2(val a: Int, val b: Int)
    val l = Local(3)
    val p = Pair2(1, 2)
    return "${l::class.simpleName} ${p::class.simpleName} ${Local::class.simpleName} $p"
}

fun <T> genericLocalName(v: T): String {
    class Wrap(val value: T)
    return Wrap(v)::class.simpleName ?: "none"
}

// ---- numbers -----------------------------------------------------------------------------------------------------

fun promoted(width: Int, density: Float): String {
    val a = width / density
    val b = density * width
    val c = 1.5 + width
    return "$a $b $c"
}

fun longs(limit: Int): String {
    var count = 0
    var i = 2
    while (i * i <= limit) {
        var j = i.toLong() * i
        while (j <= limit) {
            count++
            j += i
        }
        i++
    }
    var total = 0L
    total += limit
    val bigger = total > limit
    return "$count $total $bigger ${total + limit} ${limit - total}"
}

fun offsets(o: IntOffset, scale: Float): String = "${o.x / scale} ${o.y * scale}"

fun nullablePlus(x: Int?): Int? = x?.plus(1)

fun likesOf(all: Map<Int, Int>, item: Int): Map<Int, Int> = all + (item to (all[item]?.plus(1) ?: 1))

// ---- typed calls as properties' values -----------------------------------------------------------------------------

class Tables {
    val counts = mapOf<Int, Int>()
    val names = mutableMapOf<String, Int>()
    val events = MutableSharedFlow<String>()
    val likes = MutableStateFlow(mapOf<Int, Int>())
    val seen = mutableListOf<String>()

    fun like(item: Int) {
        likes.update { all -> all + (item to (all[item]?.plus(1) ?: 1)) }
        names["x"] = (names["x"] ?: 0) + 1
        seen += "liked $item"
    }
}

fun tables(): String {
    val t = Tables()
    t.like(3)
    t.like(3)
    return "${t.counts.size} ${t.likes.value} ${t.names} ${t.seen}"
}

// ---- composables -------------------------------------------------------------------------------------------------

@Kompozable
fun Lines(expanded: Boolean) {
    Text("one two three", maxLines = if (expanded) Int.MAX_VALUE else 2, modifier = Modifier.testTag("lines"))
}

@Kompozable
fun Densities(out: MutableState<String>) {
    val density = LocalDensity.current
    val inset = with(density) { 4.dp.toPx() }
    val window = with(density) { 300.toDp() }
    val sides = with(density) { (inset * 2).toDp() }
    Box(modifier = Modifier.width(window).padding(sides))
    val size = IntSize(300, 200)
    out.value = "$inset $window $sides ${size.width / density.density}"
}
