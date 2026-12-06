// (stage 17 K10) Kotlin K7, V1, K8 and K9 left as KompozR's errors or wrote another way, written as Kotlin writes it.

// ---- a data class of an open class, its properties given their values by its initializers --------------------

open class Tagged(val tag: String) {
    open fun describe() = "tagged $tag"
}

data class Cell(val v: Int, val w: Int = 2) : Tagged("c") {
    val label: String
    var visits: Int
    val area: Int

    init {
        label = tag + v
        visits = 0
    }

    init {
        area = v * w
    }

    override fun describe() = "${super.describe()} $label"
}

fun cells(): String {
    val c = Cell(3)
    c.visits += 2
    val d = c.copy(v = 5)
    return "${c.label} ${c.visits} ${c.area} ${c.describe()} ${d.label} ${d.visits} ${d.area} ${c == Cell(3)} $c"
}

// ---- a nullable compared with a value: the value lent, used after (in another lambda of the call too) -----------

data class Track(val src: String, val label: String)

fun chosen(current: Track?, tracks: List<Track>): String {
    val marks = tracks.map { track -> if (current == track) "*" + track.label else track.label }
    val firsts = tracks.filter { track -> track != current }.map { it.src }
    val track = tracks.first()
    val same = current == track
    val names = tracks.joinToString { track.label + "/" + it.label }
    return "$marks $firsts $same ${track.src} $names"
}

// ---- the API's enums written as Kotlin writes them: their entries' names -------------------------------------------

fun enumTexts(): String {
    val aligns = listOf(TextAlign.Center, TextAlign.End)
    val mode: RepeatMode = RepeatMode.Reverse
    val states = mapOf(Lifecycle.State.RESUMED to 1)
    return aligns.joinToString() + " " + aligns + " " + mode.toString() + " " + listOf(mode) + " " + states + " " +
        listOf(KeyboardType.Email, KeyboardType.Number).joinToString("|") { it.toString() }
}

// ---- a sibling Rust module's private function is another module's: the file's own Kotlin function is called ----

fun twice(text: String): String = text + text

fun twiced(s: String): String = twice(s)

// ---- `==` of objects of different classes through their base: the left one's `equals` -----------------------------

open class Animal(val name: String) {
    override fun equals(other: Any?) = other is Animal && other.name == name
    override fun hashCode() = name.length
    override fun toString() = name
}

class Dog(name: String) : Animal(name)

// (an `equals` of its own, stricter than its base's: Kotlin asks the left one)
class Cat(name: String) : Animal(name) {
    override fun equals(other: Any?) = other is Cat && other.name == name
    override fun hashCode() = name.length
}

// (a class without an `equals` of its own or a base's: the one object only)
open class Plain(val n: Int)

class Plainer(n: Int) : Plain(n)

fun crossEquality(): String {
    val a: Animal = Dog("x")
    val b: Animal = Animal("x")
    val c: Animal = Cat("x")
    val anyDog: Any = Dog("x")
    val anyAnimal: Any = Animal("x")
    val p: Plain = Plainer(1)
    return "" + (Dog("x") == Animal("x")) + " " + (Animal("x") == Dog("x")) + " " + (a == b) + " " + (b == a) +
        " " + (Cat("x") == Animal("x")) + " " + (Animal("x") == Cat("x")) + " " + (c == b) + " " + (b == c) +
        " " + (a != Animal("y")) + " " + (anyDog == anyAnimal) + " " + Dog("x").equals(Animal("x")) + " " +
        (p == Plainer(1)) + " " + (p == p) + " " + (Dog("x") == Dog("y"))
}

// ---- objects of an open class in sets and as maps' keys: their classes' `hashCode()` and `equals` ------------------

fun hashedAnimals(): String {
    val set = setOf<Animal>(Dog("x"), Animal("x"), Animal("yy"), Cat("x"))
    val mutable = mutableSetOf<Animal>(Dog("a"))
    mutable.add(Animal("a"))
    mutable.add(Dog("bb"))
    val hashSet = hashSetOf<Animal>(Dog("x"), Animal("x"))
    val map = mapOf<Animal, Int>(Dog("k") to 1, Animal("kk") to 2)
    val counts = mutableMapOf<Animal, Int>()
    for (x in listOf<Animal>(Dog("m"), Animal("m"), Cat("n"))) {
        counts[x] = (counts[x] ?: 0) + 1
    }
    val distinct = listOf<Animal>(Dog("d"), Animal("d"), Dog("e")).distinct()
    val grouped = listOf<Animal>(Dog("g"), Animal("g"), Dog("hh")).groupBy { it }
    val asSet = listOf<Animal>(Dog("s"), Animal("s")).toSet()
    val asHashSet = listOf<Animal>(Dog("s"), Animal("s")).toHashSet()
    return "${set.size} ${mutable.size} ${hashSet.size} ${map[Animal("k")]} ${map[Dog("kk")]} ${counts[Animal("m")]} " +
        "${counts.size} ${distinct.size} ${grouped.size} ${asSet.size} ${asHashSet.size} ${Animal("x") in set} " +
        "${Dog("zz") in set} ${set.contains(Dog("yy"))}"
}
