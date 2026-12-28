// (stage 16 K5) Variance adapters of every interface and plain class, lambdas kept by a user interface's members,
// generic user classes' member types, untyped properties, constructors of written type arguments.

open class Animal(val name: String) {
    open fun sound() = "..."
}

class Dog(name: String) : Animal(name) {
    override fun sound() = "hav"
}

interface Source<out T> {
    val all: List<T>
    fun each(f: (T) -> Unit)
    fun first(): T
}

interface Runner {
    fun run(times: Int, f: (Int) -> Unit)
}

class Twice : Runner {
    override fun run(times: Int, f: (Int) -> Unit) {
        for (i in 0 until times) f(i)
    }
}

class Kennel : Source<Dog> {
    override val all = listOf(Dog("a"), Dog("b"))
    override fun each(f: (Dog) -> Unit) {
        for (d in all) f(d)
    }
    override fun first() = all[0]
}

class Holder<T, U>(val first: T) {
    val tag = "h"
    var count = 0
}

fun captured(): String {
    var sum = 0
    val names = mutableListOf<String>()
    val r: Runner = Twice()
    r.run(3) { sum += it }
    val s: Source<Animal> = Kennel()
    s.each { names.add(it.name + sum) }
    val k = Kennel()
    k.each { a -> names.add(a.sound()) }
    return "" + sum + " " + names
}

fun memberTypes(): String {
    val s: Source<Animal> = Kennel()
    val ns = s.all.map { it.name + it.sound() }
    val f = s.first().sound()
    return "" + ns + " " + f
}

fun untyped(): String {
    val h = Holder<Int, String>(4)
    h.count += 1
    return h.tag + h.first + h.count
}

interface Shelf<out T> {
    fun top(): T
    fun <R> mapped(f: (T) -> R): R
    fun String.tagged(): T
    val Int.nth: T
    fun label(): String = "raf"
    @Kompozable
    fun Show() {
        Text("raf " + label())
    }
}

class DogShelf : Shelf<Dog> {
    override fun top() = Dog("üst")
    override fun <R> mapped(f: (Dog) -> R): R = f(top())
    override fun String.tagged(): Dog = Dog(this + "!")
    override val Int.nth: Dog
        get() = Dog("d" + this)
    @Kompozable
    override fun Show() {
        Text("köpek rafı " + top().name)
    }
}

fun shelfLine(s: Shelf<Animal>): String {
    val tagged = with(s) { "x".tagged().name + " " + 3.nth.name }
    return s.top().sound() + " " + s.mapped { it.name + it.sound() } + " " + tagged + " " + s.label()
}

fun shelves(): String = shelfLine(DogShelf())

interface Glow<out T> : Indication {
    fun tint(): T
}

class DogGlow : Glow<Dog> {
    override fun tint() = Dog("ışık")
    override fun equals(other: Any?) = other is DogGlow
    override fun hashCode() = 1
}

fun glowLine(g: Glow<Animal>): String {
    val i: Indication = g
    val again: Glow<Animal> = DogGlow()
    return g.tint().name + g.tint().sound() + " " + (g == again) + " " + (i is Indication)
}

fun glows(): String = glowLine(DogGlow())

open class Base(val id: Int) {
    var touched = 0
    open fun touch(): Int {
        touched += 1
        return touched
    }
}

interface Feed<out T> {
    fun next(): T
}

class DogFeed : Feed<Dog> {
    var given = 0
    override fun next(): Dog {
        given += 1
        return Dog("f" + given)
    }
}

class Pen<out T>(val first: T, feed: Feed<T>) : Base(7), Feed<T> by feed {
    val lazyName: String by lazy { "tembel" }
    var counter by mutableStateOf(0)
    fun firstName(): String = first.toString()
}

fun penLine(p: Pen<Animal>): String {
    p.counter += 1
    return p.first.name + " " + p.next().name + " " + p.touch() + " " + p.id + " " + p.lazyName + " " + p.counter
}

fun pens(): String {
    val p = Pen(Dog("ilk"), DogFeed())
    val line = penLine(p)
    return line + " | " + p.touched + " " + p.counter + " " + p.next().name
}

open class Held<out T>(val held: T) {
    var reads = 0
}

class Crate<out T>(x: T) : Held<T>(x) {
    val lazyFirst: T by lazy { held }
}

fun crates(): String {
    val c = Crate(Dog("k"))
    val wide: Crate<Animal> = c
    wide.reads += 2
    return wide.held.name + wide.lazyFirst.name + wide.lazyFirst.sound() + " " + c.reads
}

class Framed<out T>(val item: T) : Shape {
    var asked = 0
    val described by lazy { "çerçeve " + asked }
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline {
        asked += 1
        return Outline.Rectangle(size.toRect())
    }
}

fun framed(): String {
    val f = Framed(Dog("ç"))
    val wide: Framed<Animal> = f
    val s: Shape = wide
    s.createOutline(Size(1f, 1f), LayoutDirection.Ltr, Density(1f))
    return wide.item.name + " " + f.asked + " " + wide.described
}

class Note(val text: String) : AutoCloseable {
    override fun close() {}
}

class Keeper<out T>(val item: T) : ViewModel() {
    var hits = 0
}

fun keepers(): String {
    val k = Keeper(Dog("vm"))
    val wide: Keeper<Animal> = k
    wide.hits += 1
    wide.addCloseable("not", Note("tut"))
    return wide.item.name + " " + k.hits + " " + k.getCloseable<Note>("not")?.text
}

class Outer(val tag: String) {
    inner class Inner<out T>(val item: T) {
        fun describe(): String = tag + ":" + item.toString()
    }
    fun make(d: Dog): Inner<Dog> = Inner(d)
}

fun inners(): String {
    val o = Outer("dış")
    val wide: Outer.Inner<Animal> = o.make(Dog("iç"))
    return wide.item.name + " " + wide.describe().startsWith("dış:")
}

fun locals(): String {
    var seen = 0
    class Local<out T>(val item: T) {
        fun saw(): Int {
            seen += 1
            return seen
        }
    }
    val l: Local<Animal> = Local(Dog("yerel"))
    return l.item.name + " " + l.saw() + " " + seen
}

@Kompozable
fun Shelves() {
    val s: Shelf<Animal> = DogShelf()
    s.Show()
}
