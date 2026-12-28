// (stage 16 K4) Kotlin's variance of interfaces and plain classes (adapters of one object), a mutable map's entries.
open class Animal(val name: String) {
    open fun sound() = "..."
}
class Dog : Animal("dog") {
    override fun sound() = "hav"
}
interface Named {
    val label: String
}
interface Source<out T> : Named {
    fun next(): T
    val all: List<T>
    val maybe: T?
    var count: Int
    fun each(f: (T) -> Unit)
    fun pick(n: Int): T = next()
    suspend fun later(): T
}
interface Sink<in T> {
    fun put(x: T): String
    fun putAll(xs: List<T>): Int
}
class DogSource : Source<Dog> {
    override val label = "dogs"
    override fun next() = Dog()
    override val all = listOf(Dog())
    override val maybe: Dog? = null
    override var count = 0
    override fun each(f: (Dog) -> Unit) { f(Dog()) }
    override suspend fun later() = Dog()
}
class Crate<out T>(val item: T, var note: String) {
    fun get(): T = item
    fun count() = 1
    fun items(): List<T> = listOf(item)
}
class Judge<in T>(val limit: Int) {
    var asked: Int = 0
    fun accepts(x: T): Boolean {
        asked += 1
        return asked > limit
    }
}
fun uses(k: DogSource): String {
    val wide: Source<Animal> = k
    val c: Crate<Animal> = Crate(Dog(), "a")
    val j: Judge<Dog> = Judge<Animal>(1)
    val m = mutableMapOf("a" to 1)
    for (e in m) e.setValue(e.value + 1)
    return wide.next().name + c.get().name + j.accepts(Dog()) + (wide == k) + (c === c) + m
}
