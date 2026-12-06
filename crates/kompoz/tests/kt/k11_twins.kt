// (stage 17 K11) A property and a function of one name in one class (or its supertypes), as Kotlin allows: `x.label`
// reads the property, `x.label()` calls the function, everywhere.

// ---- a final class: its constructor's property, a body property, a `var`, beside functions of their names ---------

class Badge(val label: String, var count: Int) {
    val size: Int get() = label.length

    fun label(): String = "fn " + label

    fun count(): Int = count * 10

    fun size(extra: Int): Int = size + extra

    fun both(): String = "$label|${label()}|${this.label}|${this.label()}|$count|${count()}|$size|${size(1)}"
}

fun badges(): String {
    val b = Badge("ab", 2)
    b.count += 1
    b.count = b.count() + b.count
    val reads = listOf(b).map { it.label + ":" + it.label() }
    val counted = b.let { it.count() }
    return "${b.label} ${b.label()} ${b.count} $counted ${b.size} ${b.size(2)} ${b.both()} $reads"
}

// ---- an interface's property and function, implemented by classes; read and called through the interface ---------

interface Named {
    val name: String

    fun name(): String

    fun shout(): String = name.uppercase() + "/" + name()
}

class Person(override val name: String) : Named {
    override fun name(): String = "person $name"
}

class Robot(private val serial: Int) : Named {
    override val name: String get() = "r$serial"

    override fun name(): String = "robot " + name

    override fun shout(): String = "beep " + super.shout()
}

fun names(): String {
    val all: List<Named> = listOf(Person("ada"), Robot(7))
    return all.joinToString(", ") { it.name + "|" + it.name() + "|" + it.shout() }
}

// ---- an open class's, overridden below it; an abstract class's ---------------------------------------------------

open class Shape(open val kind: String) {
    open fun kind(): String = "shape:" + kind

    fun describe(): String = kind + "/" + kind()
}

class Circle(val r: Int) : Shape("circle") {
    override val kind: String get() = "round"

    override fun kind(): String = "circle:" + kind + ":" + super.kind()
}

class Square : Shape("square")

abstract class Tool {
    abstract val use: String

    abstract fun use(times: Int): String

    fun twice(): String = use + " " + use(2)
}

class Hammer : Tool() {
    override val use = "hit"

    override fun use(times: Int): String = use.repeat(times)
}

fun shapes(): String {
    val list: List<Shape> = listOf(Shape("s"), Circle(1), Square())
    val tool: Tool = Hammer()
    return list.joinToString { it.kind + "|" + it.kind() + "|" + it.describe() } + " " + tool.use + " " + tool.use(3) +
        " " + tool.twice()
}

// ---- a data class: its property in its text, `copy` and `==`; the function beside it -------------------------------

data class Price(val amount: Int, val currency: String) {
    fun amount(): String = "$amount $currency"

    fun currency(upper: Boolean): String = if (upper) currency.uppercase() else currency
}

fun prices(): String {
    val p = Price(3, "try")
    val q = p.copy(amount = 4)
    return "${p.amount} ${p.amount()} ${q.amount()} ${p.currency(true)} ${p.currency} $p ${p == Price(3, "try")}"
}

// ---- extension properties and functions of one name ---------------------------------------------------------------

val String.initial: Char get() = this[0]

fun String.initial(): String = "first " + this[0]

val Badge.title: String get() = "T" + label

fun Badge.title(): String = "title " + label()

fun extensions(): String = "x".initial + " " + "yz".initial() + " " + Badge("q", 0).title + " " + Badge("q", 0).title()

// ---- objects and companions --------------------------------------------------------------------------------------

object Config {
    val mode = "dark"

    fun mode(): String = "mode " + mode
}

class Counter private constructor(val start: Int) {
    companion object {
        val start = 5

        fun start(): Counter = Counter(start)
    }

    fun next(): Int = start + 1
}

fun objects(): String = "${Config.mode} ${Config.mode()} ${Counter.start} ${Counter.start().start} ${Counter.start().next()}"

// ---- an enum class's ------------------------------------------------------------------------------------------------

enum class Level(val weight: Int) {
    LOW(1),
    HIGH(5);

    fun weight(): Int = weight * 100
}

fun levels(): String = Level.entries.joinToString { "${it.weight}/${it.weight()}" }

// (entries' own bodies: both of one name overridden in each, an open pair one entry overrides, an entry's own pair,
// an entry's own function beside the class's property)
enum class Tone {
    SOFT {
        override val tone = "soft"
        override fun tone(): String = "fn " + tone
    },
    LOUD {
        override val tone get() = "loud"
        override fun tone(): String = tone.uppercase()
    };

    abstract val tone: String
    abstract fun tone(): String
}

enum class Pace(val base: Int) {
    WALK(1),
    RUN(3) {
        override val step = base * 10
        override fun step(): Int = step + 1
    },
    JUMP(5) {
        val hop = base + 1
        fun hop(): Int = hop * 2
        fun base(): Int = base * 7
        override fun step(): Int = hop() + hop + base()
    };

    open val step: Int = base
    open fun step(): Int = step * 100
}

fun tones(): String =
    Tone.entries.joinToString { "${it.tone}/${it.tone()}" } + " " +
        Pace.entries.joinToString { "${it.step}/${it.step()}" }

// ---- a property one side of the hierarchy has: the interface's function, the class's property; the base's property,
// the class's function ----------------------------------------------------------------------------------------------

interface Titled {
    fun title(): String
}

