// (stage 17 K9) What a class inherits of `Any`'s members its open base class overrides — `toString()`,
// `equals()`, `hashCode()` — used everywhere its objects are: called, in a string template, through a generic `T`,
// through the base's type, in a list's text, a set, a map's keys; two levels down; a subclass overriding one of
// them again (calling `super`'s); a class overriding only `hashCode()` printed as Kotlin's `Any.toString()` prints
// it (its class's name and its hash code in hex).

open class Animal(val name: String) {
    override fun toString() = name
    override fun equals(other: Any?) = other is Animal && other.name == name
    override fun hashCode() = name.length
}

class Dog(name: String) : Animal(name)

open class Hound(name: String) : Animal(name) {
    override fun toString() = "hound " + super.toString()
}

class Puppy(name: String) : Hound(name)

class Pup(name: String) : Animal(name) {
    override fun hashCode() = 100 + super.hashCode()
}

object Rex : Animal("rex")

open class Keyed(val key: Int) {
    override fun hashCode() = key
}

class Door(key: Int) : Keyed(key)

fun <T> shown(x: T): String = x.toString()

fun <T> hashed(x: T): Int = x.hashCode()

fun <T> same(a: T, b: T): Boolean = a == b

fun inheritedText(): String {
    val d = Dog("karabaş")
    val a: Animal = Dog("kara")
    return d.toString() + " " + "$d" + " " + shown(d) + " " + a + " " + shown(a) + " " + listOf(d, Dog("b")) + " " +
        listOf(d).joinToString { it.toString() + "!" } + " " + Puppy("p") + " " + shown(Puppy("q")) + " " +
        Hound("h") + " " + Rex + " " + shown(Rex) + " " + Pup("u")
}

fun inheritedEquality(): String {
    val a: Animal = Dog("x")
    val b: Animal = Dog("x")
    val set = setOf(Dog("x"), Dog("x"), Dog("y"))
    val map = mapOf(Dog("k") to 1)
    return "" + (Dog("x") == Dog("x")) + " " + (Dog("x") == Dog("y")) + " " + (a == b) + " " + same(Dog("x"), Dog("x")) +
        " " + Dog("x").equals(Dog("x")) + " " + set.size + " " + map[Dog("k")] + " " + (Puppy("p") == Puppy("p")) +
        " " + (Rex == Rex)
}

fun inheritedHashes(): String {
    val a: Animal = Dog("abc")
    return "" + Dog("abcd").hashCode() + " " + a.hashCode() + " " + hashed(Dog("ab")) + " " + Puppy("p").hashCode() +
        " " + Pup("ab").hashCode() + " " + hashed(Pup("ab")) + " " + Rex.hashCode() + " " + Door(255).hashCode() +
        " " + Door(255) + " " + shown(Keyed(26))
}

// (held as `Any`: its class's text, hash and `equals` — whose `other is Animal` is the dog as an `Animal` —)
fun seenAsAny(): String {
    val x: Any = Dog("any")
    val y: Any = Dog("any")
    return "$x " + x.toString() + " " + x.hashCode() + " " + (x == y) + " " + (x is Animal) + " " +
        (x as? Animal)?.name + " " + listOf<Any>(Dog("l"), 3)
}
