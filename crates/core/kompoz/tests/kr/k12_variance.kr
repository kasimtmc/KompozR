// (stage 17 K12) Kotlin's covariance of its own types: a `List<Dog>` is a `List<Animal>`, and so are the other read-only
// collections, pairs, nullable ones, flows, a function's result (its parameters the other way), nested too.

import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.flowOf

open class Animal(val name: String) {
    open fun sound() = "..."
}

class Dog(name: String) : Animal(name) {
    override fun sound() = "woof"
}

interface Pet {
    fun pet(): String
}

class Cat(val n: String) : Pet {
    override fun pet() = "purr $n"
}

fun names(xs: List<Animal>): String = xs.joinToString(",") { it.name + ":" + it.sound() }

fun pets(xs: List<Pet>): String = xs.joinToString(",") { it.pet() }

fun animalSet(xs: Set<Animal>): Int = xs.size

fun animalMap(m: Map<String, Animal>): String = m.values.joinToString(",") { it.name }

fun iter(xs: Iterable<Animal>): String = xs.joinToString(",") { it.name }

fun coll(xs: Collection<Animal>): Int = xs.size

fun anys(xs: List<Any>): Int = xs.size

fun make(f: () -> Animal): String = f().name

fun feed(f: (Dog) -> String): String = f(Dog("fed"))

fun pairs(p: Pair<Animal, Int>): String = p.first.name + p.second

fun nested(xs: List<List<Animal>>): Int = xs.sumOf { it.size }

fun nullableList(xs: List<Animal>?): Int = xs?.size ?: -1

fun dogs(): List<Dog> = listOf(Dog("rex"), Dog("fido"))

// (a function's result)
fun animals(): List<Animal> = dogs()

fun dogMaker(): () -> Dog = { Dog("dm") }

fun animalMaker(): () -> Animal = dogMaker()

fun dogFlow(): Flow<Dog> = flowOf(Dog("f1"), Dog("f2"))

fun animalFlow(): Flow<Animal> = dogFlow()

fun covariance(): String {
    val ds = dogs()
    // (a declared `val`'s)
    val zoo: List<Animal> = ds
    val cats = listOf(Cat("tom"))
    val dset = setOf(Dog("a"))
    val dmap = mapOf("x" to Dog("x"))
    val mut = mutableListOf(Dog("m"))
    val maker: () -> Dog = { Dog("made") }
    val nd: List<Dog>? = ds
    val loud: (Animal) -> String = { it.name + "?" }
    val sets: Set<Animal> = dset
    return listOf(
        names(ds), names(zoo), names(animals()), pets(cats), animalSet(dset).toString(), animalMap(dmap), iter(ds),
        coll(ds).toString(), anys(ds).toString(), make(maker), pairs(Dog("p") to 1), nested(listOf(ds, ds)).toString(),
        nullableList(nd).toString(), names(mut), animalMaker()().name, feed(loud), sets.size.toString()
    ).joinToString(" ")
}