class Book(val title: String) : Titled {
    override fun title(): String = "Book: " + title
}

interface HasId {
    val id: Int
}

open class User(override val id: Int) : HasId {
    open fun id(): String = "user#$id"
}

class Admin(id: Int) : User(id) {
    override fun id(): String = "admin#$id/" + super.id()
}

fun oneSided(): String {
    val t: Titled = Book("Dune")
    val b = Book("Emma")
    val u: User = Admin(7)
    val h: HasId = u
    return "${t.title()} ${b.title} ${b.title()} ${u.id} ${u.id()} ${h.id}"
}

// ---- an open class's property beside its base's function (two traits of one Rust name: each called through its
// own); a generic class's; a sealed class's ------------------------------------------------------------------------

open class Root {
    open fun tag(): String = "root"
}

open class Mid(val tag: String) : Root() {
    override fun tag(): String = "mid " + tag + " " + super.tag()
}

class Leaf : Mid("leaf") {
    override fun tag(): String = "leaf/" + super.tag() + "/" + tag
}

class Holder<T>(val item: T) {
    fun item(): String = "item " + item
}

sealed class Outcome {
    abstract val code: Int

    abstract fun code(): String
}

class Done(override val code: Int) : Outcome() {
    override fun code(): String = "done $code"
}

sealed class Signal {
    open fun level(): String = "signal"
}

class Loud(val level: Int) : Signal() {
    override fun level(): String = "loud $level/" + super.level()
}

object Quiet : Signal()

fun signals(): String = listOf(Loud(9), Quiet).joinToString { s ->
    when (s) {
        is Loud -> "${s.level} ${s.level()}"
        else -> s.level()
    }
}

fun middles(): String {
    val m: Mid = Leaf()
    val r: Root = m
    val l = Leaf()
    val h = Holder(3)
    val o: Outcome = Done(200)
    val code = when (o) {
        is Done -> o.code.toString() + o.code()
    }
    return "${m.tag} ${m.tag()} ${r.tag()} ${l.tag} ${l.tag()} ${h.item} ${h.item()} ${o.code} ${o.code()} $code"
}

// ---- an object expression's; a function-typed property beside a function; nullable receivers; an implicit `this` ---

class Button(val onClick: () -> String) {
    fun onClick(): String = "clicked " + onClick.invoke()
}

fun anonymous(): String {
    val n = object : Named {
        override val name = "anon"

        override fun name(): String = "named " + name
    }
    val maybe: Badge? = Badge("m", 1)
    val none: Badge? = null
    val b = Button { "go" }
    val applied = Badge("w", 3).run { label + label() + count + count() }
    return "${n.name} ${n.name()} ${n.shout()} ${b.onClick()} ${b.onClick.invoke()} ${maybe?.label} " +
        "${maybe?.label()} ${none?.label} ${none?.label()} $applied"
}

// ---- top-level ones ------------------------------------------------------------------------------------------------

val greeting = "hi"

fun greeting(): String = greeting + "!"

fun topLevel(): String = greeting + " " + greeting()

// ---- generic functions beside a property of their name: a class's, an interface's (its body, an override), an open
// class's overridden below it, a top-level one, an extension -------------------------------------------------------

class Crate(val size: Int) {
    fun <T> size(x: T): String = "$x:$size"
}

interface Measured {
    val size: Int

    fun <T> size(x: T): String = "sized $x:$size"
}

class Bag(override val size: Int) : Measured

class Sack : Measured {
    override val size = 9

    override fun <T> size(x: T): String = "sack " + super.size(x)
}

open class Shelf(val wide: Int) {
    open fun <T> wide(x: T): String = "shelf $x:$wide"
}

class LowShelf : Shelf(2) {
    override fun <T> wide(x: T): String = "low " + super.wide(x)
}

val tally = 4

fun <T> tally(x: T): String = "$x/$tally"

val String.twin: Int get() = this.length

fun <T> String.twin(x: T): String = "$this$x${this.twin}"

fun generics(): String {
    val c = Crate(3)
    val s: Measured = Bag(5)
    val k: Measured = Sack()
    val w: Shelf = LowShelf()
    return "${c.size} ${c.size("a")} ${s.size} ${s.size(1)} ${k.size} ${k.size('z')} ${w.wide} ${w.wide("q")} " +
        "$tally ${tally(true)} ${"ab".twin} ${"ab".twin(7)}"
}

// ---- references to one of the two: the expected type says which, as Kotlin's (`KProperty1` the property's,
// `KFunction1` the function's, a function type's parameters the function of their count) ---------------------------

class Tag(val text: String) {
    fun text(): String = "fn " + text

    fun text(suffix: String): String = text + suffix
}

val motto = "top"

fun motto(): String = "fn top"

fun apply(t: Tag, f: (Tag, String) -> String): String = f(t, "?")

fun references(): String {
    val t = Tag("a")
    val p: KProperty1<Tag, String> = Tag::text
    val f: KFunction1<Tag, String> = Tag::text
    val g: (Tag, String) -> String = Tag::text
    val bound: KProperty0<String> = t::text
    val boundFn: KFunction0<String> = t::text
    val top: KProperty0<String> = ::motto
    val topFn: KFunction0<String> = ::motto
    return "${p(t)} ${f(t)} ${g(t, "!")} ${bound()} ${boundFn()} ${top()} ${topFn()} ${apply(t, Tag::text)} " +
        listOf(Tag("b")).map(p).joinToString()
}
